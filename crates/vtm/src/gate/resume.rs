//! A manual save freezes a decision, not a half-played animation. Keep the
//! original pre-encounter checkpoint for Retry and never persist engine GUIDs.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Actor {
    key: usize,
    kind: Kind,
    at: Pos,
    condition: Condition,
    score: i16,
    rating: u8,
    acted: bool,
    engaged: bool,
    blood: u8,
    wounds: u8,
    bashing: u8,
    aggravated: u8,
    armor: u8,
}

impl Actor {
    /// Ran, gave up or died of an open wound while blows of the same instant
    /// still have to land. The end of the tie takes it out of the room.
    fn gone_in_tie(&self) -> bool {
        let c = &self.condition;
        self.engaged && (c.nerve.gone.is_some() || c.relics.blows.bled())
    }

    fn fighter(&self, campaign: &Campaign, zoned_armor: bool) -> Fighter {
        let base = if self.kind != Kind::Christof
            && let Some(role) = campaign.journey.watch_role(self.key)
        {
            Gate::tune_fighter(campaign, role.fighter())
        } else {
            self.kind.opponent(campaign)
        };
        self.rebuild(campaign, zoned_armor, base)
    }

    fn rebuild(&self, campaign: &Campaign, zoned_armor: bool, base: Fighter) -> Fighter {
        let mut f = if self.kind == Kind::Christof {
            // Gear is authoritative. Older snapshots treated the cap as
            // innate soak and could carry a stale body rating.
            Gate::equipped_fighter(campaign, self.wounds)
        } else {
            Fighter {
                // Legacy captains had innate soak and no breakable coat.
                // Only migrate that old zero. A broken coat must stay broken.
                armor: if !zoned_armor && self.kind == Kind::Captain && self.armor == 0 {
                    self.kind.stats().armor
                } else {
                    self.armor
                },
                wounds: self.wounds,
                ..base
            }
        };
        // Legacy extras could record overkill up to seven even on a
        // three-box track. Preserve their defeated status on load.
        if self.condition.earth > 0
            && matches!(
                self.kind,
                Kind::Resident(
                    Resident::Sorcerer
                        | Resident::Virstania
                        | Resident::Etrius
                        | Resident::Regent
                        | Resident::Ardan
                )
            )
        {
            Unit::apply_earth(&mut f);
        }
        f.wounds = f.wounds.min(f.health());
        f.bashing = self.bashing.min(f.wounds);
        f.aggravated = self.aggravated.min(f.wounds - f.bashing);
        f
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Quick {
    /// What the player calls this save. Always the first line, so that a new
    /// name leaves every other byte alone, see [`super::slots`].
    #[serde(skip_deserializing, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    bestiary: bool,
    #[serde(default)]
    zoned_armor: bool,
    expedition: Campaign,
    checkpoint: Campaign,
    actors: Vec<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ally: Option<prague::Anezka>,
    phase: Phase,
    round: u32,
    order: Vec<usize>,
    turn: usize,
    target: Option<usize>,
    guard: Defense,
    armed: Option<Attack>,
    aim: Option<(usize, u8)>,
    sprint: bool,
    remaining: f32,
    rules: Rules,
    #[serde(default)]
    turns: Vec<party::PersonalTurn>,
    rng: u64,
    /// Older saves have none. [`read_slot`] starts one from their dice.
    #[serde(default)]
    wits: wits::Wits,
    history: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    feed: Vec<combat_log::Entry>,
    note: String,
    /// The music a scene has put on for this fight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tune: Option<String>,
}

impl Quick {
    /// Old rats used the three-level extra or seven-level human track.
    /// Only migrate the older format, before validating defeated scene slots.
    fn upgrade_foes(&mut self) {
        if self.bestiary {
            return;
        }
        let scale = 1 + u8::from(self.expedition.double_health);
        for a in &mut self.actors {
            let old = match a.kind {
                Kind::Rat => 3 * scale,
                Kind::Leader => 7 * scale,
                Kind::WarGhoul => {
                    a.armor = a.kind.stats().armor;
                    continue;
                }
                _ => continue,
            };
            if a.wounds > 7 * scale || a.bashing > a.wounds || a.aggravated > a.wounds - a.bashing {
                continue;
            }
            let new = HealthTrack::Rat.levels() * scale;
            if a.wounds >= old {
                a.wounds = new;
            } else if a.wounds > 0 {
                a.wounds = ((a.wounds * new + old / 2) / old).clamp(1, new - 1);
            }
            a.aggravated = a.aggravated.min(a.wounds);
            a.bashing = a.bashing.min(a.wounds - a.aggravated);
        }
        self.bestiary = true;
    }

    /// Older builds gave each Szlachta of Vyšehrad only the three levels of a
    /// convent ghoul on loading, so the next save kept a dead guard with three
    /// wounds. On his own track that is alive. Living ones were never saved
    /// with as many.
    fn bury_guards(&mut self) {
        let c = &self.expedition;
        if !matches!(c.journey.room, prague::Room::Place(_)) {
            return;
        }
        let scale = 1 + u8::from(c.double_health);
        for a in &mut self.actors {
            if a.kind == Kind::Szlachta
                && a.wounds >= HealthTrack::Extra.levels() * scale
                && c.level().defeated.contains(&a.key)
            {
                a.wounds = a.wounds.max(HealthTrack::Standard.levels() * scale);
            }
        }
    }

    pub(super) fn capture(g: &Gate) -> Self {
        Self {
            bestiary: true,
            zoned_armor: true,
            expedition: g.snapshot(),
            checkpoint: g.checkpoint.clone(),
            ally: g.ally.clone(),
            actors: g
                .units
                .iter()
                .map(|u| Actor {
                    key: u.key,
                    kind: u.kind,
                    at: u.at,
                    condition: u.condition.clone(),
                    score: u.score,
                    rating: u.rating,
                    acted: u.acted,
                    engaged: u.engaged,
                    blood: u.blood,
                    wounds: u.f.wounds,
                    bashing: u.f.bashing,
                    aggravated: u.f.aggravated,
                    armor: u.f.armor,
                })
                .collect(),
            phase: g.phase,
            round: g.round,
            order: g.order.clone(),
            turn: g.turn,
            target: g.target,
            guard: g.guard,
            armed: g.armed,
            aim: g.aim,
            sprint: g.sprint,
            remaining: g.remaining,
            rules: g.rules.clone(),
            turns: g.turns.clone(),
            rng: g.rng,
            wits: g.wits,
            history: g.history.clone(),
            feed: g.feed.clone(),
            note: g.note.clone(),
            tune: g.fight_tune(),
            name: String::new(),
        }
    }

    /// Strikes that relics gave in this round. Each may follow a full series.
    fn promised(&self) -> usize {
        let team = self.expedition.party.size();
        let given = |a: &&Actor| a.condition.relics.earned == self.round;
        self.actors.iter().take(team).filter(given).count()
    }
    /// `who` holds this turn: the hero in control or the companion of that place.
    fn valid_declaration(&self, who: usize, guard: Defense, r: &Rules) -> bool {
        if r.shots > 4
            || r.first > 1
            || r.guard_step > 4
            || r.guards.len() > 3
            || r.queue.len() + usize::from(r.extra.is_some()) > 4
            || guard == Defense::None && (r.guard_step != 0 || !r.guards.is_empty())
        {
            return false;
        }
        let mut used = [false; 5];
        let mut prior = 1;
        let mut attack = None;
        let mut won = false;
        for a in r.extra.iter().chain(&r.queue) {
            // A forced strike may be promised for a friend, never for oneself.
            let first = if a.forced() {
                0
            } else {
                self.expedition.party.size()
            };
            if !(first..self.actors.len()).contains(&a.target)
                || a.target == who
                || !a.relic.is_none_or(Item::promises)
                || matches!(
                    a.attack,
                    Attack::Bite
                        | Attack::Feed(_)
                        | Attack::Crush
                        | Attack::Suppress
                        | Attack::Vial
                        | Attack::Jet
                        | Attack::Grenade
                        | Attack::StakeBolt
                )
                || !a.attack.legal_fire()
            {
                return false;
            }
            // Second Wind, Last Dance and a relic queue one swing with no forecast.
            // It is no part of what its wearer declares for the round.
            if a.step == 2 && a.forecast.is_none() {
                if std::mem::replace(&mut won, true) {
                    return false;
                }
                continue;
            }
            if a.step <= prior
                || a.step > 4
                || attack.is_some_and(|k| !series::compatible(k, a.attack))
            {
                return false;
            }
            used[a.step as usize] = true;
            prior = a.step;
            attack = Some(a.attack);
        }
        if guard == Defense::None {
            return true;
        }
        prior = 0;
        for (defense, step) in
            std::iter::once((guard, r.guard_step)).chain(r.guards.iter().copied())
        {
            if defense == Defense::None || step > 4 || (step == 0) != (r.guard_step == 0) {
                return false;
            }
            if step == 0 {
                if attack.is_some() {
                    return false;
                }
            } else if step <= prior
                || used[step as usize]
                || attack == Some(Attack::Great)
                || !matches!(
                    defense,
                    Defense::Parry(0) | Defense::Dodge(0) | Defense::Block(0)
                )
            {
                return false;
            }
            prior = step;
        }
        true
    }

    fn valid(&self) -> bool {
        let c = &self.expedition;
        let n = self.actors.len();
        let team = c.party.size();
        let foe = |i| (team..n).contains(&i);
        let r = &self.rules;
        if !c.valid()
            || r.loading.is_some_and(|x| {
                !x.valid(c) || !matches!(self.phase, Phase::Explore | Phase::Player)
            })
            || !self.checkpoint.valid()
            || self.checkpoint.floor != c.floor
            || self.checkpoint.journey.room != c.journey.room
            || self.checkpoint.journey.oath != c.journey.oath
            || self.checkpoint.double_health != c.double_health
            || self.checkpoint.loot_seed != c.loot_seed
            || self.checkpoint.exploding != c.exploding
            || self.ally.as_ref().is_some_and(|a| !a.valid(c, self.round))
            || self.rng == 0
            || n == 0
            || n < team
            || n > c.population() + team
            || self.turns.len() + 1 != team
            || self.order.len() > n + 1
            || self.order.iter().any(|&i| i >= n)
            || self.round > 1_000_000
            // Each follow-up after the last turn counts one further. A free
            // ambush adds a turn and may win a swing, and everybody can
            // declare three more attacks.
            || self.turn > n + 1 + 3 * team + self.promised()
            || self.history.len() > 160
            || self.feed.len() > 160
            || self.remaining.abs() > 100_000.
            || !self.target.is_none_or(foe)
            || !self.aim.is_none_or(|(i, a)| foe(i) && a <= 3)
            || !r
                .grip
                .is_none_or(|g| foe(g.foe) && (g.holder == HERO || g.holder == g.foe))
            || !r.surprise.is_none_or(|(i, _)| foe(i))
            || !r.enemy_ambush.is_none_or(|(i, free)| {
                // A tie can be saved at the defense prompt. A free enemy
                // action never yields a decision before it resolves.
                !free
                    && self.phase == Phase::React
                    && self.round == 1
                    && self.turn == 0
                    && self.order.first() == Some(&i)
                    && foe(i)
                    && r.surprise.is_none()
            })
            || !r.opening.is_none_or(|(i, _)| foe(i) && self.round == 1)
            || !r.start.valid()
            || !r.suppression.is_none_or(foe)
            || !r.riposte_target.is_none_or(foe)
            || !self.valid_declaration(HERO, self.guard, r)
            || self.turns.iter().enumerate().any(|(i, t)| {
                t.rules.loading.is_some()
                    || !self.valid_declaration(i + 1, t.guard, &t.rules)
                    || !t.target.is_none_or(foe)
                    || !t.aim.is_none_or(|(i, a)| foe(i) && a <= 3)
                    || !t.rules.start.valid()
                    || !t.rules.effects.is_empty()
                    || !t
                        .rules
                        .grip
                        .is_none_or(|g| foe(g.foe) && (g.holder == HERO || g.holder == g.foe))
                    || !t.rules.suppression.is_none_or(foe)
                    || !t.rules.riposte_target.is_none_or(foe)
                    || t.rules.surprise.is_some()
                    || t.rules.enemy_ambush.is_some()
                    || !t
                        .rules
                        .opening
                        .is_none_or(|(i, _)| foe(i) && self.round == 1)
            })
            || r.effects
                .iter()
                .any(|s| s.who >= n || s.to >= n || s.who == s.to)
        {
            return false;
        }
        if !self.actors.iter().enumerate().all(|(i, a)| {
            let f = if i>0 && i<team{a.fighter(&c.sheet(i),self.zoned_armor)}else{a.fighter(c, self.zoned_armor)};
            a.at.iter().all(|v| v.abs() < 10000.)
                && a.wounds <= f.health().max(7)
                && a.bashing <= a.wounds
                && a.aggravated <= a.wounds - a.bashing
                && a.armor <= 6
                && a.condition.powers.valid(f,self.order.get(self.turn)==Some(&i))
            && (a.condition.powers.magic.rites.burn==0 || (a.engaged && self.phase!=Phase::Explore))
            && (a.condition.powers.magic.rites.burner==0 || foe(a.condition.powers.magic.rites.burner))
                && (!a.condition.powers.veil || i>=team && a.engaged && matches!(a.kind,Kind::Resident(Resident::Stalker|Resident::Cutpurse|Resident::Stowaway|Resident::SewerGun|Resident::StowawayElder|Resident::Vaclav|Resident::Underprince)))
                && (!a.condition.powers.hidden || i<team && self.phase==Phase::Explore)
                && a.condition.cover <= 3
                && a.condition.shooter_cover <= 3
                && a.condition.lanes.iter().all(|l| l.own <= 4 && l.foe <= 4)
                && a.condition.post.is_none_or(|p| p.gap.at.iter().all(|v| v.is_finite()) && (1.0..400.).contains(&p.gap.half()))
                && a.condition.nerve.valid(f.conscious())
                && a.condition.echoes<=31 && a.condition.next_stride<=4 && a.condition.imprint.valid(self.round)
                && a.condition.relics.valid(self.round, i < team)
                && a.condition.marks.valid(self.round, i < team)
                && a.condition.beast.valid(self.round, i < team, team..n)
                && (!a.condition.invoked||matches!(a.kind,Kind::Resident(Resident::Sorcerer|Resident::Virstania|Resident::Etrius|Resident::Regent|Resident::Ardan))) && (a.condition.earth==0||a.condition.invoked)
            && a.condition.initiative.len() < 512
            && a.condition.drained<=2 && a.condition.bite_foe.is_none_or(foe)
            && a.condition.calling.is_none_or(|j| foe(i) && foe(j) && i != j
                && a.engaged && (1..=2).contains(&self.round) && self.phase != Phase::Explore)
            && a.condition.saw_cast.is_none_or(|(p,r)| foe(i) && c.party.has(p) && r > 0 && r <= self.round)
            && (!a.condition.disarmed || i >= team)
                && if i <team {
                    let member=c.sheet(i);
                    a.kind == Kind::Christof && a.wounds == member.wounds && a.bashing == member.bashing && member.at==Some(a.at)
                } else {
                    a.kind != Kind::Christof
                        && (!c.city()
                            || (a.kind == Kind::Szlachta && c.journey.watch_role(a.key).is_some()) || matches!(c.journey.room,prague::Room::Place(n) if c.journey.story.resident(n,a.key)==Some(a.kind)))
                        && (c.city() || a.key < 256 && !matches!(a.kind,Kind::Resident(_)))
                        && !self.actors[team..i].iter().any(|b| b.key == a.key)
                        && (c.level().defeated.contains(&a.key) != f.conscious()
                            || a.gone_in_tie() && !f.conscious() && !r.effects.is_empty())
                }
        }) {
            return false;
        }
        match self.phase {
            Phase::Explore => self.order.is_empty() && r.effects.is_empty(),
            Phase::Player => {
                self.order.get(self.turn) == Some(&HERO)
                    || self.turn >= self.order.len() && r.extra.is_some()
            }
            Phase::React => self.order.get(self.turn).is_some_and(|&i| foe(i)),
            _ => false,
        }
    }
}

pub(super) struct SlotInfo {
    pub label: String,
    pub detail: String,
    pub occupied: bool,
    pub loadable: bool,
}

pub(super) const PREVIOUS: usize = 6;
pub(super) const DEPARTURE: &str = "departure.json";
pub(super) const VIENNA: &str = "vienna.json";
pub(super) const MEDIEVAL: &str = "medieval.json";
pub(super) const LONDON: &str = "london.json";
pub(super) const FINALE: &str = "finale.json";
pub(super) const SLOTS: [&str; 12] = [
    "autosave.json",
    "quick.json",
    "manual-1.json",
    "manual-2.json",
    "manual-3.json",
    "manual-4.json",
    "previous.json",
    DEPARTURE,
    VIENNA,
    MEDIEVAL,
    LONDON,
    FINALE,
];

pub(super) fn read_slot(path: &std::path::Path) -> Result<(Campaign, Option<Quick>), String> {
    decode_slot(&saver::read(path).map_err(|e| e.to_string())?)
}
pub(super) fn decode_slot(bytes: &[u8]) -> Result<(Campaign, Option<Quick>), String> {
    if let Ok(mut q) = serde_json::from_slice::<Quick>(bytes) {
        q.upgrade_foes();
        q.bury_guards();
        q.wits = q.wits.or_dice(q.rng);
        for c in [&mut q.expedition, &mut q.checkpoint] {
            c.settle();
        }
        if q.valid() {
            return Ok((q.expedition.clone(), Some(q)));
        }
    }
    // The early build wrote a plain campaign for both kinds of saves.
    Ok((Campaign::decode(bytes)?, None))
}

impl Quick {
    /// Whether this foe had already joined when the game was saved.
    pub fn knows(&self, key: usize) -> bool {
        self.actors.iter().any(|a| a.key == key)
    }
    /// The playing time goes on between two pictures and is no difference.
    fn stop_clock(&mut self) {
        for c in [&mut self.expedition, &mut self.checkpoint] {
            c.played = Default::default();
        }
    }
    /// The writer reports the result, see [`Gate::tend_saves`].
    pub(super) fn hand_over(self, path: &std::path::Path) {
        saver::put(path, saver::When::Now, self.prepared(path));
    }
    fn prepared(
        self,
        path: &std::path::Path,
    ) -> impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static {
        let path = path.to_path_buf();
        move || campaign::save_bytes(&path, &self, decode_slot)
    }
}
pub(super) fn slot_label(i: usize) -> String {
    match i {
        0 => "Autosave".into(),
        1 => "Quicksave".into(),
        PREVIOUS => "Previous".into(),
        7 => "Departure".into(),
        8 => "Vienna".into(),
        9 => "Vyšehrad".into(),
        10 => "London".into(),
        11 => "Finale".into(),
        _ => format!("Slot {}", own_number(i)),
    }
}
/// The first four saves of the player lie before the others, see `slots`.
pub(super) fn own_number(slot: usize) -> usize {
    if slot < PREVIOUS { slot - 1 } else { slot - 7 }
}
pub(super) fn slot_detail(c: &Campaign, q: Option<&Quick>) -> String {
    let when = match q {
        Some(q) if q.phase == Phase::React => format!("Defense, round {}", q.round),
        Some(q) if q.phase == Phase::Player => format!("Your turn, round {}", q.round),
        Some(q) if q.rules.stepping => format!("Exploration turn {}", q.rules.steps),
        _ => "Exploring".into(),
    };
    format!(
        "{}  /  {when}  /  {} HP  /  {}",
        c.title(),
        c.health() - c.wounds,
        c.progress_label()
    )
}

impl Gate {
    pub(super) fn preserve_expedition(&self) -> Result<(), String> {
        let Some(dir) = &self.saves else {
            return Ok(());
        };
        let path = dir.join(SLOTS[0]);
        saver::settle(&path);
        if !self.unreadable && path.exists() {
            let old = Campaign::read(&path)?;
            old.save(&dir.join(SLOTS[PREVIOUS]))?;
        }
        Ok(())
    }

    // The preview is a separate profile. Loading a copy never points
    // autosaves, quicksaves or manual writes at the running preview.
    pub(super) fn open_slots(&mut self) {
        self.find_preview();
        self.list_slots();
    }
    /// The new window reads its list beside the game and needs only this.
    pub(super) fn find_preview(&mut self) {
        self.hud.slot_message.clear();
        self.hud.browsing_playtest = false;
        self.hud.playtest = self
            .saves
            .as_ref()
            .filter(|dir| self.startup && dir.ends_with("PragueSaves"))
            .and_then(|dir| dir.parent())
            .map(|root| root.join("Playtest/PragueSaves"))
            .filter(|dir| SLOTS.iter().any(|name| dir.join(name).is_file()));
    }

    pub(super) fn slot_directory(&self) -> Option<&std::path::Path> {
        if self.startup && self.hud.browsing_playtest {
            self.hud.playtest.as_deref()
        } else {
            self.saves.as_deref()
        }
    }

    pub(super) fn list_slots(&mut self) {
        self.hud.confirm_slot = None;
        self.hud.slots.clear();
        let Some(dir) = self.slot_directory().map(std::path::Path::to_path_buf) else {
            return;
        };
        saver::flush();
        for (i, name) in SLOTS.iter().enumerate() {
            let path = dir.join(name);
            let label = slot_label(i);
            let occupied = path.exists();
            let saved = read_slot(&path).ok();
            let loadable = saved.is_some();
            let detail = match saved {
                Some((c, q)) => slot_detail(&c, q.as_ref()),
                None if occupied => "Unreadable save".into(),
                None => "Empty".into(),
            };
            self.hud.slots.push(SlotInfo {
                label,
                detail,
                occupied,
                loadable,
            });
        }
    }

    pub(super) fn use_slot(&mut self, n: usize, action: Action) {
        if self.panel != Panel::Saves {
            return;
        }
        let Some(slot) = self.hud.slots.get(n) else {
            return;
        };
        let Some(dir) = self.slot_directory() else {
            return;
        };
        let path = dir.join(SLOTS[n]);
        let writing = matches!(action, Action::WriteSlot(_));
        if writing && (self.startup || !(2..PREVIOUS).contains(&n) || !self.can_save_turn())
            || !writing && !slot.loadable
        {
            return;
        }
        if !self.startup
            && (!writing || slot.occupied || path.exists())
            && self.hud.confirm_slot != Some(action)
        {
            self.hud.confirm_slot = Some(action);
            self.hud.slot_message = if writing {
                format!(
                    "Replace {}? Click Replace to confirm or Esc to cancel.",
                    slot.label
                )
            } else {
                format!(
                    "Load {} and leave your current turn? Click Load again or Esc to cancel.",
                    slot.label
                )
            };
            return;
        }
        let label = slot.label.clone();
        if writing {
            match self.capture_turn() {
                Ok(q) => {
                    // The row shows what is on its way. A failure lists the files again.
                    self.hud.confirm_slot = None;
                    self.hud.slots[n] = SlotInfo {
                        detail: slot_detail(&q.expedition, Some(&q)),
                        occupied: true,
                        loadable: true,
                        label: label.clone(),
                    };
                    self.hud.slot_message = format!("Saving {label}.");
                    self.desk.slots.sent.push(n);
                    q.hand_over(&path);
                }
                Err(e) => {
                    self.list_slots();
                    self.hud.slot_message = format!("Could not save. {e}");
                }
            }
        } else {
            match read_slot(&path) {
                Ok((c, q)) => {
                    self.last_xp = c.xp();
                    self.reload = Some(c);
                    self.resume = q;
                }
                Err(e) => {
                    self.list_slots();
                    self.hud.slot_message = format!("Cannot load {label}. {e}");
                }
            }
        }
    }
    pub(super) fn report_slot(&mut self, n: usize, error: Option<String>) {
        let label = slot_label(n);
        let named = self.desk.slots.get(n).map(|s| s.title());
        let line = match &error {
            None if self.panel != Panel::Saves => format!("Saved as {}.", named.unwrap_or(label)),
            None => format!("{label} saved. Your quicksave is unchanged."),
            Some(e) => format!("Could not save {label}. {e}"),
        };
        if self.panel != Panel::Saves {
            self.message(line);
            return;
        }
        if error.is_some() {
            self.list_slots();
        }
        self.hud.slot_message = line;
    }
    /// A talk, a film or a restored moment runs, which no save can hold.
    pub(super) fn mid_scene(&self) -> bool {
        self.cinematic() && self.story.shop.is_none()
    }
    pub(super) fn can_save_turn(&self) -> bool {
        !self.startup
            && !self.mid_scene()
            && (self.ready() || self.rules.loading.is_some())
            && matches!(self.phase, Phase::Explore | Phase::Player | Phase::React)
    }
    /// Waits for the disk. The game itself uses [`Quick::hand_over`].
    pub(super) fn write_turn(&self, path: &std::path::Path) -> Result<(), String> {
        saver::now(path, self.capture_turn()?.prepared(path))
    }
    pub(super) fn capture_turn(&self) -> Result<Quick, String> {
        if self.mid_scene() {
            return Err("You can save when this scene is over.".into());
        }
        if !self.can_save_turn() {
            return Err("Finish moving or wait for the next decision to save.".into());
        }
        let q = Quick::capture(self);
        if !q.valid() {
            return Err("Cannot save this turn. Your previous save is intact.".into());
        }
        Ok(q)
    }
    pub(super) fn saved_games(&self, c: &mut canvas::Canvas) {
        use canvas::*;
        c.panel([125, 66, 1030, 588]);
        c.txt(
            162,
            122,
            if self.startup && self.hud.browsing_playtest {
                "Playtest Saves"
            } else if self.startup {
                "Load My Saves"
            } else {
                "Save / Load"
            },
            SILVER,
            DISPLAY,
        );
        let selected = self.selected_save();
        if self.startup && self.hud.playtest.is_some() {
            c.button(
                [732, 88, 207, 39],
                if self.hud.browsing_playtest {
                    "My Saves"
                } else {
                    "Playtest Saves"
                },
                Action::BrowsePlaytest,
                selected == Some(Action::BrowsePlaytest),
            );
        }
        c.button(
            [955, 88, 157, 39],
            "Back",
            Action::Close,
            selected == Some(Action::Close),
        );
        if !self.startup {
            c.txt(164, 156, "Manual saves keep your exact turn.", DIM, BODY);
        }
        let ready = self.can_save_turn();
        let mut y = 118;
        let step = match self.hud.slots.iter().skip(7).filter(|s| s.occupied).count() {
            5.. => 37,
            4 => 39,
            3 => 43,
            2 => 46,
            _ => 50,
        };
        for (n, slot) in self.hud.slots.iter().enumerate() {
            if (self.startup || n > PREVIOUS) && !slot.occupied {
                continue;
            }
            y += step;
            c.rect(
                [160, y, 956, step - 3],
                if n % 2 == 0 { 0xff232127 } else { 0xff19171c },
            );
            c.txt(176, y + 31, &slot.label, SILVER, TITLE);
            c.txt(
                310,
                y + 31,
                &c.fit(&slot.detail, BODY, 523),
                if slot.loadable { IVORY } else { DIM },
                BODY,
            );
            if (2..PREVIOUS).contains(&n) && ready {
                let cmd = Action::WriteSlot(n);
                let confirm = self.hud.confirm_slot == Some(cmd);
                c.button(
                    [846, y + 2, 122, (step - 7).min(38)],
                    if confirm { "Replace" } else { "Save" },
                    cmd,
                    confirm,
                );
            }
            if slot.loadable {
                let cmd = Action::ReadSlot(n);
                if self.startup {
                    c.zone([160, y, 956, step - 3], cmd);
                    if selected == Some(cmd) {
                        c.border([160, y, 956, step - 3], AMBER);
                    }
                }
                c.button(
                    [980, y + 2, 122, (step - 7).min(38)],
                    "Load",
                    cmd,
                    self.hud.confirm_slot == Some(cmd) || selected == Some(cmd),
                );
            }
        }
        let message = if !self.hud.slot_message.is_empty() {
            &self.hud.slot_message
        } else if self.startup && self.hud.browsing_playtest {
            "Loads a copy. New progress goes to My Saves."
        } else if self.startup {
            if y == 118 {
                "No saves yet. Choose New Game to begin."
            } else {
                ""
            }
        } else if ready {
            "Previous keeps the autosave from your last run."
        } else {
            "You can save when exploring, choosing an action or reacting to an attack."
        };
        c.center(640, 632, &c.fit(message, BODY, 935), MINT, BODY);
    }
    pub(super) fn turn_snapshot(&self) -> Result<Vec<u8>, String> {
        let mut q = Quick::capture(self);
        q.history.clear();
        q.feed.clear();
        q.note.clear();
        q.stop_clock();
        for c in [&mut q.expedition, &mut q.checkpoint] {
            c.notes.forget_floors();
        }
        serde_json::to_vec(&q).map_err(|e| e.to_string())
    }

    /// What a load adds to a save older than the marks of items, the bar of each
    /// person or the journal's own record, and what goes on after it: the playing
    /// time and the map around the party. The load checks add it before they
    /// compare, so only a loss is a difference.
    pub(super) fn catch_up(&self, c: &mut Campaign) {
        c.number_goods();
        if c.bars.is_empty() {
            c.bars = self.campaign.bars.clone();
        }
        if c.notes.is_empty() {
            c.notes = self.campaign.notes.clone();
        }
        c.notes.learn(&self.campaign.notes);
        c.played.0 = c.played.0.max(self.campaign.played.0);
    }

    /// Compare a copied older quicksave with the live scene after using
    /// Quick Load. Only normalize documented format migrations and messages.
    pub(super) fn verify_quick_restore(&self, path: &std::path::Path) -> Result<(), String> {
        let (_, q) = read_slot(path)?;
        let mut q = q.ok_or("Expected an exact-turn quicksave")?;
        if self.history.first().map(String::as_str) != Some("Saved turn restored.") {
            return Err("Quick load fell back to the checkpoint".into());
        }
        for (i, actor) in q.actors.iter_mut().enumerate() {
            let f = if i > 0 && i < q.expedition.party.size() {
                actor.fighter(&q.expedition.sheet(i), q.zoned_armor)
            } else {
                actor.fighter(&q.expedition, q.zoned_armor)
            };
            actor.armor = f.armor;
            actor.wounds = f.wounds;
            actor.bashing = f.bashing;
            actor.aggravated = f.aggravated;
        }
        q.zoned_armor = true;
        self.check_loaded_scene(&mut q.expedition)?;
        self.catch_up(&mut q.expedition);
        // Whoever fights in the save has come out, which loading writes down.
        let mut met = q.expedition.clone();
        met.bring_out(|key| q.knows(key));
        q.expedition = met;
        q.history.clear();
        q.feed.clear();
        q.note.clear();
        q.stop_clock();
        let saved = serde_json::to_value(&q).map_err(|e| e.to_string())?;
        // Compare both f32 states directly, without a decimal round trip on one side.
        let mut live = Quick::capture(self);
        live.history.clear();
        live.feed.clear();
        live.note.clear();
        live.stop_clock();
        let restored = serde_json::to_value(&live).map_err(|e| e.to_string())?;
        for (i, (a, b)) in q.actors.iter().zip(&live.actors).enumerate() {
            let a = serde_json::to_value(a).map_err(|e| e.to_string())?;
            let b = serde_json::to_value(b).map_err(|e| e.to_string())?;
            if let Some((k, _)) = a
                .as_object()
                .unwrap()
                .iter()
                .find(|(k, v)| b.get(*k) != Some(*v))
            {
                return Err(format!("Quick load changed actor {i}, field {k}"));
            }
        }
        for (k, v) in saved.as_object().unwrap() {
            if restored.get(k) != Some(v) {
                let why = super::launch::differs(v, restored.get(k));
                return Err(format!("Quick load changed {k}. {why}"));
            }
        }
        println!(
            "Restored {} actors, dice stream, equipment, checkpoint and {:?} state from the earlier quicksave.",
            q.actors.len(),
            q.phase
        );
        Ok(())
    }

    pub(super) fn quicksave(&mut self) {
        let Some(dir) = &self.saves else { return };
        match self.capture_turn() {
            Ok(q) => {
                self.desk.slots.sent.push(1);
                q.hand_over(&dir.join("quick.json"));
            }
            Err(e) => self.message(format!("Quicksave failed. {e}")),
        }
    }

    pub(super) fn quickload(&mut self) {
        let Some(dir) = &self.saves else { return };
        if let Ok((c, q)) = read_slot(&dir.join("quick.json")) {
            self.last_xp = c.xp();
            self.reload = Some(c);
            self.resume = q;
        } else {
            self.panel = if self.startup {
                Panel::Start
            } else {
                Panel::World
            };
            self.note = "No valid quicksave found.".into();
        }
    }

    pub(super) fn restore(&mut self, r: &mut Running, q: Quick) {
        r.scene.sweep = Default::default();
        r.scene.casting.forget();
        // Keep defeated slots in the saved order. This also keeps every
        // queued attack, initiative tie, grapple and suppression index stable.
        let mut units = Vec::with_capacity(q.actors.len());
        let mut here = Vec::with_capacity(q.actors.len());
        for (i, a) in q.actors.into_iter().enumerate() {
            let (cell, _) = self.map.locate(a.at);
            let original = if i < self.team() {
                self.units.get(i)
            } else {
                self.units
                    .iter()
                    .skip(self.team())
                    .find(|u| u.key == a.key && u.kind == a.kind)
            };
            let id = if a.kind == Kind::Christof {
                self.units[i].id
            } else if self.campaign.level().defeated.contains(&a.key) {
                0
            } else if let Some(u) = original {
                u.id
            } else {
                self.message("Scene changed. Loaded exploration progress only.");
                return;
            };
            let key = if a.kind == Kind::Christof {
                self.units[i].key
            } else {
                a.key
            };
            let leaves = a.gone_in_tie() && id != 0;
            let mut u = Unit::new(id, key, a.kind, a.at, cell);
            // Scene data owns the role. The save owns wounds, broken armour,
            // spent blood and initiative. Never reroll traits at reload.
            if let Some(spawn) = original {
                u.role = spawn.role;
                u.start_hidden = spawn.start_hidden;
                u.person = spawn.person;
                u.f = if i > 0 && i < self.team() {
                    a.rebuild(&self.campaign.sheet(i), q.zoned_armor, spawn.f)
                } else {
                    a.rebuild(&self.campaign, q.zoned_armor, spawn.f)
                };
            } else {
                u.f = a.fighter(&self.campaign, q.zoned_armor);
            }
            u.condition = a.condition;
            u.score = a.score;
            u.rating = a.rating;
            u.acted = a.acted;
            u.engaged = a.engaged;
            u.blood = a.blood;
            here.push(u.alive() || leaves);
            units.push(u);
        }
        if here.iter().filter(|&&h| h).count() != self.units.len() {
            self.message("Scene roster changed. Loaded exploration progress only.");
            return;
        }
        for (u, _) in units.iter().zip(here).filter(|&(_, here)| here) {
            world::place(r, u.key, u.at);
            if u.condition.disarmed {
                r.world.things[u.key].wielded = None;
            }
            if u.engaged {
                turns::restore_standing(r, u.key, u.start_hidden);
                // A loaded combatant is already on its feet. Do not blend
                // back from the hidden pose or replay its ambush.
                if u.start_hidden != 0
                    && let Some(a) = &mut r.anims[u.key]
                {
                    a.player.fade_step(1.);
                    a.player.evaluate();
                }
            }
            let [x, y] = u.condition.facing;
            if x != 0. || y != 0. {
                let yaw =
                    (vtm_game::maths::atan2_deg(f64::from(y), f64::from(x)) - 90.).rem_euclid(360.);
                r.world.things[u.key].rotation = crate::game::facing_matrix(yaw);
                r.world.things[u.key].euler = None;
                r.sim.things[u.key].yaw = yaw;
            }
        }
        if let Some(ally) = &mut self.ally {
            ally.restore(r, q.ally, q.round);
        }
        self.units = units;
        self.checkpoint = q.checkpoint;
        self.phase = q.phase;
        self.formation_held = self.phase == Phase::Explore;
        self.round = q.round;
        self.order = q.order;
        self.turn = q.turn;
        self.target = q.target;
        self.guard = q.guard;
        self.armed = q.armed;
        self.aim = q.aim;
        self.sprint = q.sprint;
        self.remaining = q.remaining;
        self.rules = q.rules;
        self.turns = q.turns;
        self.rng = q.rng;
        self.wits = q.wits;
        self.keep_tune(q.tune);
        self.restore_lines(q.feed, q.history, q.note);
    }

    /// The lines of the save take the place of those on the screen.
    fn restore_lines(&mut self, feed: Vec<combat_log::Entry>, history: Vec<String>, note: String) {
        self.feed = if feed.is_empty() {
            combat_log::restore(&history)
        } else {
            let mut rows = feed;
            combat_log::initiative::restore_details(&mut rows, &history);
            rows
        };
        self.book = Default::default();
        self.history = history;
        // The new screen shows a line for a moment, and that moment is over.
        self.note = if self.new_screen() { "".into() } else { note };
        self.log("Saved turn restored.".into());
    }
}

// Older manual saves still have the last transform in the combat roster.
// A plain autosave may use these positions only when the entire expedition
// is identical. Never import another slot's progression, initiative or gear.
impl Gate {
    pub(super) fn previous_poses(&self) -> std::collections::BTreeMap<usize, (Pos, f32)> {
        let c = &self.campaign;
        let mut poses = std::collections::BTreeMap::new();
        let mut collect = |q: &Quick| {
            for a in &q.actors {
                if a.kind == Kind::Christof
                    || !c.level().defeated.contains(&a.key)
                    || !a.at.iter().all(|n| n.abs() < 100_000.)
                {
                    continue;
                }
                let [x, y] = a.condition.facing;
                let yaw = (y.atan2(x).to_degrees() - 90.).rem_euclid(360.);
                if yaw.is_finite() {
                    poses.insert(a.key, (a.at, yaw));
                }
            }
        };
        if let Some(q) = &self.resume {
            collect(q);
        } else if let Some(dir) = &self.saves {
            for name in &SLOTS[1..PREVIOUS] {
                if let Ok((saved, Some(q))) = read_slot(&dir.join(name))
                    && saved == *c
                {
                    collect(&q);
                    break;
                }
            }
        }
        poses
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tactics::Follow;
    use super::*;
    use vtm_game::rpg::dark_ages::Damage;

    /// A saved turn passes the checks.
    pub(in crate::gate) fn holds(saved: &[u8]) -> bool {
        serde_json::from_slice(saved).is_ok_and(|q: Quick| q.valid())
    }
    /// Writes the fight down as a manual save does, reads it back and plays on
    /// in the same room.
    pub(in crate::gate) fn reloaded(g: &mut Gate) {
        assert!(g.can_save_turn());
        let saved = g.turn_snapshot().unwrap();
        let q: Quick = serde_json::from_slice(&saved).unwrap();
        assert!(q.valid());
        g.campaign = q.expedition;
        g.checkpoint = q.checkpoint;
        for (i, a) in q.actors.into_iter().enumerate() {
            let sheet = g.campaign.sheet(if i < g.team() { i } else { HERO });
            let f = a.rebuild(&sheet, q.zoned_armor, g.units[i].f);
            let u = &mut g.units[i];
            (u.f, u.condition) = (f, a.condition);
            (u.score, u.rating, u.blood) = (a.score, a.rating, a.blood);
            (u.acted, u.engaged) = (a.acted, a.engaged);
        }
        (g.phase, g.round, g.order, g.turn) = (q.phase, q.round, q.order, q.turn);
        (g.target, g.guard, g.armed, g.aim) = (q.target, q.guard, q.armed, q.aim);
        (g.sprint, g.remaining) = (q.sprint, q.remaining);
        (g.rules, g.turns, g.rng, g.wits) = (q.rules, q.turns, q.rng, q.wits);
        assert!(g.can_save_turn());
        assert_eq!(g.turn_snapshot().unwrap(), saved);
    }

    /// The part of a load that brings the log back. The rest needs a level.
    pub(in crate::gate) fn lines_back(g: &mut Gate, q: Quick) {
        g.restore_lines(q.feed, q.history, q.note);
    }

    /// Whether a save of this moment would be turned down.
    pub(in crate::gate) fn refused(g: &Gate) -> bool {
        !Quick::capture(g).valid()
    }

    fn turn(campaign: Campaign) -> Gate {
        let mut g = Gate::new(197, campaign, None);
        for (i, k) in [Kind::Christof, Kind::Leader].into_iter().enumerate() {
            let mut u = Unit::new(i as i32 + 11, 32 + i, k, [0.; 3], 7);
            u.engaged = true;
            u.f = u.kind.opponent(&g.campaign);
            g.units.push(u);
        }
        g.order = vec![HERO, 1];
        g.phase = Phase::Player;
        g.round = 2;
        g.target = Some(1);
        g
    }

    #[test]
    fn wonders_keep_charges_and_followup_in_a_real_turn_slot() {
        let mut g = turn(Campaign::default());
        g.turn = g.order.len();
        g.rules.extra = Some(Follow {
            attack: Attack::Strike,
            step: 2,
            target: 1,
            fixed: false,
            forecast: None,
            relic: None,
        });
        let mut base = serde_json::to_value(Quick::capture(&g)).unwrap();
        assert!(base["actors"][0]["condition"].get("imprint").is_none());
        base["actors"][0]["condition"]["imprint"] = serde_json::json!({"spent":1u64<<(wonders::Gift::Again as u8),"primed":1u64<<(wonders::Gift::Brand as u8),"last":2});
        let q: Quick = serde_json::from_value(base.clone()).unwrap();
        assert!(q.valid());
        assert_eq!(serde_json::to_value(&q).unwrap(), base);
        assert!(
            q.actors[0]
                .condition
                .imprint
                .ready()
                .any(|b| b == wonders::Gift::Brand)
        );
        let unknown = 1u64 << wonders::Gift::ALL.len();
        for (k, v) in [("primed", unknown << 1), ("spent", unknown), ("last", 3)] {
            let mut bad = base.clone();
            bad["actors"][0]["condition"]["imprint"][k] = v.into();
            assert!(!serde_json::from_value::<Quick>(bad).unwrap().valid());
        }
    }

    /// Christof and Wilhem between two fights.
    fn company() -> Gate {
        let mut g = Gate::new(197, Campaign::with_wilhem(), None);
        for (i, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
            let mut u = Unit::new(i as i32 + 11, i, Kind::Christof, [0.; 3], 0);
            u.person = Some(p);
            u.f = Gate::equipped_fighter(&g.campaign.sheet(i), 0);
            g.units.push(u);
        }
        g
    }

    #[test]
    fn a_save_keeps_what_each_turn_began_with() {
        let mut g = company();
        let start = tactics::Start {
            moved: 55.,
            stride: 4,
            hobbled: true,
        };
        g.rules.start = start;
        g.turns[0].rules.start = start;
        let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        let q: Quick = serde_json::from_value(saved.clone()).unwrap();
        assert!(q.valid());
        assert_eq!([q.rules.start, q.turns[0].rules.start], [start; 2]);
        for rules in ["/rules", "/turns/0/rules"] {
            let mut old = saved.clone();
            let kept = old.pointer_mut(rules).unwrap().as_object_mut().unwrap();
            assert!(kept.remove("start").is_some());
            let q: Quick = serde_json::from_value(old).unwrap();
            assert!(q.valid());
            let now = [q.rules.start, q.turns[0].rules.start];
            assert_eq!(now.iter().filter(|&&s| s == Default::default()).count(), 1);
            for (key, value) in [("stride", 5), ("moved", -1), ("moved", 200_000)] {
                let mut bad = saved.clone();
                bad.pointer_mut(rules).unwrap()["start"][key] = value.into();
                let q: Quick = serde_json::from_value(bad).unwrap();
                assert!(!q.valid(), "{rules} {key} {value}");
            }
        }
    }

    #[test]
    fn a_call_remembers_one_other_foe_and_old_saves_have_none() {
        let mut g = turn(Campaign::default());
        let mut guard = Unit::new(13, 34, Kind::Szlachta, [440., 0., 0.], 7);
        guard.f = guard.kind.opponent(&g.campaign);
        g.units.push(guard);
        g.units[1].condition.calling = Some(2);
        let mut saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        let mut q: Quick = serde_json::from_value(saved.clone()).unwrap();
        assert!(q.valid());
        assert_eq!(q.actors[1].condition.calling, Some(2));
        for bad in [HERO, 1, 3, usize::MAX] {
            q.actors[1].condition.calling = Some(bad);
            assert!(!q.valid(), "guard {bad}");
        }
        saved["actors"][1]["condition"]
            .as_object_mut()
            .unwrap()
            .remove("calling");
        let q: Quick = serde_json::from_value(saved).unwrap();
        assert!(q.valid() && q.actors[1].condition.calling.is_none());
    }

    #[test]
    fn feeding_state_is_bound_to_the_same_opponent_across_reload() {
        let mut g = turn(Campaign::default());
        g.units[HERO].condition.bite = g.round;
        g.units[HERO].condition.bite_foe = Some(1);
        g.units[1].condition.drained = 2;
        g.rules.grip = Some(tactics::Grip {
            foe: 1,
            holder: HERO,
            clinch: true,
        });
        let saved = serde_json::to_vec(&Quick::capture(&g)).unwrap();
        let mut q: Quick = serde_json::from_slice(&saved).unwrap();
        assert!(q.valid());
        assert_eq!(q.actors[HERO].condition.bite_foe, Some(1));
        assert_eq!(q.actors[1].condition.drained, 2);
        q.actors[HERO].condition.bite_foe = Some(2);
        assert!(!q.valid());
        q.actors[HERO].condition.bite_foe = Some(1);
        q.actors[1].condition.drained = 3;
        assert!(!q.valid());
    }

    #[test]
    fn old_mid_turn_save_keeps_follow_up_and_migrates_worn_cap() {
        let mut c = Campaign::default();
        c.bag.equip(Item::Cloth);
        c.bag.add(Item::Helm, 1);
        c.bag.equip(Item::Helm);
        let mut g = turn(c);
        g.turn = g.order.len();
        g.rules.extra = Some(Follow {
            attack: Attack::Strike,
            step: 2,
            target: 1,
            fixed: false,
            forecast: None,
            relic: None,
        });
        let mut saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        for name in ["expedition", "checkpoint"] {
            for key in ["exploding", "double_health"] {
                saved[name].as_object_mut().unwrap().remove(key);
            }
        }
        for actor in saved["actors"].as_array_mut().unwrap() {
            for key in [
                "initiative",
                "full_guard",
                "arm",
                "intent",
                "drained",
                "disarmed",
                "bite_foe",
            ] {
                actor["condition"].as_object_mut().unwrap().remove(key);
            }
        }
        for key in ["guards", "riposte_target"] {
            saved["rules"].as_object_mut().unwrap().remove(key);
        }
        saved["rules"]["extra"]
            .as_object_mut()
            .unwrap()
            .remove("fixed");
        saved["actors"][0]["armor"] = 1.into();
        let q = serde_json::from_value::<Quick>(saved).unwrap();
        assert!(q.valid());
        assert_eq!(q.rules.extra, g.rules.extra);
        assert!(q.rules.guards.is_empty());
        let hero = q.actors[HERO].fighter(&q.expedition, q.zoned_armor);
        assert!(hero.helmet && hero.mods.exploding);
        assert_eq!(hero.health(), 7);
        assert_eq!(hero.armor, 0);
        assert_eq!(hero.innate_soak, 0);
        assert_eq!(Attack::Head.armor_rating(hero), 1);
    }

    #[test]
    fn captains_gain_a_coat_only_on_legacy_import() {
        let mut g = turn(Campaign::default());
        g.units[1].kind = Kind::Captain;
        g.units[1].f = Kind::Captain.stats();
        g.units[1].f.armor = 0;
        let mut saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        for expected in [0, 2] {
            let q: Quick = serde_json::from_value(saved.clone()).unwrap();
            assert!(q.valid());
            let foe = q.actors[1].fighter(&q.expedition, q.zoned_armor);
            assert_eq!(foe.armor, expected);
            assert_eq!(foe.innate_soak, 0);
            assert_eq!(Attack::Head.armor_rating(foe), 0);
            saved.as_object_mut().unwrap().remove("zoned_armor");
        }
    }

    #[test]
    fn old_rat_tracks_keep_conscious_foes_alive_and_defeated_slots_down() {
        for doubled in [false, true] {
            let g = turn(Campaign::starting(true, doubled, Level::Standard));
            let scale = 1 + u8::from(doubled);
            for (kind, levels) in [(Kind::Rat, 3), (Kind::Leader, 7)] {
                for wounds in 0..=7 * scale {
                    let mut raw = serde_json::to_value(Quick::capture(&g)).unwrap();
                    raw.as_object_mut().unwrap().remove("bestiary");
                    let mut q: Quick = serde_json::from_value(raw).unwrap();
                    let a = &mut q.actors[1];
                    a.kind = kind;
                    a.wounds = wounds;
                    a.bashing = wounds / 2;
                    a.aggravated = wounds - a.bashing;
                    let down = wounds >= levels * scale;
                    if down {
                        q.expedition.level_mut().defeated.push(a.key);
                    }
                    q.upgrade_foes();
                    let a = &q.actors[1];
                    let f = a.fighter(&q.expedition, true);
                    assert_eq!(f.health(), 4 * scale);
                    assert_eq!(f.conscious(), !down);
                    assert!(a.bashing + a.aggravated <= a.wounds);
                    assert_eq!(a.wounds == 0, wounds == 0);
                    assert!(q.valid(), "{kind:?} {wounds} {doubled}");
                    let before = serde_json::to_vec(&q).unwrap();
                    q.upgrade_foes();
                    assert_eq!(serde_json::to_vec(&q).unwrap(), before);
                }
            }
        }
    }

    #[test]
    fn castle_guards_live_and_die_by_seven_levels() {
        for doubled in [false, true] {
            let mut c = Campaign::starting(true, doubled, Level::Standard);
            (c.floor, c.journey.room) = (1, prague::Room::Place(71));
            let mut g = turn(c);
            let guard = &mut g.units[1];
            guard.kind = Kind::Szlachta;
            guard.assign(Role::Guard, &g.campaign);
            let mut q = Quick::capture(&g);
            let (levels, convent) = if doubled { (14, 6) } else { (7, 3) };
            for wounds in 0..=levels {
                q.actors[1].wounds = wounds;
                let f = q.actors[1].fighter(&q.expedition, true);
                assert_eq!((f.health(), f.conscious()), (levels, wounds < levels));
                // Only the file of an older build has such wounds on a dead one.
                q.bury_guards();
                assert_eq!(q.actors[1].wounds, wounds, "still standing");
            }
            let key = q.actors[1].key;
            q.expedition.level_mut().defeated.push(key);
            for wounds in convent..=levels {
                q.actors[1].wounds = wounds;
                q.bury_guards();
                assert_eq!(q.actors[1].wounds, levels);
                assert!(!q.actors[1].fighter(&q.expedition, true).conscious());
            }
            // The ghouls of the convent do have three.
            q.expedition.journey.room = prague::Room::Assault;
            q.expedition.level_mut().defeated.push(key);
            q.actors[1].wounds = convent;
            q.bury_guards();
            assert_eq!(q.actors[1].wounds, convent);
        }
    }

    #[test]
    fn scene_traits_survive_a_restore_and_bone_plates_only_migrate_once() {
        let g = turn(Campaign::default());
        let mut q = Quick::capture(&g);
        let spawn = Role::FeverLeader.fighter();
        let f = q.actors[1].rebuild(&q.expedition, true, spawn);
        assert_eq!((f.dex, f.stamina, f.celerity), (2, 2, 1));
        q.actors[1].kind = Kind::WarGhoul;
        q.actors[1].armor = 0;
        q.actors[1].blood = 0;
        q.bestiary = false;
        q.upgrade_foes();
        let f = q.actors[1].fighter(&q.expedition, true);
        assert_eq!((f.armor, f.bone_plates, q.actors[1].blood), (3, true, 0));
        q.actors[1].armor = 0;
        q.upgrade_foes();
        let f = q.actors[1].fighter(&q.expedition, true);
        assert_eq!(f.armor, 0);
    }

    #[test]
    fn longer_track_protection_and_reservations_round_trip() {
        let mut g = turn(Campaign::starting(false, true, Level::Standard));
        g.units[HERO].f.wounds = 10;
        g.units[HERO].acted = true;
        g.units[1].f.wounds = 7;
        g.units[1].condition.arm = 2;
        g.units[1].condition.full_guard = Some(Defense::Dodge(1));
        g.guard = Defense::Parry(0);
        g.rules.guard_step = 2;
        g.rules.guards.push_back((Defense::Dodge(0), 3));
        g.rules.guards.push_back((Defense::Parry(0), 4));
        let mut q: Quick = serde_json::from_slice(&g.turn_snapshot().unwrap()).unwrap();
        assert!(q.valid());
        let hero = q.actors[HERO].fighter(&q.expedition, q.zoned_armor);
        assert_eq!((hero.wounds, hero.health()), (10, 14));
        let leader = q.actors[1].fighter(&q.expedition, q.zoned_armor);
        assert_eq!((leader.wounds, leader.health()), (7, 8));
        assert!(!hero.mods.exploding);
        assert_eq!(q.actors[1].condition.arm, 2);
        assert_eq!(q.actors[1].condition.full_guard, Some(Defense::Dodge(1)));
        assert_eq!(q.rules.guards, g.rules.guards);
        q.checkpoint.exploding = true;
        assert!(!q.valid());
        q.checkpoint.exploding = false;
        q.checkpoint.double_health = false;
        assert!(!q.valid());
        q.checkpoint.double_health = true;
        q.rules.guards[1].1 = 3;
        assert!(!q.valid());
        q.rules.guards[1].1 = 5;
        assert!(!q.valid());
    }

    #[test]
    fn queued_attacks_reject_duplicate_steps_and_invalid_targets() {
        let mut g = turn(Campaign::default());
        g.rules.queue.push_back(Follow {
            attack: Attack::called(Delivery::Bow, Location::Arm, false),
            step: 2,
            target: 1,
            fixed: true,
            forecast: Some((3, 8)),
            relic: None,
        });
        let mut q: Quick = serde_json::from_slice(&g.turn_snapshot().unwrap()).unwrap();
        assert!(q.valid());
        assert_eq!(q.rules.queue, g.rules.queue);
        q.rules.queue[0].target = 2;
        assert!(!q.valid());
        q.rules.queue[0].target = 1;
        q.rules.queue.push_back(q.rules.queue[0]);
        assert!(!q.valid());
        q.rules.queue[1].step = 3;
        q.rules.queue[1].attack = Attack::Strike;
        assert!(!q.valid());
    }
    #[test]
    fn save_preserves_pending_simultaneous_damage_and_rejects_bad_indices() {
        let mut g = Gate::new(197, Campaign::default(), None);
        g.units
            .push(Unit::new(11, 54, Kind::Christof, [1., 2., 3.], 7));
        g.units
            .push(Unit::new(12, 32, Kind::Leader, [1., 4., 5.], 8));
        g.order = vec![1, 0];
        g.phase = Phase::Player;
        g.turn = 1;
        g.target = Some(1);
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: 1,
            to: 0,
            kind: Attack::Strike,
            s: Strike {
                lost: 2,
                ..Default::default()
            },
        });
        let data = serde_json::to_vec(&Quick::capture(&g)).unwrap();
        let mut q: Quick = serde_json::from_slice(&data).unwrap();
        assert!(q.valid());
        assert_eq!(q.rules.effects[0].s.lost, 2);
        q.rules.effects[0].to = 2;
        assert!(!q.valid());
        q.rules.effects.clear();
        q.phase = Phase::React;
        assert!(!q.valid());
        q.turn = 0;
        assert!(q.valid());
        q.target = Some(56);
        assert!(!q.valid());
    }

    /// Write one slot, read it back as Quick Load does and clean up.
    fn reread(name: &str, saved: &serde_json::Value) -> Quick {
        let path =
            std::env::temp_dir().join(format!("vtm-wits-{}-{name}.json", std::process::id()));
        std::fs::write(&path, serde_json::to_vec(saved).unwrap()).unwrap();
        let read = read_slot(&path);
        let _ = std::fs::remove_file(&path);
        read.unwrap().1.expect("an exact turn")
    }

    #[test]
    fn older_saves_start_the_choice_stream_from_their_dice() {
        let mut g = turn(Campaign::default());
        for _ in 0..5 {
            g.die();
            g.wits.index(10);
        }
        let fresh = wits::Wits::from_dice(g.rng);
        assert_ne!(g.wits, fresh);
        let new = serde_json::to_value(Quick::capture(&g)).unwrap();
        assert!(new["wits"].as_u64().unwrap() > 0);
        let mut old = new.clone();
        old.as_object_mut().unwrap().remove("wits").unwrap();
        let mut damaged = new.clone();
        damaged["wits"] = 0.into();
        for (name, saved) in [("old", old), ("zero", damaged)] {
            let q = reread(name, &saved);
            assert_eq!((q.rng, q.wits), (g.rng, fresh), "{name}");
            // Nothing else in the save moved.
            let mut read = serde_json::to_value(&q).unwrap();
            read["wits"] = new["wits"].clone();
            assert_eq!(read, new, "{name}");
        }
    }

    #[test]
    fn a_save_keeps_the_choice_stream_in_the_middle() {
        let mut g = turn(Campaign::default());
        for used in 0..40 {
            let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
            let mut q = reread("middle", &saved);
            assert_eq!((q.rng, q.wits), (g.rng, g.wits), "{used}");
            assert_eq!(serde_json::to_value(&q).unwrap(), saved);
            for n in 1..20 {
                assert_eq!(q.wits.index(n), g.wits.index(n));
            }
        }
    }

    #[test]
    fn a_save_in_a_fight_keeps_the_music_of_the_scene() {
        let mut g = turn(Campaign::default());
        assert!(g.fighting());
        let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        assert!(saved.get("tune").is_none());
        g.keep_tune(Some("da_boss_2.mp3".into()));
        let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        let q = reread("tune", &saved);
        assert_eq!(q.tune.as_deref(), Some("da_boss_2.mp3"));
        g.phase = Phase::Explore;
        assert_eq!(Quick::capture(&g).tune, None);
    }

    /// A build from before the stream meets it as an unknown field. It must
    /// skip that field and still find an exact turn.
    #[test]
    fn unknown_fields_do_not_spoil_a_save() {
        let g = turn(Campaign::default());
        let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        let mut later = saved.clone();
        later["from_a_later_build"] = 9.into();
        let q = reread("later", &later);
        assert_eq!(serde_json::to_value(&q).unwrap(), saved);
    }

    /// Christof and Wilhem against the rat of the monastery, saving to a
    /// folder of their own.
    fn rat_fight(name: &str) -> (Gate, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("gate-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut g = Gate::new(197, Campaign::with_wilhem(), Some(dir.clone()));
        for i in 0..3 {
            let (key, kind) = [(32, Kind::Christof), (33, Kind::Christof), (372, Kind::Rat)][i];
            let mut u = Unit::new(i as i32 + 11, key, kind, [40. * i as f32, 0., 0.], 7);
            u.engaged = true;
            if i < g.team() {
                let sheet = g.campaign.sheet(i);
                u.person = Some(sheet.party.lead);
                u.f = Gate::equipped_fighter(&sheet, 0);
            } else {
                u.f = kind.opponent(&g.campaign);
            }
            g.units.push(u);
        }
        g.order = vec![HERO, 1, 2];
        g.phase = Phase::Player;
        g.round = 2;
        g.target = Some(2);
        (g, dir)
    }

    /// Fists and bullets only bruise a vampire. With every health level
    /// bruised they still stand, so the fight can go on, be won and be saved.
    #[test]
    fn a_fight_on_a_track_full_of_bruises_can_be_saved_and_won() {
        let (mut g, dir) = rat_fight("bruised");
        let h = Handle(crate::live::Live::new(Default::default()));
        let full = g.campaign.health();
        for u in &mut g.units[..2] {
            u.f.injure(Damage::Bashing, full);
            assert!(u.alive());
        }
        let standing = |mut c: Campaign, q: Option<Quick>| {
            for i in 0..2 {
                let mut f = Gate::equipped_fighter(&c, c.wounds);
                f.bashing = c.bashing;
                if let Some(q) = &q {
                    f = q.actors[i].fighter(&c, true);
                }
                assert!(f.conscious());
                assert_eq!((f.wounds, f.bashing, f.aggravated), (full, full, 0));
                c.swap_sheet(1);
            }
        };
        g.act(&h, Action::Save);
        let (c, q) = read_slot(&dir.join("quick.json")).expect("a quicksave");
        assert!(q.is_some());
        standing(c, q);

        g.units[2].f.wounds = g.units[2].f.health();
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert_eq!(g.phase, Phase::Explore);
        assert!(!g.note.contains("failed"), "{}", g.note);
        let (c, q) = read_slot(&dir.join("autosave.json")).expect("an autosave");
        assert!(q.is_none() && c.level().defeated.contains(&372));
        standing(c, q);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Retry goes back to the checkpoint and every exact turn holds one.
    #[test]
    fn a_refused_autosave_keeps_the_last_good_checkpoint() {
        let (mut g, dir) = rat_fight("refused");
        g.phase = Phase::Explore;
        g.campaign.willpower = 4;
        g.save(false);
        let good = g.checkpoint.clone();
        assert!(good.valid() && good.willpower == 4);
        g.campaign.willpower = 200;
        g.save(false);
        assert!(g.note.starts_with("Save failed."), "{}", g.note);
        assert!(g.checkpoint == good);
        g.campaign.willpower = 5;
        g.save(false);
        assert_eq!(g.checkpoint.willpower, 5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A broken file may still hold hours of play, so no save writes over it
    /// before its bytes are kept.
    #[test]
    fn a_damaged_save_is_kept_beside_the_new_one() {
        let (mut g, dir) = rat_fight("damaged");
        let h = Handle(crate::live::Live::new(Default::default()));
        let copies = |start: &str| -> Vec<Vec<u8>> {
            std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap())
                .filter(|e| {
                    let name = e.file_name().into_string().unwrap();
                    assert!(name.ends_with(".json"), "{name}");
                    name.starts_with(start) && name.contains(".unreadable-")
                })
                .map(|e| std::fs::read(e.path()).unwrap())
                .collect()
        };
        let store = |g: &mut Gate, slot: usize| match slot {
            0 => {
                g.phase = Phase::Explore;
                g.save(false);
                g.phase = Phase::Player;
            }
            1 => g.act(&h, Action::Save),
            n => {
                g.panel = Panel::Saves;
                g.list_slots();
                for _ in 0..2 {
                    g.act(&h, Action::WriteSlot(n));
                }
            }
        };
        for (slot, start) in [(0, "autosave."), (1, "quick."), (2, "manual-1.")] {
            let path = dir.join(SLOTS[slot]);
            let damaged = format!("{{ {start} the power went out").into_bytes();
            std::fs::write(&path, &damaged).unwrap();
            assert!(read_slot(&path).is_err());
            // A second save replaces a readable file and keeps nothing more.
            for _ in 0..2 {
                store(&mut g, slot);
                assert!(read_slot(&path).is_ok(), "{start}");
                assert_eq!(copies(start), std::slice::from_ref(&damaged), "{start}");
            }
        }
        // The early build wrote plain campaigns as quicksaves. They are fine.
        let early = serde_json::to_vec(&g.campaign).unwrap();
        std::fs::write(dir.join(SLOTS[1]), early).unwrap();
        store(&mut g, 1);
        // Settings are no saves. Their files are simply replaced.
        for _ in 0..2 {
            g.save_interface();
        }
        g.settle_saves();
        assert!(dir.join("interface.json").exists());
        assert_eq!(copies("").len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Second Wind and Last Dance queue one swing of their own. Won by the
    /// free hit of an ambush, it waits beside whatever its wearer still
    /// declares for the round.
    #[test]
    fn a_swing_won_in_an_ambush_can_be_saved_beside_any_declaration() {
        use Defense::{Dodge, Parry};
        let won = Follow {
            attack: Attack::Strike,
            step: 2,
            target: 2,
            fixed: false,
            forecast: None,
            relic: None,
        };
        let strike = |step| Follow {
            step,
            forecast: Some((5, 7)),
            ..won
        };
        let shot = |step| Follow {
            attack: Attack::Shot,
            ..strike(step)
        };
        let (mut g, dir) = rat_fight("won-swing");
        let path = dir.join("quick.json");
        // Of whoever acts, then of a companion waiting for the end of the round.
        for waiting in [false, true] {
            let mut save = |guards: &[(Defense, u8)], swings: &[Follow]| {
                let mut rules = Rules {
                    queue: swings.iter().copied().collect(),
                    guards: guards.iter().copied().collect(),
                    ..Default::default()
                };
                let (guard, step) = rules.guards.pop_front().unwrap_or((Defense::None, 0));
                rules.guard_step = step;
                let own = (guard, rules);
                let idle = (Defense::None, Rules::default());
                let (actor, companion) = if waiting { (idle, own) } else { (own, idle) };
                (g.guard, g.rules) = actor;
                (g.turns[0].guard, g.turns[0].rules) = companion;
                g.write_turn(&path)?;
                let q = read_slot(&path)?.1.ok_or("not an exact turn")?;
                let back = if waiting { &q.turns[0].rules } else { &q.rules };
                assert_eq!(back.queue, swings);
                Ok::<_, String>(())
            };
            for (guards, swings) in [
                (&[][..], &[won][..]),
                (&[(Dodge(0), 0)], &[won]),
                (&[(Parry(0), 0), (Dodge(1), 0), (Dodge(2), 0)], &[won]),
                (&[(Dodge(0), 1)], &[won, strike(2)]),
                (&[(Parry(0), 1), (Dodge(0), 3)], &[won, shot(2), shot(4)]),
                (&[], &[won, shot(2), shot(3), shot(4)]),
            ] {
                assert_eq!(save(guards, swings), Ok(()), "{guards:?} {swings:?}");
            }
            let at = |target| Follow { target, ..won };
            let bite = Follow {
                attack: Attack::Bite,
                ..won
            };
            for (guards, swings) in [
                (&[][..], &[at(1)][..]),
                (&[], &[at(3)]),
                (&[], &[bite]),
                (&[], &[won, won]),
                (&[], &[won, shot(3), shot(2)]),
                (&[], &[won, shot(2), strike(3)]),
                (&[], &[won, shot(2), shot(3), shot(4), shot(4)]),
                (&[(Dodge(0), 0)], &[won, strike(2)]),
                (&[(Dodge(0), 2)], &[won, strike(2)]),
            ] {
                assert!(save(guards, swings).is_err(), "{guards:?} {swings:?}");
            }
        }
        // Its own turn has come and three declared attacks still wait.
        g.turns[0] = Default::default();
        g.guard = Defense::None;
        g.rules = Rules {
            extra: Some(won),
            queue: [shot(2), shot(3), shot(4)].into(),
            ..Default::default()
        };
        g.turn = g.order.len();
        assert_eq!(g.write_turn(&path), Ok(()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Follow-ups are played after everybody has acted, and each one takes
    /// the round a step further past its order. The longest round has the
    /// free hit of an ambush, the shot it won, and three more declared
    /// shots of every member.
    #[test]
    fn every_follow_up_of_the_longest_round_can_be_saved() {
        let (mut g, dir) = rat_fight("follow-ups");
        let path = dir.join("quick.json");
        for i in 0..g.team() {
            let bag = g.kit_bag_mut(i);
            if !bag.worn(Item::Bow) {
                bag.add(Item::Bow, 1);
                assert!(bag.equip(Item::Bow));
            }
            bag.add(Item::Arrow, 9);
            (bag.ranged, bag.sheathed) = (true, false);
            g.units[i].f.archery = 4;
            // This gift takes the penalties off, or the fourth arrow of a
            // series would be too hard to shoot.
            g.units[i].condition.imprint = serde_json::from_value(serde_json::json!({
                "spent": 0, "primed": 1u64 << wonders::Gift::Step as u8, "last": 0
            }))
            .unwrap();
        }
        let shot = |step| Follow {
            attack: Attack::Shot,
            step,
            target: 2,
            fixed: false,
            forecast: Some((5, 7)),
            relic: None,
        };
        let won = Follow {
            forecast: None,
            ..shot(2)
        };
        g.rules.queue = [won, shot(2), shot(3), shot(4)].into();
        g.turns[0].rules.queue = [shot(2), shot(3), shot(4)].into();
        g.round = 1;
        g.order = vec![HERO, HERO, 1, 2];
        for u in &mut g.units[..2] {
            u.acted = true;
        }
        // The rat ends its turn, the last one of the order.
        g.turn = 3;
        g.phase = Phase::Enemy;
        g.end_turn();
        let mut played = 0;
        while g.round == 1 {
            assert_eq!((g.phase, g.turn), (Phase::Player, g.order.len() + played));
            assert_eq!(g.write_turn(&path), Ok(()), "follow-up {}", played + 1);
            let q = read_slot(&path).unwrap().1.expect("an exact turn");
            assert_eq!((q.turn, q.rules.extra), (g.turn, g.rules.extra));
            played += 1;
            g.end_turn();
        }
        assert_eq!(played, 7);
        // No round goes further.
        g.rules.extra = Some(shot(4));
        g.phase = Phase::Player;
        g.turn = g.units.len() + 1 + 3 * g.team();
        assert_eq!(g.write_turn(&path), Ok(()));
        g.turn += 1;
        assert!(g.write_turn(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// With a full disk nobody should lose hours of play by leaving the game.
    #[test]
    fn nobody_leaves_an_unwritten_autosave_without_a_word() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let (mut g, dir) = rat_fight("unwritten");
        g.phase = Phase::Explore;
        let good = g.campaign.willpower;
        for (leave, ask) in [
            (Action::Exit, Panel::Quit),
            (Action::Title, Panel::ReturnToTitle),
        ] {
            let left = |g: &Gate| g.exit || g.startup;
            g.campaign.willpower = 200;
            g.panel = Panel::Menu;
            g.act(&h, leave);
            assert!(!left(&g) && g.menu.warned && g.panel == ask);
            // Whoever turns back is told again the next time, in a fight too.
            g.act(&h, Action::Close);
            assert!(!g.menu.warned && g.panel == Panel::Menu);
            g.phase = Phase::Player;
            g.act(&h, leave);
            assert!(!left(&g) && g.menu.warned && g.panel == ask);
            g.act(&h, leave);
            assert!(left(&g));
            (g.exit, g.startup, g.phase) = (false, false, Phase::Explore);
            // A written autosave asks nothing.
            g.campaign.willpower = good;
            g.menu.clear();
            g.panel = Panel::Menu;
            g.act(&h, leave);
            assert!(left(&g) && !g.menu.warned);
            (g.exit, g.startup) = (false, false);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Saved before the flame bites, the game still knows who threw it.
    #[test]
    fn a_save_keeps_who_threw_the_flame() {
        let mut g = turn(Campaign::default());
        g.queue_burn(1, HERO, 2);
        g.phase = Phase::Player;
        let saved = serde_json::to_value(Quick::capture(&g)).unwrap();
        let rites = "/actors/0/condition/powers/magic/rites";
        let read = |v: &serde_json::Value| -> Quick { serde_json::from_value(v.clone()).unwrap() };
        let q = read(&saved);
        assert!(q.valid());
        let r = &q.actors[HERO].condition.powers.magic.rites;
        assert_eq!((r.burn, r.burner), (2, 1));
        let mut old = saved.clone();
        let kept = old.pointer_mut(rites).unwrap().as_object_mut().unwrap();
        assert!(kept.remove("burner").is_some());
        let q = read(&old);
        assert!(q.valid());
        assert_eq!(q.actors[HERO].condition.powers.magic.rites.burner, 0);
        let mut bad = saved;
        bad.pointer_mut(rites).unwrap()["burner"] = 7.into();
        assert!(!read(&bad).valid());
    }

    /// Older saves only say that a dagger is held in the off hand. It must not
    /// change into the next one that is picked up.
    #[test]
    fn a_dagger_held_in_an_older_save_stays_the_one_in_the_hand() {
        let mut c = Campaign::default();
        c.bag.dual = true;
        assert!(c.bag.valid());
        let mut slot = serde_json::to_value(Quick::capture(&turn(c.clone()))).unwrap();
        for part in ["expedition", "checkpoint"] {
            slot[part]["bag"]
                .as_object_mut()
                .unwrap()
                .remove("last_worn");
        }
        let q = reread("dagger", &slot);
        let mut plain = serde_json::to_value(&c).unwrap();
        plain["bag"].as_object_mut().unwrap().remove("last_worn");
        let plain = Campaign::decode(&serde_json::to_vec(&plain).unwrap()).unwrap();
        for mut c in [q.expedition, q.checkpoint, plain] {
            let b = &mut c.bag;
            assert!(b.dual && b.displayed(Item::Dagger).is_none());
            b.add(Item::Dagger, 1);
            b.pieces
                .0
                .push(inventory::Piece::example(Item::Dagger, 11, Item::Quill));
            let found = b.by_mark(11).unwrap();
            assert!(!found.active(b, false) && b.displayed(Item::Dagger).is_none());
            assert_eq!(b.next_spare(Item::Dagger), Some(found));
        }
    }

    /// The way into the besieged castle writes a file of its own. If the disk
    /// refuses it, the player is told and plays on.
    #[test]
    fn a_full_disk_does_not_end_the_game_at_the_castle() {
        use crate::gate::prague::{Room::Place, Visit};
        let c = crate::gate::turns::story(|c| {
            c.journey.room == Place(74) && c.at.is_none() && !c.journey.story.castle.fallen
        });
        for full in [false, true] {
            let name = format!("gate-castle-{full}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            if full {
                // Nothing can be written where this folder stands.
                std::fs::create_dir(saver::unfinished(&dir.join(MEDIEVAL))).unwrap();
            }
            let mut g = Gate::new(3, c.clone(), Some(dir.clone()));
            let doors = c.journey.room.exits();
            let doors = doors.map(|(entry, to, _)| (512 + entry as usize, Visit::Door(to)));
            let marks = crate::gate::chronicle::visits(74)
                .iter()
                .map(|m| (m.0, m.2));
            for (key, visit) in doors.chain(marks) {
                g.sites.push(Site {
                    stand: None,
                    container: false,
                    key,
                    id: 1,
                    at: [0.; 3],
                    cell: 0,
                    kind: SiteKind::Prague(visit),
                    name: "",
                    loot: vec![],
                    used: false,
                });
            }
            assert_eq!(g.begin_scene(std::path::Path::new("."), false), Ok(()));
            assert_eq!(dir.join(MEDIEVAL).is_file(), !full);
            let told = |s: &String| s.contains("Medieval checkpoint failed.");
            assert_eq!(told(&g.note), full, "{}", g.note);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
