use super::*;
use Person::{Christof, Wilhem};
use Room::Place as P;

impl JourneyAudit {
    pub(super) fn details(
        &self,
        g: &Gate,
        input: &mut Input,
        t: u32,
        i: Item,
    ) -> Result<(), String> {
        let (x, y) = if g.new_screen() {
            let p = script::place(g, &visible_item(g, i, false)?)?;
            let (x, y) = g.layout().virtual_point(p);
            (x.round() as i32, y.round() as i32)
        } else {
            position(g, Action::Item(i))?
        };
        input.inject(Injection::MouseMove { x, y }, t);
        for down in [true, false] {
            input.inject(
                Injection::MouseButton {
                    button: MouseButton::Right,
                    down,
                },
                t,
            )
        }
        Ok(())
    }
    /// Open the Give submenu with the pointer. A separate frame has to
    /// paint the people before one of them can be clicked.
    pub(super) fn giving(
        &self,
        g: &Gate,
        input: &mut Input,
        t: u32,
        who: Person,
        item: Item,
    ) -> Result<bool, String> {
        if !g.new_screen() {
            click_action(g, input, Action::Give(who, item), t)?;
            return Ok(true);
        }
        let menu = g.ui.menu.as_ref().ok_or("Missing item menu")?;
        let (n, line) = menu
            .rows
            .iter()
            .enumerate()
            .find(|(_, r)| r.text == "Give to")
            .ok_or("Missing Give to")?;
        let sub = line
            .sub
            .iter()
            .position(|r| r.text == who.name())
            .ok_or_else(|| format!("Cannot give {item:?} to {who:?}"))?;
        if menu.hot == Some(n as u8) && menu.sub.is_some() {
            click_spot(g, input, &format!("Menu(1,{sub})"), t)?;
            return Ok(true);
        }
        let at = script::place(g, &format!("Menu(0,{n})"))?;
        let (x, y) = g.layout().virtual_point(at);
        input.inject(
            Injection::MouseMove {
                x: x.round() as i32,
                y: y.round() as i32,
            },
            t,
        );
        Ok(false)
    }
    pub(super) fn door(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
        at: u8,
    ) -> Result<Option<String>, String> {
        if g.shown_panel() == Panel::World {
            keypress(g, input, Bind::Map, t);
            return Ok(self.frame(&format!("route-{}-{at}", self.routes)));
        }
        if g.shown_panel() != Panel::Map {
            return Err(format!(
                "Unexpected {:?} in {}",
                g.shown_panel(),
                g.campaign.title()
            ));
        }
        let n = g
            .sites
            .iter()
            .position(|s| s.kind == SiteKind::Prague(prague::Visit::Door(P(at))))
            .ok_or_else(|| format!("Missing route to {at}"))?;
        if map_site(g, input, n, t)? {
            self.routes += 1;
        }
        Ok(None)
    }
    pub(super) fn guide(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        if g.objective_target().is_none() {
            return Err(format!("No route at {}: {}", g.campaign.title(), g.note));
        }
        keypress(g, input, Bind::Route, t);
        self.routes += 1;
        Ok(None)
    }

    pub(super) fn company(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        if !before.journey.vitae.is_some_and(|v| v.instructed)
            || c.floors != before.floors
            || c.journey.oath != before.journey.oath
        {
            return Err("Bad company origin".into());
        }
        if g.cinematic() {
            if g.story
                .talk
                .as_ref()
                .is_some_and(|t| t.cue == Cue::Pledge && t.speaker == "Wilhem")
                && let Some(s) = self.frame("pledge")
            {
                return Ok(Some(s));
            }
            return self.lines(g, input, t);
        }
        if !g.ready() {
            return Ok(None);
        }
        let s = &c.journey.story;
        if self.check_turns && c.journey.room == P(12) && self.restored == 0 {
            return self.company_turn(g, input, t, h);
        }
        if c.journey.room == Room::Refuge {
            return self.guide(g, input, t);
        }
        if !s.joined
            || g.team() != 2
            || g.units[1].id == 0
            || g.units[1].id == g.hero().id
            || g.hero().person != Some(c.party.lead)
            || g.units[1].person == g.hero().person
            || !g.units[1].f.vampire
            || s.fealty != if self.alternate { 2 } else { 1 }
        {
            return Err(format!(
                "Missing coterie at {}. {} / {} / {:?}",
                c.title(),
                s.fealty,
                s.joined,
                g.note
            ));
        }
        let saved = || Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"));
        match c.journey.room {
            P(n) if self.alternate && (11..20).contains(&self.detour) && n != 17 => {
                let (from, to) = [
                    (12, 13),
                    (13, 12),
                    (12, 14),
                    (14, 12),
                    (12, 15),
                    (15, 24),
                    (24, 16),
                    (16, 24),
                    (24, 15),
                ][(self.detour - 11) as usize];
                if n != from {
                    return Err(format!("Expected {from}. Reached {n}"));
                }
                if g.shown_panel() == Panel::Map {
                    self.detour += 1;
                }
                return self.door(g, input, t, to);
            }
            P(6) if self.detour < 8 => {
                match self.detour {
                    0 => {
                        if c.source_xp() != before.source_xp() + 5 {
                            return Err("Wrong fealty grant".into());
                        }
                        if let Some(frame) = self.frame("coterie") {
                            return Ok(Some(frame));
                        }
                        click_action(g, input, Action::Focus(Wilhem), t)?;
                    }
                    1 => {
                        if c.party.lead != Wilhem
                            || g.hero().f.weapon != Weapon::Halberd
                            || c.vitae().unwrap().limits() != (13, 1)
                        {
                            return Err("Wrong Wilhem sheet".into());
                        }
                        keypress(g, input, Bind::Inventory, t);
                    }
                    2 => {
                        if let Some(frame) = self.frame("halberd") {
                            return Ok(Some(frame));
                        }
                        click_action(g, input, Action::Slot(Slot::Main), t)?;
                    }
                    3 => {
                        if c.bag.worn(Item::Halberd) {
                            return Err("Cannot unequip polearm".into());
                        }
                        if let Some(frame) = self.frame("trade") {
                            return Ok(Some(frame));
                        }
                        self.details(g, input, t, Item::Halberd)?;
                    }
                    4 => {
                        if let Some(frame) = self.frame("give") {
                            return Ok(Some(frame));
                        }
                        if !self.giving(g, input, t, Christof, Item::Halberd)? {
                            return Ok(None);
                        }
                    }
                    5 => {
                        if c.bag.count(Item::Halberd) != 0
                            || c.party.others[0].bag.count(Item::Halberd) != 1
                        {
                            return Err("Trade did not conserve gear".into());
                        }
                        g.reload = Some(saved()?);
                    }
                    6 => {
                        if c.party.lead != Wilhem || c.bag.count(Item::Halberd) != 0 {
                            return Err("Lost selected actor on load".into());
                        }
                        click_action(g, input, Action::Focus(Christof), t)?;
                    }
                    _ => {
                        if c.party.lead != Christof
                            || c.bag.count(Item::Halberd) != 1
                            || c.vitae()
                                != before.vitae().map(|mut v| {
                                    v.strength = 0;
                                    v.next_turn();
                                    v
                                })
                        {
                            return Err(format!(
                                "Wrong lead or sheet after trading. {:?} {:?}",
                                c.party.lead,
                                c.vitae()
                            ));
                        }
                    }
                }
                self.detour += 1;
                return Ok(None);
            }
            P(17) if g.shown_panel() == Panel::Training => {
                if !s.coffin || !s.haven {
                    return Err("Wrong sarcophagus".into());
                }
                let cost = if before.training[0] { 80 } else { 60 };
                let spent = before.spent_xp() + cost;
                if self.detour == 8 {
                    if let Some(frame) = self.frame("coffin") {
                        return Ok(Some(frame));
                    }
                    click_action(g, input, Action::Train(0), t)?;
                    self.detour = 9;
                } else if self.detour == 9 {
                    if !c.training[0] || c.spent_xp() != spent {
                        return Err(format!("Advance failed {} {}", g.note, c.available_xp()));
                    }
                    if g.new_screen() {
                        // The learned dot no longer has a plus. Nothing is
                        // marked and the Learn button must be gone as well.
                        if script::place(g, "Button(Other(5200))").is_ok()
                            || script::place(g, "Button(Other(5301))").is_ok()
                        {
                            return Err("The same lesson is still for sale".into());
                        }
                    } else {
                        click_action(g, input, Action::Train(0), t)?;
                    }
                    self.detour = 10;
                } else {
                    if c.spent_xp() != spent {
                        return Err("Repeated a lesson".into());
                    }
                    self.detour = 11;
                    g.reload = Some(saved()?);
                }
                return Ok(None);
            }
            P(15) if s.fed && s.crossed => {
                if !self.gate {
                    if c.source_xp() != before.source_xp() + 15
                        || c.vitae().unwrap().pool != before.vitae().unwrap().pool + 2
                        || !s.coffin
                        || !c.training[0]
                        || c.party.others[0].training[0]
                    {
                        return Err(format!("Bridge state {} / {:?}", c.xp(), s));
                    }
                    self.gate = true;
                    g.reload = Some(saved()?);
                    return Ok(None);
                }
                if let Some(f) = self.frame("bridge") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 32 verified. {} voices, fealty {}, two distinct sheets. Traded one halberd, coffin advanced once. {} XP and {} available after reload.",
                    self.spoken,
                    s.fealty,
                    c.xp(),
                    c.available_xp()
                );
                self.finished = true;
                return Ok(None);
            }
            _ => (),
        }
        self.guide(g, input, t)
    }
}
impl JourneyAudit {
    fn company_turn(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        if self.detour == 8 {
            let i = (g.team()..g.units.len())
                .min_by_key(|&i| g.range(i) as u32)
                .ok_or("Missing the Order")?;
            self.detour = 9;
            if !g.walk_to(h, HERO, g.units[i].at, Goal::Enemy(i)) {
                return Err("No path to the Order".into());
            }
            return Ok(None);
        }
        if self.detour == 9 {
            let i = (g.team()..g.units.len())
                .min_by_key(|&i| g.range(i) as u32)
                .unwrap();
            g.rng = 6;
            if !g.alert(h, Some(i)) {
                return Err("No sight to the Order".into());
            }
            self.detour = 10;
            return Ok(self.frame("initiative"));
        }
        if !matches!(g.phase, Phase::Player | Phase::React) {
            return Ok(None);
        }
        let lead = g.campaign.party.lead;
        if self.detour == 10 {
            if lead != Christof || !g.usable(Action::Delay) {
                return Err(format!("Wrong order {:?}", g.order));
            }
            keypress(g, input, Bind::Delay, t);
            self.detour = 11;
            return Ok(None);
        }
        if self.detour == 11 {
            if lead != Wilhem || !g.can_guard(Defense::Dodge(0), 0) {
                return Err(format!(
                    "No Wilhem defense {lead:?} {} {:?} {:?}",
                    g.note, g.order, g.phase
                ));
            }
            keypress(g, input, Bind::Slot8, t);
            self.detour = 12;
            return Ok(None);
        }
        if lead != Christof
            || !g.rules.delayed
            || g.turns[0].guard == Defense::None
            || g.target.is_none()
            || g.turns[0].target.is_none()
        {
            return Err(format!(
                "Missing reservations {:?} / {} / {} / {:?} / {:?} / {:?} / {}",
                lead,
                g.round,
                g.rules.delayed,
                g.turns[0].guard,
                g.target,
                g.turns[0].target,
                g.note
            ));
        }
        if let Some((saved, loading)) = self.frozen.take() {
            if loading {
                if g.history.first().map(String::as_str) != Some("Saved turn restored.")
                    || g.turn_snapshot()? != saved
                {
                    return Err(format!(
                        "Lost personal turns {} {:?}",
                        g.note,
                        g.history.first()
                    ));
                }
                println!(
                    "Exact combat turn restored. Wilhem defending with Christof delayed, both targets, pools, positions and dice restored."
                );
                self.restored = 1;
                self.detour = 8;
                g.reload = Some(g.checkpoint.clone());
            } else {
                g.settle_saves();
                if g.note != "Quicksave written." {
                    return Err(format!("Save rejected: {}", g.note));
                }
                self.frozen = Some((saved, true));
                keypress(g, input, Bind::QuickLoad, t);
            }
        } else {
            self.frozen = Some((to_be_saved(g)?, false));
            keypress(g, input, Bind::QuickSave, t);
            return Ok(self.frame("defense"));
        }
        Ok(None)
    }
}

impl JourneyAudit {
    pub(super) fn stationary(g: &Gate, h: &Handle) -> Result<(), String> {
        if g.turns.iter().any(|t| !t.follow.is_empty()) {
            return Err("A follow route survived the stop".into());
        }
        for u in g.units.iter().take(g.team()) {
            if let Some(Some(clip)) = h.on(u.id, |r, i, _| {
                r.anims[i]
                    .as_ref()
                    .and_then(|a| a.player.layer(vtm_game::anim::player::LayerId::Base))
                    .map(|l| String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase())
            }) && (clip.contains("run") || clip.contains("walk"))
            {
                return Err(format!(
                    "{} still moving in {:?}: {clip}",
                    u.name(),
                    g.phase
                ));
            }
        }
        Ok(())
    }
    pub(super) fn scout(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        use Person::Serena;
        if self.phase != 37 || g.team() != 3 || self.steps > 850 {
            return Err(format!(
                "Company test expects the court checkpoint. Step {} / {:?}",
                self.detour, g.note
            ));
        }
        if !g.ready() {
            return Ok(None);
        }
        let c = &g.campaign;
        if self.detour > 0 {
            let at = g.units[c.party.index(Christof).unwrap()].at;
            if !g
                .carried_lights()
                .iter()
                .flatten()
                .any(|l| distance(l.at, [at[0], at[1], at[2] + 2.25 * METRE]) < 0.1)
            {
                return Err(format!(
                    "Torch separated from Christof at step {}",
                    self.detour
                ));
            }
        }
        match self.detour {
            // The save may have somebody else in front.
            0 if c.party.lead != Christof => {
                click_action(g, input, Action::Focus(Christof), t)?;
                self.steps += 1;
                return Ok(None);
            }
            // It may also hold a torch that burns already.
            0 if c.bag.lit => (),
            0 => g.act(h, Action::Item(Item::Torch)),
            1 => click_action(g, input, Action::Link(Christof), t)?,
            2 => click_action(g, input, Action::Link(Serena), t)?,
            3 => click_action(g, input, Action::Focus(Wilhem), t)?,
            4 => {
                if c.party.lead != Wilhem || c.party.others.iter().any(|p| !p.waiting) {
                    return Err("Hold or selection failed".into());
                }
                let from = g.hero().at;
                let tree = g.map.tree(from);
                let dest = g
                    .map
                    .faces
                    .iter()
                    .map(|f| f.centre)
                    .find(|&p| {
                        (530.0..720.).contains(&distance(from, p))
                            && g.map
                                .route(&tree, from, p)
                                .is_some_and(|r| nav::length(from, &r) < 800.)
                    })
                    .ok_or("Missing scouting route")?;
                if !g.walk_to(h, HERO, dest, Goal::Ground) {
                    return Err("Cannot scout".into());
                }
            }
            5 => {
                if c.party.others.iter().enumerate().any(|(i, m)| {
                    let old = before.sheet(before.party.index(m.person).unwrap());
                    distance(g.units[i + 1].at, old.at.unwrap()) > 3. || g.range(i + 1) < 390.
                }) {
                    return Err("Waiting party moved".into());
                }
                if let Some(shot) = self.frame("split") {
                    return Ok(Some(shot));
                }
                click_action(g, input, Action::Focus(Christof), t)?;
            }
            6 => {
                if c.party.lead != Christof || !c.party.waiting {
                    return Err("Selection lost hold".into());
                }
                g.reload = Some(Campaign::read(
                    &g.saves.as_ref().unwrap().join("autosave.json"),
                )?);
            }
            7 => {
                if !c.party.waiting || g.range(c.party.index(Wilhem).unwrap()) < 390. {
                    return Err("Hold did not persist".into());
                }
                click_action(g, input, Action::Focus(Wilhem), t)?;
            }
            8 => click_action(g, input, Action::Regroup, t)?,
            9 => {
                if !g.turns.iter().any(|v| !v.follow.is_empty()) {
                    return Ok(None);
                }
                g.act(h, Action::ToggleTurns);
            }
            10 => {
                if !g.rules.stepping {
                    return Err("Manual initiative did not start".into());
                }
                Self::stationary(g, h)?;
                g.act(h, Action::ToggleTurns);
            }
            _ => {
                if g.turns.iter().any(|v| !v.follow.is_empty()) || g.range(1) > 180. {
                    return Ok(None);
                }
                Self::stationary(g, h)?;
                let gaps: Vec<_> = g.units[..3]
                    .windows(2)
                    .map(|p| distance(p[0].at, p[1].at))
                    .collect();
                if gaps.iter().any(|x| !(130.0..=166.).contains(x)) {
                    return Err(format!("Bad spacing {gaps:?}"));
                }
                if let Some(shot) = self.frame("together") {
                    return Ok(Some(shot));
                }
                println!(
                    "Company verified. Two held, scout, swap twice, torch ownership, reload, regroup, turn stop, spacing {gaps:?}."
                );
                self.formed = true;
                self.detour = 0;
                g.reload = Some(before.clone());
                return Ok(None);
            }
        }
        self.detour += 1;
        Ok(None)
    }
}
