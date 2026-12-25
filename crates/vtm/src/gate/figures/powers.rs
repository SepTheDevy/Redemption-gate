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
    /// What the target rolls against it.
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
        Power::Silence | Power::Unseen => "Before combat",
        _ => "Instant",
    }
}
fn effect(p: Power, dots: u8) -> Text {
    match p {
        Power::Art(a) => a.hint().into(),
        Power::Mend => "Heals one bashing or lethal level.".into(),
        Power::Strength => "+1 Strength for this scene, up to 6.".into(),
        Power::Feed => "Drink up to 3 blood from a held foe or a willing vessel.".into(),
        Power::Potence => match dots {
            0 => "Each dot becomes a sure success on Strength rolls.".into(),
            n => format!("{n} Strength dice become sure successes this round.").into(),
        },
        Power::Celerity => "One physical action after the regular turns.".into(),
        Power::Fortitude => match dots {
            0 => "Each dot becomes a sure success on one soak.".into(),
            n => format!("{n} soak dice become sure successes against one hit.").into(),
        },
        Power::Senses => "Doubles the sight range and finds hidden enemies.".into(),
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
        Power::Hordes => (metres(6.), "Up to 2 bodies".into()),
        Power::Art(a) => match a {
            Decay | Atrophy | Dust => (metres(TOUCH), ONE),
            Seal | Familiar => (metres(6.), "One body".into()),
            Flame => (format!("{} m for each success", short(YARDS)).into(), ONE),
            Call | Subsume | Awe | Majesty => crowd(),
            Flight | Cloak => (SELF, "The party".into()),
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
            Gnarl | Song | Atrophy | Dust | Unleash => "2 turns",
            Acid | Whisper => "This round",
            Eyes | WolfForm => "Until you end it",
            Gaze | Charm | Summon => "1 to 2 turns",
        },
    };
    (reach, area, lasts)
}

impl Gate {
    fn caster_of(&self, c: &Campaign, i: usize) -> Caster {
        Caster {
            who: c.party.lead,
            wits: self.units[i].f.wits,
            control: c.vitae().map(|v| v.control),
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
        let one = |fig: Figure| match fig.worth {
            Worth::Dice {
                dice, difficulty, ..
            } if difficulty > 0 => fig.odds(odds::chance(dice, difficulty)),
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
        let against = to.filter(|_| p == Power::Art(Art::Exorcise)).map(|k| {
            Figure::dice("Willpower", |l| {
                let n = self.units[k].resolve_dots();
                Tally::new(l).add("Willpower", n).total()
            })
            .fixed(6)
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
        let (reach, area, lasts) = span(p);
        Craft {
            power: p,
            name: p.label(),
            icon: p.icon(),
            path: at.map(|(slot, dot)| (training::lesson_name(slot), dot)),
            known,
            needs,
            effect: effect(p, have),
            cost: price(p),
            timing: timing(p),
            roll: self.power_roll(c, i, p, level, to),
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
