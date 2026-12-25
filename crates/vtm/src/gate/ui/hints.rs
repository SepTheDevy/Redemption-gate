//! Hints: one line at the lower edge at the moment it helps, with the
//! player's own key in it. Each comes once and is gone as soon as the player
//! has done what it says.
use super::super::{
    Gate, METRE, Panel, Phase, Pos, SiteKind, distance,
    keys::{Bind, Keys},
};

/// A situation must last this long, so that nothing flickers.
const SETTLED: u32 = 1_000;
/// So long a hint stays if nobody follows it.
const LONG: u32 = 12_000;
/// Shown for less than this, a hint was not read and may come again.
const READ: u32 = 3_000;
/// Peace between two hints.
const REST: u32 = 20_000;
const MINUTE: u64 = 60_000;

type Test = fn(&Gate) -> bool;

struct Hint {
    /// Its name in interface.json.
    id: &'static str,
    /// `{key}` stands for the key of the command.
    text: &'static str,
    key: Option<Bind>,
    when: Test,
    /// The player can do it already.
    learned: Test,
}

/// The first of them that fits comes first.
const HINTS: &[Hint] = &[
    Hint {
        id: "walk",
        text: "Click the ground to walk there.",
        key: None,
        when: exploring,
        learned: |g| g.walk.is_some(),
    },
    Hint {
        id: "cones",
        text: "Hold {key} to see what the guards see.",
        key: Some(Bind::Cones),
        when: |g| exploring(g) && g.rules.sneaking && strangers(g),
        learned: |g| g.rules.sneaking && g.hud.cones,
    },
    Hint {
        id: "sneak",
        text: "Press {key} to sneak up on a foe.",
        key: Some(Bind::Sneak),
        when: |g| exploring(g) && !g.rules.sneaking && strangers(g),
        learned: |g| g.rules.sneaking,
    },
    Hint {
        id: "turns",
        text: "Press {key} to sneak turn by turn while the guards wait.",
        key: Some(Bind::Step),
        when: |g| exploring(g) && g.rules.sneaking && !g.rules.stepping,
        learned: |g| g.rules.stepping,
    },
    Hint {
        id: "attack",
        text: "Right-click a foe to see your attacks and their chances.",
        key: None,
        when: fighting,
        learned: |g| matches!(g.panel, Panel::Context(..)) && g.phase == Phase::Player,
    },
    Hint {
        id: "dice",
        text: "Point at a move and hold {key} to see its dice.",
        key: Some(Bind::Labels),
        when: |g| fighting(g) && g.round > 1,
        learned: |g| g.phase == Phase::Player && g.hud.labels,
    },
    Hint {
        id: "next",
        text: "Press {key} to pick the next foe.",
        key: Some(Bind::Next),
        when: |g| fighting(g) && foes(g) > 1,
        learned: never,
    },
    Hint {
        id: "end",
        text: "Press {key} to end your turn.",
        key: Some(Bind::End),
        when: |g| fighting(g) && g.remaining <= 0.5,
        learned: |g| g.round > 4,
    },
    Hint {
        id: "heal",
        text: "Press {key} to heal your wounds.",
        key: Some(Bind::Heal),
        when: |g| exploring(g) && g.hero().f.wounds >= 3,
        learned: never,
    },
    Hint {
        id: "names",
        text: "Hold {key} to see the names of all you can use.",
        key: Some(Bind::Labels),
        when: |g| exploring(g) && chest(g),
        learned: |g| g.phase == Phase::Explore && g.hud.labels,
    },
    Hint {
        id: "log",
        text: "Press {key} to read every roll of the fight again.",
        key: Some(Bind::History),
        when: |g| exploring(g) && !g.feed.is_empty(),
        learned: |g| g.panel == Panel::Log,
    },
    Hint {
        id: "leader",
        text: "Click a portrait to lead with that person.",
        key: None,
        when: |g| exploring(g) && g.team() > 1,
        learned: never,
    },
    Hint {
        id: "camera",
        text: "Hold the middle mouse button and move the mouse to turn the view.",
        key: None,
        when: |g| exploring(g) && played(g, 1),
        learned: |g| g.hud.spinning,
    },
    Hint {
        id: "journal",
        text: "Press {key} to read what to do next.",
        key: Some(Bind::Journal),
        when: |g| exploring(g) && played(g, 2),
        learned: |g| g.panel == Panel::Journal,
    },
    Hint {
        id: "map",
        text: "Press {key} to open the map.",
        key: Some(Bind::Map),
        when: |g| exploring(g) && played(g, 3),
        learned: |g| g.panel == Panel::Map,
    },
    Hint {
        id: "bag",
        text: "Press {key} to see what you carry and wear.",
        key: Some(Bind::Inventory),
        when: |g| exploring(g) && played(g, 4),
        learned: |g| g.panel == Panel::Inventory,
    },
    Hint {
        id: "save",
        text: "Press {key} to save at once.",
        key: Some(Bind::QuickSave),
        when: |g| exploring(g) && played(g, 8),
        learned: |g| g.desk.slots.get(1).is_some(),
    },
];

fn never(_: &Gate) -> bool {
    false
}
fn exploring(g: &Gate) -> bool {
    g.phase == Phase::Explore
}
fn fighting(g: &Gate) -> bool {
    g.phase == Phase::Player && g.ready()
}
fn foes(g: &Gate) -> usize {
    let all = g.units.iter().skip(g.team());
    all.filter(|u| u.alive() && u.engaged && !u.unseen())
        .count()
}
/// Somebody is in sight who has not noticed the party.
fn strangers(g: &Gate) -> bool {
    let all = g.units.iter().skip(g.team());
    all.zip(g.team()..).any(|(u, i)| {
        let seen = g.hud.views.visible.get(i) == Some(&true) && !u.unseen();
        seen && u.alive() && !u.engaged && near(g, u.at, 14.)
    })
}
fn chest(g: &Gate) -> bool {
    g.sites
        .iter()
        .any(|s| matches!(s.kind, SiteKind::Loot) && !s.loot.is_empty() && near(g, s.at, 8.))
}
fn near(g: &Gate, at: Pos, metres: f32) -> bool {
    distance(g.hero().at, at) < metres * METRE
}
fn played(g: &Gate, minutes: u64) -> bool {
    g.campaign.played.0 >= minutes * MINUTE
}

impl Hint {
    fn find(id: &str) -> Option<&'static Self> {
        HINTS.iter().find(|h| h.id == id)
    }
    /// None while the command has no key.
    fn text(&self, keys: &Keys) -> Option<String> {
        let Some(bind) = self.key else {
            return Some(self.text.into());
        };
        let key = keys.name(bind);
        (!key.is_empty()).then(|| self.text.replace("{key}", &key))
    }
}

/// The hint on the screen and the time around it.
#[derive(Default)]
pub struct Hints {
    now: Option<&'static str>,
    shown: u32,
    /// The hint whose situation has begun, and for how long.
    next: Option<(&'static str, u32)>,
    rest: u32,
}

/// One line of the help page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lesson {
    pub text: String,
    pub learned: bool,
}

impl Gate {
    /// Once per picture from the side that draws it, with the milliseconds
    /// since the last one: the line to draw, if any. `asking` is true while a
    /// question or a menu of the new windows is open. The time of a hint only
    /// runs while it can be read.
    pub(in crate::gate) fn hint_line(&mut self, ms: u32, asking: bool) -> Option<String> {
        if self.startup || self.units.is_empty() {
            return None;
        }
        self.learn_by_doing();
        if !self.settings.taste.hints || asking || !self.quiet_moment() {
            self.desk.hints.next = None;
            return None;
        }
        self.desk.hints.rest = self.desk.hints.rest.saturating_sub(ms);
        if let Some(hint) = self.desk.hints.now.and_then(Hint::find) {
            let text = hint.text(&self.keys).filter(|_| (hint.when)(self));
            let shown = self.desk.hints.shown.saturating_add(ms);
            if text.is_some() && shown < LONG {
                self.desk.hints.shown = shown;
                return text;
            }
            if shown < READ {
                // Its moment passed before anybody could read it.
                self.desk.hints = Hints::default();
            } else {
                self.close_hint();
            }
            return None;
        }
        if self.desk.hints.rest == 0 {
            self.choose_hint(ms);
        }
        None
    }
    /// Nothing else wants an answer: no window, no enemy, no attack to meet.
    fn quiet_moment(&self) -> bool {
        self.panel == Panel::World
            && matches!(self.phase, Phase::Explore | Phase::Player)
            && !self.hud.hidden
            && self.hud.assigning.is_none()
    }
    fn choose_hint(&mut self, ms: u32) {
        let open = |h: &&Hint| {
            !self.settings.taste.learned.iter().any(|l| l == h.id)
                && (h.when)(self)
                && h.text(&self.keys).is_some()
        };
        let id = HINTS.iter().find(open).map(|h| h.id);
        let s = &mut self.desk.hints;
        let since = s.next.filter(|(old, _)| Some(*old) == id);
        s.next = id.map(|id| (id, since.map_or(0, |(_, t)| t.saturating_add(ms))));
        if s.next.is_some_and(|(_, t)| t >= SETTLED) {
            (s.now, s.shown, s.next) = (id, 0, None);
        }
    }
    fn learn_by_doing(&mut self) {
        let done =
            |h: &&Hint| !self.settings.taste.learned.iter().any(|l| l == h.id) && (h.learned)(self);
        let new: Vec<_> = HINTS.iter().filter(done).map(|h| h.id).collect();
        for id in new {
            self.learn(id);
        }
    }
    /// The player did it, also by a way this table does not see.
    pub(in crate::gate) fn learn(&mut self, id: &str) {
        if Hint::find(id).is_none() || self.settings.taste.learned.iter().any(|l| l == id) {
            return;
        }
        self.settings.taste.learned.push(id.into());
        self.settings.taste.learned.sort();
        self.save_interface();
        if self.desk.hints.now == Some(id) {
            self.desk.hints = Hints {
                rest: REST,
                ..Hints::default()
            };
        }
    }
    /// The player clicked the hint away, or it was there long enough.
    pub(in crate::gate) fn close_hint(&mut self) {
        if let Some(id) = self.desk.hints.now {
            self.learn(id);
        }
    }
    /// All hints for the help page, with the keys of now.
    pub(in crate::gate) fn hint_book(&self) -> Vec<Lesson> {
        HINTS
            .iter()
            .filter_map(|h| {
                Some(Lesson {
                    text: h.text(&self.keys)?,
                    learned: self.settings.taste.learned.iter().any(|l| l == h.id),
                })
            })
            .collect()
    }
    /// Every hint may come once more.
    pub(in crate::gate) fn show_hints_again(&mut self) {
        self.settings.taste.learned.clear();
        self.settings.taste.hints = true;
        self.desk.hints = Hints::default();
        self.save_interface();
    }
}

#[cfg(test)]
mod tests;
