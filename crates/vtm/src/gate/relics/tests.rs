//! What the relics share. Their own rules are tested beside them.
use super::*;
use inventory::{District, Piece};
pub(in crate::gate) use pack::tests::logged;
mod bargains;
mod gear;
mod hooks;
mod limits;
mod saves;
mod strikes;
pub(in crate::gate) mod styles;
mod woken;

/// Christof and Wilhem against these foes, all within reach, at the start of
/// the second round. Christof stands in slot 0 and acts first, the foes begin
/// at slot 2. The fight takes place in the monastery's cellar: whoever lives
/// there keeps his own key, so `resume::tests::reloaded` can save it.
pub(in crate::gate) fn fight(foes: &[Kind]) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(47, Campaign::with_wilhem(), None);
    g.map = nav::Map::practice_floor();
    for i in 0..2 {
        let sheet = g.campaign.sheet(i);
        let at = [0., 50. * i as f32, 0.];
        let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
        u.f = Gate::equipped_fighter(&sheet, 0);
        u.person = Some(sheet.party.lead);
        u.score = 20 - 2 * i as i16;
        g.units.push(u);
    }
    let mut keys = Vec::new();
    for (i, &kind) in foes.iter().enumerate() {
        let lives = |k: &usize| chronicle::occupant(29, *k) == Some(kind) && !keys.contains(k);
        let key = (0..600).find(lives).unwrap_or(900 + i);
        keys.push(key);
        let mut u = Unit::new(i as i32 + 3, key, kind, [40., 58. * i as f32, 0.], 0);
        let role = match kind {
            Kind::Resident(r) => bestiary::Role::Resident(r),
            k => bestiary::Role::ordinary(k, 1),
        };
        u.assign(role, &g.campaign);
        u.condition.facing = [-1., 0.];
        u.score = 15 - i as i16;
        g.units.push(u);
    }
    for u in &mut g.units {
        u.engaged = true;
        u.rating = u.f.initiative(1).1;
    }
    g.turns = vec![Default::default()];
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    (g.round, g.phase, g.target) = (2, Phase::Player, Some(2));
    (g, h)
}

/// The one copy of a relic there is.
pub(in crate::gate) fn copy(item: Item) -> Piece {
    Piece::roll(item, District::Prague, 1 + item as u64)
}

/// Puts a relic on a hero who did not have it.
pub(in crate::gate) fn wear(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.add(item, 1);
    bag.pieces.0.push(copy(item));
    bag.equip(item);
    assert!(bag.worn(item) && bag.valid());
    g.refit(h, i);
}

/// What the probe answers. Everything left out is the answer of a relic that
/// has no such rule.
#[derive(Clone, Copy, Default)]
pub(in crate::gate) struct Script {
    pub first: Option<usize>,
    pub last: &'static [usize],
    pub meets: Option<(usize, Item)>,
    pub dice: Option<fn(&Gate, &Aimed, &mut Dice)>,
    pub strike: Option<fn(&Gate, &Impact, &mut Strike)>,
    pub keeps: Option<Item>,
    pub settled: Option<fn(&mut Gate, &Handle, &Blow)>,
    pub refuses: Option<&'static str>,
    pub words: Option<&'static str>,
}
thread_local! {
    static SCRIPT: std::cell::Cell<Option<Script>> = const { std::cell::Cell::new(None) };
    static CALLS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// A rule for tests. It answers as told and writes down every call.
pub(super) struct Probe;
/// Listens until it is dropped.
pub(in crate::gate) struct Watch;
pub(in crate::gate) fn probe(s: Script) -> Watch {
    CALLS.take();
    SCRIPT.set(Some(s));
    Watch
}
impl Watch {
    /// The calls since the last look.
    pub fn calls(&self) -> Vec<String> {
        CALLS.take()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        SCRIPT.set(None);
    }
}
impl Probe {
    fn heard(call: String) -> Script {
        let s = SCRIPT.get();
        if s.is_some() {
            CALLS.with_borrow_mut(|c| c.push(call));
        }
        s.unwrap_or_default()
    }
}
impl Part for Probe {
    fn round(&self, g: &mut Gate) {
        Self::heard(format!("round {}", g.round));
    }
    fn order(&self, g: &mut Gate) {
        let s = Self::heard(format!("order {}", g.round));
        for &i in s.last {
            assert!(g.go_last(i));
        }
        if let Some(i) = s.first {
            assert!(g.go_first(i));
        }
    }
    fn meets(&self, _: &Gate, foe: usize, to: usize) -> Option<(usize, Item)> {
        Self::heard(format!("meets {foe} {to}")).meets
    }
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if let Some(f) = SCRIPT.get().and_then(|s| s.dice) {
            f(g, a, d);
        }
    }
    fn strike(&self, g: &Gate, hit: &Impact, s: &mut Strike) {
        if let Some(f) = Self::heard(format!("strike {} {}", hit.who, hit.to)).strike {
            f(g, hit, s);
        }
    }
    fn keeps(&self, _: &Gate, hit: &Impact, _: &Strike) -> Option<Item> {
        Self::heard(format!("keeps {} {}", hit.who, hit.to)).keeps
    }
    fn settled(&self, g: &mut Gate, h: &Handle, b: &Blow) {
        let meant = if b.meant.is_some() { " meant" } else { "" };
        if let Some(f) = Self::heard(format!("settled {} {}{meant}", b.who, b.to)).settled {
            f(g, h, b);
        }
    }
    fn turn_over(&self, _: &mut Gate, who: usize, t: Turn) {
        Self::heard(format!("turn {who} {t:?}"));
    }
    fn over(&self, _: &mut Gate) {
        Self::heard("over".into());
    }
    fn refuses(&self, _: &Gate, _: tactics::Plan, _: Option<usize>) -> Option<&'static str> {
        SCRIPT.get().and_then(|s| s.refuses)
    }
    fn words(&self, _: &Gate, _: tactics::Plan, _: Option<usize>, out: &mut Vec<String>) {
        out.extend(SCRIPT.get().and_then(|s| s.words).map(String::from));
    }
}
