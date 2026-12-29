use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn depart_prague(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let chords = |g: &Gate| {
            Bind::ALL
                .iter()
                .map(|&k| g.keys.hint(k))
                .collect::<Vec<_>>()
        };
        if self.settings.is_none() && g.shown_panel() == Panel::Departure {
            // Change the isolated test profile so a reset to defaults fails this check.
            if self.alternate {
                g.settings.audio.values = [87, 72, 61, 83, 79];
                g.settings.scale = 1;
                g.settings.reset_widths();
                g.save_interface();
                g.preset(keys::Set::Mines);
            }
            self.settings = Some(g.settings.clone());
            self.hint = Some(chords(g));
            self.looks = Some(g.lab.profiles.clone());
        }
        let P(i) = g.campaign.journey.room else {
            return Err("Unexpected departure room".into());
        };
        if g.team() != 4 {
            return Err("Party separated before departing".into());
        }
        if g.story.shop.is_some() {
            if self.detour != 1 {
                return Err("Unscheduled shop visit".into());
            }
            if let Some(f) = self.frame("jiri") {
                return Ok(Some(f));
            }
            self.detour = 2;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if g.cinematic() {
            if let Some(talk) = g.story.talk.as_ref()
                && talk.cue == Cue::Commission
            {
                if talk.waiting {
                    if let Some(f) = self.frame("decision") {
                        return Ok(Some(f));
                    }
                    let second = if self.alternate {
                        talk.branch != b"ev_but2"
                    } else {
                        matches!(
                            talk.branch.as_slice(),
                            b"ev_understand" | b"ev_brat" | b"ev_gen"
                        )
                    };
                    press(input, if second { Dik::KEY2 } else { Dik::KEY1 }, t);
                    return Ok(None);
                }
                if talk.speaker == "Ecat"
                    && let Some(f) = self.frame("mandate")
                {
                    return Ok(Some(f));
                }
            }
            return self.lines(g, input, t);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        if !g.ready() {
            return Ok(None);
        }
        let s = &g.campaign.journey.story;
        if !s.chantry.done || s.departure.ready && s.departure.abandoned != self.alternate {
            return Err(format!("Incorrect Ecaterina choice {:?}", s.departure));
        }
        if i == 40 {
            let expected = before.source_xp() + if self.alternate { 5 } else { 15 };
            // Walking and healing on the way can teach a new hint. A hint
            // previously learned may never be forgotten at the boundary.
            if let Some(settings) = &mut self.settings
                && settings.taste.learned.iter().all(|id| g.hint_learned(id))
            {
                settings.taste.learned.clone_from(&g.settings.taste.learned);
            }
            if g.campaign.source_xp() != expected
                || !s.departure.crossed
                || !s.departure.farewell
                || self.settings.as_ref() != Some(&g.settings)
                || self.hint.as_ref() != Some(&chords(g))
                || self.looks.as_ref() != Some(&g.lab.profiles)
            {
                let want = serde_json::to_value(&self.settings).map_err(|e| e.to_string())?;
                let now = serde_json::to_value(&g.settings).map_err(|e| e.to_string())?;
                return Err(format!(
                    "Departure drift {:?} {} vs {expected}, settings {}, hints {}, profiles {}",
                    s.departure,
                    g.campaign.source_xp(),
                    differs(&want, Some(&now)),
                    self.hint.as_ref() == Some(&chords(g)),
                    self.looks.as_ref() == Some(&g.lab.profiles)
                ));
            }
            let mut last = Campaign::read(&g.saves.as_ref().unwrap().join(resume::DEPARTURE))?;
            if last.journey.room != P(12) || last.journey.story.departure.crossed {
                return Err("Lost Prague departure".into());
            }
            last.journey.story.departure.crossed = true;
            let mut expected = last.enter(P(40), 0);
            let mut actual = g.snapshot();
            Self::discovered(g, &mut expected, &actual);
            if self.detour == 7
                && g.new_screen()
                && (self.snapshots.contains("journal") || g.shown_panel() == Panel::Journal)
            {
                story::goals::read(&mut expected, "Goals/The Ringstrasse");
            }
            for c in [&mut expected, &mut actual] {
                c.at = None;
                c.journey.vitae.as_mut().unwrap().clock = 0;
                for m in &mut c.party.others {
                    m.at = None;
                    m.vitality.as_mut().unwrap().clock = 0;
                }
            }
            if actual != expected {
                let v = serde_json::to_value(&expected).unwrap();
                let b = serde_json::to_value(&actual).unwrap();
                return Err(format!(
                    "Transfer changed {:?}, {}",
                    v.as_object()
                        .unwrap()
                        .iter()
                        .filter(|(k, a)| b.get(*k) != Some(*a))
                        .map(|(k, _)| k)
                        .collect::<Vec<_>>(),
                    differs(&v, Some(&b))
                ));
            }
            if self.detour == 3 {
                self.detour = 4;
                return self.mark_tunnel(g, "arrival");
            }
            if self.detour == 4 {
                g.act(h, Action::Open(Panel::Saves));
                self.detour = 5;
                return Ok(None);
            }
            if self.detour == 5 {
                if g.shown_panel() != Panel::Saves {
                    return Err("Cannot review checkpoints".into());
                }
                if let Some(f) = self.frame("slots") {
                    return Ok(Some(f));
                }
                if g.new_screen() {
                    g.settle_slots();
                    if g.ui.ask.is_some() {
                        click_spot(g, input, "Answer(0)", t)?;
                        self.detour = 6;
                    } else {
                        choose_save(g, input, 7, t)?;
                    }
                    return Ok(None);
                }
                g.act(h, Action::ReadSlot(7));
                g.act(h, Action::ReadSlot(7));
                if g.reload.is_none() {
                    return Err("Departure slot unavailable".into());
                }
                self.detour = 6;
                return Ok(None);
            }
            if self.detour != 7 {
                return Err(format!(
                    "Skipped cancellation or merchant at step {}, {:?} / {}",
                    self.detour,
                    g.shown_panel(),
                    g.note
                ));
            }
            if g.campaign.region() != "Vienna" {
                return Err("Wrong chapter heading".into());
            }
            if !self.snapshots.contains("journal") {
                if g.shown_panel() != Panel::Journal {
                    g.act(h, Action::Open(Panel::Journal));
                    return Ok(None);
                }
                return Ok(self.frame("journal"));
            }
            if g.shown_panel() == Panel::Journal {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            if let Some(f) = self.frame("vienna") {
                return Ok(Some(f));
            }
            println!(
                "Phase 39 verified. {} voices, {} XP. Esc, smith, Vienna reload, Prague reload, repeat crossing. {:?}",
                self.spoken,
                g.campaign.xp(),
                s.departure
            );
            self.finished = true;
            return Ok(None);
        }
        if g.shown_panel() == Panel::Departure {
            match self.detour {
                0 => {
                    if let Some(f) = self.frame("departure") {
                        return Ok(Some(f));
                    }
                    self.detour = 1;
                    press(input, Dik::ESCAPE, t);
                }
                2 | 6 => {
                    let tag = if self.detour == 2 {
                        "take-gate"
                    } else {
                        "retake"
                    };
                    if let Some(f) = self.frame(tag) {
                        return Ok(Some(f));
                    }
                    click_action(g, input, Action::Depart, t)?;
                    self.detour += 1;
                }
                _ => {
                    return Err(format!(
                        "Could not use departure menu {} {}",
                        self.detour, g.note
                    ));
                }
            }
            return Ok(None);
        }
        let visit = match (i, self.detour) {
            (12, 1) => Door(P(13)),
            (13, 1) => Smith,
            (13, 2) => Door(P(12)),
            (12, 6) => Door(P(11)),
            _ => s.destination(i),
        };
        self.interact(g, h, visit)
    }
}
