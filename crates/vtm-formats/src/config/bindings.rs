//! The player's key bindings (`[keyBindings]` of `masquerade.ini`, an engine extension): up to two inputs for each
//! [`Action`]. The defaults are the original's fixed keys. Escape, Enter and Delete stay with the menus.

use vtm_platform::cfg::Document;
use vtm_platform::input::dik::Dik;
use vtm_platform::input::{Input, MouseButton, Trigger};

/// Section name.
pub const KEY_BINDINGS: &[u8] = b"keyBindings";

/// Inputs per action.
pub const SLOTS: usize = 2;

/// The stored text of an empty slot.
const UNBOUND: &str = "NONE";

/// The inputs of one action.
pub type Slots = [Option<Trigger>; SLOTS];

/// The groups of the key bindings page, in page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Party,
    Quick,
    Screens,
    Camera,
    Clicks,
    Graphics,
    Storyteller,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Party,
        Group::Quick,
        Group::Screens,
        Group::Camera,
        Group::Clicks,
        Group::Graphics,
        Group::Storyteller,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Group::Party => "Party",
            Group::Quick => "Quick items and disciplines",
            Group::Screens => "Screens",
            Group::Camera => "Camera",
            Group::Clicks => "Mouse orders",
            Group::Graphics => "Graphics",
            Group::Storyteller => "Storyteller (multiplayer)",
        }
    }

    pub fn actions(self) -> impl Iterator<Item = Action> {
        Action::ALL.into_iter().filter(move |a| a.group() == self)
    }
}

/// Where a key press is read. The storyteller's own keys win over the ordinary ones in storyteller mode only, so the
/// two sets may share inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Play,
    Storyteller,
}

macro_rules! actions {
    ($($name:ident, $group:ident, $label:literal, [$($key:expr),*];)*) => {
        /// Something the player can bind an input to. The variant names are the keys of `[keyBindings]`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Action { $($name,)* }

        impl Action {
            pub const ALL: [Action; [$(Action::$name),*].len()] = [$(Action::$name),*];

            /// The key in `masquerade.ini`.
            pub const fn key(self) -> &'static str {
                match self { $(Action::$name => stringify!($name),)* }
            }

            pub const fn group(self) -> Group {
                match self { $(Action::$name => Group::$group,)* }
            }

            /// The name on the key bindings page.
            pub const fn label(self) -> &'static str {
                match self { $(Action::$name => $label,)* }
            }

            pub fn defaults(self) -> Slots {
                let keys: &[Trigger] = match self { $(Action::$name => &[$($key),*],)* };
                std::array::from_fn(|i| keys.get(i).copied())
            }
        }
    };
}

const fn k(d: Dik) -> Trigger {
    Trigger::Key(d)
}

const fn m(b: MouseButton) -> Trigger {
    Trigger::Mouse(b)
}

actions! {
    NextMember, Party, "Next party member", [k(Dik::TAB)];
    Member1, Party, "First party member", [k(Dik::F6)];
    Member2, Party, "Second party member", [k(Dik::F7)];
    Follow, Party, "Follow on / off", [k(Dik::G)];
    Regroup, Party, "Regroup", [k(Dik::R)];
    StanceOffensive, Party, "Offensive stance", [k(Dik::A)];
    StanceNeutral, Party, "Neutral stance", [k(Dik::N)];
    StanceDefensive, Party, "Defensive stance", [k(Dik::E)];

    QuickItem1, Quick, "Quick item 1", [k(Dik::F1)];
    QuickItem2, Quick, "Quick item 2", [k(Dik::F2)];
    QuickItem3, Quick, "Quick item 3", [k(Dik::F3)];
    QuickItem4, Quick, "Quick item 4", [k(Dik::F4)];
    QuickItem5, Quick, "Quick item 5", [k(Dik::F5)];
    Discipline1, Quick, "Discipline 1", [k(Dik::KEY1)];
    Discipline2, Quick, "Discipline 2", [k(Dik::KEY2)];
    Discipline3, Quick, "Discipline 3", [k(Dik::KEY3)];
    Discipline4, Quick, "Discipline 4", [k(Dik::KEY4)];
    Discipline5, Quick, "Discipline 5", [k(Dik::KEY5)];
    Discipline6, Quick, "Discipline 6", [k(Dik::KEY6)];

    Inventory, Screens, "Inventory", [k(Dik::I)];
    Character, Screens, "Character", [k(Dik::C)];
    Disciplines, Screens, "Disciplines", [k(Dik::D)];
    Quests, Screens, "Quests", [k(Dik::Q)];
    Map, Screens, "City map", [k(Dik::M)];
    Console, Screens, "Console", [k(Dik::GRAVE)];

    TurnLeft, Camera, "Turn left", [k(Dik::NUMPAD4)];
    TurnRight, Camera, "Turn right", [k(Dik::NUMPAD6)];
    TiltUp, Camera, "Tilt up", [k(Dik::NUMPAD2)];
    TiltDown, Camera, "Tilt down", [k(Dik::NUMPAD8)];
    ZoomIn, Camera, "Zoom in", [k(Dik::EQUALS), k(Dik::ADD)];
    ZoomOut, Camera, "Zoom out", [k(Dik::MINUS), k(Dik::SUBTRACT)];
    MouseLook, Camera, "Mouse look (hold)", [k(Dik::X), k(Dik::NUMPAD5)];
    MouseLookButton, Camera, "Mouse look, extra (hold)", [m(MouseButton::X2)];
    HeadLook, Camera, "Head look (hold)", [k(Dik::Z), m(MouseButton::X1)];

    AltClick, Clicks, "Run / second attack here", [m(MouseButton::Middle)];
    RunModifier, Clicks, "Run / second attack (hold)", [k(Dik::LSHIFT), k(Dik::RSHIFT)];
    PartyStopModifier, Clicks, "Move alone (hold)", [k(Dik::LCONTROL), k(Dik::RCONTROL)];
    GroundModifier, Clicks, "Attack the ground (hold)", [k(Dik::LMENU), k(Dik::RMENU)];
    Stop, Clicks, "Stop / stand still / skip line", [k(Dik::SPACE)];

    RayTracing, Graphics, "Ray tracing on / off", [k(Dik::F9)];
    Enhancements, Graphics, "Enhancements on / off", [k(Dik::F10)];
    Dlss, Graphics, "DLSS on / off", [k(Dik::F11)];
    FrameRate, Graphics, "Frame rate on / off", [k(Dik::F12)];

    StMode, Storyteller, "Storyteller mode", [k(Dik::BACKSLASH)];
    StPossess, Storyteller, "Possess", [k(Dik::P)];
    StNextPlayer, Storyteller, "Next player", [k(Dik::TAB)];
    StOwnPlayer, Storyteller, "Own player", [k(Dik::PERIOD)];
    StActors, Storyteller, "Actors", [k(Dik::A)];
    StObjects, Storyteller, "Objects", [k(Dik::O)];
    StControls, Storyteller, "Controls", [k(Dik::V)];
    StLocations, Storyteller, "Locations", [k(Dik::L)];
    StScenes, Storyteller, "Scenes", [k(Dik::S)];
}

impl Action {
    /// Whether the action is read in `c`. The party, quick and screen keys act in storyteller mode too, but only
    /// when no storyteller key takes the press, so they belong to [`Context::Play`] alone.
    fn acts_in(self, c: Context) -> bool {
        match self.group() {
            Group::Party | Group::Quick => c == Context::Play,
            Group::Screens => c == Context::Play || self == Action::Console,
            Group::Storyteller => c == Context::Storyteller || self == Action::StMode,
            Group::Camera | Group::Clicks | Group::Graphics => true,
        }
    }

    /// Whether one input cannot serve both actions.
    fn clashes(self, other: Action) -> bool {
        [Context::Play, Context::Storyteller]
            .into_iter()
            .any(|c| self.acts_in(c) && other.acts_in(c))
    }
}

/// Whether the player may bind an input: the primary buttons belong to the pointer, and Escape, Enter and Delete to
/// the menus.
pub fn bindable(t: Trigger) -> bool {
    !matches!(
        t,
        Trigger::Mouse(MouseButton::Left | MouseButton::Right)
            | Trigger::Key(Dik::ESCAPE | Dik::RETURN | Dik::NUMPADENTER | Dik::DELETE)
    ) && t.name().is_some()
}

/// The inputs of every action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings([Slots; Action::ALL.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Bindings(Action::ALL.map(Action::defaults))
    }
}

impl Bindings {
    pub fn slots(&self, a: Action) -> Slots {
        self.0[a as usize]
    }

    /// The action an input triggers in a context.
    pub fn action(&self, t: Trigger, c: Context) -> Option<Action> {
        Action::ALL
            .into_iter()
            .find(|a| a.acts_in(c) && self.slots(*a).contains(&Some(t)))
    }

    /// Whether an input of the action is held.
    pub fn down(&self, input: &Input, a: Action) -> bool {
        self.held(input, a) > 0
    }

    /// How many inputs of the action are held.
    pub fn held(&self, input: &Input, a: Action) -> u8 {
        self.slots(a)
            .into_iter()
            .flatten()
            .map(|t| u8::from(input.trigger_down(t)))
            .sum()
    }

    /// Whether an input of the action went down in this frame (the events stay in their buffers).
    pub fn pressed(&self, input: &Input, a: Action) -> bool {
        self.slots(a)
            .into_iter()
            .flatten()
            .any(|t| input.presses().any(|p| p == t))
    }

    /// Binds a slot. `Err` names the action that already uses the input, and nothing changes.
    pub fn bind(&mut self, a: Action, slot: usize, t: Trigger) -> Result<(), Action> {
        let user = Action::ALL.into_iter().find(|&o| {
            o.clashes(a)
                && self
                    .slots(o)
                    .into_iter()
                    .enumerate()
                    .any(|(i, s)| s == Some(t) && (o, i) != (a, slot))
        });
        match user {
            Some(o) => Err(o),
            None => {
                self.0[a as usize][slot] = Some(t);
                Ok(())
            }
        }
    }

    pub fn clear(&mut self, a: Action, slot: usize) {
        self.0[a as usize][slot] = None;
    }

    /// Reads `[keyBindings]`. An action without a readable entry has its defaults. Of two entries of a hand-edited
    /// file that clash the first in the order of [`Action::ALL`] keeps the input, and a stored entry wins over a default.
    pub fn read(doc: &Document) -> Bindings {
        let stored = Action::ALL.map(|a| parse(&stored_text(doc, a)));
        let mut out = Bindings([[None; SLOTS]; Action::ALL.len()]);
        for from_file in [true, false] {
            for (a, s) in Action::ALL.into_iter().zip(stored) {
                if s.is_some() != from_file {
                    continue;
                }
                for (i, t) in s.unwrap_or_else(|| a.defaults()).into_iter().enumerate() {
                    if let Some(t) = t.filter(|t| bindable(*t))
                        && let Err(user) = out.bind(a, i, t)
                    {
                        log::warn!("[keyBindings] {}: input used by {}", a.key(), user.key());
                    }
                }
            }
        }
        out
    }

    /// The entries to store: the actions that differ from their defaults or that the file already names, so a
    /// profile with untouched keys stays as the original wrote it.
    pub fn entries(&self, doc: &Document) -> Vec<(&'static str, String)> {
        Action::ALL
            .into_iter()
            .filter(|a| self.slots(*a) != a.defaults() || !stored_text(doc, *a).is_empty())
            .map(|a| {
                let names = self
                    .slots(a)
                    .map(|t| t.and_then(Trigger::name).unwrap_or(UNBOUND));
                (a.key(), names.join(","))
            })
            .collect()
    }
}

fn stored_text(doc: &Document, a: Action) -> Vec<u8> {
    let mut buf = [0; 256];
    let n = doc.get_string(KEY_BINDINGS, a.key().as_bytes(), None, &mut buf);
    buf[..n].to_vec()
}

/// The slots of a stored value (`G,MOUSE3`), `None` when it is empty or names an unknown input.
fn parse(text: &[u8]) -> Option<Slots> {
    let text = std::str::from_utf8(text).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let mut out = [None; SLOTS];
    let mut names = text.split(',');
    for slot in &mut out {
        match names.next().map(|n| n.trim().to_ascii_uppercase()) {
            None => {}
            Some(n) if n == UNBOUND => {}
            Some(n) => *slot = Some(Trigger::from_name(&n)?),
        }
    }
    names.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(b: &Bindings, doc: &mut Document) {
        for (key, v) in b.entries(doc) {
            doc.put_string(KEY_BINDINGS, key.as_bytes(), v.as_bytes());
        }
    }

    #[test]
    fn defaults_do_not_clash_and_leave_the_file_alone() {
        let mut b = Bindings([[None; SLOTS]; Action::ALL.len()]);
        for a in Action::ALL {
            for (i, t) in a.defaults().into_iter().enumerate() {
                if let Some(t) = t {
                    assert!(bindable(t), "{a:?}");
                    assert_eq!(b.bind(a, i, t), Ok(()), "{a:?}");
                }
            }
        }
        assert_eq!(b, Bindings::default());
        let doc = Document::default();
        assert_eq!(Bindings::read(&doc), b);
        assert!(b.entries(&doc).is_empty());
    }

    #[test]
    fn a_used_input_is_refused() {
        let mut b = Bindings::default();
        let before = b;
        assert_eq!(b.bind(Action::Map, 0, k(Dik::G)), Err(Action::Follow));
        // The same action's other slot counts as used too; its own slot does not.
        assert_eq!(
            b.bind(Action::RunModifier, 0, k(Dik::RSHIFT)),
            Err(Action::RunModifier)
        );
        assert_eq!(b.bind(Action::Map, 0, k(Dik::M)), Ok(()));
        assert_eq!(b, before);
        b.clear(Action::Follow, 0);
        assert_eq!(b.bind(Action::Map, 0, k(Dik::G)), Ok(()));
        assert_eq!(b.action(k(Dik::G), Context::Play), Some(Action::Map));
        assert_eq!(b.action(k(Dik::M), Context::Play), None);
    }

    #[test]
    fn storyteller_keys_share_only_with_party_and_screen_keys() {
        let mut b = Bindings::default();
        assert_eq!(
            b.action(k(Dik::A), Context::Storyteller),
            Some(Action::StActors)
        );
        assert_eq!(
            b.action(k(Dik::A), Context::Play),
            Some(Action::StanceOffensive)
        );
        assert_eq!(b.bind(Action::StScenes, 0, k(Dik::I)), Ok(()));
        assert_eq!(
            b.bind(Action::StScenes, 0, k(Dik::X)),
            Err(Action::MouseLook)
        );
        assert_eq!(
            b.bind(Action::Follow, 0, k(Dik::BACKSLASH)),
            Err(Action::StMode)
        );
    }

    #[test]
    fn the_file_keeps_changes_and_resets() {
        let mut doc = Document::default();
        let mut b = Bindings::default();
        b.bind(Action::Follow, 1, m(MouseButton::Middle))
            .expect_err("used by the alternate click");
        b.clear(Action::AltClick, 0);
        b.bind(Action::Follow, 1, m(MouseButton::Middle)).unwrap();
        stored(&b, &mut doc);
        assert_eq!(b.entries(&doc).len(), 2);
        assert_eq!(Bindings::read(&doc), b);
        // Back to the defaults: the stored entries are overwritten, not left behind.
        stored(&Bindings::default(), &mut doc);
        assert_eq!(Bindings::read(&doc), Bindings::default());
    }

    #[test]
    fn a_damaged_file_stays_playable() {
        let mut doc = Document::default();
        for (key, v) in [
            ("Follow", "WHAT"),
            ("Map", "I"),
            ("Quests", "I,ESCAPE"),
            ("Regroup", "t"),
        ] {
            doc.put_string(KEY_BINDINGS, key.as_bytes(), v.as_bytes());
        }
        let b = Bindings::read(&doc);
        assert_eq!(b.slots(Action::Follow), Action::Follow.defaults());
        assert_eq!(b.slots(Action::Map), [None, None]);
        assert_eq!(b.slots(Action::Quests), [Some(k(Dik::I)), None]);
        assert_eq!(b.slots(Action::Inventory), [None, None]);
        assert_eq!(b.slots(Action::Regroup), [Some(k(Dik::T)), None]);
    }
}
