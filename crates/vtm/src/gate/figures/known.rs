//! What a player may know about a creature today. It never tells more than the
//! old window did: what that one kept to itself is unknown here.
use super::arms::harm;
use super::body::Trait;
use super::*;
use panels::DEAD_CRUMBLE;
use training::lesson_name;
use vtm_game::rpg::dark_ages::Cause;

/// Something the player knows, or knows to be missing.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) enum Fact<T> {
    Known(T),
    Unknown,
}
impl<T> Fact<T> {
    pub fn known(&self) -> Option<&T> {
        match self {
            Self::Known(v) => Some(v),
            Self::Unknown => None,
        }
    }
    fn when(clear: bool, v: impl FnOnce() -> T) -> Self {
        if clear {
            Self::Known(v())
        } else {
            Self::Unknown
        }
    }
}

/// A power it is known for.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Dots {
    pub name: &'static str,
    pub icon: &'static str,
    pub dots: u8,
    pub text: &'static str,
}

/// Something that works on it now.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Condition {
    pub name: &'static str,
    pub icon: &'static str,
    pub text: String,
    /// Rounds left with this one. None when something else ends it.
    pub rounds: Option<u8>,
}

/// What an enemy is about to do.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Aim {
    /// The sentence of its marker, such as "Goes for Serena".
    pub text: String,
    /// The member it is after, when the marker names one.
    pub whom: Option<Person>,
    pub why: &'static str,
}

/// The last line of the combat log about it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Deed {
    pub round: u32,
    pub action: String,
    /// Empty when it aimed at nobody.
    pub target: String,
    pub outcome: String,
}

/// Everything the window for a closer look can show.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Dossier {
    pub name: Fact<&'static str>,
    /// Cainite, ghoul, animal, spirit or mortal.
    pub nature: Fact<&'static str>,
    /// Its faction and what helps against it. None inside for loners.
    pub faction: Fact<Option<(&'static str, &'static str)>>,
    pub health: Fact<Figure>,
    /// Strength, Dexterity, Stamina, Wits and Brawl.
    pub traits: Fact<Vec<Figure>>,
    pub weapon: Fact<&'static str>,
    /// Its plain attack. The difficulty depends on whom it strikes.
    pub attack: Fact<Figure>,
    pub harm: Fact<Option<Figure>>,
    /// Against bashing, lethal and aggravated damage.
    pub soak: [Fact<Figure>; 3],
    /// Its roll to notice somebody who sneaks up.
    pub alert: Fact<Figure>,
    pub walk: Fact<Figure>,
    /// Metres from the active member.
    pub distance: Fact<f32>,
    /// What marks its kind, and one piece of advice.
    pub habit: Fact<Option<(&'static str, &'static str)>>,
    /// The rules of a boss.
    pub boss: Fact<Vec<String>>,
    pub powers: Fact<Vec<Dots>>,
    pub willpower: Fact<Figure>,
    pub courage: Fact<Figure>,
    /// None inside when it has no blood to spend.
    pub blood: Fact<Option<Figure>>,
    pub states: Fact<Vec<Condition>>,
    pub aim: Fact<Option<Aim>>,
    pub deed: Fact<Option<Deed>>,
}

const TRAITS: [Trait; 5] = [
    Trait::Strength,
    Trait::Dexterity,
    Trait::Stamina,
    Trait::Wits,
    Trait::Brawl,
];
/// The window names these, so a sum may name them too.
const TOLD: [&str; 9] = [
    "Strength",
    "Dexterity",
    "Stamina",
    "Wits",
    "Brawl",
    "Potence",
    "Celerity",
    "Fortitude",
    "Wounds",
];

/// Puts what the player cannot know about a foe into one part. What works on
/// it right now is known only while somebody sees it, as with its states.
fn veil(mut f: Figure, near: bool) -> Figure {
    let cause = |p: &Reason| Cause::ALL.iter().any(|c| c.label() == p.name);
    let seen = |p: &Reason| TOLD.contains(&&*p.name) || near && cause(p);
    let rest = if near {
        "Skill and gear"
    } else {
        "Everything else"
    };
    let hidden: f32 = f.parts.iter().filter(|p| !seen(p)).map(|p| p.n).sum();
    f.parts.retain(seen);
    if hidden != 0. {
        f.parts.push(Reason {
            name: rest.into(),
            n: hidden,
        });
    }
    f
}

impl Gate {
    /// A closer look at anybody in the fight.
    pub(in crate::gate) fn dossier(&self, i: usize) -> Dossier {
        use Fact::Known;
        let u = &self.units[i];
        let ours = i < self.team();
        // Who hides is a secret altogether. Who is out of sight keeps to
        // itself what it does right now.
        let met = ours || !(u.dormant() || u.unseen());
        let near = ours || met && self.hud.views.visible.get(i) == Some(&true);
        let f = self.profile(i);
        let own = |x: Figure| if ours { x } else { veil(x, near) };
        let plain = |name: &'static str, n: u8, note: &'static str| {
            Figure::new(name, Worth::Count(n.into()), Vec::new()).note(note)
        };
        let soak = |kind| {
            Fact::when(ours || met && kind == Damage::Lethal, || {
                own(self.soak_figure(i, kind))
            })
        };
        Dossier {
            name: Fact::when(met, || u.name()),
            // The old window names it only where no power gives it away.
            nature: Fact::when(met && (ours || u.discipline_ranks().is_empty()), || {
                Self::nature(u, f)
            }),
            faction: Fact::when(met, || {
                let faction = u.faction().filter(|_| !ours && u.boss().is_none())?;
                Some((faction.name(), self.advice(faction)))
            }),
            health: Fact::when(met, || self.health_figure(i)),
            traits: Fact::when(met, || {
                if ours {
                    let c = self.sheet_of(i);
                    TRAITS.map(|t| self.trait_on(&c, i, t)).into()
                } else {
                    TRAITS.map(|t| foe_trait(&f, t, near)).into()
                }
            }),
            // The old window never named the weapon of a foe.
            weapon: Fact::when(ours, || {
                let bag = self.kit_bag(i);
                let slot = if bag.ranged { Slot::Ranged } else { Slot::Main };
                let held = bag.get(slot).filter(|_| bag.ranged || !bag.sheathed);
                held.map_or("Bare hands", Item::name)
            }),
            attack: Fact::when(met, || {
                let f = self.basic(i);
                let roll = Figure::dice("Basic attack", |l| f.attack_pool_in(Attack::Strike, l));
                own(roll.open("Its difficulty depends on whom it strikes."))
            }),
            harm: Fact::when(met, || {
                let mut v = self.profile(HERO);
                self.charm_protection(HERO, false, &mut v);
                // The old window counts the dice as if the hero could move.
                v.mods.immobile = false;
                harm(Attack::Strike, self.basic(i), v).map(own)
            }),
            soak: [
                soak(Damage::Bashing),
                soak(Damage::Lethal),
                soak(Damage::Aggravated),
            ],
            alert: Fact::when(met, || {
                let (perception, alertness) = u.role.ambush_traits();
                let base = [("Perception", perception), ("Alertness", alertness)];
                own(
                    Figure::dice("Spot an ambush", |l| f.pool_for_in(&base, false, l))
                        .open("Rolled when somebody sneaks up."),
                )
            }),
            walk: Fact::when(met, || {
                let walk = Figure::metres("Move", |l| self.walk_metres_in(i, l));
                if ours {
                    walk.note("Beside an action.")
                } else {
                    // Its speed is known, but not where it comes from.
                    Figure::new("Move", walk.worth, Vec::new()).note("Beside an action.")
                }
            }),
            distance: Fact::when(near, || self.range(i) / METRE),
            habit: Fact::when(met, || Self::role_tip(u.role, f.armor > 0)),
            boss: Fact::when(met, || {
                let Some(boss) = u.boss() else {
                    return Vec::new();
                };
                let mut lines = vec![boss.rule.to_owned()];
                lines.extend(Self::lives_text(u));
                if self.binds(i) > 0 {
                    lines.push(DEAD_CRUMBLE.into());
                }
                lines
            }),
            powers: Fact::when(met, || {
                let own = u.discipline_ranks().into_iter();
                own.map(|(name, icon, dots, text)| Dots {
                    name,
                    icon,
                    dots,
                    text,
                })
                .collect()
            }),
            willpower: Fact::when(met, || {
                if ours {
                    return self.willpower_figure(i);
                }
                plain("Willpower", u.resolve_dots(), "Resists powers of the mind.")
            }),
            courage: Fact::when(met, || {
                plain("Courage", u.courage(), "Stands firm against fear.")
            }),
            blood: Fact::when(met, || {
                if ours {
                    return self.blood_figures(i).into_iter().next();
                }
                (u.role.reserve() > 0).then(|| plain("Blood", u.blood, "Feeds its powers."))
            }),
            states: Fact::when(near, || self.states_of(i)),
            aim: Fact::when(near, || self.aim_of(i)),
            deed: match self.last_deed(i) {
                _ if !met => Fact::Unknown,
                deed => Known(deed),
            },
        }
    }

    /// The fighter as the old window rolls its plain attack.
    fn basic(&self, i: usize) -> Fighter {
        let foe = self.target.filter(|&t| i < self.team() && t != i);
        match foe {
            None if i == HERO => Self::untargeted(self.profile(i), Attack::Strike),
            foe => self.offense(i, Attack::Strike, foe.unwrap_or(HERO)),
        }
    }

    /// The badges of a unit that work now, with the rounds they still last.
    pub(in crate::gate) fn states_of(&self, i: usize) -> Vec<Condition> {
        let u = &self.units[i];
        let mut list = self.buffs(i);
        list.retain(|b| b.active());
        list.into_iter()
            .map(|b| Condition {
                name: b.title,
                icon: b.icon,
                text: b.explain(u),
                rounds: self.rounds_left(u, b.title),
            })
            .collect()
    }

    /// How many rounds a badge still lasts, this one included.
    fn rounds_left(&self, u: &Unit, title: &str) -> Option<u8> {
        use discipline::{Art::*, Gift};
        let c = &u.condition;
        let m = &c.powers.magic;
        let (w, t, z) = (u.wild(), u.thought(), u.rites());
        let h = u.hostile();
        let next = self.round.saturating_add(1);
        // A state that covers this round, the next one or both.
        let span = |now: bool, later: bool| match (now, later) {
            (_, true) => 2,
            (true, false) => 1,
            _ => 0,
        };
        let influence = m.influence.filter(|v| v.art.label() == title);
        let spell = h.spell.filter(|s| s.art.label() == title);
        let n = if let Some(v) = influence {
            v.rounds
        } else if let Some(s) = spell {
            s.left
        } else {
            [
                (Awe.label(), m.awe.map_or(0, |a| a.1)),
                (Call.label(), w.swarm),
                (Unleash.label(), w.rage),
                (Song.label(), w.pacified),
                (Gnarl.label(), z.bent),
                (Atrophy.label(), z.wither),
                (Vanish.label(), if t.shelter() { 0 } else { t.fade }),
                (Flight.label(), t.sight),
                (Touch.label(), t.memory),
                (Gift::Skin.label(), h.scales),
                (Gift::Cold.label(), h.cold),
                (
                    "Unbalanced",
                    span(c.unbalanced_in(self.round), c.unbalanced_in(next)),
                ),
                (
                    "Distracted",
                    span(c.distracted_in(self.round), c.distracted_in(next)),
                ),
                ("Dazed", span(c.dazed == self.round, c.dazed >= next)),
            ]
            .into_iter()
            .find(|e| e.0 == title)
            .map_or(0, |e| e.1)
        };
        (n > 0).then_some(n)
    }

    /// What an enemy is about to do, to whom and why.
    pub(in crate::gate) fn aim_of(&self, i: usize) -> Option<Aim> {
        let (text, why) = self.plan_told(i)?;
        let whom = self.duty(i).and_then(|d| d.hero);
        Some(Aim {
            whom: whom.filter(|p| text.ends_with(p.name())),
            text,
            why,
        })
    }

    /// What it did last in this fight.
    fn last_deed(&self, i: usize) -> Option<Deed> {
        if self.round == 0 {
            return None;
        }
        let name = self.log_name(i);
        let mut later = self.round;
        for e in self.feed.iter().rev() {
            let round = e.round();
            // The rounds only fall on the way back. A rise is an older fight.
            if round > later || round == 0 {
                return None;
            }
            later = round;
            if let Some([actor, action, target, outcome]) = e.deed()
                && actor == name
            {
                return Some(Deed {
                    round,
                    action: action.into(),
                    target: target.into(),
                    outcome: outcome.into(),
                });
            }
            // Here this fight began.
            if round == 1 && e.is_round() {
                return None;
            }
        }
        None
    }
}

/// What a foe is born with, and what weighs on it now. Out of sight it is one
/// number.
fn foe_trait(f: &Fighter, t: Trait, near: bool) -> Figure {
    let now = i32::from(t.of(f));
    if !near {
        return Figure::new(lesson_name(t.slot()), Worth::Count(now), Vec::new()).note(t.note());
    }
    let mut parts: Vec<Part> = Vec::new();
    if t == Trait::Dexterity {
        for &cause in Cause::ALL {
            if cause.field() == vtm_game::rpg::dark_ages::Field::Dexterity {
                parts.note(cause.label(), f32::from(f.mods.causes.get(cause)));
            }
        }
    }
    let weight: f32 = parts.iter().map(|p| p.n).sum();
    let mut book = Vec::new();
    book.note("Natural", now as f32 - weight);
    book.append(&mut parts);
    Figure::new(lesson_name(t.slot()), Worth::Count(now), book).note(t.note())
}

/// Every number a closer look tells.
#[cfg(test)]
pub(super) fn figures(d: &Dossier) -> Vec<&Figure> {
    let one = [
        &d.health,
        &d.attack,
        &d.soak[0],
        &d.soak[1],
        &d.soak[2],
        &d.alert,
        &d.walk,
        &d.willpower,
        &d.courage,
    ];
    let mut all: Vec<_> = one.into_iter().filter_map(Fact::known).collect();
    all.extend(d.traits.known().into_iter().flatten());
    all.extend(d.harm.known().into_iter().flatten());
    all.extend(d.blood.known().into_iter().flatten());
    all
}

#[cfg(test)]
#[path = "known_tests.rs"]
mod tests;
