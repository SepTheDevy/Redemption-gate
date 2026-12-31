//! A mine expedition is separate from the original chronicle. Stable scene
//! indices survive engine GUID reassignment on every change of level.
use super::{
    Pos,
    inventory::{Bag, Item, counts, finds},
    saver,
    slots::Played,
    story::Notes,
    ui::hotbar::Bars,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
pub(super) const ROSTER: [usize; 3] = [31, 27, 1];

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Floor {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) ammo: Vec<super::ballistics::Ammo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) spent: Vec<usize>,
    pub defeated: Vec<usize>,
    /// Optional presentation data. Only `defeated` controls rewards and enemy spawns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) fallen: Vec<super::aftermath::Fallen>,
    /// Left the fight alive, so there is no body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) left: Vec<usize>,
    pub opened: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) passages: Vec<usize>,
    /// Individual stacks taken from a container that still holds other gear.
    #[serde(default)]
    pub taken: Vec<(usize, Item)>,
    pub fights: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Campaign {
    #[serde(default)]
    pub(super) party: super::Party,
    format: u8,
    #[serde(default = "enabled")]
    pub exploding: bool,
    #[serde(default)]
    pub double_health: bool,
    #[serde(default)]
    pub training: [bool; 4],
    #[serde(default)]
    pub trained_gun: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) study: Vec<super::training::Advance>,
    #[serde(default)]
    pub loot_seed: u64,
    #[serde(default)]
    pub(super) armoury: super::inventory::rewards::Ledger,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) heirlooms: Vec<super::relics::heirs::Growth>,
    #[serde(default)]
    pub(super) journey: super::prague::Journey,
    pub floor: u8,
    pub at: Option<Pos>,
    pub bag: Bag,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) ground: Vec<super::ground::Pile>,
    /// Marks of the player. Older builds skip them.
    #[serde(default, skip_serializing_if = "super::transfer::Tags::is_empty")]
    pub(super) tags: super::transfer::Tags,
    /// The outfits of every person. Older builds skip them as well.
    #[serde(default, skip_serializing_if = "super::transfer::Wardrobe::is_empty")]
    pub(super) wardrobe: super::transfer::Wardrobe,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) searched: super::salvage::Record,
    #[serde(default = "quick_items")]
    pub belt: [Item; 3],
    pub floors: [Floor; 3],
    pub lever: bool,
    pub shortcuts: [bool; 2],
    pub wounds: u8,
    #[serde(default)]
    pub bashing: u8,
    #[serde(default = "resolve")]
    pub willpower: u8,
    /// Shared by the whole party, including after a change of leader.
    #[serde(default)]
    pub(super) willpower_progress: u8,
    #[serde(default = "counts::empty", with = "counts")]
    pub stash: [u16; Item::ALL.len()],
    #[serde(default, skip_serializing_if = "super::inventory::Stock::is_empty")]
    pub(super) stored: super::inventory::Stock,
    pub infected: bool,
    pub rounds: u32,
    pub staked: bool,
    /// The hotbar of every person. Earlier builds do not know it and skip it.
    #[serde(default, skip_serializing_if = "Bars::is_empty")]
    pub(super) bars: Bars,
    /// How well the enemies fight.
    #[serde(default, skip_serializing_if = "super::Level::standard")]
    pub(super) level: super::Level,
    /// How long this chronicle was played. Earlier builds skip it.
    #[serde(default, skip_serializing_if = "Played::is_zero")]
    pub(super) played: Played,
    /// What was read, said, seen and marked. Earlier builds skip it too.
    #[serde(default, skip_serializing_if = "Notes::is_empty")]
    pub(super) notes: Notes,
    /// Every deed that weighed on somebody's Humanity. Earlier builds skip it.
    #[serde(default, skip_serializing_if = "super::humanity::Road::is_empty")]
    pub(super) road: super::humanity::Road,
}
fn enabled() -> bool {
    true
}
pub(super) fn resolve() -> u8 {
    6
}
fn quick_items() -> [Item; 3] {
    [Item::Minor, Item::Elixir, Item::Major]
}
impl Default for Campaign {
    fn default() -> Self {
        Self {
            party: Default::default(),
            format: 1,
            exploding: true,
            double_health: false,
            training: [false; 4],
            trained_gun: false,
            study: vec![],
            loot_seed: 0,
            armoury: Default::default(),
            heirlooms: Vec::new(),
            journey: Default::default(),
            floor: 1,
            at: None,
            bag: Bag::default(),
            ground: Vec::new(),
            tags: Default::default(),
            wardrobe: Default::default(),
            searched: Default::default(),
            belt: quick_items(),
            floors: Default::default(),
            lever: false,
            shortcuts: [false; 2],
            wounds: 0,
            willpower: resolve(),
            willpower_progress: 0,
            stash: [0; Item::ALL.len()],
            stored: Default::default(),
            bashing: 0,
            infected: false,
            rounds: 0,
            staked: false,
            bars: Default::default(),
            level: Default::default(),
            played: Default::default(),
            notes: Default::default(),
            road: Default::default(),
        }
    }
}
impl Campaign {
    pub(super) fn recovery_hint(&self) -> String {
        format!(
            "Party +1 Willpower every 3 defeats    {} / 3",
            self.willpower_progress
        )
    }

    /// Called once per newly recorded defeat, after its XP has been logged.
    /// Full pools cannot bank a recovery for the next time a point is spent.
    pub(super) fn recover_after_defeat(&mut self) -> Vec<String> {
        self.willpower_progress += 1;
        if self.willpower_progress < 3 {
            return Vec::new();
        }
        self.willpower_progress = 0;
        let mut notes = Vec::new();
        let mut recover = |name: &str, points: &mut u8| {
            if *points < resolve() {
                *points += 1;
                notes.push(format!("{name}    {} / {}", *points, resolve()));
            }
        };
        recover(self.party.lead.name(), &mut self.willpower);
        for m in &mut self.party.others {
            recover(m.person.name(), &mut m.willpower);
        }
        notes
    }
    /// How many of the finds hidden in the mines are in the pack or at camp.
    /// Merchants and city chests deal other trinkets, which do not count.
    pub fn finds(&self) -> usize {
        finds::placed(self.loot_seed)
            .filter(|&i| self.bag.count(i) > 0 || self.stash[i as usize] > 0)
            .count()
    }
    pub fn with_finds(mut self, seed: u64) -> Self {
        self.loot_seed = seed.max(1);
        self
    }
    pub(super) fn starting(exploding: bool, double_health: bool, level: super::Level) -> Self {
        Self {
            exploding,
            double_health,
            bars: Bars::started(),
            level,
            notes: Notes::started(),
            ..Default::default()
        }
    }
    /// Christof and Wilhem in the monastery: the shortest honest road to a
    /// party, so the save check accepts it as it is.
    #[cfg(test)]
    pub(super) fn with_wilhem() -> Self {
        use super::prague::Room;
        let mut c = Self::default().opening();
        c.level_mut().defeated.extend([62, 63]);
        c = c.daylight(true);
        c.floors[2].defeated.push(43);
        c.journey.reported = true;
        c.journey.watch.reunion = true;
        c.journey.watch.sworn = true;
        let mut blood = super::vitae::Vitae::christof(true);
        blood.instructed = true;
        c.journey.vitae = Some(blood);
        c.recruit_wilhem();
        let s = &mut c.journey.story;
        s.fealty = 2;
        s.escorted = true;
        s.haven = true;
        s.coffin = true;
        s.lesson = true;
        s.fed = true;
        s.crossed = true;
        s.abbey.hill = true;
        s.abbey.mission = true;
        c.enter(Room::Place(29), 0)
    }
    pub fn health(&self) -> u8 {
        if self.double_health { 14 } else { 7 }
    }
    /// Only people still on their feet are ever saved. Bashing damage alone
    /// never puts a vampire down, not even on the last health level.
    pub(super) fn standing(&self, wounds: u8, bashing: u8, vampire: bool) -> bool {
        wounds < self.health() || vampire && wounds == self.health() && bashing == wounds
    }
    pub fn level(&self) -> &Floor {
        if self.city() {
            return self.journey.city_level();
        }
        &self.floors[self.floor as usize - 1]
    }
    pub fn level_mut(&mut self) -> &mut Floor {
        if self.city() {
            return self.journey.city_level_mut();
        }
        &mut self.floors[self.floor as usize - 1]
    }
    pub fn total(&self) -> usize {
        self.floors.iter().map(|f| f.defeated.len()).sum()
    }
    pub fn done(&self) -> bool {
        self.floors[2].defeated.contains(&43)
    }
    /// An empty route can show results only in the standalone expedition.
    /// The story keeps the mine victory flag across both eras.
    pub(super) fn mine_results(&self) -> bool {
        !self.city() && self.done() && !self.returning()
    }

    pub(super) fn progress_label(&self) -> String {
        if self.city() {
            format!("{} XP", self.xp())
        } else {
            format!("{} defeated", self.total())
        }
    }

    pub fn title(&self) -> &'static str {
        if self.city() {
            return self.journey.room.name();
        }
        ["Silver Mines I", "Silver Mines II", "Silver Mines III"][self.floor as usize - 1]
    }
    pub fn objective(&self) -> &'static str {
        if self.journey.room == super::prague::Room::Place(31) && !self.journey.story.abbey.key {
            let switches = &self.level().passages;
            if !switches.contains(&2) {
                return "Press the plate by the pillar.";
            }
            if !switches.contains(&178) {
                return "Raise the grate atop the stairs.";
            }
        }
        if self.city() {
            return self.journey.objective(self.done());
        }
        if self.done() {
            return match self.floor {
                1 if self.returning() => "Return to Prague through the East Gate.",
                1 => "Ahzra defeated. The mines are free.",
                2 => "Ahzra defeated. Return to the first level.",
                _ => "Ahzra defeated. Return through the upper passage.",
            };
        }
        match (self.floor, self.lever) {
            (1, _) => "Find the descent to the second level.",
            (2, false) => "Pull the waterwheel lever to open the crossing.",
            (2, true) => "Cross the mill and find the lower crypt.",
            _ => "Defeat Ahzra in the heart of the mines.",
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.format == 1
            && (1..=3).contains(&self.floor)
            && self.journey.valid(self.floor)
            && self.party.valid(self)
            && self.ending_valid()
            && (!self.journey.reported || self.returning())
            && self.standing(self.wounds, self.bashing, self.vitae().is_some())
            && self.bashing <= self.wounds
            && self.vitae().is_none_or(|v| {
                v.generation == self.journey.story.generation(self.party.lead)
                    && !self.infected
                    && v.valid(self.wounds, self.bashing)
            })
            && self.willpower <= resolve()
            && self.willpower_progress < 3
            && self.valid_training()
            && self.road.valid()
            && self.bag.valid()
            && self.stored.valid(|i| self.stash[i as usize], |_| false)
            && self.valid_ground()
            && self.unique_pieces()
            && super::salvage::valid(&self.searched)
            && self.armoury.valid(&self.searched)
            && super::relics::heirs::valid(&self.heirlooms)
            && self.at.is_none_or(|p| p.iter().all(|v| v.abs() < 10000.))
            && self.floors.iter().zip(ROSTER).all(|(f, n)| {
                f.ammo.is_empty()
                    && f.defeated.len() <= n
                    && f.left.iter().all(|k| f.defeated.contains(k))
                    && f.opened.len() <= 64
                    && f.taken.len() <= 128
                    && f.taken.iter().enumerate().all(|(k, pair)| {
                        pair.0 < 256 && !f.opened.contains(&pair.0) && !f.taken[..k].contains(pair)
                    })
                    && [&f.defeated, &f.opened].iter().all(|v| {
                        v.iter()
                            .enumerate()
                            .all(|(k, i)| *i < 256 && !v[..k].contains(i))
                    })
            })
    }
    /// Waits for the disk. The game itself uses [`Self::save_soon`].
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let (state, target) = (self.clone(), path.to_path_buf());
        saver::now(path, move || state.prepare(&target))
    }
    /// The bytes for this file. Runs on the writer, so it must not wait for it.
    pub(super) fn prepare(&self, path: &Path) -> Result<Vec<u8>, String> {
        if !self.valid() {
            return Err("Invalid checkpoint".into());
        }
        save_bytes(path, self, Self::decode)
    }
    pub fn read(path: &Path) -> Result<Self, String> {
        let data = saver::read(path).map_err(|e| e.to_string())?;
        Self::decode(&data)
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut s: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        // Pre-recruitment checkpoints at the end of the shem quest.
        if s.journey.story.awaiting_serena() {
            s.recruit_serena();
        }
        s.settle();
        if !s.valid() {
            return Err("Invalid checkpoint".into());
        }
        Ok(s)
    }
    /// Bring what an older version wrote up to date.
    pub(super) fn settle(&mut self) {
        self.journey.settle_scenes();

        let away = self.journey.story.hex.erik.iter_mut().map(|m| &mut m.bag);
        std::iter::once(&mut self.bag)
            .chain(self.party.others.iter_mut().map(|m| &mut m.bag))
            .chain(away)
            .for_each(Bag::recall_dagger);
    }
}
/// Every save game passes here on its way to the disk. A broken file must not
/// lock the player out of its slot, so the original bytes are kept beside it
/// before it is replaced. `read` is how the game would load that file. This
/// runs on the thread of the writer, so nothing in here may wait for it.
pub(super) fn save_bytes<T>(
    path: &Path,
    state: &impl Serialize,
    read: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Result<Vec<u8>, String> {
    let old = path
        .exists()
        .then(|| saver::patient(|| std::fs::read(path)));
    if let Some(original) = old.transpose().map_err(|e| e.to_string())?
        && read(&original).is_err()
    {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let backup = path.with_extension(format!("unreadable-{stamp}.json"));
        std::fs::File::create_new(backup)
            .and_then(|f| saver::write_through(f, &original))
            .map_err(|e| format!("Could not preserve the damaged save. {e}"))?;
    }
    saver::bytes(state)
}
pub(super) fn write_atomic(path: &Path, state: &impl Serialize) -> Result<(), String> {
    let data = saver::bytes(state);
    saver::now(path, move || data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn party_recovery_survives_leader_changes_and_resets_at_the_cap() {
        let mut c = Campaign::default();
        c.recruit_pink();
        c.recruit_lily();
        c.willpower = 2;
        c.party.others[0].willpower = 0;
        c.party.others[1].willpower = 6;
        assert!(c.recover_after_defeat().is_empty());
        c.swap_sheet(1);
        assert!(c.recover_after_defeat().is_empty());
        assert_eq!(c.willpower, 0);
        let mut c: Campaign = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(c.recover_after_defeat().len(), 2);
        assert_eq!(
            (
                c.willpower,
                c.party.others[0].willpower,
                c.party.others[1].willpower
            ),
            (1, 3, 6)
        );
        assert_eq!(c.willpower_progress, 0);
        c.willpower = 6;
        c.party.others[0].willpower = 6;
        for _ in 0..3 {
            assert!(c.recover_after_defeat().is_empty());
        }
        c.willpower = 5;
        for _ in 0..2 {
            assert!(c.recover_after_defeat().is_empty());
        }
        assert_eq!(c.recover_after_defeat().len(), 1);
        assert_eq!(c.willpower, 6);
    }

    #[test]
    fn previous_expeditions_keep_their_gear_and_receive_resource_defaults() {
        let original = Campaign::default();
        let mut value = serde_json::to_value(&original).unwrap();
        for key in ["bashing", "willpower", "willpower_progress", "stash"] {
            value.as_object_mut().unwrap().remove(key);
        }
        for key in ["ranged", "dual", "sheathed"] {
            value["bag"].as_object_mut().unwrap().remove(key);
        }
        assert_eq!(serde_json::from_value::<Campaign>(value).unwrap(), original);
    }
    #[test]
    fn the_mines_on_their_own_can_be_saved_after_the_amulet() {
        let mut c = Campaign {
            floor: 3,
            ..Campaign::default()
        };
        c.floors[2].defeated.push(43);
        assert!(c.valid());
        c.journey.saint_jude = true;
        assert!(c.valid());
        let bytes = serde_json::to_vec(&c).unwrap();
        assert_eq!(Campaign::decode(&bytes).unwrap(), c);
        // Any other mark of the story still needs the story.
        c.journey.farewell = true;
        assert!(!c.valid());
    }
    #[test]
    fn a_save_keeps_the_marks_of_the_original_scripts_everywhere() {
        use super::super::prague::Room::{Convent, Inn, Night, OldTown, Recovery};
        for room in [
            None,
            Some(Night),
            Some(Recovery),
            Some(OldTown),
            Some(Inn),
            Some(Convent),
        ] {
            let mut c = Campaign::default();
            if let Some(room) = room {
                c.journey.room = room;
                c.floor = 1;
                if room != Night {
                    c.journey.night.defeated = vec![62, 63];
                }
                if !matches!(room, Night | Recovery) {
                    c.journey.oath = Some(true);
                    c.journey.entry = if room == Convent {
                        2
                    } else {
                        room.exits().next().unwrap().0
                    };
                }
            }
            assert!(c.valid(), "{room:?} without marks");
            c.journey.story.marks.extend([60, 512, 9001]);
            assert!(c.valid(), "{room:?}");
            let bytes = serde_json::to_vec(&c).unwrap();
            assert_eq!(Campaign::decode(&bytes).unwrap(), c, "{room:?}");
        }
    }
    #[test]
    fn old_mine_results_do_not_follow_the_party_to_the_cities() {
        use super::super::prague::Room;
        let mut c = Campaign::default();
        c.floors[2].defeated.push(43);
        assert!(c.mine_results());
        assert_eq!(c.progress_label(), "1 defeated");
        c.journey.oath = Some(false);
        assert!(!c.mine_results());
        for (i, city, currency) in [
            (41, "Vienna", "silver"),
            (74, "Prague", "silver"),
            (75, "London", "cash"),
            (107, "New York", "cash"),
        ] {
            c.journey.room = Room::Place(i);
            assert!(!c.mine_results());
            assert_eq!(c.progress_label(), format!("{} XP", c.xp()));
            assert_eq!(c.region(), city);
            assert_eq!(c.currency(), currency);
        }
    }

    #[test]
    fn no_impossible_checkpoint() {
        let mut c = Campaign {
            floor: 2,
            lever: true,
            ..Default::default()
        };
        c.level_mut().defeated.extend([150, 152]);
        c.level_mut().opened.push(147);
        assert!(c.valid());
        assert_eq!(
            serde_json::from_slice::<Campaign>(&serde_json::to_vec(&c).unwrap()).unwrap(),
            c
        );
        c.floor = 0;
        assert!(!c.valid());
        c.floor = 2;
        c.level_mut().defeated.push(150);
        assert!(!c.valid());
        c.level_mut().defeated.pop();
        c.wounds = 7;
        assert!(!c.valid());
    }
}
