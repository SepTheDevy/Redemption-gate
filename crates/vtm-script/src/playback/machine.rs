//! Carries out the methods of the original scripts.
//!
//! The scripts are Java 1.1 classes that use little of the language: whole numbers, floats, strings, arrays, their
//! own fields and calls into the game. That part is here. A script is only ever a guest: a call on something that
//! is missing does nothing, and a script that runs too long or uses an unknown instruction is stopped.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use super::class::{Class, Code, Const, Member, Method};

/// The instructions one call from the game may take, and how deep its calls may nest.
const BUDGET: u32 = 400_000;
const DEPTH: usize = 48;

/// A script object. Things of the game are wrapped in objects whose `guid` field names them.
pub struct Instance {
    pub class: Rc<str>,
    fields: RefCell<HashMap<Rc<str>, Value>>,
    /// The text of a string buffer.
    text: RefCell<String>,
}

impl Instance {
    fn new(class: Rc<str>) -> Rc<Self> {
        Rc::new(Self {
            class,
            fields: RefCell::default(),
            text: RefCell::default(),
        })
    }

    pub fn field(&self, name: &str) -> Option<Value> {
        self.fields.borrow().get(name).cloned()
    }

    pub fn set(&self, name: &str, value: Value) {
        self.fields.borrow_mut().insert(Rc::from(name), value);
    }

    /// The thing this object stands for.
    pub fn guid(&self) -> i32 {
        self.field("guid").map_or(0, |v| v.int())
    }
}

impl fmt::Debug for Instance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.class, self.guid())
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Text(Rc<str>),
    Object(Rc<Instance>),
    Array(Rc<RefCell<Vec<Value>>>),
}

impl Value {
    pub fn text(s: &str) -> Self {
        Self::Text(Rc::from(s))
    }

    pub fn floats(v: &[f32]) -> Self {
        Self::Array(Rc::new(RefCell::new(
            v.iter().map(|&f| Self::Float(f)).collect(),
        )))
    }

    pub fn int(&self) -> i32 {
        match self {
            Self::Int(v) => *v,
            Self::Long(v) => *v as i32,
            Self::Float(v) => *v as i32,
            Self::Double(v) => *v as i32,
            _ => 0,
        }
    }

    pub fn float(&self) -> f32 {
        match self {
            Self::Int(v) => *v as f32,
            Self::Long(v) => *v as f32,
            Self::Float(v) => *v,
            Self::Double(v) => *v as f32,
            _ => 0.0,
        }
    }

    fn long(&self) -> i64 {
        match self {
            Self::Int(v) => i64::from(*v),
            Self::Long(v) => *v,
            Self::Float(v) => *v as i64,
            Self::Double(v) => *v as i64,
            _ => 0,
        }
    }

    fn double(&self) -> f64 {
        match self {
            Self::Int(v) => f64::from(*v),
            Self::Long(v) => *v as f64,
            Self::Float(v) => f64::from(*v),
            Self::Double(v) => *v,
            _ => 0.0,
        }
    }

    pub fn str(&self) -> &str {
        match self {
            Self::Text(s) => s,
            _ => "",
        }
    }

    /// Three numbers of an array: a position or the angles of a turn.
    pub fn triple(&self) -> Option<[f32; 3]> {
        let Self::Array(a) = self else { return None };
        let a = a.borrow();
        Some([a.first()?.float(), a.get(1)?.float(), a.get(2)?.float()])
    }

    fn wide(&self) -> bool {
        matches!(self, Self::Long(_) | Self::Double(_))
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Object(a), Self::Object(b)) => Rc::ptr_eq(a, b),
            (Self::Array(a), Self::Array(b)) => Rc::ptr_eq(a, b),
            (Self::Text(a), Self::Text(b)) => a == b,
            _ => false,
        }
    }

    /// The value a field, an array or a missing answer has until something is stored.
    fn empty(kind: &str) -> Self {
        match kind.as_bytes().first() {
            Some(b'Z' | b'B' | b'C' | b'S' | b'I') => Self::Int(0),
            Some(b'J') => Self::Long(0),
            Some(b'F') => Self::Float(0.0),
            Some(b'D') => Self::Double(0.0),
            _ => Self::Null,
        }
    }
}

/// Something a script asks of the game.
pub struct Call<'a> {
    /// The class that declares the call, such as `CodexActor`.
    pub class: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    /// The object it is called on; a scene script or the wrapper of a thing.
    pub on: Option<&'a Rc<Instance>>,
    pub args: &'a [Value],
}

impl Call<'_> {
    /// The thing the call is about.
    pub fn guid(&self) -> i32 {
        self.on.map_or(0, |o| o.guid())
    }

    pub fn int(&self, at: usize) -> i32 {
        self.args.get(at).map_or(0, Value::int)
    }

    pub fn float(&self, at: usize) -> f32 {
        self.args.get(at).map_or(0.0, Value::float)
    }

    pub fn str(&self, at: usize) -> &str {
        self.args.get(at).map_or("", Value::str)
    }

    pub fn triple(&self, at: usize) -> Option<[f32; 3]> {
        self.args.get(at).and_then(Value::triple)
    }
}

/// The game as the scripts see it. [`Value::Null`] stands for "nothing", also where a number is expected.
pub trait World {
    fn call(&mut self, call: &Call<'_>) -> Value;

    /// Whether to leave out a method that a script calls on its own objects.
    fn passes(&mut self, _class: &Class, _method: &Method) -> bool {
        false
    }
}

/// Why a script stopped early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    NoClass(String),
    Unknown(u8),
    /// The code reads a value that is not there.
    Broken(&'static str),
    TooLong,
    TooDeep,
    Thrown,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoClass(name) => write!(f, "no class {name}"),
            Self::Unknown(op) => write!(f, "unknown instruction {op:#04x}"),
            Self::Broken(what) => write!(f, "broken code: {what}"),
            Self::TooLong => f.write_str("runs too long"),
            Self::TooDeep => f.write_str("calls nest too deep"),
            Self::Thrown => f.write_str("gave up"),
        }
    }
}

impl std::error::Error for Fault {}

/// Finds the bytes of a class by its name.
type Library = Box<dyn FnMut(&str) -> Option<Vec<u8>>>;

pub struct Machine {
    library: Library,
    classes: HashMap<Rc<str>, Option<Rc<Class>>>,
    fixed: HashMap<(Rc<str>, Rc<str>), Value>,
    ready: Vec<Rc<str>>,
    budget: u32,
    dice: u32,
}

impl Machine {
    pub fn new(library: Library, seed: u32) -> Self {
        Self {
            library,
            classes: HashMap::new(),
            fixed: HashMap::new(),
            ready: Vec::new(),
            budget: 0,
            dice: seed | 1,
        }
    }

    pub fn class(&mut self, name: &str) -> Option<Rc<Class>> {
        if let Some(known) = self.classes.get(name) {
            return known.clone();
        }
        let class = (self.library)(name).and_then(|bytes| match Class::parse(&bytes) {
            Ok(class) => Some(Rc::new(class)),
            Err(e) => {
                log::warn!("scene script {name}: {e}");
                None
            }
        });
        self.classes.insert(Rc::from(name), class.clone());
        class
    }

    /// Whether a class is, or descends from, another.
    pub fn descends(&mut self, name: &str, from: &str) -> bool {
        let mut next = Some(Rc::<str>::from(name));
        while let Some(name) = next {
            if &*name == from {
                return true;
            }
            next = self.class(&name).and_then(|c| c.parent.clone());
        }
        false
    }

    /// The types a scene script wants to be made with; the first public constructor counts.
    pub fn wants(&mut self, name: &str) -> Option<Vec<String>> {
        let class = self.class(name)?;
        let made = class.methods.iter().find(|m| &*m.name == "<init>")?;
        Some(arguments(&made.kind).iter().map(|s| (*s).into()).collect())
    }

    /// Makes an object the way `new` does.
    pub fn make(
        &mut self,
        world: &mut dyn World,
        name: &str,
        args: Vec<Value>,
    ) -> Result<Rc<Instance>, Fault> {
        let class = self
            .class(name)
            .ok_or_else(|| Fault::NoClass(name.into()))?;
        let object = Instance::new(Rc::clone(&class.name));
        let made = class
            .methods
            .iter()
            .find(|m| &*m.name == "<init>" && arguments(&m.kind).len() == args.len())
            .cloned();
        self.budget = BUDGET;
        self.prepare(world, &class.name, 0)?;
        self.fill(&object);
        if let Some(made) = made {
            let mut all = vec![Value::Object(Rc::clone(&object))];
            all.extend(args);
            self.run(world, &class, &made, all, 0)?;
        }
        Ok(object)
    }

    /// Calls a method of a script; `None` if the script has no such method.
    pub fn tell(
        &mut self,
        world: &mut dyn World,
        on: &Rc<Instance>,
        name: &str,
        kind: &str,
        args: &[Value],
    ) -> Result<Option<Value>, Fault> {
        let Some((class, method)) = self.find(&on.class, name, kind) else {
            return Ok(None);
        };
        self.budget = BUDGET;
        if method.native() {
            return Ok(Some(world.call(&Call {
                class: &class.name,
                name,
                kind,
                on: Some(on),
                args,
            })));
        }
        let mut all = vec![Value::Object(Rc::clone(on))];
        all.extend_from_slice(args);
        self.run(world, &class, &method, all, 0).map(Some)
    }

    /// Whether a script itself, not one of the shared base classes, has a method.
    pub fn answers(&mut self, class: &str, name: &str) -> bool {
        self.class(class)
            .is_some_and(|c| c.methods.iter().any(|m| &*m.name == name && !m.native()))
    }

    fn find(&mut self, class: &str, name: &str, kind: &str) -> Option<(Rc<Class>, Rc<Method>)> {
        let mut next = Some(Rc::<str>::from(class));
        while let Some(at) = next {
            let class = self.class(&at)?;
            if let Some(m) = class.method(name, kind) {
                let m = Rc::clone(m);
                return Some((class, m));
            }
            next = class.parent.clone();
        }
        None
    }

    /// Gives an object the fields of its classes.
    fn fill(&mut self, object: &Instance) {
        let mut next = Some(Rc::clone(&object.class));
        while let Some(at) = next {
            let Some(class) = self.class(&at) else { break };
            for f in class.fields.iter().filter(|f| f.access & 8 == 0) {
                object
                    .fields
                    .borrow_mut()
                    .entry(Rc::clone(&f.name))
                    .or_insert_with(|| Value::empty(&f.kind));
            }
            next = class.parent.clone();
        }
    }

    /// Sets the constants of a class and runs its opening code once.
    fn prepare(&mut self, world: &mut dyn World, name: &str, depth: usize) -> Result<(), Fault> {
        if self.ready.iter().any(|r| &**r == name) {
            return Ok(());
        }
        self.ready.push(Rc::from(name));
        let Some(class) = self.class(name) else {
            return Ok(());
        };
        if let Some(parent) = &class.parent {
            self.prepare(world, parent, depth)?;
        }
        for f in class.fields.iter().filter(|f| f.access & 8 != 0) {
            let value = f
                .constant
                .and_then(|at| constant(&class, at))
                .unwrap_or_else(|| Value::empty(&f.kind));
            self.fixed
                .insert((Rc::clone(&class.name), Rc::clone(&f.name)), value);
        }
        if let Some(opening) = class.method("<clinit>", "()V").cloned() {
            self.run(world, &class, &opening, Vec::new(), depth + 1)?;
        }
        Ok(())
    }

    /// Where a shared field is kept: with the class that declares it.
    fn owner(&mut self, member: &Member) -> (Rc<str>, Rc<str>) {
        let mut next = Some(Rc::clone(&member.class));
        while let Some(at) = next {
            let Some(class) = self.class(&at) else { break };
            if class
                .fields
                .iter()
                .any(|f| f.name == member.name && f.access & 8 != 0)
            {
                return (Rc::clone(&class.name), Rc::clone(&member.name));
            }
            next = class.parent.clone();
        }
        (Rc::clone(&member.class), Rc::clone(&member.name))
    }

    fn chance(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        f64::from(self.dice) / (f64::from(u32::MAX) + 1.0)
    }

    fn run(
        &mut self,
        world: &mut dyn World,
        class: &Rc<Class>,
        method: &Method,
        args: Vec<Value>,
        depth: usize,
    ) -> Result<Value, Fault> {
        let Some(code) = &method.code else {
            return Ok(Value::Null);
        };
        if depth > DEPTH {
            return Err(Fault::TooDeep);
        }
        let mut frame = Frame::new(code, args);
        loop {
            match self.step(world, class, code, &mut frame, depth) {
                Ok(None) => {}
                Ok(Some(value)) => return Ok(value),
                Err(fault @ (Fault::Thrown | Fault::Broken(_))) => {
                    let at = frame.op as u16;
                    let Some(h) = code
                        .handlers
                        .iter()
                        .find(|h| (h.from..h.to).contains(&at))
                        .copied()
                    else {
                        return Err(fault);
                    };
                    frame.stack.clear();
                    frame.stack.push(Value::Object(Instance::new(Rc::from(
                        "java/lang/Exception",
                    ))));
                    frame.at = usize::from(h.at);
                }
                Err(fault) => return Err(fault),
            }
        }
    }

    /// One instruction; `Some` when the method is over.
    #[allow(clippy::too_many_lines)]
    fn step(
        &mut self,
        world: &mut dyn World,
        class: &Rc<Class>,
        code: &Code,
        f: &mut Frame,
        depth: usize,
    ) -> Result<Option<Value>, Fault> {
        self.budget = self.budget.checked_sub(1).ok_or(Fault::TooLong)?;
        f.op = f.at;
        let op = f.byte(code)?;
        match op {
            0x00 => {}
            0x01 => f.push(Value::Null),
            0x02..=0x08 => f.push(Value::Int(i32::from(op) - 3)),
            0x09 | 0x0a => f.push(Value::Long(i64::from(op) - 9)),
            0x0b..=0x0d => f.push(Value::Float(f32::from(op) - 11.0)),
            0x0e | 0x0f => f.push(Value::Double(f64::from(op) - 14.0)),
            0x10 => {
                let v = f.byte(code)? as i8;
                f.push(Value::Int(i32::from(v)));
            }
            0x11 => {
                let v = f.short(code)?;
                f.push(Value::Int(i32::from(v)));
            }
            0x12..=0x14 => {
                let at = if op == 0x12 {
                    u16::from(f.byte(code)?)
                } else {
                    f.short(code)? as u16
                };
                f.push(constant(class, at).ok_or(Fault::Broken("constant"))?);
            }
            // Read a local: the general forms, then the short ones for the first four.
            0x15..=0x19 => {
                let n = usize::from(f.byte(code)?);
                f.push(f.local(n)?);
            }
            0x1a..=0x2d => f.push(f.local(usize::from((op - 0x1a) % 4))?),
            0x2e..=0x35 => {
                let at = f.pop()?.int();
                let array = f.pop()?;
                let value = match (&array, usize::try_from(at)) {
                    (Value::Array(a), Ok(at)) => a.borrow().get(at).cloned(),
                    _ => None,
                };
                f.push(value.unwrap_or(match op {
                    0x2f => Value::Long(0),
                    0x30 => Value::Float(0.0),
                    0x31 => Value::Double(0.0),
                    0x32 => Value::Null,
                    _ => Value::Int(0),
                }));
            }
            0x36..=0x3a => {
                let n = usize::from(f.byte(code)?);
                let v = f.pop()?;
                f.keep(n, v);
            }
            0x3b..=0x4e => {
                let v = f.pop()?;
                f.keep(usize::from((op - 0x3b) % 4), v);
            }
            0x4f..=0x56 => {
                let value = f.pop()?;
                let at = f.pop()?.int();
                if let (Value::Array(a), Ok(at)) = (f.pop()?, usize::try_from(at))
                    && let Some(slot) = a.borrow_mut().get_mut(at)
                {
                    *slot = value;
                }
            }
            0x57 => {
                f.pop()?;
            }
            0x58 => {
                if !f.pop()?.wide() {
                    f.pop()?;
                }
            }
            0x59 => {
                let v = f.pop()?;
                f.push(v.clone());
                f.push(v);
            }
            0x5a => {
                let (a, b) = (f.pop()?, f.pop()?);
                f.push(a.clone());
                f.push(b);
                f.push(a);
            }
            0x5b => {
                let (a, b) = (f.pop()?, f.pop()?);
                if b.wide() {
                    f.push(a.clone());
                } else {
                    let c = f.pop()?;
                    f.push(a.clone());
                    f.push(c);
                }
                f.push(b);
                f.push(a);
            }
            0x5c => {
                let a = f.pop()?;
                if a.wide() {
                    f.push(a.clone());
                    f.push(a);
                } else {
                    let b = f.pop()?;
                    f.push(b.clone());
                    f.push(a.clone());
                    f.push(b);
                    f.push(a);
                }
            }
            0x5f => {
                let (a, b) = (f.pop()?, f.pop()?);
                f.push(a);
                f.push(b);
            }
            0x60..=0x73 => {
                let (b, a) = (f.pop()?, f.pop()?);
                f.push(sum((op - 0x60) / 4, &a, &b)?);
            }
            0x74..=0x77 => {
                let v = match f.pop()? {
                    Value::Long(v) => Value::Long(v.wrapping_neg()),
                    Value::Float(v) => Value::Float(-v),
                    Value::Double(v) => Value::Double(-v),
                    v => Value::Int(v.int().wrapping_neg()),
                };
                f.push(v);
            }
            0x78..=0x83 => {
                let (b, a) = (f.pop()?, f.pop()?);
                f.push(bits((op - 0x78) / 2, &a, &b));
            }
            0x84 => {
                let n = usize::from(f.byte(code)?);
                let by = f.byte(code)? as i8;
                let v = f.local(n)?.int().wrapping_add(i32::from(by));
                f.keep(n, Value::Int(v));
            }
            0x85..=0x93 => {
                let v = f.pop()?;
                f.push(match op {
                    0x85 | 0x8c | 0x8f => Value::Long(v.long()),
                    0x86 | 0x89 | 0x90 => Value::Float(v.float()),
                    0x87 | 0x8a | 0x8d => Value::Double(v.double()),
                    0x91 => Value::Int(i32::from(v.int() as i8)),
                    0x92 => Value::Int(i32::from(v.int() as u16)),
                    0x93 => Value::Int(i32::from(v.int() as i16)),
                    _ => Value::Int(v.int()),
                });
            }
            0x94..=0x98 => {
                let (b, a) = (f.pop()?, f.pop()?);
                let order = if op == 0x94 {
                    Some(a.long().cmp(&b.long()))
                } else {
                    a.double().partial_cmp(&b.double())
                };
                // Something that is no number compares as less (`fcmpl`) or as more (`fcmpg`).
                let odd = if matches!(op, 0x95 | 0x97) { -1 } else { 1 };
                f.push(Value::Int(order.map_or(odd, |o| o as i32)));
            }
            0x99..=0x9e => {
                let v = f.pop()?.int();
                f.leap(code, holds(op - 0x99, v, 0))?;
            }
            0x9f..=0xa4 => {
                let (b, a) = (f.pop()?.int(), f.pop()?.int());
                f.leap(code, holds(op - 0x9f, a, b))?;
            }
            0xa5 | 0xa6 => {
                let (b, a) = (f.pop()?, f.pop()?);
                f.leap(code, a.same(&b) == (op == 0xa5))?;
            }
            0xa7 => f.leap(code, true)?,
            0xaa | 0xab => {
                let v = f.pop()?.int();
                f.choose(code, op == 0xaa, v)?;
            }
            0xac..=0xb0 => return f.pop().map(Some),
            0xb1 => return Ok(Some(Value::Null)),
            0xb2 | 0xb3 => {
                let member = f.member(class, code)?;
                self.prepare(world, &member.class, depth)?;
                let place = self.owner(&member);
                if op == 0xb2 {
                    let value = self.fixed.get(&place).cloned();
                    f.push(value.unwrap_or_else(|| Value::empty(&member.kind)));
                } else {
                    self.fixed.insert(place, f.pop()?);
                }
            }
            0xb4 => {
                let member = f.member(class, code)?;
                let value = match f.pop()? {
                    Value::Object(o) => o.field(&member.name),
                    _ => None,
                };
                f.push(value.unwrap_or_else(|| Value::empty(&member.kind)));
            }
            0xb5 => {
                let member = f.member(class, code)?;
                let value = f.pop()?;
                if let Value::Object(o) = f.pop()? {
                    o.fields.borrow_mut().insert(member.name, value);
                }
            }
            0xb6..=0xb9 => {
                let member = f.member(class, code)?;
                if op == 0xb9 {
                    f.short(code)?;
                }
                let kinds = arguments(&member.kind);
                let first = f
                    .stack
                    .len()
                    .checked_sub(kinds.len())
                    .ok_or(Fault::Broken("arguments"))?;
                let args = f.stack.split_off(first);
                let on = if op == 0xb8 { None } else { Some(f.pop()?) };
                let direct = matches!(op, 0xb7 | 0xb8);
                let answer = self.invoke(world, &member, on, args, direct, depth)?;
                let kind = returned(&member.kind);
                if kind != "V" {
                    f.push(match answer {
                        Value::Null => Value::empty(kind),
                        value => value,
                    });
                }
            }
            0xbb => {
                let at = f.short(code)? as u16;
                let name = class.class_at(at).ok_or(Fault::Broken("class"))?;
                self.prepare(world, &name, depth)?;
                let object = Instance::new(name);
                self.fill(&object);
                f.push(Value::Object(object));
            }
            0xbc | 0xbd => {
                let kind = if op == 0xbc {
                    match f.byte(code)? {
                        6 => "F",
                        7 => "D",
                        11 => "J",
                        _ => "I",
                    }
                } else {
                    f.short(code)?;
                    "L"
                };
                let len = f.pop()?.int().clamp(0, 4096) as usize;
                f.push(Value::Array(Rc::new(RefCell::new(vec![
                    Value::empty(kind);
                    len
                ]))));
            }
            0xbe => {
                let len = match f.pop()? {
                    Value::Array(a) => a.borrow().len() as i32,
                    _ => 0,
                };
                f.push(Value::Int(len));
            }
            0xbf => return Err(Fault::Thrown),
            0xc0 => {
                f.short(code)?;
            }
            0xc1 => {
                let at = f.short(code)? as u16;
                let name = class.class_at(at).ok_or(Fault::Broken("class"))?;
                let is = match f.pop()? {
                    Value::Object(o) => self.descends(&o.class.clone(), &name),
                    Value::Text(_) => &*name == "java/lang/String",
                    _ => false,
                };
                f.push(Value::Int(i32::from(is)));
            }
            0xc2 | 0xc3 => {
                f.pop()?;
            }
            0xc6 | 0xc7 => {
                let none = matches!(f.pop()?, Value::Null);
                f.leap(code, none == (op == 0xc6))?;
            }
            _ => return Err(Fault::Unknown(op)),
        }
        Ok(None)
    }

    fn invoke(
        &mut self,
        world: &mut dyn World,
        member: &Member,
        on: Option<Value>,
        args: Vec<Value>,
        direct: bool,
        depth: usize,
    ) -> Result<Value, Fault> {
        if member.class.starts_with("java/") {
            return Ok(self.java(member, on.as_ref(), &args));
        }
        let object = match &on {
            None => None,
            Some(Value::Object(o)) => Some(o),
            // Nobody is there to be asked.
            Some(_) => return Ok(Value::Null),
        };
        let from = match object {
            Some(o) if !direct => Rc::clone(&o.class),
            _ => Rc::clone(&member.class),
        };
        let Some((class, method)) = self.find(&from, &member.name, &member.kind) else {
            return Ok(Value::Null);
        };
        if method.native() {
            return Ok(world.call(&Call {
                class: &class.name,
                name: &member.name,
                kind: &member.kind,
                on: object,
                args: &args,
            }));
        }
        if world.passes(&class, &method) {
            return Ok(Value::Null);
        }
        if on.is_none() {
            self.prepare(world, &class.name, depth)?;
        }
        let mut all: Vec<Value> = on.into_iter().collect();
        all.extend(args);
        self.run(world, &class, &method, all, depth + 1)
    }

    /// The little of the Java library the scripts use.
    fn java(&mut self, member: &Member, on: Option<&Value>, args: &[Value]) -> Value {
        match (&*member.class, &*member.name) {
            ("java/lang/Math", "random") => Value::Double(self.chance()),
            ("java/lang/String", "equals") => Value::Int(i32::from(
                args.first().is_some_and(|a| on.is_some_and(|o| o.same(a))),
            )),
            ("java/lang/String", "equalsIgnoreCase") => Value::Int(i32::from(
                matches!((on, args.first()), (Some(Value::Text(a)), Some(Value::Text(b)))
                    if a.eq_ignore_ascii_case(b)),
            )),
            ("java/lang/String", "length") => {
                Value::Int(on.map_or(0, |o| o.str().chars().count() as i32))
            }
            ("java/lang/StringBuffer", name) => {
                let Some(Value::Object(o)) = on else {
                    return Value::Null;
                };
                if name == "toString" {
                    return Value::text(&o.text.borrow());
                }
                for a in args {
                    let mut text = o.text.borrow_mut();
                    match a {
                        Value::Text(s) => text.push_str(s),
                        Value::Int(v) => text.push_str(&v.to_string()),
                        Value::Float(v) => text.push_str(&v.to_string()),
                        _ => {}
                    }
                }
                if name == "<init>" {
                    Value::Null
                } else {
                    Value::Object(Rc::clone(o))
                }
            }
            _ => Value::Null,
        }
    }
}

struct Frame {
    locals: Vec<Value>,
    stack: Vec<Value>,
    at: usize,
    /// Where the running instruction began; jumps count from there.
    op: usize,
}

impl Frame {
    fn new(code: &Code, args: Vec<Value>) -> Self {
        let mut locals = vec![Value::Null; code.locals];
        let mut n = 0;
        for a in args {
            let wide = a.wide();
            if let Some(slot) = locals.get_mut(n) {
                *slot = a;
            }
            n += 1 + usize::from(wide);
        }
        Self {
            locals,
            stack: Vec::new(),
            at: 0,
            op: 0,
        }
    }

    fn push(&mut self, v: Value) {
        self.stack.push(v);
    }

    fn pop(&mut self) -> Result<Value, Fault> {
        self.stack.pop().ok_or(Fault::Broken("empty stack"))
    }

    fn local(&self, n: usize) -> Result<Value, Fault> {
        self.locals.get(n).cloned().ok_or(Fault::Broken("local"))
    }

    fn keep(&mut self, n: usize, v: Value) {
        if let Some(slot) = self.locals.get_mut(n) {
            *slot = v;
        }
    }

    fn byte(&mut self, code: &Code) -> Result<u8, Fault> {
        let b = *code.bytes.get(self.at).ok_or(Fault::Broken("end"))?;
        self.at += 1;
        Ok(b)
    }

    fn short(&mut self, code: &Code) -> Result<i16, Fault> {
        Ok(i16::from_be_bytes([self.byte(code)?, self.byte(code)?]))
    }

    fn member(&mut self, class: &Class, code: &Code) -> Result<Member, Fault> {
        let at = self.short(code)? as u16;
        class.member_at(at).ok_or(Fault::Broken("member"))
    }

    fn jump(&mut self, by: i64) -> Result<(), Fault> {
        self.at = usize::try_from(self.op as i64 + by).map_err(|_| Fault::Broken("jump"))?;
        Ok(())
    }

    fn leap(&mut self, code: &Code, go: bool) -> Result<(), Fault> {
        let by = self.short(code)?;
        if go {
            self.jump(i64::from(by))?;
        }
        Ok(())
    }

    /// The two forms of `switch`: a table of consecutive cases, or pairs of case and jump.
    fn choose(&mut self, code: &Code, table: bool, v: i32) -> Result<(), Fault> {
        let word = |at: usize| {
            code.bytes
                .get(at..at + 4)
                .map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                .ok_or(Fault::Broken("switch"))
        };
        let p = (self.op + 4) & !3;
        let mut by = word(p)?;
        if table {
            let (low, high) = (word(p + 4)?, word(p + 8)?);
            if (low..=high).contains(&v) {
                by = word(p + 12 + 4 * v.abs_diff(low) as usize)?;
            }
        } else {
            for i in 0..usize::try_from(word(p + 4)?).unwrap_or(0) {
                if word(p + 8 + 8 * i)? == v {
                    by = word(p + 12 + 8 * i)?;
                    break;
                }
            }
        }
        self.jump(i64::from(by))
    }
}

fn constant(class: &Class, at: u16) -> Option<Value> {
    Some(match class.pool.get(usize::from(at))? {
        Const::Int(v) => Value::Int(*v),
        Const::Float(v) => Value::Float(*v),
        Const::Long(v) => Value::Long(*v),
        Const::Double(v) => Value::Double(*v),
        Const::String(_) => Value::Text(class.string_at(at)?),
        _ => return None,
    })
}

/// `a op b` for the comparisons in the order of their instructions.
fn holds(which: u8, a: i32, b: i32) -> bool {
    match which {
        0 => a == b,
        1 => a != b,
        2 => a < b,
        3 => a >= b,
        4 => a > b,
        _ => a <= b,
    }
}

/// Add, subtract, multiply, divide and remainder, in the order of their instructions.
fn sum(which: u8, a: &Value, b: &Value) -> Result<Value, Fault> {
    macro_rules! real {
        ($a:expr, $b:expr) => {
            match which {
                0 => $a + $b,
                1 => $a - $b,
                2 => $a * $b,
                3 => $a / $b,
                _ => $a % $b,
            }
        };
    }
    macro_rules! whole {
        ($a:expr, $b:expr) => {
            match which {
                0 => $a.wrapping_add($b),
                1 => $a.wrapping_sub($b),
                2 => $a.wrapping_mul($b),
                _ if $b == 0 => return Err(Fault::Thrown),
                3 => $a.wrapping_div($b),
                _ => $a.wrapping_rem($b),
            }
        };
    }
    Ok(match (a, b) {
        (Value::Double(_), _) | (_, Value::Double(_)) => {
            Value::Double(real!(a.double(), b.double()))
        }
        (Value::Float(_), _) | (_, Value::Float(_)) => Value::Float(real!(a.float(), b.float())),
        (Value::Long(_), _) | (_, Value::Long(_)) => Value::Long(whole!(a.long(), b.long())),
        _ => Value::Int(whole!(a.int(), b.int())),
    })
}

/// Shifts, "and", "or" and "either", in the order of their instructions.
fn bits(which: u8, a: &Value, b: &Value) -> Value {
    let by = b.int();
    if let Value::Long(a) = *a {
        return Value::Long(match which {
            0 => a.wrapping_shl(by as u32),
            1 => a.wrapping_shr(by as u32),
            2 => (a as u64).wrapping_shr(by as u32) as i64,
            3 => a & b.long(),
            4 => a | b.long(),
            _ => a ^ b.long(),
        });
    }
    let a = a.int();
    Value::Int(match which {
        0 => a.wrapping_shl(by as u32),
        1 => a.wrapping_shr(by as u32),
        2 => (a as u32).wrapping_shr(by as u32) as i32,
        3 => a & by,
        4 => a | by,
        _ => a ^ by,
    })
}

/// The kinds of the arguments in a method's type, such as `I` or `Ljava/lang/String;`.
pub fn arguments(kind: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let Some((inner, _)) = kind.strip_prefix('(').and_then(|k| k.split_once(')')) else {
        return out;
    };
    let b = inner.as_bytes();
    let mut at = 0;
    while at < b.len() {
        let from = at;
        while b.get(at) == Some(&b'[') {
            at += 1;
        }
        if b.get(at) == Some(&b'L') {
            while at < b.len() && b[at] != b';' {
                at += 1;
            }
        }
        at += 1;
        out.push(&inner[from..at.min(inner.len())]);
    }
    out
}

fn returned(kind: &str) -> &str {
    kind.rsplit_once(')').map_or("V", |(_, r)| r)
}

#[cfg(test)]
mod tests;
