//! Short, isolated walks between chapter checkpoints. Use normal inputs, scene
//! loading and the same save reader as the player. Keep only the proof frames.
mod abbey;
mod awakening;
mod castle;
mod cathedral;
mod chantry;
mod company;
mod departure;
mod docks;
mod economy;
mod embrace;
mod factory;
mod guns;
mod heart;
mod hex;
mod home;
mod london;
mod north;
mod powers;
mod prison;
mod returning;
mod sewers;
mod society;
mod temple;
mod tower;
mod tunnels;
mod vials;
mod vienna;
mod voyage;
mod warehouse;
use super::*;
use prague::{Room, dialogue::Cue};

/// Lost fights in one encounter before the check helps its own party.
const HONEST: u8 = 4;

#[derive(Default)]
pub(super) struct JourneyAudit {
    pub(super) phase: u8,
    pub(super) finished: bool,
    pub(super) alternate: bool,
    pub(super) skip: bool,
    pub(super) coverage: u8,
    snapshots: std::collections::BTreeSet<String>,
    retries: u32,
    failed_encounter: Option<(Room, usize, u8)>,
    helped: u8,
    trod: Option<(u32, usize, Pos)>,
    /// Who led before the others were dressed.
    led: Option<Person>,
    ordered: Option<(u32, u16)>,
    /// When the last purchase was clicked.
    bought: u64,
    knight_trial: Option<(u32, Option<u64>)>,
    battles: u32,
    detour: u8,
    pub(super) check_turns: bool,
    pub(super) loot_test: bool,
    pub(super) company_test: bool,
    pub(super) powers: powers::Practice,
    pub(super) effects_test: bool,
    pub(super) formed: bool,
    medieval: Option<Box<Campaign>>,
    frozen: Option<(Vec<u8>, bool)>,
    restored: u8,
    gate: bool,
    steps: u32,
    routes: u32,
    spoken: usize,
    settings: Option<interface::Settings>,
    hint: Option<Vec<String>>,
    looks: Option<lighting::Profiles>,
}

impl JourneyAudit {
    /// The protected slot is written on entering the sepulchre. The party
    /// can still move, heal and spend items before the final conversation.
    pub(super) fn entering(&mut self, next: &Campaign) {
        if self.phase == 46
            && next.journey.room == Room::Place(74)
            && !next.journey.story.castle.fallen
            && next.at.is_none()
        {
            self.medieval = Some(Box::new(next.clone()));
        }
    }

    /// Carry the live world across chapter checks. The saved copies are
    /// diagnostic snapshots only. No injected levels, gear or chapter loads.
    pub(super) fn advance(&mut self, g: &Gate) -> Result<Campaign, String> {
        let next = match self.phase {
            0 => 29,
            47 => 49, // Separate firing-range exercise shares the awakening save.
            57 => 59, // The extended factory route replays the same quest.
            29..=59 => self.phase + 1,
            _ => return Err("No next campaign leg.".into()),
        };
        let before = g.snapshot();
        if !before.valid()
            || before.double_health != g.checkpoint.double_health
            || before.exploding != g.checkpoint.exploding
        {
            return Err(format!("Invalid handoff in {}.", before.title()));
        }
        let dir = g.saves.as_ref().ok_or("Missing test profile.")?;
        before.save(&dir.join(format!("leg-{next}.json")))?;
        if matches!(self.phase, 30 | 56) {
            let path = dir.join("quick.json");
            saver::settle(&path);
            if path.exists() {
                std::fs::copy(path, dir.join(format!("turn-{}.json", self.phase)))
                    .map_err(|e| e.to_string())?;
            }
        }
        println!(
            "Campaign leg {next} from {}. {} XP, {} members, {} mine kills.",
            before.title(),
            before.xp(),
            before.party.size(),
            before.total()
        );
        *self = Self {
            phase: next,
            medieval: if next == 47 {
                self.medieval.take()
            } else {
                None
            },
            check_turns: matches!(next, 30 | 60),
            alternate: next == 60,
            skip: (34..60).contains(&next),
            ..Self::default()
        };
        Ok(before)
    }
    fn frame(&mut self, label: &str) -> Option<String> {
        self.snapshots
            .insert(label.to_owned())
            .then(|| label.into())
    }

    fn lines(&mut self, g: &Gate, input: &mut Input, t: u32) -> Result<Option<String>, String> {
        if let Some(label) = g.story.shot_sample() {
            if self.skip && g.story.talk.is_none() {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            if let Some(frame) = self.frame(label) {
                return Ok(Some(frame));
            }
        }
        if g.story.castle_ms > 0 {
            if self.skip {
                press(input, Dik::ESCAPE, t);
            } else if g.story.castle_ms > 9_400
                && let Some(art) = self.frame("beast")
            {
                return Ok(Some(art));
            }
            return Ok(None);
        }
        if let Some(talk) = &g.story.talk {
            if talk.cue == Cue::CastleFall
                && talk.speaker == "Anezka"
                && let Some(art) = self.frame("anezka")
            {
                return Ok(Some(art));
            }
            if talk.delay {
                if talk.cue == Cue::Awaken {
                    let shot = match (talk.pauses, talk.timer) {
                        (2, 0..=1550) => Some("first-vitae"),
                        (3, 0..=2550) => Some("drinking"),
                        (5, 0..=2450) => Some("cross"),
                        (6, 0..=1850) => Some("cross-toss"),
                        _ => None,
                    };
                    if let Some(label) = shot {
                        return Ok(self.frame(label));
                    }
                }
                if talk.cue == Cue::OrsiToss && talk.pauses == 1 && talk.timer < 2100 {
                    return Ok(self.frame("window"));
                }
                if talk.cue == Cue::OrsiToss && talk.pauses == 2 && talk.timer < 1800 {
                    return Ok(self.frame("molten"));
                }
                if self.phase == 47
                    && talk.cue == Cue::FirstMember
                    && talk.pauses == 3
                    && talk.timer < 280
                {
                    return Ok(self.frame("punch"));
                }
                return Ok(None);
            }
            if talk.waiting {
                if matches!(talk.cue, Cue::OfferVuk | Cue::LibussaHelp) {
                    let take = self.detour
                        + u8::from(
                            talk.cue == Cue::LibussaHelp && self.snapshots.contains("decline"),
                        );
                    if let Some(frame) = self.frame(&format!("choice-{:?}-{take}", talk.cue)) {
                        return Ok(Some(frame));
                    }
                    let v = if talk.cue == Cue::OfferVuk {
                        if self.detour == 1 {
                            1
                        } else if self.check_turns {
                            2
                        } else {
                            usize::from(self.alternate)
                        }
                    } else {
                        usize::from(self.alternate && self.snapshots.insert("decline".into()))
                    };
                    click_action(g, input, Action::Answer(v), t)?;
                    return Ok(None);
                }
                if talk.cue == Cue::SistersNY
                    && let Some(f) = self.frame("sisters-choice")
                {
                    return Ok(Some(f));
                }
                if talk.cue == Cue::HeartChoice && !self.snapshots.contains("heart-choice") {
                    let path = g.saves.as_ref().unwrap().join("choice.json");
                    let c = g.snapshot();
                    c.save(&path)?;
                    if Campaign::read(&path)? != c {
                        return Err("Heart save changed".into());
                    }
                    return Ok(self.frame("heart-choice"));
                }
                if talk.cue == Cue::HeartChoice {
                    click_action(g, input, Action::Answer(usize::from(self.alternate)), t)?;
                    return Ok(None);
                }
                press(
                    input,
                    if self.alternate && talk.cue == Cue::MeetLily {
                        Dik::KEY3
                    } else if self.alternate
                        && talk.choices.len() > 1
                        && (talk.cue != Cue::Mercurio || talk.branch == b"ev_1")
                    {
                        Dik::KEY2
                    } else {
                        Dik::KEY1
                    },
                    t,
                );
            } else {
                if matches!(talk.cue, Cue::MendelShem | Cue::GarinolShem)
                    && let Some(f) = self.frame(if talk.cue == Cue::MendelShem {
                        "blessing"
                    } else {
                        "garinol"
                    })
                {
                    return Ok(Some(f));
                }
                if (self.phase >= 43
                    || matches!(
                        talk.cue,
                        Cue::Siege
                            | Cue::Locket
                            | Cue::ErikFreed
                            | Cue::Ardan
                            | Cue::Vaclav
                            | Cue::ReturnArm
                            | Cue::Missing
                            | Cue::AnezkaLetter
                            | Cue::Missing2
                            | Cue::SerenaHaven
                            | Cue::Brandl
                            | Cue::Triplets
                            | Cue::OrsiMission
                            | Cue::MeetOrsi
                            | Cue::MeetLuther
                            | Cue::LutherDawn
                            | Cue::CellOrsi
                            | Cue::SerenaCorpse
                            | Cue::CellFreedom
                            | Cue::TeutonPatrol
                            | Cue::AinkurnRoom
                            | Cue::WarRoom
                            | Cue::Captured
                            | Cue::Exchange
                    ))
                    && let Some(f) = self.frame(talk.cue.file())
                {
                    return Ok(Some(f));
                }
                if talk.cue == Cue::Palette
                    && matches!(talk.line, 2 | 3 | 5 | 7)
                    && let Some(f) = self.frame(&format!("palette-{}", talk.speaker))
                {
                    return Ok(Some(f));
                }
                if talk.cue == Cue::MeetLuther
                    && talk.speaker.starts_with("Luth")
                    && let Some(f) = self.frame("luther")
                {
                    return Ok(Some(f));
                }
                if talk.cue == Cue::Mercurio
                    && let Some(f) = self.frame("mercurio")
                {
                    return Ok(Some(f));
                }
                if !talk.voiced && (talk.cue != Cue::HausLook || talk.text.is_empty()) {
                    return Err(format!("Missing voice {:?} line {}", talk.cue, talk.line));
                }
                if talk.cue == Cue::Witness
                    && talk.speaker == "Ecat"
                    && let Some(f) = self.frame("observers")
                {
                    return Ok(Some(f));
                }
                self.spoken += usize::from(talk.voiced);
                press(input, if self.skip { Dik::ESCAPE } else { Dik::SPACE }, t);
            }
        } else if g.story.change_ms > 1600
            && let Some(f) = self.frame("erik")
        {
            return Ok(Some(f));
        } else if g.story.originals.follows(Cue::SerenaCorpse)
            && let Some(f) = self.frame("cell-lever")
        {
            return Ok(Some(f));
        } else if g.playing_intro() {
            if let Some(f) = self.frame("film") {
                return Ok(Some(f));
            }
            if self.skip {
                press(input, Dik::ESCAPE, t);
            }
        }
        Ok(None)
    }

    fn fight(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        // A previous chapter may have left Powers or a filtered list in
        // front. Number keys always operate on the visible page.
        if g.new_screen()
            && g.phase == Phase::Player
            && g.shown_panel() == Panel::World
            && !g.bar_arranged()
            && g.ready()
        {
            click_spot(g, input, "Button(Other(710))", t)?;
            return Ok(None);
        }
        if g.phase == Phase::Defeat {
            if g.waiting_for_results() {
                return Ok(None);
            }
            // An encounter restarts from an exploration checkpoint. A death
            // in a later room (or after a confirmed win) belongs to a new
            // encounter. Keep the chapter total for the balance report.
            let room = g.checkpoint.journey.room;
            let down = g.checkpoint.level().defeated.len();
            let attempts = match self.failed_encounter {
                Some((r, n, k)) if (r, n) == (room, down) => k + 1,
                _ => 1,
            };
            self.failed_encounter = Some((room, down, attempts));
            if attempts == HONEST + 1 {
                self.helped += 1;
                println!(
                    "Help {}. {HONEST} retries lost in {}, {down} defeated. From here the check mends its party and weakens the foes of this encounter.",
                    self.helped,
                    g.campaign.title()
                );
            }
            if attempts > 2 * HONEST {
                return Err(format!(
                    "Lost even with help in {}, {down} defeated, {} retries in chapter",
                    g.campaign.title(),
                    self.retries
                ));
            }
            self.retries += 1;
            if g.new_screen() {
                click_action(g, input, Action::Restart, t)?;
            } else {
                keypress(g, input, Bind::Retry, t);
            }
            return Ok(None);
        }
        if !g.ready() {
            return Ok(None);
        }
        self.lend_a_hand(g);
        // This player never holds the Beast back.
        if g.beast_rides() {
            if g.beast_asks() {
                if let Some(f) = self.frame("frenzy") {
                    return Ok(Some(f));
                }
                keypress(g, input, Bind::End, t);
            }
            return Ok(None);
        }
        if self.phase >= 49
            && g.phase == Phase::React
            && g.maneuver().fire().is_some()
            && let Some(f) = self.frame("incoming")
        {
            return Ok(Some(f));
        }
        if self.phase >= 49
            && g.phase == Phase::Player
            && !g.hero().acted
            && g.shown_panel() == Panel::World
            && let Some(f) = self.frame("contact")
        {
            return Ok(Some(f));
        }
        if matches!(self.phase, 51 | 52) && g.can_resist_bond() {
            if let Some(f) = self.frame("oath") {
                return Ok(Some(f));
            }
            if !self.alternate {
                self.gate = true;
                g.act(h, Action::ResistBond);
                if g.can_resist_bond() {
                    return Err("Repeated resistance".into());
                }
                return Ok(None);
            }
        }
        if matches!(self.phase, 59 | 60) && g.phase == Phase::Player && !g.hero().acted {
            if self.snapshots.contains("aim-vozhd") && !self.snapshots.contains("aim-cancelled") {
                let Panel::Targeting(to, attack, _) = g.shown_panel() else {
                    return Err("Preview closed on its own.".into());
                };
                if !matches!(attack.aimed(), Some((_, Location::Head, _)))
                    || g.units[to].kind != Kind::Resident(crate::gate::chronicle::Resident::Vozhd)
                {
                    return Err("Lost called target.".into());
                }
                let before = g.snapshot();
                g.act(h, Action::Close);
                if g.shown_panel() != Panel::World || g.hero().acted || before != g.snapshot() {
                    return Err("Preview spent an action or a resource.".into());
                }
                self.snapshots.insert("aim-cancelled".into());
            } else if !self.snapshots.contains("aim-vozhd")
                && g.shown_panel() == Panel::World
                && let Some(i) = (g.team()..g.units.len()).find(|&i| {
                    g.units[i].alive()
                        && g.units[i].kind
                            == Kind::Resident(crate::gate::chronicle::Resident::Vozhd)
                        && g.can_hit(h, 0, i, g.primary())
                })
                && let Some((mode, _, _)) = g.primary().aimed()
                && g.aim_at(i, g.primary(), targeting::Origin::World)
            {
                g.act(
                    h,
                    Action::AimPart(Attack::called(mode, Location::Head, false)),
                );
                return Ok(self.frame("aim-vozhd"));
            }
        }
        // A closed route and a binding are different. Use the same
        // Willpower shortcut as the HUD. If Willpower is exhausted,
        // take a legal stationary action or pass, never walk in place.
        if g.phase == Phase::Player
            && !g.hero().acted
            && g.shown_panel() == Panel::World
            && g.hero().hostile().bound()
        {
            if g.can_plan(Plan::Will) {
                let label = if g.following() {
                    "break-free-follow"
                } else {
                    "break-free"
                };
                if let Some(frame) = self.frame(label) {
                    return Ok(Some(frame));
                }
                if self.snapshots.insert(format!("{label}-click")) && !blank(g) {
                    click_action(g, input, Action::Plan(Plan::Will), t)?;
                } else {
                    keypress(g, input, Bind::Spend, t);
                }
                return Ok(None);
            }
            if g.target.is_none_or(|i| !g.can_hit(h, HERO, i, g.primary())) {
                keypress(g, input, Bind::End, t);
                return Ok(None);
            }
        }
        if self.break_ring(g, h) {
            return Ok(None);
        }
        if self.phase >= 49 && self.modern_fight(g, h)? {
            return Ok(None);
        }
        if self.phase >= 33
            && matches!(g.phase, Phase::Player | Phase::React)
            && g.shown_panel() == Panel::World
            && g.hero().f.wounds >= 3
            && g.usable(Action::Heal)
        {
            keypress(g, input, Bind::Slot11, t);
            return Ok(None);
        }
        if self.phase >= 33
            && g.phase == Phase::React
            && matches!(
                g.units[g.current()].kind,
                Kind::Resident(Resident::Mercurio)
            )
            && let Some(f) = self.frame("sweep")
        {
            return Ok(Some(f));
        }
        if g.shown_panel() == Panel::World
            && g.phase == Phase::Player
            && !g.hero().acted
            && g.rules.grip.is_some_and(|p| p.clinch)
        {
            if g.can_plan(Plan::Escape) {
                g.act(h, Action::Plan(Plan::Escape));
            } else if g.can_plan(Plan::Pain) {
                keypress(g, input, Bind::Pain, t);
            } else if g.can_plan(Plan::Single(Attack::Crush)) {
                keypress(g, input, Bind::Proceed, t);
            } else {
                keypress(g, input, Bind::End, t);
            }
            return Ok(None);
        }
        if g.shown_panel() == Panel::World
            && g.phase == Phase::Player
            && ["Out of reach", "No movement left", "No route"]
                .iter()
                .any(|s| g.note.starts_with(s))
        {
            keypress(g, input, Bind::End, t);
            return Ok(None);
        }
        if g.shown_panel() == Panel::World
            && g.phase == Phase::Player
            && !g.hero().acted
            && g.rules.extra.is_some()
        {
            keypress(g, input, Bind::Proceed, t);
            return Ok(None);
        }
        if g.shown_panel() == Panel::World
            && matches!(g.phase, Phase::Player | Phase::React)
            && g.can_plan(Plan::Pair(Defense::Parry(0), Attack::Strike))
            && g.hero().f.wounds < 4
            && (g.phase == Phase::React || (g.round % 2 == 1 && g.order.len() >= 3))
        {
            keypress(g, input, Bind::Multi, t);
            return Ok(None);
        }
        if self.phase == 35
            && g.phase == Phase::React
            && let Some(f) = self.frame("fist")
        {
            return Ok(Some(f));
        }
        let key = match g.shown_panel() {
            Panel::Targeting(..) => {
                keypress(g, input, Bind::Proceed, t);
                return Ok(None);
            }
            Panel::World => match g.phase {
                Phase::Player if g.hero().acted => Dik::SPACE,

                Phase::Player if g.hero().f.wounds >= 4 && g.usable(Action::Heal) => Dik::Q,
                Phase::Player if g.target.is_some_and(|i| g.range(i) > g.reach(0) + 0.01) => {
                    if g.movable() && g.remaining > 1. && !g.note.starts_with("No movement left") {
                        Dik::W
                    } else {
                        Dik::SPACE
                    }
                }
                Phase::Player if !g.usable(Action::Select(Attack::Strike)) => Dik::SPACE,
                Phase::Player => {
                    self.battles += 1;
                    if self.battles.is_multiple_of(3) && g.usable(Action::Select(Attack::Great)) {
                        Dik::G
                    } else {
                        Dik::A
                    }
                }
                Phase::React
                    if g.hero().f.defense_pool(Defense::Parry(0)) > 0
                        && g.hero().acted
                        && g.hero().f.wounds < 4 =>
                {
                    Dik::P
                }
                Phase::React => Dik::SPACE,
                _ => return Ok(None),
            },
            // A patrol can find the company in the moment the map is asked for.
            Panel::Map => Dik::ESCAPE,
            _ => return Err(format!("Unexpected combat screen {:?}", g.shown_panel())),
        };
        control_key(g, input, key, t);
        Ok(None)
    }

    /// The check plays plainly and proves the story, not the balance. Where it lost
    /// too often its party stands unhurt and one wound fells a foe. Every blow,
    /// death, reward and save still goes through the rules of the game.
    fn lend_a_hand(&self, g: &mut Gate) {
        let here = (
            g.checkpoint.journey.room,
            g.checkpoint.level().defeated.len(),
        );
        if self.frozen.is_some()
            || !matches!(self.failed_encounter, Some((r, n, k)) if (r, n) == here && k > HONEST)
        {
            return;
        }
        let team = g.team();
        for (i, u) in g.units.iter_mut().enumerate().filter(|(_, u)| u.alive()) {
            let f = &mut u.f;
            if i < team {
                (f.wounds, f.bashing, f.aggravated) = (0, 0, 0);
            } else if u.engaged {
                f.wounds = f.wounds.max(f.health() - 1);
            }
        }
    }

    /// No blow counts against a boss behind rings until the party has stepped
    /// on every one. Walk onto the nearest, and try only once from each place.
    fn break_ring(&mut self, g: &mut Gate, h: &Handle) -> bool {
        if g.shown_panel() != Panel::World
            || g.phase != Phase::Player
            || !g.movable()
            || g.remaining < 1.
        {
            return false;
        }
        let at = g.hero().at;
        let from = (g.round, g.turn, at);
        if self.trod == Some(from) {
            return false;
        }
        let Some(ring) = g.units[g.team()..]
            .iter()
            .filter(|u| u.alive() && u.engaged)
            .flat_map(|u| u.condition.boss.wards.iter().copied())
            .min_by(|a, b| distance(*a, at).total_cmp(&distance(*b, at)))
        else {
            return false;
        };
        self.trod = Some(from);
        g.walk_to(h, HERO, ring, Goal::Ground)
    }

    fn watch(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        use vtm_game::rpg::dark_ages::Damage;
        let c = &g.campaign;
        if !before.journey.reported
            || c.journey.oath != before.journey.oath
            || c.floors != before.floors
            || (Fighter {
                armor: 0,
                ..g.hero().f
            })
            .soak(Damage::Lethal, 0, false)
                != 0
            || g.hero().f.vampire
        {
            return Err("Patrol changed the mines, oath or mortal soak".into());
        }
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        let j = &c.journey;
        if g.phase != Phase::Explore {
            if self.check_turns
                && matches!(g.phase, Phase::Player | Phase::React)
                && g.ready()
                && g.shown_panel() == Panel::World
            {
                let key = if j.room == Room::Patrol { 1 } else { 2 };
                if let Some((saved, loading)) = self.frozen.take() {
                    if loading {
                        if g.history.first().map(String::as_str) != Some("Saved turn restored.")
                            || g.turn_snapshot()? != saved
                        {
                            return Err(format!(
                                "{} turn restore failed. {} {:?}",
                                c.title(),
                                g.note,
                                g.history.first()
                            ));
                        }
                        self.restored |= key;
                        println!("Exact combat turn restored in {}.", c.title());
                    } else {
                        g.settle_saves();
                        if g.note != "Quicksave written." {
                            return Err(format!("Combat save failed. {}", g.note));
                        }
                        self.frozen = Some((saved, true));
                        keypress(g, input, Bind::QuickLoad, t);
                        return Ok(None);
                    }
                } else if self.restored & key == 0 {
                    self.frozen = Some((to_be_saved(g)?, false));
                    keypress(g, input, Bind::QuickSave, t);
                    return Ok(None);
                }
            }
            if matches!(g.phase, Phase::Player | Phase::React)
                && let Some(f) = self.frame(if j.room == Room::Patrol {
                    "patrol"
                } else {
                    "defense"
                })
            {
                return Ok(Some(f));
            }
            return self.fight(g, input, t, h);
        }
        if !g.ready() {
            return Ok(None);
        }
        if j.watch.locket {
            let at = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
            if !at.journey.watch.locket
                || !at.journey.watch.rescued()
                || !at.journey.watch.street_clear()
                || at.xp() != before.xp() + 76
                || self.check_turns && self.restored != 3
                || self.alternate && self.detour != 3
                || g.objective_target().is_none()
            {
                return Err(format!(
                    "Wrong rescue state. XP {} -> {}, detour {}",
                    before.xp(),
                    at.xp(),
                    self.detour
                ));
            }
            if !self.gate {
                self.gate = true;
                g.reload = Some(at);
                return Ok(None);
            }
            println!(
                "Phase 30 verified. Detour {}, voiced steps {}, strikes {}, retries {}, XP {} -> {}, mortal lethal soak zero. Rescue reloaded.",
                self.detour,
                self.spoken,
                self.battles,
                self.retries,
                before.xp(),
                at.xp()
            );
            self.finished = true;
            return Ok(None);
        }
        if self.alternate && j.room == Room::Patrol && self.detour < 3 {
            if g.shown_panel() == Panel::World {
                press(input, Dik::M, t);
                self.detour = 1;
                return Ok(None);
            }
            if let Some(f) = self.frame(&format!("gate-route-{}", self.routes)) {
                return Ok(Some(f));
            }
            let i = g
                .sites
                .iter()
                .position(|s| s.kind == SiteKind::Prague(prague::Visit::Door(Room::NightGate)))
                .ok_or("Missing night gate")?;
            click_action(g, input, Action::Site(i), t)?;
            self.detour = 2;
            self.routes += 1;
            return Ok(None);
        }
        if j.room == Room::NightGate {
            self.detour = 3;
        }
        if g.hero().f.wounds >= 1 && g.best_heal().is_some() {
            keypress(g, input, Bind::Slot11, t);
            return Ok(None);
        }
        if g.objective_target().is_none() {
            return Err(format!("No objective in {} / {}", c.title(), g.note));
        }
        keypress(g, input, Bind::Route, t);
        self.routes += 1;
        Ok(None)
    }
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        tick: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        self.steps += 1;
        if let Some(frame) = super::trophy_shown(g).and_then(|name| self.frame(&name)) {
            return Ok(Some(frame));
        }
        if super::keep_trophy(g, input, tick)? {
            return Ok(None);
        }
        if g.new_screen() && self.steps < 65000 {
            // A shop opens on the first paint after its greeting. After
            // Escape the same watcher finishes closing the transaction.
            if g.story.shop.is_some() && !g.ui.windows.open(ui::window::Win::Trade) {
                return Ok(None);
            }
            if g.shown_panel() == Panel::Training && g.ui.screen.windows.sheet.marked() > 0 {
                click_spot(g, input, "Button(Other(5301))", tick)?;
                return Ok(None);
            }
        }
        if self.effects_test
            && let Some(Some(shot)) =
                h.run(|r, _| r.scene.casting.review(r.scene.game_ms, &mut self.snapshots))
        {
            return Ok(Some(shot));
        }
        if self.powers.enabled
            && self.phase != 55
            && let Some(result) = self.powers.play(g, input, tick)?
        {
            return Ok(result);
        }
        if let Panel::Feeding(source) = g.shown_panel() {
            let amount = g.drink_limit(source);
            if amount == 0 {
                return Err("Empty feeding offer".into());
            }
            if let Some(frame) = self.frame("feeding-offer") {
                return Ok(Some(frame));
            }
            click_action(g, input, Action::Drink(amount), tick)?;
            return Ok(None);
        }
        if self.phase == 33 && self.steps == 1 && before.journey.room == Room::Place(31) {
            self.detour = 11; // Resume after the return-stairs drill, using the player's own gear.
            self.snapshots.insert("resume-abbey".into());
        }
        if self.loot_test && self.phase == 33 && g.can_save_turn() {
            if let Some((saved, _)) = self.frozen.take() {
                g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
                if saved != g.turn_snapshot()? || !g.waking.1.is_empty() {
                    return Err(
                        "Buried actor changed initiative or repeated entry on reload".into(),
                    );
                }
                println!("Risen attacker restored with the same initiative, defense and dice.");
                if let Some(frame) = self.frame(&format!("risen-reload-{}", g.campaign.title())) {
                    return Ok(Some(frame));
                }
            } else if g
                .units
                .iter()
                .any(|u| u.alive() && u.engaged && u.kind == Kind::Resident(Resident::Buried))
                && self
                    .snapshots
                    .insert(format!("risen-save-{}", g.campaign.title()))
            {
                self.frozen = Some((to_be_saved(g)?, true));
                g.quicksave();
                g.settle_saves();
                if g.note != "Quicksave written." {
                    return Err(format!("Cannot save risen attacker / {}", g.note));
                }
                g.quickload();
                if g.resume.is_none() {
                    return Err("Missing buried actor quicksave".into());
                }
                return Ok(None);
            }
        }
        if self.loot_test {
            for (i, u) in g
                .units
                .iter()
                .enumerate()
                .skip(g.team())
                .filter(|(_, u)| u.start_hidden != 0 && u.alive() && u.engaged)
            {
                let visible = g.party_sees(h, u);
                if !h
                    .on(u.id, |r, k, _| {
                        let t = &r.world.things[k];
                        t.actor_flags & u.start_hidden == 0
                            && !crate::scene3d::model_suppressed(r, k)
                            && (!visible
                                || !r.scene.unseen.contains(&k) && !r.scene.unvisited.contains(&k))
                            && !r.gone[k]
                            && t.sector.is_some()
                            && r.anims[k].is_some()
                    })
                    .unwrap_or(false)
                {
                    let reasons = h.on(u.id, |r, k, _| {
                        (
                            r.world.things[k].actor_flags & u.start_hidden,
                            crate::scene3d::model_suppressed(r, k),
                            r.scene.unseen.contains(&k),
                            r.scene.unvisited.contains(&k),
                            r.gone[k],
                            r.world.things[k].sector,
                            r.anims[k].is_some(),
                        )
                    });
                    return Err(format!(
                        "{} {} engaged but not drawable at {:?} / {:?} sight {visible}, state {reasons:?}",
                        u.name(),
                        u.key,
                        u.at,
                        g.hero().at
                    ));
                }
                if g.ready()
                    && u.kind == Kind::Resident(Resident::Buried)
                    && visible
                    && g.range(i) < 220.
                    && let Some(frame) = self.frame(&format!("surfaced-{}", u.key))
                {
                    println!("Emergence complete {} {} at {:?}", u.name(), u.key, u.at);
                    return Ok(Some(frame));
                }
            }
        }
        if self.phase == 33 && self.loot_test {
            if let Some(&id) = g.waking.1.first() {
                let Some((key, clip)) = h.on(id, |r, k, _| {
                    (
                        k,
                        r.anims[k]
                            .as_ref()
                            .and_then(|a| a.player.layer(vtm_game::anim::player::LayerId::Action))
                            .map(|l| String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase()),
                    )
                }) else {
                    return Err("Missing rising actor".into());
                };
                if g.ready() || g.walk.as_ref().is_some_and(|w| g.units[w.who].id == id) {
                    return Err("Corpse moved during entry".into());
                }
                if let Some(clip) = clip
                    && g.waking.0 > 150
                {
                    if clip.contains("liedown") || clip.contains("buried") {
                        return Err("Dormant pose survived combat".into());
                    }
                    if clip.contains("climb")
                        && g.waking.0 < 570
                        && let Some(frame) = self.frame("climb")
                    {
                        return Ok(Some(frame));
                    }
                    let label = if clip.contains("getup") {
                        "corpse-rising"
                    } else {
                        "emerging"
                    };
                    if let Some(frame) = self.frame(label) {
                        println!("Entry {key} {clip} before movement");
                        return Ok(Some(frame));
                    }
                }
            }
            if let Some(hit) = &g.pending
                && hit.who >= g.team()
                && matches!(
                    g.units[hit.who].kind,
                    Kind::Resident(
                        Resident::Archivist
                            | Resident::Curator
                            | Resident::Buried
                            | Resident::Cantor
                            | Resident::Adept
                    )
                )
            {
                let id = g.units[hit.who].id;
                if let Some(label) = self.frame("temple-strike") {
                    let clip = h
                        .on(id, |r, k, _| {
                            r.anims[k]
                                .as_ref()
                                .and_then(|a| {
                                    a.player.layer(vtm_game::anim::player::LayerId::Action)
                                })
                                .map(|l| String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase())
                        })
                        .flatten()
                        .ok_or("Missing temple attack")?;
                    println!("{} chose {clip}", g.units[hit.who].name());
                    return Ok(Some(label));
                }
            }
        }
        if g.passage_changing() && !g.cinematic() && g.phase == Phase::Explore {
            return Ok(None);
        }
        if self.loot_test
            && self.phase == 33
            && self.detour == 11
            && g.campaign.journey.room == prague::Room::Place(29)
            && self.snapshots.insert("chest-lid".into())
        {
            let opened = h.on(h.run(|r, _| r.guid(355)).unwrap(), |r, k, i| {
                let lid = r.anims[k]
                    .as_ref()
                    .and_then(|a| a.player.layer(vtm_game::anim::player::LayerId::Action));
                !r.gone[k]
                    && r.world.things[k].flags & i.codex.flag("NOHIGHLIGHT") != 0
                    && lid.is_some_and(|l| l.finished)
            });
            if opened != Some(true) {
                return Err("Revisited chest still closed or glinting".into());
            }
            println!("Open chest pose and highlight verified on return.");
        }
        if self.steps > 65000
            || self.routes > 225
            || self.phase < 33 && (self.steps > 7500 || self.routes > 42)
        {
            return Err(format!(
                "Phase {} stalled at {} / {:?} / {} / {} / {:?} / routes {} / hero {:?} / step {} / strikes {} / ready {} / walking {} / cinematic {} / wounds {} / timer {} / active {:?} / ask {} / talk {:?}",
                self.phase,
                g.campaign.title(),
                g.phase,
                g.note,
                g.campaign.objective(),
                g.shown_panel(),
                self.routes,
                g.hero().at,
                self.steps,
                self.battles,
                g.ready(),
                g.walk.is_some(),
                g.cinematic(),
                g.hero().f.wounds,
                g.timer,
                g.ui.windows.front(),
                g.ui.ask.is_some(),
                g.story.talk.as_ref().map(|t| (&t.cue, t.line, t.timer))
            ));
        }
        if self.phase == 48 && (tick >= 3 || self.frozen.is_some()) {
            return self.range_test(g, h, before);
        }
        if tick < 3 {
            return Ok(None);
        }
        if self.company_test {
            if !self.formed {
                return self.scout(g, input, tick, before, h);
            }
            if g.cinematic() || g.phase != Phase::Explore && g.walk.is_none() {
                Self::stationary(g, h)?;
            }
        }
        if let Some(a) = self.dress(g) {
            g.act(h, a);
            return Ok(None);
        }
        // The Setite temple can leave aggravated wounds on several actors.
        // A straight trip from an exhausting temple clear can leave
        // Pink crippled, with all his money still in his pocket. On
        // the way to the ship take him to the existing Soho vendor.
        let resupply = self.phase == 53
            && self.coverage == 0
            && before.party.index(Person::Pink).is_some_and(|index| {
                let pink = before.sheet(index);
                pink.vitae().is_some_and(|v| {
                    v.aggravated > 0
                        && v.pool < 6
                        && pink.bag.count(Item::Flask) < 6
                        && pink.bag.wealth() >= 6 * 24
                })
            });
        if resupply && !self.snapshots.contains("back-from-club") {
            if g.story.shop.is_some() {
                return self.club_supplies(g, input, tick);
            }
            if g.phase == Phase::Explore && !g.cinematic() && g.ready() {
                if g.campaign.journey.room == Room::Place(79) && self.snapshots.contains("stocked")
                {
                    self.snapshots.insert("back-from-club".into());
                } else {
                    return self.stock_before_boarding(g, h);
                }
            }
        }
        // The library is the hardest room in Vienna, and burns only heal in a
        // coffin. The last one before it stands in the church by the south gate.
        if self.phase == 43 && g.phase == Phase::Explore && !g.cinematic() && g.ready() {
            let marker = "tended-vienna";
            let rested = self.snapshots.contains(marker);
            let burned = g.units.iter().take(g.team()).any(|u| u.f.aggravated > 0);
            let next = match g.campaign.journey.room {
                Room::Place(42) if burned && !rested => Some(40),
                Room::Place(40) => Some(if rested { 42 } else { 55 }),
                Room::Place(55) if rested => Some(40),
                Room::Place(55) => return self.tend(g, input, tick, h, marker.into()),
                _ => None,
            };
            if let Some(n) = next {
                return self.interact(g, h, prague::Visit::Door(Room::Place(n)));
            }
        }
        // A direct route still passes the Prague and London havens.
        // Heal aggravated wounds there with the party's own blood.
        if (self.coverage > 0 || matches!(self.phase, 46 | 52) || resupply)
            && g.phase == Phase::Explore
            && !g.cinematic()
            && g.ready()
            && (matches!(self.phase, 46 | 52 | 53 | 55) || self.phase == 59 && self.coverage == 2)
        {
            let s = &g.campaign.journey.story;
            let room = g.campaign.journey.room;
            let stage = match self.phase {
                52 if s.heart.found => "return",
                53 if self.snapshots.contains("lab-done") => "board",
                _ => "out",
            };
            let marker = format!("tended-{stage}");
            let london = matches!(self.phase, 52 | 53);
            if !self.snapshots.contains(&marker) {
                if self.phase == 59 {
                    let go = match room {
                        Room::Place(94) => Some(93),
                        Room::Place(93) => Some(112),
                        _ => None,
                    };
                    if let Some(n) = go {
                        return self.interact(g, h, prague::Visit::Door(Room::Place(n)));
                    }
                }
                if self.phase == 46
                    && room == Room::Place(64)
                    && !s.castle.fallen
                    && g.units.iter().take(g.team()).any(|u| u.f.aggravated > 0)
                {
                    return self.interact(g, h, prague::Visit::Door(Room::Place(65)));
                }
                if london
                    && room == Room::Place(79)
                    && g.units.iter().take(g.team()).any(|u| u.f.aggravated > 0)
                {
                    return self.interact(g, h, prague::Visit::Door(Room::Place(84)));
                }
                if matches!(room, Room::Place(65 | 84 | 112)) {
                    return self.tend(g, input, tick, h, marker);
                }
            } else if self.phase == 59 && matches!(room, Room::Place(112 | 93)) {
                let next = if room == Room::Place(112) { 93 } else { 94 };
                return self.interact(g, h, prague::Visit::Door(Room::Place(next)));
            } else if london && room == Room::Place(84) {
                return self.interact(g, h, prague::Visit::Door(Room::Place(79)));
            }
        }
        if let Some(shot) = self.advance_at_haven(g, input, tick, h)? {
            return Ok(shot);
        }
        let c = &g.campaign;
        if self.phase == 61 {
            return self.economy(g, input, tick, before, h);
        }
        if self.phase == 46 && c.journey.story.castle.fallen {
            return self.castle_test(g, h, 74);
        }
        if self.phase == 54 {
            return self.docks_test(g, input, tick, h, before);
        }
        if self.phase == 53 {
            if self.coverage > 0 && !self.snapshots.contains("society-done") {
                if g.story.shop.is_some() {
                    return self.club_supplies(g, input, tick);
                }
                return self.expedition(g, input, tick, h);
            }
            return self.voyage_test(g, input, tick, h, before);
        }
        if self.phase == 50 {
            return self.london_test(g, input, tick, h, before);
        }
        if self.phase == 47 {
            return self.awaken_test(g, input, tick, before);
        }
        if self.phase == 45 {
            return self.prague_return(g, input, tick, h, before);
        }
        if self.phase == 44 {
            return self.home_test(g, input, tick, h, before);
        }
        if self.phase == 42 && c.journey.room == Room::Place(52) && !self.gate {
            let by_owner = |save: &Campaign| {
                (0..=save.party.others.len())
                    .map(|i| {
                        let row = save.sheet(i);
                        (row.party.lead, (row.bag, row.belt))
                    })
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            if c.stash != before.stash || by_owner(c) != by_owner(before) {
                return Err("Gear changed in custody".into());
            }
            self.gate = true;
        }
        if self.phase == 40 {
            return self.vienna_test(g, input, tick, h, before);
        }
        if self.phase == 39 {
            return self.depart_prague(g, input, tick, h, before);
        }
        if self.phase == 34 {
            return self.return_test(g, input, tick, h, before);
        }
        if self.phase >= 33 {
            return self.expedition(g, input, tick, h);
        }
        if self.phase == 32 {
            return self.company(g, input, tick, before, h);
        }
        if self.phase == 31 {
            return self.embrace(g, input, tick, before);
        }
        if self.phase == 30 {
            return self.watch(g, input, tick, before, h);
        }
        if self.phase != 29 || !before.returning() {
            return Err("Phase 29 needs a completed Prague checkpoint".into());
        }
        // The combatant owns live wounds until the next level. Compare the
        // same values a save records even when playing straight through.
        // The one thing kept from Ahzra is offered up here.
        let mut carried = before.bag.clone();
        if let Some(first) = before.ground.iter().find(|p| p.one)
            && !c.ground.iter().any(|p| p.one)
            && let Some(&piece) = first.pieces.0.first()
        {
            carried.add(piece.item, 1);
            carried.pieces.0.push(piece);
        }
        if c.bag != carried
            || g.hero().f.wounds != before.wounds
            || g.hero().f.bashing != before.bashing
            || c.training != before.training
            || c.loot_seed != before.loot_seed
            || c.stash != before.stash
            || c.journey.oath != before.journey.oath
            || c.floors != before.floors
            || c.lever != before.lever
            || c.willpower != before.willpower
            || c.exploding != before.exploding
            || c.double_health != before.double_health
            || c.xp()
                != before.xp() + 10 * u32::from(c.journey.reported && !before.journey.reported)
        {
            return Err(format!(
                "Return changed state in {}. Pack {}, wounds {:?} vs {:?}, willpower {} vs {}, floors {}, XP {} vs {}",
                c.title(),
                c.bag != carried,
                (g.hero().f.wounds, g.hero().f.bashing),
                (before.wounds, before.bashing),
                c.willpower,
                before.willpower,
                c.floors != before.floors,
                c.xp(),
                before.xp()
            ));
        }
        if g.cinematic() {
            if let Some(talk) = &g.story.talk {
                if talk.cue == Cue::SaintJude && talk.delay {
                    return Ok(None);
                }
                if !matches!(talk.cue, Cue::Report | Cue::SaintJude) || !talk.voiced {
                    return Err(format!(
                        "Unexpected dialogue or missing audio {:?} {}",
                        talk.cue, talk.line
                    ));
                }
                if talk.line > self.spoken {
                    self.spoken = talk.line;
                    if talk.speaker == "Geza" {
                        return Ok(Some("report".into()));
                    }
                }
                press(input, Dik::SPACE, tick);
            }
            return Ok(None);
        }
        if g.walk.is_some() || !g.action_free() {
            return Ok(None);
        }
        let saved = || Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"));
        if c.journey.room == Room::EastGate && !self.gate {
            if g.story.threshold_ms > 0 {
                return Ok(None);
            }
            self.gate = true;
            let load = saved()?;
            if !load.shortcuts[1]
                || before.floor == 3 && !load.journey.saint_jude
                || load.journey.room != Room::EastGate
                || load.at.is_none()
            {
                return Err("Missing gate checkpoint or shortcut".into());
            }
            g.reload = Some(load);
            return Ok(Some("east-return".into()));
        }
        if c.journey.reported {
            let at = saved()?;
            if !self.gate
                || at.journey.room != Room::Thomas
                || !at.journey.reported
                || at.xp() != before.xp() + 10
                || self.spoken < 5
                || g.objective_target().is_none()
            {
                return Err("Missing story checkpoint, conversation or onward route".into());
            }
            println!(
                "Phase 29 verified. {} guided legs, gate reload, {} voiced lines, XP {} -> {}, original progression intact.",
                self.routes,
                self.spoken,
                before.xp(),
                at.xp()
            );
            self.finished = true;
            return Ok(None);
        }
        if g.objective_target().is_none() {
            return Err(format!("No onward objective in {}: {}", c.title(), g.note));
        }
        if self.routes.is_multiple_of(2) {
            keypress(g, input, Bind::Route, tick)
        } else {
            click_action(g, input, Action::Route, tick)?
        }
        self.routes += 1;
        Ok(None)
    }
}
