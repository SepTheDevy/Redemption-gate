//! What the page of the controls can do: search, take a key that is in use,
//! find commands that lost theirs, go back to a set, and undo each of these.
//! Esc closes and opens the menu on every set and can get no other job.
use super::{super::ui::settings::words, *};

/// One command as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Line {
    pub bind: Bind,
    pub section: &'static str,
    pub name: String,
    /// The two keys, empty where there is none.
    pub keys: [String; 2],
    /// The two keys of the set.
    pub start: [String; 2],
    pub changed: bool,
}
/// What the mouse does: section, gesture and effect.
pub(in crate::gate) type Gesture = (&'static str, &'static str, String);
/// A key the player wants for a command while another one has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Clash {
    pub bind: Bind,
    pub owner: Bind,
    col: usize,
    key: u16,
}
impl Clash {
    /// The pressed key, as it is printed.
    pub(in crate::gate) fn key_name(&self) -> String {
        label(self.key)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Settle {
    /// The other command gets the key this one had.
    Swap,
    /// The other command goes without.
    Take,
}
/// What became of a pressed key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Press {
    /// Esc: everything stays.
    Cancelled,
    Cleared,
    Given,
    /// Windows needs this key.
    Reserved,
    Clash(Clash),
}
/// A command the set has a key for and the player has none.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Gap {
    pub bind: Bind,
    pub name: String,
    /// A free key for it: its own, or the nearest combination.
    pub offer: String,
    key: u16,
}
/// The keys before the last change on the page.
pub(in crate::gate) struct Kept {
    profile: Profile,
    bindings: Vec<[u16; 2]>,
    /// The slots of the bar after that change.
    hotbar: [Option<Plan>; 12],
}

/// Keys the system takes for itself.
pub(super) fn reserved(k: Dik, key: u16) -> bool {
    let window = [Dik::F4, Dik::TAB, Dik::SPACE].map(|k| ALT + u16::from(k.0));
    matches!(k, Dik::LWIN | Dik::RWIN) || window.contains(&key)
}
fn modifier(k: Dik) -> bool {
    matches!(
        k,
        Dik::LCONTROL | Dik::RCONTROL | Dik::LMENU | Dik::RMENU | Dik::LSHIFT | Dik::RSHIFT
    )
}

impl Set {
    /// One sentence for the button.
    pub fn hint(self) -> &'static str {
        match self {
            Self::New => "The keys of the new interface.",
            Self::Classic => "The old keys, as they were before the new interface.",
            Self::Mines => "The keys of the first Silver Mines release.",
        }
    }
}
/// What the page calls a command in few plain words, where the table of keys
/// has the longer name of the old one.
pub(super) fn plain(b: Bind) -> Option<&'static str> {
    use Bind::*;
    Some(match b {
        Camera => "Tactical view",
        Labels => "Hold: show names",
        Cones => "Hold: guard sight",
        Prepare => "Hold: only attack",
        Sneak => "Sneak",
        Throw => "Throw a weapon",
        Swap => "Change weapon",
        Dual => "Off-hand dagger",
        Sheathe => "Draw or sheathe",
        End => "End turn, take all",
        Step => "Explore in turns",
        Party => "Free camera",
        Resolve => "Willpower",
        Examine => "Examine",
        Focus => "Active character",
        Person1 => "First character",
        Person2 => "Second character",
        Person3 => "Third character",
        Person4 => "Fourth character",
        Belt1 => "First belt item",
        Belt2 => "Second belt item",
        Belt3 => "Third belt item",
        HideUi => "Hide the interface",
        Undo => "Undo bar change",
        Route => "Follow the goal",
        Recent => "Recent rolls",
        Proceed => "Confirm or strike",
        Pain => "Ignore wounds",
        Fullscreen => "Fullscreen",
        Borderless => "Borderless",
        AddRow => "Add a bar row",
        LessRow => "Remove a bar row",
        Lock => "Lock the bar",
        CycleBar => "Next bar tab",
        Bigger => "Larger interface",
        Smaller => "Smaller interface",
        _ => return None,
    })
}
/// What else a player may call it when he searches the page.
fn also(b: Bind) -> &'static str {
    use Bind::*;
    match b {
        Inventory => "inventory equipment items",
        Camp => "stash chest camp",
        Sheet => "stats attributes",
        Skills => "attacks abilities",
        Powers => "spells spellbook disciplines magic",
        Resolve => "inspiration",
        Journal => "quests",
        History => "combat log",
        Labels => "highlight items loot tooltips",
        Cones => "vision stealth",
        Sneak => "stealth crouch",
        Swap => "bow ranged melee switch",
        End => "skip pass",
        Step => "turn-based mode",
        Party => "group ungroup split follow free camera",
        Formation => "march group line wedge follow formation",
        WalkKeys | Forward | Backward | Left | Right => "walk wasd movement camera pan",
        TiltUp | TiltDown => "camera pitch angle",
        Interact => "use open talk",
        Previous | Next => "enemy target",
        QuickSave => "save game",
        QuickLoad => "load game",
        HideUi => "hud screenshot",
        Help => "tutorial hints",
        _ => "",
    }
}
/// What the mouse does on the new screen, for its page of the keys. The long
/// list in `gestures.rs` belongs to the old windows.
pub(super) const MOUSE: &[(&str, &str, &str)] = &[
    (
        "World",
        "Click the ground",
        "Walk there. Hold to keep walking.",
    ),
    ("World", "Click a person or chest", "Talk or open."),
    ("World", "Click a foe", "Strike with the weapon in hand."),
    ("World", "Right-click a foe", "See all attacks and chances."),
    ("World", "Right-click", "Put a chosen move away."),
    ("World", "Shift + click", "Only walk, never strike."),
    ("World", "Ctrl + click", "Only strike, never walk."),
    ("World", "Alt + right-click", "Mark a place for the party."),
    ("Camera", "Scroll wheel", "Zoom in or out."),
    ("Camera", "Drag the middle button", "Turn or tilt the view."),
    (
        "Party",
        "Ctrl + drag on ground",
        "Select who walks together.",
    ),
    (
        "Party",
        "Right-click a portrait",
        "Choose a formation or give orders.",
    ),
    ("Party", "Click a portrait", "Lead with that character."),
    (
        "Party",
        "Double-click a portrait",
        "Look at that character.",
    ),
    ("Items", "Double-click an item", "Equip, use or take it."),
    (
        "Items",
        "Right-click an item",
        "See all you can do with it.",
    ),
    ("Items", "Shift + drag", "Take part of a stack."),
    (
        "Bar",
        "Drag to the bar",
        "Put an item, move or power there.",
    ),
];
impl Keys {
    pub fn set(&self) -> Set {
        self.profile.set
    }
    fn line(&self, bind: Bind) -> Line {
        let now = self.bindings[bind as usize];
        let start = self.profile.set.pair(bind).map(code);
        let start = [start[0], if start[1] == start[0] { 0 } else { start[1] }];
        Line {
            bind,
            section: bind.info().0,
            name: self.description(bind),
            keys: now.map(label),
            start: start.map(label),
            changed: now != start,
        }
    }
    /// The commands that have all the words in their section, name or keys. A
    /// key typed as a whole comes alone, so that `I` finds the inventory.
    pub fn book(&self, query: &str) -> Vec<Line> {
        let all = Bind::ALL.iter().filter(|b| !WAITING.contains(b));
        let mut lines: Vec<_> = all.map(|&b| self.line(b)).collect();
        let typed = query.trim();
        let exact = |l: &Line| l.keys.iter().any(|k| k.eq_ignore_ascii_case(typed));
        if !typed.is_empty() && lines.iter().any(exact) {
            lines.retain(exact);
            return lines;
        }
        let words = words(query);
        lines.retain(|l| {
            let [a, b] = &l.keys;
            // The names of before are found as well.
            let old = l.bind.info().1;
            let more = format!("{old} {}", also(l.bind));
            let text = format!("{} {} {a} {b} {more}", l.section, l.name).to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        });
        lines
    }
    /// The same search in the list of mouse gestures.
    pub fn mouse_book(&self, query: &str) -> Vec<Gesture> {
        let words = words(query);
        let all = MOUSE.iter().map(|&(a, b, c)| (a, b, c.to_owned()));
        all.filter(|(a, b, c)| {
            let text = format!("{a} {b} {c}").to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect()
    }
    fn owner(&self, key: u16) -> Option<Bind> {
        let place = |v: &[u16; 2]| key != 0 && v.contains(&key);
        self.bindings.iter().position(place).map(|n| Bind::ALL[n])
    }
    /// The commands that lost their keys, each with a free one.
    pub fn gaps(&self) -> Vec<Gap> {
        let lost = |b: &Bind| {
            self.bindings[*b as usize] == [0; 2]
                && !WAITING.contains(b)
                && !self.profile.set.pair(*b)[0].is_empty()
        };
        let gap = |b: Bind| {
            let [first, second] = self.profile.set.pair(b).map(code);
            let bare = first & 255;
            let near = [SHIFT, CTRL, ALT, CTRL | SHIFT, ALT | SHIFT].map(|m| m | bare);
            // Shift, Ctrl and Alt are no combination among themselves.
            let near = near.into_iter().filter(|_| !modifier(Dik(bare as u8)));
            let key = [first, second]
                .into_iter()
                .chain(near)
                .find(|&k| k != 0 && !reserved(Dik(k as u8), k) && self.owner(k).is_none())?;
            Some(Gap {
                bind: b,
                name: self.description(b),
                offer: label(key),
                key,
            })
        };
        let all = Bind::ALL.iter().copied();
        all.filter(lost).filter_map(gap).collect()
    }
}
impl Clash {
    /// "I belongs to Bag."
    pub fn text(&self, keys: &Keys) -> String {
        let owner = keys.description(self.owner);
        format!("{} belongs to {owner}.", label(self.key))
    }
}

impl Gate {
    /// The answer to every attack, chosen in the settings.
    pub(in crate::gate) fn set_answer(&mut self, habit: Habit) {
        self.keys.set_habit(habit);
        self.keys.persist(self.saves.as_deref());
    }
    /// Every change of the page passes here: remembered, made and saved.
    fn change_keys(&mut self, f: impl FnOnce(&mut Keys)) {
        let (profile, bindings) = (self.keys.profile.clone(), self.keys.bindings.clone());
        f(&mut self.keys);
        let p = &self.keys.profile;
        if bindings == self.keys.bindings && (profile.set, profile.hotbar) == (p.set, p.hotbar) {
            return;
        }
        self.desk.keys = Some(Kept {
            profile,
            bindings,
            hotbar: self.keys.profile.hotbar,
        });
        self.keys.persist(self.saves.as_deref());
    }
    /// The key pressed for the command of [`Keys::listen`]. None while the
    /// player is still holding only Shift, Ctrl or Alt. A key in use changes
    /// nothing yet: the player decides, see [`Self::settle_key`].
    pub(in crate::gate) fn try_key(&mut self, k: Dik, down: bool) -> Option<Press> {
        let (bind, col) = self.keys.listen?;
        if down == modifier(k) {
            return None;
        }
        self.keys.listen = None;
        let key = self.keys.chord(k);
        Some(if k == Dik::ESCAPE {
            Press::Cancelled
        } else if k == Dik::BACK {
            self.change_keys(|keys| keys.assign(bind, col, 0));
            Press::Cleared
        } else if reserved(k, key) {
            Press::Reserved
        } else if let Some(owner) = self.other_owner(bind, key) {
            Press::Clash(Clash {
                bind,
                owner,
                col,
                key,
            })
        } else {
            self.change_keys(|keys| keys.assign(bind, col, key));
            Press::Given
        })
    }
    /// The command that would lose this key. One without a function would not
    /// notice, and the page does not show it.
    fn other_owner(&self, bind: Bind, key: u16) -> Option<Bind> {
        let owner = self.keys.owner(key)?;
        (owner != bind && !WAITING.contains(&owner)).then_some(owner)
    }
    pub(in crate::gate) fn settle_key(&mut self, clash: Clash, how: Settle) {
        let Clash {
            bind,
            owner,
            col,
            key,
        } = clash;
        self.change_keys(|keys| {
            let old = keys.bindings[bind as usize][col];
            let place = keys.bindings[owner as usize].iter().position(|&k| k == key);
            keys.assign(bind, col, key);
            if let (Settle::Swap, Some(place)) = (how, place) {
                keys.assign(owner, place, old);
            }
        });
    }
    /// Gives a command the free key that was offered.
    pub(in crate::gate) fn fill_gap(&mut self, gap: &Gap) {
        if self.keys.owner(gap.key).is_none() {
            self.change_keys(|keys| keys.assign(gap.bind, 0, gap.key));
        }
    }
    /// The keys of the set for one command. They win over the player's others.
    pub(in crate::gate) fn reset_key(&mut self, bind: Bind) {
        self.change_keys(|keys| {
            let [a, b] = keys.profile.set.pair(bind).map(code);
            keys.assign(bind, 0, a);
            keys.assign(bind, 1, if a == b { 0 } else { b });
        });
    }
    /// A whole set, or the present one afresh.
    pub(in crate::gate) fn use_set(&mut self, set: Set) {
        self.change_keys(|keys| keys.choose(set));
    }
    pub(in crate::gate) fn undo_keys(&mut self) -> bool {
        let Some(kept) = self.desk.keys.take() else {
            return false;
        };
        let now = std::mem::replace(&mut self.keys.profile, kept.profile);
        // The answer to an attack is a setting of its own page.
        self.keys.profile.reaction = now.reaction;
        (self.keys.profile.never, self.keys.profile.usual) = (now.never, now.usual);
        self.keys.profile.kinds = now.kinds;
        // A slot filled since then stays.
        if now.hotbar != kept.hotbar {
            self.keys.profile.hotbar = now.hotbar;
        }
        self.keys.bindings = kept.bindings;
        self.keys.persist(self.saves.as_deref());
        true
    }
}
#[cfg(test)]
mod tests;
