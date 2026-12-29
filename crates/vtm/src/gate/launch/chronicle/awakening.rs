use super::*;
use vtm_game::rpg::dark_ages as da;

// Hold equipment and dice fixed. A stripped prisoner will naturally have
// different numbers, but changing the year must never change this replay.
fn repeat(c: &Campaign) -> (Vec<u8>, u8, u8) {
    let mut a = Gate::equipped_fighter(c, c.wounds);
    let mut b = da::KNIGHT;
    a.mods.step = 1;
    let mut dice = [9, 8, 7, 10, 9, 3, 1, 1, 4, 2, 8, 8, 9, 5, 6]
        .into_iter()
        .cycle();
    let mut vitae = c.vitae().unwrap();
    vitae.pool = 3;
    vitae.next_turn();
    let mut wounded = a;
    wounded.aggravated = 0;
    wounded.wounds = 3;
    wounded.bashing = 1;
    assert!(vitae.pay(1));
    wounded.heal(wounded.boxes(1));
    let results = (
        vitae.pool,
        vitae.allowance(),
        wounded.wounds,
        wounded.bashing,
        a.initiative(6),
        a.penalty(),
        a.attack_pool(da::Attack::Strike),
        a.defense_pool(da::Defense::Dodge(1)),
        a.soak(da::Damage::Lethal, 0, false),
        da::strike(
            &mut a,
            &mut b,
            da::Defense::Dodge(0),
            da::Attack::Strike,
            || dice.next().unwrap(),
        ),
    );
    (serde_json::to_vec(&results).unwrap(), b.wounds, b.bashing)
}
pub(super) fn same_turn(before: &Campaign, after: &Campaign) -> bool {
    let mut copy = after.clone();
    copy.bag = before.bag.clone();
    repeat(before) == repeat(&copy)
}
impl JourneyAudit {
    pub(super) fn awaken_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        if g.playing_intro() {
            self.gate = true;
            if self.skip {
                press(input, Dik::ESCAPE, t);
            } else if g.story.elapsed > 14800 {
                return Ok(self.frame("awakening"));
            }
            return Ok(None);
        }
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if !g.ready() {
            return Ok(None);
        }
        let c = g.snapshot();
        let old = Campaign::read(&g.saves.as_ref().unwrap().join(resume::MEDIEVAL))?;
        // A standalone phase check begins with the collapse save. A full
        // campaign protects the earlier entrance and transfers the live party.
        if &old != self.medieval.as_deref().unwrap_or(before) {
            return Err("The medieval checkpoint changed".into());
        }
        if self.medieval.is_some() && self.snapshots.insert("protected-medieval".into()) {
            println!(
                "Protected Vyšehrad entrance matched. Testing London against the live party at collapse."
            );
        }
        let mut forecast = before.to_london().ok_or("Transfer refused")?;
        let before = &before.sheet(
            before
                .party
                .index(Person::Christof)
                .ok_or("Missing Christof")?,
        );
        let legacy = forecast.journey.story.legacy.as_mut().unwrap();
        if legacy.companions.len() != 2
            || legacy.pack != before.bag
            || legacy.stash != before.stash
            || legacy.first
            || forecast.bag.order != [Item::Knot]
            || forecast.bag.count(Item::Knot) != 1
            || forecast.stash.iter().any(|n| *n != 0)
        {
            return Err("Lost equipment in transit".into());
        }
        legacy.first = true;
        forecast.at = c.at;
        // The first save in London has numbered what is left in the pack.
        forecast.number_goods();
        Self::discovered(g, &mut forecast, &c);
        let v = c.vitae().unwrap();
        let prev = before.vitae().unwrap();
        if !self.gate
            || !c.valid()
            || c != forecast
            || c.to_london().is_some()
            || c.party.size() != 1
            || c.wounds != before.wounds
            || v.pool != prev.pool.saturating_sub(prev.limits().0 / 2)
            || v.humanity != prev.humanity
            || v.aggravated != prev.aggravated
            || c.training != before.training
            || c.study != before.study
            || c.spent_xp() != before.spent_xp()
            || c.trained_gun
            || c.exploding != before.exploding
            || c.double_health != before.double_health
            || c.ledger().0[..4] != before.ledger().0[..4]
            || c.ledger().original() != before.ledger().original() + 25
            || !matches!(c.xp().checked_sub(before.xp()), Some(0 | 1))
            || c.source_xp()
                != (before.journey.story.reward() + 25) / 10
                    + (before.source_xp() - before.journey.story.reward() / 10)
            || g.body() != b"christofrags.nod"
            || !same_turn(before, &c)
        {
            return Err(format!(
                "Awakening transfer error. film {} differs {} turn {} blood {} xp {} vs {}",
                self.gate,
                differs::named(&forecast, &c),
                same_turn(before, &c),
                v.pool,
                c.xp(),
                before.xp()
            ));
        }
        forecast.journey.story.legacy.as_mut().unwrap().version = 2;
        if forecast.valid() {
            return Err("Unknown transfer version allowed".into());
        }
        if self.restored == 0 {
            return self.mark_tunnel(g, "awakening");
        }
        if let Some(f) = self.frame("london") {
            return Ok(Some(f));
        }
        println!(
            "Phase 47 verified. Watched {}. {} lines. {} levels, {} blood, {} Humanity, {} wounds, {} XP. Medieval save, escrow, fixed turn and London reload matched.",
            !self.skip,
            self.spoken,
            c.health(),
            v.pool,
            v.humanity,
            c.wounds,
            c.xp()
        );
        self.finished = true;
        Ok(None)
    }
}
