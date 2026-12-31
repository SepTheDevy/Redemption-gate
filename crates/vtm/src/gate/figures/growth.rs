//! Experience as a plan. The player picks dots, sees what each one changes and
//! confirms once. The training rules decide what may be bought. This file only
//! asks them.
use super::*;
use humanity::HUMANITY;
use training::{FIREARMS, VIRTUE};

/// The dots a member is about to buy. Nothing is paid before `commit_plan`.
/// It knows its owner by name, so a change of leader cannot redirect it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct StudyPlan {
    who: Option<Person>,
    slots: Vec<usize>,
}
impl StudyPlan {
    pub fn new(who: Person) -> Self {
        Self {
            who: Some(who),
            slots: Vec::new(),
        }
    }
    pub fn slots(&self) -> &[usize] {
        &self.slots
    }
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
    pub fn has(&self, slot: usize) -> bool {
        self.slots.contains(&slot)
    }
    /// Takes back the last choice.
    pub fn undo(&mut self) -> Option<usize> {
        self.slots.pop()
    }
    pub fn drop(&mut self, slot: usize) {
        self.slots.retain(|&s| s != slot);
    }
    pub fn clear(&mut self) {
        self.slots.clear();
    }
    /// The sheet with every planned dot, or the first reason against it.
    fn on(&self, mut sheet: Campaign) -> Result<Campaign, &'static str> {
        for &slot in &self.slots {
            sheet.purchase(slot)?;
        }
        Ok(sheet)
    }
}

/// A number before and after a dot.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Shift {
    pub name: Text,
    pub before: Figure,
    pub after: Figure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Standing {
    Open,
    Planned,
    /// Not now, and why.
    Closed(&'static str),
}

/// One dot that experience can buy.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Lesson {
    pub slot: usize,
    pub name: &'static str,
    pub icon: &'static str,
    pub from: u8,
    pub price: u32,
    pub standing: Standing,
    /// The power a new dot opens and what it does.
    pub opens: Option<(&'static str, String)>,
    /// Every number the dot changes.
    pub shifts: Vec<Shift>,
}

/// The whole choice of a member.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Growth {
    /// Experience left after the plan, and what the plan costs.
    pub left: u32,
    pub cost: u32,
    pub lessons: Vec<Lesson>,
    /// Why nothing can be confirmed here. Planning still works.
    pub why: Option<&'static str>,
}

impl Gate {
    fn owner(&self, plan: &StudyPlan) -> Option<usize> {
        let who = plan.who?;
        if self.campaign.party.lead == who {
            return Some(HERO);
        }
        let at = &self.campaign.party.others;
        at.iter().position(|m| m.person == who).map(|k| k + 1)
    }
    /// What a member can buy with this plan already in mind. It copies the
    /// sheet for every open dot, so a window should keep the answer until the
    /// plan changes. None when the owner is gone or the plan no longer fits,
    /// then `trim_plan` helps.
    pub(in crate::gate) fn growth(&self, plan: &StudyPlan) -> Option<Growth> {
        let i = self.owner(plan)?;
        let now = self.sheet_of(i);
        let next = plan.on(now.clone().into_owned()).ok()?;
        let base = self.study_numbers(i, &next);
        let lessons = now
            .dots_shown()
            .map(|slot| {
                let (name, icon) = training::lesson(slot);
                let planned = plan.has(slot);
                // A planned dot shows its own price, not that of the next one.
                let (from, price) = now.dot_price(slot);
                let standing = match next.dot_open(slot) {
                    _ if planned => Standing::Planned,
                    Ok(()) => Standing::Open,
                    Err(why) => Standing::Closed(why),
                };
                // The planned dot is compared with the plan without it.
                let pair = if planned {
                    let mut rest = plan.clone();
                    rest.drop(slot);
                    let old = rest.on(now.clone().into_owned()).ok();
                    old.map(|c| (self.study_numbers(i, &c), base.clone()))
                } else {
                    let mut c = next.clone();
                    let new = c.purchase(slot).is_ok();
                    new.then(|| (base.clone(), self.study_numbers(i, &c)))
                };
                Lesson {
                    slot,
                    name,
                    icon,
                    from,
                    price,
                    standing,
                    opens: now.dot_opens(slot),
                    shifts: pair.map_or(Vec::new(), |(a, b)| shifts(a, b)),
                }
            })
            .collect();
        let left = next.available_xp();
        Some(Growth {
            left,
            cost: now.available_xp().saturating_sub(left),
            lessons,
            why: self.study_reason(i, plan),
        })
    }
    fn study_reason(&self, i: usize, plan: &StudyPlan) -> Option<&'static str> {
        let range = i == HERO && !plan.is_empty() && plan.slots.iter().all(|&s| s == FIREARMS);
        // Humanity needs time to think, but no haven.
        if !plan.is_empty() && plan.slots.iter().all(|&s| s == HUMANITY) {
            return (!self.can_reflect(i)).then_some("Reflect between fights.");
        }
        if self.can_study(i) || range && self.range_lesson() {
            None
        } else if self.vitae_of(i).is_some() {
            Some("Learn at the sarcophagus in the haven.")
        } else {
            Some("Learn between fights, with a free action.")
        }
    }
    /// Adds a dot to the plan if the rules still allow it with the others.
    pub(in crate::gate) fn plan_dot(
        &self,
        plan: &mut StudyPlan,
        slot: usize,
    ) -> Result<(), &'static str> {
        let i = self.owner(plan).ok_or("Not in the party.")?;
        plan.on(self.sheet_of(i).into_owned())?.dot_open(slot)?;
        plan.slots.push(slot);
        Ok(())
    }
    /// Drops the dots the sheet no longer allows, for example after a lesson
    /// somewhere else. Returns whether the whole plan still stands.
    pub(in crate::gate) fn trim_plan(&self, plan: &mut StudyPlan) -> bool {
        let had = plan.slots.len();
        match self.owner(plan) {
            Some(i) => {
                let mut sheet = self.sheet_of(i).into_owned();
                plan.slots.retain(|&s| sheet.purchase(s).is_ok());
            }
            None => plan.clear(),
        }
        plan.slots.len() == had
    }
    /// Pays for the whole plan, or for nothing at all. The plan is empty
    /// afterwards, so a second click buys nothing. In exploration turns it
    /// takes the action of the turn, whoever learns.
    pub(in crate::gate) fn commit_plan(
        &mut self,
        h: &Handle,
        plan: &mut StudyPlan,
    ) -> Result<u32, &'static str> {
        let i = self.owner(plan).ok_or("Not in the party.")?;
        if plan.is_empty() {
            return Err("Nothing chosen.");
        }
        if let Some(why) = self.study_reason(i, plan) {
            return Err(why);
        }
        let before = self.sheet_of(i).available_xp();
        // The sheet goes back to its place in the party before anything counts.
        let mut done = plan.on(self.campaign.sheet(i))?;
        let paid = before - done.available_xp();
        done.swap_sheet(i);
        self.campaign = done;
        self.refit(h, i);
        if i == HERO {
            self.blood_bar();
        }
        self.units[HERO].acted = self.rules.stepping;
        let word = if plan.slots.len() == 1 { "dot" } else { "dots" };
        self.message(format!(
            "{}   /   {} new {word}   /   {paid} XP spent",
            self.units[i].name(),
            plan.slots.len(),
        ));
        plan.clear();
        self.save(false);
        Ok(paid)
    }
    /// The numbers a dot can change, from a sheet that is only an idea.
    fn study_numbers(&self, i: usize, c: &Campaign) -> Vec<(Text, Figure)> {
        let f = self.profile_from(i, Self::equipped_fighter(c, self.units[i].f.wounds));
        let mut all = Vec::new();
        for a in self.arsenal_on(c, i) {
            for b in a.blows {
                let title = format!("{}, {}", a.name, b.name.to_lowercase());
                all.push((Text::from(title.clone()), b.roll));
                if let Some(harm) = b.harm {
                    all.push((format!("{title}, damage").into(), harm));
                }
            }
        }
        let clinch = arms::blow(Attack::Clinch, f, RAT, false, WEAPON.into());
        all.push(("Grapple".into(), clinch.roll));
        for (d, name) in [
            (Defense::Parry(0), "Parry"),
            (Defense::Dodge(0), "Dodge"),
            (Defense::Block(0), "Block"),
        ] {
            all.push((name.into(), guard::roll(d, f, Attack::Strike)));
        }
        for kind in [Damage::Bashing, Damage::Lethal, Damage::Aggravated] {
            let soak = body::soak(f, kind);
            all.push((soak.name.clone(), soak));
        }
        let first = Figure::count("Initiative", |l| f.initiative_in(0, l).0.into());
        all.push(("Initiative".into(), first));
        all.push(("Carrying limit".into(), body::limit(c)));
        if let Some(v) = c.vitae() {
            let n = i32::from(v.conscience);
            let own = Figure::count("Conscience", |l| Tally::new(l).add("Conscience", n).count());
            all.push((training::lesson_name(VIRTUE).into(), own));
            let road = Figure::count("Humanity", |_| v.humanity.into());
            all.push((training::lesson_name(HUMANITY).into(), road));
        }
        all
    }
}

/// Keeps the numbers that differ.
fn shifts(before: Vec<(Text, Figure)>, after: Vec<(Text, Figure)>) -> Vec<Shift> {
    before
        .into_iter()
        .zip(after)
        .filter(|((_, a), (_, b))| a.worth != b.worth)
        .map(|((name, before), (_, after))| Shift {
            name,
            before,
            after,
        })
        .collect()
}

#[cfg(test)]
#[path = "growth_tests.rs"]
mod tests;
