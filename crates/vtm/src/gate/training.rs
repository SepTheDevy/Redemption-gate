//! Chronicle rewards and permanent advances. Awards are rebuilt
//! from stable scene keys, so revisiting a floor or loading an older save
//! cannot pay a second time.
use super::{canvas::*, humanity::HUMANITY, *};

mod ledger;
mod mentors;
pub(super) mod scrolls;
pub(in crate::gate) use ledger::{BOOKS, chapter};
use mentors::discipline;
pub(super) use mentors::known;
const XP_PER_POINT: u32 = 10;
pub(super) const ORIGINAL_PER_XP: u32 = 10;
const QUEST_XP: u32 = 1200 / ORIGINAL_PER_XP;

// Original actor rewards from check_silver_mines --xp. Only the 59 combatants
// have entries. Ambient bats and unknown scene objects grant nothing.
pub(super) fn enemy_xp(floor: u8, key: usize) -> u32 {
    let original = match (floor, key) {
        (1, 130 | 137..=141 | 143 | 148..=153 | 156 | 157 | 159 | 164 | 165) => 10,
        (1, 112 | 113 | 116 | 136 | 142 | 144..=147 | 154 | 155 | 158 | 163) => 20,
        (2, 136 | 150) => 40,
        (2, 151..=156 | 158 | 159 | 161..=164 | 166..=172 | 177..=179) => 20,
        (2, 157 | 160) => 10,
        (2, 165) => 60,
        (3, 43) => 200,
        _ => 0,
    };
    original / ORIGINAL_PER_XP
}

// The first five slots keep the order of the original save flags and actions.
pub(super) const FIREARMS: usize = 4;
pub(super) const POWER: usize = 9;
pub(super) const SPEED: usize = 10;
pub(super) const VIRTUE: usize = 11;
pub(super) const FORTITUDE: usize = 12;
pub(super) const AUSPEX: usize = 13;
pub(super) const OBFUSCATE: usize = 14;
pub(super) const PRESENCE: usize = 15;
pub(super) const ANIMALISM: usize = 16;
pub(super) const PROTEAN: usize = 17;
pub(super) const BONE: usize = 18;
pub(super) const FLAMES: usize = 19;
pub(super) const RUIN: usize = 20;
pub(super) fn lesson(i: usize) -> (&'static str, &'static str) {
    if i == HUMANITY {
        return ("Humanity", "trueFaithIcon");
    }
    LESSONS[i]
}
pub(super) fn lesson_name(i: usize) -> &'static str {
    lesson(i).0
}
const LESSONS: [(&str, &str); 21] = [
    ("Melee", "swordBroadIcon"),
    ("Archery", "ShortBowIcon"),
    ("Brawl", "sapGlovesIcon"),
    ("Athletics", "GauntletsDodgeIcon"),
    ("Firearms", "Pistol9mmIcon"),
    ("Strength", "bloodStrengthIcon"),
    ("Dexterity", "bloodDexterityIcon"),
    ("Stamina", "GauntletsStaminaIcon"),
    ("Wits", "heightenedSensesIcon"),
    ("Potence", "PotenceIcon"),
    ("Celerity", "CelerityIcon"),
    ("Conscience", "trueFaithIcon"),
    ("Fortitude", "FortitudeIcon"),
    ("Auspex", "heightenedSensesIcon"),
    ("Obfuscate", "cloakOfShadowsIcon"),
    ("Presence", "aweIcon"),
    ("Animalism", "feralWhispersIcon"),
    ("Protean", "eyesOfTheBeastIcon"),
    ("Bone Path", "shamblingHordesIcon"),
    ("Lure of Flames", "fireballIcon"),
    ("Hands of Destruction", "decayIcon"),
];

/// A paid dot. The permanent rating at purchase stays fixed even if the
/// character later receives a tome. Old single-dot flags retain their price.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Advance {
    slot: u8,
    from: u8,
    chapter: u8,
    /// Zero is the first story of the city, including every legacy receipt.
    #[serde(default)]
    story: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scroll: Option<Item>,
}

#[derive(Clone, Copy)]
pub(super) struct Study<'a> {
    who: Person,
    natural: Fighter,
    first: [bool; 5],
    vitae: Option<vitae::Vitae>,
    log: &'a [Advance],
}
impl<'a> Study<'a> {
    fn new(
        who: Person,
        skills: [bool; 4],
        gun: bool,
        v: Option<vitae::Vitae>,
        log: &'a [Advance],
    ) -> Self {
        let mut natural = KNIGHT;
        who.apply(&mut natural);
        let [m, a, b, d] = skills;
        Self {
            who,
            natural,
            first: [m, a, b, d, gun],
            vitae: v,
            log,
        }
    }
    fn base(self, i: usize) -> u8 {
        let f = self.natural;
        match i {
            0 => f.skill,
            1 => f.archery,
            2 => f.brawl,
            3 => f.athletics,
            FIREARMS => f.mods.firearms,
            5 => f.strength,
            6 => f.dex,
            7 => f.stamina,
            8 => f.wits,
            POWER => self.vitae.map_or(0, |v| v.potence),
            SPEED => self.vitae.map_or(0, |v| v.celerity),
            VIRTUE => self.vitae.map_or(0, |v| v.conscience),
            PRESENCE => self.vitae.map_or(0, |v| v.presence),
            ANIMALISM => match self.who {
                Person::Erik => 2,
                Person::Samuel => 1,
                _ => 0,
            },
            PROTEAN => {
                if matches!(self.who, Person::Erik | Person::Pink) {
                    3
                } else {
                    0
                }
            }
            BONE | FLAMES | RUIN if self.learned_by_scroll(i) => 0,
            BONE => 3,
            FLAMES | RUIN => 1,
            FORTITUDE => f.fortitude,
            AUSPEX => u8::from(matches!(self.who, Person::Serena | Person::Lily)),
            OBFUSCATE => u8::from(matches!(self.who, Person::Samuel | Person::Lily)),
            _ => 0,
        }
    }
    fn records(self, i: usize) -> impl Iterator<Item = &'a Advance> {
        self.log.iter().filter(move |e| usize::from(e.slot) == i)
    }
    fn legacy(self, i: usize) -> bool {
        self.first.get(i) == Some(&true)
            && self
                .records(i)
                .next()
                .is_none_or(|e| e.from != self.base(i))
    }
    fn raises(self, i: usize) -> u8 {
        (self.records(i).take(5).count() as u8) + u8::from(self.legacy(i))
    }
    fn rank(self, i: usize) -> u8 {
        self.base(i)
            + if !matches!(i, POWER | SPEED | VIRTUE | PRESENCE) {
                self.raises(i)
            } else {
                0
            }
    }
    fn cap(self, _i: usize) -> u8 {
        5
    }
    fn earliest(self, i: usize) -> usize {
        let recruit = match self.who {
            Person::Christof => 0,
            Person::Pink | Person::Lily => 4,
            Person::Samuel => 5,
            _ => 1,
        };
        recruit.max(match i {
            _ if self.learned_by_scroll(i) => 1,
            FIREARMS => 4,
            OBFUSCATE => 5,
            BONE if self.who == Person::Christof => 4,
            FLAMES => 2,
            RUIN => 3,
            POWER.. => 1,
            _ => 0,
        })
    }
    fn shown(self, i: usize, era: usize) -> bool {
        i < LESSONS.len()
            && era >= self.earliest(i)
            && match i {
                _ if discipline(i) => self.vitae.is_some(),
                VIRTUE => self.who == Person::Christof && self.vitae.is_some(),
                _ => true,
            }
    }
    fn trained(self, c: &Campaign, i: usize, era: usize) -> bool {
        let story = c.lesson_story(i, era);
        (self.legacy(i) && era == self.earliest(i))
            || self
                .records(i)
                .any(|e| usize::from(e.chapter) == era && e.story == story)
    }
    fn rate(self, i: usize) -> u32 {
        match i {
            5..=8 => 4,
            RUIN => 4,
            _ if discipline(i) => {
                if self.affinity(i) {
                    5
                } else {
                    7
                }
            }
            _ => 2,
        }
    }
    fn price(self, i: usize, from: u8) -> u32 {
        XP_PER_POINT
            * if from == 0 {
                if discipline(i) { 10 } else { 3 }
            } else {
                u32::from(from) * self.rate(i)
            }
    }
    fn spent(self) -> u32 {
        let mut paid = 0;
        for (i, cost) in [60, 40, 40, 60, 30].into_iter().enumerate() {
            if self.legacy(i) {
                paid += cost;
            }
        }
        for e in self.log.iter().take(LESSONS.len() * 5) {
            if e.scroll.is_none() {
                paid += self.price(e.slot as usize, e.from);
            }
        }
        paid
    }
    fn valid(self, c: &Campaign) -> bool {
        let era = chapter(c.journey.room);
        if self.vitae.is_some_and(|v| {
            v.feral && self.rank(PROTEAN) < 2
                || v.senses && self.rank(AUSPEX) < 1
                || v.eyes && self.rank(PROTEAN) < 1
        }) {
            return false;
        }
        if self.log.len() > LESSONS.len() * 5
            || self
                .log
                .iter()
                .enumerate()
                .any(|(idx, &e)| !self.valid_scroll(idx, e))
            || self.first[FIREARMS] && c.journey.story.legacy.is_none()
            || self
                .log
                .iter()
                .any(|e| usize::from(e.slot) >= LESSONS.len())
        {
            return false;
        }
        for i in 0..LESSONS.len() {
            let old = self.legacy(i);
            let mut last = old.then(|| (self.earliest(i), 0_u8));
            let mut from = if !matches!(i, POWER | SPEED | VIRTUE | PRESENCE) {
                self.base(i) + u8::from(old)
            } else {
                self.starting(i)
            };
            for e in self.records(i) {
                let when = e.chapter as usize;
                if !self.granted(c, i)
                    || self.first.get(i) == Some(&false)
                    || when > era
                    || e.story > c.lesson_story(i, when)
                    || last.is_some_and(|was| (when, e.story) <= was)
                    || !self.shown(i, when)
                    || e.from >= self.cap(i)
                    || i == OBFUSCATE
                        && self.who == Person::Lily
                        && !c.journey.story.warehouse.exposed
                    || (i == FIREARMS && c.journey.story.legacy.is_none())
                    || (e.from != from
                        && !(i == POWER && when >= 4 && e.from == from + 1)
                        && !(i == SPEED
                            && self.who == Person::Samuel
                            && when == 5
                            && from == 0
                            && e.from == 1
                            && c.journey.story.factory.tossed))
                    || matches!(i, POWER | SPEED | VIRTUE | PRESENCE) && e.from >= self.base(i)
                {
                    return false;
                }
                last = Some((when, e.story));
                from = e.from + 1;
            }
        }
        self.spent() + c.road.paid(self.who) <= c.xp()
    }
}
impl party::Partner {
    pub(super) fn valid_study(&self, c: &Campaign) -> bool {
        Study::new(
            self.person,
            self.training,
            self.trained_gun,
            self.vitality,
            &self.study,
        )
        .valid(c)
    }
}
impl Campaign {
    fn studies(&self) -> Study<'_> {
        Study::new(
            self.party.lead,
            self.training,
            self.trained_gun,
            self.vitae(),
            &self.study,
        )
    }
    /// Dots a person was born with or given, and dots learned by training.
    pub(super) fn dot_sources(&self, i: usize) -> (u8, u8) {
        let s = self.studies();
        let learned = s.raises(i).min(s.rank(i));
        (s.rank(i) - learned, learned)
    }
    pub(super) fn spent_xp(&self) -> u32 {
        self.studies().spent() + self.road.paid(self.party.lead)
    }
    pub(super) fn available_xp(&self) -> u32 {
        self.xp().saturating_sub(self.spent_xp())
    }
    /// The same for anybody of the party, without a copy of their sheet.
    pub(super) fn xp_left(&self, i: usize) -> u32 {
        let Some(m) = i.checked_sub(1).and_then(|i| self.party.others.get(i)) else {
            return self.available_xp();
        };
        let own = Study::new(m.person, m.training, m.trained_gun, m.vitality, &m.study);
        self.xp()
            .saturating_sub(own.spent() + self.road.paid(m.person))
    }
    pub(super) fn can_afford_lesson(&self) -> bool {
        let xp = self.available_xp();
        let s = self.studies();
        let era = chapter(self.journey.room);
        (0..LESSONS.len()).any(|i| {
            s.learnable(self, i)
                && s.rank(i) < s.cap(i)
                && !s.trained(self, i, era)
                && xp >= s.price(i, s.rank(i))
        })
    }
    /// The part of the last city a story belongs to. Elsewhere it is 0.
    pub(super) fn story_part(&self, era: usize) -> u8 {
        self.lesson_story(POWER, era)
    }
    pub(super) fn valid_training(&self) -> bool {
        self.studies().valid(self)
    }
    /// Whether the next dot can be bought now, else the reason.
    pub(super) fn dot_open(&self, i: usize) -> Result<(), &'static str> {
        if i == HUMANITY {
            return self.road_open();
        }
        let s = self.studies();
        let era = chapter(self.journey.room);
        if !s.learnable(self, i) || i == FIREARMS && self.journey.story.legacy.is_none() {
            return Err("Training unavailable.");
        }
        let from = s.rank(i);
        if from >= s.cap(i) {
            return Err("Maximum rating.");
        }
        if s.trained(self, i, era) {
            return Err("Already raised this story.");
        }
        if self.available_xp() < s.price(i, from) {
            return Err("Need more XP.");
        }
        Ok(())
    }
    /// The rating now and the price of the next dot.
    pub(super) fn dot_price(&self, i: usize) -> (u8, u32) {
        if i == HUMANITY {
            return self.road_price();
        }
        let s = self.studies();
        (s.rank(i), s.price(i, s.rank(i)))
    }
    /// Lessons that this member can ever see in this chapter.
    pub(super) fn dots_shown(&self) -> impl Iterator<Item = usize> + '_ {
        let s = self.studies();
        let era = chapter(self.journey.room);
        (0..LESSONS.len())
            .filter(move |&i| {
                s.shown(i, era)
                    && s.granted(self, i)
                    && (i != FIREARMS || self.journey.story.legacy.is_some())
            })
            .chain(self.vitae().map(|_| HUMANITY))
    }
    /// What the next dot of a path opens.
    pub(super) fn dot_opens(&self, i: usize) -> Option<(&'static str, String)> {
        if i == HUMANITY {
            return None;
        }
        let dot = self.studies().rank(i) + 1;
        Study::dot_name(i, dot).zip(Study::reward(i, dot))
    }
    pub(super) fn purchase(&mut self, i: usize) -> Result<(), &'static str> {
        if i == HUMANITY {
            return self.raise_road();
        }
        self.dot_open(i)?;
        let era = chapter(self.journey.room);
        let from = self.studies().rank(i);
        match i {
            0..=3 => self.training[i] = true,
            FIREARMS => self.trained_gun = true,
            POWER | SPEED | VIRTUE | PRESENCE => {
                let v = self.journey.vitae.as_mut().ok_or("Requires the Embrace.")?;
                match i {
                    POWER => v.potence += 1,
                    SPEED => v.celerity += 1,
                    PRESENCE => v.presence += 1,
                    _ => v.conscience += 1,
                }
            }
            _ => (),
        }
        self.study.push(Advance {
            slot: i as u8,
            from,
            chapter: era as u8,
            story: self.lesson_story(i, era),
            scroll: None,
        });
        Ok(())
    }
    pub(super) fn apply_training(&self, f: &mut Fighter) {
        let s = self.studies();
        f.skill += s.raises(0);
        f.archery += s.raises(1);
        f.brawl += s.raises(2);
        f.athletics += s.raises(3);
        f.mods.firearms += s.raises(FIREARMS);
        f.strength += s.raises(5);
        f.damage += s.raises(5);
        f.dex += s.raises(6);
        f.stamina += s.raises(7);
        f.wits += s.raises(8);
        f.fortitude += s.raises(FORTITUDE);
    }
    pub(super) fn capacity(&self) -> u32 {
        load_limit(&self.studies())
    }
    /// The same for any member, without swapping sheets.
    pub(super) fn capacity_of(&self, p: Person) -> Option<u32> {
        if p == self.party.lead {
            return Some(self.capacity());
        }
        let m = self.party.others.iter().find(|m| m.person == p)?;
        let s = Study::new(p, m.training, m.trained_gun, m.vitality, &m.study);
        Some(load_limit(&s))
    }
}
/// In tenths of a kilogram, before weight slows anybody down.
fn load_limit(s: &Study) -> u32 {
    100 * u32::from(s.rank(5))
}
// Preview a representative roll using the combat resolver. A sword can be
// previewed when unarmed. No assumed blade bonus changes the Melee pool.
fn sample(i: usize, mut f: Fighter, conscience: u8, add: u8) -> (&'static str, i16) {
    let blow = |f, attack| Gate::untargeted(f, attack).attack_pool(attack);
    let pool = match i {
        0 => {
            f.skill += add;
            if matches!(f.weapon, Weapon::Feral | Weapon::Unarmed) {
                f.weapon = Weapon::Sword;
            }
            ("Blade", blow(f, Attack::Strike))
        }
        1 => {
            f.archery += add;
            ("Bow", f.attack_pool(Attack::Shot))
        }
        2 => {
            f.brawl += add;
            ("Punch", blow(f, Attack::Punch))
        }
        3 => {
            f.athletics += add;
            ("Dodge", f.defense_pool(Defense::Dodge(0)))
        }
        FIREARMS => {
            f.mods.firearms += add;
            (
                "Single shot",
                f.attack_pool(Gun::Pistol.shot(FireMode::Single)),
            )
        }
        5 | POWER => {
            if i == 5 {
                f.strength += add;
            } else {
                f.potence += add;
            }
            ("Grapple", blow(f, Attack::Clinch))
        }
        6 | SPEED => {
            if i == 6 {
                f.dex += add;
            } else {
                f.celerity += add;
            }
            ("Dodge", f.defense_pool(Defense::Dodge(0)))
        }
        7 => {
            f.stamina += add;
            (
                "Bash soak",
                f.soak(vtm_game::rpg::dark_ages::Damage::Bashing, 0, false),
            )
        }
        8 => {
            f.wits += add;
            return ("Initiative", f.initiative(0).0);
        }
        FORTITUDE => {
            f.fortitude += add;
            (
                "Fire soak",
                f.soak(vtm_game::rpg::dark_ages::Damage::Aggravated, 0, true),
            )
        }
        _ => ("Remorse", conscience + add),
    };
    (pool.0, i16::from(pool.1))
}
fn cell(index: usize, inset: i32) -> (i32, i32) {
    (
        102 + 545 * (index % 2) as i32,
        151 + inset + 70 * (index / 2) as i32,
    )
}
pub(super) fn button(index: usize, inset: i32) -> [i32; 4] {
    let (x, y) = cell(index, inset);
    [x + 388, y + 12, 132, 40]
}

impl Gate {
    pub(super) fn sync_xp(&mut self, total: u32, what: &str) {
        let delta = total.saturating_sub(self.last_xp);
        self.last_xp = total;
        if delta > 0 && matches!(self.campaign.journey.room, prague::Room::Place(_)) {
            self.log(format!("{what}   +{delta} XP   /   {total} earned"));
        }
    }
    /// Defeat keys, never this notification, determine the balance.
    pub(super) fn award_xp(&mut self, i: usize) {
        if matches!(self.campaign.journey.room, prague::Room::Place(_)) {
            self.sync_xp(self.campaign.xp(), self.units[i].name());
            return;
        }
        let unit = &self.units[i];
        let earned = if self.campaign.city() {
            prague::Watch::enemy_reward(self.campaign.journey.room, unit.key) / ORIGINAL_PER_XP
        } else {
            enemy_xp(self.campaign.floor, unit.key)
        };
        if earned == 0 {
            return;
        }
        let quest = if self.campaign.floor == 3 && self.campaign.done() {
            format!("   +{QUEST_XP} XP for freeing the mines.")
        } else {
            String::new()
        };
        self.log(format!(
            "{}   +{earned} XP.{quest}   {} XP available.",
            unit.name(),
            self.campaign.available_xp(),
        ));
    }
    pub(super) fn range_lesson(&self) -> bool {
        self.campaign.journey.story.legacy.is_some()
            && self.campaign.bag.gun().is_some()
            && self.phase == Phase::Explore
            && !self.startup
            && self.units.first().is_some_and(|u| u.alive() && !u.engaged)
            && self.action_free()
            && self.ready()
    }
    fn can_train(&self) -> bool {
        self.can_study(HERO)
    }
    /// The same for any member. Cainites rest at a sarcophagus to learn.
    pub(super) fn can_study(&self, i: usize) -> bool {
        self.phase == Phase::Explore
            && (self.vitae_of(i).is_none() || self.at_coffin())
            && !self.startup
            && self.units.get(i).is_some_and(|u| u.alive() && !u.engaged)
            && self.action_free()
            && self.ready()
    }
    pub(super) fn train(&mut self, h: &Handle, i: usize) {
        if !(self.can_train() || i == FIREARMS && self.range_lesson()) {
            self.note = if self.campaign.vitae().is_some() {
                "Learn at the sarcophagus in the haven."
            } else {
                "Learn between fights, with a free action."
            }
            .into();
            self.hear_no();
            return;
        }
        if let Err(why) = self.campaign.purchase(i) {
            self.note = why.into();
            self.hear_no();
            return;
        }
        self.refresh(h);
        self.blood_bar();
        self.units[HERO].acted = self.rules.stepping;
        let (name, _) = LESSONS[i];
        let advance = self.campaign.study.last().unwrap();
        let rank = advance.from + 1;
        let price = self.campaign.studies().price(i, advance.from);
        self.message(format!(
            "{name} {rank}   /   {price} XP spent   /   {} left",
            self.campaign.available_xp()
        ));
        self.ui.sounds.trained(discipline(i) && rank == 1);
        self.save(false);
    }
    pub(super) fn recover_at_haven(&mut self, h: &Handle, levels: u8) {
        // The new sheet has no old panel behind it.
        if (self.panel != Panel::Training && !self.new_screen())
            || !self.can_train()
            || !self.at_coffin()
            || self.cinematic()
            || self.units.iter().any(|u| u.alive() && u.engaged)
        {
            return;
        }
        let Some(v) = &mut self.campaign.journey.vitae else {
            return;
        };
        if !v.recover(
            &mut self.units[HERO].f,
            &mut self.campaign.willpower,
            levels,
        ) {
            return;
        }
        let pool = v.pool;
        self.refresh(h);
        self.message(format!(
            "Next night / {} recovered {levels} / {pool} blood left",
            self.campaign.party.lead.name()
        ));
        self.save(false);
    }

    /// The roll a lesson improves, as it is now and with one more dot.
    fn lesson(&self, i: usize) -> (&'static str, i16, i16) {
        let f = self.profile(HERO);
        let virtue = self.campaign.studies().base(VIRTUE);
        let (label, now) = sample(i, f, virtue, 0);
        (label, now, sample(i, f, virtue, 1).1)
    }

    pub(super) fn training_panel(&self, c: &mut Canvas) {
        let campaign = &self.campaign;
        let s = campaign.studies();
        let era = chapter(campaign.journey.room);
        let earned = campaign.xp();
        let available = campaign.available_xp();
        let safe = self.can_train();
        let f = self.hero().f;
        let alt = self.hud.labels;

        let powers = campaign.vitae().is_some() && self.hud.study_powers;
        let visible = LESSONS.iter().enumerate().filter(|(i, _)| {
            if discipline(*i) != powers {
                return false;
            }
            if !powers {
                return s.shown(*i, era);
            }
            s.learnable(campaign, *i) || campaign.has_dots(*i) > 0
        });
        let recovery = campaign
            .vitae()
            .filter(|_| safe && f.aggravated > 0 && self.at_coffin());
        let rows = visible.clone().count().div_ceil(2) as i32;
        let inset =
            35 * (6 - if campaign.vitae().is_some() {
                rows.max(5)
            } else {
                rows
            }) - if recovery.is_some() { 26 } else { 0 };
        c.panel([78, 42 + inset, 1124, 632 - 2 * inset]);
        c.txt(
            108,
            96 + inset,
            &format!("Training   /   {}", s.who.name()),
            SILVER,
            DISPLAY,
        );
        c.right(1091, 96 + inset, &format!("{available} XP"), MINT, DISPLAY);
        c.button([1126, 64 + inset, 45, 38], "x", Action::Close, false);
        if campaign.vitae().is_some() {
            c.button(
                [451, 60 + inset, 167, 42],
                "Attributes",
                Action::StudyPage(false),
                !powers,
            );
            c.button(
                [625, 60 + inset, 182, 42],
                "Disciplines",
                Action::StudyPage(true),
                powers,
            );
        }
        c.txt(
            108,
            127 + inset,
            &format!(
                "{}   /   One dot per trait this story",
                if powers && era == 5 {
                    campaign.training_arc()
                } else {
                    BOOKS[era]
                }
            ),
            IVORY,
            BODY,
        );
        c.right(
            1171,
            127 + inset,
            &format!("{earned} earned    /    {} spent", s.spent()),
            DIM,
            BODY,
        );
        c.line((103, 139 + inset), (1176, 139 + inset), RIM);
        for (index, (i, &(name, icon))) in visible.enumerate() {
            let (x, y) = cell(index, inset);
            let r = button(index, inset);
            let rank = s.rank(i);
            let price = s.price(i, rank);
            let trained = s.trained(campaign, i, era);
            let max = rank >= s.cap(i);
            let teacher = s.mentor(campaign, i);
            let available_here = s.learnable(campaign, i);
            let enabled = available_here
                && !max
                && !trained
                && available >= price
                && (safe || i == FIREARMS && self.range_lesson());
            let done = trained || max;
            let tint = if trained { MINT } else { SILVER };
            c.rect(
                [x, y, 531, 64],
                if trained { 0xff182928 } else { 0xff211e23 },
            );
            c.emblem(
                if i == FIREARMS {
                    Item::Pistol.icon()
                } else {
                    icon
                },
                [x + 10, y + 9, 45, 46],
                1.22,
                tint,
            );
            c.txt(
                x + 67,
                y + 27,
                name,
                tint,
                if c.width(TITLE, name) > 188 {
                    BODY
                } else {
                    TITLE
                },
            );
            let (label, value, next) = self.lesson(i);
            let roll = |n: i16| {
                if i == 8 {
                    format!("{n:+}")
                } else {
                    format!("{n}d")
                }
            };
            let dot = if done { rank } else { rank + 1 };
            let text = if let Some(power) = Study::dot_name(i, dot) {
                power.to_owned()
            } else if done {
                format!("{label}  {}", roll(value))
            } else {
                format!("{label}  {} > {}", roll(value), roll(next))
            };
            c.txt(x + 67, y + 51, &c.fit(&text, BODY, 185), IVORY, BODY);
            for k in 0..s.cap(i) {
                let tint = if k < rank.saturating_sub(s.raises(i)) {
                    SILVER
                } else if k < rank {
                    MINT
                } else {
                    EDGE
                };
                let dx = x + 265 + 22 * i32::from(k);
                c.diamond(dx, y + 32, 7, tint);
                if k == rank && !done {
                    c.diamond(dx, y + 32, 4, if enabled { MINT } else { DIM });
                    c.diamond(dx, y + 32, 2, 0xff211e23);
                }
            }
            if enabled {
                c.button(r, &format!("+1    {price} XP"), Action::Train(i), true);
            } else {
                let status = if max {
                    "Mastered".into()
                } else if trained {
                    "Trained".into()
                } else if !available_here {
                    "Need teacher".into()
                } else {
                    format!("{price} XP")
                };
                c.center(
                    x + 453,
                    y + 38,
                    &status,
                    if done { MINT } else { DIM },
                    BODY,
                );
            }
            if alt || powers {
                let why = if max {
                    "Maximum rating".into()
                } else if trained {
                    if powers && era == 5 {
                        campaign.next_training_arc().into()
                    } else {
                        "Raised this story".into()
                    }
                } else if rank == 0 {
                    if powers {
                        "First dot   /   100 XP".into()
                    } else {
                        "New Ability   /   3 x 10 XP".into()
                    }
                } else {
                    format!(
                        "{rank} dots x {} x {XP_PER_POINT} XP = {price} XP",
                        s.rate(i)
                    )
                };
                let effect = match i {
                    _ if teacher.is_some() => format!("Teacher   /   {}", teacher.unwrap().name()),
                    _ if !available_here => "A companion must know the next dot.".into(),
                    SPEED => "One extra Dexterity die or one late action.".into(),
                    POWER => "Add a Strength die or convert it to a success.".into(),
                    FORTITUDE => "One soak die or one success against a hit.".into(),
                    5 => "Carry 10 kg per Strength dot".into(),
                    7 if s.vitae.is_none() => "Lethal wounds need armour.".into(),
                    FIREARMS => "Equip a gun to train in the field.".into(),
                    VIRTUE => "Humanity stays unchanged.".into(),
                    AUSPEX => "See through Obfuscate up to your rank.".into(),
                    OBFUSCATE => "Pass unseen until you interact or attack.".into(),
                    _ => "Gear does not change the price.".into(),
                };
                let mut lines = vec![why];
                if powers && let Some(title) = Study::dot_name(i, dot) {
                    let prefix = if done { "Learned" } else { "Next" };
                    lines.insert(0, format!("{prefix}   /   {title}"));
                    if let Some(summary) = Study::reward(i, dot) {
                        lines.insert(1, summary);
                    }
                    if !done && (teacher.is_some() || !available_here) {
                        lines.push(effect);
                    }
                    if trained && let Some(next) = Study::dot_name(i, dot + 1) {
                        lines.push(format!("Next   /   {next}"));
                    }
                } else {
                    lines.push(effect);
                }
                c.tooltip([x, y, 531, 64], name, lines);
            }
        }
        if let Some(v) = recovery {
            let y = 531 - inset;
            let wounds = f.aggravated.div_ceil(f.boxes(1));
            c.line((103, y - 4), (1176, y - 4), RIM);
            let label = if alt {
                "One day / 5 blood per level + 1 on waking / +1 Willpower".into()
            } else {
                format!(
                    "Aggravated   {wounds}   /   Blood   {}   /   Sleep until dusk",
                    v.pool
                )
            };
            c.txt(108, y + 28, &label, IVORY, BODY);
            if v.pool < 6 {
                c.right(
                    1168,
                    y + 28,
                    &format!("Need {} more blood", 6 - v.pool),
                    DIM,
                    BODY,
                );
            } else {
                let max = wounds.min((v.pool - 1) / 5);
                for n in 1..=max {
                    let cost = vitae::Vitae::recovery_cost(n).unwrap();
                    let x = 983 - i32::from(max - n) * 199;
                    c.button(
                        [x, y + 2, 192, 40],
                        &format!("Heal {n}   /   {cost} blood"),
                        Action::Recover(n),
                        true,
                    );
                }
            }
        }
        c.line((103, 579 - inset), (1176, 579 - inset), RIM);
        let footer = if alt {
            let [k, q, h] = campaign.ledger().split();
            format!("Kills {k}   /   Quests {q}   /   Story {h} XP")
        } else if safe {
            "Training saves immediately.".into()
        } else if self.range_lesson() {
            "Firearms only   /   Visit a haven for other traits.".into()
        } else if campaign.vitae().is_some() {
            "Train at the sarcophagus in the haven.".into()
        } else {
            "Train between fights.".into()
        };
        c.txt(108, 610 - inset, &footer, IVORY, BODY);
        c.txt(108, 636 - inset, &self.training_hint(), DIM, BODY);
        if safe && campaign.journey.story.ready_to_advance() {
            c.button(
                [669, 593 - inset, 269, 48],
                "Continue the chronicle",
                Action::AdvanceStory,
                true,
            );
        }
        c.button(
            [956, 593 - inset, 219, 48],
            "Character sheet",
            Action::Open(Panel::Sheet),
            false,
        );
    }
    pub(super) fn training_hint(&self) -> String {
        if self.hud.labels {
            return "10 XP per tabletop point   /   Dark Ages 184–185".into();
        }
        let key = self.keys.details();
        key.map(|key| format!("Hold {key} for costs and rewards"))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_survive_swaps_and_reject_duplicate_future_or_impossible_dots() {
        let mut c = cleared_campaign();
        c.purchase(0).unwrap();
        c.purchase(5).unwrap();
        assert_eq!(c.capacity(), 400);
        let stats = Gate::equipped_fighter(&c, 0);
        assert_eq!((stats.strength, stats.skill), (4, 4));
        let mut stale = c.clone();
        stale.study.push(stale.study[0]);
        assert!(!stale.valid_training());
        for (slot, from, chapter) in [(0, 2, 0), (6, 3, 0), (0, 3, 1), (255, 3, 0), (0, 255, 0)] {
            let mut bad = c.clone();
            bad.study[0] = Advance {
                slot,
                from,
                chapter,
                story: 0,
                scroll: None,
            };
            assert!(!bad.valid_training());
        }
        c.journey.room = prague::Room::Place(17);
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.recruit_wilhem();
        c.swap_sheet(1);
        assert_eq!(c.spent_xp(), 0);
        c.purchase(3).unwrap();
        assert_eq!(c.spent_xp(), 40);
        c.swap_sheet(1);
        assert_eq!(c.spent_xp(), 180);
        for i in 0..2 {
            assert_eq!(c.xp_left(i), c.sheet(i).available_xp());
        }
        assert!(c.party.others[0].valid_study(&c));
        c.purchase(POWER).unwrap();
        let v = c.journey.vitae.as_mut().unwrap();
        v.potence += 1;
        assert_eq!(c.spent_xp(), 230);
        assert_eq!(Gate::equipped_fighter(&c, 0).potence, 3);
        assert!(c.valid_training());
        assert!(c.purchase(POWER).is_err());
    }

    #[test]
    fn the_training_examples_count_gear_that_helps_within_3_m() {
        let mut c = Campaign::default();
        let examples = |c: &Campaign| {
            let f = Gate::equipped_fighter(c, 0);
            [0, 2, 5, 1].map(|i| sample(i, f, 0, 0).1)
        };
        let [blade, punch, grapple, bow] = examples(&c);
        c.bag.add(Item::Courier, 1);
        assert!(c.bag.equip(Item::Courier));
        assert_eq!(examples(&c), [blade + 1, punch + 1, grapple + 1, bow]);
    }

    #[test]
    fn old_single_dots_keep_their_cost_as_stories_and_skills_advance() {
        let mut c = cleared_campaign();
        c.training[0] = true;
        assert!(c.purchase(0).is_err());
        c.journey.room = prague::Room::Place(17);
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.purchase(0).unwrap();
        assert_eq!(c.spent_xp(), 140);
        assert_eq!(Gate::equipped_fighter(&c, 0).skill, 5);
        assert!(c.valid_training());
        c.journey.room = prague::Room::Place(41);
        assert!(c.purchase(0).is_err());
        assert!(c.purchase(FIREARMS).is_err());
        let humanity = c.vitae().unwrap().humanity;
        c.purchase(VIRTUE).unwrap();
        assert_eq!(c.spent_xp(), 200);
        assert_eq!(c.vitae().unwrap().humanity, humanity);
        assert!(c.valid_training());
    }
    #[test]
    fn campaign_rates_carry_fractions_and_never_let_display_rounding_mint_xp() {
        let mut v = ledger::Ledger::default();
        let mut ticks = 0;
        for (i, d) in ledger::RATES.into_iter().enumerate() {
            let mut a = ledger::Awards::default();
            for k in 0..(d * 2 + 1) {
                match k % 3 {
                    0 => a.kills += 1,
                    1 => a.quests += 1,
                    _ => a.events += 1,
                }
                v.0[i] = a;
                ticks += 1200 / d;
                assert_eq!(v.earned(), ticks / 1200);
                assert_eq!(v.split().iter().sum::<u32>(), v.earned());
            }
        }
    }
    #[test]
    fn a_lesson_counts_from_the_dice_the_sheet_shows() {
        use vtm_game::rpg::dark_ages::Edge;
        let mut seen = [false; 2];
        for rounds in 0..5 {
            let mut c = cleared_campaign();
            c.rounds = rounds;
            let mut g = Gate::new(47, c, None);
            let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
            hero.f = Gate::equipped_fighter(&g.campaign, 0);
            g.units = vec![hero];
            let dodge = |g: &Gate| i16::from(g.profile(HERO).defense_pool(Defense::Dodge(0)));
            let plain = dodge(&g);
            assert_eq!(g.lesson(3), ("Dodge", plain, plain + 1));
            g.units[HERO].f.mods.kit.add(Edge::Dodge, 2);
            let shown = dodge(&g);
            assert_eq!(
                g.lesson(3),
                ("Dodge", shown, shown + 1),
                "After round {rounds}"
            );
            seen[usize::from(shown > plain)] = true;
        }
        assert_eq!(seen, [true; 2]);
    }
    #[test]
    fn full_price_preview_matches_live_rolls_at_the_next_dot() {
        for i in 0..=VIRTUE {
            let mut c = cleared_campaign();
            c.journey.room = prague::Room::Place(93);
            let stash = serde_json::to_value(&c).unwrap();
            c.journey.story.legacy=Some(serde_json::from_value(serde_json::json!({"version":1,"pack":c.bag,"companions":[],"stash":stash["stash"],"first":false})).unwrap());
            c.journey.vitae = Some(vitae::Vitae::christof(true));
            let before = Gate::equipped_fighter(&c, 0);
            let expected = sample(i, before, 3, 1);
            c.purchase(i).unwrap();
            let after = Gate::equipped_fighter(&c, 0);
            assert_eq!(
                sample(i, after, c.vitae().unwrap().conscience, 0),
                expected,
                "{}",
                LESSONS[i].0
            );
            assert_eq!(
                c.spent_xp(),
                [60, 40, 40, 60, 30, 120, 160, 120, 120, 50, 50, 60][i]
            );
            assert!(c.valid_training());
            assert!(c.purchase(i).is_err());
        }
    }

    #[test]
    fn original_quest_script_and_bestiary_totals_match_every_checkpoint() {
        fn audit(c: &Campaign) -> serde_json::Value {
            let ledger = c.ledger();
            let mines = c
                .floors
                .iter()
                .enumerate()
                .map(|(floor, f)| {
                    f.defeated
                        .iter()
                        .map(|&k| enemy_xp(floor as u8 + 1, k))
                        .sum::<u32>()
                })
                .sum::<u32>();
            let original = c.journey.xp() + mines + u32::from(c.done()) * QUEST_XP;
            assert_eq!(c.source_xp(), original);
            assert_eq!(ledger.split().iter().sum::<u32>(), c.xp());
            assert_eq!(c.xp(), c.spent_xp() + c.available_xp());
            let restored: Campaign =
                serde_json::from_slice(&serde_json::to_vec(c).unwrap()).unwrap();
            assert_eq!(restored.ledger(), ledger);
            let mut group = vec![];
            for i in 0..c.party.size() {
                let m = c.sheet(i);
                let b = &m.bag;
                let loaded = Gun::ALL
                    .into_iter()
                    .map(|g| u32::from(b.load(g).total()))
                    .sum::<u32>();
                let reserve = Item::ALL
                    .iter()
                    .copied()
                    .filter(|x| x.rounds())
                    .map(|x| u32::from(b.count(x)))
                    .sum::<u32>();
                assert!(m.valid_training());
                let abilities = (0..LESSONS.len())
                    .map(|n| m.studies().rank(n))
                    .collect::<Vec<_>>();
                // Try every legal advance on a separate copy. This measures
                // alternatives available for the same money, not a respec.
                let mut offers = Vec::new();
                for (n, &rank) in abilities.iter().enumerate() {
                    let mut next = m.clone();
                    if next.purchase(n).is_ok() {
                        assert!(
                            next.valid_training(),
                            "{:?} slot {n} in {:?}",
                            m.party.lead,
                            m.journey.room
                        );
                        let cost = next.spent_xp() - m.spent_xp();
                        assert_eq!(cost, m.studies().price(n, rank));
                        assert_eq!(next.studies().rank(n), rank + 1);
                        let paid = next.clone();
                        assert!(next.purchase(n).is_err());
                        assert_eq!(paid, next);
                        offers.push((n, cost));
                    }
                }
                assert_eq!(!offers.is_empty(), m.can_afford_lesson());
                group.push(serde_json::json!([
                    m.party.lead,
                    m.spent_xp(),
                    m.available_xp(),
                    m.wounds,
                    loaded,
                    reserve,
                    abilities,
                    offers
                ]));
            }
            serde_json::json!([
                c.xp(),
                ledger.original(),
                ledger.split(),
                ledger.0.map(|a| [a.kills, a.quests, a.events]),
                group
            ])
        }
        audit(&cleared_campaign());
        // The ordinary suite is asset-free. Optionally compare a list of copied
        // checkpoints from the route tests, never a player's live directory.
        if let Some(paths) = std::env::var_os("VTM_XP_CHECKPOINTS") {
            let paths: Vec<std::path::PathBuf> =
                serde_json::from_slice(&std::fs::read(paths).unwrap()).unwrap();
            for (n, path) in paths.iter().enumerate() {
                let c = Campaign::read(path).unwrap_or_else(|e| panic!("checkpoint {n} / {e}"));
                println!("XP {n} {}", audit(&c));
            }
        }
    }

    #[test]
    fn comparison_and_draw_keep_the_selected_companions_own_stats() {
        let mut c = cleared_campaign();
        c.journey.room = prague::Room::Place(17);
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.recruit_wilhem();
        c.swap_sheet(1);
        c.purchase(5).unwrap();
        c.journey.vitae.as_mut().unwrap().strength = 1;
        c.bag.sheathed = true;
        let mut g = Gate::new(1, c.clone(), None);
        let mut u = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
        u.f = Gate::equipped_fighter(&c, 0);
        g.units.push(u);
        let drawn = g.series_profile(true);
        assert_eq!(
            (drawn.weapon, drawn.strength, drawn.damage),
            (Weapon::Halberd, 6, 10)
        );
        assert_eq!(c.capacity(), 500);
        let mut next = c.clone();
        next.bag.add(Item::Sword, 1);
        next.bag.equip(Item::Sword);
        let after = Gate::equipped_fighter(&next, 0);
        let desc = g.comparison(Item::Sword);
        assert!(
            desc.contains(&format!("Damage {}d", Attack::Strike.base_damage(after))),
            "{desc}"
        );
        let ranged = g.comparison(Item::Pistol);
        assert!(
            ranged.contains("Shot ") && ranged.contains("Lethal soak 3d"),
            "{ranged}"
        );
        assert_eq!(g.campaign, c);
    }

    #[test]
    fn fortitude_costs_use_the_recruits_clan_and_passive_soak() {
        for (person, dots) in [(Person::Serena, 1), (Person::Erik, 2)] {
            let mut c = cleared_campaign();
            c.journey.room = prague::Room::Place(17);
            c.journey.vitae = Some(vitae::Vitae::christof(true));
            assert!(c.purchase(FORTITUDE).is_err());
            c.journey.story.north.shem = chronicle::Shem::Garinol;
            c.recruit_serena();
            c.journey.story.chantry.erik = true;
            c.recruit_erik();
            c.swap_sheet(c.party.index(person).unwrap());
            let f = Gate::equipped_fighter(&c, 0);
            assert_eq!(f.fortitude, dots);
            c.purchase(FORTITUDE).unwrap();
            assert!(c.valid_training());
            assert_eq!(c.spent_xp(), u32::from(dots) * 50);
            let after = Gate::equipped_fighter(&c, 0);
            assert_eq!(
                sample(FORTITUDE, after, 0, 0),
                ("Fire soak", i16::from(dots + 1))
            );
            assert_eq!(sample(FORTITUDE, f, 0, 1), sample(FORTITUDE, after, 0, 0));
        }
    }
    #[test]
    fn teachers_are_checked_at_purchase_and_old_ranks_survive_a_split() {
        let mut c = cleared_campaign();
        c.journey.room = prague::Room::Place(17);
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        assert!(c.purchase(AUSPEX).is_err());
        assert!(c.purchase(OBFUSCATE).is_err());
        assert!(c.purchase(usize::MAX).is_err());
        c.journey.story.north.shem = chronicle::Shem::Garinol;
        c.recruit_serena();
        let initial = c.available_xp();
        c.purchase(AUSPEX).unwrap();
        assert_eq!(c.has_dots(AUSPEX), 1);
        assert_eq!(c.available_xp(), initial - 100);
        assert!(c.purchase(AUSPEX).is_err());
        c.purchase(PRESENCE).unwrap();
        assert_eq!(c.has_dots(PRESENCE), 2);
        assert_eq!(c.spent_xp(), 150);
        assert!(c.purchase(PRESENCE).is_err());
        c.journey.room = prague::Room::Place(41);
        assert!(c.purchase(AUSPEX).is_err());
        c.swap_sheet(c.party.index(Person::Serena).unwrap());
        c.purchase(AUSPEX).unwrap();
        assert_eq!(c.spent_xp(), 50);
        c.swap_sheet(c.party.index(Person::Christof).unwrap());
        c.purchase(AUSPEX).unwrap();
        assert_eq!(c.spent_xp(), 220);
        assert!(c.valid_training());
        let mut restored: Campaign =
            serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        restored.party.others.clear();
        assert!(restored.valid_training());
        assert_eq!(restored.has_dots(AUSPEX), 2);
        assert_eq!(restored.available_xp(), c.available_xp());
    }

    #[test]
    fn physical_training_and_gangrel_lore_use_different_requirements() {
        let mut c = cleared_campaign();
        c.journey.room = prague::Room::Place(17);
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        c.purchase(FORTITUDE).unwrap();
        assert_eq!(Gate::equipped_fighter(&c, 0).fortitude, 1);
        assert!(c.purchase(PROTEAN).is_err());
        c.journey.story.chantry.erik = true;
        c.recruit_erik();
        assert_eq!(c.dots(Person::Erik, PROTEAN), 3);
        assert_eq!(c.dots(Person::Erik, ANIMALISM), 2);
        c.purchase(PROTEAN).unwrap();
        assert_eq!(c.has_dots(PROTEAN), 1);
        assert_eq!(c.spent_xp(), 200);
        assert!(c.valid_training());
    }

    #[test]
    fn new_york_lessons_follow_quests_and_preserve_earlier_receipts() {
        let mut c = cleared_campaign();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.room = prague::Room::Place(93);
        c.journey.story.ny.ambush = true;
        c.journey.story.floors.entry(93).or_default().defeated = vec![126, 130, 131];
        c.recruit_samuel();
        c.swap_sheet(c.party.index(Person::Samuel).unwrap());
        c.journey.room = prague::Room::Place(112);
        c.purchase(OBFUSCATE).unwrap();
        assert_eq!(c.spent_xp(), 50);
        let mut old = serde_json::to_value(&c.study).unwrap();
        old[0].as_object_mut().unwrap().remove("story");
        c.study = serde_json::from_value(old).unwrap();
        assert!(c.valid_training());
        c.swap_sheet(1);
        c.swap_sheet(1);
        c.journey.room = prague::Room::Place(94);
        assert!(c.purchase(OBFUSCATE).is_err());
        let mut invalid = c.clone();
        invalid.study[0].story = 1;
        assert!(!invalid.valid_training());
        c.journey.story.sewer.codes = true;
        c.purchase(OBFUSCATE).unwrap();
        assert!(c.valid_training());
        assert_eq!(c.spent_xp(), 150);
        assert_eq!(c.has_dots(OBFUSCATE), 3);
        assert!(c.purchase(OBFUSCATE).is_err());
        c.study[1].story = 0;
        assert!(!c.valid_training());
    }

    #[test]
    fn samuel_can_earn_cloak_on_the_recorded_route() {
        // Exercise real campaign copies when supplied, never a live profile.
        let Some(paths) = std::env::var_os("VTM_SCHOOL_CHECKPOINTS") else {
            return;
        };
        let paths: Vec<std::path::PathBuf> =
            serde_json::from_slice(&std::fs::read(paths).unwrap()).unwrap();
        let mut records = Vec::new();
        assert_eq!(paths.len(), 4);
        for (index, (path, total)) in paths.iter().zip([50, 150, 300, 500]).enumerate() {
            let mut c = Campaign::read(path).unwrap();
            let member = c.party.index(Person::Samuel).unwrap();
            c.swap_sheet(member);
            let xp = c.xp();
            assert!(c.study.is_empty());
            c.study = records;
            assert!(c.valid_training());
            c.purchase(OBFUSCATE).unwrap();
            assert!(c.purchase(OBFUSCATE).is_err());
            assert_eq!(c.spent_xp(), total);
            assert_eq!(c.xp(), xp);
            assert_eq!(c.has_dots(OBFUSCATE), index as u8 + 2);
            c.swap_sheet(member);
            let mut back = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
            back.swap_sheet(member);
            assert_eq!(back.available_xp(), xp - total);
            assert!(back.purchase(OBFUSCATE).is_err());
            println!(
                "Samuel / {} / rank {} / spent {total} of {xp}",
                back.training_arc(),
                back.has_dots(OBFUSCATE)
            );
            records = back.study;
        }
    }

    fn cleared_campaign() -> Campaign {
        let mut c = Campaign::default();
        for (n, floor) in (1..).zip(&mut c.floors) {
            floor.defeated = (0..256).filter(|&key| enemy_xp(n, key) > 0).collect();
        }
        c
    }

    #[test]
    #[ignore = "Requires a copy of the original archives in VTM_DATA"]
    fn each_actor_reward_matches_installed_scene_keys() {
        use vtm_game::{rpg::combat::data::ActorCombatData, world::Install};
        let data = std::env::var_os("VTM_DATA")
            .expect("Pass the local game archives directory as VTM_DATA");
        let mut game = Install::open(std::path::Path::new(&data)).unwrap();
        let mut count = 0;
        let mut total = 0;
        for floor in 1..=3 {
            let map = format!("P1_SIM{floor}.nil");
            let scene = format!("SIM{floor}_5_1.nsd");
            let world = game
                .chronicle_location(map.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
                .unwrap();
            for (key, t) in world.things.iter().enumerate() {
                let expected = if Kind::from(&t.tmpl).is_some() {
                    count += 1;
                    ActorCombatData::from_mods(&t.modifiers).xp as u32
                } else {
                    0
                };
                total += expected;
                assert_eq!(
                    enemy_xp(floor, key) * ORIGINAL_PER_XP,
                    expected,
                    "{map} #{} {}",
                    key,
                    t.tmpl
                );
            }
        }
        assert_eq!((count, total), (59, 1240));
    }

    #[test]
    fn rewards_match_the_three_floors_and_never_repeat() {
        let c = cleared_campaign();
        assert_eq!(
            c.floors.each_ref().map(|f| f.defeated.len()),
            campaign::ROSTER
        );
        assert_eq!(c.xp(), 124 + QUEST_XP);
        let mut old = Campaign::default();
        old.floors[0] = c.floors[0].clone();
        assert_eq!(old.xp(), 44);
        old.floors[1] = c.floors[1].clone();
        assert_eq!(old.xp(), 104);
        old.floors[2].defeated = vec![43, 43];
        old.floors[0].defeated.extend([112, 119, 257]);
        assert_eq!(old.xp(), 244);
        assert!(!old.valid());
    }
    #[test]
    fn older_saves_receive_credit_and_only_pay_once_for_each_ability() {
        let mut data = serde_json::to_value(cleared_campaign()).unwrap();
        data.as_object_mut().unwrap().remove("training");
        let mut c: Campaign = serde_json::from_value(data).unwrap();
        assert_eq!(c.available_xp(), 244);
        assert!(c.purchase(4).is_err());
        for (i, cost) in [60, 40, 40, 60].into_iter().enumerate() {
            let before = c.available_xp();
            c.purchase(i).unwrap();
            assert!(c.purchase(i).is_err());
            assert_eq!(c.available_xp(), before - cost);
        }
        assert_eq!(c.available_xp(), 44);
        assert!(c.valid());
        let restored: Campaign = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(restored, c);
        assert_eq!(restored.available_xp(), 44);
    }
    #[test]
    fn equipment_is_separate_from_permanent_training_and_price() {
        let mut c = cleared_campaign();
        for item in [Item::Ring, Item::Gloves] {
            c.bag.add(item, 1);
            c.bag.equip(item);
        }
        c.purchase(0).unwrap();
        c.purchase(1).unwrap();
        assert_eq!(c.available_xp(), 144);
        for _ in 0..2 {
            let f = Gate::equipped_fighter(&c, 0);
            assert_eq!((f.skill, f.archery, f.brawl, f.athletics), (5, 4, 2, 3));
        }
        c.bag.equip(Item::Ring);
        c.bag.equip(Item::Gloves);
        let f = Gate::equipped_fighter(&c, 0);
        assert_eq!((f.skill, f.archery), (4, 3));
    }
    #[test]
    fn training_cannot_overspend_or_use_a_combat_turn() {
        let mut c = Campaign::default();
        c.floors[0] = cleared_campaign().floors[0].clone();
        assert!(c.can_afford_lesson());
        assert!(c.purchase(0).is_err());
        c.purchase(1).unwrap();
        assert!(!c.can_afford_lesson());
        assert_eq!(c.available_xp(), 4);
        assert!(c.purchase(2).is_err());
        c.training[2] = true;
        assert!(!c.valid());
        let mut g = Gate::new(1, cleared_campaign(), None);
        g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
        assert!(g.can_train());
        g.phase = Phase::Player;
        assert!(!g.can_train());
        g.phase = Phase::Explore;
        g.rules.stepping = true;
        g.units[HERO].acted = true;
        assert!(!g.can_train());
    }
}
