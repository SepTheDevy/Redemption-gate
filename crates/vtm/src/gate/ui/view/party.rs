//! The cards of the party.
use super::super::super::{
    Action, Defense, Gate, HERO, Panel, Person, Phase, campaign, keys::Bind, portrait::Face,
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

/// Squares for lasting effects beside one card.
pub const MARKS: usize = 4;

/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// Whom the windows and the bottom group show. Written from
    /// `Windows::viewed` before every picture, `None` for the leader.
    pub viewed: Option<Person>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blood {
    pub id: Id,
    pub pool: u8,
    pub most: u8,
    /// Not more than one turn can take.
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
// The portrait beside the bar has the numbers from 1000.
const FIRST: u16 = 3300;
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
        .filter_map(|&p| card(g, p, viewed == p, many && explore, block.as_ref()))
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
        .say("Bags and worn things of everybody, side by side."),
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
        .off(block)
}

fn card(g: &Gate, p: Person, selected: bool, links: bool, block: Option<&String>) -> Option<Card> {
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
        Blood {
            id: spot(p, BLOOD),
            pool: v.pool,
            most,
            low: v.pool <= turn,
            tip: Tip {
                rows: vec![
                    Row::Big(v.pool.to_string(), format!("/ {most}"), "Blood".into()),
                    Row::Text(text),
                ],
                ..who("Blood".into(), Tone::Plain, p.name())
            },
        }
    });
    let bare = vitality.is_none() && u.f.armor == 0 && !down;
    let room = MARKS - usize::from(bare);
    let mut marks = Mark::row(g, i, room, |n| spot(p, n as u16));
    if bare {
        let missing = Mark {
            id: spot(p, MARKS as u16),
            icon: "ShieldCrossIcon",
            text: String::new(),
            active: true,
            broken: true,
            tip: no_armour(g, i),
        };
        marks.insert(0, missing);
    }
    let learn = (i == HERO && g.campaign.can_afford_lesson()).then(|| {
        Knob::new(
            spot(p, LEARN),
            "Experience to spend",
            Does::Order(Order::Open(p, Win::Character, SHEET)),
        )
        .say(format!(
            "{} XP left. Open the character sheet.",
            g.campaign.available_xp()
        ))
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
        menu: menu(g, i, p, waiting, links, block),
        life,
    })
}

/// Why nothing can be handed over now, in the words of the transfer itself.
fn give_block(g: &Gate) -> Option<String> {
    g.give_block().map(str::to_owned)
}

fn no_armour(g: &Gate, i: usize) -> Tip {
    let search = match g.kit_bag(i).spare_armor() {
        Some(a) => format!("Equip {} in inventory.", a.name()),
        None => "Search a supply chest or check storage.".into(),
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
    let state = if !u.alive() {
        "Down"
    } else if i == HERO {
        match g.phase {
            Phase::Player => "Your turn",
            Phase::React => "Choose a defense",
            Phase::Explore => "Leads the group",
            _ => "Acts on initiative",
        }
    } else if g.phase == Phase::Explore {
        "Click to lead"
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
    rows.push(Row::Text(state.into()));
    rows.push(Row::Key("Twice".into(), "Show on screen".into()));
    Tip {
        rows,
        ..who(p.name().into(), Tone::Friend, "")
    }
}

/// The right button on a member, wherever it is shown.
pub(super) fn member_menu(g: &Gate, i: usize) -> Vec<Line> {
    let Some(&p) = g
        .members()
        .iter()
        .find(|&&p| g.campaign.party.index(p) == Some(i))
    else {
        return Vec::new();
    };
    let waiting = match i {
        HERO => g.campaign.party.waiting,
        _ => g.campaign.party.others[i - 1].waiting,
    };
    menu(g, i, p, waiting, false, None)
}
fn menu(
    g: &Gate,
    i: usize,
    p: Person,
    waiting: bool,
    links: bool,
    block: Option<&String>,
) -> Vec<Line> {
    let page = |n| Does::Order(Order::Open(p, Win::Character, n));
    let mut rows = Vec::new();
    if links {
        let text = match (waiting, i == HERO) {
            (true, false) => "Follow me",
            (false, false) => "Wait here",
            (true, true) => "Lead the group",
            (false, true) => "Scout alone",
        };
        rows.push(line(text, Does::Act(Action::Link(p)), block.cloned()));
    }
    let mut show = Line::new("Show on screen", Does::Act(Action::Centre(i)));
    show.strong = true;
    rows.push(show);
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
    rows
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
