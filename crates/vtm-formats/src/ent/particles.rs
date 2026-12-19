//! Particle definitions `game.npd`: lines, definitions, keywords and value kinds,
//! keywords per type and the summary.

use std::collections::{BTreeMap, BTreeSet};

use super::common::{
    KeywordShape, LhField, LineHash, LineRule, NameIndex, SumValue, Summary, Unknown, Ws,
    hex_value, int_value, member_lines, name_text, real_prefix, real32, tokens,
};
use super::templates::TemplateTable;

pub const FILE: &[u8] = b"game.npd";

/// At most this many definitions are read.
pub const MAX_DEFINITIONS: usize = 256;

/// The particle types, in the order of the type words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PType {
    Gas,
    Fire,
    Liquid,
    Flame,
    Trail,
    Rain,
    Sparks,
    Shock,
    Beam,
    Magic,
    Ring,
    Pad,
    Spurt,
    Object,
}

/// The type words.
pub const TYPE_WORDS: [(&str, PType); 14] = [
    ("gas", PType::Gas),
    ("fire", PType::Fire),
    ("liquid", PType::Liquid),
    ("flame", PType::Flame),
    ("trail", PType::Trail),
    ("rain", PType::Rain),
    ("sparks", PType::Sparks),
    ("shock", PType::Shock),
    ("beam", PType::Beam),
    ("magic", PType::Magic),
    ("ring", PType::Ring),
    ("pad", PType::Pad),
    ("spurt", PType::Spurt),
    ("object", PType::Object),
];

/// The type a first token starts with (a prefix test with exact case).
pub fn type_of(token: &[u8]) -> Option<PType> {
    TYPE_WORDS
        .iter()
        .find(|(w, _)| token.starts_with(w.as_bytes()))
        .map(|&(_, t)| t)
}

/// Value kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Name,
    Int,
    Real,
    Hex,
    Vec3,
    Word,
    End,
}

/// The keywords of §3 with their value kind (types that read a keyword differently are handled in [`kind_for`]).
pub const KEYWORDS: [(&str, Kind); 58] = [
    ("material", Kind::Name),
    ("lifespan", Kind::Int),
    ("startsize", Kind::Real),
    ("minstartsize", Kind::Real),
    ("maxstartsize", Kind::Real),
    ("endsize", Kind::Real),
    ("birthrate", Kind::Int),
    ("minbirthrate", Kind::Int),
    ("maxbirthrate", Kind::Int),
    ("maxparticles", Kind::Int),
    ("count", Kind::Int),
    ("size", Kind::Real),
    ("growthrate", Kind::Real),
    ("mingrowth", Kind::Real),
    ("maxgrowth", Kind::Real),
    ("subtype", Kind::Word),
    ("template", Kind::Name),
    ("end", Kind::End),
    ("startcolor", Kind::Hex),
    ("startcolormin", Kind::Hex),
    ("startcolormax", Kind::Hex),
    ("endcolor", Kind::Hex),
    ("endcolormax", Kind::Hex),
    ("mindist", Kind::Real),
    ("maxdist", Kind::Real),
    ("turbulence", Kind::Real),
    ("gravity", Kind::Real),
    ("drag", Kind::Real),
    ("velocity", Kind::Vec3),
    ("velocityvar", Kind::Real),
    ("numgroups", Kind::Int),
    ("mingroup", Kind::Int),
    ("maxgroup", Kind::Int),
    ("cohesion", Kind::Real),
    ("groupcohesion", Kind::Real),
    ("rotvel", Kind::Vec3),
    ("speed", Kind::Real),
    ("minspeed", Kind::Real),
    ("maxspeed", Kind::Real),
    ("minradius", Kind::Real),
    ("maxradius", Kind::Real),
    ("length", Kind::Real),
    ("width", Kind::Real),
    ("updaterate", Kind::Int),
    ("delay", Kind::Int),
    ("texturerate", Kind::Real),
    ("frequency", Kind::Real),
    ("startheight", Kind::Real),
    ("endheight", Kind::Real),
    ("numsegs", Kind::Int),
    ("emitshape", Kind::Int),
    ("emitradius", Kind::Real),
    ("emitheight", Kind::Real),
    ("emitwidth", Kind::Real),
    ("emitdir", Kind::Vec3),
    ("startpos", Kind::Vec3),
    ("endpos", Kind::Vec3),
    ("flags", Kind::Hex),
];

/// The keyword of a first token (compared without regard to ASCII case) with its base kind.
pub fn keyword_of(token: &[u8]) -> Option<(&'static str, Kind)> {
    KEYWORDS
        .iter()
        .find(|(k, _)| k.as_bytes().eq_ignore_ascii_case(token))
        .copied()
}

const EMIT: [&str; 5] = [
    "emitshape",
    "emitradius",
    "emitheight",
    "emitwidth",
    "emitdir",
];

/// The keywords a type uses.
pub fn keywords_of(t: PType) -> Vec<&'static str> {
    let fire: &[&str] = &[
        "material",
        "lifespan",
        "startsize",
        "birthrate",
        "maxparticles",
        "startcolor",
        "endcolor",
        "mindist",
        "maxdist",
        "turbulence",
        "gravity",
        "drag",
        "minspeed",
        "maxspeed",
    ];
    let mut v: Vec<&'static str> = match t {
        PType::Gas => vec![
            "material",
            "lifespan",
            "startsize",
            "birthrate",
            "growthrate",
            "startcolor",
            "endcolor",
            "mindist",
            "maxdist",
            "turbulence",
            "gravity",
            "drag",
            "minspeed",
            "maxspeed",
        ],
        PType::Fire => fire.to_vec(),
        PType::Flame => {
            let mut f = fire.to_vec();
            f.extend(["endsize", "velocity"]);
            f
        }
        PType::Liquid => vec![
            "material",
            "lifespan",
            "startsize",
            "birthrate",
            "startcolor",
            "endcolor",
            "mindist",
            "maxdist",
            "gravity",
            "numgroups",
            "mingroup",
            "maxgroup",
            "cohesion",
            "groupcohesion",
            "speed",
            "minspeed",
            "maxspeed",
        ],
        PType::Trail => vec![
            "material",
            "lifespan",
            "birthrate",
            "startcolor",
            "endcolor",
            "startpos",
            "endpos",
            "flags",
        ],
        PType::Rain => vec![
            "material",
            "startsize",
            "birthrate",
            "maxparticles",
            "startcolor",
            "turbulence",
            "velocity",
            "velocityvar",
            "length",
            "width",
        ],
        PType::Sparks => vec![
            "material",
            "lifespan",
            "startsize",
            "minstartsize",
            "maxstartsize",
            "birthrate",
            "minbirthrate",
            "maxbirthrate",
            "maxparticles",
            "count",
            "startcolormin",
            "startcolormax",
            "gravity",
            "velocity",
            "velocityvar",
            "minspeed",
            "maxspeed",
        ],
        PType::Shock | PType::Pad => vec![
            "material",
            "lifespan",
            "startsize",
            "endsize",
            "birthrate",
            "maxparticles",
            "count",
            "growthrate",
            "startcolor",
            "endcolor",
            "velocity",
            "rotvel",
        ],
        PType::Beam => vec![
            "subtype",
            "material",
            "lifespan",
            "startsize",
            "endsize",
            "birthrate",
            "count",
            "size",
            "startcolor",
            "endcolor",
            "turbulence",
            "updaterate",
            "delay",
            "texturerate",
            "frequency",
        ],
        PType::Magic => vec![
            "material",
            "lifespan",
            "startsize",
            "endsize",
            "birthrate",
            "maxparticles",
            "mingrowth",
            "maxgrowth",
            "startcolor",
            "endcolor",
            "velocity",
            "minspeed",
            "maxspeed",
            "minradius",
            "maxradius",
            "flags",
        ],
        PType::Ring => vec![
            "material",
            "lifespan",
            "startsize",
            "birthrate",
            "maxparticles",
            "count",
            "growthrate",
            "startcolor",
            "startcolormax",
            "endcolor",
            "endcolormax",
            "velocity",
            "rotvel",
            "texturerate",
            "startheight",
            "endheight",
            "numsegs",
            "flags",
        ],
        PType::Spurt => vec![
            "material",
            "lifespan",
            "startsize",
            "minstartsize",
            "maxstartsize",
            "birthrate",
            "minbirthrate",
            "maxbirthrate",
            "maxparticles",
            "startcolor",
            "gravity",
            "velocity",
            "velocityvar",
            "numgroups",
            "mingroup",
            "maxgroup",
            "speed",
            "minspeed",
            "maxspeed",
        ],
        PType::Object => vec!["lifespan", "birthrate", "template"],
    };
    if matches!(
        t,
        PType::Gas | PType::Fire | PType::Flame | PType::Sparks | PType::Spurt | PType::Object
    ) {
        v.extend(EMIT);
    }
    v
}

/// The value kind of a keyword for a type (§3: `birthrate` is real for `magic` and `spurt`; `minbirthrate` and
/// `maxbirthrate` are real for `spurt`).
pub fn kind_for(keyword: &str, base: Kind, t: PType) -> Kind {
    match (keyword, t) {
        ("birthrate", PType::Magic | PType::Spurt) => Kind::Real,
        ("minbirthrate" | "maxbirthrate", PType::Spurt) => Kind::Real,
        _ => base,
    }
}

/// A parameter value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i32),
    Real(f32),
    Hex(u32),
    /// A name, first 31 bytes.
    Name(Vec<u8>),
    /// Three components; a component that could not be read keeps its previous value (`None`: the type default).
    Vec3([Option<f32>; 3]),
    Word(Vec<u8>),
}

/// Reads `(x,y,z)`: the components read before the first failure.
fn vec3(t: &[u8], prev: [Option<f32>; 3]) -> [Option<f32>; 3] {
    let mut out = prev;
    let Some(mut rest) = t.strip_prefix(b"(") else {
        return out;
    };
    for (k, slot) in out.iter_mut().enumerate() {
        if k > 0 {
            match rest.strip_prefix(b",") {
                Some(r) => rest = r,
                None => break,
            }
        }
        match real_prefix(rest) {
            Some((v, n)) => {
                *slot = Some(v as f32);
                rest = &rest[n..];
            }
            None => break,
        }
    }
    out
}

/// One particle definition.
#[derive(Clone, Debug, PartialEq)]
pub struct Particle {
    pub ptype: PType,
    /// The first token of the start line (it begins with the type word).
    pub type_token: Vec<u8>,
    /// The name as written.
    pub name: Vec<u8>,
    /// The values set, by parameter (the keywords that set two values set two parameters, §4).
    pub values: BTreeMap<&'static str, Value>,
    /// Keyword lines applied (folded keywords, `end` excluded) and keyword lines ignored (not used by the type, or
    /// not a keyword).
    pub keywords_used: BTreeSet<String>,
    pub keywords_ignored: BTreeSet<String>,
    /// `beam`: whether the subtype selects a sinus beam.
    pub sinus: bool,
    /// `object`: whether the template was found (`None` when the definition names none).
    pub template_found: Option<bool>,
    /// B of the particle budget: the `birthrate` value as an unsigned integer (0 when not set).
    pub birthrate_b: u32,
    /// Whether the definition was closed by `end` (otherwise by the end of the file).
    pub ended: bool,
}

impl Particle {
    fn new(ptype: PType, type_token: &[u8], name: &[u8]) -> Particle {
        Particle {
            ptype,
            type_token: type_token.to_vec(),
            name: name.to_vec(),
            values: BTreeMap::new(),
            keywords_used: BTreeSet::new(),
            keywords_ignored: BTreeSet::new(),
            sinus: false,
            template_found: None,
            birthrate_b: 0,
            ended: false,
        }
    }

    fn int(&self, p: &str) -> Option<i32> {
        match self.values.get(p) {
            Some(Value::Int(v)) => Some(*v),
            Some(Value::Real(v)) => Some(*v as i32),
            _ => None,
        }
    }

    /// The particle budget: `maxparticles` when set and not 0, else the derived value; `None` when it is
    /// implementation-defined (`sparks`, `spurt`, a division by B = 0) or derived for no type (`rain magic ring`
    /// without `maxparticles`).
    pub fn max_particles(&self) -> Option<u32> {
        if let Some(m) = self.int("maxparticles").filter(|&m| m != 0) {
            return Some(m as u32);
        }
        let l = self.int("lifespan").unwrap_or(0) as u32;
        let b = self.birthrate_b;
        let div = || (b != 0).then(|| 2 * (l / b));
        match self.ptype {
            PType::Gas | PType::Fire | PType::Liquid | PType::Beam => {
                if l <= b {
                    Some(2)
                } else {
                    div()
                }
            }
            PType::Trail => {
                if l <= b {
                    Some(2)
                } else {
                    div().map(|v| v.min(300))
                }
            }
            PType::Flame | PType::Object => div(),
            PType::Shock | PType::Pad => Some(20),
            _ => None,
        }
    }

    fn apply(
        &mut self,
        keyword: &'static str,
        base: Kind,
        value: &[u8],
        templates: &TemplateTable,
    ) {
        let t = self.ptype;
        let kind = kind_for(keyword, base, t);
        let v = match kind {
            Kind::Name => Value::Name(value[..value.len().min(31)].to_vec()),
            Kind::Int => Value::Int(int_value(value)),
            Kind::Real => Value::Real(real32(value)),
            Kind::Hex => Value::Hex(hex_value(value)),
            Kind::Word => Value::Word(value.to_vec()),
            Kind::Vec3 => {
                let prev = match self.values.get(keyword) {
                    Some(Value::Vec3(p)) => *p,
                    _ => [None; 3],
                };
                let mut v = vec3(value, prev);
                if keyword == "rotvel" {
                    // (a, b, c): a about x, b about z, c about y; stored in axis order x, y, z.
                    let raw = vec3(value, [prev[0], prev[2], prev[1]]);
                    v = [raw[0], raw[2], raw[1]];
                }
                Value::Vec3(v)
            }
            Kind::End => return,
        };
        if keyword == "birthrate" {
            self.birthrate_b = match &v {
                Value::Int(i) => *i as u32,
                Value::Real(r) => *r as i64 as u32,
                _ => 0,
            };
        }
        if keyword == "subtype" {
            self.sinus = value.eq_ignore_ascii_case(b"sinus");
        }
        if keyword == "template" {
            self.template_found = Some(templates.contains(value));
        }
        let targets: &[&'static str] = match (keyword, t) {
            (
                "minspeed",
                PType::Gas | PType::Fire | PType::Flame | PType::Liquid | PType::Magic,
            ) => &["minspeed", "maxspeed"],
            ("speed", _) => &["minspeed", "maxspeed"],
            ("startsize", PType::Sparks | PType::Spurt) => &["minstartsize", "maxstartsize"],
            ("startsize", PType::Magic) => &["startsize", "endsize"],
            ("birthrate", PType::Sparks | PType::Spurt | PType::Magic) => {
                &["minbirthrate", "maxbirthrate"]
            }
            ("startcolor", PType::Ring | PType::Magic) => &["startcolor", "startcolormax"],
            ("endcolor", PType::Ring | PType::Magic) => &["endcolor", "endcolormax"],
            ("mingrowth", PType::Magic) => &["mingrowth", "maxgrowth"],
            ("minradius", PType::Magic) => &["minradius", "maxradius"],
            _ => &[],
        };
        if targets.is_empty() {
            self.values.insert(keyword, v);
        } else {
            for p in targets {
                self.values.insert(p, v.clone());
            }
        }
    }
}

/// A definition-start line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartLine {
    pub type_token: Vec<u8>,
    pub name: Vec<u8>,
    pub duplicate: bool,
}

/// The particle file.
#[derive(Clone, Debug, Default)]
pub struct Particles {
    pub definitions: Vec<Particle>,
    index: NameIndex,
    pub data_lines: usize,
    pub start_lines: Vec<StartLine>,
    pub unknown: Vec<Unknown>,
}

/// The data-line rule of §1: not starting with `;`, at least one token (WS4).
pub fn is_data_line(line: &[u8]) -> bool {
    line.first() != Some(&b';') && !tokens(line, Ws::Ws4).is_empty()
}

impl Particles {
    pub fn parse(bytes: &[u8], templates: &TemplateTable) -> Particles {
        let mut p = Particles::default();
        let mut open: Option<Particle> = None;
        for line in member_lines(bytes, LineRule::L510) {
            if !is_data_line(&line) {
                continue;
            }
            p.data_lines += 1;
            if p.definitions.len() >= MAX_DEFINITIONS {
                continue;
            }
            let t = tokens(&line, Ws::Ws4);
            let Some(def) = open.as_mut() else {
                match (type_of(t[0]), t.get(1)) {
                    (Some(ty), Some(name)) => {
                        let duplicate = p.index.contains(name);
                        p.start_lines.push(StartLine {
                            type_token: t[0].to_vec(),
                            name: name.to_vec(),
                            duplicate,
                        });
                        if duplicate {
                            p.unknown.push(Unknown::new(
                                name_text(name),
                                "definition start",
                                "duplicate name: definition not created",
                            ));
                        } else {
                            open = Some(Particle::new(ty, t[0], name));
                        }
                    }
                    _ => p.unknown.push(Unknown::new(
                        name_text(t[0]),
                        "outside a definition",
                        "line ignored",
                    )),
                }
                continue;
            };
            let word = name_text(t[0]);
            let Some((kw, kind)) = keyword_of(t[0]) else {
                def.keywords_ignored.insert(word.clone());
                p.unknown.push(Unknown::new(
                    word,
                    "keyword line",
                    "not a keyword: line ignored",
                ));
                continue;
            };
            if kind == Kind::End {
                def.ended = true;
                if let Some(d) = open.take() {
                    p.close(d);
                }
                continue;
            }
            let Some(value) = t.get(1) else {
                p.unknown
                    .push(Unknown::new(word, "keyword line", "no value: line ignored"));
                continue;
            };
            if !keywords_of(def.ptype).contains(&kw) {
                def.keywords_ignored.insert(word.clone());
                p.unknown.push(Unknown::new(
                    word,
                    "keyword line",
                    "keyword not used by the type: line ignored",
                ));
                continue;
            }
            def.keywords_used.insert(word);
            def.apply(kw, kind, value, templates);
        }
        if let Some(d) = open.take() {
            p.close(d);
        }
        p
    }

    fn close(&mut self, d: Particle) {
        self.index.insert(&d.name, self.definitions.len());
        self.definitions.push(d);
    }

    /// The definition of a name (ent_common §5).
    pub fn get(&self, name: &[u8]) -> Option<&Particle> {
        self.definitions.get(self.index.get(name)?)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }
}

/// The summary of §7: keyword shape over all data lines, plus `particles` and `particle_names_sha256`.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if is_data_line(&line) {
            shape.line(&tokens(&line, Ws::Ws4));
        }
    }
    let p = Particles::parse(bytes, &TemplateTable::new());
    let mut s = shape.finish();
    s.int("particles", p.start_lines.len());
    let mut lh = LineHash::new();
    for st in &p.start_lines {
        let (a, b) = (name_text(&st.type_token), name_text(&st.name));
        lh.item(&[LhField::Str(&a), LhField::Str(&b)]);
    }
    s.put("particle_names_sha256", SumValue::Str(lh.finish()));
    s
}
