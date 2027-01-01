//! Hints: one line at the moment it helps, at the place it speaks of, with the
//! player's own key in it. Each comes once and is gone as soon as the player
//! has done what it says.
use super::{
    super::{
        Action, Gate, HERO, METRE, Panel, Phase, Plan, Pos, SiteKind, distance,
        feeding::Source,
        keys::{Bind, Keys},
    },
    look::sign::Sign,
    screen::place::Part,
    window::{BAG, LOG, Win},
    world::aim::Target,
};

pub(in crate::gate) mod line;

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
    icon: Sign,
    /// The part of the screen it speaks of. None for the world.
    at: Option<Part>,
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
        icon: Sign::Boot,
        at: None,
        when: exploring,
        learned: |g| g.walk.is_some(),
    },
    Hint {
        id: "cones",
        text: "Hold {key} to see what the guards see.",
        key: Some(Bind::Cones),
        icon: Sign::Eye,
        at: None,
        when: |g| exploring(g) && g.rules.sneaking && strangers(g),
        learned: |g| g.rules.sneaking && g.hud.cones,
    },
    Hint {
        id: "sneak",
        text: "Press {key} to sneak up on a foe.",
        key: Some(Bind::Sneak),
        icon: Sign::Sneak,
        at: Some(Part::Party),
        when: |g| exploring(g) && !g.rules.sneaking && strangers(g),
        learned: |g| g.rules.sneaking,
    },
    Hint {
        id: "turns",
        text: "Press {key} to sneak turn by turn.",
        key: Some(Bind::Step),
        icon: Sign::Turns,
        at: Some(Part::Turns),
        when: |g| exploring(g) && g.rules.sneaking && !g.rules.stepping,
        learned: |g| g.rules.stepping,
    },
    Hint {
        id: "party",
        text: "Click Group to scout alone, the others wait.",
        key: None,
        icon: Sign::Parted,
        at: Some(Part::Party),
        when: |g| exploring(g) && g.rules.sneaking && g.team() > 1,
        learned: never,
    },
    Hint {
        id: "end",
        text: "Press {key} to end your turn.",
        key: Some(Bind::End),
        icon: Sign::Clock,
        at: Some(Part::Dock),
        when: |g| fighting(g) && g.hero().acted && g.note.is_empty(),
        learned: |g| g.round > 4,
    },
    Hint {
        id: "hunt",
        text: "Click a marked person to feed. Check for witnesses.",
        key: None,
        icon: Sign::Blood,
        at: None,
        when: |g| {
            exploring(g)
                && g.hero().f.vampire
                && g.nearest_vessel()
                    .is_some_and(|i| g.hunt_available(i) && near(g, g.sites[i].at, 10.))
        },
        learned: |g| {
            !g.campaign.journey.story.hunts.is_empty()
                || matches!(g.panel, Panel::Feeding(Source::Hunt { .. }))
        },
    },
    Hint {
        id: "feed",
        text: "Right-click the foe within 1 m and choose Feed.",
        key: None,
        icon: Sign::Blood,
        at: Some(Part::Target),
        when: |g| {
            open(g)
                && g.prey()
                    .is_some_and(|i| g.bite_won(i) && g.drink_limit(Source::Opponent(i)) > 0)
                && g.bite_reason().is_none()
        },
        learned: |g| matches!(g.panel, Panel::Feeding(Source::Opponent(_))),
    },
    Hint {
        id: "grapple",
        text: "To feed, land Hold, Clinch or Tackle in Grapple and trip.",
        key: None,
        icon: Sign::Blood,
        at: Some(Part::Target),
        when: |g| {
            open(g)
                && g.hero().f.vampire
                && g.campaign.vitae().is_some_and(|v| v.pool < v.limits().0)
                && g.hero().condition.bite_foe.is_none()
                && !g.communes(HERO)
                && g.units
                    .iter()
                    .skip(g.team())
                    .any(|u| u.engaged && !u.unseen() && u.available_blood() > 0)
        },
        learned: |g| {
            g.phase == Phase::Player && g.hero().f.vampire && g.hero().condition.bite_foe.is_some()
        },
    },
    Hint {
        id: "attack",
        text: "Right-click a foe to see your attacks and their chances.",
        key: None,
        icon: Sign::MouseRight,
        at: Some(Part::Target),
        when: open,
        learned: |g| g.phase == Phase::Player && foe_menu(g),
    },
    Hint {
        id: "dice",
        text: "Point at a move and hold {key} to see its dice.",
        key: Some(Bind::Labels),
        icon: Sign::Die,
        at: Some(Part::Dock),
        when: |g| open(g) && g.round > 1,
        learned: |g| g.phase == Phase::Player && g.hud.labels,
    },
    Hint {
        id: "next",
        text: "Press {key} to pick the next foe.",
        key: Some(Bind::Next),
        icon: Sign::Look,
        at: Some(Part::Target),
        when: |g| open(g) && g.round > 1 && foes(g) > 1,
        learned: never,
    },
    Hint {
        id: "swap",
        text: "Press {key} to change between sword and bow.",
        key: Some(Bind::Swap),
        icon: Sign::Swap,
        at: Some(Part::Dock),
        when: |g| open(g) && g.round > 1 && g.can_plan(Plan::Swap),
        learned: never,
    },
    Hint {
        id: "heal",
        text: "Press {key} to heal your wounds.",
        key: Some(Bind::Heal),
        icon: Sign::Heart,
        at: Some(Part::Party),
        when: |g| exploring(g) && g.hero().f.wounds >= 3,
        learned: never,
    },
    Hint {
        id: "names",
        text: "Hold {key} to see the names of all you can use.",
        key: Some(Bind::Labels),
        icon: Sign::Look,
        at: None,
        when: |g| exploring(g) && chest(g),
        learned: |g| g.phase == Phase::Explore && g.hud.labels,
    },
    Hint {
        id: "log",
        text: "Press {key} to read every roll of the fight again.",
        key: Some(Bind::History),
        icon: Sign::Log,
        at: Some(Part::Log),
        when: |g| exploring(g) && g.feed.iter().any(|e| e.deed().is_some()),
        learned: |g| g.panel == Panel::Log || page(g, Win::Journal) == Some(LOG),
    },
    Hint {
        id: "leader",
        text: "Click a portrait to lead. Ctrl-drag to pick a group.",
        key: None,
        icon: Sign::Person,
        at: Some(Part::Party),
        when: |g| exploring(g) && g.team() > 1,
        learned: never,
    },
    Hint {
        id: "camera",
        text: "Drag with the middle button to turn or tilt the view.",
        key: None,
        icon: Sign::MouseWheel,
        at: None,
        when: |g| exploring(g) && played(g, 1),
        learned: |g| g.hud.spinning,
    },
    Hint {
        id: "journal",
        text: "Press {key} to read what to do next.",
        key: Some(Bind::Journal),
        icon: Sign::Book,
        at: Some(Part::Goal),
        when: |g| exploring(g) && played(g, 2),
        learned: |g| g.panel == Panel::Journal || page(g, Win::Journal).is_some_and(|p| p != LOG),
    },
    Hint {
        id: "map",
        text: "Press {key} to open the map.",
        key: Some(Bind::Map),
        icon: Sign::Map,
        at: Some(Part::Map),
        when: |g| exploring(g) && played(g, 3),
        learned: |g| g.panel == Panel::Map || g.ui.windows.open(Win::Map),
    },
    Hint {
        id: "bag",
        text: "Press {key} to see your bag and your equipment.",
        key: Some(Bind::Inventory),
        icon: Sign::Bag,
        at: Some(Part::Map),
        when: |g| exploring(g) && played(g, 4),
        learned: |g| {
            let bags = page(g, Win::Character) == Some(BAG) || g.ui.windows.open(Win::Party);
            g.panel == Panel::Inventory || bags
        },
    },
    Hint {
        id: "save",
        text: "Press {key} to save at once.",
        key: Some(Bind::QuickSave),
        icon: Sign::Quill,
        at: None,
        when: |g| exploring(g) && played(g, 8),
        learned: |g| g.desk.slots.get(1).is_some(),
    },
];

fn never(_: &Gate) -> bool {
    false
}
/// The page a window shows, if it is open.
fn page(g: &Gate, win: Win) -> Option<u8> {
    g.ui.windows.get(win).map(|w| w.page)
}
/// The list of strikes on a foe is open.
fn foe_menu(g: &Gate) -> bool {
    if let Panel::Context(..) = g.panel {
        return true;
    }
    let on = g.hud.world.menu.as_ref().map(|c| c.on);
    g.ui.menu.is_some() && matches!(on, Some(Target::Foe(_)))
}
fn exploring(g: &Gate) -> bool {
    g.phase == Phase::Explore
}
fn fighting(g: &Gate) -> bool {
    g.phase == Phase::Player && g.ready()
}
/// The action of this turn is still there.
fn open(g: &Gate) -> bool {
    fighting(g) && !g.hero().acted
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
        self.filled(keys, "", "")
    }
    fn filled(&self, keys: &Keys, open: &str, shut: &str) -> Option<String> {
        let Some(bind) = self.key else {
            return Some(self.text.into());
        };
        let key = keys.name(bind);
        let marked = format!("{open}{key}{shut}");
        (!key.is_empty()).then(|| self.text.replace("{key}", &marked))
    }
}

/// Stand around the name of a key in a text, to draw it as a key.
pub(in crate::gate) const KEY_OPEN: char = '\u{1}';
pub(in crate::gate) const KEY_SHUT: char = '\u{2}';

/// One hint as it is drawn, with its keys marked.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::gate) struct Sight {
    pub id: &'static str,
    pub text: String,
    pub icon: Sign,
    pub at: Option<Part>,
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
    /// What to draw of this hint, with the keys of now.
    pub(in crate::gate) fn hint_sight(&self, id: &str) -> Option<Sight> {
        let h = Hint::find(id)?;
        Some(Sight {
            id: h.id,
            text: h.filled(&self.keys, "\u{1}", "\u{2}")?,
            icon: h.icon,
            at: h.at,
        })
    }
    /// The hint that is due, shown or not.
    pub(in crate::gate) fn hint_now(&self) -> Option<&'static str> {
        self.desk.hints.now
    }
    pub(in crate::gate) fn hint_learned(&self, id: &str) -> bool {
        self.settings.taste.learned.iter().any(|l| l == id)
    }
    /// The switch of the help window and of the settings.
    pub(in crate::gate) fn set_hints(&mut self, on: bool) {
        self.settings.taste.hints = on;
        self.desk.hints = Hints::default();
        self.save_interface();
    }
    /// A command of the player: its hint has nothing left to teach.
    pub(in crate::gate) fn hint_done(&mut self, cmd: Action) {
        if !self.new_screen() {
            return;
        }
        let id = match cmd {
            Action::Move(_) => "walk",
            Action::ToggleTurns => "turns",
            Action::Link(_) => "party",
            Action::Next | Action::Previous => "next",
            Action::End => "end",
            Action::Plan(Plan::Swap) => "swap",
            Action::Plan(Plan::Hide) => "sneak",
            Action::Heal => "heal",
            Action::Lead(_) => "leader",
            Action::Save => "save",
            _ => return,
        };
        self.learn(id);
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
