//! The cards of the party.
use super::super::super::{
    Action, Defense, Gate, HERO, Lasts, Panel, Person, Phase, campaign, keys::Bind, portrait::Face,
    tactics::Plan,
};
use super::super::{
    flow::{Order, Verb},
    gesture::{Kind, Touch},
    menu::{Does, Line},
    screen::place::Part,
    spot::{Button, Id},
    tip::{Row, Tip, Tone},
    window::{BAG, SHEET, Win},
};
use super::bits::{self, Knob, Life, Mark, line, who};
use crate::gate::party::Formation;

/// Squares for lasting effects in one column beside a card.
pub const MARKS: usize = 4;
/// Columns of them where nothing else stands beside the cards.
const COLUMNS: usize = 2;

/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// Whom the windows show. Written from `Windows::viewed` before every
    /// picture, `None` for the leader.
    pub viewed: Option<Person>,
    /// No window and no other part stands where a second column of effects
    /// would be. Written before every picture too.
    pub wide: bool,
}
impl State {
    /// How many squares fit beside one card.
    fn room(&self) -> usize {
        if self.wide { MARKS * COLUMNS } else { MARKS }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blood {
    pub id: Id,
    pub pool: u8,
    pub most: u8,
    /// Not more than one turn can take, or so little that hunger sets in.
    pub low: bool,
    pub tip: Tip,
}
/// The chain between a card and the next one, or the place where it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub knob: Knob,
    pub linked: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub person: Person,
    /// Its place among the fighters. It changes when somebody else leads.
    pub unit: usize,
    pub id: Id,
    pub name: &'static str,
    pub face: Face,
    pub life: Life,
    pub blood: Option<Blood>,
    /// Willpower: left, most.
    pub will: (u8, u8),
    pub marks: Vec<Mark>,
    /// The windows and the bottom group show this one.
    pub selected: bool,
    /// May act or choose a defense at this moment.
    pub ready: bool,
    pub leader: bool,
    pub down: bool,
    /// The pointer is on this one, here, in the turn order or in the world.
    pub hot: bool,
    /// Stands and waits, so its card moves away from the others.
    pub waiting: bool,
    /// Experience waits to be spent.
    pub learn: Option<Knob>,
    /// Only with two or more, between fights.
    pub link: Option<Link>,
    /// Why nothing can be given now.
    pub closed: Option<String>,
    pub tip: Tip,
    pub menu: Vec<Line>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub cards: Vec<Card>,
    /// Above the cards. Its right button is that of the whole part.
    pub party: Knob,
    pub ground: Vec<Line>,
    /// Below them.
    pub group: Option<Knob>,
    pub sneak: Option<Knob>,
}
impl View {
    pub(super) fn knobs(&self) -> impl Iterator<Item = &Knob> {
        let own = [Some(&self.party), self.group.as_ref(), self.sneak.as_ref()];
        let cards = self
            .cards
            .iter()
            .flat_map(|c| [c.learn.as_ref(), c.link.as_ref().map(|l| &l.knob)]);
        own.into_iter().chain(cards).flatten()
    }
    pub fn tip(&self, id: Id) -> Option<&Tip> {
        for c in &self.cards {
            if c.id == id {
                return Some(&c.tip);
            }
            if let Some(b) = c.blood.as_ref().filter(|b| b.id == id) {
                return Some(&b.tip);
            }
            if let Some(m) = c.marks.iter().find(|m| m.id == id) {
                return Some(&m.tip);
            }
        }
        self.knobs().find(|k| k.id == id).map(|k| &k.tip)
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        if id == self.party.id {
            return Some(("Party".into(), self.ground.clone()));
        }
        let c = self.card(id)?;
        Some((c.name.into(), c.menu.clone()))
    }
    /// The card with this spot. Its blood and its states mean the card too.
    fn card(&self, id: Id) -> Option<&Card> {
        self.cards.iter().find(|c| {
            let blood = c.blood.as_ref().is_some_and(|b| b.id == id);
            blood || c.id == id || c.marks.iter().any(|m| m.id == id)
        })
    }
}

/// Whose blood or state this is.
pub(super) fn whose(g: &Gate, id: Id) -> Option<Person> {
    let Id::Button(Button::Other(n)) = id else {
        return None;
    };
    let n = n.checked_sub(FIRST)?;
    let p = g.members().into_iter().find(|&p| p as u16 == n / 20)?;
    (n % 20 <= BLOOD).then_some(p)
}

/// Numbers of the small spots: the person, then the thing on the card.
// The portrait beside the bar has the numbers from 1000. The states of a card
// come first, so many as both columns hold.
const FIRST: u16 = 3300;
const BARE: u16 = (MARKS * COLUMNS) as u16;
const BLOOD: u16 = 10;
const LEARN: u16 = 11;
const LINK: u16 = 12;
fn spot(p: Person, n: u16) -> Id {
    Id::Button(Button::Other(FIRST + p as u16 * 20 + n))
}

pub fn view(g: &Gate, s: &super::State) -> View {
    let block = g.order_block().map(str::to_owned);
    let members = g.members();
    let viewed = s.party.viewed.filter(|p| members.contains(p));
    let viewed = viewed.unwrap_or(g.campaign.party.lead);
    let many = members.len() > 1;
    let explore = g.phase == Phase::Explore && !g.rules.stepping;
    let cards = members
        .iter()
        .filter_map(|&p| {
            let learns = s.windows.sheet.learns(p);
            let room = s.party.room();
            let links = many && explore;
            card(g, p, viewed == p, links, block.as_ref(), learns, room)
        })
        .map(|c| Card {
            hot: s.hover == Some(c.unit),
            ..c
        })
        .collect();
    let sneak = Does::Act(Action::Plan(Plan::Hide));
    View {
        cards,
        party: Knob::new(
            Id::Button(Button::Party),
            "Party",
            Does::Order(Order::Toggle(Win::Party, 0)),
        )
        .key(g.keys.name(Bind::PartyView))
        .say("Bags and equipment of everybody, side by side."),
        ground: bits::ground(g, Part::Party),
        group: many.then(|| group(g, block)),
        sneak: Some({
            let k = Knob::new(Id::Button(Button::Sneak), "Sneak", sneak)
                .key(g.keys.name(Bind::Sneak))
                .on(g.rules.sneaking);
            k.say(if g.rules.sneaking {
                "Leave hiding."
            } else {
                "Approach unseen for an ambush."
            })
            .off((!g.usable(Action::Plan(Plan::Hide))).then(|| g.reason(Action::Plan(Plan::Hide))))
        }),
    }
}

fn group(g: &Gate, block: Option<String>) -> Knob {
    let party = &g.campaign.party;
    let linked = !party.waiting && party.others.iter().all(|m| !m.waiting);
    let (does, say) = if linked {
        (Action::Link(party.lead), "Click to scout alone.")
    } else {
        (Action::Regroup, "Everyone follows.")
    };
    Knob::new(Id::Button(Button::Group), "Group", Does::Act(does))
        .on(linked)
        .say(say)
        .say("Ctrl-drag on open ground to select a group.")
        .say(format!(
            "Formation: {}. Right-click a portrait to change it.",
            g.settings.taste.formation.name()
        ))
        .off(block)
}

fn card(
    g: &Gate,
    p: Person,
    selected: bool,
    links: bool,
    block: Option<&String>,
    learns: bool,
    room: usize,
) -> Option<Card> {
    let i = g.campaign.party.index(p)?;
    let u = g.units.get(i)?;
    let (vitality, waiting) = if i == HERO {
        (g.campaign.vitae(), g.campaign.party.waiting)
    } else {
        let m = &g.campaign.party.others[i - 1];
        (m.vitality, m.waiting)
    };
    let life = Life::of(u);
    let down = !u.alive();
    let will = (g.resolve_left(i), campaign::resolve());
    let ready = i == HERO && !down && matches!(g.phase, Phase::Player | Phase::React);
    let blood = vitality.map(|v| {
        let (most, turn) = v.limits();
        let text = format!("{} blood available this turn", v.allowance());
        let hunger = g.hunger_words(i);
        let mut rows = vec![
            Row::Big(v.pool.to_string(), format!("/ {most}"), "Blood".into()),
            Row::Text(text),
        ];
        let low = v.pool <= turn || hunger.is_some();
        rows.extend(hunger.map(Row::Text));
        Blood {
            id: spot(p, BLOOD),
            pool: v.pool,
            most,
            low,
            tip: Tip {
                rows,
                ..who("Blood".into(), Tone::Plain, p.name())
            },
        }
    });
    let bare = vitality.is_none() && u.f.armor == 0 && !down;
    let room = room - usize::from(bare);
    let mut marks = Mark::row(g, i, room, |n| spot(p, n as u16));
    if bare {
        let missing = Mark {
            id: spot(p, BARE),
            icon: "ShieldCrossIcon",
            text: String::new(),
            active: true,
            broken: true,
            lasts: Lasts::Unsaid,
            tip: no_armour(g, i),
        };
        marks.insert(0, missing);
    }
    // Counting a companion's points copies his sheet, so the sheet's own
    // watch keeps that answer.
    let learn = ((i == HERO && g.campaign.can_afford_lesson()) || learns).then(|| {
        let said = if i == HERO {
            let left = g.campaign.available_xp();
            format!("{left} XP left. Open the character sheet.")
        } else {
            "Experience to spend. Open the character sheet.".into()
        };
        Knob::new(
            spot(p, LEARN),
            "Experience to spend",
            Does::Order(Order::Open(p, Win::Character, SHEET)),
        )
        .say(said)
    });
    Some(Card {
        person: p,
        unit: i,
        id: Id::Face(p),
        name: p.name(),
        face: u.portrait(),
        blood,
        will,
        marks,
        selected,
        ready,
        leader: i == HERO && g.phase == Phase::Explore,
        down,
        hot: false,
        waiting,
        learn,
        link: links.then(|| link(g, p, waiting, block)),
        closed: give_block(g),
        tip: tip(g, i, p, &life, will),
        menu: member_menu(g, i),
        life,
    })
}

/// Why nothing can be handed over now, in the words of the transfer itself.
fn give_block(g: &Gate) -> Option<String> {
    g.give_block().map(str::to_owned)
}

fn no_armour(g: &Gate, i: usize) -> Tip {
    let search = match g.kit_bag(i).spare_armor() {
        Some(a) => format!("{} is in the bag. Equip it.", a.name()),
        None => "Look in a supply chest or in the storage.".into(),
    };
    Tip {
        title: "No armour".into(),
        rows: vec![
            Row::Text(search),
            Row::Text("A mortal has no natural soak against lethal damage.".into()),
        ],
        ..Tip::default()
    }
}

fn link(g: &Gate, p: Person, waiting: bool, block: Option<&String>) -> Link {
    let (state, click) = match (waiting, g.campaign.party.lead == p) {
        (false, true) => ("Linked", "Click to scout alone."),
        (true, true) => ("Scouting", "Click to lead the group."),
        (false, false) => ("Following", "Click to hold position."),
        (true, false) => ("Waiting", "Click to follow."),
    };
    let mut knob = Knob::new(spot(p, LINK), state, Does::Act(Action::Link(p)))
        .on(!waiting)
        .say(click)
        .off(block.cloned());
    knob.tip.kind = p.name().into();
    Link {
        knob,
        linked: !waiting,
    }
}

fn tip(g: &Gate, i: usize, p: Person, life: &Life, will: (u8, u8)) -> Tip {
    let u = &g.units[i];
    // Who can take the lead has a key row of its own below.
    let can_lead = u.alive() && i != HERO && g.phase == Phase::Explore;
    let state = if !u.alive() {
        "Down"
    } else if i == HERO {
        match g.phase {
            Phase::Player if g.beast_rides() => g.beast_title(HERO),
            Phase::Player => "Your turn",
            Phase::React => "Choose a defense",
            Phase::Explore => "Leads the group",
            _ => "Acts on initiative",
        }
    } else if g.turns.get(i - 1).is_some_and(|t| t.guard != Defense::None) {
        "Defending"
    } else if g.turns.get(i - 1).is_some_and(|t| t.rules.delayed) {
        "Delayed"
    } else {
        "Acts on initiative"
    };
    let health = Row::Big(
        life.left.to_string(),
        format!("/ {}", life.most),
        life.word.clone(),
    );
    let mut rows = vec![health];
    if u.f.aggravated > 0 && (u.f.vampire || u.f.ghoul) {
        rows.push(Row::Text(format!("{} aggravated", u.f.aggravated)));
    }
    rows.push(Row::Text(format!("Willpower    {} / {}", will.0, will.1)));
    if i == HERO && will.0 < will.1 {
        rows.push(Row::Text(g.campaign.recovery_hint()));
    }
    if can_lead {
        rows.push(Row::Key("Click".into(), format!("Lead as {}", p.name())));
    } else if g.team() > 1 || g.phase != Phase::Explore {
        rows.push(Row::Text(state.into()));
    }
    rows.push(Row::Key("Double-click".into(), "Show on screen".into()));
    Tip {
        rows,
        ..who(p.name().into(), Tone::Friend, "")
    }
}

/// The right button on a member: the same lines on the card, on the tile and
/// on the figure, and the first is what the left button does.
pub(in crate::gate::ui) fn member_menu(g: &Gate, i: usize) -> Vec<Line> {
    let Some(&p) = g
        .members()
        .iter()
        .find(|&&p| g.campaign.party.index(p) == Some(i))
    else {
        return Vec::new();
    };
    let page = |n| Does::Order(Order::Open(p, Win::Character, n));
    let mut rows = Vec::new();
    if g.phase == Phase::Explore && g.team() > 1 {
        let block = || g.order_block().map(str::to_owned);
        if i != HERO {
            let does = Does::Act(Action::Lead(p));
            let mut lead = line(&format!("Lead as {}", p.name()), does, block());
            lead.strong = true;
            rows.push(lead);
        }
        let text = match (waits(g, i), i == HERO) {
            (true, false) => "Follow me",
            (false, false) => "Wait here",
            (true, true) => "Lead the group",
            (false, true) => "Scout alone",
        };
        rows.push(line(text, Does::Act(Action::Link(p)), block()));
        if (0..g.team()).any(|n| waits(g, n)) {
            rows.push(line(
                "Gather the group",
                Does::Act(Action::Regroup),
                block(),
            ));
        }
    }
    rows.push(Line::new("Show on screen", Does::Act(Action::Centre(i))));
    let mut bag = Line::new("Open bag", page(BAG));
    bag.gap = true;
    rows.push(bag);
    rows.push(Line::new("Open character", page(SHEET)));
    rows.push(line(
        "Give selected items",
        Does::Order(Order::Items(Verb::Give(p))),
        give_block(g),
    ));
    let mut look = Line::new("Examine", Does::Act(Action::Open(Panel::Examine(i))));
    look.gap = true;
    rows.push(look);
    if g.team() > 1 {
        let shapes = Formation::ALL
            .into_iter()
            .map(|shape| {
                let row = Line::new(shape.name(), Does::Act(Action::Formation(shape)));
                if g.settings.taste.formation == shape {
                    row.note("Current").main()
                } else {
                    row
                }
            })
            .collect();
        rows.push(Line::more("Formation", shapes).key(&g.keys.name(Bind::Formation)));
    }
    rows
}

fn waits(g: &Gate, i: usize) -> bool {
    let party = &g.campaign.party;
    match i {
        HERO => party.waiting,
        _ => party.others.get(i - 1).is_some_and(|m| m.waiting),
    }
}

/// Where a carried portrait is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Card(Person),
    /// Between the cards or on their small signs.
    Column,
    Away,
}
/// What letting go of a portrait does: away from the others it stays behind,
/// among them it comes along again. No words where nothing would change.
pub fn carried(
    g: &Gate,
    p: Person,
    over: Over,
) -> Result<(&'static str, Option<Action>), &'static str> {
    if g.team() < 2 {
        return Err("Nobody is with you.");
    }
    if let Some(why) = g.order_block() {
        return Err(why);
    }
    let alone = |p| {
        let i = g.campaign.party.index(p);
        i.is_some_and(|i| waits(g, i))
    };
    Ok(match over {
        Over::Away if alone(p) => ("", None),
        Over::Away if g.campaign.party.lead == p => ("Scout alone", Some(Action::Link(p))),
        Over::Away => ("Leave the group", Some(Action::Link(p))),
        _ if alone(p) => ("Join the group", Some(Action::Link(p))),
        Over::Card(q) if alone(q) => ("Join the group", Some(Action::Link(q))),
        _ => ("", None),
    })
}

/// What a hand on this part does. A drop on a card is answered by the bags.
pub fn touch(g: &Gate, v: &View, t: &Touch) -> Vec<Does> {
    let Kind::Click(n) = t.kind else {
        return Vec::new();
    };
    let Some(c) = v.card(t.id) else {
        return match n {
            1 => bits::press(t.id, v.knobs()).into_iter().collect(),
            _ => Vec::new(),
        };
    };
    let look = Does::Order(Order::Look(c.person));
    if bits::armed(g) {
        return match n {
            1 => vec![Does::Act(Action::Target(c.unit))],
            _ => Vec::new(),
        };
    }
    match n {
        1 if g.phase == Phase::Explore && c.unit != HERO => {
            vec![look, Does::Act(Action::Lead(c.person))]
        }
        1 => vec![look],
        _ => vec![Does::Act(Action::Centre(c.unit))],
    }
}
