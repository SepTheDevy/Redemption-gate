//! The parts of a class file that running its methods needs: the constant pool, the fields and the code.

use std::fmt;
use std::rc::Rc;

pub const STATIC: u16 = 0x0008;
pub const NATIVE: u16 = 0x0100;

const MAGIC: u32 = 0xCAFE_BABE;

/// A class file that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken(pub &'static str);

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "class file: {}", self.0)
    }
}

impl std::error::Error for Broken {}

#[derive(Clone, Debug)]
pub enum Const {
    Unused,
    Text(Rc<str>),
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class(u16),
    String(u16),
    /// A field or method: its class and its name with type.
    Member(u16, u16),
    Named(u16, u16),
}

/// A field or method another class owns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
    pub class: Rc<str>,
    pub name: Rc<str>,
    pub kind: Rc<str>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub access: u16,
    pub name: Rc<str>,
    pub kind: Rc<str>,
    /// The pool entry of a constant's value.
    pub constant: Option<u16>,
}

#[derive(Clone, Copy, Debug)]
pub struct Handler {
    pub from: u16,
    pub to: u16,
    pub at: u16,
}

#[derive(Clone, Debug, Default)]
pub struct Code {
    pub locals: usize,
    pub bytes: Vec<u8>,
    pub handlers: Vec<Handler>,
}

#[derive(Clone, Debug)]
pub struct Method {
    pub access: u16,
    pub name: Rc<str>,
    pub kind: Rc<str>,
    pub code: Option<Code>,
}

impl Method {
    pub fn fixed(&self) -> bool {
        self.access & STATIC != 0
    }

    pub fn native(&self) -> bool {
        self.access & NATIVE != 0
    }
}

#[derive(Clone, Debug)]
pub struct Class {
    pub name: Rc<str>,
    pub parent: Option<Rc<str>>,
    pub fields: Vec<Field>,
    pub methods: Vec<Rc<Method>>,
    pub pool: Vec<Const>,
}

impl Class {
    pub fn parse(data: &[u8]) -> Result<Class, Broken> {
        let mut r = Reader { data, pos: 0 };
        if r.u32()? != MAGIC {
            return Err(Broken("not a class"));
        }
        r.u32()?;
        let pool = read_pool(&mut r)?;
        r.u16()?;
        let this = r.u16()?;
        let parent = r.u16()?;
        for _ in 0..r.u16()? {
            r.u16()?;
        }
        let mut class = Class {
            name: Rc::from(""),
            parent: None,
            fields: Vec::new(),
            methods: Vec::new(),
            pool,
        };
        class.name = class.class_at(this).ok_or(Broken("no name"))?;
        class.parent = class.class_at(parent);
        for _ in 0..r.u16()? {
            let (access, name, kind) = (r.u16()?, r.u16()?, r.u16()?);
            let mut constant = None;
            for (attribute, mut body) in attributes(&mut r, &class)? {
                if &*attribute == "ConstantValue" {
                    constant = Some(body.u16()?);
                }
            }
            class.fields.push(Field {
                access,
                name: class.text(name)?,
                kind: class.text(kind)?,
                constant,
            });
        }
        for _ in 0..r.u16()? {
            let (access, name, kind) = (r.u16()?, r.u16()?, r.u16()?);
            let mut code = None;
            for (attribute, mut body) in attributes(&mut r, &class)? {
                if &*attribute == "Code" {
                    code = Some(read_code(&mut body)?);
                }
            }
            class.methods.push(Rc::new(Method {
                access,
                name: class.text(name)?,
                kind: class.text(kind)?,
                code,
            }));
        }
        Ok(class)
    }

    fn text(&self, at: u16) -> Result<Rc<str>, Broken> {
        match self.pool.get(usize::from(at)) {
            Some(Const::Text(s)) => Ok(Rc::clone(s)),
            _ => Err(Broken("not a name")),
        }
    }

    pub fn class_at(&self, at: u16) -> Option<Rc<str>> {
        match self.pool.get(usize::from(at)) {
            Some(Const::Class(name)) => self.text(*name).ok(),
            _ => None,
        }
    }

    pub fn string_at(&self, at: u16) -> Option<Rc<str>> {
        match self.pool.get(usize::from(at)) {
            Some(Const::String(text)) => self.text(*text).ok(),
            _ => None,
        }
    }

    pub fn member_at(&self, at: u16) -> Option<Member> {
        let Some(&Const::Member(class, named)) = self.pool.get(usize::from(at)) else {
            return None;
        };
        let Some(&Const::Named(name, kind)) = self.pool.get(usize::from(named)) else {
            return None;
        };
        Some(Member {
            class: self.class_at(class)?,
            name: self.text(name).ok()?,
            kind: self.text(kind).ok()?,
        })
    }

    pub fn method(&self, name: &str, kind: &str) -> Option<&Rc<Method>> {
        self.methods
            .iter()
            .find(|m| &*m.name == name && &*m.kind == kind)
    }

    /// The methods whose code mentions a text, in the order of the file.
    pub fn mentions<'a>(&'a self, text: &'a str) -> impl Iterator<Item = &'a Rc<Method>> {
        self.methods.iter().filter(move |m| {
            m.code.as_ref().is_some_and(|code| {
                Steps::of(&code.bytes).any(|(at, op)| {
                    let index = match op {
                        0x12 => code.bytes.get(at + 1).map(|&b| u16::from(b)),
                        0x13 => code
                            .bytes
                            .get(at + 1..at + 3)
                            .map(|b| u16::from_be_bytes([b[0], b[1]])),
                        _ => None,
                    };
                    index
                        .and_then(|i| self.string_at(i))
                        .is_some_and(|s| s.eq_ignore_ascii_case(text))
                })
            })
        })
    }
}

/// The instructions of a method: where each one begins and which it is.
pub struct Steps<'a> {
    code: &'a [u8],
    at: usize,
}

impl<'a> Steps<'a> {
    pub fn of(code: &'a [u8]) -> Self {
        Self { code, at: 0 }
    }
}

impl Iterator for Steps<'_> {
    type Item = (usize, u8);

    fn next(&mut self) -> Option<(usize, u8)> {
        let at = self.at;
        let op = *self.code.get(at)?;
        self.at += length(self.code, at);
        Some((at, op))
    }
}

/// The bytes one instruction takes.
fn length(code: &[u8], at: usize) -> usize {
    let word = |p: usize| {
        code.get(p..p + 4)
            .map_or(0, |b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    match code[at] {
        0x10 | 0x12 | 0x15..=0x19 | 0x36..=0x3a | 0xa9 | 0xbc => 2,
        0x11
        | 0x13
        | 0x14
        | 0x84
        | 0x99..=0xa8
        | 0xb2..=0xb8
        | 0xbb
        | 0xbd
        | 0xc0
        | 0xc1
        | 0xc6
        | 0xc7 => 3,
        0xc5 => 4,
        0xb9 | 0xba | 0xc8 | 0xc9 => 5,
        0xc4 => {
            if code.get(at + 1) == Some(&0x84) {
                6
            } else {
                4
            }
        }
        0xaa => {
            let p = (at + 4) & !3;
            let count = i64::from(word(p + 8)) - i64::from(word(p + 4)) + 1;
            p + 12 + 4 * usize::try_from(count).unwrap_or(0) - at
        }
        0xab => {
            let p = (at + 4) & !3;
            p + 8 + 8 * usize::try_from(word(p + 4)).unwrap_or(0) - at
        }
        _ => 1,
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Broken> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let end = end.ok_or(Broken("cut short"))?;
        let part = &self.data[self.pos..end];
        self.pos = end;
        Ok(part)
    }

    fn u8(&mut self) -> Result<u8, Broken> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, Broken> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, Broken> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, Broken> {
        Ok(u64::from(self.u32()?) << 32 | u64::from(self.u32()?))
    }
}

fn read_pool(r: &mut Reader<'_>) -> Result<Vec<Const>, Broken> {
    let count = usize::from(r.u16()?);
    let mut pool = vec![Const::Unused; count.max(1)];
    let mut i = 1;
    while i < count {
        let mut slots = 1;
        pool[i] = match r.u8()? {
            1 => {
                let len = usize::from(r.u16()?);
                Const::Text(String::from_utf8_lossy(r.take(len)?).into())
            }
            3 => Const::Int(r.u32()? as i32),
            4 => Const::Float(f32::from_bits(r.u32()?)),
            5 => {
                slots = 2;
                Const::Long(r.u64()? as i64)
            }
            6 => {
                slots = 2;
                Const::Double(f64::from_bits(r.u64()?))
            }
            7 => Const::Class(r.u16()?),
            8 => Const::String(r.u16()?),
            9..=11 => Const::Member(r.u16()?, r.u16()?),
            12 => Const::Named(r.u16()?, r.u16()?),
            _ => return Err(Broken("unknown constant")),
        };
        i += slots;
    }
    Ok(pool)
}

fn attributes<'a>(r: &mut Reader<'a>, class: &Class) -> Result<Vec<(Rc<str>, Reader<'a>)>, Broken> {
    (0..r.u16()?)
        .map(|_| {
            let name = class.text(r.u16()?)?;
            let len = usize::try_from(r.u32()?).map_err(|_| Broken("attribute length"))?;
            Ok((
                name,
                Reader {
                    data: r.take(len)?,
                    pos: 0,
                },
            ))
        })
        .collect()
}

fn read_code(r: &mut Reader<'_>) -> Result<Code, Broken> {
    r.u16()?;
    let locals = usize::from(r.u16()?);
    let len = usize::try_from(r.u32()?).map_err(|_| Broken("code length"))?;
    let bytes = r.take(len)?.to_vec();
    let mut handlers = Vec::new();
    for _ in 0..r.u16()? {
        handlers.push(Handler {
            from: r.u16()?,
            to: r.u16()?,
            at: r.u16()?,
        });
        r.u16()?;
    }
    Ok(Code {
        locals,
        bytes,
        handlers,
    })
}
