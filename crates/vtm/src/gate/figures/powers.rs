//! Every power of a member with its dots, dice, reach and price. The dice come
//! from the pools that the fight rolls.
use super::*;
use discipline::{AROUND, Art, Caster, TOUCH, YARDS, casting_in, will_in};
use training::{AUSPEX, BONE, FLAMES, FORTITUDE, OBFUSCATE, POWER, PROTEAN, RUIN, SPEED};
use vitae::Power;

/// Powers without a card of their own in the list of arts.
const PLAIN: [Power; 12] = [
    Power::Mend,
    Power::Strength,
    Power::Feed,
    Power::Potence,
    Power::Celerity,
    Power::Fortitude,
    Power::Senses,
    Power::Soul,
    Power::Silence,
    Power::Unseen,
    Power::Feral,
    Power::Hordes,
];

/// One power of a member, known or not.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Craft {
    pub power: Power,
    pub name: &'static str,
    pub icon: &'static str,
    /// The path and the dot that opens it. Blood itself has none.
    pub path: Option<(&'static str, u8)>,
    pub known: bool,
    /// What an unknown power still needs.
    pub needs: Option<String>,
    pub effect: Text,
    pub cost: &'static str,
    pub timing: &'static str,
    /// None works without a roll.
    pub roll: Option<Figure>,
    /// Its chance is the one of the cast alone: somebody still has an answer.
    pub casts: bool,
    /// What the target rolls against it, where Examine tells its traits too.
    /// Atrophy meets Athletics, and that stays a secret.
    pub against: Option<Figure>,
    pub harm: Option<Figure>,
    pub reach: Text,
    pub area: Text,
    pub lasts: &'static str,
    /// Why the hero cannot use it right now.
    pub why: Option<&'static str>,
    pub lit: bool,
}

/// The path and the dot that teach a power.
pub(in crate::gate) fn path(p: Power) -> Option<(usize, u8)> {
    Some(match p {
        Power::Art(a) => a.discipline(),
        Power::Mend | Power::Strength | Power::Feed => return None,
        Power::Potence => (POWER, 1),
        Power::Celerity => (SPEED, 1),
        Power::Fortitude => (FORTITUDE, 1),
        Power::Senses => (AUSPEX, 1),
        Power::Soul => (AUSPEX, 2),
        Power::Silence => (OBFUSCATE, 1),
        Power::Unseen => (OBFUSCATE, 2),
        Power::Feral => (PROTEAN, 2),
        Power::Hordes => (BONE, 3),
    })
}
fn price(p: Power) -> &'static str {
    match p {
        Power::Art(a) => a.price(),
        _ if p.costs_blood() => "1 blood",
        _ => "Free",
    }
}
fn timing(p: Power) -> &'static str {
    match p {
        Power::Art(a) => a.timing(),
        Power::Feed | Power::Hordes => "Action",
        Power::Fortitude => "When hit",
        Power::Silence | Power::Unseen => "Before a fight",
        _ => "Instant",
    }
}
fn effect(p: Power, dots: u8) -> Text {
    match p {
        Power::Art(a) => a.hint().into(),
        Power::Mend => "Heals one bashing or lethal level.".into(),
        Power::Strength => "+1 Strength for this scene, up to 6.".into(),
        Power::Feed => "Land Hold, Clinch or Tackle. Next round, right-click the foe and choose Feed. Drink up to 3 blood.".into(),
        Power::Potence => match dots {
            0 => "Each dot becomes a sure success on Strength rolls.".into(),
            n => format!("{n} Strength dice become sure successes this round.").into(),
        },
        Power::Celerity => "One physical action after the regular turns.".into(),
        Power::Fortitude => match dots {
            0 => "Each dot becomes a sure success on one soak.".into(),
            n => format!("{n} soak dice become sure successes against one hit.").into(),
        },
        Power::Senses => "Doubles the sight range and finds hidden foes.".into(),
        Power::Soul => "+1 or +2 dice on the party’s next attack on a foe.".into(),
        Power::Silence => "Moves without a sound. You remain visible.".into(),
        Power::Unseen => "Passes unseen until you attack or interact.".into(),
        Power::Feral => "Claws deal Strength + 1 aggravated damage.".into(),
        Power::Hordes => "Raises up to 2 bodies to fight for you.".into(),
    }
}
fn metres(n: f32) -> Text {
    format!("{} m", short(n)).into()
}
/// How far it reaches, whom it covers and how long it lasts.
fn span(p: Power) -> (Text, Text, &'static str) {
    use Art::*;
    const SIGHT: Text = Cow::Borrowed("In sight");
    const SELF: Text = Cow::Borrowed("Yourself");
    const ONE: Text = Cow::Borrowed("One foe");
    let crowd = || (SELF, Text::from(format!("Within {} m", short(AROUND))));
    let (reach, area) = match p {
        Power::Mend | Power::Strength | Power::Potence | Power::Celerity => (SELF, SELF),
        Power::Fortitude | Power::Feral | Power::Unseen => (SELF, SELF),
        Power::Senses => (SELF, "Double sight range".into()),
        Power::Silence => (SELF, "Within 7 m".into()),
        Power::Feed => ("In contact".into(), "One vessel".into()),
        Power::Soul => (SIGHT, ONE),
        Power::Hordes => (metres(mortis::RADIUS / METRE), "Up to 2 bodies".into()),
        Power::Art(a) => match a {
            Decay | Atrophy | Dust => (metres(TOUCH), ONE),
            Seal | Familiar => (metres(mortis::RADIUS / METRE), "One body".into()),
            Flame => (format!("{} m for each success", short(YARDS)).into(), ONE),
            Call | Subsume | Awe | Majesty => crowd(),
            Flight => (SELF, "The party".into()),
            Cloak => (
                SELF,
                format!("Companions within {} m", short(AROUND)).into(),
            ),
            Possess => (SELF, "Your raised dead".into()),
            Eyes => (metres(21.), SELF),
            Mask | Vanish | Acid | Meld | WolfForm | Mist => (SELF, SELF),
            Touch | Invade | Exorcise | Gnarl | Whisper | Song | Unleash | Gaze | Charm
            | Summon => (SIGHT, ONE),
        },
    };
    let lasts = match p {
        Power::Mend | Power::Feed => "At once",
        Power::Strength | Power::Feral => "This scene",
        Power::Potence | Power::Celerity => "This round",
        Power::Fortitude => "One hit",
        Power::Senses | Power::Silence => "Until you end it",
        Power::Unseen => "Until you attack or interact",
        Power::Soul => "The next attack",
        Power::Hordes => "Until they fall",
        Power::Art(a) => match a {
            Touch | Seal | Mask | Invade | Subsume => "The next attack",
            Flight | Awe | Call => "2 rounds",
            Vanish | Cloak | Meld => "Until your next action",
            Mist => "Until your next turn",
            Familiar | Possess | Majesty => "This fight",
            Exorcise => "One action",
            Flame => "At once",
            Decay => "This fight",
            Gnarl | Song | Unleash => "2 turns",
            Atrophy | Dust => "2 turns, the limb until healed",
            Acid | Whisper => "This round",
            Eyes | WolfForm => "Until you end it",
            Gaze | Summon => "1 turn",
            Charm => "1 to 2 turns",
        },
    };
    (reach, area, lasts)
}

impl Gate {
    fn caster_of(&self, c: &Campaign, i: usize) -> Caster {
        Caster {
            who: c.party.lead,
            wits: self.units[i].f.wits,
            control: c.vitae().map(|v| v.control.min(v.humanity)),
            humanity: c.vitae().map(|v| v.humanity),
        }
    }
    /// The roll of a power for a member. The target decides some difficulties.
    /// Without one the figure shows the dice alone.
    fn power_roll(
        &self,
        c: &Campaign,
        i: usize,
        p: Power,
        level: u8,
        to: Option<usize>,
    ) -> Option<Figure> {
        let f = self.profile(i);
        let who = c.party.lead;
        // Armed Willpower pays the next roll, but not the reading of a soul and
        // nothing that costs Willpower itself.
        let paid = f.mods.willpower
            && match p {
                Power::Soul => false,
                Power::Art(a) => !a.spends_will(),
                _ => true,
            };
        let one = |fig: Figure| match fig.worth {
            Worth::Dice {
                dice, difficulty, ..
            } if difficulty > 0 => {
                let sure = u8::from(paid && dice > 0);
                let own = odds::Throw {
                    dice,
                    difficulty,
                    sure: sure as i8,
                    bursts: f.mods.exploding,
                    twice: false,
                };
                fig.sure(sure).odds(self.works(i, p, to, own))
            }
            _ => fig,
        };
        let a = match p {
            Power::Soul => {
                return Some(one(
                    Figure::dice(p.label(), |l| Self::soul_in(f, who, l)).fixed(8)
                ));
            }
            Power::Hordes => {
                return Some(one(
                    Figure::dice(p.label(), |l| self.hordes_in(f, who, l)).fixed(8)
                ));
            }
            Power::Art(a) => a,
            _ => return None,
        };
        if a == Art::Exorcise {
            return Some(one(Figure::dice(a.label(), |l| will_in(f, a, l)).fixed(6)));
        }
        if matches!(a.discipline().0, FLAMES | RUIN) {
            let roll = Figure::dice(a.label(), |l| will_in(f, a, l));
            return Some(one(roll.at(|l| casting_in(level, l))));
        }
        // Any foe stands in for a missing target. Its difficulty is not shown.
        let pool = self.pool_by(self.caster_of(c, i), a, to.or(Some(HERO)))?;
        if a == Art::Majesty {
            // Works without a roll and sets how hard the foes are pressed.
            return None;
        }
        let roll = Figure::dice(a.label(), |l| pool.dice_in(f, a, l));
        let varies = matches!(
            a,
            Art::Gaze | Art::Charm | Art::Summon | Art::Whisper | Art::Invade
        );
        Some(if varies && to.is_none() {
            roll.open("The target decides the difficulty.")
        } else {
            one(roll.fixed(pool.4))
        })
    }
    /// The chance that a power does something. What stands against it counts as
    /// soon as somebody is there. Without anybody it is the cast alone.
    fn works(&self, i: usize, p: Power, to: Option<usize>, own: odds::Throw) -> f32 {
        let cast = odds::reaches(own, 1);
        let foe = |k: usize, dice, difficulty| odds::Throw {
            dice,
            difficulty,
            sure: 0,
            bursts: self.units[k].f.mods.exploding,
            twice: false,
        };
        let (Power::Art(a), Some(k)) = (p, to.or_else(|| self.watcher_of(i, p))) else {
            return cast;
        };
        match a {
            Art::Exorcise => odds::beats(own, foe(k, self.units[k].resolve_dots(), 6)),
            Art::Atrophy | Art::Dust => {
                let [(_, stamina), (_, skill)] = self.withstand(k, a);
                let answer = foe(k, stamina + skill, 8);
                if a == Art::Dust {
                    odds::beats(own, answer)
                } else {
                    cast * (1. - odds::reaches(answer, 3))
                }
            }
            Art::Flame => {
                // It has to reach the foe first. Then it is thrown, with
                // Perception 3 and Alertness 2.
                let far = (self.range(k) / (YARDS * METRE)).ceil().max(1.);
                let hurl = odds::Throw {
                    dice: self.profile(i).pool_for(5, false),
                    difficulty: 6,
                    sure: 0,
                    ..own
                };
                odds::reaches(own, far as usize) * odds::reaches(hurl, 1)
            }
            Art::Vanish | Art::Cloak => {
                let (wits, alert) = self.watch_traits(k);
                odds::beats(
                    own,
                    foe(k, self.profile(k).pool_for(wits + alert, false), 6),
                )
            }
            _ => cast,
        }
    }
    /// The foe who would notice that the leader vanishes, as far as the last
    /// picture has seen.
    fn watcher_of(&self, i: usize, p: Power) -> Option<usize> {
        let near = self.hud.world.around.as_ref()?;
        (i == HERO && matches!(p, Power::Art(Art::Vanish | Art::Cloak)))
            .then(|| self.watcher(&near.foes))?
    }
    fn craft_on(&self, c: &Campaign, i: usize, p: Power) -> Craft {
        let at = path(p);
        let have = at.map_or(0, |(slot, _)| c.has_dots(slot));
        let needs = match at {
            Some((slot, dot)) => c.power_need(slot, dot),
            None if c.vitae().is_none() => Some("Only Cainites can use blood.".into()),
            None => None,
        };
        let known = needs.is_none();
        let level = match p {
            Power::Art(Art::Flame) if i == HERO => self.casting_level(Art::Flame),
            Power::Art(Art::Flame) => have.clamp(1, 5),
            _ => at.map_or(0, |(_, dot)| dot),
        };
        let aimed = match p {
            Power::Art(a) => a.aimed(),
            _ => p == Power::Soul,
        };
        let to = self
            .focus_foe()
            .filter(|_| i == HERO && aimed)
            .filter(|&k| k < self.units.len());
        let against = to.and_then(|k| {
            let (name, traits, hard) = match p {
                Power::Art(Art::Exorcise) => {
                    let n = self.units[k].resolve_dots();
                    ("Willpower", [("Willpower", n), ("", 0)], 6)
                }
                Power::Art(a @ Art::Dust) => ("Stamina and Courage", self.withstand(k, a), 8),
                _ => return None,
            };
            let roll = Figure::dice(name, |l| {
                let mut t = Tally::new(l);
                for (name, n) in traits {
                    t.add(name, n);
                }
                t.total()
            });
            Some(roll.fixed(hard))
        });
        let harm = (p == Power::Art(Art::Flame)).then(|| {
            let (n, hard) = Self::flame_scale(level);
            let kind = to.map_or(Damage::Aggravated, |k| Self::burn_type(self.units[k].f));
            let worth = Worth::Damage {
                dice: 0,
                sure: n,
                kind,
            };
            Figure::new(
                "Fire",
                worth,
                vec![Part {
                    name: "Power level",
                    n: n.into(),
                }],
            )
            .note(format!("Only Fortitude soaks it, at difficulty {hard}."))
        });
        let (reach, mut area, lasts) = span(p);
        if p == Power::Art(Art::Cloak) {
            // Each dot of Stealth covers one more. The caster counts as well.
            let pool = self.pool_by(self.caster_of(c, i), Art::Cloak, None);
            let most = pool.map_or(0, |pool| usize::from(pool.3));
            let n = most.min(self.team().saturating_sub(1));
            area = match n {
                0 => "Yourself".into(),
                1 => format!("You and 1 companion within {} m", short(AROUND)).into(),
                n => format!("You and {n} companions within {} m", short(AROUND)).into(),
            };
        }
        let casts = match p {
            Power::Art(Art::Exorcise | Art::Atrophy | Art::Dust | Art::Flame) => to.is_none(),
            Power::Art(Art::Vanish | Art::Cloak) => self.watcher_of(i, p).is_none(),
            _ => false,
        };
        Craft {
            power: p,
            name: p.label(),
            icon: p.icon(),
            path: at.map(|(slot, dot)| (training::lesson_name(slot), dot)),
            known,
            needs,
            effect: if p == Power::Feed && self.phase == Phase::Explore {
                if self.nearest_vessel().is_some() {
                    format!(
                        "Walk to the nearest vessel and choose how much to drink. {}",
                        self.blood_tip(p).join(" ")
                    )
                    .into()
                } else {
                    "Find a vessel. In combat, land Hold, Clinch or Tackle. Next round, right-click the foe and choose Feed.".into()
                }
            } else {
                effect(p, have)
            },
            cost: price(p),
            timing: timing(p),
            roll: self.power_roll(c, i, p, level, to),
            casts,
            against,
            harm,
            reach,
            area,
            lasts,
            why: if i == HERO && known {
                self.blood_reason(p)
            } else {
                None
            },
            lit: i == HERO && self.power_lit(p),
        }
    }
    pub(in crate::gate) fn craft(&self, i: usize, p: Power) -> Craft {
        self.craft_on(&self.sheet_of(i), i, p)
    }
    /// Known powers first, each group by path and dot. Paths that this member
    /// cannot learn at all stay out.
    pub(in crate::gate) fn crafts(&self, i: usize) -> Vec<Craft> {
        let c = self.sheet_of(i);
        let mut all: Vec<_> = PLAIN
            .into_iter()
            .chain(Art::ALL.iter().map(|&a| Power::Art(a)))
            .filter(|&p| match path(p) {
                None => c.vitae().is_some(),
                Some((slot, _)) => c.has_dots(slot) > 0 || c.vitae().is_some() && c.opens(slot),
            })
            .map(|p| self.craft_on(&c, i, p))
            .collect();
        all.sort_by_key(|k| (!k.known, path(k.power).unwrap_or((0, 0))));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_power_tells_its_dots_dice_reach_and_price() {
        let mut g = proof::company();
        proof::embrace(&mut g);
        let mut rolls = 0;
        for i in 0..g.team() {
            let all = g.crafts(i);
            assert!(all.len() >= PLAIN.len(), "{}", all.len());
            for k in &all {
                assert_eq!(k.known, k.needs.is_none());
                for text in [
                    k.name, k.cost, k.timing, k.lasts, &k.effect, &k.reach, &k.area,
                ] {
                    assert!(!text.is_empty(), "{:?}", k.power);
                }
                for f in [&k.roll, &k.against, &k.harm].into_iter().flatten() {
                    proof::sound(f);
                    rolls += 1;
                }
            }
        }
        assert!(rolls > 40, "{rolls}");
        // The hint of the old card names the same metres.
        for (a, m) in [
            (Art::Eyes, "21 m"),
            (Art::Call, "10 m"),
            (Art::Flame, "9 m"),
        ] {
            let (reach, area, _) = span(Power::Art(a));
            let digits = m.trim_end_matches(" m");
            assert!(a.hint().contains(m));
            assert!(format!("{reach} {area}").contains(digits));
        }
        // The roll of the hero is the pool of the cast.
        g.campaign.journey.story.hex.tome = true;
        let flame = g.craft(HERO, Power::Art(Art::Flame));
        let Worth::Dice {
            dice, difficulty, ..
        } = flame.roll.unwrap().worth
        else {
            panic!()
        };
        assert_eq!(difficulty, 3 + g.casting_level(Art::Flame));
        assert_eq!(dice, will_in(g.profile(HERO), Art::Flame, &mut ()));
        let raise = g.craft(HERO, Power::Hordes).roll.unwrap();
        assert_eq!(raise.worth.total(), f32::from(g.hordes_pool().0));
    }
}
