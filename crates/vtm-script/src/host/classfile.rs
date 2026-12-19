//! Just enough of the JVM class file format (Java SE specification, chapter 4) to list a class's methods: the class
//! name, the super class and each method's access flags, name and descriptor, in the order of the method table; the
//! class's string constants (the data census of `mp3 use` matches them against sound names); and the
//! fields with their `ConstantValue` attribute, which give the values of `static final` constants such as
//! the Codex constants that the neutral dump names.

use std::fmt;

/// Method access flag `ACC_PUBLIC`.
pub const ACC_PUBLIC: u16 = 0x0001;
/// Method access flag `ACC_PRIVATE`.
pub const ACC_PRIVATE: u16 = 0x0002;
/// Method access flag `ACC_STATIC`.
pub const ACC_STATIC: u16 = 0x0008;
/// Method access flag `ACC_NATIVE`.
pub const ACC_NATIVE: u16 = 0x0100;

const MAGIC: u32 = 0xCAFE_BABE;

/// A class file that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassFormatError(pub String);

impl fmt::Display for ClassFormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "class format: {}", self.0)
    }
}

impl std::error::Error for ClassFormatError {}

fn bad(what: &str) -> ClassFormatError {
    ClassFormatError(what.to_owned())
}

/// One entry of the method table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodInfo {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
}

impl MethodInfo {
    pub fn is_native(&self) -> bool {
        self.access & ACC_NATIVE != 0
    }

    pub fn is_static(&self) -> bool {
        self.access & ACC_STATIC != 0
    }
}

/// The value of a field's `ConstantValue` attribute.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
}

/// One entry of the field table.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldInfo {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
    /// The `ConstantValue` attribute, when the field has one.
    pub constant: Option<ConstValue>,
}

/// The parts of a class file the host needs.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassInfo {
    pub major: u16,
    pub minor: u16,
    /// Internal (slash-separated) binary name of the class.
    pub name: String,
    /// Internal name of the super class; `None` only for `java/lang/Object`.
    pub super_name: Option<String>,
    pub methods: Vec<MethodInfo>,
    /// The field table, in table order.
    pub fields: Vec<FieldInfo>,
    /// The values of the `String` constants, in constant pool order.
    pub strings: Vec<String>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ClassFormatError> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let end = end.ok_or_else(|| bad("truncated"))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, ClassFormatError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, ClassFormatError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, ClassFormatError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Skip an `attributes_count` + attribute table.
    fn skip_attributes(&mut self) -> Result<(), ClassFormatError> {
        for _ in 0..self.u16()? {
            self.u16()?;
            let len = self.u32()?;
            self.take(usize::try_from(len).map_err(|_| bad("attribute length"))?)?;
        }
        Ok(())
    }
}

#[derive(Clone)]
enum Const {
    Unused,
    Utf8(String),
    Class(u16),
    String(u16),
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Other,
}

/// Decode a constant pool `Utf8` (modified UTF-8). Valid standard UTF-8, which covers every ASCII name, decodes as
/// is; the two-byte NUL form and surrogate pairs fall back to a lossy decode, which is enough for listing methods.
fn decode_utf8(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Parse a class file.
pub fn parse(data: &[u8]) -> Result<ClassInfo, ClassFormatError> {
    let mut r = Reader { data, pos: 0 };
    if r.u32()? != MAGIC {
        return Err(bad("bad magic"));
    }
    let minor = r.u16()?;
    let major = r.u16()?;
    let count = usize::from(r.u16()?);
    let mut pool = vec![Const::Unused; count.max(1)];
    let mut i = 1;
    while i < count {
        let tag = r.u8()?;
        let mut slots = 1;
        pool[i] = match tag {
            1 => {
                let len = usize::from(r.u16()?);
                Const::Utf8(decode_utf8(r.take(len)?))
            }
            7 => Const::Class(r.u16()?),
            3 => Const::Int(r.u32()? as i32),
            4 => Const::Float(f32::from_bits(r.u32()?)),
            // Fieldref, Methodref, InterfaceMethodref, NameAndType, Dynamic, InvokeDynamic.
            9 | 10 | 11 | 12 | 17 | 18 => {
                r.take(4)?;
                Const::Other
            }
            // Long, Double: two pool slots.
            5 | 6 => {
                let hi = u64::from(r.u32()?);
                let bits = (hi << 32) | u64::from(r.u32()?);
                slots = 2;
                if tag == 5 {
                    Const::Long(bits as i64)
                } else {
                    Const::Double(f64::from_bits(bits))
                }
            }
            8 => Const::String(r.u16()?),
            // MethodType, Module, Package.
            16 | 19 | 20 => {
                r.take(2)?;
                Const::Other
            }
            // MethodHandle.
            15 => {
                r.take(3)?;
                Const::Other
            }
            t => return Err(ClassFormatError(format!("constant pool tag {t}"))),
        };
        i += slots;
    }
    let utf8 = |idx: u16| match pool.get(usize::from(idx)) {
        Some(Const::Utf8(s)) => Ok(s.clone()),
        _ => Err(ClassFormatError(format!("constant {idx} is not Utf8"))),
    };
    let class_name = |idx: u16| match pool.get(usize::from(idx)) {
        Some(Const::Class(n)) => utf8(*n),
        _ => Err(ClassFormatError(format!("constant {idx} is not a class"))),
    };

    let strings = pool
        .iter()
        .filter_map(|c| match c {
            Const::String(idx) => utf8(*idx).ok(),
            _ => None,
        })
        .collect();

    let _access = r.u16()?;
    let name = class_name(r.u16()?)?;
    let super_name = match r.u16()? {
        0 => None,
        idx => Some(class_name(idx)?),
    };
    let interfaces = usize::from(r.u16()?);
    r.take(interfaces * 2)?;
    let mut fields = Vec::new();
    for _ in 0..r.u16()? {
        let access = r.u16()?;
        let name = utf8(r.u16()?)?;
        let descriptor = utf8(r.u16()?)?;
        let mut constant = None;
        for _ in 0..r.u16()? {
            let attr = utf8(r.u16()?)?;
            let len = usize::try_from(r.u32()?).map_err(|_| bad("attribute length"))?;
            let body = r.take(len)?;
            if attr == "ConstantValue" && len == 2 && constant.is_none() {
                let idx = usize::from(u16::from_be_bytes([body[0], body[1]]));
                constant = match pool.get(idx) {
                    Some(Const::Int(v)) => Some(ConstValue::Int(*v)),
                    Some(Const::Long(v)) => Some(ConstValue::Long(*v)),
                    Some(Const::Float(v)) => Some(ConstValue::Float(*v)),
                    Some(Const::Double(v)) => Some(ConstValue::Double(*v)),
                    Some(Const::String(s)) => Some(ConstValue::String(utf8(*s)?)),
                    _ => None,
                };
            }
        }
        fields.push(FieldInfo {
            access,
            name,
            descriptor,
            constant,
        });
    }
    let mut methods = Vec::new();
    for _ in 0..r.u16()? {
        let access = r.u16()?;
        let name = utf8(r.u16()?)?;
        let descriptor = utf8(r.u16()?)?;
        r.skip_attributes()?;
        methods.push(MethodInfo {
            access,
            name,
            descriptor,
        });
    }
    Ok(ClassInfo {
        major,
        minor,
        name,
        super_name,
        methods,
        fields,
        strings,
    })
}
