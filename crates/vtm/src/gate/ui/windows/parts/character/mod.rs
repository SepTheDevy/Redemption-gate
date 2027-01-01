//! The character window: one member of the party on five pages. The frame, the
//! tabs and the faces are here, every page has a file of its own.
use super::*;
use crate::gate::{
    keys::Bind,
    ui::{
        Ui, field,
        look::hue::*,
        window::{BAG, DEFENSES, MOVES, POWERS, SHEET},
    },
};

pub mod bag;
pub mod defenses;
pub mod moves;
pub mod powers;
pub mod sheet;

/// The frame is done. Whether a page has come over is written in its own file.
pub const READY: bool = true;
pub const WIN: Win = Win::Character;
/// The number of the first face.
const FACES: u16 = 5000;
const FACE: f32 = 40.;
const STEP: f32 = 46.;
const NAMES: [&str; 5] = ["Bag", "Character", "Powers", "Moves", "Defenses"];

/// The keys that work on a page and one remark, for the lower edge.
#[derive(Default)]
pub struct Low {
    pub keys: Vec<(String, &'static str)>,
    pub right: String,
}

#[derive(Default)]
pub struct State {
    /// Whom the window shows. The pages read it here.
    pub who: Person,
    /// Clan and generation, and for whom and in what state that was found out.
    line: String,
    known: Option<(Person, Person, bool, bool)>,
    /// What was searched for on each page, and the page of the last picture.
    typed: [String; 5],
    page: u8,
}
impl State {
    /// Every page has a search of its own in the one field of the window.
    fn turn(&mut self, to: u8, field: &mut field::Entry) {
        let from = std::mem::replace(&mut self.page, to);
        if from == to {
            return;
        }
        if let Some(kept) = self.typed.get_mut(usize::from(from)) {
            *kept = field.text();
        }
        let text = self.typed.get(usize::from(to));
        *field = field::Entry::new(text.map_or("", |s| s), 40);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {}
pub(in crate::gate) fn run(_: &mut Gate, _: &Handle, d: Deed) {
    match d {}
}

pub struct Own;
impl Own {
    fn face(g: &Gate, id: Id) -> Option<Person> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let n = usize::from(n.checked_sub(FACES)?);
        g.members().get(n).copied()
    }
}
impl Page for Own {
    fn watch(&self, g: &mut Gate, _: &Handle) {
        if !g.ui.windows.open(WIN) {
            g.ui.screen.windows.frame.typed = Default::default();
        }
    }
    fn touch(&self, g: &Gate, _: &mut view::State, t: &Touch) -> Vec<Does> {
        match (t.kind, Self::face(g, t.id)) {
            (Kind::Click(_), Some(who)) => vec![Does::Order(Order::Look(who))],
            _ => vec![],
        }
    }
    fn press(&self, g: &Gate, _: &mut view::State, k: Dik, _: Mods) -> Option<Vec<Does>> {
        let key = g.keys.lookup(k)?;
        let n = Bind::PEOPLE.iter().position(|&b| b == key)?;
        // Never pass a missing portrait through to world focus or recenter.
        if g.ui.carry.is_some() || g.ui.focus.is_some() {
            return Some(vec![]);
        }
        Some(
            g.members()
                .get(n)
                .map_or_else(Vec::new, |&who| vec![Does::Order(Order::Look(who))]),
        )
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let who = Self::face(g, id)?;
        let shown = who == s.windows.frame.who;
        let shortcut = g
            .members()
            .iter()
            .position(|&p| p == who)
            .and_then(|i| Bind::PEOPLE.get(i))
            .map_or_else(String::new, |&b| g.keys.name(b));
        Some(Tip {
            title: who.name().into(),
            kind: if shown { "Shown here" } else { "Click to show" }.into(),
            foot: shortcut,
            ..Tip::default()
        })
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, w: &Windows) {
        let lead = g.campaign.party.lead;
        let who = w.person(WIN).filter(|&p| g.campaign.party.has(p));
        let who = who.unwrap_or(lead);
        let mine = &mut s.windows.frame;
        mine.who = who;
        // Reading somebody else's sheet copies it, so not in every picture.
        let c = &g.campaign;
        let state = (
            who,
            lead,
            c.vitae().is_some(),
            c.journey.story.heart.drained(),
        );
        if mine.known != Some(state) {
            mine.known = Some(state);
            let i = c.party.index(who).unwrap_or(0);
            let sheet = g.sheet_of(i);
            mine.line = sheet.lineage().collect::<Vec<_>>().join(", ");
        }
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let Some(page) = p.ui.windows.drawn().iter().find(|w| w.win == WIN) else {
        return;
    };
    let page = page.page;
    let mut mine = std::mem::take(&mut p.ui.screen.windows.frame);
    mine.turn(page, p.ui.search(WIN));
    p.ui.screen.windows.frame = mine;
    let who = p.ui.screen.windows.frame.who;
    let line = p.ui.screen.windows.frame.line.clone();
    let keys = [
        Bind::Inventory,
        Bind::Sheet,
        Bind::Powers,
        Bind::Skills,
        Bind::Reactions,
    ]
    .map(|b| g.keys.name(b));
    let tabs: Vec<Tab> = (0..5)
        .map(|n| Tab {
            id: Id::Page(WIN, n),
            text: NAMES[usize::from(n)],
            key: &keys[usize::from(n)],
            on: n == page,
        })
        .collect();
    let mut low = match page {
        BAG => bag::foot(g, p.ui),
        SHEET => sheet::foot(g, p.ui),
        POWERS => powers::foot(g, p.ui),
        MOVES => moves::foot(g, p.ui),
        _ => defenses::foot(g, p.ui),
    };
    // Nobody moves behind a window. Without a word that looks like a hang.
    if g.others_act() {
        low.right = "The fight waits for this window".into();
    }
    let foot: Vec<_> = low.keys.iter().map(|(k, s)| (k.as_str(), *s)).collect();
    let members = g.members();
    let points = g.campaign.xp_left(g.campaign.party.index(who).unwrap_or(0));
    let side = members.len() as f32 * STEP;
    let head = Head {
        title: who.name(),
        sub: &line,
        // The bag counts the money of the time, the rest what can still be learned.
        purse: (page == BAG).then(|| g.campaign.bag.wealth()),
        money: g.campaign.currency(),
        tally: (page != BAG).then_some((points, "XP")),
        tabs: &tabs,
        side,
        foot: Foot {
            keys: &foot,
            right: &low.right,
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| {
        if sheet::can_learn(&p.ui.screen.windows.sheet, None)
            && let Some(at) = p.spots.find(Id::Page(WIN, SHEET)).map(|s| s.rect)
        {
            // A spot keeps real pixels, drawing wants design units.
            let at = p.ui.unit.design_rect(at);
            sheet::sign(p, at);
        }
        faces(g, p, beside_tabs(body, side), &members, who);
        match page {
            BAG => bag::show(g, p, body, who),
            SHEET => sheet::show(g, p, body, who),
            POWERS => powers::show(g, p, body, who),
            MOVES => moves::show(g, p, body, who),
            DEFENSES => defenses::show(g, p, body, who),
            _ => {}
        }
    });
}

/// Everybody of the party, to look at without changing who acts.
fn faces(g: &Gate, p: &mut Paint<'_, '_>, [x, y, ..]: Rect, members: &[Person], who: Person) {
    for (n, &person) in members.iter().enumerate() {
        let at = [x + (n as f32 + 1.) * STEP - FACE / 2., y + 21.];
        let id = Id::Button(Button::Other(FACES + n as u16));
        let unit = g.campaign.party.index(person).and_then(|i| g.units.get(i));
        let face = unit.map_or(person.into(), |u| u.portrait());
        p.face(at, FACE, id, face, person == who, None);
        if sheet::can_learn(&p.ui.screen.windows.sheet, Some(person)) {
            sheet::sign(p, [at[0] - FACE / 2., at[1] - FACE / 2., FACE, FACE]);
        }
    }
}
