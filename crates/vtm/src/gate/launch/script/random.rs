//! Careless hands. A fixed seed repeats the same clicks, drags and keys.
use super::super::*;
use super::parse::Chord;
use super::run::{Op, chord_ops, click_ops, drag_ops};
use super::target::{Target, zones};
use crate::gate::ui::spot::{Id, Surface};
use crate::gate::ui::windows::parts;
use crate::gate::ui::{flow::Order, window::Win};

#[derive(Clone, Copy)]
pub(super) struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15 | 1)
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n.max(1)
    }
}
/// Buttons that end the run or replace the campaign prove nothing here.
pub(super) fn harmful(a: Action) -> bool {
    matches!(
        a,
        Action::Exit
            | Action::Title
            | Action::New
            | Action::Story
            | Action::Restart
            | Action::Load
            | Action::Continue
            | Action::ReadSlot(_)
            | Action::BrowsePlaytest
            | Action::Depart
            | Action::Bench(_)
            | Action::Open(Panel::Quit | Panel::ReturnToTitle)
    ) || matches!(
        a,
        Action::Ui(Order::Deed(
            parts::Deed::Menus(parts::menus::Deed::Load(_))
                | parts::Deed::Saves(parts::saves::Deed::Load(_) | parts::saves::Deed::Folder(_))
        ))
    )
}
/// Whether a press at this place would do such a thing. The yes of a question
/// counts, because it can belong to any of them.
pub(super) fn harms(g: &Gate, at: (i32, i32)) -> bool {
    if g.new_screen() {
        let hit = g.ui.hit(g.hud.pixel(at));
        let yes = hit.on == Surface::Ask && matches!(hit.id, Id::Answer(_));
        return yes && g.ui.windows.halted() || super::target::hit(g, at).is_some_and(harmful);
    }
    g.hud.hit(at).is_some_and(harmful)
}
/// What of the interface is still open or in the hand.
pub(super) fn left_open(g: &Gate) -> Option<String> {
    // The keys may leave for the title in peace. It is a place of its own.
    if g.panel != Panel::World && !(g.panel == Panel::Start && g.startup) {
        return Some(format!("the panel {:?}", g.panel));
    }
    if let Some(ask) = &g.ui.ask {
        return Some(format!("the question \"{}\"", ask.title));
    }
    if g.ui.menu.is_some() {
        return Some("a menu".into());
    }
    g.ui.windows.front().map(|w| format!("the window {w:?}"))
}
/// The rules of the new screen that hold after any input whatsoever, with no
/// button held.
pub(super) fn tidy(g: &Gate) -> Result<(), String> {
    if g.ui.carry.is_some() || g.ui.gesture.hold().is_some() {
        return Err("something still hangs on the pointer after the release".into());
    }
    let windows = &g.ui.windows;
    let open = || {
        windows
            .drawn()
            .iter()
            .map(|w| w.win)
            .filter(|w| windows.open(*w))
    };
    if open().filter(|w| w.large()).count() > 1 {
        return Err("two large windows are open".into());
    }
    let [w, h] = windows.area;
    for win in open().filter(|w| *w != Win::End) {
        let [x, y, a, b] = windows.place(win);
        if x < -0.5 || y < -0.5 || x + a > w + 0.5 || y + b > h + 0.5 {
            return Err(format!("{win:?} reaches out of the picture"));
        }
    }
    Ok(())
}
fn harmless_bind(b: &Bind) -> bool {
    !matches!(
        b,
        Bind::QuickLoad
            | Bind::Retry
            | Bind::Fullscreen
            | Bind::Borderless
            | Bind::LightLab
            // Return and space press the marked line of a menu, which may be Quit.
            | Bind::Proceed
    )
}
/// One careless move, written as the same steps a script line makes.
pub(super) fn next(g: &Gate, d: &mut Dice) -> Vec<Op> {
    let (w, h) = g.layout().size;
    let mut all: Vec<_> = zones(g).into_iter().map(|z| z.0).collect();
    if g.new_screen() {
        // Places that take a drop or only show a tooltip have no command.
        all.extend(g.ui.spots.iter().map(|s| g.hud.units(s.rect)));
    }
    let spot = |d: &mut Dice| match all.len() {
        n if n > 0 && d.below(100) < 65 => {
            let [x, y, w, h] = all[d.below(n)];
            (x + w / 2, y + h / 2)
        }
        _ => (d.below(w as usize) as i32, d.below(h as usize) as i32),
    };
    let at = |d: &mut Dice| {
        let (x, y) = spot(d);
        Target::At(x.clamp(0, w as i32 - 1), y.clamp(0, h as i32 - 1))
    };
    match d.below(100) {
        0..45 => click_ops(at(d), MouseButton::Left, 1, &[]),
        45..52 => click_ops(at(d), MouseButton::Left, 2, &[]),
        52..60 => click_ops(at(d), MouseButton::Right, 1, &[]),
        60..64 => click_ops(at(d), MouseButton::Left, 1, &[Dik::LSHIFT]),
        64..78 => drag_ops(at(d), at(d), 4, &[]),
        78..84 => vec![
            Op::Point(at(d)),
            Op::Frame,
            Op::Wheel(if d.below(2) == 0 { 1 } else { -1 }),
            Op::Frame,
        ],
        84..90 => chord_ops(
            &Chord {
                mods: vec![],
                key: Dik::ESCAPE,
            },
            0,
        ),
        _ => {
            let binds: Vec<_> = Bind::ALL.iter().filter(|b| harmless_bind(b)).collect();
            let mut code = g.keys.primary(*binds[d.below(binds.len())]);
            if code == u16::from(Dik::SPACE.0) && g.ui.windows.halted() {
                code = 0;
            }
            let mods = [(256, Dik::LSHIFT), (512, Dik::LCONTROL), (1024, Dik::LMENU)];
            let chord = Chord {
                mods: mods
                    .iter()
                    .filter(|m| code & m.0 != 0)
                    .map(|m| m.1)
                    .collect(),
                key: Dik(code as u8),
            };
            if code == 0 {
                vec![Op::Frame]
            } else {
                chord_ops(&chord, 0)
            }
        }
    }
}
/// How many pieces of equipment the company owns, here and on the ground.
pub(super) fn gear(g: &Gate) -> Vec<(Item, u32)> {
    let c = &g.campaign;
    Item::ALL
        .iter()
        .filter(|i| i.slot().is_some())
        .map(|&i| {
            let ground: u32 = g
                .sites
                .iter()
                .filter(|s| s.kind == SiteKind::Dropped && !s.used)
                .flat_map(|s| &s.loot)
                .filter(|l| l.0 == i)
                .map(|l| u32::from(l.1))
                .sum();
            let bags: u32 = std::iter::once(&c.bag)
                .chain(c.party.others.iter().map(|m| &m.bag))
                .map(|b| u32::from(b.count(i)))
                .sum();
            (i, ground + bags + u32::from(c.stash[i as usize]))
        })
        .collect()
}
