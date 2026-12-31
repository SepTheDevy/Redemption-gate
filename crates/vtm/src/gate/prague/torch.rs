//! Anezka is a protected story actor. Keep her out of the hostile roster
//! (targeting, AI, XP, loot, saved indices) and merge her turn by initiative.
use super::*;
use vtm_game::{
    rpg::dark_ages::{Damage, Roll},
    services::thing::Animation,
};

const DEX: u8 = 2;
const MELEE: u8 = 1;
const WITS: u8 = 2;
const RATING: u8 = DEX + WITS;
// User0 on bone 17 reaches [8, 72, 78] at frame 15 of anezkaTorchAttack.
const REACH: f32 = 1.4 * METRE;
/// Units walked in a millisecond.
const PACE: f32 = 0.245;

#[derive(Clone, Default)]
enum ActionStep {
    #[default]
    Ready,
    Approach(usize, VecDeque<Pos>),
    Swing(usize),
    Recover(usize),
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(in crate::gate) struct Anezka {
    // Bind these to the current scene on every load. Saves are only possible
    // between actions, so an animation can never cause a second hit.
    #[serde(skip)]
    id: i32,
    #[serde(skip)]
    pub(in crate::gate) key: usize,
    #[serde(skip)]
    started: bool,
    #[serde(skip)]
    step: ActionStep,
    pub(in crate::gate) at: Pos,
    pub(in crate::gate) score: i16,
    pub(in crate::gate) acted: bool,
    stumble: bool,
    facing: Option<Pos>,
}

impl Anezka {
    pub(in crate::gate) fn id(&self) -> i32 {
        self.id
    }
    pub(in crate::gate) fn initiative_note(&self) -> String {
        format!(
            "Anezka   Initiative {} = d10 [{}] + rating {RATING} (Dex {DEX} + Wits {WITS})",
            self.score,
            self.score - i16::from(RATING)
        )
    }
    pub(in crate::gate) fn target(&self) -> Option<usize> {
        match self.step {
            ActionStep::Ready => None,
            ActionStep::Approach(i, _) | ActionStep::Swing(i) | ActionStep::Recover(i) => Some(i),
        }
    }

    pub(in crate::gate) fn swinging(&self) -> bool {
        matches!(self.step, ActionStep::Swing(_))
    }

    pub(in crate::gate) fn find(r: &Running, c: &Campaign, map: &nav::Map) -> Option<Self> {
        let template = match c.journey.room {
            Night => "anezka_torch",
            Assault if !c.journey.watch.rescued() => "anezka",
            _ => return None,
        };
        let key = r.world.things.iter().position(|t| t.tmpl == template)?;
        let (_, at) = map.locate(r.world.things[key].position);
        Some(Self {
            key,
            id: r.guid(key),
            at,
            ..Default::default()
        })
    }

    pub(in crate::gate) fn style(&self, r: &mut Running) {
        let npc = &mut r.world.things[self.key];
        if npc.tmpl == "anezka" && npc.wielded.as_deref() != Some("weaptorch") {
            npc.wielded = Some("weaptorch".into());
            npc.start_weapon = npc.wielded.clone();
        }
        r.scene.torch_bearer = Some(self.key);
        let t = r.scene.script_things.entry(self.key).or_default();
        t.shield
            .get_or_insert_with(|| b"normanShield_3.nod".to_vec());
        t.fill_light = 126;
        t.light = Some(crate::scene3d::ScriptLight {
            at_origin: false,
            traced_elevation: 115.,
            colour: [255., 139., 51.],
            intensity: 270.,
            radius: 255.,
            style: 0,
            material: vec![],
        });
    }

    /// Puts away what `style` has given her, once. What a scene gives her stays.
    pub(in crate::gate) fn lay_down(&self, r: &mut Running) {
        if r.scene.torch_bearer.take().is_none() {
            return;
        }
        let npc = &mut r.world.things[self.key];
        for held in [&mut npc.wielded, &mut npc.start_weapon] {
            if held.as_deref() == Some("weaptorch") {
                *held = None;
            }
        }
        if let Some(t) = r.scene.script_things.get_mut(&self.key) {
            t.shield = None;
            t.fill_light = 0;
            t.light = None;
        }
    }

    pub(in crate::gate) fn valid(&self, c: &Campaign, round: u32) -> bool {
        let point = |p: Pos| p.iter().all(|v| v.is_finite() && v.abs() < 100_000.);
        matches!(c.journey.room, Night | Assault)
            && point(self.at)
            && self.facing.is_none_or(point)
            && if round == 0 {
                self.score == 0 && !self.acted
            } else {
                (5..=14).contains(&self.score) || self.score == 0 && self.acted
            }
    }

    pub(in crate::gate) fn restore(&mut self, r: &mut Running, saved: Option<Self>, round: u32) {
        if let Some(a) = saved {
            self.at = a.at;
            self.facing = a.facing;
            self.score = a.score;
            self.acted = a.acted;
            self.stumble = a.stumble;
            world::place(r, self.key, self.at);
        } else if round > 0 {
            // An older quicksave already has a committed initiative order.
            // Join on the next roll without consuming saved dice.
            self.acted = true;
        }
    }

    pub(in crate::gate) fn stand_down(&mut self) {
        self.score = 0;
        self.acted = false;
        self.stumble = false;
    }

    fn motion(&self, h: &Handle, name: &str) {
        // The convent set uses "stand" for the attack, "special3" for idle.
        // Each clip loops. Stop the previous layer even for a missing cue.
        Animation::stop_action(h, self.id);
        if let Some(key) = vtm_game::rpg::combat::world::body_key(name) {
            Animation::play_script_motion(h, self.id, i32::from(key), name == "special3", 30.);
        }
    }

    fn face(&mut self, h: &Handle, at: Pos) {
        self.facing = Some(at);
        CombatWorld::face(h, self.id, at);
    }

    /// The time it did not need.
    fn walk(&mut self, h: &Handle, route: &mut VecDeque<Pos>, dt: u32) -> u32 {
        let mut budget = dt as f32 * PACE;
        while let Some(&next) = route.front() {
            let d = distance(self.at, next);
            if d > 0.01 {
                self.face(h, next);
                if budget < d {
                    self.at = nav::mix(self.at, next, budget / d);
                    budget = 0.;
                    break;
                }
                budget -= d;
            }
            self.at = next;
            route.pop_front();
        }
        h.on(self.id, |r, i, _| world::place(r, i, self.at));
        (budget / PACE) as u32
    }
}

impl Gate {
    pub(in crate::gate) fn ready_torch(&mut self, h: &Handle) {
        if let Some(a) = &mut self.ally
            && !a.started
        {
            a.started = true;
            a.motion(h, "special3");
            if let Some(at) = a.facing {
                a.face(h, at);
            }
        }
    }

    pub(in crate::gate) fn roll_torch(&mut self) {
        if self.ally.is_none() || !matches!(self.campaign.journey.room, Night | Assault) {
            return;
        }
        let d = self.die();
        let a = self.ally.as_mut().unwrap();
        a.score = i16::from(d + RATING);
        a.acted = false;
        let score = a.score;
        self.trace(format!(
            "Anezka   /   Initiative {score}   /   d10 [{d}] + Dex {DEX} + Wits {WITS}"
        ));
    }

    // The other opening combatants have different initiative ratings.
    // Ties on the die total use Dexterity + Wits. Keep the ambush first.
    pub(in crate::gate) fn torch_slot(&self) -> Option<usize> {
        let a = self.ally.as_ref()?;
        if a.score == 0 || !matches!(self.campaign.journey.room, Night | Assault) {
            return None;
        }
        let n = self.order.iter().enumerate().position(|(n, &i)| {
            if n == 0 && self.rules.surprise.is_some() || self.went_first(i) || self.called_up(i) {
                return false;
            }
            let u = &self.units[i];
            self.went_last(i) || (a.score, RATING) > (u.score, u.rating)
        });
        Some(n.unwrap_or(self.order.len()))
    }

    pub(in crate::gate) fn begin_torch_turn(&mut self) -> bool {
        if self.ally.as_ref().is_none_or(|a| a.acted)
            || self.rules.surprise.is_some()
            || !self.rules.effects.is_empty()
            || self.torch_slot().is_none_or(|slot| self.turn < slot)
            || !self.units.iter().any(Self::torch_foe)
        {
            return false;
        }
        self.phase = Phase::Ally;
        self.timer = pace::NEXT;
        self.note = "Anezka   /   Torch".into();
        true
    }

    fn torch_foe(u: &Unit) -> bool {
        (matches!(u.role, Role::Convent | Role::Revenant)
            || u.key == 61 && u.kind == Kind::Szlachta)
            && u.engaged
            && u.alive()
    }

    fn torch_reaches(&self, h: &Handle, from: Pos, u: &Unit) -> bool {
        Self::torch_foe(u) && distance(from, u.at) <= REACH && self.map.sight(h, from, u.at)
    }

    fn torch_approach(&self, h: &Handle, from: Pos) -> Option<(usize, VecDeque<Pos>)> {
        let mut targets: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| Self::torch_foe(u))
            .map(|(i, u)| (i, distance(from, u.at)))
            .collect();
        targets.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut tree = None;
        targets.into_iter().find_map(|(i, _)| {
            if self.torch_reaches(h, from, &self.units[i]) {
                return Some((i, VecDeque::new()));
            }
            let tree = tree.get_or_insert_with(|| self.map.tree(from));
            let route = self.melee_route(h, tree, from, None, i, REACH)?;
            let steps = nav::pitch(from, &route, f32::INFINITY, 3. * METRE);
            Some((i, steps.into()))
        })
    }

    pub(in crate::gate) fn advance_torch(&mut self, h: &Handle, dt: u32) {
        let mut a = self.ally.take().expect("convent ally turn");
        let mut step = std::mem::take(&mut a.step);
        if matches!(step, ActionStep::Ready) {
            if let Some((to, route)) = self.torch_approach(h, a.at) {
                if !route.is_empty() {
                    a.motion(h, "walk");
                }
                step = ActionStep::Approach(to, route);
            } else {
                self.log("Anezka cannot reach the attackers.".into());
            }
        }
        match step {
            ActionStep::Approach(to, mut route) => {
                if !route.is_empty() {
                    self.tempo.spare = a.walk(h, &mut route, dt);
                }
                if !route.is_empty() {
                    a.step = ActionStep::Approach(to, route);
                } else if self.torch_reaches(h, a.at, &self.units[to]) {
                    a.face(h, self.units[to].at);
                    a.motion(h, "stand");
                    self.timer = pace::TORCH;
                    a.step = ActionStep::Swing(to);
                } else {
                    self.log("Anezka closes the distance.".into());
                }
            }
            ActionStep::Swing(to) => {
                if self.torch_reaches(h, a.at, &self.units[to]) {
                    self.torch_contact(h, &mut a, to);
                }
                self.timer = pace::after_wounds(false, false);
                a.step = ActionStep::Recover(to);
            }
            ActionStep::Ready | ActionStep::Recover(_) => {}
        }
        a.acted = matches!(a.step, ActionStep::Ready);
        let done = a.acted;
        if done {
            a.motion(h, "special3");
        }
        self.ally = Some(a);
        if done {
            self.finish(h);
        }
    }

    fn torch_contact(&mut self, h: &Handle, a: &mut Anezka, to: usize) {
        let n = DEX + MELEE - u8::from(a.stumble);
        let hit = Roll::action(n, 6, false, false, self.campaign.exploding, &mut || {
            self.die()
        });
        let name = self.units[to].name();
        let mut row = combat_log::Entry::torch(self.log_name(to), &hit, n);
        self.trace(format!(
            "Anezka   /   Torch vs {name}   /   {}",
            dice::action(&hit, 6)
        ));
        a.stumble = hit.botch;
        if hit.successes == 0 {
            self.note = if hit.botch {
                "Anezka stumbles. One fewer die on her next attack."
            } else {
                "Anezka   /   Miss"
            }
            .into();
            self.trace(self.note.clone());
            self.record(row);
            return;
        }
        // A declared full dodge still works against the next blow. Do not
        // borrow Christof's weapon, Willpower or an undeclared reaction.
        if let Some(d @ Defense::Dodge(_)) = self.units[to].condition.full_guard {
            let f = self.defending(HERO, to, d);
            let difficulty = f.defense_difficulty(d, Attack::Strike);
            let dodge = self.action_roll(to, f.defense_pool(d), difficulty);
            self.units[to].condition.full_guard = Some(d.next());
            self.units[to].condition.stumble |= dodge.botch;
            row.torch_dodge(&dodge, difficulty, dice::defense_traits(d, f));
            self.trace(format!(
                "{name}   /   Dodge   /   {}",
                dice::action(&dodge, difficulty)
            ));
            if dodge.successes >= hit.successes {
                self.note = format!("{name} dodges the torch.");
                self.trace(self.note.clone());
                self.record(row);
                return;
            }
        }
        // DAV20 p. 356. A torch inflicts one level on contact. Only
        // Fortitude can soak fire. Aggravated on these ghouls is a house rule.
        let f = self.units[to].f;
        let mut resistance = None;
        if f.fortitude > 0 {
            let soak = Roll::make(f.fortitude, 5, false, &mut || self.die());
            self.trace(format!(
                "{name}   /   Fortitude   /   {}",
                dice::action(&soak, 5)
            ));
            if soak.successes > 0 {
                self.note = format!("{name} resists the fire.");
                self.trace(self.note.clone());
                row.fire(Some(&soak), 0);
                self.record(row);
                return;
            }
            resistance = Some(soak);
        }
        let lost = f.boxes(1).min(f.health() - f.wounds);
        let u = &mut self.units[to];
        u.f.injure(Damage::Aggravated, lost);
        self.pop = Some(Self::wound_cue(h, u, PopKind::Fire, &mut self.sound.voices));
        let mut at = nav::mix(u.at, a.at, 0.19);
        at[2] += 68.;
        h.on(a.id, |r, _, _| {
            r.scene.torch_hit = Some((r.scene.game_ms, at.map(f64::from)));
        });
        self.opening_sound("torch_light", at, 0.30);
        self.note = format!("Anezka   /   {name}   /   {lost} aggravated from fire");
        self.trace(self.note.clone());
        row.fire(resistance.as_ref(), lost);
        self.record(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall(seed: u64) -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(
            seed,
            Campaign::starting(true, false, Level::Standard).opening(),
            None,
        );
        g.map = nav::Map::practice_floor();
        for (i, (kind, key, at)) in [
            (Kind::Christof, 0, [-53., 0., 0.]),
            (Kind::Szlachta, 62, [0., 0., 0.]),
            (Kind::Szlachta, 63, [0., -80., 0.]),
        ]
        .into_iter()
        .enumerate()
        {
            let mut u = Unit::new(i as i32 + 1, key, kind, at, 0);
            if i == HERO {
                u.f = Gate::equipped_fighter(&g.campaign, 1);
            } else {
                u.assign(Role::Convent, &g.campaign);
            }
            u.score = 10;
            u.rating = u.f.initiative(1).1;
            u.engaged = true;
            g.units.push(u);
        }
        g.ally = Some(Anezka {
            key: 61,
            id: 8,
            score: 11,
            at: [70., 0., 0.],
            ..Default::default()
        });
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.round = 1;
        g.target = Some(2);
        (g, h)
    }

    fn swing(g: &mut Gate, h: &Handle) {
        assert!(g.begin_torch_turn());
        assert!(!g.ready());
        g.advance(h, 1);
        assert!(g.ally.as_ref().unwrap().swinging());
        assert_eq!(g.marked_foe(), Some(1));
        assert_eq!(g.target, Some(2));
        g.advance(h, pace::TORCH);
    }

    #[test]
    fn one_burn_even_on_exploding_tens_with_armour_and_no_player_cost() {
        for double in [false, true] {
            let (mut g, h) = hall(2); // 3, 10, 7 and 9 on the bonus die
            g.units[1].f.double_health = double;
            g.units[1].f.armor = 5;
            g.units[1].f.stamina = 5;
            g.rules.willpower = true;
            let expected = 1 + u8::from(double);
            swing(&mut g, &h);
            let f = g.units[1].f;
            assert_eq!(
                (f.wounds, f.aggravated, f.bashing, f.armor),
                (expected, expected, 0, 5)
            );
            assert_eq!(g.units[2].f.wounds, 0);
            assert_eq!(g.hero().f.wounds, 1);
            assert!(g.rules.willpower && !g.hero().acted);
            assert!(g.history.iter().any(|s| s.contains("+1 extra")));
            g.advance(&h, 1000);
            assert_eq!(g.phase, Phase::Player);
            assert_eq!(g.current(), HERO);
            assert_eq!(g.target, Some(2));
            assert!(g.ally.as_ref().unwrap().acted);
            assert!(!g.begin_torch_turn());
            g.advance(&h, 10000);
            assert_eq!(g.units[1].f.wounds, expected);
            g.units[1].f.heal(7);
            assert_eq!(g.units[1].f.wounds, expected);
            assert_eq!(Attack::Bite.inflicted_damage(KNIGHT, f), Damage::Lethal);
        }
    }

    #[test]
    fn no_burn_on_cancelled_roll_dodge_or_fortitude_five() {
        let (mut g, h) = hall(10); // 1, 2, 7
        swing(&mut g, &h);
        assert!(g.history.iter().any(|s| s.contains("cancels one")));
        assert!(g.pop.is_none());
        let (mut g, h) = hall(3);
        g.units[1].acted = true;
        g.units[1].condition.full_guard = Some(Defense::Dodge(0));
        swing(&mut g, &h);
        assert!(g.note.contains("dodges"));
        assert_eq!(g.units[1].condition.full_guard, Some(Defense::Dodge(1)));
        assert_eq!(g.units[1].f.wounds, 0);
        let (mut g, h) = hall(6); // 7, 6, 3 then a single 5
        g.units[1].f.fortitude = 1;
        swing(&mut g, &h);
        assert!(g.note.contains("resists"));
        assert_eq!(g.units[1].f.wounds, 0);
    }

    #[test]
    fn never_strikes_before_contact_or_an_unreachable_or_disengaged_target() {
        let (mut g, h) = hall(1);
        assert!(g.begin_torch_turn());
        g.advance(&h, 1);
        g.advance(&h, pace::TORCH - 1);
        assert_eq!(g.units[1].f.wounds, 0);
        g.units[1].at = [-270., 0., 0.];
        g.advance(&h, 1);
        assert_eq!(g.rng, 1);
        assert_eq!(g.units[1].f.wounds, 0);
        g.units[2].engaged = false;
        g.advance(&h, 1000);
        g.ally.as_mut().unwrap().acted = false;
        assert!(g.begin_torch_turn());
        let from = g.ally.as_ref().unwrap().at;
        g.advance(&h, 10000);
        let travel = distance(from, g.ally.as_ref().unwrap().at);
        assert!((3. * METRE - travel).abs() < 0.01);
        assert_eq!(g.phase, Phase::Player);
        assert_eq!(g.rng, 1);
        assert_eq!(g.units[2].f.wounds, 0);
        g.units[1].engaged = false;
        assert!(g.torch_approach(&h, from).is_none());
    }

    #[test]
    fn initiative_keeps_ambush_player_and_simultaneous_ghouls_in_order() {
        let (mut g, h) = hall(1);
        g.rules.surprise = Some((1, true));
        assert!(!g.begin_torch_turn());
        g.rules.surprise = None;
        g.ally.as_mut().unwrap().score = 10;
        assert_eq!(g.torch_slot(), Some(1));
        assert!(!g.begin_torch_turn());
        g.end_turn();
        assert_eq!(g.phase, Phase::Ally);
        g.advance(&h, 1);
        g.advance(&h, pace::TORCH);
        g.advance(&h, 1000);
        assert_eq!(g.phase, Phase::Enemy);
        assert_eq!(g.current(), 1);
        assert!(g.tied(1, 2));
        assert!(g.units[0].acted && !g.units[1].acted && !g.units[2].acted);
        assert!(!g.begin_torch_turn());
        let (mut g, h) = hall(1);
        g.ally.as_mut().unwrap().score = 10;
        g.delay_after(1);
        assert_eq!(g.phase, Phase::Ally);
        g.advance(&h, 1);
        g.advance(&h, pace::TORCH);
        g.advance(&h, 1000);
        assert_eq!(g.order, [1, 2, HERO]);
        assert_eq!(g.current(), 1);
        assert!(!g.hero().acted);
    }

    #[test]
    fn last_blow_awards_one_defeat_and_starts_recovery() {
        let (mut g, h) = hall(1);
        g.units[2].f.wounds = 3;
        g.units[2].engaged = false;
        g.campaign.level_mut().defeated.push(63);
        g.units[1].f.wounds = 2;
        swing(&mut g, &h);
        assert_eq!(g.campaign.level().defeated, [63]);
        g.advance(&h, 1000);
        assert_eq!(g.phase, Phase::Explore);
        assert_eq!(g.campaign.level().defeated, [63, 62]);
        assert_eq!(g.campaign.level().fights, 1);
        assert_eq!(g.campaign.journey.xp(), 4);
        assert_eq!(
            g.story.queued,
            Some(crate::gate::prague::dialogue::Cue::Collapse)
        );
        assert!(g.torch_slot().is_none());
        g.advance(&h, 10000);
        assert_eq!(g.campaign.level().defeated, [63, 62]);
    }

    #[test]
    fn story_helper_never_targets_other_actors_or_follows_into_daylight() {
        let (mut g, h) = hall(7);
        g.units[1].role = Role::Feeder;
        g.units[2].role = Role::Guard;
        assert!(!g.begin_torch_turn());
        g.campaign = g.campaign.daylight(true);
        assert!(g.torch_slot().is_none());
        g.roll_torch();
        g.advance(&h, 5000);
        assert_eq!(g.rng, 7);
        assert!(g.pop.is_none());
    }

    #[test]
    #[ignore = "Check the original convent cast, reach and weapon sockets in VTM_DATA"]
    fn torch_bearer_in_the_hall() {
        use vtm_formats::archive::Resource;
        use vtm_game::anim::{
            clip::{load_model, load_motion_set, read_resource},
            pose::{Affine, attachment_point, bone_world, clip_pose},
        };
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&root)).unwrap();
        let (level, scene) = Night.scene(1);
        let world = game
            .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        let map = nav::Map::new(&world.level, 1, false);
        let holder = &world.things[61];
        assert_eq!(holder.tmpl, "anezka_torch");
        assert_eq!(holder.wielded.as_deref(), Some("weaptorch"));
        assert_eq!(world.things[65].tmpl, "nun");
        assert!(world.things[65].wielded.is_none());
        let (_, start) = map.locate(holder.position);
        for key in [62, 63] {
            let t = &world.things[key];
            assert_eq!(t.tmpl, "szlachtaconvent");
            let (_, pos) = map.locate(t.position);
            let path = map.route(&map.tree(start), start, pos).unwrap();
            assert!(distance(start, pos) > REACH);
            assert!(nav::length(start, &path) < 3. * METRE);
        }
        let model = |name| load_model(&game.fs, &game.res, name).unwrap();
        let main = model(holder.model.as_deref().unwrap());
        for sub in [b"torch_3.nod".as_slice(), b"normanShield_3.nod"] {
            assert_eq!(model(sub).bones.len(), main.bones.len());
        }
        let set =
            load_motion_set(&game.fs, &game.res, holder.motion_set.as_deref().unwrap()).unwrap();
        let key = |name| vtm_game::rpg::combat::world::body_key(name).unwrap();
        let file = set.run(key("stand"), false)[0].clip_name();
        assert!(file.eq_ignore_ascii_case(b"anezkaTorchAttack.nad"));
        assert!(
            set.run(key("special3"), false)[0]
                .clip_name()
                .eq_ignore_ascii_case(b"anezkaTorchStand.nad")
        );
        let bytes = read_resource(&game.fs, &game.res, &Resource::KeyframeAnim(&file)).unwrap();
        let clip = vtm_formats::nad::parse(&bytes).unwrap().nad;
        let pose = clip_pose(&clip, pace::TORCH as f32 * 0.03, main.bones.len());
        let bones = bone_world(&main, &pose);
        let tip = attachment_point(
            &set,
            vtm_formats::nms::attach_id(b"User0").unwrap(),
            &bones,
            &Affine::IDENTITY,
        )
        .unwrap();
        assert!(
            tip[0].abs() < 10.
                && (70.0..f64::from(REACH)).contains(&tip[1])
                && (70.0..84.0).contains(&tip[2])
        );
    }
}
