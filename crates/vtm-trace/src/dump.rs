//! Neutral observation dump types.
//!
//! Every record of `dump.jsonl.gz`, every event of `streams/*.jsonl.gz` and `meta.json` has a serde type here. Numbers
//! that the spec rounds are rounded when serialised (positions, angles, health and stats to 1/1000, animation frames to
//! 1/100, audio volume and pan to 1/10000); [`crate::writer`] adds the canonical order and the canonical JSON text.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::json::{cmp_f64, cmp_opt_str, cmp_value, round_dec};

/// `header.format`.
pub const FORMAT: &str = "vtm-neutral-dump";
/// `header.version` and the stream line `version`.
pub const VERSION: u32 = 1;

/// Rounding serialisers. A non-finite value is written as `null`.
pub mod round {
    use serde::Serializer;

    use crate::json::round_dec;

    fn num<S: Serializer>(x: f64, d: usize, s: S) -> Result<S::Ok, S::Error> {
        if x.is_finite() {
            s.serialize_f64(round_dec(x, d))
        } else {
            s.serialize_none()
        }
    }

    fn opt<S: Serializer>(x: &Option<f64>, d: usize, s: S) -> Result<S::Ok, S::Error> {
        match x {
            Some(v) => num(*v, d, s),
            None => s.serialize_none(),
        }
    }

    fn vec<S: Serializer>(v: &[f64], d: usize, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(Some(v.len()))?;
        for x in v {
            if x.is_finite() {
                seq.serialize_element(&round_dec(*x, d))?;
            } else {
                seq.serialize_element(&Option::<f64>::None)?;
            }
        }
        seq.end()
    }

    /// 1/1000.
    pub fn r3<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
        num(*x, 3, s)
    }
    /// 1/100.
    pub fn r2<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
        num(*x, 2, s)
    }
    /// 1/10000.
    pub fn r4<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
        num(*x, 4, s)
    }
    /// Optional, 1/1000.
    pub fn opt_r3<S: Serializer>(x: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        opt(x, 3, s)
    }
    /// Optional, 1/10000.
    pub fn opt_r4<S: Serializer>(x: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        opt(x, 4, s)
    }
    /// A 3-vector, 1/1000.
    pub fn v3<S: Serializer>(x: &[f64; 3], s: S) -> Result<S::Ok, S::Error> {
        vec(x, 3, s)
    }
    /// An optional 3-vector, 1/1000.
    pub fn opt_v3<S: Serializer>(x: &Option<[f64; 3]>, s: S) -> Result<S::Ok, S::Error> {
        match x {
            Some(v) => vec(v, 3, s),
            None => s.serialize_none(),
        }
    }
}

/// Normalises an angle in degrees to [0, 360) after rounding to 1/1000 (so that 359.9996 becomes 0, not 360).
pub fn norm_angle(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let r = round_dec(x.rem_euclid(360.0), 3);
    if r >= 360.0 { 0.0 } else { r }
}

/// An orientation in degrees, as `CodexThing.GetOrientation` returns it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ori {
    pub pitch: f64,
    pub roll: f64,
    pub yaw: f64,
}

impl Serialize for Ori {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("Ori", 3)?;
        st.serialize_field("pitch", &norm_angle(self.pitch))?;
        st.serialize_field("roll", &norm_angle(self.roll))?;
        st.serialize_field("yaw", &norm_angle(self.yaw))?;
        st.end()
    }
}

/// A thing key: `player:<name>`, `scene:<stem>#<i>[@<n>]`, `spawn:<template>#<n>`, `save:<template>#<n>`.
/// `Ord` is the key order of §5.3.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ThingKey(pub String);

impl fmt::Display for ThingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The parts of a thing key that its order uses.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct KeyParts<'a> {
    kind: u8,
    name: &'a [u8],
    num: u64,
    inst: u64,
}

impl ThingKey {
    /// `player:<name>`.
    pub fn player(name: &str) -> Self {
        ThingKey(format!("player:{name}"))
    }
    /// `scene:<stem>#<index>`, with `@<instance>` for instance 2 and later.
    pub fn scene(stem: &str, index: u32, instance: u32) -> Self {
        if instance > 1 {
            ThingKey(format!("scene:{stem}#{index}@{instance}"))
        } else {
            ThingKey(format!("scene:{stem}#{index}"))
        }
    }
    /// `spawn:<template>#<ordinal>`.
    pub fn spawn(template: &str, ordinal: u32) -> Self {
        ThingKey(format!("spawn:{template}#{ordinal}"))
    }

    /// True for `spawn:` and `save:` keys (things with a `born` tick, matched as groups, §7.2).
    pub fn is_runtime(&self) -> bool {
        self.0.starts_with("spawn:") || self.0.starts_with("save:")
    }

    fn parts(&self) -> KeyParts<'_> {
        let s = self.0.as_str();
        let (kind, rest) = match s.split_once(':') {
            Some(("player", r)) => (0, r),
            Some(("scene", r)) => (1, r),
            Some(("spawn", r)) => (2, r),
            Some(("save", r)) => (3, r),
            _ => (4, s),
        };
        if kind == 0 {
            return KeyParts {
                kind,
                name: rest.as_bytes(),
                num: 0,
                inst: 0,
            };
        }
        let (name, tail) = rest.rsplit_once('#').unwrap_or((rest, ""));
        let (num, inst) = tail.split_once('@').unwrap_or((tail, "0"));
        KeyParts {
            kind,
            name: name.as_bytes(),
            num: num.parse().unwrap_or(0),
            inst: inst.parse().unwrap_or(0),
        }
    }
}

impl PartialOrd for ThingKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ThingKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts()
            .cmp(&other.parts())
            .then_with(|| self.0.cmp(&other.0))
    }
}

/// Key order for optional keys (`null` first).
pub fn cmp_opt_key(a: &Option<ThingKey>, b: &Option<ThingKey>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(y),
    }
}

macro_rules! name_enum {
    ($(#[$m:meta])* $name:ident { $($var:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $text)] $var),+ }
        impl $name {
            /// The name as written in the dump.
            pub fn as_str(self) -> &'static str { match self { $($name::$var => $text),+ } }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }
    };
}

name_enum!(
    /// Event stream names, declared in byte order of their names.
    StreamName { Dialogue = "dialogue", Files = "files", Natives = "natives", Sound = "sound", Ui = "ui", Video = "video" }
);
name_enum!(
    /// `producer.side`.
    Side { Original = "original", Clean = "clean" }
);
name_enum!(
    /// Thing category.
    Category {
        Actor = "actor", Armor = "armor", Container = "container", Explosion = "explosion", Item = "item",
        Player = "player", Projectile = "projectile", Prop = "prop", Region = "region", Weapon = "weapon",
    }
);
name_enum!(
    /// Checkpoint comparison profile.
    Profile { Exact = "exact", Outcome = "outcome" }
);
name_enum!(
    /// `end.status`.
    Status { Clean = "clean", Timeout = "timeout", Crash = "crash", Stall = "stall" }
);
name_enum!(
    /// Camera mode.
    CameraMode { Follow = "follow", Path = "path", Shot = "shot", Free = "free", Other = "other" }
);
name_enum!(
    /// Inventory location: `.nui` element names.
    InvLoc {
        InvInventory = "invinventory", SbQuickUse = "sbquickuse", VaultGrid = "vaultgrid",
        InvRightWeapon = "invrightweapon", InvRightArm = "invrightarm", InvRightHand = "invrighthand",
        InvLeftWeapon = "invleftweapon", InvLeftArm = "invleftarm", InvLeftHand = "invlefthand",
        InvBody = "invbody", InvHead = "invhead", InvNeck = "invneck", Container = "container",
    }
);
name_enum!(
    /// Event source.
    Src { Script = "script", Scenario = "scenario", Engine = "engine" }
);
name_enum!(
    /// Sound channel.
    Channel { TwoD = "2d", ThreeD = "3d", Stream = "stream" }
);
name_enum!(
    /// Dialogue event kind.
    LineKind { Line = "line", Offer = "offer", Pick = "pick" }
);
name_enum!(
    /// Pane event operation.
    PaneOp { Open = "open", Close = "close" }
);
name_enum!(
    /// Video event operation.
    VideoOp { Start = "start", End = "end" }
);
name_enum!(
    /// File open mode.
    OpenMode { R = "r", W = "w", Rw = "rw" }
);

/// `producer`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Producer {
    pub side: Side,
    /// Free text, never compared.
    pub build: String,
}

/// `header`; also the `header` of `meta.json` (without `k`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub scenario: String,
    pub scenario_sha256: String,
    pub producer: Producer,
    pub res: [u32; 2],
    pub bpp: u32,
    pub clock_step_ms: u32,
    pub streams: Vec<StreamName>,
    pub shots: bool,
    pub realtime_video: bool,
}

/// `checkpoint`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub cp: String,
    pub t: u64,
    pub lt: Option<u64>,
    pub game_ms: u64,
    pub chronicle: Option<String>,
    pub level: Option<String>,
    pub scene: Option<String>,
    pub profile: Profile,
    pub end: bool,
    /// Things per category; zero counts omitted.
    pub counts: BTreeMap<Category, u64>,
}

/// `anim` entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimEntry {
    pub clip: String,
    #[serde(serialize_with = "round::r2")]
    pub frame: f64,
    pub len: u32,
}

/// `effects` entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub name: String,
    pub level: i64,
}

/// The 19 `.npc` stats.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    #[serde(serialize_with = "round::r3")]
    pub strength: f64,
    #[serde(serialize_with = "round::r3")]
    pub dexterity: f64,
    #[serde(serialize_with = "round::r3")]
    pub stamina: f64,
    #[serde(serialize_with = "round::r3")]
    pub perception: f64,
    #[serde(serialize_with = "round::r3")]
    pub intelligence: f64,
    #[serde(serialize_with = "round::r3")]
    pub wits: f64,
    #[serde(serialize_with = "round::r3")]
    pub bloodpool: f64,
    #[serde(serialize_with = "round::r3")]
    pub blood: f64,
    #[serde(serialize_with = "round::r3")]
    pub humanity: f64,
    #[serde(serialize_with = "round::r3")]
    pub charisma: f64,
    #[serde(serialize_with = "round::r3")]
    pub manipulation: f64,
    #[serde(serialize_with = "round::r3")]
    pub appearance: f64,
    #[serde(serialize_with = "round::r3")]
    pub frenzy: f64,
    #[serde(serialize_with = "round::r3")]
    pub faith: f64,
    #[serde(serialize_with = "round::r3")]
    pub generation: f64,
    #[serde(serialize_with = "round::r3")]
    pub frenzyrating: f64,
    #[serde(serialize_with = "round::r3")]
    pub bloodrating: f64,
    #[serde(serialize_with = "round::r3")]
    pub manapool: f64,
    #[serde(serialize_with = "round::r3")]
    pub mana: f64,
}

/// Inventory entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvEntry {
    pub key: ThingKey,
    pub tmpl: String,
    pub count: u64,
    pub loc: InvLoc,
    pub cell: Option<[u32; 2]>,
    pub iflags: Vec<String>,
}

/// A thing. `cp` is set for `thing` records and absent for party members; the category-dependent
/// fields are `Some` exactly for the categories the schema requires them for (see [`Thing::check`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cp: Option<String>,
    pub key: ThingKey,
    pub cat: Category,
    pub tmpl: String,
    pub born: Option<u64>,
    #[serde(serialize_with = "round::v3")]
    pub pos: [f64; 3],
    pub ori: Ori,
    pub sector: Option<u32>,
    pub tflags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim: Option<Vec<AnimEntry>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "round::opt_r3"
    )]
    pub hp: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "round::opt_r3"
    )]
    pub hp_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aflags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<Effect>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<BTreeMap<String, i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inv: Option<Vec<InvEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iflags: Option<Vec<String>>,
}

impl Thing {
    /// Checks the category-dependent field rules of the schema; returns the first violation.
    pub fn check(&self) -> Result<(), String> {
        use Category::*;
        let living = matches!(self.cat, Actor | Player);
        let has_living = self.hp.is_some()
            && self.hp_max.is_some()
            && self.stats.is_some()
            && self.team.is_some()
            && self.aflags.is_some()
            && self.effects.is_some()
            && self.disc.is_some()
            && self.inv.is_some();
        if living && !has_living {
            return Err(format!("{}: actor/player fields missing", self.key));
        }
        if !matches!(self.cat, Actor | Player | Container)
            && (self.inv.is_some() || self.hp.is_some() || self.stats.is_some())
        {
            return Err(format!("{}: inv/hp/stats on a {}", self.key, self.cat));
        }
        if (self.cat == Player) != (self.name.is_some() && self.xp.is_some())
            || (self.cat != Player && (self.name.is_some() || self.xp.is_some()))
        {
            return Err(format!("{}: name/xp only and always on players", self.key));
        }
        let itemish = matches!(self.cat, Item | Weapon | Armor);
        if itemish != (self.count.is_some() && self.iflags.is_some())
            || (!itemish && (self.count.is_some() || self.iflags.is_some()))
        {
            return Err(format!(
                "{}: count/iflags only and always on items",
                self.key
            ));
        }
        if self.cat == Container && self.inv.as_ref().is_none_or(|v| !v.is_empty()) {
            return Err(format!("{}: container inv must be []", self.key));
        }
        if self.key.is_runtime() != self.born.is_some() {
            return Err(format!(
                "{}: born must be set exactly for spawn:/save: keys",
                self.key
            ));
        }
        Ok(())
    }

    /// Sorts the thing's lists into canonical order.
    pub fn canonicalise(&mut self) {
        sort_strings(&mut self.tflags);
        if let Some(v) = &mut self.aflags {
            sort_strings(v);
        }
        if let Some(v) = &mut self.iflags {
            sort_strings(v);
        }
        if let Some(a) = &mut self.anim {
            a.sort_by(|x, y| {
                x.clip
                    .as_bytes()
                    .cmp(y.clip.as_bytes())
                    .then(cmp_f64(round_dec(x.frame, 2), round_dec(y.frame, 2)))
            });
        }
        if let Some(e) = &mut self.effects {
            e.sort_by(|x, y| {
                x.name
                    .as_bytes()
                    .cmp(y.name.as_bytes())
                    .then(x.level.cmp(&y.level))
            });
        }
        if let Some(inv) = &mut self.inv {
            for e in inv.iter_mut() {
                sort_strings(&mut e.iflags);
            }
            inv.sort_by(|a, b| {
                a.loc
                    .as_str()
                    .cmp(b.loc.as_str())
                    .then_with(|| a.tmpl.as_bytes().cmp(b.tmpl.as_bytes()))
                    .then_with(|| a.cell.cmp(&b.cell))
                    .then(a.count.cmp(&b.count))
                    .then_with(|| a.key.cmp(&b.key))
            });
        }
    }
}

/// Byte-wise sort of a string list.
pub fn sort_strings(v: &mut [String]) {
    v.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
}

/// `party`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    pub cp: String,
    pub slots: [Option<ThingKey>; 4],
    pub members: Vec<Thing>,
}

/// `money`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Money {
    pub cp: String,
    pub gold: i64,
}

/// Shop stock entry; exactly one of `tmpl` and `treasure` is set; `price` is always null in version 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockEntry {
    pub tmpl: Option<String>,
    pub treasure: Option<String>,
    pub count: u64,
    pub price: (),
}

/// `shop`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shop {
    pub cp: String,
    pub store: String,
    pub owner: Option<ThingKey>,
    pub customer: Option<ThingKey>,
    #[serde(serialize_with = "round::r3")]
    pub buy: f64,
    #[serde(serialize_with = "round::r3")]
    pub sell: f64,
    pub stock: Vec<StockEntry>,
}

impl Shop {
    /// Sorts `stock` by `tmpl`, `treasure`, `count`, `price`.
    pub fn canonicalise(&mut self) {
        self.stock.sort_by(|a, b| {
            cmp_opt_str(&a.tmpl, &b.tmpl)
                .then_with(|| cmp_opt_str(&a.treasure, &b.treasure))
                .then(a.count.cmp(&b.count))
        });
    }
}

/// Quest item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestItem {
    pub i: u32,
    pub complete: bool,
    pub hidden: bool,
}

/// `quest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    pub cp: String,
    pub quest: String,
    pub complete: bool,
    pub items: Vec<QuestItem>,
}

/// `camera`; `path` is always null in version 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub cp: String,
    #[serde(serialize_with = "round::v3")]
    pub pos: [f64; 3],
    pub ori: Ori,
    pub mode: CameraMode,
    pub target: Option<ThingKey>,
    pub path: (),
}

/// `ui`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ui {
    pub cp: String,
    pub panes: Vec<String>,
    pub conversation: Option<String>,
}

/// `shot`; `gamma_file` is always null in version 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub cp: String,
    pub file: Option<String>,
    pub gamma_file: (),
    pub w: u32,
    pub h: u32,
    pub taken: bool,
    pub sha256: Option<String>,
}

/// A file inventory entry (`save.files`, `meta.files`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// `save`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    pub cp: String,
    pub dir: String,
    pub files: Vec<FileEntry>,
}

/// `loaded` (§5.12; emission, `res`, kinds and summaries by loaded data revision 2, see [`crate::loaded`]).
/// `summary` maps the kind's field names to their values; [`Loaded::check`] validates it against the kind's table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loaded {
    pub res: String,
    pub kind: String,
    pub bytes: u64,
    pub sha256: String,
    pub first_cp: Option<String>,
    pub summary: BTreeMap<String, Value>,
}

/// `end`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    pub status: Status,
    pub t: u64,
    pub records: u64,
}

/// One line of `dump.jsonl`. (A transient per-line value; the size difference to the `thing` variant does not
/// matter.)
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum DumpLine {
    Header(Header),
    Checkpoint(Checkpoint),
    Thing(Thing),
    Party(Party),
    Money(Money),
    Shop(Shop),
    Quest(Quest),
    Camera(Camera),
    Ui(Ui),
    Shot(Shot),
    Save(Save),
    Loaded(Loaded),
    End(End),
}

impl DumpLine {
    /// The record kind (`k`).
    pub fn kind(&self) -> &'static str {
        match self {
            DumpLine::Header(_) => "header",
            DumpLine::Checkpoint(_) => "checkpoint",
            DumpLine::Thing(_) => "thing",
            DumpLine::Party(_) => "party",
            DumpLine::Money(_) => "money",
            DumpLine::Shop(_) => "shop",
            DumpLine::Quest(_) => "quest",
            DumpLine::Camera(_) => "camera",
            DumpLine::Ui(_) => "ui",
            DumpLine::Shot(_) => "shot",
            DumpLine::Save(_) => "save",
            DumpLine::Loaded(_) => "loaded",
            DumpLine::End(_) => "end",
        }
    }
}

/// A reference in a native call. `null` references are `Option::None` where a ref is allowed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Ref {
    /// `{"thing": <key>}`, or `{"thing": "?"}` for a thing that no longer exists.
    Thing(ThingRef),
    /// `{"script": <class>, "on": <key or null>}`.
    Script(ScriptRef),
    /// `{"quest": <stem>}`.
    Quest(QuestRef),
}

/// `{"thing": ...}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThingRef {
    pub thing: String,
}

/// `{"script": ..., "on": ...}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptRef {
    pub script: String,
    pub on: Option<ThingKey>,
}

/// `{"quest": ...}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestRef {
    pub quest: String,
}

/// A Codex native argument or result value.
#[derive(Clone, Debug, PartialEq)]
pub enum NativeValue {
    /// A null reference or null `String`.
    Null,
    Bool(bool),
    /// `int`, `short`, `byte`, `char` (and integer tokens in general).
    Int(i64),
    /// `float` / `double`; written as the shortest `%g` spelling (see [`crate::json::NumStyle::General`]). Use
    /// [`NativeValue::from_f32`] for a Java `float`.
    Float(f64),
    Str(String),
    Array(Vec<NativeValue>),
    Ref(Ref),
}

impl NativeValue {
    /// A Java `float`, stored as its shortest decimal.
    pub fn from_f32(x: f32) -> Self {
        NativeValue::Float(crate::json::f32_shortest(x))
    }

    /// Converts to a JSON value.
    pub fn to_value(&self) -> Value {
        match self {
            NativeValue::Null => Value::Null,
            NativeValue::Bool(b) => Value::Bool(*b),
            NativeValue::Int(i) => Value::from(*i),
            NativeValue::Float(x) => {
                serde_json::Number::from_f64(*x).map_or(Value::Null, Value::Number)
            }
            NativeValue::Str(s) => Value::String(s.clone()),
            NativeValue::Array(a) => Value::Array(a.iter().map(NativeValue::to_value).collect()),
            NativeValue::Ref(r) => serde_json::to_value(r).unwrap_or(Value::Null),
        }
    }

    /// Converts from a JSON value: integer tokens become `Int`, other numbers `Float`, objects refs.
    pub fn from_value(v: Value) -> Result<Self, String> {
        Ok(match v {
            Value::Null => NativeValue::Null,
            Value::Bool(b) => NativeValue::Bool(b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    NativeValue::Int(i)
                } else if n.is_u64() {
                    return Err(format!("integer out of range: {n}"));
                } else {
                    NativeValue::Float(n.as_f64().unwrap_or(0.0))
                }
            }
            Value::String(s) => NativeValue::Str(s),
            Value::Array(a) => NativeValue::Array(
                a.into_iter()
                    .map(NativeValue::from_value)
                    .collect::<Result<_, _>>()?,
            ),
            o @ Value::Object(_) => {
                NativeValue::Ref(serde_json::from_value(o).map_err(|e| e.to_string())?)
            }
        })
    }
}

impl Serialize for NativeValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

impl<'de> Deserialize<'de> for NativeValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        NativeValue::from_value(Value::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// `{"k":"stream"}`: the first line of every stream file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamHead {
    pub name: StreamName,
    pub version: u32,
}

/// Sound `start`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundStart {
    pub t: u64,
    pub src: Src,
    pub inst: u64,
    pub ch: Channel,
    pub name: String,
    pub res: Option<String>,
    #[serde(serialize_with = "round::r4")]
    pub vol: f64,
    #[serde(serialize_with = "round::r4")]
    pub pan: f64,
    pub rate: u32,
    pub loops: u32,
    #[serde(serialize_with = "round::opt_v3")]
    pub pos: Option<[f64; 3]>,
    pub by: Option<ThingKey>,
}

/// Sound `set`: only the changed fields non-null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundSet {
    pub t: u64,
    pub src: Src,
    pub inst: u64,
    #[serde(serialize_with = "round::opt_r4")]
    pub vol: Option<f64>,
    #[serde(serialize_with = "round::opt_r4")]
    pub pan: Option<f64>,
    pub rate: Option<u32>,
    #[serde(serialize_with = "round::opt_v3")]
    pub pos: Option<[f64; 3]>,
}

/// Sound `stop` / `end`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundInst {
    pub t: u64,
    pub src: Src,
    pub inst: u64,
}

/// Sound `listener`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listener {
    pub t: u64,
    pub src: Src,
    #[serde(serialize_with = "round::v3")]
    pub pos: [f64; 3],
    #[serde(serialize_with = "round::v3")]
    pub fwd: [f64; 3],
    #[serde(serialize_with = "round::v3")]
    pub up: [f64; 3],
}

/// `out` entry of a native call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutArg {
    pub i: u32,
    pub v: Vec<NativeValue>,
}

/// Native `call`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub t: u64,
    pub src: Src,
    pub cls: String,
    pub m: String,
    #[serde(rename = "self")]
    pub this: Option<Ref>,
    pub args: Vec<NativeValue>,
    pub ret: NativeValue,
    pub out: Vec<OutArg>,
}

/// Dialogue `line`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub t: u64,
    pub src: Src,
    pub kind: LineKind,
    pub conv: Option<String>,
    pub event: Option<String>,
    pub key: String,
    pub speaker: Option<String>,
    pub by: Option<ThingKey>,
    pub voice: Option<String>,
}

/// UI `pane`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaneEvent {
    pub t: u64,
    pub src: Src,
    pub op: PaneOp,
    pub pane: String,
}

/// `video`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoEvent {
    pub t: u64,
    pub src: Src,
    pub op: VideoOp,
    pub file: String,
    pub w: u32,
    pub h: u32,
    pub frames: Option<u64>,
}

/// Files `open`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenEvent {
    pub t: u64,
    pub src: Src,
    pub res: String,
    pub mode: OpenMode,
    pub ok: bool,
}

/// One event of any stream. The stream an event belongs to follows from its kind ([`Event::stream`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Event {
    Start(SoundStart),
    Set(SoundSet),
    Stop(SoundInst),
    End(SoundInst),
    Listener(Listener),
    Call(Call),
    Line(Line),
    Pane(PaneEvent),
    Video(VideoEvent),
    Open(OpenEvent),
}

impl Event {
    /// The stream this event is written to.
    pub fn stream(&self) -> StreamName {
        match self {
            Event::Start(_)
            | Event::Set(_)
            | Event::Stop(_)
            | Event::End(_)
            | Event::Listener(_) => StreamName::Sound,
            Event::Call(_) => StreamName::Natives,
            Event::Line(_) => StreamName::Dialogue,
            Event::Pane(_) => StreamName::Ui,
            Event::Video(_) => StreamName::Video,
            Event::Open(_) => StreamName::Files,
        }
    }

    /// The event tick.
    pub fn t(&self) -> u64 {
        match self {
            Event::Start(e) => e.t,
            Event::Set(e) => e.t,
            Event::Stop(e) | Event::End(e) => e.t,
            Event::Listener(e) => e.t,
            Event::Call(e) => e.t,
            Event::Line(e) => e.t,
            Event::Pane(e) => e.t,
            Event::Video(e) => e.t,
            Event::Open(e) => e.t,
        }
    }
}

/// `checkpoints` entry of `meta.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckpointTick {
    pub cp: String,
    pub t: u64,
}

/// Noisy field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoiseField {
    pub path: String,
    pub values: Vec<Value>,
}

/// `meta.noise` (golden only).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Noise {
    pub fields: Vec<NoiseField>,
    pub streams: BTreeMap<StreamName, u64>,
    pub shots: Vec<String>,
}

/// `meta.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub header: Header,
    pub status: Status,
    pub checkpoints: Vec<CheckpointTick>,
    pub files: Vec<FileEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub golden_runs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise: Option<Noise>,
}

/// Order of two JSON values by the spec's value order (re-exported for producers' sort keys).
pub fn value_order(a: &Value, b: &Value) -> Ordering {
    cmp_value(a, b)
}
