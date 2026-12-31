//! What the new interface lets the player hear. Whoever notices a touch or a
//! deed says so with `hear`, and once per frame `play_ui` plays what is left
//! after the rules, which stand here and nowhere else:
//!
//! - A sound starts in the frame of the touch or not at all.
//! - At most two in one frame, and never the same again within 60 ms.
//! - A deed speaks for the button that caused it.
//! - Nothing just after a start or a load, and nothing for what the game does
//!   by itself.
use super::{
    super::{Action, Gate, Item, transfer::Moved},
    Ui,
    carry::Load,
    flow::Game,
    gesture::{Hit, Kind, Motion, Ms, Touch},
    spot::{Id, Surface, Traits},
};
use crate::{hooks::EventLog, sound::SoundSystem};

mod files;
mod watch;
pub(in crate::gate) use files::Stuff;

#[cfg(test)]
mod tests;

/// Everything that can be heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Sound {
    // Touches. They give way to a deed in the same frame.
    Press,
    Release,
    Hover,
    /// A row or a thing in a list was marked.
    Row,
    /// A window was closed by key.
    Shut,
    // Deeds.
    Hero,
    /// A move or a power was taken in hand.
    InHand,
    No,
    /// Not enough money.
    Broke,
    /// Something was pulled on the locked bar.
    Locked,
    /// The lock of the bar went on or off.
    Bolt,
    EndTurn,
    YourTurn,
    /// The level of these sounds was moved.
    Level,
    // Windows.
    Bag,
    Book,
    Scroll,
    Coins,
    Chest,
    // Things.
    /// Several at once, or a pile.
    Many,
    /// Bought or sold.
    Trade,
    /// A trait went up.
    Rank,
    /// A new power.
    Learned,
    Drink,
    Pick(Stuff),
    Put(Stuff),
    Wear(Stuff),
    Off(Stuff),
}
impl Sound {
    /// All that do not depend on a thing.
    const PLAIN: [Self; 24] = [
        Self::Press,
        Self::Release,
        Self::Hover,
        Self::Row,
        Self::Shut,
        Self::Hero,
        Self::InHand,
        Self::No,
        Self::Broke,
        Self::Locked,
        Self::Bolt,
        Self::EndTurn,
        Self::YourTurn,
        Self::Level,
        Self::Bag,
        Self::Book,
        Self::Scroll,
        Self::Coins,
        Self::Chest,
        Self::Many,
        Self::Trade,
        Self::Rank,
        Self::Learned,
        Self::Drink,
    ];
    fn touch(self) -> bool {
        use Sound::{Hover, Press, Release, Row, Shut};
        matches!(self, Press | Release | Hover | Row | Shut)
    }
    /// So long the same sound does not come again. A level that is dragged
    /// ticks slower.
    fn apart(self) -> Ms {
        if self == Self::Level { 120 } else { 60 }
    }
}

/// Two in one frame are the most.
pub(in crate::gate) type Due = [Option<Sound>; 2];
/// So long nothing is heard after a start or a load.
const CALM: Ms = 800;
/// The shortest and the longest time between two controls the pointer reaches,
/// and the rest after which it starts with the shortest again.
const HOVER: [Ms; 3] = [70, 280, 400];

#[derive(Debug)]
pub(in crate::gate) struct Sounds {
    waiting: [Option<Sound>; 6],
    /// The last ones and when they started, a ring.
    played: [(Option<Sound>, Ms); 8],
    next: usize,
    /// When it may start to speak. None before the first frame.
    from: Option<Ms>,
    /// When the pointer last reached a control, when that was last heard, and
    /// how long it stays quiet afterwards.
    hover: [Ms; 3],
    /// What moved since the last frame: a key, a button of the mouse.
    key: bool,
    mouse: bool,
    /// The things about to be let go were lifted by the pointer.
    held: bool,
    seen: watch::Seen,
    /// Everything that was played, for the tests.
    #[cfg(test)]
    pub log: Vec<Sound>,
}
impl Default for Sounds {
    fn default() -> Self {
        Self {
            waiting: [None; 6],
            played: [(None, 0); 8],
            next: 0,
            from: None,
            hover: [0, 0, HOVER[0]],
            key: false,
            mouse: false,
            held: false,
            seen: watch::Seen::default(),
            #[cfg(test)]
            log: Vec::new(),
        }
    }
}
/// Whether money was missing. It has two names in this game.
pub fn broke(why: &str) -> bool {
    matches!(
        why,
        "Not enough money." | "Not enough silver." | "Not enough cash."
    )
}
impl Sounds {
    /// Asks for a sound in this frame. Twice the same is once.
    pub fn hear(&mut self, sound: Sound) {
        if self.waiting.contains(&Some(sound)) {
            return;
        }
        // Full: nobody would hear a seventh.
        if let Some(free) = self.waiting.iter_mut().find(|w| w.is_none()) {
            *free = Some(sound);
        }
    }
    /// Takes over what was asked for while this one was lent.
    pub fn join(&mut self, other: &Self) {
        other.waiting.iter().flatten().for_each(|&s| self.hear(s));
    }
    /// Whether a key went down in this frame.
    pub fn key(&mut self, down: bool) {
        self.key |= down;
    }
    /// Whether a button of the mouse went down or up in this frame.
    pub fn mouse(&mut self, what: Motion) {
        self.mouse |= matches!(what, Motion::Down(_) | Motion::Up(_));
    }

    // --- what the hand does ---------------------------------------------------
    /// The left button went down on something. A disabled one stays silent
    /// until the click is refused.
    pub fn pressed(&mut self, id: Id, act: Option<Action>, traits: Traits, off: bool) {
        self.held = false;
        if !off && control(id, act, traits) {
            self.hear(Sound::Press);
        }
    }
    /// A click that acts. `full`: there is a thing in the cell.
    pub fn clicked(&mut self, t: Touch, act: Option<Action>, hit: &Hit) {
        let first = t.kind == Kind::Click(1);
        match t.id {
            Id::Cell(..) | Id::Worn(..) if first && hit.key.is_some() => self.hear(Sound::Row),
            Id::Row(..) if first => self.hear(Sound::Row),
            id if hit.on != Surface::World && control(id, act, hit.traits) => {
                self.hear(Sound::Release);
            }
            _ => {}
        }
    }
    /// The moving pointer reached something with nothing in the hand.
    pub fn reached(&mut self, id: Id, act: Option<Action>, traits: Traits, now: Ms) {
        if !control(id, act, traits) {
            return;
        }
        let [least, most, rest] = HOVER;
        let [tried, heard, gap] = &mut self.hover;
        if now.saturating_sub(*tried) > rest {
            *gap = least;
        }
        *tried = now;
        if now.saturating_sub(*heard) >= *gap {
            *heard = now;
            *gap = (*gap * 2).min(most);
            self.hear(Sound::Hover);
        }
    }
    /// Things or something else were taken in the hand.
    pub fn lifted(&mut self, load: Load, thing: Option<Item>) {
        if !matches!(load, Load::Items(_)) {
            return;
        }
        self.held = true;
        match thing {
            Some(i) => self.hear(Sound::Pick(Stuff::of(i))),
            None => self.hear(Sound::Many),
        }
    }
    /// Something other than a thing found its place. Things speak when they
    /// have really gone.
    pub fn landed(&mut self, load: Load) {
        if matches!(
            load,
            Load::Bar(_) | Load::Card(_) | Load::Power(_) | Load::Face(_)
        ) {
            self.hear(Sound::Release);
        }
    }
    /// Things went from one place to another. `loose`: out of a chest or off
    /// the ground.
    pub fn moved(&mut self, moved: &Result<Moved, String>, loose: bool) {
        let held = std::mem::take(&mut self.held);
        let Ok(moved) = moved else { return };
        let mut kinds = moved.done.iter().map(|l| Stuff::of(l.item));
        let Some(first) = kinds.next() else { return };
        self.hear(match kinds.all(|k| k == first) {
            false => Sound::Many,
            true if loose && !held => Sound::Pick(first),
            true => Sound::Put(first),
        });
    }
    /// A thing was put on or taken off.
    pub fn dressed(&mut self, thing: Option<Item>, on: bool) {
        if let Some(kind) = thing.map(Stuff::of) {
            self.hear(if on {
                Sound::Wear(kind)
            } else {
                Sound::Off(kind)
            });
        }
    }
    /// A thing was used up or, being gear, changed hands. A torch has its own
    /// sound in the world.
    pub fn used(&mut self, i: Item, worn: bool) {
        if Stuff::of(i) == Stuff::Bottle {
            self.hear(Sound::Drink);
        } else if i.slot().is_some() && i != Item::Torch {
            self.dressed(Some(i), worn);
        }
    }
    /// A trait went up. `first`: it was a power nobody had yet.
    pub fn trained(&mut self, first: bool) {
        self.hear(if first { Sound::Learned } else { Sound::Rank });
    }
    /// Something was asked for that does not work.
    pub fn refused(&mut self, why: &str) {
        self.hear(match why {
            _ if broke(why) => Sound::Broke,
            super::hotbar::LOCKED => Sound::Locked,
            _ => Sound::No,
        });
    }

    // --- once per frame -------------------------------------------------------
    /// What is heard now. Whatever is not, is gone.
    fn due(&mut self, now: Ms) -> Due {
        let waiting = std::mem::take(&mut self.waiting);
        (self.key, self.mouse) = (false, false);
        let mut due = [None; 2];
        if self.from.is_none_or(|from| now < from) {
            return due;
        }
        let deed = waiting.iter().flatten().any(|s| !s.touch());
        let mut free = due.iter_mut();
        for &s in waiting.iter().flatten() {
            let again = |p: &(Option<Sound>, Ms)| p.0 == Some(s) && now < p.1 + s.apart();
            if deed && s.touch() || self.played.iter().any(again) {
                continue;
            }
            let Some(place) = free.next() else { break };
            *place = Some(s);
            self.played[self.next] = (Some(s), now);
            self.next = (self.next + 1) % self.played.len();
        }
        #[cfg(test)]
        self.log.extend(due.into_iter().flatten());
        due
    }
}

/// Whether something is pressed like a button. Grounds that only swallow the
/// pointer, places without a thing and everything that is dragged are not.
fn control(id: Id, act: Option<Action>, traits: Traits) -> bool {
    use super::view::{bar, choice, line, turns};
    match id {
        Id::Button(_) => ![
            bar::PLATE,
            bar::GROUND,
            choice::GROUND,
            line::ID,
            turns::PLATE,
        ]
        .contains(&id),
        Id::Page(..) | Id::Close(_) | Id::Menu(..) | Id::Answer(_) => true,
        // An empty place of the bar cannot be lifted.
        Id::Bar(_) => traits.has(Traits::LIFT),
        // Somebody or something in the world.
        Id::Act(Action::Target(_) | Action::Focus(_) | Action::Site(_)) => false,
        Id::Act(a) => {
            let moved = [Traits::LIFT, Traits::SLIDE, Traits::MENU];
            act.unwrap_or(a) != Action::Block && !moved.into_iter().any(|t| traits.has(t))
        }
        _ => false,
    }
}

/// The touches as the kit sees them. A figure in the world and its signs are no
/// buttons, whatever a press on them does.
impl Ui {
    pub(super) fn hear_press(&mut self, id: Id) {
        if let Some(s) = self.spot(id).filter(|s| s.on != Surface::World) {
            let (act, traits, off) = (s.act, s.traits, s.off.is_some());
            self.sounds.pressed(id, act, traits, off);
        }
    }
    pub(super) fn hear_lift(&mut self, load: Load, game: &dyn Game) {
        let thing = match (load, &self.picked.keys[..]) {
            (Load::Items(grid), &[key]) => game.item(grid, key),
            _ => None,
        };
        self.sounds.lifted(load, thing);
    }
    /// What lights up has changed. Only a pointer that was moved by hand and
    /// carries nothing is heard.
    pub(super) fn hear_reach(&mut self, moved: bool, now: Ms) {
        let free = self.led.is_none() && self.gesture.hold().is_none() && self.carry.is_none();
        let spot = self
            .hot
            .filter(|_| moved && free)
            .and_then(|h| self.spot(h.0));
        if let Some(s) = spot.filter(|s| s.off.is_none() && s.on != Surface::World) {
            let (id, act, traits) = (s.id, s.act, s.traits);
            self.sounds.reached(id, act, traits, now);
        }
    }
}

impl Gate {
    /// Asks for the sound that goes with the refusal in the word line.
    pub(in crate::gate) fn hear_no(&mut self) {
        self.ui.sounds.refused(&self.note);
        self.answer_no();
    }
    /// Asks for a sound of the interface in this frame.
    pub(in crate::gate) fn hear(&mut self, sound: Sound) {
        self.ui.sounds.hear(sound);
    }
    /// Loads every file with the level, so that no frame has to.
    pub(in crate::gate) fn load_ui_sounds(system: &mut SoundSystem) {
        for sound in Sound::all() {
            system.has_sound(sound.play().file);
        }
    }
    /// The one place that plays them, once per frame after everything else.
    pub(in crate::gate) fn play_ui(
        &mut self,
        system: &mut SoundSystem,
        events: &mut EventLog,
        t: u64,
    ) {
        let audio = self.settings.audio;
        let silent = audio.muted || audio.values[0] == 0 || audio.interface == 0;
        for sound in self.ui_due().into_iter().flatten().filter(|_| !silent) {
            let p = sound.play();
            system.interface_sound(events, t, p.file, p.loud, p.skip);
        }
    }
    /// What the rules leave of this frame.
    pub(in crate::gate) fn ui_due(&mut self) -> Due {
        self.watch_sounds();
        self.ui.sounds.due(self.ui.wire.now)
    }
}
