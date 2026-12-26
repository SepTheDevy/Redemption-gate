//! DA20 pp.196–198, 225–227. A memory or a disguise changes the next
//! exchange in combat. It never grants access to a locked room or quest.
use super::{arts::Pool, *};
use Art::*;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Thought {
    pub read: bool,
    pub memory: u8,
    pub invaded: bool,
    pub exposed: bool,
    pub astral: bool,
    pub sight: u8,
    pub disguised: bool,
    pub mask: u8,
    pub vanished: bool,
    pub hidden: Option<Person>,
    pub fade: u8,
    /// Whose Vanish or Cloak the fade came from. It lasts until that one acts
    /// again. Without a name it ends with the round, as in older saves.
    pub faded_by: Option<Person>,
    pub group: bool,
}
impl Thought {
    pub fn valid(&self) -> bool {
        self.memory <= 2 && self.mask <= 3 && self.sight <= 2 && self.fade <= 2
    }
    pub fn next_round(&mut self) {
        self.read = false;
        self.sight = self.sight.saturating_sub(1);
        if self.faded_by.is_none() {
            self.fade = self.fade.saturating_sub(1);
        }
    }
    pub fn shelter(&self) -> bool {
        self.hidden.is_some()
    }
}
impl Unit {
    pub(in crate::gate) fn thought(&self) -> &Thought {
        &self.condition.powers.magic.mind
    }
    pub(in crate::gate) fn thought_mut(&mut self) -> &mut Thought {
        &mut self.condition.powers.magic.mind
    }
}
impl Gate {
    pub(in crate::gate) fn mental_reason(&self, a: Art) -> Option<&'static str> {
        let m = self.hero().thought();
        let other = self.focus_foe().map(|k| &self.units[k]);
        match a {
            Touch if m.read => Some("One reading per round."),
            Touch if other.is_some_and(|u| u.thought().memory > 0) => {
                Some("Already read their last attack.")
            }
            Invade if other.is_some_and(|u| !u.has_mind()) => Some("No human thoughts to read."),
            Invade if other.is_some_and(|u| u.thought().invaded) => {
                Some("This mind is closed to you.")
            }
            Flight if m.astral => Some("Once per fight."),
            Mask if m.disguised => Some("Only one disguise per fight."),
            Vanish | Cloak if self.rules.grip.is_some() => Some("Break free first."),
            Vanish | Cloak if m.vanished => Some("Already tried to vanish."),
            Cloak if self.team() <= 1 => Some("Bring at least one companion."),
            _ => None,
        }
    }
    pub(in crate::gate) fn thought_pool(
        &self,
        by: Caster,
        a: Art,
        to: Option<usize>,
    ) -> Option<Pool> {
        use Person::*;
        let who = by.who;
        let clever = if who == Serena { 4 } else { 3 };
        let subtle = if matches!(who, Lily | Samuel) { 3 } else { 2 };
        Some(match a {
            Touch => Pool(
                "Perception",
                3,
                "Empathy",
                if matches!(who, Serena | Lily) { 3 } else { 2 },
                5,
            ),
            Invade => Pool(
                "Intelligence",
                clever,
                "Subterfuge",
                subtle,
                self.units[to?].resolve_dots(),
            ),
            Flight => Pool("Intelligence", clever, "Awareness", 3, 6),
            Mask => Pool("Manipulation", 3, "Performance", subtle, 7),
            Vanish | Cloak => Pool("Intelligence", clever, "Stealth", subtle, 6),
            _ => return None,
        })
    }

    /// Wits and Alertness of somebody who looks on.
    pub(in crate::gate) fn watch_traits(&self, i: usize) -> (u8, u8) {
        let u = &self.units[i];
        (u.f.wits, u.role.ambush_traits().1)
    }
    /// The one of them who notices most.
    pub(in crate::gate) fn watcher(&self, near: &[usize]) -> Option<usize> {
        let there = near.iter().copied().filter(|&k| k < self.units.len());
        there.max_by_key(|&k| {
            let (wits, alert) = self.watch_traits(k);
            wits + alert
        })
    }

    pub(in crate::gate) fn send_thought(
        &mut self,
        h: &Handle,
        a: Art,
        to: Option<usize>,
        near: &[usize],
    ) {
        let pool = self.thought_pool(self.caster(), a, to).unwrap();
        let f = self.profile(HERO);
        let r = self.wp_roll(pool.dice(f, a), pool.4);
        let n = r.successes;
        let effect = match a {
            Touch => {
                self.units[HERO].thought_mut().read = true;
                let u = &mut self.units[to.unwrap()];
                let foreseen = if n >= 3 { 2 } else { n.min(1) };
                u.thought_mut().memory = foreseen;
                if n > 0 {
                    format!(
                        "{}   /   +{foreseen} defense dice against its next attack",
                        u.name()
                    )
                } else {
                    "No impression".into()
                }
            }
            Invade => {
                let u = &mut self.units[to.unwrap()];
                let m = u.thought_mut();
                m.invaded = true;
                m.exposed = n > 0;
                if n > 0 {
                    format!("{} hesitates   /   Cannot defend the next attack", u.name())
                } else {
                    "Mind closed".into()
                }
            }
            Flight => {
                self.units[HERO].thought_mut().astral = true;
                if n == 0 {
                    "Projection failed".into()
                } else {
                    // One fresh attempt at the shroud for this projection.
                    // Stable observer indexes survive a leader swap.
                    let slot = self.campaign.party.lead as usize;
                    for u in &mut self.units {
                        u.condition.powers.checks[slot] = 0;
                    }
                    let count = self.team();
                    for i in 0..count {
                        if self.units[i].alive() {
                            self.units[i].thought_mut().sight = 2;
                            self.mark_recipient(i, a);
                        }
                    }
                    self.search_shadows(h);
                    "Party forewarned   /   +1 defense die for 2 rounds".into()
                }
            }
            Mask => {
                let m = self.units[HERO].thought_mut();
                m.disguised = true;
                m.mask = n.min(3);
                if n == 0 {
                    "Disguise seen through".into()
                } else {
                    format!(
                        "Disguise   /   −{} dice on the next incoming attack",
                        n.min(3)
                    )
                }
            }
            Vanish | Cloak => {
                let Some(j) = self.watcher(near) else {
                    return;
                };
                let (w, alert) = self.watch_traits(j);
                let v = self.profile(j);
                let d = self.action_roll(j, v.pool_for(w + alert, false), 6);
                let net = n.saturating_sub(d.successes);
                self.power_cue(Power::Art(a), None, net > 0);
                let count = if a == Cloak {
                    self.team().min(usize::from(pool.3) + 1)
                } else {
                    1
                };
                let caster = self.campaign.party.lead;
                self.units[HERO].thought_mut().vanished = true;
                let (outcome, why) = match net {
                    0 => ("Resisted", "The foe keeps sight of you."),
                    1..=3 => (
                        "Fading",
                        "Two fewer dice on attacks against you until your next action.",
                    ),
                    _ => (
                        "Hidden",
                        "Hidden until your next action. An attack ends the cloak.",
                    ),
                };
                let origin = self.hero().at;
                let team = self.team();
                for u in self
                    .units
                    .iter_mut()
                    .take(team)
                    .filter(|u| {
                        u.alive()
                            && (u.person == Some(caster)
                                || (distance(origin, u.at) <= AROUND * METRE
                                    && self.map.sight(h, origin, u.at)))
                    })
                    .take(count)
                {
                    let m = u.thought_mut();
                    if net >= 4 {
                        m.hidden = Some(caster);
                        m.group = a == Cloak;
                    } else if net > 0 {
                        m.fade = 1;
                        m.faded_by = Some(caster);
                    }
                }
                self.opposed(
                    a.label(),
                    (HERO, &r, 6, pool.source(f, a)),
                    (
                        j,
                        &d,
                        6,
                        dice::pool(v, format!("Wits {w} + Alertness {alert}"), false),
                    ),
                    outcome,
                    why,
                );
                self.note = format!("{}   /   {outcome}", a.label());
                return;
            }
            _ => unreachable!(),
        };
        self.art_result(a, &pool, &r, &effect);
    }

    /// The fade ends for everyone in it when its caster acts again or falls.
    pub(in crate::gate) fn end_fades(&mut self, acting: Option<Person>) {
        let count = self.team();
        let holds = |p| {
            let mut team = self.units[..count].iter();
            p != acting && team.any(|u| u.alive() && u.person == p)
        };
        let over = |&i: &usize| {
            let by = self.units[i].thought().faded_by;
            by.is_some() && !holds(by)
        };
        let done: Vec<_> = (0..count).filter(over).collect();
        for i in done {
            let m = self.units[i].thought_mut();
            (m.fade, m.faded_by) = (0, None);
        }
    }

    pub(in crate::gate) fn break_mask(&mut self, actor: usize) {
        let Some(p) = self.units[actor].person else {
            return;
        };
        let count = self.team();
        for (i, u) in self.units.iter_mut().take(count).enumerate() {
            if i == actor || u.thought().hidden == Some(p) {
                u.thought_mut().hidden = None;
                u.thought_mut().group = false;
            }
        }
    }
}
