//! DA20 pp. 195, 221, 280. A standing order stays with its bodies in
//! their room. Redemption caps servants at four. One 10th-generation
//! blood expenditure can animate at most two on a successful action.
use super::*;
use prague::Room::Place;
use serde::{Deserialize, Serialize};
use vitae::{Power, Vitae};
pub(super) const RADIUS: f32 = 6. * METRE;
const REACH: f32 = 1.5 * METRE;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Corpse {
    room: u8,
    key: usize,
    pub at: Pos,
    pub raised: bool,
    last: Option<u32>,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Orders {
    senses: bool,
    dead: Vec<Corpse>,
}
impl Campaign {
    /// WAR3_Main unlocks Shambling Hordes for Christof and the first
    /// Obfuscate power for Lily after the interrogation. Use DA20 for both.
    pub(super) fn necromancer(&self) -> bool {
        self.has_dots(training::BONE) >= 3
    }
    pub(super) fn obfuscate(&self) -> bool {
        self.secrecy() > 0
    }
}
/// The Bone Path can put a fallen creature's physical shell to work.
/// A servant always fights with the same modest corpse profile. It does
/// not inherit the original actor's weapons, powers or boss abilities.
pub(super) fn body(k: Kind) -> bool {
    use Resident::*;
    !matches!(
        k,
        Kind::Christof
            | Kind::Ahzra
            | Kind::Resident(
                Maqqabah
                    | OldWraith
                    | Wraith
                    | DarkHunter
                    | Entombed
                    | Corpse
                    | BoneSword
                    | BoneGreat
                    | BoneBow
                    | BoneWarden
                    | Mercurio
                    | Vaclav
                    | Ardan
                    | Virstania
                    | Etrius
                    | Vukodlak
                    | Zulo
                    | Regent
                    | Allatius
                    | Underprince
                    | ModernOrsi
                    | Lucretia
                    | StowawayElder
                    | Vozhd
            )
    )
}

impl Orders {
    pub fn leave_prague(&mut self) {
        for body in self.dead.iter_mut().filter(|d| d.room == 12) {
            body.key -= 1;
        }
    }
    pub fn valid(&self, s: &chronicle::Story) -> bool {
        (s.serena() || !self.senses)
            && self.dead.iter().enumerate().all(|(i, d)| {
                s.floor(d.room).defeated.contains(&d.key)
                    && s.resident(d.room, d.key)
                        .or_else(|| {
                            if d.room == 89 {
                                chronicle::occupant(d.room, d.key)
                            } else {
                                None
                            }
                        })
                        .is_some_and(body)
                    && d.at.into_iter().all(|n| n.abs() < 100_000.)
                    && (d.raised || d.last.is_none())
                    && !self.dead[..i]
                        .iter()
                        .any(|a| a.room == d.room && a.key == d.key)
                    && (!d.raised
                        || self.dead[..i]
                            .iter()
                            .filter(|a| a.room == d.room && a.raised)
                            .count()
                            < 4)
            })
    }
}
impl prague::Journey {
    pub fn remains(&self, key: usize) -> Option<&Corpse> {
        self.story
            .mortis
            .dead
            .iter()
            .find(|d| Place(d.room) == self.room && d.key == key)
    }
    pub fn record_corpse(&mut self, key: usize, at: Pos) {
        if let Place(room) = self.room
            && self.remains(key).is_none()
        {
            self.story.mortis.dead.push(Corpse {
                room,
                key,
                at,
                raised: false,
                last: None,
            });
        }
    }
}
impl Gate {
    pub(super) fn auspex(&self) -> bool {
        self.heightened(self.campaign.party.lead)
    }
    pub(super) fn heightened(&self, p: Person) -> bool {
        match p {
            Person::Serena => self.campaign.journey.story.mortis.senses,
            Person::Lily => self.campaign.journey.story.temple.senses,
            _ if p == self.campaign.party.lead => self.campaign.vitae().is_some_and(|v| v.senses),
            _ => self
                .campaign
                .party
                .others
                .iter()
                .find(|m| m.person == p)
                .and_then(|m| m.vitality)
                .is_some_and(|v| v.senses),
        }
    }
    pub(super) fn servants(&self, p: Person) -> usize {
        let j = &self.campaign.journey;
        let knows = self.campaign.dots(p, training::BONE) >= 3;
        let borrowed = self.borrowed_servant(p);
        j.story
            .mortis
            .dead
            .iter()
            .filter(|d| d.raised && j.room == Place(d.room) && (knows || borrowed == Some(d.key)))
            .count()
    }
    pub(super) fn visible_remains(&self, h: &Handle) -> bool {
        !self.bone_targets(h, false).is_empty()
    }
    pub(super) fn nearby_dead(&self) -> Vec<usize> {
        self.select_dead(|_| true)
    }

    pub(super) fn bone_targets(&self, h: &Handle, summon: bool) -> Vec<Pos> {
        self.available_dead(|p| self.map.sight_of_body(h, self.hero().at, p), summon)
            .into_iter()
            .map(|i| self.campaign.journey.story.mortis.dead[i].at)
            .collect()
    }
    pub(super) fn nearby_remains(&self) -> bool {
        !self.available_dead(|_| true, false).is_empty()
    }
    fn select_dead(&self, visible: impl Fn(Pos) -> bool) -> Vec<usize> {
        self.available_dead(visible, true)
    }
    fn available_dead(&self, visible: impl Fn(Pos) -> bool, summon: bool) -> Vec<usize> {
        let j = &self.campaign.journey;
        let mut keys = vec![];
        let mut active = 0;
        for (i, d) in j.story.mortis.dead.iter().enumerate() {
            if j.room != Place(d.room) {
                continue;
            }
            if d.raised {
                active += 1;
            } else if distance(d.at, self.hero().at) <= RADIUS && visible(d.at) {
                keys.push(i);
            }
        }
        keys.sort_by_key(|&i| distance(j.story.mortis.dead[i].at, self.hero().at) as u32);
        if summon {
            keys.truncate((4usize.saturating_sub(active)).min(2));
        } else {
            keys.truncate(1);
        }
        keys
    }
    pub(super) fn mortis_reason(&self, p: Power, v: Vitae) -> Option<&'static str> {
        if p == Power::Senses {
            return (self.campaign.insight(self.campaign.party.lead) == 0)
                .then_some("Requires Auspex.");
        }
        if !self.campaign.necromancer() {
            return Some("Requires Necromancy.");
        }
        if let Some(why) = self.kept_reason() {
            return Some(why);
        }
        if self.late_action()
            || !self.action_free()
            || self.rules.surprise.is_some()
            || self.pending_wounds()
        {
            return Some("Requires an action.");
        }
        if v.pool == 0 || v.allowance() == 0 {
            return Some("Requires one available blood.");
        }
        if self.servants(self.campaign.party.lead) >= 4 {
            return Some("Four servants already raised here.");
        }
        if self.nearby_dead().is_empty() {
            return Some("No available body within six metres.");
        }
        None
    }
    pub(super) fn bone_occult(&self) -> u8 {
        self.occult_of(self.campaign.party.lead)
    }
    fn occult_of(&self, who: Person) -> u8 {
        if who == Person::Serena {
            3
        } else {
            1 + u8::from(self.campaign.journey.story.floor(104).opened.contains(&309))
        }
    }
    pub(super) fn hordes_in(&self, f: Fighter, who: Person, l: &mut impl Ledger) -> u8 {
        let bell = if self.knell().is_some() { 3 } else { 0 };
        let base = [
            ("Wits", f.wits),
            ("Occult", self.occult_of(who)),
            ("Passing Bell", bell),
        ];
        f.geared_in(&base, discipline::focus(f, training::BONE), l)
    }
    /// The dice of a raising and where they come from. The tooltip and the
    /// roll share it.
    pub(super) fn hordes_pool(&self) -> (u8, String) {
        let f = self.profile(HERO);
        let occult = self.bone_occult();
        let gear = discipline::focus(f, training::BONE);
        let mut traits = format!("Wits {} + Occult {occult}", f.wits);
        if self.knell().is_some() {
            traits.push_str(" + 3 Passing Bell");
        }
        (
            self.hordes_in(f, self.campaign.party.lead, &mut ()),
            dice::pool(f, discipline::with_focus(traits, gear), false),
        )
    }

    pub(super) fn mortis_power(&mut self, h: &Handle, p: Power) {
        if p == Power::Senses {
            let b = match self.campaign.party.lead {
                Person::Lily => &mut self.campaign.journey.story.temple.senses,
                Person::Serena => &mut self.campaign.journey.story.mortis.senses,
                _ => &mut self.campaign.journey.vitae.as_mut().unwrap().senses,
            };
            *b = !*b;
            let state = if *b { "Double range" } else { "Off" };
            self.message(format!("Heightened Senses   /   {state}"));
            if self.auspex() {
                self.power_cue(p, None, true);
                self.search_shadows(h);
            }
        } else {
            // Check line of sight before limiting the cast to two remains.
            // A pair behind a wall must not crowd out the visible corpse.
            let raised = self.select_dead(|p| self.map.sight_of_body(h, self.hero().at, p));
            if raised.is_empty() {
                self.message("No visible body in reach.");
                return;
            }
            // DA20 p. 280 charges one blood only on a successful pair.
            // In initiative a valid roll uses the caster's regular action.
            if self.phase == Phase::Player || self.rules.stepping {
                self.spend_art_action();
            }
            let (dice, source) = self.hordes_pool();
            self.spend_knell();
            let roll = self.wp_roll(dice, 8);
            self.trace(format!(
                "{}   /   {source}   /   {}",
                self.hero().name(),
                dice::action(&roll, 8)
            ));
            self.record_test(HERO, "Mortis", &roll, 8, source, "");
            self.units[HERO].acted = self.phase == Phase::Player || self.rules.stepping;
            if roll.successes > 0
                && self
                    .campaign
                    .journey
                    .vitae
                    .as_mut()
                    .is_some_and(|v| v.pay(1))
            {
                let n = raised.len();
                for (order, i) in raised.into_iter().enumerate() {
                    self.raise_body(h, i, order == 0);
                }
                if self.lavish() && self.team() >= 3 && self.phase != Phase::Explore {
                    let witnesses = self.visible_foes(h, 10.);
                    self.notice_caster(&witnesses);
                }
                self.message(format!("Shambling Hordes   /   {n} raised   /   1 blood"));
            } else {
                self.power_cue(p, None, false);
                self.message("Shambling Hordes failed. No blood spent.");
            }
        }
        self.save(false);
    }
    fn raise_body(&mut self, h: &Handle, i: usize, first: bool) {
        let d = &mut self.campaign.journey.story.mortis.dead[i];
        d.raised = true;
        if let Some(id) = h.run(|r, _| {
            aftermath::revive(r, d.key);
            r.gone[d.key] = false;
            world::place(r, d.key, d.at);
            r.guid(d.key)
        }) {
            self.rise_pose(h, id);
            self.raising_cue(id, first);
        }
    }

    /// The Finger is subject to the same room limit as Shambling Hordes.
    pub(super) fn raise_marked(&mut self, h: &Handle, key: usize) -> bool {
        let j = &self.campaign.journey;
        let bodies = &j.story.mortis.dead;
        if bodies
            .iter()
            .filter(|d| d.raised && j.room == Place(d.room))
            .count()
            >= 4
        {
            return false;
        }
        let Some(i) = bodies
            .iter()
            .position(|d| j.room == Place(d.room) && d.key == key && !d.raised)
        else {
            return false;
        };
        self.raise_body(h, i, true);
        true
    }

    pub(super) fn lay_servant(&mut self, h: &Handle, key: usize) {
        let j = &mut self.campaign.journey;
        let Some(dead) = j
            .story
            .mortis
            .dead
            .iter_mut()
            .find(|d| j.room == Place(d.room) && d.key == key && d.raised)
        else {
            return;
        };
        dead.raised = false;
        dead.last = None;
        if let Some(unit) = self.units.iter_mut().find(|u| u.key == key && !u.alive()) {
            unit.at = dead.at;
            if let Some(body) = aftermath::lay(h, unit) {
                let fallen = &mut self.campaign.level_mut().fallen;
                fallen.retain(|d| d.key != key);
                fallen.push(body);
            }
        }
    }
    // Servants act on their necromancer's initiative. They can approach up to three
    // metres, never through an obstacle, and each gets one punch per round.
    pub(super) fn command_dead(&mut self, h: &Handle) -> bool {
        let knows = self.campaign.necromancer();
        let borrowed = self.borrowed_servant(self.campaign.party.lead);
        if (!knows && borrowed.is_none())
            || self.rules.surprise.is_some()
            || self.pending_wounds()
            || self.pending.is_some()
            || self.cinematic()
        {
            return false;
        }
        let j = &self.campaign.journey;
        let serial = self.campaign.rounds;
        let Some(i) = j.story.mortis.dead.iter().position(|d| {
            d.raised
                && j.room == Place(d.room)
                && d.last != Some(serial)
                && (knows || borrowed == Some(d.key))
        }) else {
            return false;
        };
        let d = &mut self.campaign.journey.story.mortis.dead[i];
        d.last = Some(serial);
        let mut from = d.at;
        let key = d.key;
        let Some(to) = (self.team()..self.units.len())
            .filter(|&k| {
                self.units[k].engaged
                    && self.units[k].alive()
                    && !self.units[k].unseen()
                    && !self.units[k].dormant()
            })
            .min_by_key(|&k| distance(self.units[k].at, from) as u32)
        else {
            return false;
        };
        let dest = self.units[to].at;
        if distance(from, dest) > REACH || !self.map.sight(h, from, dest) {
            let Some(path) = self.melee_route(h, &self.map.tree(from), from, None, to, REACH)
            else {
                return false;
            };
            let Some(at) = nav::pitch(from, &path, f32::INFINITY, 3. * METRE).pop() else {
                return false;
            };
            from = at;
            self.campaign.journey.story.mortis.dead[i].at = from;
            h.run(|r, _| world::place(r, key, from));
        }
        if distance(from, dest) > REACH || !self.map.sight(h, from, dest) {
            return false;
        }
        if let Some(id) = h.run(|r, _| r.guid(key)) {
            CombatWorld::face(h, id, dest);
            turns::play_first(
                h,
                id,
                &[
                    "punch",
                    "claw",
                    "swordslash",
                    "bluntbash",
                    "swordslash2",
                    "bluntbash2",
                    "dagger",
                    "thrust",
                    "bite",
                    "throwspell",
                ],
            );
        }
        let mut a = Resident::Corpse.fighter();
        a.mods.exploding = self.campaign.exploding;
        if self.hero().rites().possessed {
            a.strength += 1;
            a.damage += 1;
            a.brawl += 2;
        }
        self.break_truce(HERO, to);
        let defense = self.enemy_defense(to, Attack::Punch);
        let mut b = self.profile(to);
        let before = (a, b);
        let hit = strike(&mut a, &mut b, defense, Attack::Punch, || self.die());
        for line in dice::strike_log(
            "Shambling dead",
            Attack::Punch,
            defense,
            before.0,
            before.1,
            &hit,
        ) {
            self.trace(line);
        }
        self.strike_entry(
            &Impact {
                who: HERO,
                to,
                kind: Attack::Punch,
                defense,
            },
            before,
            &hit,
            Some("Shambling dead"),
        );
        if !hit.counter && hit.lost > 0 {
            let u = &mut self.units[to];
            let toll = u.suffer(hit.damage_type, hit.lost, self.round);
            self.pop = Some(Self::wound_cue(
                h,
                u,
                PopKind::Wound,
                &mut self.sound.voices,
            ));
            self.tell_toll(to, toll);
        }
        self.timer = pace::after_wounds(true, false);
        self.phase = Phase::Resolve;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hordes_choose_visible_bodies_before_limiting_the_count() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.campaign.journey.room = Place(12);
        for (i, x) in [35., -50., 93., 154., -216., RADIUS + 1.]
            .into_iter()
            .enumerate()
        {
            g.campaign.journey.record_corpse(112 + i, [x, 0., 0.]);
        }
        assert_eq!(g.nearby_dead(), vec![0, 1]);
        assert_eq!(g.select_dead(|p| p[0] >= 70.), vec![2, 3]);
        for i in [0, 1, 4] {
            g.campaign.journey.story.mortis.dead[i].raised = true;
        }
        assert_eq!(g.select_dead(|p| p[0] >= 70.), vec![2]);
        g.campaign.journey.story.mortis.dead[2].raised = true;
        assert!(g.nearby_dead().is_empty());
    }
    #[test]
    fn only_a_real_fallen_body_can_be_commanded_once() {
        let mut j = prague::Journey::default();
        j.story.north.shem = chronicle::Shem::Garinol;
        j.room = Place(12);
        j.record_corpse(114, [0.; 3]);
        j.record_corpse(114, [0.; 3]);
        assert!(!j.story.mortis.valid(&j.story));
        j.story.floors.entry(12).or_default().defeated.push(114);
        assert!(j.story.mortis.valid(&j.story));
        assert_eq!(j.story.mortis.dead.len(), 1);
        j.story.mortis.dead[0].raised = true;
        j.room = Place(21);
        assert!(j.remains(114).is_none());
        assert!(!body(Kind::Resident(Resident::Maqqabah)));
        assert!(!body(Kind::Resident(Resident::Mercurio)));
        assert!(!body(Kind::Resident(Resident::Corpse)));
    }
}
