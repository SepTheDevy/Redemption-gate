//! Motion set files `.nms`.
//!
//! [`parse`] applies the line rules of §3 and §4 to the lines of a file (read with [`crate::text`]): motion entries,
//! attachment points and mouth shapes; every other line is ignored. Nothing fails the load
//! except a file that cannot be opened. [`MotionSet::run`] gives the entries a request for a motion chooses
//! from. [`summary`] gives the `nms` loaded-data summary.

pub mod summary;

use crate::text::{self, int_word, real_at, words};

/// The 257 body motion keys; the identity of a key is its index plus 1.
pub const BODY_KEYS: [&str; 257] = [
    "walk",
    "walk_onehand",
    "walk_axe2",
    "walk_sword2",
    "walk_polearm",
    "walk_gun",
    "walk_gun2",
    "walk_bow",
    "walk_shotgun",
    "walk_crossbow",
    "walk_rocket",
    "walk_chainsaw",
    "walk_chaingun",
    "walk_util",
    "walk_util_onehand",
    "walk_util_gun",
    "run",
    "run_onehand",
    "run_axe2",
    "run_sword2",
    "run_polearm",
    "run_gun",
    "run_gun2",
    "run_bow",
    "run_shotgun",
    "run_crossbow",
    "run_rocket",
    "run_chainsaw",
    "run_chaingun",
    "run_util",
    "run_util_onehand",
    "run_util_gun",
    "stand",
    "stand_onehand",
    "stand_axe2",
    "stand_sword2",
    "stand_polearm",
    "stand_gun",
    "stand_gun2",
    "stand_bow",
    "stand_shotgun",
    "stand_crossbow",
    "stand_rocket",
    "stand_chainsaw",
    "stand_chaingun",
    "stand_util",
    "stand_util_onehand",
    "stand_util_gun",
    "idle",
    "idle_onehand",
    "idle_axe2",
    "idle_sword2",
    "idle_polearm",
    "idle_gun",
    "idle_gun2",
    "idle_bow",
    "idle_shotgun",
    "idle_crossbow",
    "idle_rocket",
    "idle_chainsaw",
    "idle_chaingun",
    "idle_util",
    "idle_util_onehand",
    "idle_util_gun",
    "claw",
    "swordslash",
    "swordslash2",
    "swordthrust",
    "swordthrust2",
    "bluntbash",
    "bluntbash2",
    "bow",
    "crossbow",
    "daggerstab",
    "daggercut",
    "swing",
    "pistol",
    "rifleaimed",
    "shotgun",
    "machinegun",
    "rocket",
    "stake",
    "throw",
    "polethrust",
    "poleslash",
    "bluntslash",
    "bluntslash2",
    "clawspecial",
    "punch",
    "chainsaw",
    "toss",
    "uzi",
    "flamethrower",
    "chaingun",
    "util_swordslash",
    "util_swordthrust",
    "util_bluntbash",
    "util_daggerstab",
    "util_daggercut",
    "util_swing",
    "util_pistol",
    "util_stake",
    "util_throw",
    "util_bluntslash",
    "util_punch",
    "util_toss",
    "util_uzi",
    "block1h",
    "block2h",
    "parry1h",
    "parry2h",
    "shield",
    "duck",
    "damagelight",
    "damagemed",
    "damageheavy",
    "talk",
    "listen",
    "feed",
    "embraced",
    "deathquick",
    "deathslow",
    "deathdramatic",
    "deahtsun",
    "deathstaked",
    "deathclawed",
    "create",
    "feeding",
    "draining",
    "feedrelease",
    "feederdrained",
    "deathdrained",
    "feedreleased",
    "feedwrist",
    "embracedwrist",
    "feedingwrist",
    "drainingwrist",
    "feedreleasewrist",
    "feedreleasedwrist",
    "special1",
    "special2",
    "special3",
    "special4",
    "special5",
    "spell",
    "handsspell",
    "throwspell",
    "spitspell",
    "awaken",
    "unstake",
    "unstaked",
    "gesture1",
    "gesture2",
    "gesture3",
    "gesture4",
    "gesture5",
    "action1",
    "action2",
    "action3",
    "action4",
    "action5",
    "action6",
    "action7",
    "action8",
    "action9",
    "action10",
    "confused",
    "crouch",
    "dodge",
    "dodge_onehand",
    "dodge_axe2",
    "dodge_sword2",
    "dodge_polearm",
    "dodge_gun",
    "dodge_gun2",
    "dodge_bow",
    "dodge_shotgun",
    "dodge_crossbow",
    "dodge_rocket",
    "dodge_chainsaw",
    "dodge_chaingun",
    "dodge_util",
    "dodge_util_onehand",
    "dodge_util_gun",
    "special6",
    "special7",
    "special8",
    "special9",
    "special10",
    "gesture6",
    "gesture7",
    "gesture8",
    "gesture9",
    "gesture10",
    "limp",
    "limp_onehand",
    "limp_axe2",
    "limp_sword2",
    "limp_polearm",
    "limp_gun",
    "limp_gun2",
    "limp_bow",
    "limp_shotgun",
    "limp_crossbow",
    "limp_rocket",
    "limp_chainsaw",
    "limp_chaingun",
    "limp_util",
    "limp_util_onehand",
    "limp_util_gun",
    "special11",
    "special12",
    "special13",
    "special14",
    "special15",
    "special16",
    "special17",
    "special18",
    "special19",
    "special20",
    "hurt",
    "hurt_onehand",
    "hurt_axe2",
    "hurt_sword2",
    "hurt_polearm",
    "hurt_gun",
    "hurt_gun2",
    "hurt_bow",
    "hurt_shotgun",
    "hurt_crossbow",
    "hurt_rocket",
    "hurt_chainsaw",
    "hurt_chaingun",
    "frenzy",
    "humanitylost",
    "feedfailed",
    "throw1",
    "throw2",
    "throw3",
    "throw4",
    "throw5",
    "thrown1",
    "thrown2",
    "thrown3",
    "thrown4",
    "thrown5",
    "throwmiss",
    "standup",
    "turnleft",
    "turnright",
    "special21",
    "special22",
    "special23",
    "special24",
    "special25",
    "staked",
    "hidden",
];

/// The 8 head keys; head key i shares the identity i + 1 with body key i.
pub const HEAD_KEYS: [&str; 8] = [
    "head_idle",
    "head_hurt",
    "head_torpor",
    "head_feed",
    "head_staked",
    "head_frenzy",
    "head_impact",
    "head_bite",
];

/// The 43 attachment-point names; the identity of a name is its index plus 1.
pub const ATTACH_NAMES: [&str; 43] = [
    "Root",
    "LHip",
    "LKnee",
    "LAnkle",
    "LFoot",
    "RHip",
    "RKnee",
    "RAnkle",
    "RFoot",
    "BTunic1",
    "BTunic2",
    "BTunic3",
    "FTunic1",
    "FTunic2",
    "Back1",
    "Back2",
    "Chest",
    "Neck",
    "Head",
    "Helmet",
    "Jaw",
    "RShoulder",
    "RElbow",
    "RWrist",
    "RFingers",
    "Weapon",
    "LShoulder",
    "LElbow",
    "LWrist",
    "LFingers",
    "Shield",
    "MCape1",
    "Scabbard",
    "User0",
    "User1",
    "User2",
    "User3",
    "User4",
    "User5",
    "User6",
    "User7",
    "User8",
    "User9",
];

/// At most this many motion entries and attachment points per file are kept.
pub const MAX_ENTRIES: usize = 258;
pub const MAX_ATTACH: usize = 44;

/// The flag words of a motion entry.
pub const FLAG_WORDS: [&str; 11] = [
    "noloop",
    "endpause",
    "endtag",
    "fidget",
    "nofadein",
    "variable",
    "special",
    "movespeed",
    "highpriority",
    "lowpriority",
    "nofadeout",
];

/// Motion flags: bit i is flag word i of [`FLAG_WORDS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionFlags(pub u16);

impl MotionFlags {
    pub fn has(self, word: &str) -> bool {
        FLAG_WORDS
            .iter()
            .position(|w| *w == word)
            .is_some_and(|i| self.0 & (1 << i) != 0)
    }

    /// The flag word of a word, if it is one.
    pub fn bit_of(word: &[u8]) -> Option<u16> {
        FLAG_WORDS
            .iter()
            .position(|w| w.as_bytes().eq_ignore_ascii_case(word))
            .map(|i| 1 << i)
    }
}

/// A motion entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MotionEntry {
    /// The motion identity, 1..257.
    pub id: u16,
    /// Whether the key was a head key.
    pub head: bool,
    /// The key as written.
    pub key: Vec<u8>,
    /// The animation name as written.
    pub animation: Vec<u8>,
    pub flags: MotionFlags,
    /// The words after the animation name, as written (flag words and ignored words).
    pub words: Vec<Vec<u8>>,
}

impl MotionEntry {
    /// The clip name requested for the entry: `.nad` appended when the file-name part has no extension.
    pub fn clip_name(&self) -> Vec<u8> {
        crate::archive::ext::append(&self.animation, b"nad")
    }
}

/// An attachment point.
#[derive(Clone, Debug, PartialEq)]
pub struct Attach {
    /// The attachment identity, 1..43.
    pub id: u8,
    /// The name as written.
    pub name: Vec<u8>,
    /// The model bone index that plays this role.
    pub bone: i32,
    pub offset: [f32; 3],
}

/// A mouth shape: the stored value (mod 256) and vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouth {
    pub value: u8,
    pub vector: [f32; 3],
    /// Whether a line stored the vector.
    pub vector_stored: bool,
}

/// What became of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Comment,
    Empty,
    Motion,
    Attach,
    Mouth,
    /// A data line the reader drops (unknown first word, missing arguments, unknown names, limits).
    Ignored,
}

/// A motion set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotionSet {
    pub entries: Vec<MotionEntry>,
    pub attach: Vec<Attach>,
    /// Shapes `a` .. `i`; `None` when no valid line set the shape.
    pub mouths: [Option<Mouth>; 9],
    /// Mouth lines with a valid shape word (their value is stored).
    pub mouth_rows: usize,
    /// Mouth lines that stored their vector.
    pub mouth_vectors: usize,
    /// Lines whose first word is neither `tag`, `mouth` nor a motion key.
    pub unknown_lines: usize,
}

/// The identity of a motion key (body or head), compared without regard to case.
pub fn motion_id(word: &[u8]) -> Option<(u16, bool)> {
    if let Some(i) = BODY_KEYS
        .iter()
        .position(|k| k.as_bytes().eq_ignore_ascii_case(word))
    {
        return Some((i as u16 + 1, false));
    }
    HEAD_KEYS
        .iter()
        .position(|k| k.as_bytes().eq_ignore_ascii_case(word))
        .map(|i| (i as u16 + 1, true))
}

/// The identity of an attachment-point name, compared without regard to case.
pub fn attach_id(word: &[u8]) -> Option<u8> {
    ATTACH_NAMES
        .iter()
        .position(|k| k.as_bytes().eq_ignore_ascii_case(word))
        .map(|i| i as u8 + 1)
}

/// A vector word `(x,y,z)`: the three reals when all three convert, else `None`.
pub fn vector_word(w: &[u8]) -> Option<[f32; 3]> {
    let mut rest = w.strip_prefix(b"(")?;
    let mut out = [0.0f32; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        if i > 0 {
            rest = rest.strip_prefix(b",")?;
        }
        let (v, n) = real_at(rest)?;
        *slot = v;
        rest = &rest[n..];
    }
    Some(out)
}

/// Classifies a line: a comment when its first byte is `;`, empty when it has no words.
pub fn line_kind_basic(line: &[u8]) -> Option<LineKind> {
    if line.first() == Some(&b';') {
        return Some(LineKind::Comment);
    }
    if words(line).is_empty() {
        return Some(LineKind::Empty);
    }
    None
}

/// True for a data line: neither a comment nor empty.
pub fn is_data_line(line: &[u8]) -> bool {
    line_kind_basic(line).is_none()
}

impl MotionSet {
    /// Applies one line and tells what became of it.
    pub fn apply_line(&mut self, line: &[u8]) -> LineKind {
        if let Some(k) = line_kind_basic(line) {
            return k;
        }
        let w = words(line);
        let first = w[0];
        if first.eq_ignore_ascii_case(b"tag") {
            return self.apply_tag(&w[1..]);
        }
        if first.eq_ignore_ascii_case(b"mouth") {
            return self.apply_mouth(&w[1..]);
        }
        let Some((id, head)) = motion_id(first) else {
            self.unknown_lines += 1;
            return LineKind::Ignored;
        };
        let Some(animation) = w.get(1) else {
            return LineKind::Ignored;
        };
        if self.entries.len() >= MAX_ENTRIES {
            return LineKind::Ignored;
        }
        let flags = w[2..]
            .iter()
            .filter_map(|f| MotionFlags::bit_of(f))
            .fold(0, |a, b| a | b);
        self.entries.push(MotionEntry {
            id,
            head,
            key: first.to_vec(),
            animation: animation.to_vec(),
            flags: MotionFlags(flags),
            words: w[2..].iter().map(|x| x.to_vec()).collect(),
        });
        LineKind::Motion
    }

    fn apply_tag(&mut self, w: &[&[u8]]) -> LineKind {
        let (Some(name), Some(index)) = (w.first(), w.get(1)) else {
            return LineKind::Ignored;
        };
        let Some(id) = attach_id(name) else {
            return LineKind::Ignored;
        };
        let offset = match w.len() {
            2 => [0.0; 3],
            3 | 4 => return LineKind::Ignored,
            _ => [
                text::real_word(w[2]),
                text::real_word(w[3]),
                text::real_word(w[4]),
            ],
        };
        if self.attach.len() >= MAX_ATTACH {
            return LineKind::Ignored;
        }
        self.attach.push(Attach {
            id,
            name: name.to_vec(),
            bone: int_word(index),
            offset,
        });
        LineKind::Attach
    }

    fn apply_mouth(&mut self, w: &[&[u8]]) -> LineKind {
        let Some(shape) = w.first().and_then(|s| s.first()) else {
            return LineKind::Ignored;
        };
        let shape = shape.to_ascii_lowercase();
        if !(b'a'..=b'i').contains(&shape) {
            return LineKind::Ignored;
        }
        self.mouth_rows += 1;
        let m = self.mouths[usize::from(shape - b'a')].get_or_insert_with(Mouth::default);
        m.value = w.get(1).map_or(0, |v| int_word(v) as u8);
        if let Some(v) = w.get(2).and_then(|v| vector_word(v)) {
            m.vector = v;
            m.vector_stored = true;
            self.mouth_vectors += 1;
        }
        LineKind::Mouth
    }

    /// The bone index of an attachment point, -1 when the set does not define it (the first line counts).
    pub fn attach_bone(&self, id: u8) -> i32 {
        self.attach
            .iter()
            .find(|a| a.id == id)
            .map_or(-1, |a| a.bone)
    }

    /// The entries a request for motion `id` chooses from: for an alternative request the first `special`
    /// entry with the identity (if any); otherwise the first entry with the identity followed by the directly
    /// adjacent entries with that identity that are not `special`. Empty when the set has no entry for `id`.
    pub fn run(&self, id: u16, alternative: bool) -> &[MotionEntry] {
        if alternative
            && let Some(i) = self
                .entries
                .iter()
                .position(|e| e.id == id && e.flags.has("special"))
        {
            return &self.entries[i..i + 1];
        }
        let Some(start) = self.entries.iter().position(|e| e.id == id) else {
            return &[];
        };
        let len = 1 + self.entries[start + 1..]
            .iter()
            .take_while(|e| e.id == id && !e.flags.has("special"))
            .count();
        &self.entries[start..start + len]
    }
}

/// Builds a motion set from the lines of a file.
pub fn parse(lines: &[Vec<u8>]) -> MotionSet {
    let mut set = MotionSet::default();
    for line in lines {
        set.apply_line(line);
    }
    set
}

/// The cache key of a set request: the requested name, compared without regard to case.
pub fn cache_key(requested: &[u8]) -> Vec<u8> {
    requested.to_ascii_lowercase()
}
