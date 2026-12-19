//! The main file `!main.nsg`: head, chronicle, chronicle flags, quests, chronicle scripts, teleporters,
//! clock, id counters, shops and party.

use super::SaveError;
use super::io::{Name32, Name120, Name128, Reader, Writer};
use super::script::{ScriptBlock, ScriptDataLen, ScriptOwner};
use super::thing::{Ctx, ThingRecord, read_pairs, write_pairs};

pub const MARK_CHRONICLE: u32 = 2;
pub const MARK_FLAG_BITS: u32 = 3;
pub const MARK_QUESTS: u32 = 4;
pub const MARK_QUEST: u32 = 5;
pub const MARK_QUEST_ITEM: u32 = 6;
pub const MARK_CHRONICLE_SCRIPTS: u32 = 7;
pub const MARK_TELEPORTERS: u32 = 8;
pub const MARK_CLOCK: u32 = 9;
pub const MARK_NEXT_THING: u32 = 10;
pub const MARK_NEXT_SCRIPT: u32 = 11;
pub const MARK_PARTY: u32 = 12;
pub const MARK_NEXT_TREASURE: u32 = 14;
pub const MARK_SHOPS: u32 = 15;
pub const MARK_TREASURE: u32 = 16;
pub const MARK_NEXT_EFFECT: u32 = 17;

/// The magic at offset 120: "NSG" and a zero.
pub const MAGIC: [u8; 4] = *b"NSG\0";
/// The only accepted version.
pub const VERSION: u32 = 5;
/// Teleporter records in every file.
pub const TELEPORTERS: u32 = 16;
/// Words of the clock section.
pub const CLOCK_WORDS: usize = 18;
/// Upper bound of list counts (a guard against damaged files).
const MAX_LIST: u32 = 1 << 16;

/// Location flag bit "resident", written as it is and cleared when read.
pub const LOCATION_RESIDENT: u32 = 0x10_0000;

/// One exit of a location record: flag word, target location (−1 = none), arrival entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExitRecord {
    pub flags: u32,
    pub target: i32,
    pub entry: i32,
}

/// One location of the chronicle section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocationRecord {
    pub flags: u32,
    pub name: Name128,
    pub level: Name32,
    pub scene: Name32,
    pub map_pane: Name32,
    pub map_marker: Name32,
    pub word: u32,
    pub exits: Vec<ExitRecord>,
}

/// The chronicle section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChronicleSection {
    pub file: Name32,
    /// 1 in every file.
    pub active: u32,
    pub flags: u32,
    pub current: i32,
    pub portal: (i32, i32),
    pub revive: (i32, i32),
    /// A name field that holds no name: its first byte carries chronicle bit 1024 (0x01 set, 0x00 clear), the other
    /// 31 bytes are 0.
    pub bit_1024_field: Name32,
    pub locations: Vec<LocationRecord>,
    pub manifest: Name32,
}

impl ChronicleSection {
    /// Chronicle bit 1024: set when the first byte of the empty name field is not 0 (D on
    /// reading, save §3.2).
    pub fn bit_1024(&self) -> bool {
        self.bit_1024_field.0[0] != 0
    }

    /// Store chronicle bit 1024 in the empty name field: byte 0x01 when set, all 32 bytes 0 when clear.
    pub fn set_bit_1024(&mut self, on: bool) {
        self.bit_1024_field = Name32::default();
        self.bit_1024_field.0[0] = u8::from(on);
    }
}

/// A quest item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestItemRecord {
    pub name: Name32,
    pub description_key: Name32,
    pub flags: u32,
    pub value: i32,
    pub icon: Name32,
    pub steps: u32,
    pub current_step: u32,
}

/// A quest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestRecord {
    pub slot: u32,
    pub name: Name32,
    pub title_key: Name32,
    pub description_key: Name32,
    pub number: u32,
    pub flags: u32,
    pub value: i32,
    pub icon: Name32,
    pub word: u32,
    pub items: Vec<QuestItemRecord>,
}

/// A chronicle script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChronicleScript {
    pub class: Name32,
    pub block: ScriptBlock,
}

/// A teleporter record: destination location, destination thing, source location, source thing, flag
/// word, actor thing, expiry game time.
pub type Teleporter = [i32; 7];

/// A treasure record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreasureRecord {
    /// The first is the treasure serial.
    pub numbers: [u32; 13],
    pub names: [Name32; 3],
    pub template: Name32,
    pub icon: Option<(Name32, u32)>,
    pub restrictions: Vec<(u32, u32)>,
    /// Effect name, level, value, duration, instance id.
    pub effects: Vec<(Name32, [u32; 4])>,
}

/// What a shop entry offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShopGoods {
    /// Kind 1: a template.
    Template(Name32),
    /// Kind 2: a treasure class.
    Class(u32),
}

/// A shop entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopEntry {
    pub count: i32,
    pub stock: i32,
    pub goods: ShopGoods,
    pub treasure: Option<TreasureRecord>,
}

/// A shop.
#[derive(Clone, Debug, PartialEq)]
pub struct ShopRecord {
    pub keeper: u32,
    pub name: Name32,
    pub flags: u32,
    pub buy_rate: f32,
    pub sell_rate: f32,
    pub kind_mask: u32,
    pub entries: Vec<ShopEntry>,
}

/// The party section.
#[derive(Clone, Debug, PartialEq)]
pub struct PartyRecord {
    pub gold: i32,
    /// Not read back by the original (`01 00 00 00` four times in every file).
    pub unread: [u8; 16],
    /// 1, 1, 1, 1 in every file; restored as read.
    pub words: [u32; 4],
    pub current_member: u32,
    /// The members in party slot order (type 7 records).
    pub members: Vec<ThingRecord>,
}

impl PartyRecord {
    /// The 16 bytes a writer SHOULD write.
    pub const UNREAD: [u8; 16] = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
}

/// The main file.
#[derive(Clone, Debug, PartialEq)]
pub struct MainFile {
    pub title: Name120,
    pub version: u32,
    /// Requested location, entry and scene: −1, −1, empty when no change is pending.
    pub requested_location: i32,
    pub requested_entry: i32,
    pub requested_scene: Name32,
    pub chronicle: ChronicleSection,
    /// The 1,024 chronicle flags: flag n is bit n mod 32 of word n / 32.
    pub flag_bits: [u32; 32],
    pub quests: Vec<QuestRecord>,
    pub chronicle_scripts: Vec<ChronicleScript>,
    /// Exactly 16 records.
    pub teleporters: Vec<Teleporter>,
    pub clock: [u32; CLOCK_WORDS],
    pub next_thing_id: u32,
    pub next_script_id: u32,
    pub next_treasure_serial: u32,
    pub next_effect_id: u32,
    pub shops: Vec<ShopRecord>,
    /// Absent in network play.
    pub party: Option<PartyRecord>,
}

/// Clock word 11: game time, ms.
pub const CLOCK_GAME_MS: usize = 11;
/// Clock word 1: the frame counter.
pub const CLOCK_FRAME: usize = 1;

impl MainFile {
    /// Reads the title only (what the load dialog shows, save §3.1). Checks the magic and version.
    pub fn read_title(bytes: &[u8]) -> Result<Name120, SaveError> {
        let mut r = Reader::new(bytes);
        let title = r.name()?;
        Self::check_magic(&mut r)?;
        Ok(title)
    }

    fn check_magic(r: &mut Reader<'_>) -> Result<u32, SaveError> {
        let magic: [u8; 4] = r.array()?;
        if magic[..3] != MAGIC[..3] {
            return Err(SaveError::Magic);
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(SaveError::Version(version));
        }
        Ok(version)
    }

    /// Whether flag n (0 … 1,023) is set.
    pub fn flag(&self, n: usize) -> bool {
        n < 1024 && self.flag_bits[n / 32] & (1 << (n % 32)) != 0
    }

    /// The game time at the save, ms (clock word 11).
    pub fn game_ms(&self) -> u32 {
        self.clock[CLOCK_GAME_MS]
    }

    pub(crate) fn read(
        r: &mut Reader<'_>,
        scripts: &mut dyn ScriptDataLen,
    ) -> Result<MainFile, SaveError> {
        let title = r.name()?;
        let version = Self::check_magic(r)?;
        let requested_location = r.i32()?;
        let requested_entry = r.i32()?;
        let requested_scene = r.name()?;

        r.mark(MARK_CHRONICLE)?;
        let file = r.name()?;
        let active = r.u32()?;
        let flags = r.u32()?;
        let nl = r.count("location count", MAX_LIST)?;
        let current = r.i32()?;
        let portal = (r.i32()?, r.i32()?);
        let revive = (r.i32()?, r.i32()?);
        let bit_1024_field = r.name()?;
        let mut locations = Vec::with_capacity(nl);
        for _ in 0..nl {
            let flags = r.u32()?;
            let name = r.name::<128>()?;
            let level = r.name()?;
            let scene = r.name()?;
            let map_pane = r.name()?;
            let map_marker = r.name()?;
            let word = r.u32()?;
            let ne = r.count("exit count", MAX_LIST)?;
            let mut exits = Vec::with_capacity(ne);
            for _ in 0..ne {
                exits.push(ExitRecord {
                    flags: r.u32()?,
                    target: r.i32()?,
                    entry: r.i32()?,
                });
            }
            locations.push(LocationRecord {
                flags,
                name,
                level,
                scene,
                map_pane,
                map_marker,
                word,
                exits,
            });
        }
        let manifest = r.name()?;
        let chronicle = ChronicleSection {
            file,
            active,
            flags,
            current,
            portal,
            revive,
            bit_1024_field,
            locations,
            manifest,
        };

        r.mark(MARK_FLAG_BITS)?;
        let flag_bits = r.u32s()?;

        r.mark(MARK_QUESTS)?;
        let nq = r.count("quest count", 64)?;
        let mut quests = Vec::with_capacity(nq);
        for _ in 0..nq {
            let slot = r.u32()?;
            r.mark(MARK_QUEST)?;
            let name = r.name()?;
            let title_key = r.name()?;
            let description_key = r.name()?;
            let number = r.u32()?;
            let flags = r.u32()?;
            let value = r.i32()?;
            let icon = r.name()?;
            let ni = r.count("quest item count", MAX_LIST)?;
            let word = r.u32()?;
            let mut items = Vec::with_capacity(ni);
            for _ in 0..ni {
                r.mark(MARK_QUEST_ITEM)?;
                items.push(QuestItemRecord {
                    name: r.name()?,
                    description_key: r.name()?,
                    flags: r.u32()?,
                    value: r.i32()?,
                    icon: r.name()?,
                    steps: r.u32()?,
                    current_step: r.u32()?,
                });
            }
            quests.push(QuestRecord {
                slot,
                name,
                title_key,
                description_key,
                number,
                flags,
                value,
                icon,
                word,
                items,
            });
        }

        r.mark(MARK_CHRONICLE_SCRIPTS)?;
        let nc = r.count("chronicle script count", MAX_LIST)?;
        let mut chronicle_scripts = Vec::with_capacity(nc);
        for i in 0..nc {
            let class = r.name()?;
            let block = ScriptBlock::read(
                r,
                &class,
                ScriptOwner::Chronicle { last: i + 1 == nc },
                scripts,
            )?;
            chronicle_scripts.push(ChronicleScript { class, block });
        }

        r.mark(MARK_TELEPORTERS)?;
        let at = r.pos();
        let nt = r.u32()?;
        if nt != TELEPORTERS {
            return Err(SaveError::Value {
                at,
                what: "teleporter count",
                value: nt,
            });
        }
        let teleporters = (0..nt).map(|_| r.i32s()).collect::<Result<_, _>>()?;

        r.mark(MARK_CLOCK)?;
        let clock = r.u32s()?;
        r.mark(MARK_NEXT_THING)?;
        let next_thing_id = r.u32()?;
        r.mark(MARK_NEXT_SCRIPT)?;
        let next_script_id = r.u32()?;
        r.mark(MARK_NEXT_TREASURE)?;
        let next_treasure_serial = r.u32()?;

        r.mark(MARK_SHOPS)?;
        let np = r.count("shop count", MAX_LIST)?;
        let mut shops = Vec::with_capacity(np);
        for _ in 0..np {
            shops.push(ShopRecord::read(r)?);
        }

        r.mark(MARK_NEXT_EFFECT)?;
        let next_effect_id = r.u32()?;

        let party = if r.at_end() {
            None
        } else {
            r.mark(MARK_PARTY)?;
            let gold = r.i32()?;
            let unread = r.array()?;
            let words = r.u32s()?;
            let nm = r.count("party member count", MAX_LIST)?;
            let current_member = r.u32()?;
            let mut ctx = Ctx { scripts, depth: 0 };
            let mut members = Vec::with_capacity(nm);
            for _ in 0..nm {
                members.push(ThingRecord::read(r, &mut ctx)?);
            }
            Some(PartyRecord {
                gold,
                unread,
                words,
                current_member,
                members,
            })
        };

        Ok(MainFile {
            title,
            version,
            requested_location,
            requested_entry,
            requested_scene,
            chronicle,
            flag_bits,
            quests,
            chronicle_scripts,
            teleporters,
            clock,
            next_thing_id,
            next_script_id,
            next_treasure_serial,
            next_effect_id,
            shops,
            party,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.name(&self.title);
        w.bytes(&MAGIC);
        w.u32(self.version);
        w.i32(self.requested_location);
        w.i32(self.requested_entry);
        w.name(&self.requested_scene);

        let c = &self.chronicle;
        w.u32(MARK_CHRONICLE);
        w.name(&c.file);
        w.u32(c.active);
        w.u32(c.flags);
        w.count(c.locations.len());
        w.i32(c.current);
        w.i32(c.portal.0);
        w.i32(c.portal.1);
        w.i32(c.revive.0);
        w.i32(c.revive.1);
        w.name(&c.bit_1024_field);
        for l in &c.locations {
            w.u32(l.flags);
            w.name(&l.name);
            w.name(&l.level);
            w.name(&l.scene);
            w.name(&l.map_pane);
            w.name(&l.map_marker);
            w.u32(l.word);
            w.count(l.exits.len());
            for e in &l.exits {
                w.u32(e.flags);
                w.i32(e.target);
                w.i32(e.entry);
            }
        }
        w.name(&c.manifest);

        w.u32(MARK_FLAG_BITS);
        w.u32s(&self.flag_bits);

        w.u32(MARK_QUESTS);
        w.count(self.quests.len());
        for q in &self.quests {
            w.u32(q.slot);
            w.u32(MARK_QUEST);
            w.name(&q.name);
            w.name(&q.title_key);
            w.name(&q.description_key);
            w.u32(q.number);
            w.u32(q.flags);
            w.i32(q.value);
            w.name(&q.icon);
            w.count(q.items.len());
            w.u32(q.word);
            for i in &q.items {
                w.u32(MARK_QUEST_ITEM);
                w.name(&i.name);
                w.name(&i.description_key);
                w.u32(i.flags);
                w.i32(i.value);
                w.name(&i.icon);
                w.u32(i.steps);
                w.u32(i.current_step);
            }
        }

        w.u32(MARK_CHRONICLE_SCRIPTS);
        w.count(self.chronicle_scripts.len());
        for s in &self.chronicle_scripts {
            w.name(&s.class);
            s.block.write(w);
        }

        w.u32(MARK_TELEPORTERS);
        w.count(self.teleporters.len());
        for t in &self.teleporters {
            w.i32s(t);
        }

        w.u32(MARK_CLOCK);
        w.u32s(&self.clock);
        w.u32(MARK_NEXT_THING);
        w.u32(self.next_thing_id);
        w.u32(MARK_NEXT_SCRIPT);
        w.u32(self.next_script_id);
        w.u32(MARK_NEXT_TREASURE);
        w.u32(self.next_treasure_serial);
        w.u32(MARK_SHOPS);
        w.count(self.shops.len());
        for s in &self.shops {
            s.write(w);
        }
        w.u32(MARK_NEXT_EFFECT);
        w.u32(self.next_effect_id);

        if let Some(p) = &self.party {
            w.u32(MARK_PARTY);
            w.i32(p.gold);
            w.bytes(&p.unread);
            w.u32s(&p.words);
            w.count(p.members.len());
            w.u32(p.current_member);
            for m in &p.members {
                m.write(w);
            }
        }
    }

    /// Clears the unspecified bytes (name tails and the box values of non-box shapes) everywhere in the file.
    pub fn normalize(&mut self) {
        self.title.normalize();
        self.requested_scene.normalize();
        let c = &mut self.chronicle;
        c.file.normalize();
        c.bit_1024_field.normalize();
        c.manifest.normalize();
        for l in &mut c.locations {
            l.name.normalize();
            l.level.normalize();
            l.scene.normalize();
            l.map_pane.normalize();
            l.map_marker.normalize();
        }
        for q in &mut self.quests {
            q.name.normalize();
            q.title_key.normalize();
            q.description_key.normalize();
            q.icon.normalize();
            for i in &mut q.items {
                i.name.normalize();
                i.description_key.normalize();
                i.icon.normalize();
            }
        }
        for s in &mut self.chronicle_scripts {
            s.class.normalize();
        }
        for s in &mut self.shops {
            s.name.normalize();
            for e in &mut s.entries {
                if let ShopGoods::Template(t) = &mut e.goods {
                    t.normalize();
                }
                if let Some(t) = &mut e.treasure {
                    for n in &mut t.names {
                        n.normalize();
                    }
                    t.template.normalize();
                    if let Some((i, _)) = &mut t.icon {
                        i.normalize();
                    }
                    for (n, _) in &mut t.effects {
                        n.normalize();
                    }
                }
            }
        }
        if let Some(p) = &mut self.party {
            for m in &mut p.members {
                m.normalize();
            }
        }
    }
}

impl ShopRecord {
    fn read(r: &mut Reader<'_>) -> Result<ShopRecord, SaveError> {
        let keeper = r.u32()?;
        let name = r.name()?;
        let flags = r.u32()?;
        let buy_rate = r.f32()?;
        let sell_rate = r.f32()?;
        let kind_mask = r.u32()?;
        let ne = r.count("shop entry count", MAX_LIST)?;
        let mut entries = Vec::with_capacity(ne);
        for _ in 0..ne {
            let count = r.i32()?;
            let stock = r.i32()?;
            let at = r.pos();
            let goods = match r.u32()? {
                1 => ShopGoods::Template(r.name()?),
                2 => ShopGoods::Class(r.u32()?),
                k => {
                    return Err(SaveError::Value {
                        at,
                        what: "shop entry kind",
                        value: k,
                    });
                }
            };
            let treasure = if r.presence()? {
                r.mark(MARK_TREASURE)?;
                let numbers = r.u32s()?;
                let names = [r.name()?, r.name()?, r.name()?];
                let template = r.name()?;
                let icon = if r.presence()? {
                    Some((r.name()?, r.u32()?))
                } else {
                    None
                };
                let restrictions = read_pairs(r, "restriction count")?;
                let n = r.count("treasure effect count", MAX_LIST)?;
                let mut effects = Vec::with_capacity(n);
                for _ in 0..n {
                    effects.push((r.name()?, r.u32s()?));
                }
                Some(TreasureRecord {
                    numbers,
                    names,
                    template,
                    icon,
                    restrictions,
                    effects,
                })
            } else {
                None
            };
            entries.push(ShopEntry {
                count,
                stock,
                goods,
                treasure,
            });
        }
        Ok(ShopRecord {
            keeper,
            name,
            flags,
            buy_rate,
            sell_rate,
            kind_mask,
            entries,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.keeper);
        w.name(&self.name);
        w.u32(self.flags);
        w.f32(self.buy_rate);
        w.f32(self.sell_rate);
        w.u32(self.kind_mask);
        w.count(self.entries.len());
        for e in &self.entries {
            w.i32(e.count);
            w.i32(e.stock);
            match &e.goods {
                ShopGoods::Template(t) => {
                    w.u32(1);
                    w.name(t);
                }
                ShopGoods::Class(c) => {
                    w.u32(2);
                    w.u32(*c);
                }
            }
            w.presence(e.treasure.is_some());
            if let Some(t) = &e.treasure {
                w.u32(MARK_TREASURE);
                w.u32s(&t.numbers);
                for n in &t.names {
                    w.name(n);
                }
                w.name(&t.template);
                w.presence(t.icon.is_some());
                if let Some((n, p)) = &t.icon {
                    w.name(n);
                    w.u32(*p);
                }
                write_pairs(w, &t.restrictions);
                w.count(t.effects.len());
                for (n, words) in &t.effects {
                    w.name(n);
                    w.u32s(words);
                }
            }
        }
    }
}
