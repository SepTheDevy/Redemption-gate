//! The main tray has three independent lists. A consumable's identity is
//! the item itself, never a belt index, so running out cannot shift a drag
//! onto equipment or another command.
use super::{canvas::*, *};
use interface::TABS;
type Face = (Option<Bind>, &'static str, &'static str, Action);
const LEFT: i32 = 341;
const END: i32 = 929;
pub(super) const MOVES: usize = 1;
pub(super) const POWERS: usize = 2;
pub(super) const ITEMS: usize = 3;
pub(super) const REACTIONS: usize = 4;
pub(super) const CUSTOM: usize = 5;

const TAB_ORDER: [usize; 6] = [0, MOVES, REACTIONS, POWERS, CUSTOM, ITEMS];

pub(super) fn next_tab(tab: usize) -> usize {
    let i = TAB_ORDER.iter().position(|&n| n == tab).unwrap_or_default();
    TAB_ORDER[(i + 1) % TAB_ORDER.len()]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Tile {
    Gap,
    Skill(Plan),
    Use(Item),
    Blood(vitae::Power),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Cell {
    pub lane: usize,
    pub tile: Tile,
}

pub(super) fn retired_plan(value: &serde_json::Value) -> bool {
    matches!(value.as_str(), Some("Jump" | "Rest" | "Step" | "Stow"))
}

/// Preserve intentional gaps on the custom bar. validate_bar compacts the
/// ordinary lanes, where every cell must still point at an available action.
pub(super) fn read_slots<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<[Vec<Tile>; 5], D::Error> {
    use serde::Deserialize;
    let mut raw = serde_json::Value::deserialize(d)?;
    if let Some(lanes) = raw.as_array_mut() {
        for lane in lanes {
            if let Some(tiles) = lane.as_array_mut() {
                for tile in tiles {
                    // Also a move this build does not know: a gap, not the
                    // loss of the whole bar.
                    if tile.get("Skill").is_some_and(retired_plan)
                        || serde_json::from_value::<Tile>(tile.clone()).is_err()
                    {
                        *tile = "Gap".into();
                    }
                }
            }
        }
    }
    serde_json::from_value(raw).map_err(serde::de::Error::custom)
}

// The first layouts used five pages of twelve numbered cards. Later
// layouts use the Plan itself. Never shift old numbers onto another move.
fn old_card(i: usize) -> Option<Plan> {
    match i {
        0..=46 => maneuvers::catalog().get(i).map(|e| e.0),
        48 => Some(Plan::Will),
        49 => Some(Plan::Pain),
        51 => Some(Plan::Salve),
        52 => Some(Plan::Antidote),
        53 => Some(Plan::Torch),
        54 => Some(Plan::Hide),
        57 => Some(Plan::Sheathe),
        58 => Some(Plan::Swap),
        59 => Some(Plan::Dual),
        _ => None,
    }
}

const STARTER: [Plan; 5] = [
    Plan::Will,
    Plan::Pain,
    Plan::Aim,
    Plan::Hail(2),
    Plan::Pair(Defense::Parry(0), Attack::Strike),
];

pub(super) const USABLE: [Item; 8] = [
    Item::Flask,
    Item::Minor,
    Item::Elixir,
    Item::Major,
    Item::Remedy,
    Item::Torch,
    Item::Holy,
    Item::Stake,
];

fn plan_action(p: Plan) -> Action {
    match p {
        Plan::Single(k) => Action::Select(k),
        Plan::Guard(d) => Action::Defend(d),
        _ => Action::Plan(p),
    }
}
// Reuse the game's own ability and equipment images. Composite maneuvers
// carry a smaller second-action badge, independent of their assigned key.
pub(super) fn plan_icon(p: Plan, item: Item) -> &'static str {
    use Attack::*;
    match p {
        Plan::Series(s) => s.0[0].map_or(item.icon(), |step| step.icon()),
        Plan::Guard(d) | Plan::Pair(d, _) => match d {
            Defense::Parry(_) => "ShieldCrossIcon",
            Defense::Dodge(_) => "CelerityIcon",
            Defense::Block(_) => "ShieldNormanIcon",
            _ => item.icon(),
        },
        Plan::Hail(_) => "compositeBowIcon",
        Plan::Single(Called(Delivery::Bow, ..)) => Item::Bow.icon(),
        Plan::Single(Called(Delivery::Throw, ..)) => "throwingKnifeIcon",
        Plan::Single(Called(Delivery::Melee, ..)) => Item::Sword.icon(),
        Plan::Single(Great) => "BloodStrengthIcon",
        Plan::Single(Head) => "EyesOfTheBeastIcon",
        Plan::Single(Precise) => "TrueSightIcon",
        Plan::Single(Limb) => "AtrophyIcon",
        Plan::Single(Bypass) => "DaggerThornsIcon",
        Plan::Single(Kick) => "scorpionsTouchIcon",
        Plan::Single(Punch) => "PotenceIcon",
        Plan::Single(Sweep) => "quarterstaffIcon",
        Plan::Single(Tackle) => "BloodStaminaIcon",
        Plan::Single(Clinch) => "beckoningIcon",
        Plan::Single(Hold) => "bondsIcon",
        Plan::Single(Crush) => "bloodRageIcon",
        Plan::Single(Disarm) => "brassKnucklesIcon",
        Plan::Single(Throw) => "throwingKnifeIcon",
        Plan::Single(Suppress) => "compositeBowIcon",
        Plan::Single(Impale) => "ammoStakesIcon",
        Plan::Aim => "TrueSightIcon",
        Plan::Reload(_) => Item::Nine.icon(),
        Plan::Escape => "FlashIcon",
        Plan::Release => "boneKeyIcon",
        Plan::Feint => "mirrorVisageIcon",
        Plan::Prone => "earthMeldIcon",
        Plan::Rise(_) => "vigorMortisIcon",
        Plan::Ready(_) => "swordBastardIcon",
        Plan::Delay => "etriusJournalIcon",
        Plan::Run => "bloodDexterityIcon",
        Plan::Salve => "bloodHealingIcon",
        Plan::Hide => "CloakOfShadowsIcon",
        Plan::Will => "trueFaithIcon",
        Plan::Pain => "FortitudeIcon",
        Plan::Swap => "archersSwordIcon",
        Plan::Sheathe => "swordScimitarIcon",
        _ => item.icon(),
    }
}
fn badge(c: &mut Canvas, [x, y, w, h]: Box2, action: Action) {
    if let Action::Plan(Plan::Series(s)) = action
        && let Some(last) = s.0.into_iter().flatten().next_back()
    {
        let side = w / 2;
        let (a, b) = (x + w - side - 1, y + h - side - 1);
        c.rect([a, b, side, side], INK);
        c.border([a, b, side, side], SEA);
        c.emblem(last.icon(), [a, b, side, side], 1.26, AMBER);
        c.diamond(x + 5, y + h - 5, 3, MINT);
        return;
    }
    let extra = match action {
        Action::Plan(Plan::Pair(_, Attack::Strike) | Plan::Rise(true) | Plan::Ready(true)) => {
            Item::Sword
        }
        Action::Plan(Plan::Pair(_, Attack::Shot)) => Item::Bow,
        Action::Plan(Plan::Pair(_, Attack::Riposte)) => Item::Dagger,
        Action::Plan(Plan::Hail(n)) => {
            c.rect([x + w - 19, y + h - 14, 18, 13], INK);
            c.right(x + w - 3, y + h - 3, &format!("x{n}"), SILVER, SMALL);
            return;
        }
        _ => return,
    };
    let side = w * 9 / 20;
    let (a, b) = (x + w - side - 1, y + h - side - 1);
    c.rect([a, b, side, side], INK);
    c.border([a, b, side, side], RIM);
    c.emblem(extra.icon(), [a, b, side, side], 1.26, AMBER);
}
fn plan_key(p: Plan) -> Option<Bind> {
    Some(match p {
        Plan::Single(Attack::Strike) => Bind::Slot1,
        Plan::Single(Attack::Head) => Bind::Slot2,
        Plan::Single(Attack::Great) => Bind::Slot3,
        Plan::Single(Attack::Shot) => Bind::Slot4,
        Plan::Single(Attack::Water) => Bind::Slot5,
        Plan::Single(Attack::Stake) => Bind::Slot6,
        Plan::Guard(Defense::Parry(0)) => Bind::Slot7,
        Plan::Guard(Defense::Dodge(0)) => Bind::Slot8,
        Plan::Guard(Defense::Block(0)) => Bind::Block,
        Plan::Pair(Defense::Parry(0), Attack::Strike) => Bind::Multi,
        Plan::Pair(Defense::Parry(0), Attack::Riposte) => Bind::Riposte,
        Plan::Hail(2) => Bind::Hail,
        Plan::Aim => Bind::Aim,
        Plan::Delay => Bind::Delay,
        Plan::Run => Bind::Run,
        Plan::Single(Attack::Throw) => Bind::Throw,
        Plan::Single(Attack::Tackle) => Bind::Tackle,
        Plan::Dual => Bind::Dual,
        Plan::Swap => Bind::Swap,
        Plan::Sheathe => Bind::Sheathe,
        Plan::Will => Bind::Spend,
        Plan::Pain => Bind::Pain,
        Plan::Hide => Bind::Sneak,
        Plan::Antidote => Bind::Antidote,
        Plan::Torch => Bind::Torch,
        _ => return None,
    })
}
/// How many of an item the leading person can use. None of what is of no use.
pub(super) fn offered(c: &Campaign, i: Item) -> u16 {
    let vampire = c.vitae().is_some();
    match i {
        Item::Flask if !vampire => 0,
        Item::Remedy if vampire && !c.infected => 0,
        _ if vampire && i.healing() > 0 => 0,
        _ => c.bag.count(i),
    }
}
pub(super) fn can_pin(p: Plan) -> bool {
    !matches!(
        p,
        Plan::Salve | Plan::Antidote | Plan::Torch | Plan::Single(Attack::Water | Attack::Stake)
    ) && maneuvers::entry(p).is_some()
}

pub(super) fn defaults() -> [Vec<Tile>; 5] {
    use Attack::*;
    use Plan::*;
    use Tile::Skill;
    let (parry, dodge, block) = (Defense::Parry(0), Defense::Dodge(0), Defense::Block(0));
    // The top two rows hold the most common actions. Additional rows
    // reveal the less common targeted strikes and grapple actions.
    let moves = [
        Single(Strike),
        Single(Head),
        Single(Great),
        Single(Shot),
        Single(Sweep),
        Guard(parry),
        Guard(dodge),
        Guard(block),
        Run,
        Single(Tackle),
        Single(Throw),
        Single(Kick),
        Single(Punch),
        Single(Disarm),
        Single(Limb),
        Single(Precise),
        Single(Bypass),
        Prone,
        Rise(false),
        Single(Clinch),
        Single(Hold),
        Single(Crush),
        Escape,
        Release,
        Ready(false),
        Delay,
    ];
    let powers = [
        Will,
        Pain,
        Aim,
        Hail(2),
        Hail(3),
        Single(Suppress),
        Single(Impale),
        Feint,
        Dual,
        Rise(true),
        Ready(true),
        Hide,
        Swap,
        Sheathe,
    ];
    [
        moves.into_iter().map(Skill).collect(),
        powers.into_iter().map(Skill).collect(),
        USABLE.into_iter().map(Tile::Use).collect(),
        maneuvers::choices(1)
            .into_iter()
            .map(|e| Skill(e.0))
            .collect(),
        STARTER.into_iter().map(Skill).collect(),
    ]
}

#[derive(Debug)]
struct Group {
    lane: usize,
    // Learned moves precede user pins on All, without shifting saved slots.
    learned: usize,
    tiles: Vec<Tile>,
    x: i32,
    cols: i32,
}
impl Group {
    fn pages(&self, rows: i32) -> usize {
        let n =
            self.tiles.len() + usize::from(self.lane == CUSTOM && !self.tiles.contains(&Tile::Gap));
        n.div_ceil((self.cols * rows) as usize).max(1)
    }
}
fn next_empty(pins: &[Tile]) -> usize {
    pins.iter()
        .position(|&a| a == Tile::Gap)
        .unwrap_or(pins.len())
}
fn trim_empty(pins: &mut Vec<Tile>) {
    while pins.last() == Some(&Tile::Gap) {
        pins.pop();
    }
}
impl Settings {
    /// Move to an empty cell without compacting the rest of the layout.
    /// Dropping on an occupied entry inserts a new pin before it.
    fn put_pin(&mut self, tile: Tile, pos: usize) {
        let pins = &mut self.slots[CUSTOM - 1];
        if let Some(k) = pins.iter().position(|&a| a == tile) {
            pins[k] = Tile::Gap;
        }
        let pos = pos.min(127);
        if pins.len() <= pos {
            pins.resize(pos + 1, Tile::Gap);
        }
        if pins[pos] == Tile::Gap {
            pins[pos] = tile;
        } else {
            pins.insert(pos, tile);
        }
        trim_empty(pins);
    }

    // Migrate old numeric favourites by maneuver, excluding old panel,
    // equipment, empty-belt and duplicate entries. Old numbering mixed
    // different kinds of tile together in the same list.
    pub(super) fn validate_bar(&mut self) {
        if let Some(old) = self.order.take() {
            let convert = |&id: &usize| {
                let i = match id {
                    0 => 0,
                    1 => 4,
                    2 => 1,
                    3 => 24,
                    6 => 12,
                    7 => 13,
                    21 => 25,
                    22 => 46,
                    23 => 45,
                    28..=87 => id - 28,
                    _ => return None,
                };
                old_card(i).map(Tile::Skill)
            };
            if !old[0].is_empty() || !old[1].is_empty() {
                self.slots[MOVES - 1] = old[0]
                    .iter()
                    .chain(&old[1])
                    .take(256)
                    .filter_map(convert)
                    .collect();
            }
            if !old[2].is_empty() {
                self.slots[REACTIONS - 1] = old[2].iter().take(128).filter_map(convert).collect();
            }
            if !old[CUSTOM].is_empty() {
                let mut pins = Vec::new();
                for &id in old[CUSTOM].iter().take(128) {
                    if let Some(plan) = id.checked_sub(28).and_then(old_card)
                        && can_pin(plan)
                        && !pins.contains(&Tile::Skill(plan))
                    {
                        pins.push(Tile::Skill(plan));
                    }
                }
                if !pins.is_empty() {
                    self.slots[CUSTOM - 1] = pins;
                }
            }
            // Show the new combined layout on the first launch after upgrading.
            self.tab = 0;
            if self.cuts == [[6, 10], [6, 9], [5, 8]][self.scale] {
                self.reset_widths();
            }
        }
        let base = defaults();
        for (i, slots) in self.slots.iter_mut().enumerate() {
            let mut out = Vec::new();
            for &tile in slots.iter().take(128) {
                if tile == Tile::Gap && i == CUSTOM - 1 {
                    out.push(Tile::Gap);
                    continue;
                }
                let valid = if i == CUSTOM - 1 {
                    matches!(tile, Tile::Skill(p) if can_pin(p)) || matches!(tile, Tile::Blood(_))
                } else {
                    base[i].contains(&tile)
                };
                if valid && !out.contains(&tile) {
                    out.push(tile);
                }
            }
            if i != CUSTOM - 1 {
                for &tile in &base[i] {
                    if !out.contains(&tile) {
                        out.push(tile);
                    }
                }
            }
            trim_empty(&mut out);
            *slots = out;
        }
    }

    pub(super) fn favourites(&self) -> &[Tile] {
        &self.slots[CUSTOM - 1]
    }

    fn groups(&self, count: impl Fn(Item) -> u16) -> Vec<Group> {
        let mut sections = Vec::new();
        let mut add = |lane: usize, x: i32, cols: i32| {
            let mut tiles = self.slots[lane - 1].clone();
            let mut learned = 0;
            if lane == CUSTOM {
                let powers = &self.slots[POWERS - 1];
                for pin in &mut tiles {
                    if matches!(*pin, Tile::Blood(_)) && !powers.contains(pin) {
                        *pin = Tile::Gap;
                    }
                }
                if self.tab == 0 {
                    use vitae::Power::*;
                    let start: Vec<_> = powers
                        .iter()
                        .copied()
                        .filter(|t| {
                            matches!(t,Tile::Blood(p) if !matches!(p,Mend|Feed|Strength))
                                && !tiles.contains(t)
                        })
                        .collect();
                    learned = start.len();
                    tiles.splice(0..0, start);
                }
            }
            tiles.retain(|tile| match *tile {
                Tile::Gap => lane == CUSTOM,
                Tile::Blood(_) => true,
                Tile::Use(i) => count(i) > 0,
                Tile::Skill(Plan::Single(
                    Attack::Head | Attack::Precise | Attack::Limb | Attack::Bypass,
                )) if lane == MOVES && self.tab == 0 => false,
                Tile::Skill(_) => {
                    lane != MOVES || self.tab != 0 || !self.favourites().contains(tile)
                }
            });
            if lane == MOVES && self.tab == 0 {
                tiles.truncate((cols * self.rows).min(20) as usize);
            }
            sections.push(Group {
                lane,
                learned,
                tiles,
                x,
                cols,
            });
        };
        if self.tab == 0 {
            let [a, b] = self.cuts;
            let p = self.pitch();
            add(MOVES, LEFT, a);
            add(CUSTOM, LEFT + a * p + 10, b - a);
            add(ITEMS, LEFT + b * p + 20, self.columns() - b);
        } else {
            add(self.tab, LEFT + 10, self.columns());
        }
        sections
    }

    fn rearrange(&mut self, from: Cell, to: Cell) -> bool {
        if from.lane != to.lane {
            return false;
        }
        let items = &mut self.slots[from.lane - 1];
        let index = |tile| items.iter().position(|&a| a == tile);
        let (Some(a), Some(b)) = (index(from.tile), index(to.tile)) else {
            return false;
        };
        items.swap(a, b);
        true
    }

    pub(super) fn over_bar(&self, point: Point) -> bool {
        inside(
            [
                LEFT - 4,
                self.bar_top(),
                END - LEFT + 4,
                711 - self.bar_top(),
            ],
            point,
        )
    }
}
impl Gate {
    pub(super) fn shortcut(&self, plan: Plan) -> Option<Bind> {
        (0..12)
            .map(Bind::numbered)
            .find(|&b| self.keys.override_plan(b) == Some(plan) && !self.keys.name(b).is_empty())
            .or_else(|| plan_key(plan).filter(|&b| self.keys.override_plan(b).is_none()))
    }

    pub(super) fn face(&self, tile: Tile) -> Face {
        match tile {
            Tile::Gap => unreachable!("empty slot has no action"),
            Tile::Blood(p) => (None, p.label(), p.icon(), Action::Blood(p)),
            Tile::Skill(Plan::Single(Attack::Shot)) if self.campaign.bag.gun().is_some() => {
                let g = self.campaign.bag.gun().unwrap();
                (
                    None,
                    "Shoot",
                    g.item().icon(),
                    Action::Select(g.shot(FireMode::Single)),
                )
            }
            Tile::Skill(p) => {
                let (_, name, _, item) = maneuvers::entry(p).expect("validated skill");
                let icon = if p == Plan::Single(Attack::Strike) {
                    self.campaign
                        .bag
                        .get(Slot::Main)
                        .map_or("PotenceIcon", Item::icon)
                } else {
                    plan_icon(p, item)
                };
                (self.shortcut(p), name, icon, plan_action(p))
            }
            Tile::Use(i) => {
                let belt = self
                    .campaign
                    .belt
                    .iter()
                    .position(|&a| a == i)
                    .map(|n| [Bind::Belt1, Bind::Belt2, Bind::Belt3][n]);
                let (bind, cmd) = match i {
                    Item::Holy => (
                        self.shortcut(Plan::Single(Attack::Water)),
                        Action::Select(Attack::Water),
                    ),
                    Item::Stake => (
                        self.shortcut(Plan::Single(Attack::Stake)),
                        Action::Select(Attack::Stake),
                    ),
                    Item::Remedy => (Some(Bind::Antidote), Action::Item(i)),
                    Item::Torch => (Some(Bind::Torch), Action::Item(i)),
                    _ => (None, Action::Item(i)),
                };
                (
                    belt.filter(|&b| !self.keys.name(b).is_empty()).or(bind),
                    i.name(),
                    i.icon(),
                    cmd,
                )
            }
        }
    }

    pub(super) fn edit_pin(&mut self, plan: Plan, slot: Option<usize>) {
        if !can_pin(plan) {
            return;
        }
        self.edit_tile(Tile::Skill(plan), slot)
    }
    pub(super) fn edit_tile(&mut self, tile: Tile, slot: Option<usize>) {
        let name = match tile {
            Tile::Skill(Plan::Series(series)) => series.name(),
            Tile::Skill(plan) if can_pin(plan) => maneuvers::entry(plan).unwrap().1.to_string(),
            Tile::Blood(p)
                if self.settings.slots[POWERS - 1].contains(&tile)
                    || self.settings.favourites().contains(&tile) =>
            {
                p.label().to_owned()
            }
            _ => return,
        };
        let pins = &mut self.settings.slots[CUSTOM - 1];
        if slot.is_none()
            && let Some(k) = pins.iter().position(|&i| i == tile)
        {
            pins[k] = Tile::Gap;
            trim_empty(pins);
            self.note = format!("Removed {name} from the middle bar.");
        } else {
            let at = slot.unwrap_or_else(|| next_empty(pins));
            if pins.len() >= 128
                && !pins.contains(&tile)
                && (at >= pins.len() || pins[at] != Tile::Gap)
            {
                self.note = "The middle bar is full. Remove a pin first.".into();
                return;
            }
            self.settings.put_pin(tile, at);
            self.note = if slot.is_some() {
                format!("Placed {name} in middle slot {}.", at + 1)
            } else {
                format!("Added {name} to the middle bar.")
            };
            if matches!(self.settings.tab, 0 | CUSTOM) {
                let [a, b] = self.settings.cuts;
                let cols = if self.settings.tab == 0 {
                    b - a
                } else {
                    self.settings.columns()
                };
                let offset = self
                    .settings
                    .groups(|_| 1)
                    .iter()
                    .find(|g| g.lane == CUSTOM)
                    .map_or(0, |g| g.learned);
                self.hud.page = (at + offset) / (cols * self.settings.rows) as usize;
            }
        }
        self.save_interface();
    }

    fn drop_cell(&mut self, from: Cell, target: Option<Cell>, at: Point) {
        let s = &self.settings;
        let pos = s
            .groups(|_| 1)
            .iter()
            .find(|g| g.lane == CUSTOM)
            .and_then(|g| {
                let p = s.pitch();
                let (x, y) = self.layout().bar(at);
                let (x, y) = (x - g.x, y - s.bar_top());
                if !inside([0, 0, g.cols * p, s.rows * p], (x, y))
                    || x % p >= p - 2
                    || y % p >= p - 2
                {
                    return None;
                }
                let page = self.hud.page.min(g.pages(s.rows) - 1);
                (page * (g.cols * s.rows) as usize + (x / p + y / p * g.cols) as usize)
                    .checked_sub(g.learned)
            });
        if let Some(to) = target
            && self.settings.rearrange(from, to)
        {
            self.save_interface();
            self.note = "Layout saved. Keys stay with their actions.".into();
        } else if let Some(k) = pos
            && matches!(from.tile, Tile::Blood(_))
        {
            self.settings.put_pin(from.tile, k);
            self.save_interface();
        } else if let Some(k) = pos
            && let Tile::Skill(plan) = from.tile
        {
            if from.lane == CUSTOM {
                self.settings.put_pin(from.tile, k);
                self.save_interface();
                self.note = "Position saved.".into();
            } else if from.lane == MOVES {
                self.edit_pin(plan, Some(k));
            }
        } else if let Some(to) = target
            && (from.lane == ITEMS || to.lane == ITEMS)
        {
            self.note = "Usable items stay in their own section.".into();
        } else if from.lane == CUSTOM
            && self.settings.tab == 0
            && pos.is_none()
            && let Some(to) = target
            && to.lane == MOVES
            && let Tile::Skill(p) = from.tile
        {
            self.edit_pin(p, None);
        }
    }
    pub(super) fn resize_panel(&mut self, at: Point, release: bool) {
        let Some((id, (x, _), before)) = self.hud.resize else {
            return;
        };
        if id < 2 {
            let amount = ((at.0 - x) as f32 / self.settings.pitch() as f32).round() as i32;
            let mut updated = before;
            updated[id] = if id == 0 {
                (before[0] + amount).clamp(2, before[1] - 2)
            } else {
                (before[1] + amount).clamp(before[0] + 2, self.settings.columns() - 2)
            };
            self.settings.cuts = updated;
            self.hud.page = 0;
        }
        if release {
            self.hud.resize = None;
            self.save_interface();
        }
    }
    pub(super) fn bar_input(&mut self, h: &Handle, at: Point, event: MouseEventKind) -> bool {
        if self.panel != Panel::World
            || self.new_screen()
            || self.phase == Phase::Defeat
            || self.hud.hidden
            || self.hud.pinned.is_some() && self.hud.hit(at) == Some(Action::Cancel)
        {
            return false;
        }
        let hit = self.hud.hit(at);
        let cell = self.hud.cells().find(|(r, ..)| inside(*r, at));
        match event {
            MouseEventKind::Button(MouseButton::Left, false) if self.hud.resize.is_some() => {
                self.resize_panel(at, true);
                return true;
            }
            MouseEventKind::Button(MouseButton::Left, false) if self.hud.moving.is_some() => {
                let (from, origin, _) = self.hud.moving.take().unwrap();
                let dst = cell.map(|c| c.1);
                if origin.0.abs_diff(at.0) + origin.1.abs_diff(at.1) < 6 && dst == Some(from) {
                    if let Some(a) = hit {
                        self.act(h, a);
                    }
                } else if dst != Some(from) {
                    self.drop_cell(from, dst, at);
                }
                return true;
            }
            MouseEventKind::Button(MouseButton::Right, true)
                if hit == Some(Action::Blood(vitae::Power::Art(discipline::Art::Flame)))
                    && self.hud.moving.is_none()
                    && self.hud.resize.is_none()
                    && self.campaign.has_dots(training::FLAMES) > 1
                    && (self.settings.locked
                        || cell.is_none_or(|(_, entry, _)| entry.lane != CUSTOM)) =>
            {
                let current = self.casting_level(discipline::Art::Flame);
                self.hud.flame_level = current.saturating_sub(1);
                self.hud.pinned = None;
                return true;
            }
            MouseEventKind::Button(MouseButton::Right, true)
                if !self.settings.locked
                    && self.hud.moving.is_none()
                    && self.hud.resize.is_none() =>
            {
                if let Some((_, Cell { lane: CUSTOM, tile }, _)) = cell {
                    self.edit_tile(tile, None);
                    return true;
                }
            }
            MouseEventKind::Button(MouseButton::Left, true) => {
                if let Some(Action::Divider(n)) = hit {
                    if self.settings.locked {
                        self.note = "Unlock the bar to drag the dividers.".into();
                    } else {
                        self.hud.resize = Some((n, at, self.settings.cuts));
                    }
                    return true;
                }
                if !self.settings.locked
                    && let Some((_, idx, icon)) = cell
                {
                    if self.keys.shifted() {
                        if matches!(idx.tile, Tile::Skill(_) | Tile::Blood(_)) {
                            self.edit_tile(idx.tile, None);
                        } else {
                            self.note = "Usable items stay in their own section.".into();
                        }
                    } else {
                        self.hud.moving = Some((idx, at, icon));
                    }
                    return true;
                }
            }
            MouseEventKind::Wheel(v) => {
                if self.settings.over_bar(self.layout().bar(at)) {
                    if self.hud.moving.is_none() {
                        let n = v.signum();
                        self.adjust(if self.keys.ctrl() {
                            Adjust::Scale(n)
                        } else if self.keys.shifted() {
                            Adjust::Rows(n)
                        } else {
                            Adjust::Page(-n)
                        });
                    }
                    return true;
                }
                if self.settings.log && inside(self.log_rect(), self.layout().right(at)) {
                    let max = self.feed.len().saturating_sub(self.log_lines());
                    self.hud.log_scroll =
                        (self.hud.log_scroll as i32 + v.signum() * 2).clamp(0, max as i32) as usize;
                    return true;
                }
                if self.hover_minimap(at) {
                    self.adjust(Adjust::Zoom(v.signum()));
                    return true;
                }
            }
            _ => {}
        }
        false
    }
    pub(super) fn hover_minimap(&self, (x, y): Point) -> bool {
        (x - 1163 - self.layout().dx).pow(2) + (y - 111).pow(2) <= 94 * 94
    }
    /// Editing uses a different command from declaring a maneuver. Even
    /// disabled combat actions can be pinned safely outside combat.
    pub(super) fn customize(&self, c: &mut Canvas, page: usize, slot: Option<usize>) {
        let pins: Vec<_> = self
            .settings
            .favourites()
            .iter()
            .copied()
            .filter(|&t| t != Tile::Gap)
            .collect();
        c.panel([91, 45, 1098, 625]);
        let heading = slot.map_or_else(
            || "Customize the middle bar".to_owned(),
            |i| format!("Choose a move for middle slot {}", i + 1),
        );
        c.txt(125, 94, &heading, SILVER, DISPLAY);
        c.right(1155, 90, &format!("{} pinned", pins.len()), MINT, TITLE);
        c.txt(
            126,
            120,
            if slot.is_some() {
                "Choose a card to fill this square. A teal card moves here from its current slot."
            } else {
                "Click to add or remove a maneuver. Changes are saved immediately."
            },
            DIM,
            BODY,
        );
        self.plan_button(c, [812, 61, 174, 40]);
        let count = self.settings.slots[POWERS - 1].len();
        let pages = count.div_ceil(28).max(1);
        let mut tabs = vec![(0, "Moves".to_owned())];
        for n in 0..pages {
            tabs.push((
                if n == 0 { 1 } else { n + 2 },
                if pages == 1 {
                    "Powers".to_owned()
                } else {
                    format!("Powers   {} / {pages}", n + 1)
                },
            ));
        }
        tabs.push((2, "Defense".into()));
        let span = 1036 / tabs.len() as i32;
        for (index, (i, label)) in tabs.into_iter().enumerate() {
            c.button(
                [122 + span * index as i32, 139, span - 4, 36],
                &label,
                if i == page {
                    Action::Block
                } else {
                    Action::Open(Panel::Customize(i, slot))
                },
                page == i,
            );
        }
        let lane = match page {
            0 => MOVES,
            2 => REACTIONS,
            _ => POWERS,
        };
        let start = page.saturating_sub(2) * 28;
        let columns = if lane == REACTIONS { 3 } else { 4 };
        let width = 1036 / columns;
        let compact = lane == MOVES || self.settings.slots[lane - 1].len() > columns as usize * 4;
        let height = if compact { 53 } else { 94 };
        for (n, &tile) in self.settings.slots[lane - 1]
            .iter()
            .skip(start)
            .take(28)
            .enumerate()
        {
            let (act, blurb, odds) = match tile {
                Tile::Skill(plan) => (
                    Action::Favorite(plan),
                    self.plan_blurb(plan).unwrap_or_default().to_owned(),
                    self.plan_odds(plan),
                ),
                Tile::Blood(p) => (
                    Action::PinPower(p),
                    self.blood_tip(p)[0].clone(),
                    String::new(),
                ),
                _ => continue,
            };
            let (bind, name, icon, cmd) = self.face(tile);
            let (x, y) = (
                122 + n as i32 % columns * width,
                188 + n as i32 / columns * height,
            );
            let r = [x, y, width - 4, height - 4];
            let hot = c.zone(r, act);
            let pinned = pins.contains(&tile);
            c.rect(
                r,
                if hot {
                    0xff42312b
                } else if pinned {
                    0xff183030
                } else {
                    0xff1a191e
                },
            );
            c.border(
                r,
                if hot {
                    SILVER
                } else if pinned {
                    SEA
                } else {
                    0xff403538
                },
            );
            let (rr, left, top) = if compact {
                ([x + 5, y + 4, 41, 41], 54, 21)
            } else {
                ([x + 8, y + 18, 51, 52], 67, 27)
            };
            c.icon(icon, rr, 1.15);
            badge(c, rr, cmd);
            c.txt(
                x + left,
                y + top,
                &c.fit(name, BODY, width - left - 31),
                if pinned { MINT } else { IVORY },
                BODY,
            );

            c.txt(
                x + left,
                y + top + 20,
                &c.fit(&blurb, SMALL, width - left - 13),
                DIM,
                SMALL,
            );
            if !compact {
                let key = bind.map_or_else(String::new, |b| self.keys.name(b));
                c.txt(
                    x + left,
                    y + 71,
                    &c.fit(&odds, SMALL, width - left - 17 - c.width(SMALL, &key)),
                    if pinned { MINT } else { SILVER },
                    SMALL,
                );
                c.right(x + width - 13, y + 71, &key, IVORY, SMALL);
            }
            if pinned {
                c.diamond(x + width - 22, y + 16, 6, MINT);
                c.diamond(x + width - 22, y + 16, 3, SEA);
            } else {
                c.center(x + width - 22, y + 21, "+", SILVER, BODY);
            }
            if hot {
                let mut lines = match tile {
                    Tile::Blood(p) => self.blood_tip(p),
                    _ => vec![blurb],
                };
                lines.push(
                    if slot.is_some() {
                        "Place here"
                    } else if pinned {
                        "Unpin"
                    } else {
                        "Pin to middle bar"
                    }
                    .into(),
                );
                c.tooltip(r, name, lines);
            }
        }
        c.line((123, 573), (1157, 573), EDGE);
        c.txt(125, 596, "Middle bar", SILVER, BODY);
        if pins.is_empty() {
            c.txt(
                125,
                632,
                "No powers pinned. Choose one above to get started.",
                DIM,
                BODY,
            );
        }
        for (i, &pin) in pins.iter().take(17).enumerate() {
            let act = match pin {
                Tile::Skill(p) => Action::Favorite(p),
                Tile::Blood(p) => Action::PinPower(p),
                _ => continue,
            };
            let (_, name, icon, cmd) = self.face(pin);
            let r = [125 + 45 * i as i32, 605, 41, 41];
            let hot = c.zone(r, act);
            c.rect(r, INK);
            c.icon(icon, [r[0] + 3, 608, 35, 35], 1.2);
            badge(c, r, cmd);
            c.border(r, if hot { IVORY } else { RIM });
            let hint = if slot.is_some() {
                "Click to move this power to the selected square."
            } else {
                "Click to remove this power."
            };
            let title = match pin {
                Tile::Skill(Plan::Series(series)) => series.name(),
                _ => name.to_owned(),
            };
            c.tooltip(r, title, vec![hint.into()]);
        }
        if pins.len() > 17 {
            c.txt(900, 632, &format!("+{}", pins.len() - 17), SILVER, BODY);
        }
        c.button(
            [974, 602, 181, 45],
            if slot.is_some() { "Cancel" } else { "Done" },
            Action::Close,
            true,
        );
    }

    // Only the active sheet contributes blood powers. Leave the mortal
    // profile untouched when it shares an interface file with a later save.
    pub(super) fn blood_bar(&mut self) {
        Self::apply_powers(&mut self.settings, &self.campaign);
        self.sync_bar();
    }
    pub(super) fn apply_powers(s: &mut Settings, campaign: &Campaign) {
        use vitae::Power::*;
        let lane = &mut s.slots[POWERS - 1];
        lane.retain(|t| !matches!(t, Tile::Blood(_)));
        let Some(v) = campaign.vitae() else {
            s.slots[CUSTOM - 1].retain(|t| !matches!(t, Tile::Blood(_)));
            return;
        };
        let mut learned = Vec::new();
        if campaign.secrecy() > 0 {
            learned.push(Silence);
        }
        if campaign.secrecy() > 1 {
            learned.push(Unseen);
        }
        if v.potence > 0 {
            learned.push(Potence);
        }
        if v.celerity > 0 {
            learned.push(Celerity);
        }
        if campaign.insight(campaign.party.lead) > 0 {
            learned.push(Senses);
            if campaign.insight(campaign.party.lead) >= 2 {
                learned.push(Soul);
            }
        }
        if Self::equipped_fighter(campaign, 0).fortitude > 0 {
            learned.push(Fortitude);
        }
        if campaign.has_dots(training::PROTEAN) >= 2 {
            learned.push(Feral);
        }
        if campaign.necromancer() {
            learned.push(Hordes);
        }
        learned.extend(
            discipline::Art::ALL
                .iter()
                .copied()
                .filter(|a| a.learned(campaign))
                .map(Art),
        );
        let powers = [Mend, Feed, Strength].map(Tile::Blood);
        lane.splice(0..0, learned.into_iter().map(Tile::Blood).chain(powers));
        let pins = &mut s.slots[CUSTOM - 1];
        if !pins.iter().any(|t| matches!(t, Tile::Blood(_))) && pins.len() <= 125 {
            pins.splice(0..0, powers);
        }
    }
    // Resolve the current bag every frame. Saved cells store the preferred
    // order, never quantities, ownership or the last character's eligibility.
    fn tray_groups(&self) -> Vec<Group> {
        let c = &self.campaign;
        self.settings.groups(|i| offered(c, i))
    }

    pub(super) fn action_tray(&self, c: &mut Canvas) {
        let s = &self.settings;
        let y = s.bar_top();
        let pitch = s.pitch();
        let groups = self.tray_groups();
        let pages = groups.iter().map(|g| g.pages(s.rows)).max().unwrap_or(1);
        c.pages = pages;
        let page = self.hud.page.min(pages - 1);
        for (index, g) in groups.iter().enumerate() {
            let per_page = (g.cols * s.rows) as usize;
            let skip = page.min(g.pages(s.rows) - 1) * per_page;
            for k in 0..per_page {
                let r = [
                    g.x + (k as i32 % g.cols) * pitch,
                    y + (k as i32 / g.cols) * pitch,
                    pitch - 2,
                    pitch - 2,
                ];
                let Some(&tile) = g.tiles.get(k + skip).filter(|&&t| t != Tile::Gap) else {
                    c.rect(r, 0xff121217);
                    c.border(r, 0xff282529);
                    let slot = (k + skip).saturating_sub(g.learned);
                    let add = g.lane == CUSTOM && slot == next_empty(&g.tiles[g.learned..]);
                    if g.lane == CUSTOM && (add || !s.locked) && slot < 128 {
                        let dest = (!s.locked).then_some(slot);
                        let hot = c.zone(r, Action::Open(Panel::Customize(0, dest)));
                        let (x, y) = (r[0] + r[2] / 2, r[1] + r[3] / 2);
                        if add || hot {
                            let col = if hot { IVORY } else { SILVER };
                            c.rect(r, if hot { 0xff491b2a } else { 0xff1d1b25 });
                            c.border(r, if hot { RIM } else { EDGE });
                            c.disc(x, y, 11, INK);
                            c.line((x - 6, y), (x + 6, y), col);
                            c.line((x, y - 6), (x, y + 6), col);
                        } else {
                            c.diamond(x, y, 2, EDGE);
                        }
                        if hot && self.hud.moving.is_none() {
                            if s.locked {
                                c.tooltip(
                                    r,
                                    "Customize the middle bar",
                                    vec![
                                        "Select a move or power to add or remove.".into(),
                                        "Unlock to choose a specific empty square.".into(),
                                    ],
                                );
                            } else {
                                c.tooltip(
                                    r,
                                    format!("Middle slot {}", slot + 1),
                                    vec!["Click to choose a move or drag a power here.".into()],
                                );
                            }
                        }
                    }
                    if g.lane == CUSTOM
                        && self.hud.moving.is_some_and(|(src, ..)| src.lane != ITEMS)
                        && inside(r, c.cursor)
                    {
                        c.rect(r, 0x33178583);
                        c.border(r, MINT);
                    }
                    continue;
                };
                let (bind, name, icon, a) = self.face(tile);
                let key = bind.map_or_else(String::new, |b| self.keys.name(b));
                self.square(c, r, &key, name, icon, a);
                badge(c, r, a);
                let lane = if k + skip < g.learned { POWERS } else { g.lane };
                c.cell(r, Cell { lane, tile }, icon);
                if !s.locked && s.favourites().contains(&tile) {
                    c.diamond(r[0] + 6, r[1] + r[3] - 6, 4, INK);
                    c.diamond(r[0] + 6, r[1] + r[3] - 6, 3, SILVER);
                }
                if !s.locked && inside(r, c.cursor) {
                    c.border(r, MINT);
                    if let Some(t) = &mut c.tip {
                        t.lines
                            .push("Drag to swap positions within this section.".into());
                        if g.lane != ITEMS {
                            t.lines.push(
                                if s.favourites().contains(&tile) {
                                    "Shift-click to remove from the middle bar."
                                } else {
                                    "Shift-click to pin to the middle bar."
                                }
                                .into(),
                            );
                        }
                    }
                }
            }
            if g.lane == ITEMS && g.tiles.is_empty() {
                let w = g.cols * pitch - 2;
                let cy = y + s.rows * pitch / 2;
                c.rect([g.x, y, w, s.rows * pitch - 2], 0xff131318);
                c.border([g.x, y, w, s.rows * pitch - 2], 0xff30292a);
                c.center(g.x + w / 2, cy + 4, "No items", DIM, SMALL);
            }
            if index + 1 < groups.len() {
                let x = g.x + g.cols * pitch + 3;
                let h = s.rows * pitch - 2;
                let r = [x - 5, y, 12, h];
                let hot = c.zone(r, Action::Divider(index));
                let dragging = self.hud.resize.is_some_and(|v| v.0 == index);
                let col = if dragging {
                    MINT
                } else if hot || !s.locked {
                    IVORY
                } else {
                    SILVER
                };
                c.rect([x - 2, y + 2, 5, h - 3], 0xff481220);
                c.rect([x, y + 2, 1, h - 3], if hot { SILVER } else { 0xffa15769 });
                for j in [y + 3, y + h / 2, y + h - 4] {
                    c.diamond(x, j, 5, EDGE);
                    c.diamond(x, j, 3, col);
                    c.gem(x, j, 3);
                }
                c.tooltip(
                    r,
                    "Section width",
                    vec![
                        if s.locked {
                            "Click the lock to resize sections."
                        } else {
                            "Drag sideways. Right-click to cancel."
                        }
                        .into(),
                    ],
                );
            }
        }
        let y_tab = y + s.rows * pitch + 1;
        let tab_h = 705 - y_tab;
        // Keep the category labels under their respective sections. When
        // a divider moves, clamp at the smallest readable tab width.
        let (start, end) = if pages > 1 {
            (379, 889)
        } else {
            (LEFT, LEFT + s.columns() * pitch + 20)
        };
        let [a, b] = s.cuts;
        let left = (LEFT + a * pitch).clamp(start + 191, end - 236);
        let mid = (LEFT + b * pitch + 10).clamp(left + 150, end - 86);
        let bounds = [
            (start, start + 42),
            (start + 42, start + 42 + (left - start - 49) / 2),
            (start + 42 + (left - start - 49) / 2, left),
            (left + 10, (left + mid + 10) / 2),
            ((left + mid + 10) / 2, mid),
            (mid + 10, end),
        ];
        for (i, (x, x2)) in TAB_ORDER.into_iter().zip(bounds) {
            let name = TABS[i];
            let r = [x, y_tab, x2 - x - 2, tab_h];
            let hot = c.zone(r, Action::Tab(i));
            let on = s.tab == i;
            let m = r[0] + r[2] / 2;
            c.rect(
                r,
                if hot {
                    0xff662236
                } else if on {
                    0xff561125
                } else {
                    0xff1d1b25
                },
            );
            c.border(r, if on || hot { SILVER } else { EDGE });
            if on {
                c.rect([r[0] + 1, r[1] + r[3] - 2, r[2] - 2, 1], SILVER);
                c.gem(m, r[1] + r[3] - 1, 4);
            }
            c.center(
                m,
                y_tab + tab_h / 2 + 5,
                name,
                if on || hot { IVORY } else { SILVER },
                BODY,
            );
            let line = if on && i != 0 {
                "Click again to see all three groups."
            } else {
                match i {
                    0 => "Moves on the left, your powers in the middle, items on the right.",
                    1 => "Expand weapons, combat maneuvers and movement.",
                    2 => "Browse Willpower, archery and special abilities.",
                    3 => "Show usable items in your pack.",
                    4 => "Expand defenses and paired actions.",
                    _ => "The middle bar. Click + to choose your powers.",
                }
            };
            c.tooltip(r, name, vec![line.into()]);
        }
        if pages > 1 {
            for (x, n, label) in [(341, -1, "<"), (890, 1, ">")] {
                let r = [x, y_tab, 34, tab_h];
                let hot = c.zone(r, Action::Adjust(Adjust::Page(n)));
                c.rect(r, if hot { 0xff574638 } else { 0xff281c20 });
                c.border(r, if hot { IVORY } else { EDGE });
                c.center(
                    x + 17,
                    y_tab + tab_h / 2 + 2,
                    label,
                    if hot { IVORY } else { SILVER },
                    BODY,
                );
                let dots = pages.min(6) as i32;
                for i in 0..dots {
                    c.diamond(
                        x + 17 + 5 * i - (dots - 1) * 5 / 2,
                        y_tab + tab_h - 6,
                        2,
                        if i == page as i32 { MINT } else { RIM },
                    );
                }
                c.tooltip(
                    r,
                    format!("Page {} of {pages}", page + 1),
                    vec!["Click or scroll over the bar for more commands.".into()],
                );
            }
        }
        // All four controls stay reachable even at the smallest size.
        for (k, a, desc, bind) in [
            (
                0,
                Adjust::Lock,
                if s.locked {
                    "Unlock hotbar"
                } else {
                    "Lock hotbar"
                },
                Bind::Lock,
            ),
            (1, Adjust::Rows(1), "Add a row", Bind::AddRow),
            (2, Adjust::Rows(-1), "Remove a row", Bind::LessRow),
            (
                3,
                Adjust::Scale(if s.scale == 2 { -2 } else { 1 }),
                "Cycle icon and tab size",
                Bind::Bigger,
            ),
        ] {
            let h = ((705 - y) / 4).min(39);
            let r = [930, y + k * h, 27, h - 2];
            let hot = c.zone(r, Action::Adjust(a));
            let (cx, cy) = (r[0] + r[2] / 2, r[1] + r[3] / 2);
            let enabled = !(k == 1 && s.rows == 4 || k == 2 && s.rows == 2);
            let col = if hot {
                IVORY
            } else if !enabled {
                EDGE
            } else if k == 0 && !s.locked {
                MINT
            } else {
                SILVER
            };
            c.rect(r, if hot { 0xff523532 } else { 0xff221c21 });
            c.border(r, if hot { SILVER } else { EDGE });
            if k == 0 {
                c.border([cx - 6, cy - 2, 13, 10], col);
                c.diamond(cx, cy + 2, 1, col);
                c.line((cx, cy + 3), (cx, cy + 5), col);
                let xx = if s.locked { cx - 4 } else { cx + 2 };
                c.line((xx, cy - 2), (xx, cy - 7), col);
                c.line((xx, cy - 7), (xx + 2, cy - 9), col);
                c.line((xx + 2, cy - 9), (xx + 6, cy - 9), col);
                c.line((xx + 6, cy - 9), (xx + 8, cy - 7), col);
                c.line(
                    (xx + 8, cy - 7),
                    (xx + 8, if s.locked { cy - 2 } else { cy - 5 }),
                    col,
                );
            } else if k == 3 {
                // Three nested corners, with an arrow to enlarge the tray.
                c.border([cx - 7, cy, 8, 7], col);
                c.line((cx - 1, cy + 1), (cx + 7, cy - 7), col);
                c.line((cx + 7, cy - 7), (cx + 7, cy - 2), col);
                c.line((cx + 7, cy - 7), (cx + 2, cy - 7), col);
                for i in 0..3 {
                    c.diamond(
                        cx + i * 3 + 1,
                        cy + 5,
                        1,
                        if s.scale as i32 == i { MINT } else { RIM },
                    );
                }
            } else {
                c.rect([cx - 6, cy - 1, 13, 3], col);
                if k == 1 {
                    c.rect([cx - 1, cy - 6, 3, 13], col);
                }
            }
            c.tooltip(
                r,
                if k == 3 {
                    desc.to_string()
                } else {
                    format!("{desc}   [{}]", self.keys.name(bind))
                },
                if k == 0 {
                    vec![
                        "Unlock to drag icons and the red dividers.".into(),
                        "Shift-click a move to pin or unpin it.".into(),
                    ]
                } else {
                    vec![
                        format!("{} px    /    {} of 4 rows", s.pitch(), s.rows),
                        "Ctrl + wheel for size. Shift + wheel for rows.".into(),
                        format!(
                            "{} / {}   Change icon size",
                            self.keys.name(Bind::Bigger),
                            self.keys.name(Bind::Smaller)
                        ),
                    ]
                },
            );
        }
        if !s.locked {
            c.border([LEFT - 3, y - 3, END - LEFT + 1, s.rows * pitch + 4], MINT);
        }
        if let Some((id, ..)) = self.hud.resize
            && id < 2
        {
            let [a, b] = s.cuts;
            let info = format!(
                "Moves  {a}     Powers  {}     Items  {}",
                b - a,
                s.columns() - b
            );
            c.rect([461, y - 34, 358, 26], INK);
            c.center(640, y - 15, &info, MINT, BODY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_reach_every_tile_at_every_width_and_height() {
        let s = Settings::default();
        for &(plan, ..) in maneuvers::catalog() {
            if can_pin(plan) {
                assert!(
                    s.slots[..4]
                        .iter()
                        .flatten()
                        .any(|&t| t == Tile::Skill(plan)),
                    "{plan:?}"
                );
            }
        }
        for tab in 0..TABS.len() {
            for scale in 0..=2 {
                for rows in 2..=4 {
                    let mut s = Settings {
                        tab,
                        scale,
                        rows,
                        ..Default::default()
                    };
                    for a in 2..=s.columns() - 4 {
                        for b in a + 2..=s.columns() - 2 {
                            s.cuts = [a, b];
                            let groups = s.groups(|_| 1);
                            let mut last = 0;
                            let mut drawn = Vec::new();
                            for g in groups {
                                assert!(g.x >= last);
                                let n = g.tiles.len() + usize::from(g.lane == CUSTOM);
                                assert!(g.pages(rows) * (g.cols * rows) as usize >= n);
                                last = g.x + g.cols * s.pitch();
                                assert!(last <= END);
                                for tile in g.tiles {
                                    assert!(!drawn.contains(&tile));
                                    drawn.push(tile);
                                    match tile {
                                        Tile::Blood(_) => {
                                            panic!("mortal starter bar must have no blood powers")
                                        }
                                        Tile::Gap => panic!("no gaps in the defaults"),
                                        Tile::Skill(p) => assert!(g.lane != ITEMS && can_pin(p)),
                                        Tile::Use(i) => {
                                            assert!(g.lane == ITEMS && USABLE.contains(&i))
                                        }
                                    }
                                }
                            }
                            assert!(s.bar_top() + rows * s.pitch() < 680);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn custom_cells_keep_spaces_and_do_not_duplicate_moves() {
        let mut s = Settings::default();
        let tile = Tile::Skill(Plan::Aim);
        s.put_pin(tile, 9);
        let mut restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        restored.sanitize();
        assert_eq!(restored, s);
        assert_eq!(s.favourites()[2], Tile::Gap);
        assert_eq!(s.favourites()[9], tile);
        assert_eq!(s.groups(|_| 1)[1].pages(2), 1);
        assert_eq!(next_empty(s.favourites()), 2);
        s.put_pin(tile, 2);
        assert_eq!(s, Settings::default());
    }

    fn field_tray() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(19, Campaign::default(), None);
        g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Explore;
        g.campaign.bag = inventory::Bag::empty();
        g.refresh(&h);
        (g, h)
    }

    fn items(g: &Gate) -> Vec<Tile> {
        g.tray_groups()
            .into_iter()
            .find(|t| t.lane == ITEMS)
            .unwrap()
            .tiles
    }

    #[test]
    fn old_tray_migrates_vitae_once_and_tracks_each_companion() {
        let (mut g, h) = field_tray();
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        g.campaign.journey.vitae = Some(v);
        g.campaign.recruit_wilhem();
        g.campaign.bag.add(Item::Minor, 1);
        g.campaign.bag.add(Item::Flask, 2);
        let flask = Tile::Use(Item::Flask);
        g.settings.slots[ITEMS - 1].retain(|t| *t != flask);
        g.settings.slots[ITEMS - 1].push(Tile::Use(Item::Torch));
        g.settings.slots[CUSTOM - 1].insert(2, Tile::Gap);
        g.blood_bar();
        let pins = g.settings.favourites().to_vec();
        g.settings = serde_json::from_slice(&serde_json::to_vec(&g.settings).unwrap()).unwrap();
        g.settings.sanitize();
        g.blood_bar();
        assert_eq!(items(&g), [flask]);
        assert_eq!(g.settings.favourites(), pins);
        let before = g.campaign.sheet(1).bag.count(Item::Flask);
        g.transfer(&h, Person::Wilhem, Item::Flask);
        assert_eq!(g.campaign.bag.count(Item::Flask), 1);
        g.campaign.swap_sheet(1);
        assert_eq!(g.campaign.bag.count(Item::Flask), before + 1);
        assert_eq!(items(&g).iter().filter(|&&t| t == flask).count(), 1);
        g.campaign.swap_sheet(1);
        let pool = g.campaign.vitae().unwrap().pool;
        g.act(&h, g.face(flask).3);
        assert_eq!(g.campaign.vitae().unwrap().pool, pool + 1);
        assert!(items(&g).is_empty());
        g.campaign.bag.add(Item::Flask, 1);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 14;
        assert_eq!(g.item_reason(Item::Flask), Some("Blood pool full."));
        g.act(&h, g.face(flask).3);
        assert_eq!(items(&g), [flask]);
        assert_eq!(g.campaign.bag.count(Item::Flask), 1);
        assert_eq!(g.settings.favourites(), pins);
    }

    #[test]
    fn a_full_tray_tracks_drops_elixirs_and_the_last_throw() {
        let (mut g, h) = field_tray();
        for i in USABLE {
            g.campaign.bag.add(i, 1);
        }
        g.settings.cuts = [6, g.settings.columns() - 2];
        g.settings.rows = 2;
        assert_eq!(items(&g).len(), 7);
        assert_eq!(g.tray_groups()[2].pages(2), 2);
        let pins = g.settings.favourites().to_vec();
        g.panel = Panel::Inventory;
        g.drop_stack(&h, Item::Elixir, 1);
        assert!(!items(&g).contains(&Tile::Use(Item::Elixir)));
        g.take_dropped(&h, 0, None);
        assert!(items(&g).contains(&Tile::Use(Item::Elixir)));
        assert_eq!(g.item_reason(Item::Elixir), Some("Already at full health."));
        g.units[0].f.wounds = 3;
        g.act(&h, g.face(Tile::Use(Item::Elixir)).3);
        assert_eq!(g.hero().f.wounds, 0);
        assert!(!items(&g).contains(&Tile::Use(Item::Elixir)));
        let mut foe = Unit::new(2, 2, Kind::Ahzra, [140., 0., 0.], 0);
        foe.assign(Role::Ahzra, &g.campaign);
        foe.engaged = true;
        g.units.push(foe);
        g.target = Some(1);
        g.order = vec![0, 1];
        g.round = 1;
        g.phase = Phase::Player;
        let water = Tile::Use(Item::Holy);
        let a = g.face(water).3;
        assert!(g.usable(a));
        g.act(&h, a);
        assert_eq!(g.armed, Some(Attack::Water));
        g.act(&h, a);
        assert!(g.pending.as_ref().is_some_and(|p| p.kind == Attack::Water));
        assert_eq!(g.campaign.bag.count(Item::Holy), 0);
        assert!(!items(&g).contains(&water));
        assert_eq!(g.settings.favourites(), pins);
    }

    #[test]
    fn only_owned_consumables_and_no_cross_section_swaps() {
        let mut s = Settings::default();
        let g = s.groups(|i| u16::from(matches!(i, Item::Minor | Item::Holy)));
        assert_eq!(g[2].tiles, [Tile::Use(Item::Minor), Tile::Use(Item::Holy)]);
        let from = Cell {
            lane: MOVES,
            tile: g[0].tiles[0],
        };
        let to = Cell {
            lane: ITEMS,
            tile: g[2].tiles[0],
        };
        assert!(!s.rearrange(from, to));
        assert!(s.groups(|_| 0)[2].tiles.is_empty());
        assert_eq!(s.groups(|_| 1)[2].tiles.len(), USABLE.len());
    }

    #[test]
    fn removes_only_retired_actions_from_saved_lanes_and_keeps_custom_positions() {
        let mut settings: Settings = serde_json::from_str(
            r#"{
            "rows":4,"ray_tracing":0,"mode":"Borderless","tab":5,
            "slots":[[{"Skill":"Jump"},{"Skill":"Run"}],[{"Skill":"Rest"},{"Skill":"Step"}],
                [{"Use":"Elixir"}],[],[{"Skill":"Jump"},{"Skill":"Aim"},"Gap",{"Skill":"Rest"},
                {"Skill":"Pain"},{"Skill":"Step"},{"Skill":"Stow"}]]
        }"#,
        )
        .unwrap();
        settings.sanitize();
        assert_eq!(
            settings.favourites(),
            &[
                Tile::Gap,
                Tile::Skill(Plan::Aim),
                Tile::Gap,
                Tile::Gap,
                Tile::Skill(Plan::Pain),
            ]
        );
        assert_eq!(settings.slots[MOVES - 1][0], Tile::Skill(Plan::Run));
        assert_eq!(settings.slots[ITEMS - 1][0], Tile::Use(Item::Elixir));
        assert_eq!(
            (
                settings.rows,
                settings.tab,
                settings.ray_tracing,
                settings.mode
            ),
            (4, CUSTOM, 0, Mode::Borderless)
        );
        let out = serde_json::to_string(&settings).unwrap();
        for word in ["Jump", "Rest", "Step", "Stow"] {
            assert!(!out.contains(word));
        }
        let mut reloaded: Settings = serde_json::from_str(&out).unwrap();
        reloaded.sanitize();
        assert_eq!(settings, reloaded);
    }

    #[test]
    fn upgrades_legacy_favourites_and_preserves_a_deliberately_empty_middle() {
        let mut s:Settings=serde_json::from_str(r#"{"order":[[],[],[],[],[],[17,17,74,75,75,78,83,84,86,88,103,99999]],"rows":3,"cuts":[6,10],"mode":"Borderless","tab":4}"#).unwrap();
        s.sanitize();
        assert_eq!(
            s.favourites(),
            &[Tile::Skill(Plan::Run), Tile::Skill(Plan::Swap)]
        );
        assert_eq!(s.tab, 0);
        assert_eq!(s.rows, 3);
        assert_eq!(s.mode, Mode::Borderless);
        assert!(!s.groups(|_| 1)[0].tiles.contains(&Tile::Skill(Plan::Run)));
        s.slots[CUSTOM - 1].clear();
        s.slots[2].push(Tile::Use(Item::Gloves));
        s.slots[0].push(Tile::Skill(Plan::Hail(100)));
        let mut s: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        s.sanitize();
        assert!(s.favourites().is_empty());
        assert_eq!(s.slots[..4], defaults()[..4]);
        assert_eq!(s.groups(|_| 0)[1].pages(2), 1);
    }
}
