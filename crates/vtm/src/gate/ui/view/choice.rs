//! The one box for every question of a fight, directly above the bar: how to
//! answer an attack, whom to drink from, the follow-up of a split turn, how the
//! gun fires, and what holds the person back.
use super::{super::*, State as Shared, line::lines, line::plain};
use crate::gate::{
    Action, Attack, Defense, FireMode, Gate, HERO, Item, METRE, Panel, Phase, Plan, SiteKind, Step,
    ballistics::Equipment as _,
    bar::plan_icon,
    dice,
    feeding::Source,
    figures::hundredths as percent,
    keys::{Habit, Reaction},
    odds,
    planner::Edit,
    portrait::Face,
    prague::Visit,
    tactics::UNAVAILABLE,
    turns::Maneuver as _,
};
use gesture::{Kind as Hand, Touch};
use menu::Does;
use spot::{Button, Id};
use std::borrow::Cow;
use tip::{Cost, Row as Say, Tip};
use vtm_platform::input::Dik;

pub(in crate::gate) mod called;

const ROWS: u16 = 1500;
pub const EVERY: Id = Id::Button(Button::Other(1540));
pub const MORE: Id = Id::Button(Button::Other(1541));
/// The box itself: a click on it never reaches the world behind.
pub const GROUND: Id = Id::Button(Button::Other(1542));
/// More rows than there are number keys are never asked.
const KEYS: usize = 9;
/// The rows of the strips that only offer something have no number.
pub const fn row(n: usize) -> Id {
    Id::Button(Button::Other(ROWS + n as u16))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    React,
    Feed,
    Follow,
    /// Willpower against a frenzy, or none.
    Beast,
    /// A spell or a bond that Willpower can break.
    Bond,
    Gun,
    /// The moves of a combined turn.
    Chain,
    /// Where on the body a blow goes.
    Aim,
}
impl Kind {
    /// The fight waits for the answer: numbers, Enter and a marked row.
    pub fn asks(self) -> bool {
        matches!(
            self,
            Self::React | Self::Feed | Self::Follow | Self::Beast | Self::Aim
        )
    }
}
/// Which question it is. What a hand did to an older one counts no more.
type Mark = (Kind, u32, usize, usize);

/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// "Do this every time" is on.
    every: bool,
    /// The row under the pointer or chosen with the arrows.
    hot: Option<usize>,
    /// Where the pointer rests. It chooses only when it comes to a new row.
    under: Option<usize>,
    of: Option<Mark>,
    /// When the question was first drawn.
    since: Option<gesture::Ms>,
    /// How much of the picture the question covered when it was last drawn.
    pub tall: f32,
    room: Room,
}
/// A key in the first moments of a question was meant for something else.
const HASTE: gesture::Ms = 250;
/// The part of the picture that is kept free for the questions of a fight.
#[derive(Default)]
struct Room {
    want: f32,
    now: f32,
    seen: gesture::Ms,
}
impl State {
    /// A question lifts the picture, so that nobody who fights stands behind
    /// it. The first one of a fight does so and it lasts until the fight is
    /// over: the picture moves once and not with every blow.
    pub fn make_room(&mut self, g: &Gate, now: gesture::Ms) {
        let r = &mut self.room;
        let tall = std::mem::take(&mut self.tall);
        r.want = if g.phase == Phase::Explore {
            0.
        } else {
            r.want.max(tall)
        };
        let dt = now.saturating_sub(r.seen).min(100) as f32;
        r.seen = now;
        r.now += (r.want - r.now) * (1. - (-dt / 120.).exp());
        if (r.want - r.now).abs() < 0.001 {
            r.now = r.want;
        }
    }
    pub fn room(&self) -> f32 {
        self.room.now
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub icon: &'static str,
    pub name: Cow<'static, str>,
    /// What it does, one line.
    pub note: String,
    pub price: Option<Cost>,
    /// The words beside or instead of the price.
    pub cost: Cow<'static, str>,
    /// Out of 100.
    pub chance: Option<u8>,
    /// The lowest chance to be hit.
    pub best: bool,
    /// The number key, 0 for none.
    pub key: u8,
    /// Chosen before, like the gun mode being aimed.
    pub on: bool,
    /// A thin rule above it: it is of another sort.
    pub apart: bool,
    pub act: Action,
    pub off: Option<String>,
    /// What "every time" would make of it.
    habit: Option<Habit>,
}
impl Row {
    fn new(icon: &'static str, name: impl Into<Cow<'static, str>>, act: Action) -> Self {
        Self {
            icon,
            name: name.into(),
            note: String::new(),
            price: None,
            cost: "".into(),
            chance: None,
            best: false,
            key: 0,
            on: false,
            apart: false,
            act,
            off: None,
            habit: None,
        }
    }
    fn say(mut self, note: String) -> Self {
        self.note = note;
        self
    }
    fn cost(mut self, price: Option<Cost>, words: impl Into<Cow<'static, str>>) -> Self {
        self.price = price;
        self.cost = words.into();
        self
    }
}
#[derive(Clone)]
pub struct ChoiceView {
    pub kind: Kind,
    /// Who the question is about.
    pub face: Option<Face>,
    pub name: Cow<'static, str>,
    /// It stands against the party.
    pub foe: bool,
    pub head: String,
    /// What the chances of the rows mean.
    pub column: &'static str,
    pub rows: Vec<Row>,
    /// The row that Enter takes.
    pub hot: Option<usize>,
    /// The switch "Do this every time", only in front of an attack.
    pub every: Option<bool>,
    /// The way into the planner.
    pub more: bool,
    /// One line of small rows side by side.
    pub flat: bool,
    pub foot: &'static str,
    of: Mark,
}
impl PartialEq for ChoiceView {
    fn eq(&self, o: &Self) -> bool {
        (self.of, &self.name, &self.head, &self.rows) == (o.of, &o.name, &o.head, &o.rows)
            && (self.hot, self.every, self.more) == (o.hot, o.every, o.more)
    }
}
impl std::fmt::Debug for ChoiceView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChoiceView")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("head", &self.head)
            .field("rows", &self.rows)
            .field("hot", &self.hot)
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}
impl ChoiceView {
    fn new(g: &Gate, kind: Kind) -> Self {
        Self {
            kind,
            face: None,
            name: "".into(),
            foe: false,
            head: String::new(),
            column: "",
            rows: vec![],
            hot: None,
            every: None,
            more: false,
            flat: !kind.asks(),
            foot: "",
            of: (kind, g.round, g.turn, usize::from(g.rules.guard_step)),
        }
    }
    /// Where the second column begins, for the questions with many answers.
    pub fn split(&self) -> Option<usize> {
        let many = matches!(self.kind, Kind::React | Kind::Feed);
        let other = self.rows.iter().skip(1).position(|r| r.apart);
        many.then(|| other.map_or(self.rows.len(), |n| n + 1))
    }
    fn of(mut self, g: &Gate, who: usize) -> Self {
        let u = &g.units[who];
        self.face = Some(u.portrait());
        self.name = named(g, who);
        self.foe = who != HERO;
        self
    }
}

/// Which one of several with the same name.
fn named(g: &Gate, i: usize) -> Cow<'static, str> {
    let name = g.units[i].name();
    match g.same_name(i) {
        Some(n) => format!("{name} {n}").into(),
        None => name.into(),
    }
}

/// The reason why it is off. Nothing goes grey while a body still moves.
fn off(g: &Gate, act: Action) -> Option<String> {
    (g.ready() && !g.usable(act)).then(|| plain(&g.reason(act)))
}
/// Willpower that ends the spell on the one who plays. It answers no question
/// and stands below the answers.
fn break_free(g: &Gate) -> Option<Row> {
    let s = g.hero().hostile().spell?;
    let act = Action::Plan(Plan::Will);
    // What it does. That Willpower ends it is what the row says itself.
    let does = s.effect().split(". ").next().unwrap_or_default();
    let does = does.trim_end_matches('.');
    let mut row = Row::new(s.art.icon(), "Break free", act)
        .say(format!("{}. {does}", s.art.label()))
        .cost(Some(Cost::Will(1)), "1 Willpower");
    row.apart = true;
    row.off = off(g, act);
    Some(row)
}
/// What a hit does beside the damage, for the blows that have their own rule.
fn risk(k: Attack) -> &'static str {
    match k {
        Attack::Tackle => " Both test balance or fall.",
        Attack::Great => " No defense for the attacker this round.",
        Attack::Head => " Only a helmet protects the head.",
        Attack::Clinch => " A hit can trap you in a grapple.",
        Attack::Bite => " You can be bitten while held.",
        _ => "",
    }
}

fn react(g: &Gate) -> ChoiceView {
    let mut v = ChoiceView::new(g, Kind::React).of(g, g.current());
    let who = g.current();
    let k = g.maneuver();
    let (foe, hero) = g.oncoming();
    let dice = foe.attack_pool(k);
    let what = dice::attack_name(k, g.units[who].attack_weapon());
    v.head = format!("attacks {}. {what}, ", g.hero().name());
    if k.ranged() {
        v.head += &format!("{:.1} m away, ", g.range(who) / METRE);
    }
    v.head += &if k == Attack::Crush || hero.mods.immobile {
        "hits by itself.".to_owned()
    } else {
        format!("{dice} dice at {}.", k.difficulty(foe, hero))
    };
    let kind = k.enchanted_damage(foe, hero, 1).label();
    v.head += &match dice::hit_dice(k, foe, hero) {
        (0, 0) => String::new(),
        (0, sure) => format!(" {sure} {kind} damage, no roll."),
        (n, 0) => format!(" {n} {kind} damage."),
        (n, sure) => format!(" {n} dice and {sure} sure {kind} damage."),
    };
    v.head += risk(k);
    let free = g.guards_free();
    if free {
        v.head += " The last turn was lost, so a defense costs none.";
    }
    v.column = "Chance to be hit";
    // Several moves together are a turn of their own.
    v.more = !free;
    v.every = Some(false);

    let instead = g.rules.opening.map(|(_, k)| k.label());
    let price = |row: Row| match instead {
        _ if free => row.cost(None, "no turn"),
        Some(k) => row.cost(
            Some(Cost::Action(1)),
            format!("instead of {}", k.to_lowercase()),
        ),
        None => row.cost(Some(Cost::Action(1)), "your turn"),
    };
    let firing = k.fire().is_some();
    let guards = [
        (Defense::Parry(0), Reaction::Parry),
        (Defense::Dodge(0), Reaction::Dodge),
        (Defense::Block(0), Reaction::Block),
    ];
    for (d, r) in guards {
        if firing && r != Reaction::Dodge {
            continue;
        }
        let act = Action::Defend(d);
        let f = g.defending(who, HERO, d);
        let (n, at) = (f.defense_pool(d), f.defense_difficulty(d, k));
        let how = match r {
            Reaction::Parry => "turns the blow with the weapon",
            Reaction::Dodge if g.dodge_drops() => "ends flat on the ground",
            Reaction::Dodge if Gate::dives(k) => match g.hud.views.refuge {
                Some(_) => "ends behind cover",
                None => "behind cover or flat on the ground",
            },
            Reaction::Dodge => "steps out of the way",
            _ => "stops it with arm or shield",
        };
        let mut row = price(Row::new(
            plan_icon(Plan::Guard(d), Item::Sword),
            Step::Guard(d).label(),
            act,
        ))
        .say(format!("{n} dice at {at}, {how}"));
        row.off = off(g, act);
        if row.off.is_none() {
            row.chance = Some(percent(odds::hit(
                foe,
                hero,
                k,
                odds::Throw::guard(f, d, k, foe),
            )));
        }
        row.habit = Some(Habit::Auto(r));
        v.rows.push(row);
    }
    let strike = g.primary();
    let [parry, dodge, block] = guards.map(|(d, _)| d);
    let alt = if g.can_guard(parry, 0) { parry } else { dodge };
    let riposte = Plan::Pair(parry, Attack::Riposte);
    let other = if alt == parry && g.can_plan(riposte) {
        riposte
    } else if alt == dodge {
        Plan::Pair(block, strike)
    } else {
        Plan::Pair(dodge, strike)
    };
    let pairs = [Plan::Pair(alt, strike), other];
    let many = if free { 0 } else { 2 - usize::from(firing) };
    for (n, &p) in pairs.iter().take(many).enumerate() {
        let Plan::Pair(d, a) = p else { continue };
        let act = Action::Plan(p);
        let name = if a == Attack::Riposte {
            "Riposte".to_owned()
        } else {
            let how = Step::Guard(d).label();
            format!("{how} and {}", a.label().to_lowercase())
        };
        let mut row = price(Row::new(plan_icon(p, Item::Sword), name, act));
        row.apart = n == 0;
        row.off = off(g, act);
        match g.checked_series(p) {
            Ok((_, costs)) if costs.len() > 1 && row.off.is_none() => {
                let ((n, at), (m, to)) = (costs[0], costs[1]);
                row.note = format!("{n} dice at {at}, then {m} dice at {to}");
                // The turn is split: the guard rolls what is left of its dice.
                let guard =
                    odds::Throw::guard(g.defending(who, HERO, d), d, k, foe).map(|t| odds::Throw {
                        dice: n,
                        difficulty: at,
                        ..t
                    });
                row.chance = Some(percent(odds::hit(foe, hero, k, guard)));
            }
            _ => row.note = "Splits the turn between both".into(),
        }
        v.rows.push(row);
    }
    let mut take = Row::new(
        "lucretiasHeartIcon",
        if instead.is_some() {
            "Keep the attack"
        } else {
            "Take it"
        },
        Action::End,
    )
    .say(match (k.soak_pool(foe, hero), dice::sure_soak(k, hero)) {
        (0, 0) => "Nothing soaks this damage".into(),
        (0, sure) => format!("{sure} of the damage soaked for certain"),
        (n, 0) => format!("{n} dice to soak the damage"),
        (n, sure) => format!("{n} dice and {sure} more to soak the damage"),
    })
    .cost(None, "no turn");
    if hero.mods.charm.ward > 0 {
        take.note += &format!(", a ward stops up to {}", hero.mods.charm.ward);
    }
    take.apart = true;
    take.chance = Some(percent(odds::hit(foe, hero, k, None)));
    take.habit = Some(Habit::Never);
    if let Some(prompt) = g.trade_prompt() {
        v.head.push(' ');
        v.head.push_str(prompt);
        take = Row::new("handConrad", "Trade blows", Action::End)
            .say(if g.grown(Item::Conrad) {
                "Strike first. Neither side defends.".into()
            } else {
                "Take the blow and strike back. Neither side defends.".into()
            })
            .cost(Some(Cost::Action(1)), "your turn");
        take.apart = true;
    }
    v.rows.push(take);
    let least = (v.rows.iter().filter_map(|r| r.chance)).min();
    if let Some(r) = v.rows.iter_mut().find(|r| r.chance == least) {
        r.best = true;
    }
    v.rows.extend(break_free(g));
    v
}

fn feed(g: &Gate, src: Source) -> Option<ChoiceView> {
    let blood = g.campaign.vitae()?;
    let limit = g.drink_limit(src);
    let most = blood.limits().0;
    let mut v = ChoiceView::new(g, Kind::Feed);
    let foe = match src {
        Source::Hunt { site, seen } => {
            v.name = g.sites.get(site)?.name.into();
            v.head = crate::gate::feeding::Hunt::warning(seen).into();
            if limit > 2 {
                v.head += " Drinking 3 wounds them.";
            }
            None
        }
        Source::Offer(i) => {
            let sire = g.sites.get(i)?.kind == SiteKind::Prague(Visit::Sire);
            (v.name, v.head) = if sire {
                ("Ecaterina".into(), "offers one draught.".into())
            } else {
                ("Passerby".into(), "Stop at two to spare the vessel.".into())
            };
            None
        }
        Source::Opponent(i) => {
            let u = g.units.get(i)?;
            v = v.of(g, i);
            v.head = if u.available_blood() == 0 {
                "has no blood to take."
            } else if blood.pool >= most {
                "Your blood is full."
            } else if limit == 0 {
                // The hold is gone. The row below says what is missing.
                ""
            } else if u.f.vampire {
                "Self-Control at 8 can break the Kiss."
            } else if u.mortal_vessel() {
                "Stop at two to spare the vessel."
            } else if g.borrows(i) {
                "One action. The hold stays."
            } else {
                "One action, then you let go."
            }
            .into();
            Some(u)
        }
    };
    let gap = if v.head.is_empty() { "" } else { " " };
    v.head += &format!("{gap}Blood {} of {most}.", blood.pool);
    for n in 1..=limit {
        let mut row = Row::new("feedingIcon", format!("Drink {n}"), Action::Drink(n));
        row.note = if matches!(src, Source::Hunt { .. }) && n > 2 {
            // A narrow choice can drop the note. Keep the wound in the
            // heading and the Humanity risk on the button at every size.
            if g.overfeeding_test() {
                row.name = "Drink 3 · Risk 1 Humanity".into();
                String::new()
            } else {
                row.name = "Drink 3 · Wound them".into();
                "No Conscience roll".into()
            }
        } else {
            format!("Blood {} of {most}, no wound", blood.pool + n)
        };
        if let Some(u) = foe {
            row = row.cost(Some(Cost::Action(1)), "1 action");
            if u.f.vampire {
                row.note += &format!(". {} dice resist you", u.kiss_control());
            }
        }
        v.rows.push(row);
    }
    if foe.is_some() {
        let mut row = Row::new("bloodRageIcon", "Bite to wound", Action::WoundBite)
            .say("Strength + 1 aggravated, no blood taken".into())
            .cost(Some(Cost::Action(1)), "1 action");
        row.apart = true;
        row.off = g.bite_reason().map(Into::into);
        v.rows.push(row);
    }
    let mut row = Row::new("bondsIcon", "Let go", Action::Close).cost(None, "no cost");
    row.note = "Nothing happens".into();
    row.apart = true;
    v.rows.push(row);
    Some(v)
}

fn follow(g: &Gate) -> Option<ChoiceView> {
    let a = g.rules.extra?;
    let k = a.attack;
    let mut v = ChoiceView::new(g, Kind::Follow);
    let icon = plan_icon(Plan::Single(k), Item::Sword);
    let mut hit =
        Row::new(icon, k.label(), Action::QuickAttack).cost(Some(Cost::Action(1)), "1 action");
    if let Some(to) = g.plan_target() {
        let f = g.attack_profile(k, to);
        let victim = g.profile(to);
        let (n, at) = (f.attack_pool(k), k.difficulty(f, victim));
        v = v.of(g, to);
        let far = g.range(to) / METRE;
        v.head = format!("is next, as move {} of your turn. {far:.1} m away.", a.step);
        if a.fixed || k == Attack::Riposte {
            v.head += " The target is fixed.";
        }
        hit.note = match a.forecast.filter(|&old| old != (n, at)) {
            Some((was, before)) => format!("{n} dice at {at}, was {was} at {before}"),
            None => format!("{n} dice at {at}"),
        };
        if g.possible(k, to) {
            hit.chance = Some(k.hit_chance(f, victim));
        } else {
            hit.off = Some(late(g, k, to).into());
        }
    } else {
        // The first blow took its foe, and nobody else is chosen yet.
        v.head = format!("Choose a foe for move {} of your turn.", a.step);
        hit.off = Some("Choose a foe first.".into());
    }
    v.of.3 = usize::from(a.step);
    v.column = "Chance to hit";
    let mut pass = Row::new("pocketWatchIcon", "Pass", Action::End).cost(None, "no cost");
    pass.note = "Ends the turn without it".into();
    v.rows = vec![hit, pass];
    v.rows.extend(break_free(g));
    Some(v)
}
/// Why the declared blow does not reach its target any more.
fn late(g: &Gate, k: Attack, to: usize) -> &'static str {
    if g.oath_blocks(to) {
        return "The blood oath protects this foe.";
    }
    match g.plan_reason(Plan::Single(k)) {
        UNAVAILABLE => "Out of reach.",
        why => why,
    }
}

/// The Beast has the turn and waits for a word.
fn beast(g: &Gate) -> ChoiceView {
    let mut v = ChoiceView::new(g, Kind::Beast).of(g, HERO);
    v.head = g.beast_head();
    let will = Action::Plan(Plan::Will);
    let hold = Row::new(plan_icon(Plan::Will, Item::Sword), "Hold it back", will)
        .say(g.rein_words().into())
        .cost(Some(Cost::Will(1)), "1 Willpower");
    let mut rage = Row::new("bloodRageIcon", g.beast_free(), Action::End)
        .say(g.beast_plan())
        .cost(None, "no cost");
    rage.apart = true;
    v.rows = vec![hold, rage];
    v
}

/// A spell and the blood oath can hold at the same time. Each gets its row.
fn bond(g: &Gate) -> Option<ChoiceView> {
    let mut v = ChoiceView::new(g, Kind::Bond);
    if g.phase == Phase::Player
        && let Some(s) = g.hero().hostile().spell
    {
        v.name = s.art.label().into();
        v.head = s.effect().into();
        let row = break_free(g).map(|r| r.cost(Some(Cost::Will(1)), ""));
        v.rows.extend(row);
    }
    let alone = v.rows.is_empty();
    let Some(label) = g.bond_label() else {
        return (!alone).then_some(v);
    };
    let (name, rest) = label.split_once(" / ").unwrap_or((label, ""));
    let rest = rest.replace(" / ", ", ");
    if g.can_resist_bond() {
        let word = if alone { "Resist" } else { "Resist Lucretia" };
        let row = Row::new("bondsIcon", word, Action::ResistBond);
        v.rows.push(row.cost(Some(Cost::Will(1)), ""));
    }
    if alone {
        v.name = name.into();
        v.head = rest;
    } else if !g.can_resist_bond() {
        v.head += &format!(" {name}. {rest}.");
    }
    Some(v)
}

/// The moves chosen so far, then the two buttons.
fn chain(g: &Gate) -> Option<ChoiceView> {
    let c = g.hud.world.chain.as_ref()?;
    let mut v = ChoiceView::new(g, Kind::Chain);
    v.name = "Combine".into();
    v.head = match &c.why {
        Some(why) => plain(why),
        None if c.steps().next().is_none() => "Click foes in the order you want to strike.".into(),
        None if c.steps().nth(1).is_none() => "Each move has fewer dice than one alone.".into(),
        None => "The first comes now, the rest after everyone.".into(),
    };
    for (n, s) in c.steps().enumerate() {
        let act = Action::Compose(Edit::Remove(n));
        let mut row = match s {
            Step::Attack(_, Some(i)) if i < g.units.len() => Row::new(s.icon(), named(g, i), act),
            _ => Row::new(s.icon(), s.label(), act),
        };
        if matches!(s, Step::Attack(..)) {
            row.note = s.label().into();
        }
        if let Some(l) = c.links.get(n) {
            row.chance = l.hit;
            row.note = match l.dice {
                (0, _) => "Always works".into(),
                (n, _) if l.hit.is_some() => format!("{}, {n} dice", s.label()),
                (n, _) => format!("{n} dice"),
            };
        }
        v.rows.push(row);
    }
    let mut go = Row::new("", "Do it", Action::Compose(Edit::Declare));
    go.off = (c.why.as_deref().map(plain))
        .or_else(|| v.rows.is_empty().then(|| "Click a foe first.".into()));
    let stop = Row::new("", "Cancel", Action::Compose(Edit::Reset));
    v.rows.extend([go, stop]);
    Some(v)
}

fn gun(g: &Gate) -> Option<ChoiceView> {
    let b = &g.campaign.bag;
    let own = matches!(g.phase, Phase::Player | Phase::Explore);
    let gun = b.gun().filter(|_| b.ranged && own)?;
    let mut v = ChoiceView::new(g, Kind::Gun);
    let load = b.load(gun);
    v.name = gun.item().name().into();
    v.head = format!(
        "{}{} loaded, {} spare",
        load.magazine,
        if load.chambered { "+1" } else { "" },
        b.count(gun.ammo())
    );
    let modes = [
        (FireMode::Single, "Shot"),
        (FireMode::Burst, "Burst"),
        (FireMode::Auto, "Auto"),
        (FireMode::Strafe, "Strafe"),
    ];
    let all = if gun.profile().automatic { 4 } else { 1 };
    let shot = |(mode, name): (FireMode, &'static str)| {
        let k = gun.shot(mode);
        let mut row = Row::new(gun.item().icon(), name, Action::Select(k));
        row.on = g.armed == Some(k);
        row
    };
    v.rows.extend(modes.into_iter().take(all).map(shot));
    v.rows.push(Row::new("TrueSightIcon", "Aim", Action::Aim));
    let reload = |off, name| Row::new(gun.ammo().icon(), name, Action::Plan(Plan::Reload(off)));
    v.rows.push(reload(false, "Reload"));
    if b.second().is_some_and(|other| b.can_reload(other)) {
        v.rows.push(reload(true, "Reload II"));
    }
    for r in &mut v.rows {
        r.off = off(g, r.act);
    }
    Some(v)
}

pub(in crate::gate) fn view(g: &Gate, s: &Shared) -> Option<ChoiceView> {
    let old = matches!(g.panel, Panel::Maneuvers(_) | Panel::Planner);
    // The old pages stand where the box would.
    if g.units.is_empty() || g.phase == Phase::Defeat || old {
        return None;
    }
    let mut v = if g.phase == Phase::React {
        react(g)
    } else if g.beast_asks() {
        beast(g)
    } else if g.beast_rides() {
        // No weapon and no plan can be chosen before the turn is over.
        return None;
    } else if let Panel::Feeding(src) = g.panel {
        feed(g, src)?
    } else if let Panel::Targeting(i, k, _) = g.panel {
        called::view(g, i, k)?
    } else if g.following() {
        follow(g)?
    } else if let Some(v) = chain(g) {
        v
    } else {
        match (bond(g), gun(g)) {
            // One line for both, the shots stay within reach.
            (Some(mut bond), Some(gun)) => {
                bond.rows.extend(gun.rows);
                bond
            }
            (bond, gun) => bond.or(gun)?,
        }
    };
    if v.kind.asks() {
        let keys = if v.kind == Kind::Aim {
            called::PARTS
        } else {
            KEYS
        };
        for (n, r) in v.rows.iter_mut().enumerate().take(keys) {
            r.key = n as u8 + 1;
        }
        let s = &s.choice;
        let same = s.of == Some(v.of);
        v.every = v.every.map(|_| same && s.every);
        // The best answer is the usual one, else the first that can be given.
        let free = |r: &Row| r.off.is_none();
        let first = || {
            if v.kind == Kind::Aim {
                return v.rows.iter().position(|r| r.on);
            }
            let best = v.rows.iter().position(|r| free(r) && r.best);
            best.or_else(|| v.rows.iter().position(free))
        };
        v.hot = s.hot.filter(|&n| same && n < v.rows.len()).or_else(first);
    }
    // What the page Defenses names as the first choice stands ready.
    if s.choice.hot.is_none() || s.choice.of != Some(v.of) {
        v.hot = wished(g, &v).or(v.hot);
    }
    Some(v)
}

fn wished(g: &Gate, v: &ChoiceView) -> Option<usize> {
    let to = (g.phase == Phase::React).then(|| g.against_kind(g.current(), g.maneuver()))?;
    let habit = Some(Habit::Auto(g.keys.wished(to)?));
    v.rows
        .iter()
        .position(|r| r.off.is_none() && r.habit == habit)
}

pub(in crate::gate) fn tip(g: &Gate, v: &ChoiceView, id: Id) -> Option<Tip> {
    if id == EVERY && v.every.is_some() {
        let text = "Every attack from now on gets the answer you choose next. \
                    The shield beside the weapons asks again.";
        return Some(Tip {
            title: "Do this every time".into(),
            rows: vec![
                Say::Text(text.into()),
                Say::Text("A split turn is always your own choice.".into()),
            ],
            ..Tip::default()
        });
    }
    if id == MORE && v.more {
        return Some(Tip {
            title: "Combine moves".into(),
            rows: vec![Say::Text(
                "Several moves in one round, each with fewer dice.".into(),
            )],
            ..Tip::default()
        });
    }
    if v.kind == Kind::Aim {
        return called::tip(g, v, id);
    }
    let r = v.rows.iter().enumerate().find(|(n, _)| row(*n) == id)?.1;
    let mut rows = match r.act {
        Action::End if v.kind == Kind::React => match g.rules.opening {
            Some((to, k)) => vec![Say::Text(format!(
                "{} on {} goes ahead.",
                k.label(),
                g.units.get(to).map_or("the foe", |u| u.name())
            ))],
            None => vec![Say::Text("You keep your turn.".into())],
        },
        Action::End if v.kind == Kind::Beast => vec![Say::Text(
            "The Beast uses what is in the hand. It spends no blood, Willpower or ammunition."
                .into(),
        )],
        Action::Plan(Plan::Will) if v.kind == Kind::Beast => {
            vec![Say::Text(g.rein_story().into())]
        }
        Action::End | Action::Close | Action::Drink(_) | Action::WoundBite => vec![],
        Action::Compose(Edit::Remove(_)) => vec![Say::Text("A click takes it out again.".into())],
        Action::Compose(Edit::Declare) => vec![Say::Text("All moves, from left to right.".into())],
        Action::Compose(_) => vec![],
        Action::ResistBond => vec![Say::Text(plain(g.bond_label()?))],
        Action::Plan(Plan::Will) => vec![Say::Text(g.hero().hostile().spell?.effect().into())],
        Action::QuickAttack => {
            let k = g.rules.extra?.attack;
            let step = g.rules.extra?.step;
            lines(&g.attack_hint(k, g.plan_target(), step, false))
        }
        Action::Select(k) => vec![Say::Text(
            match k.fire()?.mode {
                FireMode::Single => "One round. Choose a body part.",
                FireMode::Burst => "3 rounds, +2 dice, +1 difficulty.",
                FireMode::Auto => "Needs half a magazine, +10 dice, +2 difficulty.",
                FireMode::Strafe => "Empties the magazine over 3 m. Mind your allies.",
            }
            .into(),
        )],
        Action::Aim => vec![Say::Text(
            "Needs Firearms 1. Hold still for a turn, up to 3 dice.".into(),
        )],
        Action::Plan(Plan::Reload(true)) => vec![Say::Text("Loads the off-hand weapon.".into())],
        Action::Plan(Plan::Reload(false)) => vec![Say::Text(
            "Takes one action. The chambered round stays.".into(),
        )],
        a => lines(&g.hint(a)),
    };
    if let (Kind::React, Action::Defend(_), None) = (v.kind, r.act, g.rules.opening) {
        rows.push(Say::Text(
            if r.price.is_some() {
                "Takes your turn this round."
            } else {
                "Costs no turn, as the last one was lost. It holds until yours begins."
            }
            .into(),
        ));
    }
    // The narrow columns have no room for it.
    if !r.note.is_empty() && (rows.is_empty() || v.split().is_some()) {
        rows.insert(0, Say::Text(format!("{}.", r.note)));
    }
    rows.extend(r.off.clone().map(Say::Reason));
    Some(Tip {
        icon: Some(r.icon),
        title: r.name.to_string(),
        rows,
        foot: if r.key > 0 {
            r.key.to_string()
        } else {
            String::new()
        },
        ..Tip::default()
    })
}

/// The row the pointer rests on is the one that Enter takes.
pub(in crate::gate) fn point(v: &ChoiceView, s: &mut Shared, id: Option<Id>) {
    let marks = match v.kind {
        Kind::Aim if v.rows.len() > 2 => called::PARTS,
        Kind::Aim => 0,
        _ => v.rows.len(),
    };
    let under = (0..marks).find(|&n| Some(row(n)) == id);
    let s = remember(v, s);
    if s.under != under {
        s.under = under;
        s.hot = under.or(s.hot);
    }
}
fn remember<'a>(v: &ChoiceView, s: &'a mut Shared) -> &'a mut State {
    let s = &mut s.choice;
    if s.of != Some(v.of) {
        *s = State {
            of: Some(v.of),
            ..State::default()
        };
    }
    s
}
/// Every picture of the question tells the time, see [`fresh`].
pub(in crate::gate) fn seen(v: &ChoiceView, s: &mut Shared, now: gesture::Ms) {
    remember(v, s).since.get_or_insert(now);
}
/// A question that has only just opened takes no answer from the keys: the
/// key was meant for the bar.
pub(in crate::gate) fn fresh(v: &ChoiceView, s: &Shared, now: gesture::Ms) -> bool {
    let s = &s.choice;
    s.of == Some(v.of) && s.since.is_some_and(|t| now.saturating_sub(t) < HASTE)
}
/// A refused row still says its act: the game answers with the same reason.
fn take(v: &ChoiceView, s: &mut Shared, n: usize) -> Option<Does> {
    let r = v.rows.get(n)?;
    if v.kind == Kind::Aim && r.off.is_some() {
        return None;
    }
    let every = v.every == Some(true) && r.off.is_none();
    let answers = r.act != Action::Plan(Plan::Will);
    if v.kind == Kind::React && r.off.is_none() && answers {
        // The next blow of the same foe is a new question.
        s.choice = State::default();
    }
    Some(Does::Act(match r.habit {
        Some(h) if every => Action::Habit(h),
        _ => r.act,
    }))
}
pub(in crate::gate) fn touch(v: &ChoiceView, s: &mut Shared, t: &Touch) -> Option<Does> {
    if t.kind != Hand::Click(1) {
        return None;
    }
    match t.id {
        EVERY => {
            let on = v.every?;
            remember(v, s).every = !on;
            None
        }
        MORE if v.more => Some(Does::Act(Action::Open(Panel::Planner))),
        id => take(v, s, (0..v.rows.len()).find(|&n| row(n) == id)?),
    }
}
/// A key while the box asks. `None` leaves the key to the rest of the game.
pub(in crate::gate) fn press(v: &ChoiceView, s: &mut Shared, key: Dik) -> Option<Does> {
    if !v.kind.asks() {
        return None;
    }
    if v.kind == Kind::Aim {
        return called::press(v, s, key);
    }
    let last = v.rows.len().checked_sub(1)?;
    match key {
        Dik(n @ 2..=10) => take(v, s, usize::from(n - 2)),
        Dik::RETURN | Dik::NUMPADENTER => take(v, s, v.hot?),
        Dik::ESCAPE if v.kind == Kind::Feed => Some(Does::Act(Action::Close)),
        Dik::UP | Dik::DOWN => {
            let at = v.hot.unwrap_or(0);
            remember(v, s).hot = Some(if key == Dik::UP {
                at.checked_sub(1).unwrap_or(last)
            } else if at >= last {
                0
            } else {
                at + 1
            });
            None
        }
        // The same row of the other column.
        Dik::LEFT | Dik::RIGHT if v.split().is_some_and(|n| n <= last) => {
            let (at, other) = (v.hot.unwrap_or(0), v.split()?);
            remember(v, s).hot = Some(match key == Dik::RIGHT {
                true if at < other => (at + other).min(last),
                false if at >= other => (at - other).min(other - 1),
                _ => at,
            });
            None
        }
        _ => None,
    }
}
