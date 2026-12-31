//! What the sheet shows, read from the rules in one go and kept while it
//! stays true. Drawing and tooltips only read it.
use super::*;
use crate::gate::{
    Attack, Campaign, Fighter, FireMode, HERO, Lasts,
    figures::{
        Figure, Worth,
        body::{Discipline, HealthBox, Trait},
        growth::{Growth, Lesson, Standing, StudyPlan},
        known::Condition,
    },
    humanity::HUMANITY,
    training::{self, BOOKS, VIRTUE, chapter},
    vitae::Vitae,
};
use vtm_game::rpg::dark_ages::{Damage, Defense};

/// Lines without a lesson have numbers above the lesson slots.
pub(super) const FIXED: u32 = 100;
pub(super) const VIRTUES: u32 = 110;
pub(super) const HEALTH: u32 = 120;
pub(super) const BLOOD: u32 = 121;
pub(super) const WILL: u32 = 122;
pub(super) const ABOUT: u32 = 123;
pub(super) const STATES: u32 = 130;
pub(super) const FIGHT: u32 = 140;
pub(super) const EXPERIENCE: u32 = 150;

/// The dots of a line: of his own, lent by blood or gear, lost to fever or
/// spent, and the one that is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pips {
    pub own: u8,
    pub more: u8,
    pub lost: u8,
    pub chosen: u8,
}
impl Pips {
    fn of(f: &Figure) -> Self {
        let now = match f.worth {
            Worth::Count(n) => n.clamp(0, 20) as u8,
            _ => 0,
        };
        let own: f32 = f
            .parts
            .iter()
            .filter(|p| p.name == "Natural" || p.name == "Training")
            .map(|p| p.n)
            .sum();
        let own = if own > 0. { own as u8 } else { now };
        Self {
            own: own.min(now),
            more: now.saturating_sub(own),
            lost: own.saturating_sub(now),
            chosen: 0,
        }
    }
    pub fn shown(self) -> u8 {
        self.own + self.more + self.lost + self.chosen
    }
}

pub(super) struct Entry {
    pub key: u32,
    pub kind: &'static str,
    pub name: String,
    pub figure: Figure,
    pub pips: Pips,
    /// Instead of dots, for a rating out of ten.
    pub word: Option<String>,
}

pub(super) struct Group {
    pub title: &'static str,
    pub note: &'static str,
    pub lines: Vec<Entry>,
}

/// A number that counts in a fight, shown large.
pub(super) struct Value {
    pub name: &'static str,
    pub text: String,
    pub figure: Figure,
}

pub(super) struct Mark {
    pub slot: usize,
    pub text: String,
    pub price: u32,
}

#[derive(Default)]
pub(super) struct View {
    pub health: Vec<HealthBox>,
    pub health_figure: Option<Figure>,
    /// Two halves to a box: one for each level.
    pub halves: bool,
    pub wound: String,
    /// Levels that a day of sleep can heal here, with the blood they cost.
    pub heal: Vec<(u8, u8)>,
    pub heal_note: String,
    pub blood: Vec<Figure>,
    pub will: Option<Figure>,
    pub about: Vec<(&'static str, String)>,
    pub states: Vec<Condition>,
    pub columns: [Vec<Group>; 2],
    pub fight: Vec<Value>,
    pub lessons: Vec<Lesson>,
    pub marks: Vec<Mark>,
    pub xp: u32,
    pub left: u32,
    /// The book of the story and where the experience came from.
    pub story: Vec<String>,
    /// Why nothing can be confirmed here.
    pub why: Option<&'static str>,
    pub chapter: bool,
}
impl View {
    pub fn lesson(&self, slot: u32) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.slot == slot as usize)
    }
    pub fn entry(&self, key: u32) -> Option<&Entry> {
        self.columns
            .iter()
            .flatten()
            .flat_map(|g| &g.lines)
            .find(|e| e.key == key)
    }
    /// The lowest price, where only experience is missing for any dot at all.
    pub fn saves_for(&self) -> Option<u32> {
        if self.lessons.iter().any(|l| l.standing == Standing::Open) {
            return None;
        }
        let short = |l: &&Lesson| l.standing == Standing::Closed("Need more XP.");
        self.lessons.iter().filter(short).map(|l| l.price).min()
    }
    /// Somebody can raise something now or could with more points.
    pub fn offers(&self) -> bool {
        self.lessons
            .iter()
            .any(|l| l.standing != Standing::Closed("Maximum rating."))
    }
}

fn entry(key: u32, kind: &'static str, name: impl Into<String>, figure: Figure) -> Entry {
    Entry {
        key,
        kind,
        name: name.into(),
        pips: Pips::of(&figure),
        figure,
        word: None,
    }
}

impl Gate {
    /// The attack the fight values are about: what the hero would use now,
    /// and for the others what they hold.
    fn sheet_attack(&self, i: usize) -> Attack {
        if i == HERO {
            return self.primary();
        }
        let bag = self.kit_bag(i);
        if bag.ranged {
            bag.gun().map_or(Attack::Shot, |g| g.shot(FireMode::Single))
        } else {
            Attack::Strike
        }
    }

    /// What the old training window said above and below its prices.
    fn story_of_experience(&self) -> Vec<String> {
        let era = chapter(self.campaign.journey.room);
        let [kills, quests, story] = self.campaign.ledger().split();
        let mut all = vec![format!("{}: one dot per trait in this story.", BOOKS[era])];
        if era == 5 {
            // There a discipline may rise once in each part of the story.
            let arc = self.campaign.training_arc();
            all.push(format!("Disciplines: one dot per part. This part: {arc}."));
        }
        all.push(format!(
            "Earned: fights {kills}, quests {quests}, story {story}."
        ));
        all.push("Prices as in the rule book, pages 184 and 185: 10 XP for each point.".into());
        all
    }

    pub(super) fn sheet_view(&self, i: usize, plan: &StudyPlan) -> View {
        let c = self.sheet_of(i);
        let mut v = View::default();
        let grown: Option<Growth> = self.growth(plan);
        v.health_column(self, i);
        v.about_column(self, i, &c);
        v.trait_columns(self, i, &c, plan, grown.as_ref());
        v.fight_column(self, i);
        v.xp = c.available_xp();
        v.left = v.xp;
        v.story = self.story_of_experience();
        if let Some(g) = grown {
            v.left = g.left;
            v.why = g.why;
            v.marks = plan
                .slots()
                .iter()
                .filter_map(|&slot| {
                    let l = g.lessons.iter().find(|l| l.slot == slot)?;
                    let text = format!("{}, {} dot", l.name, ordinal(l.from + 1));
                    Some(Mark {
                        slot,
                        text,
                        price: l.price,
                    })
                })
                .collect();
            v.lessons = g.lessons;
        }
        v.chapter = i == HERO
            && self.at_coffin()
            && self.can_study(HERO)
            && self.campaign.journey.story.ready_to_advance();
        v
    }
}

pub(super) fn ordinal(n: u8) -> String {
    let end = match n % 100 {
        11..=13 => "th",
        _ => match n % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        },
    };
    format!("{n}{end}")
}

impl View {
    fn health_column(&mut self, g: &Gate, i: usize) {
        let f = g.profile(i);
        self.halves = f.double_health && f.health().is_multiple_of(2);
        self.health = g.health_boxes(i);
        self.wound = match f.penalty() {
            // Nobody rolls any dice in that state.
            _ if !f.conscious() => f.wound().to_owned(),
            0 => format!("{}, no penalty", f.wound()),
            1 => format!("{}, 1 die less", f.wound()),
            n => format!("{}, {n} dice less", f.wound()),
        };
        self.health_figure = Some(g.health_figure(i));
        self.blood = g.blood_figures(i);
        self.will = Some(g.willpower_figure(i));
        if i == HERO {
            self.recovery(g, f);
        }
    }

    /// The same offers as the old sheet under the same conditions.
    fn recovery(&mut self, g: &Gate, f: Fighter) {
        let Some(v) = g.campaign.vitae() else {
            return;
        };
        if f.aggravated == 0 || !g.can_study(HERO) || !g.at_coffin() {
            return;
        }
        // `recover_at_haven` refuses then: say so instead of offering it.
        if g.cinematic() || g.units.iter().any(|u| u.alive() && u.engaged) {
            self.heal_note = "No sleep while anybody is fighting.".into();
            return;
        }
        let wounds = f.aggravated.div_ceil(f.boxes(1));
        if v.pool < 6 {
            self.heal_note = format!("Need {} more blood to sleep it off.", 6 - v.pool);
            return;
        }
        for n in 1..=wounds.min((v.pool - 1) / 5) {
            if let Some(cost) = Vitae::recovery_cost(n) {
                self.heal.push((n, cost));
            }
        }
        self.heal_note = "Sleep until dusk.".into();
    }

    fn about_column(&mut self, g: &Gate, i: usize, c: &Campaign) {
        if c.vitae().is_some() {
            if let Some(clan) = c.lineage().next() {
                self.about.push(("Clan", clan.to_owned()));
            }
            // The faces stand in one order, the sheets begin with whoever leads.
            let party = &g.campaign.party;
            let mut all = g.members().into_iter();
            if let Some(person) = all.find(|&p| party.index(p) == Some(i)) {
                let n = g.campaign.journey.story.generation(person);
                self.about.push(("Generation", ordinal(n)));
            }
        }
        let nature = Gate::nature(&g.units[i], g.profile(i));
        self.about.push(("Nature", nature.to_owned()));
        self.states = g.states_of(i);
        let note = |name: &'static str, icon: &'static str, text: &str| Condition {
            name,
            icon,
            text: text.to_owned(),
            lasts: Lasts::Unsaid,
        };
        if i == HERO && g.campaign.infected {
            self.states.push(note(
                "Fever",
                "decayIcon",
                "One Dexterity less. An antidote cures it.",
            ));
        }
        let bag = g.kit_bag(i);
        let (load, most) = (bag.weight_tenths(), c.capacity());
        if load > most {
            // From twice the limit on the legs do not carry it any more.
            let text = match load < 2 * most {
                true => "Too much in the bag. Less movement, and every roll is harder.",
                false => "Far too much in the bag. No movement, and every roll is harder.",
            };
            self.states
                .push(note("Overburdened", "GauntletsStaminaIcon", text));
        }
    }

    fn trait_columns(
        &mut self,
        g: &Gate,
        i: usize,
        c: &Campaign,
        plan: &StudyPlan,
        grown: Option<&Growth>,
    ) {
        let [perception, alertness, stealth] = Gate::fixed_traits();
        let made = |t: Trait, kind| {
            let f = g.trait_figure(i, t);
            entry(t.slot() as u32, kind, f.name.clone(), f)
        };
        use Trait::*;
        let physical = [Strength, Dexterity, Stamina].map(|t| made(t, "Attribute"));
        let mut mental = vec![entry(FIXED, "Attribute", "Perception", perception)];
        mental.push(made(Wits, "Attribute"));
        let talents = vec![
            entry(FIXED + 1, "Talent", "Alertness", alertness),
            made(Athletics, "Talent"),
            made(Brawl, "Talent"),
        ];
        let mut skills = vec![made(Archery, "Skill")];
        let guns = g.trait_figure(i, Firearms);
        let taught = grown.is_some_and(|g| g.lessons.iter().any(|l| l.slot == Firearms.slot()));
        if taught || matches!(guns.worth, Worth::Count(1..)) {
            skills.push(made(Firearms, "Skill"));
        }
        skills.push(made(Melee, "Skill"));
        skills.push(entry(FIXED + 2, "Skill", "Stealth", stealth));
        let virtues = self.virtue_lines(g, i);
        let disciplines = self.discipline_lines(g, i, grown);
        let note = if c.vitae().is_some() && disciplines.is_empty() {
            "none learned"
        } else {
            ""
        };
        let group = |title, lines| Group {
            title,
            note: "",
            lines,
        };
        self.columns = [
            vec![
                group("Physical", physical.into()),
                group("Talents", talents),
            ],
            vec![group("Mental", mental), group("Skills", skills)],
        ];
        if c.vitae().is_some() {
            self.columns[0].push(Group {
                title: "Disciplines",
                note,
                lines: disciplines,
            });
            self.columns[1].push(group("Virtues", virtues));
        }
        for line in self.columns.iter_mut().flatten().flat_map(|g| &mut g.lines) {
            if plan.has(line.key as usize) {
                line.pips.chosen = 1;
            }
        }
    }

    fn virtue_lines(&mut self, g: &Gate, i: usize) -> Vec<Entry> {
        g.virtues(i)
            .into_iter()
            .enumerate()
            .map(|(n, f)| {
                let name = f.name.clone();
                // Experience raises only these two.
                let key = match n {
                    0 => VIRTUE as u32,
                    _ if name == "Humanity" => HUMANITY as u32,
                    _ => VIRTUES + n as u32,
                };
                let mut line = entry(key, "Virtue", name, f);
                if line.name == "Humanity" {
                    line.word = Some(format!("{} of 10", line.figure.value()));
                }
                line
            })
            .collect()
    }

    fn discipline_lines(&mut self, g: &Gate, i: usize, grown: Option<&Growth>) -> Vec<Entry> {
        let mut lines: Vec<Entry> = g
            .disciplines(i)
            .into_iter()
            .map(|Discipline { slot, dots, .. }| {
                let name = training::lesson_name(slot);
                entry(slot as u32, "Discipline", name, dots)
            })
            .collect();
        // Those that can be begun are listed too.
        for l in grown.into_iter().flat_map(|g| &g.lessons) {
            if (l.slot >= training::POWER && !matches!(l.slot, VIRTUE | HUMANITY))
                && !lines.iter().any(|e| e.key == l.slot as u32)
            {
                let figure = Figure::count(l.name, |_| 0).note("Not learned yet.");
                lines.push(entry(l.slot as u32, "Discipline", l.name, figure));
            }
        }
        lines.sort_by_key(|e| e.key);
        lines
    }

    fn fight_column(&mut self, g: &Gate, i: usize) {
        let blow = g.blow(i, g.sheet_attack(i), None);
        let mut add = |name, text: String, figure: Figure| {
            self.fight.push(Value { name, text, figure });
        };
        add("Attack", blow.roll.value(), blow.roll);
        if let Some(harm) = blow.harm {
            add("Damage", harm.value(), harm);
        }
        for (name, kind) in [
            ("Soak bashing", Damage::Bashing),
            ("Soak lethal", Damage::Lethal),
            ("Soak claws", Damage::Aggravated),
        ] {
            let f = g.soak_figure(i, kind);
            let some = !matches!(f.worth, Worth::Dice { dice: 0, .. });
            if kind != Damage::Aggravated || some {
                add(name, f.value(), f);
            }
        }
        let init = g.initiative_figure(i);
        add("Initiative", format!("1d10 + {}", init.value()), init);
        let [walk, _run] = g.stride_figures(i);
        add("Move", walk.value(), walk);
        let load = g.load_figure(i);
        add("Carried", load.value(), load);
        if let Some((text, note)) = g.action_rolls(i) {
            let figure = Figure::new("Action rolls", Worth::Automatic, Vec::new());
            add("Action rolls", text.to_owned(), figure.note(note));
        }
    }
}

impl Gate {
    /// How this member's dice behave, in the two words the old sheet used.
    fn action_rolls(&self, i: usize) -> Option<(&'static str, &'static str)> {
        let f = self.profile(i);
        if f.mods.exploding {
            let note = "A 10 counts and rolls one more die. A 1 takes a success away.";
            Some(("Tens roll again", note))
        } else if f.defense_specialty(Defense::Dodge(0)) {
            Some(("Footwork", "A 10 on a dodge counts twice."))
        } else if i == HERO && self.campaign.infected {
            Some(("No footwork", "The fever holds his footwork back."))
        } else {
            None
        }
    }
}
