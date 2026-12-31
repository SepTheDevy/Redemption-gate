//! DA20 pp.217–218, 236, 252, 268, 284, 297, 357. V20 pp.171, 214.
//! The party keeps control. Dominate and fear cost position or dice, never a
//! player's entire turn. Only the Beast takes one, see [`frenzy`]. One point of
//! Will can end any one effect.
use super::*;

/// A choice with no dice is not an action. This preparation consumes
/// neither the blood point nor the combat random stream.
pub(super) enum Casting {
    Immediate,
    Roll {
        pool: u8,
        difficulty: u8,
        source: String,
    },
}

impl Gate {
    pub(in crate::gate) fn binding_hint(&self) -> String {
        if self.can_plan(Plan::Will) {
            format!(
                "Break free   /   1 Willpower   [{}]",
                self.keys.hint(Bind::Spend)
            )
        } else {
            "Bound   /   Act in place or end the turn".into()
        }
    }

    fn affect(&mut self, art: Gift, dice: u8) -> String {
        let hero = &mut self.units[HERO];
        let left = 1 + u8::from(hero.acted);
        let name = hero.name().to_owned();
        let m = hero.hostile_mut();
        let spell = Spell {
            art,
            dice: dice.clamp(1, 2),
            left,
        };
        m.spell = Some(spell);
        m.gaze_faced |= art == Gaze;
        m.protection = left + 1;
        format!("{name}   /   {}", spell.effect())
    }
    pub(in crate::gate) fn release_spell(&mut self, why: &str) {
        if let Some(s) = self.units[HERO].hostile_mut().spell.take() {
            self.spell_cue(HERO, None, spells::Sign::Release, true, false);
            self.log(format!(
                "{}   /   {} ends   /   {why}",
                self.hero().name(),
                s.art.label()
            ));
        }
    }

    pub(super) fn prepare_gift(&self, i: usize, g: Gift) -> Option<Casting> {
        if g.quick() || matches!(g, Gaze | Shape) {
            return Some(Casting::Immediate);
        }
        let foe = &self.units[i];
        let f = self.profile(i);
        let rating = foe.resolve_dots();
        let elder = foe.unyielding();
        let faculty = if elder { 4 } else { 3 };
        let skill = if elder { 3 } else { 2 };
        let v = self.campaign.vitae()?;
        let roll = |x: &str, n: u8, y: &str, m: u8, d| {
            (n + m, d, dice::pool(f, format!("{x} {n} + {y} {m}"), false))
        };
        let (n, d, source) = match g {
            Read => roll("Perception", 3, "Empathy", skill, 8),
            Rigor => roll("Intelligence", faculty, "Medicine", skill, 7),
            Wisp => roll("Charisma", faculty, "Occult", skill, 5),
            Command => roll(
                "Manipulation",
                faculty,
                "Intimidation",
                skill,
                (self.campaign.willpower + 1).clamp(3, 9),
            ),
            Fear => roll(
                "Charisma",
                faculty,
                "Intimidation",
                skill,
                (self.hero().f.wits + v.courage).clamp(3, 10),
            ),
            Awe => roll("Charisma", faculty, "Performance", skill, 7),
            Call => roll("Charisma", faculty, "Survival", skill, 6),
            Bone => roll("Strength", f.strength, "Body Crafts", 3, 7),
            Rage => roll("Manipulation", faculty, "Self-Control", 3, 8),
            Flame => {
                let (per, alert) = foe.role.ambush_traits();
                if f.pool_for(per + alert, false) == 0 {
                    return None;
                }
                (rating, foe.flame_rank() + 3, format!("Willpower {rating}"))
            }
            Theft => (rating, 7, format!("Willpower {rating}")),
            _ => return None,
        };
        // There is little mind left to master in a frenzy.
        let wild = matches!(g, Command | Fear | Awe) && self.ridden(HERO);
        let d = if wild { (d + 2).min(10) } else { d };
        let pool = if matches!(g, Flame | Theft) {
            n
        } else {
            f.pool_for(n, false)
        };
        (pool > 0).then_some(Casting::Roll {
            pool,
            difficulty: d,
            source,
        })
    }
    pub(super) fn hostile_cast(&mut self, i: usize, g: Gift, cast: Casting) {
        let name = self.units[i].name().to_owned();
        let hero = self.hero().name().to_owned();
        let Casting::Roll {
            pool,
            difficulty: d,
            source,
        } = cast
        else {
            self.gift_cue(i, g, true, false);
            if g == Gaze {
                let why = self.affect(g, 1);
                self.message(format!("{name}   /   {}   /   {why}", g.label()));
            } else if g == Shape {
                self.message(format!(
                    "{name}   /   Wolf Form   /   1 blood   /   Aggravated claws"
                ));
            }
            return;
        };
        let r = self.action_roll(i, pool, d);
        let s = r.successes;
        let mut result = if s == 0 { "Failed" } else { "Success" };
        let mut paid = if g.cost() > 0 {
            "1 blood"
        } else if g == Rigor {
            "1 Willpower"
        } else {
            "No blood spent"
        };
        let detail = match g {
            Flame => {
                let rank = self.units[i].flame_rank();
                let short = self.range(i) > f32::from(s) * 9.144 * METRE;
                let why = if r.botch {
                    self.queue_burn(i, i, 1);
                    "Backfire"
                } else if s == 0 {
                    "Failed"
                } else if short {
                    "Flame falls short"
                } else {
                    "Flame released"
                };
                self.record_test(i, g.label(), &r, d, source, &format!("1 blood   /   {why}"));
                self.trace(format!(
                    "{name}   /   {} {rank}   /   1 blood   /   {}   /   {why}",
                    g.label(),
                    dice::action(&r, d)
                ));
                if s > 0 && !short {
                    self.throw_flame(i, HERO, rank);
                } else {
                    self.gift_cue(i, g, false, false);
                }
                return;
            }
            _ if s == 0 => "No effect".into(),
            Read => {
                let bonus = if s >= 3 { 2 } else { 1 };
                self.units[i].hostile_mut().precision = bonus;
                format!("Sees an opening   /   +{bonus} on next attack")
            }
            Wisp => {
                // DA20 p.285. In the campaign the party is already
                // undead. Let the light distract, never compel movement.
                let save = self.action_roll(HERO, 6, 4);
                self.gift_cue(i, g, save.successes <= s, false);
                let why = if save.successes > s {
                    result = "Resisted";
                    "The light fades".to_owned()
                } else {
                    self.affect(g, 1)
                };
                self.opposed(
                    g.label(),
                    (i, &r, d, source),
                    (HERO, &save, 4, "Willpower 6".into()),
                    result,
                    &format!("1 blood   /   {why}"),
                );
                self.note = format!("{}   /   {why}", g.label());
                self.trace(format!(
                    "{name}   /   Summon Wisp   /   {}   /   {hero} resists   /   {}   /   {why}",
                    dice::action(&r, d),
                    dice::action(&save, 4)
                ));
                return;
            }
            Rigor => {
                // V20's escape test, then DA20's physical action penalty.
                // Cap at one affected turn, even on a large roll.
                let save = self.action_roll(HERO, 6, 7);
                self.gift_cue(i, g, save.successes < 2, false);
                let why = if save.successes >= 2 {
                    self.units[HERO].hostile_mut().protection = 2;
                    result = "Resisted";
                    "Free to move and spend blood".to_owned()
                } else {
                    self.affect(g, s)
                };
                self.opposed(
                    g.label(),
                    (i, &r, d, source),
                    (HERO, &save, 7, "Willpower 6".into()),
                    result,
                    &format!("1 Willpower   /   {why}"),
                );
                self.note = format!("{}   /   {why}", g.label());
                self.trace(format!(
                    "{name}   /   Rigor Mortis   /   {}   /   {hero} resists   /   {}   /   {why}",
                    dice::action(&r, d),
                    dice::action(&save, 7)
                ));
                return;
            }
            Command | Fear | Awe | Call | Rage => self.affect(g, s),
            Bone => {
                let n = s.min(2);
                self.units[i].hostile_mut().bone = n;
                format!("Bone talons   /   +{n} damage dice")
            }
            Theft => {
                let taken = s.min(2).min(self.campaign.vitae().unwrap().pool);
                self.campaign.journey.vitae.as_mut().unwrap().pool -= taken;
                let u = &mut self.units[i];
                u.blood = u.blood.saturating_add(taken).min(u.role.reserve());
                format!("{hero} loses {taken} blood")
            }
            _ => unreachable!(),
        };
        if g == Command {
            paid = "Halt";
        }
        self.gift_cue(i, g, s > 0, false);
        let note = format!("{paid}   /   {detail}");
        self.record_test(i, g.label(), &r, d, source, &note);
        self.trace(format!(
            "{name}   /   {}   /   {}   /   {note}",
            g.label(),
            dice::action(&r, d)
        ));
        self.note = format!("{}   /   {detail}", g.label());
    }
}
