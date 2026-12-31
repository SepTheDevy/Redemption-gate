//! A self-contained, turn-based campaign in the three original Silver Mines scenes.
//! Only the explicit silver-mines command enters this loop.
mod acoustics;
mod aftermath;
mod atlas;
mod badges;
use badges::Lasts;
mod bar;
mod bench;
mod bestiary;
use bestiary::Role;
use chronicle::Resident;
pub(crate) mod blade;
mod boss;
#[cfg(test)]
mod camera_check;
mod campaign;
mod canvas;
mod combat_log;
mod controls;
mod dice;
#[cfg(test)]
mod digest;
mod discipline;
mod doors;
mod faction;
mod feeding;
mod field;
mod figures;
mod footing;
mod frenzy;
mod glance;
mod ground;
mod nerve;
mod pack;
#[cfg(test)]
mod performance_check;
pub(crate) mod spells;
use ground::Transfer;
mod hud;
mod humanity;
mod instinct;
use instinct::Intent;
mod interface;
mod level;
use level::Level;
mod sizing;
#[allow(dead_code)] // the save window draws it
mod slots;
mod story;
use interface::{Adjust, Mode, Settings};
mod inventory;
mod keys;
use keys::{Bind, Keys};
mod ballistics;
mod character;
mod choice;
mod launch;
mod lighting;
mod maneuvers;
mod marks;
mod menu;
mod mortis;
mod nav;
mod odds;
mod panels;
mod places;
mod planner;
mod portrait;
mod prague;
mod relics;
mod resume;
mod salvage;
mod saver;
mod scorer;
mod series;
mod survey;
mod targeting;
mod training;
use ballistics::Equipment;
use series::{Series, Step};
use ui::world::pace;
use vtm_game::rpg::firearms::{Fire, Gun, Load, Mode as FireMode};
mod tactics;
mod terrain;
mod transfer;
use tactics::{Condition, Effect, Grip, Plan, Rules};
use vtm_game::rpg::dark_ages::{Roll, Strike};
mod chronicle;
mod party;
mod turns;
mod ui;
pub(crate) use ui::kit::{Files, Kit};
pub(crate) use ui::world::ground::Marks as GroundMarks;
mod vitae;
mod wits;
use party::{Party, Person};
mod wonders;
mod world;
pub use launch::launch;
pub(crate) use launch::script::whole as interface_cost;
pub use survey::{USAGE as ATLAS_USAGE, atlas_command};

use crate::{game::Running, live::Handle};
use campaign::Campaign;
use inventory::{Item, Slot};
use std::collections::VecDeque;
use std::path::PathBuf;
use vtm_game::{
    ai::AiWorld,
    rpg::{
        combat::world::CombatWorld,
        dark_ages::{
            Attack, Cause, Defense, Delivery, Fighter, GEAR, HealthTrack, KNIGHT, Ledger, Location,
            RAT, STANDARD, Tally, Weapon, strike,
        },
    },
    world::Install,
};
use vtm_platform::input::{Dik, Input, MouseButton, MouseEventKind};

const SIZE: (u32, u32) = (1280, 720);
const METRE: f32 = 55.;
const HERO: usize = 0;
type Pos = [f32; 3];
fn distance(a: Pos, b: Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Phase {
    Explore,
    Player,
    Enemy,
    Ally,
    React,
    Resolve,
    Defeat,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    World,
    Start,
    Options,
    Audio,
    ReturnToTitle,
    Quit,
    Display,
    HudSize,
    Loot(usize),
    Examine(usize),
    Context(usize, i32, i32),
    Inventory,
    Jewels,
    Maneuvers(usize),
    Planner,
    Feeding(feeding::Source),
    Training,
    Targeting(usize, Attack, targeting::Origin),
    // The general picker toggles pins. An explicit target places one power
    // in the selected square and returns to the game.
    Customize(usize, Option<usize>),
    Camp,
    Sheet,
    Keys,
    Saves,
    Map,
    Journal,
    Log,
    Menu,
    Confirm,
    Departure,
    Victory,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Depart,
    Focus(Person),
    Link(Person),
    Regroup,
    Formation(party::Formation),
    WalkKeys,
    Give(Person, Item),
    /// One piece of gear by its mark, `0` for an ordinary one.
    Copy(Item, u64),
    GiveCopy(Person, Item, u64),
    StashCopy(Item, u64),
    RetrieveCopy(Item, u64),
    DropCopy(Item, u64),
    Light(lighting::Edit),
    Bench(bench::Edit),
    Continue,
    Title,
    Audio(menu::Edit),
    Adjust(Adjust),
    Screen(Mode),
    WindowSize(usize),
    Divider(usize),
    Plan(Plan),
    Compose(planner::Edit),
    AimPart(Attack),
    AimGap,
    ConfirmAttack,
    ToggleHealth,
    ToggleTens,
    ToggleLevel,
    Train(usize),
    StudyPage(bool),
    Recover(u8),
    AdvanceStory,
    Favorite(Plan),
    PinPower(vitae::Power),
    Tactical,
    Recenter,
    /// Takes the lead without moving the camera.
    Lead(Person),
    /// The camera to one fighter, by unit.
    Centre(usize),
    Highlight,
    Group,
    Previous,
    HideUi,
    Rebind(Bind, usize),
    Gestures,
    ReactionMode,
    /// Answers attacks like this from now on, beginning with the one at hand.
    Habit(keys::Habit),
    WriteSlot(usize),
    ReadSlot(usize),
    BrowsePlaytest,
    ClearKeys,
    Preset(keys::Set),
    Bar(ui::hotbar::Edit),
    /// The rank of the lure of flames from now on, 1 to 5.
    FlameRank(u8),
    ToggleTurns,
    Stash(Item, u16),
    Retrieve(Item, u16),
    Split(Item, bool),
    Drop(Item),
    ChangeCount(i32),
    ConfirmSplit,
    Pin(usize),
    SetSlot(usize),
    Supplies,
    Route,
    Examine,
    ToggleLog,
    TurnModel,
    Choose(usize),
    Against(usize, Attack),
    /// Opens the figure to choose a part of the body.
    Body(usize, Attack),
    /// Walks up to somebody without a blow.
    Approach(usize),
    /// Climbs to a place instead of walking there.
    Climb(Pos),
    /// Uses a power on this foe.
    Cast(vitae::Power, usize),
    Mark(usize),
    WaitFor(usize),
    Take(Option<Item>),
    Guide,
    Attack(Attack),
    QuickAttack,
    Select(Attack),
    Aim,
    Delay,
    Sprint,
    Defend(Defense),
    End,
    Heal,
    Blood(vitae::Power),
    Drink(u8),
    WoundBite,
    Interact,
    Target(usize),
    Next,
    Move(Pos),
    Site(usize),
    Open(Panel),
    Close,
    Restart,
    Prepare,
    Save,
    Load,
    New,
    Story,
    Advance,
    Skip,
    Answer(usize),
    Trade(usize, bool),
    MarketPage,
    ResistBond,
    Exit,
    Cancel,
    Item(Item),
    Ordinary(Item),
    Slot(Slot),
    Search,
    Sort,
    Filter(usize),
    Rotate(i32),
    Tab(usize),
    Scroll(i32),
    LogRow(usize),
    /// How many of the newest lines the small log leaves out.
    LogTo(usize),
    Block,
    /// A command of the new interface. It is never written to a file.
    Ui(ui::Order),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Kind {
    Christof,
    Rat,
    Leader,
    Szlachta,
    Captain,
    WarGhoul,
    Ahzra,
    Knight,
    Resident(Resident),
}
impl Kind {
    fn from(name: &str) -> Option<Self> {
        Some(match name {
            "knightofstjohn" => Self::Knight,
            "rat" => Self::Rat,
            "ratleader" => Self::Leader,
            "szlachta" | "szlachtaeating" | "szlachtaconvent" | "premyslconvent"
            | "premyslconvent2" | "premyslconvent3" | "premyslconvent4" => Self::Szlachta,
            "szlachtaboss" => Self::Captain,
            "warghoul" => Self::WarGhoul,
            "ahzra" => Self::Ahzra,
            _ => return None,
        })
    }
    fn name(self) -> &'static str {
        match self {
            Self::Knight => "Knight of St. John",
            Self::Resident(r) => r.name(),
            Self::Christof => "Christof",
            Self::Rat => "Giant Rat",
            Self::Leader => "Rat Leader",
            Self::Szlachta => "Szlachta",
            Self::Captain => "Szlachta Captain",
            Self::WarGhoul => "War Ghoul",
            Self::Ahzra => "Ahzra",
        }
    }
    fn stats(self) -> Fighter {
        Role::ordinary(self, 2).fighter()
    }
    fn opponent(self, campaign: &Campaign) -> Fighter {
        Gate::tune_fighter(campaign, Role::ordinary(self, campaign.floor).fighter())
    }
    fn health(self) -> u8 {
        self.stats().track.levels()
    }
    fn height(self) -> f32 {
        match self {
            Self::Rat => 40.,
            Self::Leader => 50.,
            Self::Resident(Resident::Wolf) => 70.,
            Self::Resident(Resident::Vozhd) => 232.,
            Self::WarGhoul => 185.,
            Self::Szlachta | Self::Captain => 110.,
            _ => 132.,
        }
    }
}
struct Unit {
    repertoire: turns::Repertoire,
    fall: aftermath::End,
    person: Option<Person>,
    id: i32,
    key: usize,
    kind: Kind,
    f: Fighter,
    at: Pos,
    cell: usize,
    score: i16,
    /// The scene's STARTHIDDEN bit, retained so old combat saves can resume upright.
    start_hidden: u32,
    engaged: bool,
    acted: bool,
    blood: u8,
    role: Role,
    condition: Condition,
    rating: u8,
}
impl Unit {
    fn new(id: i32, key: usize, kind: Kind, at: Pos, cell: usize) -> Self {
        Self {
            id,
            key,
            kind,
            repertoire: Default::default(),
            fall: Default::default(),
            person: (kind == Kind::Christof).then_some(Person::Christof),
            f: kind.stats(),
            at,
            cell,
            score: 0,
            start_hidden: 0,
            engaged: false,
            acted: false,
            role: Role::ordinary(kind, 2),
            condition: Condition::default(),
            rating: 0,
            blood: Role::ordinary(kind, 2).reserve(),
        }
    }
    fn dormant(&self) -> bool {
        self.start_hidden != 0 && !self.engaged
    }
    fn alive(&self) -> bool {
        self.f.conscious()
    }
    // The same 120-degree field drives the overlay, detection and surprise.
    // Outside it, approaching on foot can still give you away by sound.
    fn facing(&self, [x, y]: [f32; 2]) -> bool {
        let [fx, fy] = self.condition.facing;
        [fx, fy] == [0., 0.] || fx * x + fy * y >= 0.5 * x.hypot(y)
    }
    fn sight_range(&self) -> f32 {
        if self.kind == Kind::Ahzra { 440. } else { 285. }
    }
    fn spots(&self, at: Pos) -> bool {
        self.facing([at[0] - self.at[0], at[1] - self.at[1]])
            && distance(self.at, at) <= self.sight_range()
    }
    fn detects_at(&self, delta: [f32; 2], d: f32, hidden: bool, silent: bool) -> bool {
        d <= self.alert_range(delta, hidden, silent)
    }
    fn alert_range(&self, delta: [f32; 2], hidden: bool, silent: bool) -> f32 {
        if self.dormant() {
            // Buried enemies sense nearby steps, not a directional view
            // from under the floor. Approach quietly to get closer.
            return METRE
                * if silent {
                    0.75
                } else if hidden {
                    1.5
                } else {
                    2.5
                };
        }
        let full = self.sight_range();
        if self.facing(delta) {
            full
        } else if silent {
            32.
        } else if hidden {
            full * 0.32
        } else {
            full * 0.48
        }
    }
    fn name(&self) -> &'static str {
        self.person
            .map_or_else(|| self.role.name(self.kind), Person::name)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum SiteKind {
    Prague(prague::Visit),
    Loot,
    Dropped,
    Mechanism,
    Lever,
    Gate {
        to: u8,
        arrival: Option<Pos>,
        shortcut: Option<usize>,
    },
}
struct Site {
    /// Authored standing point for the listener, separate from the clickable actor.
    stand: Option<Pos>,
    container: bool,
    key: usize,
    id: i32,
    at: Pos,
    cell: usize,
    kind: SiteKind,
    name: &'static str,
    loot: Vec<(Item, u16)>,
    used: bool,
}
struct Walk {
    who: usize,
    paused: bool,
    route: VecDeque<Pos>,
    stride: world::Stride,
    left: f32,
    goal: Goal,
    /// What this body had walked in its turn before.
    begun: f32,
    tow: Option<relics::Tow>,
    /// A combined move that begins where this way ends.
    then: Option<Plan>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Ground,
    Steer,
    Circle,
    Climb,
    Enemy(usize),
    Strike(usize, Attack),
    Site(usize),
    /// A better place for the attack that follows.
    Spot,
    /// A doorway to stand in.
    Hold,
    /// Something to hide behind on the way.
    Cover,
    /// Away from the fight.
    Flee,
    /// Room to throw fire.
    Cast,
}
struct Impact {
    who: usize,
    to: usize,
    kind: Attack,
    defense: Defense,
}
#[derive(Clone, Copy, Debug)]
enum PopKind {
    Heal,
    Wound,
    Fire,
}
#[derive(Clone, Copy, Debug)]
struct Pop {
    remaining: u32,
    kind: PopKind,
}
pub struct Gate {
    campaign: Campaign,
    turns: Vec<party::PersonalTurn>,
    formation_held: bool,
    march: Option<party::March>,
    checkpoint: Campaign,
    last_xp: u32,
    saves: Option<PathBuf>,
    units: Vec<Unit>,
    ally: Option<prague::Anezka>,
    sites: Vec<Site>,
    foreground: Vec<(usize, world::Foreground)>,
    map: nav::Map,
    crates: Vec<field::CrateCover>,
    phase: Phase,
    round: u32,
    rules: Rules,
    draft: planner::Draft,
    order: Vec<usize>,
    turn: usize,
    target: Option<usize>,
    guard: Defense,
    armed: Option<Attack>,
    aim: Option<(usize, u8)>,
    sprint: bool,
    remaining: f32,
    walk: Option<Walk>,
    pending: Option<Impact>,
    queue: ui::queue::Queue,
    timer: u32,
    waking: (u32, Vec<i32>),
    releases: Vec<turns::Release>,
    bites: Vec<turns::Bite>,
    rising: Vec<aftermath::Rise>,
    rng: u64,
    wits: wits::Wits,
    choices: choice::Ledger,
    note: String,
    history: Vec<String>,
    feed: Vec<combat_log::Entry>,
    /// The long log of today. Never saved.
    book: story::log::Book,
    known: story::places::Known,
    reload: Option<Campaign>,
    retry_in_pack: bool,
    resume: Option<resume::Quick>,
    exit: bool,
    panel: Panel,
    menu: menu::State,
    settings: Settings,
    desk: ui::Desk,
    display: interface::Display,
    lab: lighting::Lab,
    startup: bool,
    has_save: bool,
    /// The last autosave did not reach the disk.
    unsaved: bool,
    beat: Option<saver::Beat>,
    unreadable: bool,
    fresh: bool,
    keys: Keys,
    hud: hud::Hud,
    pop: Option<Pop>,
    pub(crate) verify_fast: bool,
    trails: bool,
    sound: acoustics::Scene,
    casts: Vec<spells::Cue>,
    wolf_models: Vec<i32>,
    story: prague::Stage,
    shelf: transfer::Shelf,
    items: ui::windows::Items,
    /// The new interface. It lives only while the game runs.
    ui: ui::Ui,
    tempo: ui::world::turns::Tempo,
}
impl Gate {
    /// Old campaigns have no item numbers. Assign them once on entry, before
    /// any checkpoint or turn snapshot, in both the game and the simulator.
    fn enter_campaign(seed: u64, mut c: Campaign, saves: Option<PathBuf>) -> Self {
        c.number_goods();
        Self::new(seed, c, saves)
    }

    fn new(seed: u64, c: Campaign, saves: Option<PathBuf>) -> Self {
        let verify_fast = saves.is_none();
        let keys = Keys::from_dir(saves.as_deref());
        let note = format!(
            "{}   {}   Scout ahead",
            c.objective(),
            keys.hint(Bind::Slot9)
        );
        Self {
            campaign: c.clone(),
            turns: vec![Default::default(); c.party.others.len()],
            // A saved group can span several steps. Distance alone must not
            // restart following on the first frame after a load.
            formation_held: c.party.others.iter().any(|m| m.at.is_some()),
            march: None,
            last_xp: c.xp(),
            checkpoint: {
                let mut c = c;
                c.road.hush();
                c
            },
            beat: None,
            menu: Default::default(),
            settings: Settings::load(saves.as_deref()),
            desk: Default::default(),
            lab: lighting::Lab::load(saves.as_deref()),
            display: Default::default(),
            startup: false,
            has_save: false,
            unsaved: false,
            unreadable: false,
            fresh: false,
            saves,
            units: vec![],
            ally: None,
            sites: vec![],
            foreground: vec![],
            map: nav::Map::default(),
            crates: Vec::new(),
            phase: Phase::Explore,
            round: 0,
            rules: Rules::default(),
            draft: planner::Draft::default(),
            order: vec![],
            turn: 0,
            target: None,
            guard: Defense::None,
            armed: None,
            aim: None,
            sprint: false,
            remaining: 0.,
            walk: None,
            pending: None,
            queue: Default::default(),
            timer: 0,
            waking: Default::default(),
            releases: Vec::new(),
            bites: Vec::new(),
            rising: Vec::new(),
            rng: seed.max(1),
            wits: wits::Wits::from_dice(seed.max(1)),
            choices: Default::default(),
            note,
            history: vec![],
            feed: vec![],
            book: Default::default(),
            known: Default::default(),
            reload: None,
            retry_in_pack: false,
            resume: None,
            exit: false,
            panel: Panel::World,
            keys,
            hud: hud::Hud::default(),
            pop: None,
            verify_fast,
            trails: true,
            sound: acoustics::Scene::default(),
            casts: Vec::new(),
            wolf_models: Vec::new(),
            story: Default::default(),
            shelf: Default::default(),
            items: Default::default(),
            ui: Default::default(),
            tempo: Default::default(),
        }
    }
    fn die(&mut self) -> u8 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % 10) as u8 + 1
    }
    fn hero(&self) -> &Unit {
        &self.units[HERO]
    }
    fn tune_fighter(campaign: &Campaign, mut f: Fighter) -> Fighter {
        f.mods.exploding = campaign.exploding;
        f.double_health = campaign.double_health;
        f
    }
    fn equipped_fighter(campaign: &Campaign, wounds: u8) -> Fighter {
        Self::fighter_with_gear(campaign, &campaign.bag, wounds)
    }
    fn fighter_with_gear(campaign: &Campaign, bag: &inventory::Bag, wounds: u8) -> Fighter {
        Self::fighter_stages(campaign, bag, wounds, campaign.infected, &mut |_, _| ())
    }
    /// The one way a sheet becomes a fighter. `see` looks at every stage, so
    /// that a trait on screen can say which stage gave which dot.
    fn fighter_stages(
        campaign: &Campaign,
        bag: &inventory::Bag,
        wounds: u8,
        infected: bool,
        see: &mut dyn FnMut(figures::body::Stage, &Fighter),
    ) -> Fighter {
        use figures::body::Stage;
        let mut f = bag.fighter(wounds, infected);
        f.mods.kit.beat = (campaign.rounds % 5) as u8;
        campaign.party.lead.apply(&mut f);
        see(Stage::Born, &f);
        campaign.apply_training(&mut f);
        see(Stage::Trained, &f);
        if let Some(v) = campaign.vitae() {
            v.apply(&mut f);
        }
        see(Stage::Blooded, &f);
        if campaign.capacity() != 100 * u32::from(KNIGHT.strength) {
            bag.adjust_load(&mut f, campaign.capacity());
        }
        Self::tune_fighter(campaign, f)
    }
    fn trace(&mut self, line: String) {
        log::info!("{} | round {} | {line}", self.campaign.title(), self.round);
        self.history.insert(0, line);
        self.history.truncate(160);
    }
    fn message(&mut self, line: impl Into<String>) {
        self.note = line.into();
        self.log(self.note.clone());
    }
    fn snapshot(&self) -> Campaign {
        let mut c = self.campaign.clone();
        self.record_party(&mut c);
        c.at = Some(self.hero().at);
        c.wounds = self.hero().f.wounds;
        c.bashing = self.hero().f.bashing;
        if let Some(v) = &mut c.journey.vitae {
            v.aggravated = self.hero().f.aggravated;
        }
        c
    }
    fn save(&mut self, manual: bool) {
        // The last dot is gone: the chronicle ends as soon as it can be shown.
        if self.startup || self.campaign.road.falling() {
            return;
        }
        if manual {
            self.quicksave();
            return;
        }
        if self.phase != Phase::Explore {
            return;
        }
        self.shelve();
        self.sync_xp(self.campaign.xp(), "Chronicle");
        self.sync_bar();
        let s = self.snapshot();
        // Retry and every exact turn rely on the checkpoint. A state that
        // cannot be saved must replace neither the last good one nor its file.
        if s.valid() {
            self.checkpoint = s.clone();
            self.checkpoint.road.hush();
            if let Some(dir) = &self.saves {
                s.save_soon(&dir.join("autosave.json"));
            }
        } else if self.saves.is_some() {
            // The good one may still wait for the disk. Its result comes first.
            self.settle_saves();
            // Told once, not again at every door.
            if !std::mem::replace(&mut self.unsaved, true) {
                self.message("Save failed. Your last save is kept.");
            }
        }
    }
    fn action_free(&self) -> bool {
        self.phase == Phase::Explore && (!self.rules.stepping || !self.hero().acted)
            || self.phase == Phase::Player
                && !self.hero().acted
                && !self.sprint
                && self.rules.extra.is_none()
    }
    fn movable(&self) -> bool {
        (self.rules.grip.is_none() || self.drags(HERO).is_some())
            && !self.hero().hostile().bound()
            && self.hero().f.mods.speed_divisor > 0
            && (self.action_free()
                || self.phase == Phase::Player && (self.sprint || self.walks_on()))
    }
    fn outnumbered(&self, opponent: Option<usize>) -> u8 {
        self.outnumbered_at(self.hero().at, opponent)
    }
    /// The same count for a place the hero is about to stand on.
    fn outnumbered_at(&self, at: Pos, opponent: Option<usize>) -> u8 {
        // Before a fight, whoever it will rouse around that place.
        let joins = |u: &Unit| {
            u.engaged || self.phase == Phase::Explore && opponent.is_some() && self.rousable(u)
        };
        let close = self
            .units
            .iter()
            .enumerate()
            .skip(self.team())
            .filter(|(i, u)| {
                let near = distance(at, u.at) <= self.reach(*i);
                u.alive() && joins(u) && (Some(*i) == opponent || near)
            })
            .count();
        close.saturating_sub(1).min(4) as u8
    }
    /// A foe in plain view that an alarm brings into the fight.
    fn rousable(&self, u: &Unit) -> bool {
        u.kind != Kind::Resident(Resident::Allatius)
            && !u.kind.neutral()
            && !u.dormant()
            && !u.unseen()
            && !self.campaign.journey.scene_waiting(u.key)
    }
    fn ready(&self) -> bool {
        let still = self.walk.is_none()
            && self.rules.loading.is_none()
            && self.timer == 0
            && self.waking.1.is_empty();
        (still || self.hud.world.calm.get()) && !matches!(self.phase, Phase::Ally | Phase::Defeat)
    }
    /// Asks as if the step or the blow that runs now were over already. What
    /// can be done then is not different for the moment it takes.
    fn at_rest<T>(&self, ask: impl FnOnce(&Self) -> T) -> T {
        let was = self.hud.world.calm.replace(true);
        let answer = ask(self);
        self.hud.world.calm.set(was);
        answer
    }
    fn current(&self) -> usize {
        self.order.get(self.turn).copied().unwrap_or(HERO)
    }
    fn refresh(&mut self, h: &Handle) {
        let aggravated = self.hero().f.aggravated;
        if let Some(v) = &mut self.campaign.journey.vitae {
            v.aggravated = aggravated;
        }
        self.units[HERO].f = self.clothed(HERO, &self.campaign, &self.campaign.bag);
        h.on(self.hero().id, |r, p, _| self.equipment(r, p));
        self.refresh_pose(h);
        self.owe(HERO);
    }
    /// The fighter this member is with a bag on. The wounds stay.
    fn clothed(&self, i: usize, sheet: &Campaign, bag: &inventory::Bag) -> Fighter {
        let old = &self.units[i].f;
        let mut f = Self::fighter_with_gear(sheet, bag, old.wounds);
        f.bashing = old.bashing;
        f
    }
    /// The same for a companion who isn't in control at the moment.
    fn refit(&mut self, h: &Handle, i: usize) {
        if i == HERO {
            self.refresh(h);
            return;
        }
        if self.units.get(i).is_none() {
            return;
        }
        self.redress(h, i);
        let u = &self.units[i];
        if u.alive() && !u.wolf_form() {
            world::stand(h, u.id);
        }
        self.owe(i);
    }
    /// Figures and looks of a companion, who may be walking meanwhile.
    fn redress(&mut self, h: &Handle, i: usize) {
        let Some(aggravated) = self.units.get(i).map(|u| u.f.aggravated) else {
            return;
        };
        if let Some(v) = self.vitae_mut(i) {
            v.aggravated = aggravated;
        }
        let sheet = self.campaign.sheet(i);
        self.units[i].f = self.clothed(i, &sheet, &sheet.bag);
        h.on(self.units[i].id, |r, p, _| Self::dress(&sheet.bag, r, p));
    }
}
