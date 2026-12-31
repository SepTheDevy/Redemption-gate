//! The three outfits beside the figure. A click puts one on, or keeps what is
//! worn under an empty medal. The right button of the mouse shows the rest.
//! What an outfit is and when it goes on is in `transfer/outfits.rs`.
use super::*;
use crate::gate::{
    transfer::{Lack, NUMERALS, OUTFITS, Outfit, Spot},
    ui::look::Medal,
};

/// The first of the three.
const FIRST: u16 = 5106;

pub fn id(n: usize) -> Id {
    Id::Button(Button::Other(FIRST + n as u16))
}
pub fn number(id: Id) -> Option<usize> {
    let Id::Button(Button::Other(n)) = id else {
        return None;
    };
    let n = usize::from(n.checked_sub(FIRST)?);
    (n < OUTFITS).then_some(n)
}

/// What stands behind one of them.
#[derive(Default)]
struct Kept {
    outfit: Option<Outfit>,
    /// All of it is worn at this moment.
    on: bool,
    /// And the same weapon is drawn.
    exact: bool,
    lacks: Vec<Lack>,
    /// What comes out of another bag or the storage: from where, and its name.
    brought: Vec<(String, &'static str)>,
}
impl Kept {
    fn read(g: &Gate, who: Person, bag: &inventory::Bag, n: usize) -> Self {
        let c = &g.campaign;
        let Some(o) = c.wardrobe.get(who, n) else {
            return Self::default();
        };
        let from = |s: Spot| match s {
            Spot::With(Holder::Person(p)) => Some(p.name().to_owned()),
            Spot::With(_) => Some("the storage".to_owned()),
            _ => None,
        };
        let lacks = c.lacks(who, o);
        let lacking = |x| lacks.iter().any(|l| l.part == x);
        let brought = o.parts().filter(|&x| !lacking(x));
        let brought = brought.filter_map(|x| Some((from(c.spot_of(who, x))?, x.item.name())));
        Self {
            on: o.same(bag),
            exact: o.exact(bag),
            brought: brought.collect(),
            outfit: Some(o.clone()),
            lacks,
        }
    }
    /// Nothing of it can go on.
    fn lost(&self) -> bool {
        let all = self.outfit.as_ref().map_or(0, |o| o.parts().count());
        self.lacks.len() >= all
    }
}

/// The three of the person in the window, made again when something changed.
pub struct Medals {
    who: Person,
    turn: u32,
    haven: bool,
    each: [Kept; OUTFITS],
    /// Nothing is worn that could be kept.
    bare: bool,
    /// Why nobody can change now.
    busy: Option<String>,
    /// Why nothing can be kept or cleared now.
    still: Option<String>,
}
impl Medals {
    pub fn renew(old: &mut Option<Self>, g: &Gate, who: Person) {
        let c = &g.campaign;
        let Some(bag) = c.bag_of(who) else {
            *old = None;
            return;
        };
        let (turn, haven) = (g.items.turn, c.at_haven());
        let steady = old.as_ref().is_some_and(|m| {
            let mut each = m.each.iter().enumerate();
            (m.who, m.turn, m.haven) == (who, turn, haven)
                && each.all(|(n, k)| c.wardrobe.get(who, n) == k.outfit.as_ref())
        });
        if !steady {
            *old = Some(Self {
                who,
                turn,
                haven,
                each: std::array::from_fn(|n| Kept::read(g, who, bag, n)),
                bare: Outfit::of(bag).is_empty(),
                busy: None,
                still: None,
            });
        }
        // A fight or a scene changes these without touching a thing.
        if let Some(m) = old {
            m.busy = g.may_dress(who).err();
            m.still = g.may_move_now().err();
        }
    }
    /// Why it cannot be kept under this medal.
    fn unkept(&self) -> Option<String> {
        let bare = || format!("{} is not wearing anything.", self.who.name());
        self.still.clone().or_else(|| self.bare.then(bare))
    }
    /// Why a click on it does nothing.
    fn refuses(&self, n: usize) -> Option<String> {
        let k = &self.each[n];
        if k.outfit.is_none() {
            return self.unkept();
        }
        let lost = || "Nothing of this outfit is there.".to_owned();
        self.busy.clone().or_else(|| k.lost().then(lost))
    }

    pub fn tip(&self, n: usize) -> Option<Tip> {
        let k = self.each.get(n)?;
        let mut rows = Vec::new();
        let kind = match (&k.outfit, k.lacks.len()) {
            (None, _) => "Empty".into(),
            _ if k.on => "Worn now".into(),
            (_, 0) => String::new(),
            (_, 1) => "1 item is missing".into(),
            (_, n) => format!("{n} items are missing"),
        };
        if let Some(o) = &k.outfit {
            let all: Vec<_> = o.parts().map(|x| x.item.name()).collect();
            rows.push(Row::Text(all.join(", ")));
        }
        let mut from: Vec<(&str, Vec<&str>)> = Vec::new();
        for (place, name) in &k.brought {
            match from.iter_mut().find(|f| f.0 == place) {
                Some(f) => f.1.push(name),
                None => from.push((place, vec![name])),
            }
        }
        let from = from.into_iter();
        rows.extend(from.map(|(p, all)| Row::Text(format!("From {p}: {}", all.join(", ")))));
        let why = |l: &Lack| Row::Reason(format!("{}: {}", l.part.item.name(), l.reason));
        rows.extend(k.lacks.iter().map(why));
        let refused = self.refuses(n);
        let does = match &k.outfit {
            None => Some("Save what is worn"),
            Some(_) => (!k.exact).then_some("Put on"),
        };
        match (refused, does) {
            // Every missing thing has said why already.
            (Some(_), _) if k.lost() && k.outfit.is_some() && self.busy.is_none() => {}
            (Some(why), _) => rows.push(Row::Reason(why)),
            (None, Some(does)) => rows.push(Row::Key("Click".into(), does.into())),
            (None, None) => {}
        }
        if k.outfit.is_some() {
            rows.push(Row::Key("Right-click".into(), "Menu".into()));
        }
        Some(Tip {
            title: name(n),
            kind,
            rows,
            ..Tip::default()
        })
    }

    pub fn menu(&self, n: usize) -> Option<(String, Vec<Line>)> {
        let k = self.each.get(n)?;
        let (who, at) = (self.who, n as u8);
        let line = |text: &str, deed: Deed, off: Option<String>| {
            let line = Line::new(text, deed.order());
            match off {
                Some(why) => line.off(&why),
                None => line,
            }
        };
        let same = |on: bool| on.then(|| "It is worn now.".to_owned());
        let keep = self.unkept().or_else(|| same(k.exact));
        let keep = line("Save what is worn", Deed::Keep(who, at), keep);
        if k.outfit.is_none() {
            return Some((name(n), vec![keep.main()]));
        }
        let on = self.refuses(n).or_else(|| same(k.exact));
        let rows = vec![
            line("Put on", Deed::Dress(who, at), on).main(),
            keep,
            line("Clear", Deed::Forget(who, at), self.still.clone()).gap(),
        ];
        Some((name(n), rows))
    }

    /// What would change with this outfit, or nothing if it cannot go on.
    pub(super) fn trial(&self, g: &Gate, n: usize) -> Option<Trial> {
        let k = self.each.get(n)?;
        let o = k.outfit.as_ref()?;
        if k.exact || self.refuses(n).is_some() {
            return None;
        }
        let bag = g.campaign.bag_in(self.who, o)?;
        let fitting = Fitting::new(&g.campaign, self.who)?;
        let (old, new) = (Outfit::of(fitting.bag()), Outfit::of(&bag));
        let shown = |s: Slot| match new.at(s) {
            Some(x) => {
                let piece = bag.by_mark(x.mark).filter(|_| x.mark != 0);
                Shown::Thing(x.item.icon(), tone_of(piece.map(|p| p.quality)))
            }
            None => Shown::Nothing,
        };
        let places = Slot::ALL.into_iter().filter(|&s| old.at(s) != new.at(s));
        // The hands stay as they would be, so that the defenses are right.
        let mut numbers = fitting.with_bag(g, &bag, Slot::Body);
        level(g, self.who, &mut numbers);
        let arm = |s: Slot| Arm {
            numbers: fitting.with_bag(g, &bag, s),
            kind: harm(g, self.who, bag.clone(), s == Slot::Ranged),
        };
        let bow = new.at(Slot::Ranged).is_some();
        Some(Trial {
            what: What::Outfit(n),
            turn: g.items.turn,
            places: places.map(|s| (s, Some(shown(s)))).collect(),
            numbers,
            arms: [Some(arm(Slot::Main)), bow.then(|| arm(Slot::Ranged))],
        })
    }
}
fn name(n: usize) -> String {
    format!("Outfit {}", NUMERALS[n])
}

/// Where the three stand: their middles, how wide they are, and the line above
/// them if it has room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub at: [Point; OUTFITS],
    pub wide: f32,
    pub head: Option<Rect>,
}

pub fn show(p: &mut Paint<'_, '_>, mine: &State, row: &Stand, seen: Point) {
    let Some(m) = &mine.medals else { return };
    if let Some(r) = row.head.filter(|r| sees(seen, r[1], r[3])) {
        p.say(r, "Outfits", plain(16., LABEL).center());
    }
    for (n, k) in m.each.iter().enumerate() {
        let [x, y] = row.at[n];
        if !sees(seen, y - row.wide / 2., row.wide) {
            continue;
        }
        let off = m.refuses(n);
        let look = Medal {
            on: k.on,
            dim: k.outfit.is_none() || !k.lacks.is_empty(),
            off: off.as_deref(),
        };
        p.medal([x, y], row.wide, id(n), NUMERALS[n], look);
    }
}
