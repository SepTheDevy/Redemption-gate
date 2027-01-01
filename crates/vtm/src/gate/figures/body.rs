//! The character itself: traits, health, will, blood, soak and speed.
use super::*;
use training::*;

/// How far a sheet has become a fighter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Stage {
    Born,
    Trained,
    Blooded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Trait {
    Strength,
    Dexterity,
    Stamina,
    Wits,
    Melee,
    Brawl,
    Athletics,
    Archery,
    Firearms,
}
impl Trait {
    pub const ATTRIBUTES: [Self; 4] = [Self::Strength, Self::Dexterity, Self::Stamina, Self::Wits];
    pub const ABILITIES: [Self; 5] = [
        Self::Melee,
        Self::Brawl,
        Self::Athletics,
        Self::Archery,
        Self::Firearms,
    ];
    /// The slot of its lesson. The names are the same as in training.
    pub fn slot(self) -> usize {
        match self {
            Self::Melee => 0,
            Self::Archery => 1,
            Self::Brawl => 2,
            Self::Athletics => 3,
            Self::Firearms => FIREARMS,
            Self::Strength => 5,
            Self::Dexterity => 6,
            Self::Stamina => 7,
            Self::Wits => 8,
        }
    }
    pub fn of(self, f: &Fighter) -> u8 {
        match self {
            Self::Strength => f.strength,
            Self::Dexterity => f.dex,
            Self::Stamina => f.stamina,
            Self::Wits => f.wits,
            Self::Melee => f.skill,
            Self::Brawl => f.brawl,
            Self::Athletics => f.athletics,
            Self::Archery => f.archery,
            Self::Firearms => f.mods.firearms,
        }
    }
    fn gear(self) -> Option<Slot> {
        match self {
            Self::Melee => Some(Slot::Hands),
            Self::Wits => Some(Slot::Neck),
            Self::Archery => Some(Slot::Ring),
            _ => None,
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            Self::Strength => "Damage in close combat, holds and what you can carry.",
            Self::Dexterity => "Attacks, defenses, initiative and distance.",
            Self::Stamina => "Dice that soak damage.",
            Self::Wits => "Who acts first, and noticing hidden foes.",
            Self::Melee => "Attack and parry with a weapon in hand.",
            Self::Brawl => "Fists, kicks, holds and blocks.",
            Self::Athletics => "Dodge and throw.",
            Self::Archery => "Bows and crossbows.",
            Self::Firearms => "Guns.",
        }
    }
}

/// One health box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct HealthBox {
    /// The name of the wound level once this box is filled.
    pub name: &'static str,
    /// Dice lost once this box is filled.
    pub penalty: u8,
    pub filled: Option<Damage>,
}

/// A Discipline with its dots.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Discipline {
    pub slot: usize,
    pub icon: &'static str,
    pub dots: Figure,
    /// Dice that worn items add to or take from its rolls.
    pub gear: i8,
}

impl Gate {
    /// The sheet of a member. Only the hero's is at hand without a copy.
    pub(in crate::gate) fn sheet_of(&self, i: usize) -> Cow<'_, Campaign> {
        match i {
            HERO => Cow::Borrowed(&self.campaign),
            _ => Cow::Owned(self.campaign.sheet(i)),
        }
    }
    pub(in crate::gate) fn trait_figure(&self, i: usize, t: Trait) -> Figure {
        self.trait_on(&self.sheet_of(i), i, t)
    }
    /// The same with a sheet the caller already has. Copying one is not free.
    pub(in crate::gate) fn trait_on(&self, c: &Campaign, i: usize, t: Trait) -> Figure {
        let stages = |bag: &inventory::Bag, sick: bool| {
            let mut seen = [0i32; 3];
            Self::fighter_stages(c, bag, 0, sick, &mut |s, f| {
                seen[s as usize] = t.of(f).into();
            });
            seen
        };
        let [born, ..] = stages(&inventory::Bag::empty(), false);
        let [worn, ..] = stages(&c.bag, false);
        let [sick, trained, blooded] = stages(&c.bag, c.infected);
        let live = self.profile(i);
        let mut parts = vec![Reason {
            name: "Natural".into(),
            n: born as f32,
        }];
        let mut more = |name: Text, n: i32| {
            if n != 0 {
                parts.push(Reason { name, n: n as f32 });
            }
        };
        more("Training".into(), trained - sick);
        let item = t.gear().and_then(|s| c.bag.get(s));
        more(item.map_or("Gear", Item::name).into(), worn - born);
        more("Blood".into(), blooded - trained);
        more("Fever".into(), sick - worn);
        let mut rest = i32::from(t.of(&live)) - blooded;
        if t == Trait::Dexterity {
            for &cause in Cause::ALL {
                if cause.field() == vtm_game::rpg::dark_ages::Field::Dexterity {
                    let n = i32::from(live.mods.causes.get(cause));
                    rest -= n;
                    more(cause.label().into(), n);
                }
            }
        }
        more(vtm_game::rpg::dark_ages::UNKNOWN.into(), rest);
        parts.retain(|p| p.n != 0.);
        Figure {
            parts,
            ..Figure::new(
                lesson_name(t.slot()),
                Worth::Count(t.of(&live).into()),
                Vec::new(),
            )
        }
        .note(t.note())
    }
    /// What the campaign takes for granted in everybody of the company.
    pub(in crate::gate) fn fixed_traits() -> [Figure; 3] {
        let fixed = |name, n: u8, note: &'static str| Figure::count(name, |_| n.into()).note(note);
        let (perception, alertness) = Role::Hero.ambush_traits();
        [
            fixed(
                "Perception",
                perception,
                "Noticing hidden foes and reading souls.",
            ),
            fixed("Alertness", alertness, "Noticing hidden foes."),
            fixed("Stealth", tactics::STEALTH, "Hiding and ambushes."),
        ]
    }
    pub(in crate::gate) fn virtues(&self, i: usize) -> Vec<Figure> {
        let c = self.sheet_of(i);
        let Some(v) = c.vitae() else {
            return Vec::new();
        };
        let (natural, learned) = c.dot_sources(VIRTUE);
        let plain = |name, n: u8, note: &'static str| Figure::count(name, |_| n.into()).note(note);
        vec![
            Figure::count("Conscience", |l| {
                Tally::new(l)
                    .add("Natural", natural)
                    .add("Training", learned)
                    .count()
            })
            .note("Regret that keeps your Humanity."),
            plain("Self-control", v.control, "Holding back the hungry Beast."),
            plain("Courage", v.courage, "Standing against fire and fear."),
            Figure::count("Humanity", |_| v.humanity.into()).note(self.road_note(&c)),
        ]
    }
    /// What Humanity means now, and the last deeds that weighed on it.
    fn road_note(&self, c: &Campaign) -> String {
        let mut told = c.road_words();
        let all = c.road_history();
        told.extend(all.into_iter().rev().take(3).rev());
        told.join("\n")
    }
    pub(in crate::gate) fn disciplines(&self, i: usize) -> Vec<Discipline> {
        let c = self.sheet_of(i);
        let live = self.profile(i);
        c.discipline_list()
            .into_iter()
            .map(|(slot, name, icon, dots)| {
                let (natural, learned) = c.dot_sources(slot);
                let used = match slot {
                    SPEED => dots.saturating_sub(live.celerity),
                    _ => 0,
                };
                let gear = discipline::focus(live, slot);
                let note = match (slot, gear) {
                    (POWER, _) if live.mods.active_potence => {
                        "Awake. Its dice are sure successes this round.".into()
                    }
                    (POWER | SPEED | FORTITUDE, _) => known(slot, dots).swap_remove(0).into(),
                    (_, 0) => Text::from("Dots open powers and add up over time."),
                    (_, n) => format!("Equipment changes its rolls by {n:+} dice.").into(),
                };
                Discipline {
                    slot,
                    icon,
                    dots: Figure::count(name, |l| {
                        Tally::new(l)
                            .add("Natural", natural)
                            .add("Training", learned)
                            .less("Spent on late actions", used)
                            .count()
                    })
                    .note(note),
                    gear,
                }
            })
            .collect()
    }

    pub(in crate::gate) fn health_boxes(&self, i: usize) -> Vec<HealthBox> {
        let f = self.profile(i);
        let deadly = f.wounds.saturating_sub(f.bashing);
        (0..f.health())
            .map(|n| {
                let mut hurt = f;
                hurt.wounds = n + 1;
                hurt.bashing = 0;
                hurt.mods.ignore_pain = false;
                HealthBox {
                    name: hurt.wound(),
                    penalty: hurt.penalty(),
                    filled: match n {
                        _ if n < f.aggravated => Some(Damage::Aggravated),
                        _ if n < deadly => Some(Damage::Lethal),
                        _ if n < f.wounds => Some(Damage::Bashing),
                        _ => None,
                    },
                }
            })
            .collect()
    }
    pub(in crate::gate) fn health_figure(&self, i: usize) -> Figure {
        let f = self.profile(i);
        let most = f.health();
        let deadly = f.wounds.saturating_sub(f.bashing);
        let mut book = Vec::new();
        let now = Tally::new(&mut book)
            .add("Healthy", most)
            .less("Bashing", f.bashing)
            .less("Lethal", deadly.saturating_sub(f.aggravated))
            .less("Aggravated", f.aggravated.min(deadly))
            .total();
        let note = match f.penalty() {
            _ if !f.conscious() => "Unconscious.".into(),
            0 if f.wounds > 0 && f.mods.ignore_pain => "The pain is ignored for now.".into(),
            0 => Text::from("Wounds take no dice yet."),
            1 => "Wounds take 1 die from every roll.".into(),
            n => format!("Wounds take {n} dice from every roll.").into(),
        };
        let track = match (f.track.levels(), f.double_health) {
            (7, false) => {
                "Seven wound levels are standard. Soak can stop damage before it marks a level."
                    .into()
            }
            (7, true) => "Seven wound levels, two boxes each. Soak can stop damage first.".into(),
            (levels, _) => {
                format!("This creature has {levels} wound levels instead of the usual seven.")
            }
        };
        Figure::new("Health", Worth::Left { now, most }, book).note(format!("{note} {track}"))
    }
    pub(in crate::gate) fn willpower_figure(&self, i: usize) -> Figure {
        let now = self.resolve_left(i);
        let most = campaign::resolve();
        let book = |l: &mut Vec<Part>| {
            Tally::new(l)
                .add("Rating", most)
                .less("Spent", most.saturating_sub(now))
                .total()
        };
        let mut parts = Vec::new();
        let now = book(&mut parts);
        Figure::new("Willpower", Worth::Left { now, most }, parts)
            .note("One point adds a sure success to your rolls.")
    }
    /// Blood pool, what may still be spent this turn, and the generation.
    pub(in crate::gate) fn blood_figures(&self, i: usize) -> Vec<Figure> {
        let c = self.sheet_of(i);
        let Some(v) = c.vitae() else {
            return Vec::new();
        };
        let (most, limit) = v.limits();
        let mut book = Vec::new();
        let now = Tally::new(&mut book)
            .add("Full pool", most)
            .less("Spent", most.saturating_sub(v.pool))
            .total();
        let left = v.allowance();
        let free = limit.saturating_sub(v.spent);
        vec![
            Figure::new("Blood", Worth::Left { now, most }, book)
                .note("Drink from the living to refill it."),
            Figure::count("Blood this turn", |l| {
                l.note("Limit per turn", limit.into());
                l.note("Already spent", -f32::from(limit - free));
                l.note("Not enough blood", -f32::from(free - left));
                left.into()
            })
            .note("Your generation sets the limit."),
            Figure::count("Generation", |_| v.generation.into())
                .note("Closer to Caine means more blood at once."),
        ]
    }
    pub(in crate::gate) fn soak_figure(&self, i: usize, kind: Damage) -> Figure {
        soak(self.profile(i), kind)
    }
    pub(in crate::gate) fn initiative_figure(&self, i: usize) -> Figure {
        Figure::count("Initiative", |l| self.tempo(i, 0, l).0.into())
            .note("Plus one ten-sided die. The highest acts first.")
    }
    /// Walking beside an action, and running instead of one.
    pub(in crate::gate) fn stride_figures(&self, i: usize) -> [Figure; 2] {
        [
            Figure::metres("Move", |l| self.walk_metres_in(i, l)).note("Beside an action."),
            Figure::metres("Run", |l| {
                let walk = self.walk_metres_in(i, l);
                l.note("No other action", walk);
                walk + walk
            })
            .note("Takes the whole turn."),
        ]
    }
    pub(in crate::gate) fn load_figure(&self, i: usize) -> Figure {
        limit(&self.sheet_of(i))
    }
}

/// The soak of any fighter against a plain blow.
pub(super) fn soak(f: Fighter, kind: Damage) -> Figure {
    let (name, note) = match kind {
        Damage::Bashing => (
            "Soak bashing",
            "Fists, falls and clubs. Each success stops one wound.",
        ),
        Damage::Lethal => (
            "Soak lethal",
            "Blades and arrows. Each success stops one wound.",
        ),
        Damage::Aggravated => (
            "Soak claws",
            "Claws and fangs. Fire and sun ignore armour: only Fortitude soaks them.",
        ),
    };
    let plain = Attack::Strike;
    Figure::dice(name, |l| f.soak_in(kind, 0, false, l))
        .fixed(plain.soak_difficulty(f))
        .sure(plain.sure_soak(f))
        .note(note)
}
/// What a sheet can carry before weight slows it down.
pub(super) fn limit(c: &Campaign) -> Figure {
    let most = c.capacity() as f32 / 10.;
    let mut parts = Vec::new();
    parts.note("Strength, 10 kg for each dot", most);
    let now = c.bag.weight();
    Figure::new("Carried weight", Worth::Kilos { now, most }, parts).note(if now > most {
        "Too much. You walk less and every roll is harder."
    } else {
        "More than this slows you down."
    })
}
