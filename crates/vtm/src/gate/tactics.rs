//! Per-round conditions and declarations. Combat clocks here are initiative
//! rounds. No resource is spent merely by hovering a command.
use super::*;

pub(super) const UNAVAILABLE: &str = "Unavailable now. Check your turn, target and equipment.";
const BYPASS: &str = "Choose a location protected by armour to bypass it.";

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Plan {
    Single(Attack),
    Guard(Defense),
    Pair(Defense, Attack),
    Hail(u8),
    Series(Series),
    Will,
    Pain,
    Escape,
    Release,
    Feint,
    Prone,
    Rise(bool),
    Ready(bool),
    Delay,
    Aim,
    Reload(bool),
    Run,
    Salve,
    Torch,
    Antidote,
    Hide,
    Swap,
    Sheathe,
    Dual,
}
/// The training in stealth everybody has.
pub(super) const STEALTH: u8 = 2;
/// What a diversion is rolled with.
pub(super) const GUILE: [(&str, u8); 2] = [("Charisma", 3), ("Subterfuge", 2)];
/// What breaking free and holding on are rolled with.
pub(super) fn wrestling(f: Fighter) -> [(&'static str, u8); 3] {
    [
        ("Strength", f.strength),
        ("Potence", f.strength_dice() - f.strength),
        ("Brawl", f.brawl),
    ]
}
/// The training in archery that a move asks for.
pub(super) fn archery_for(plan: Plan) -> u8 {
    match plan {
        Plan::Single(Attack::Suppress) => 3,
        Plan::Hail(arrows) => arrows,
        _ => 0,
    }
}
#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Condition {
    #[serde(default, skip_serializing_if = "wonders::Imprint::empty")]
    pub imprint: wonders::Imprint,
    #[serde(default, skip_serializing_if = "boss::State::empty")]
    pub boss: boss::State,
    /// One real guard, chosen when battle begins. Enemy slots stay fixed
    /// even when the party changes leader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling: Option<usize>,
    /// A hostile Discipline this foe saw used, by person rather than slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saw_cast: Option<(Person, u32)>,
    #[serde(default)]
    pub echoes: u8,
    #[serde(default)]
    pub next_stride: u8,
    #[serde(default)]
    pub hobbled: bool,
    #[serde(default, skip_serializing_if = "discipline::Powers::empty")]
    pub powers: discipline::Powers,
    pub facing: [f32; 2],
    pub moved: f32,
    pub last_moved: f32,
    pub dazed: u32,
    #[serde(default)]
    pub oath: Option<(u32, bool)>,
    pub unbalanced: u32,
    pub rise_slow: u32,
    pub crippled: u8,
    #[serde(default)]
    pub arm: u8,
    pub stumble: bool,
    pub prone: bool,
    pub distracted: u32,
    pub blinded: u8,
    pub cover: u8,
    #[serde(default)]
    pub shooter_cover: u8,
    /// What stood between this enemy and each hero at the last count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<footing::Lane>,
    /// The doorway this enemy closes, or is about to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<footing::Post>,
    pub bite: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bite_foe: Option<usize>,
    #[serde(default)]
    pub drained: u8,
    /// The weapon was knocked away. It stays out of reach until the fight ends.
    #[serde(default)]
    pub disarmed: bool,
    #[serde(default)]
    pub initiative: String,
    #[serde(default)]
    pub full_guard: Option<Defense>,
    #[serde(default)]
    pub intent: Intent,
    #[serde(default)]
    pub earth: u8,
    #[serde(default)]
    pub invoked: bool,
    /// The round in which it last got up from the ground. Zero means never.
    #[serde(default)]
    pub stood: u32,
    /// The round that was still running when `unbalanced` moved on to the next.
    #[serde(default)]
    pub unbalanced_now: u32,
    /// The same for `distracted`.
    #[serde(default)]
    pub distracted_now: u32,
    /// Drawn once a round from the enemies' own stream. It settles close
    /// calls between powers, so the marker and the turn agree.
    #[serde(default)]
    pub whim: u16,
    /// The attack picked for a round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<(u32, Attack)>,
    /// The hero this enemy last went for, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarry: Option<(u32, Person)>,
    /// The hero who last hurt it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grudge: Option<Person>,
    /// The round in which a knock-down costs this fighter its action. Until
    /// that round has ended it lies on the ground. Zero means it never fell.
    #[serde(default)]
    pub floored: u32,
    /// The last round in which it grabbed or held somebody.
    #[serde(default)]
    pub clinched: u32,
    /// The last round in which it hurt a hero or used a power. Kept where the
    /// level gives the player time to breathe.
    #[serde(default)]
    pub landed: u32,
    /// Its part in the plan of its group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty: Option<pack::Duty>,
    /// The round in which it fell back to recover. Once is enough.
    #[serde(default)]
    pub fell_back: u32,
    /// The last round in which a blow, a hold or a spell cost a hero the turn.
    #[serde(default)]
    pub denied: u32,
    /// The last round in which the turn of a hero went into the answer to a
    /// blow and nothing else came of it.
    #[serde(default)]
    pub answered: u32,
    /// Attacks on this hero by enemies who could have reached somebody else.
    #[serde(default)]
    pub pressed: u16,
    /// This enemy had more than one hero to choose from this turn.
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub nerve: nerve::Nerve,
    #[serde(default, skip_serializing_if = "relics::State::empty")]
    pub relics: relics::State,
    #[serde(default, skip_serializing_if = "wonders::Marks::empty")]
    pub marks: wonders::Marks,
    #[serde(default, skip_serializing_if = "frenzy::Beast::empty")]
    pub beast: frenzy::Beast,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Grip {
    pub foe: usize,
    pub clinch: bool,
    pub holder: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Follow {
    pub attack: Attack,
    pub step: u8,
    pub target: usize,
    #[serde(default)]
    pub fixed: bool,
    /// What the player saw before the declaration. Never used to resolve a roll.
    #[serde(default)]
    pub forecast: Option<(u8, u8)>,
    /// The relic that gave this strike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relic: Option<Item>,
}
/// What a turn began with and used up. A delayed turn begins again, so all of
/// it has to come back.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Start {
    /// Distance covered earlier in the round, as in a free ambush action.
    pub moved: f32,
    pub stride: u8,
    pub hobbled: bool,
}
impl Start {
    pub(super) fn valid(self) -> bool {
        (0. ..=100_000.).contains(&self.moved) && self.stride <= 4
    }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Effect {
    #[serde(default)]
    pub follow: bool,
    /// The one who was struck had lost balance before this blow.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reeled: bool,
    pub who: usize,
    pub to: usize,
    pub kind: Attack,
    pub s: Strike,
}
impl Effect {
    /// Who takes the wound. A parry can turn the blow back on the attacker.
    pub fn victim(&self) -> usize {
        if self.s.counter { self.who } else { self.to }
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Rules {
    #[serde(default)]
    pub start: Start,
    #[serde(default)]
    pub loading: Option<ballistics::Reload>,
    #[serde(default)]
    pub shots: u8,
    pub queue: VecDeque<Follow>,
    pub extra: Option<Follow>,
    pub first: u8,
    pub guard_step: u8,
    /// Defense and action number. Zero means the full-defense progression.
    #[serde(default)]
    pub guards: VecDeque<(Defense, u8)>,
    /// A reserved guard of this turn has already answered an attack.
    #[serde(default)]
    pub guarded: bool,
    pub willpower: bool,
    pub spent: bool,
    pub pain: bool,
    #[serde(default)]
    pub fortified: bool,
    pub delayed: bool,
    pub effects: Vec<Effect>,
    pub grip: Option<Grip>,
    pub stepping: bool,
    pub sneaking: bool,
    pub surprise: Option<(usize, bool)>,
    /// Enemy's opening against the exploring character, with or without a free action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_ambush: Option<(usize, bool)>,
    /// The chosen first attack travels with this character until their action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<(usize, Attack)>,
    pub steps: u32,
    pub suppression: Option<usize>,
    pub riposte_ok: bool,
    #[serde(default)]
    pub riposte_target: Option<usize>,
    pub interrupt: bool,
    #[serde(skip)]
    pub ending_tie: bool,
    /// How the turn that is ending went, until its wounds are settled.
    #[serde(skip)]
    pub over: Option<relics::Turn>,
}

impl Condition {
    /// At Wounded and below, even part of a metre costs a die when
    /// attacking in the same turn (pp. 184, 333). Walking limits still apply.
    pub(super) fn move_penalty(f: Fighter, moved: f32) -> u8 {
        if f.wound_level() >= 4 && !f.mods.ignore_pain && moved > 0. {
            ((moved / METRE - 0.0001).ceil() as u8).clamp(1, 32)
        } else {
            0
        }
    }

    /// The last round went into getting up from the ground.
    pub(super) fn just_stood(&self, round: u32) -> bool {
        self.stood > 0 && round.checked_sub(1) == Some(self.stood)
    }

    /// On the ground: it dropped prone, or it still has to get up after a
    /// knockdown. Only gear against prone foes asks for the second.
    pub(super) fn grounded(&self, round: u32) -> bool {
        self.prone || round > 0 && self.floored >= round
    }

    /// Off balance in that round: +1 difficulty on every roll of its own.
    pub(super) fn unbalanced_in(&self, round: u32) -> bool {
        round > 0 && (self.unbalanced == round || self.unbalanced_now == round)
    }
    /// Distracted in that round: +2 difficulty on every defense.
    pub(super) fn distracted_in(&self, round: u32) -> bool {
        round > 0 && (self.distracted == round || self.distracted_now == round)
    }
    /// Off balance in the next round. A penalty that still runs keeps its round.
    pub(super) fn unbalance(&mut self, round: u32) {
        if self.unbalanced == round {
            self.unbalanced_now = round;
        }
        self.unbalanced = round + 1;
    }
    /// Distracted in the next round. A penalty that still runs keeps its round.
    pub(super) fn distract(&mut self, round: u32) {
        if self.distracted == round {
            self.distracted_now = round;
        }
        self.distracted = round + 1;
    }
    /// Distracted from now to the end of this round. One that waits for the
    /// next round stays.
    pub(super) fn distract_now(&mut self, round: u32) {
        if self.distracted > round {
            self.distracted_now = round;
        } else {
            self.distracted = round;
        }
    }
    /// Off balance in this round or the next. A gift waits until that has ended.
    pub(super) fn still_unbalanced(&self, round: u32) -> bool {
        self.unbalanced > 0 && self.unbalanced >= round
    }
    /// The same for distracted. Ravens that stay for the next round count too.
    pub(super) fn still_distracted(&self, round: u32) -> bool {
        self.distracted > 0 && self.distracted >= round || self.powers.magic.wild.swarm > 1
    }

    pub(super) fn mend(&mut self, n: u8) {
        self.blinded = self.blinded.saturating_sub(n);
        self.crippled = self.crippled.saturating_sub(n);
        self.arm = self.arm.saturating_sub(n);
    }

    pub fn face(&mut self, from: Pos, to: Pos) {
        let v = [to[0] - from[0], to[1] - from[1]];
        let len = v[0].hypot(v[1]);
        if len > 0.01 {
            self.facing = [v[0] / len, v[1] / len];
        }
    }
    pub fn flank(&self, from: Pos, at: Pos) -> u8 {
        let v = [from[0] - at[0], from[1] - at[1]];
        let len = v[0].hypot(v[1]);
        if len < 0.01 || self.facing == [0., 0.] {
            return 0;
        }
        let dot = (self.facing[0] * v[0] + self.facing[1] * v[1]) / len;
        if dot < -0.707 {
            2
        } else if dot < 0.45 {
            1
        } else {
            0
        }
    }
}

impl Rules {
    pub(super) fn ambusher(&self) -> Option<(usize, bool)> {
        self.surprise
            .map(|(_, free)| (HERO, free))
            .or(self.enemy_ambush)
    }
}

impl Gate {
    /// Puts gear on the round it counts for. Its five-round counter moves when a
    /// round starts, so before a fight these are the numbers of the first round.
    pub(super) fn set_gear_round(&self, f: &mut Fighter) {
        let before = u32::from(self.round == 0);
        f.mods.kit.first = self.round <= 1;
        f.mods.kit.beat = (self.campaign.rounds.wrapping_add(before) % 5) as u8;
    }
    pub(super) fn profile(&self, i: usize) -> Fighter {
        self.profile_from(i, self.units[i].f)
    }
    /// The same conditions on a changed copy, such as other gear in hand.
    pub(super) fn profile_from(&self, i: usize, f: Fighter) -> Fighter {
        let bag = (i < self.team()).then(|| self.kit_bag(i));
        self.profile_in(i, f, bag)
    }
    /// The same with another bag, for whoever only tries it on.
    pub(super) fn profile_in(
        &self,
        i: usize,
        mut f: Fighter,
        bag: Option<&inventory::Bag>,
    ) -> Fighter {
        let u = &self.units[i];
        let c = &u.condition;

        f.mods.active_potence = c.powers.potence;
        f.celerity = f.celerity.saturating_sub(c.powers.speed);
        f.mods.cover = c.cover.max(u8::from(c.prone));
        f.mods
            .add(Cause::Unbalanced, c.unbalanced_in(self.round).into());
        f.mods.blinded = c.blinded > 0;
        if u.wild().in_form() {
            if let Some(b) = bag {
                f.mods.kit = b.kit(self.campaign.rounds, true);
            }
            f.weapon = Weapon::Feral;
            f.damage = f.strength + 1;
            f.shield = false;
            f.mods.parrying_dagger = false;
        } else if c.disarmed {
            f.weapon = Weapon::Unarmed;
            f.damage = f.strength;
        }
        self.restrain(i, &mut f);
        self.set_gear_round(&mut f);
        if u.wild().rage > 0 {
            f.mods.add(Cause::Frenzy, 2);
        }
        f.mods.add(Cause::Stumble, c.stumble.into());
        let gloom = c.powers.magic.penalty(self.campaign.party.lead);
        f.mods.add(Cause::Gloom, gloom);
        u.rites().apply(&mut f);
        u.hostile().modify(&mut f);
        if i == HERO {
            f.mods.ignore_pain = self.rules.pain;
            f.mods.active_fortitude = self.rules.fortified;
            f.mods.willpower = self.rules.willpower;
        }
        f.mods.ignore_pain |= self.numb(i) || self.ridden(i);
        f
    }
    /// The fighter with the gear that helps them now. A weapon in the bag
    /// gives nothing to paws.
    pub(super) fn geared(&self, i: usize) -> Fighter {
        let mut f = self.units[i].f;
        f.mods.kit = self.profile(i).mods.kit;
        f
    }
    /// Metres that fit into one turn beside an action.
    pub(super) fn walk_metres(&self, i: usize) -> f32 {
        self.walk_metres_in(i, &mut ())
    }
    pub(super) fn walk_metres_in(&self, i: usize, l: &mut impl Ledger) -> f32 {
        let walk = self.geared(i).movement_in(l);
        let rush = walk * self.units[i].rush();
        l.note("Four legs", rush - walk);
        rush
    }
    /// The place in the order of a round for a given die, and the rating that
    /// settles a tie.
    pub(super) fn tempo(&self, i: usize, die: u8, l: &mut impl Ledger) -> (i16, u8) {
        let c = &self.units[i].condition;
        let (total, rating) = self.geared(i).initiative_in(die, l);
        let spear = 2 * i16::from(self.outreached(i));
        let slow = 2 * i16::from(c.rise_slow == self.round);
        // Only looks at the gift. The roll of the round spends it.
        let charm = { c.imprint }.initiative();
        l.note("Spear keeps you away", -f32::from(spear));
        l.note("Slow to rise", -f32::from(slow));
        l.note("Gift", f32::from(charm));
        (total - spear - slow + charm, rating)
    }
    pub(super) fn defending(&self, who: usize, to: usize, def: Defense) -> Fighter {
        self.defense_profile(who, to, def, self.profile(to))
    }
    pub(super) fn defense_profile(
        &self,
        who: usize,
        to: usize,
        def: Defense,
        f: Fighter,
    ) -> Fighter {
        let step = self.rules.guard_step.max(self.kept_step());
        let now = series::Moment {
            step,
            guarded: step > 0 && self.rules.guarded,
            ..Default::default()
        };
        self.defense_at(who, to, def, f, now)
    }
    /// What hides a foe from a companion who is not in control. The cover kept
    /// with a foe is the one the hero in control sees.
    fn hidden_from(&self, foe: usize, who: usize) -> Option<u8> {
        if foe < self.team() || !(HERO + 1..self.team()).contains(&who) {
            return None;
        }
        let lane = self.lane(foe, who)?;
        let prone = u8::from(self.units[foe].condition.prone);
        Some(lane.own.min(3).max(prone))
    }
    /// The same defense at a later step of a plan.
    pub(super) fn defense_at(
        &self,
        who: usize,
        to: usize,
        def: Defense,
        mut f: Fighter,
        now: series::Moment,
    ) -> Fighter {
        let c = &self.units[to].condition;
        if let Some(cover) = self.hidden_from(to, who) {
            f.mods.cover = cover;
        }
        self.charm_guard(who, to, def, now.used, &mut f);
        f.mods.relic.exposed = self.jacket_penalty(to);
        f.mods
            .add(Cause::Ghosted, self.units[to].hostile().defense());
        let warned = self.units[to].rites().familiar || self.units[to].thought().sight > 0;
        f.shift(Cause::Warned, warned.into());
        if who != to && !now.used.met(who) {
            f.shift(Cause::Memory, self.units[who].thought().memory as i8);
        }
        if to == HERO {
            f.outnumbered = self.outnumbered(Some(who));
            f.mods.step = now.step;
            f.mods.relic.steady = self.unmoved();
            f.mods.kit.again = now.guarded;
            if self.campaign.bag.worn(Item::Blessed)
                && self.units[who].kind == Kind::Ahzra
                && f.weapon == Weapon::Sword
            {
                f.shift(Cause::Bane, 2);
            }
        }
        if c.distracted_in(self.round) || self.round > 0 && c.powers.magic.wild.swarm > 0 {
            f.mods.add(Cause::Harried, 2);
        }
        if c.crippled > 0 && matches!(def, Defense::Dodge(_))
            || c.arm > 0 && matches!(def, Defense::Parry(_) | Defense::Block(_))
        {
            f.mods.add(Cause::Limb, 2);
        }
        f
    }
    pub(super) fn attack_profile(&self, kind: Attack, to: usize) -> Fighter {
        self.offense(HERO, kind, to)
    }
    pub(super) fn offense(&self, who: usize, kind: Attack, to: usize) -> Fighter {
        let mut f = self.profile(who);
        if who == HERO {
            f.mods.step = self
                .rules
                .extra
                .map_or(self.rules.first.max(self.kept_step()), |a| a.step);
        }
        self.offense_profile(who, kind, to, f)
    }
    pub(super) fn offense_profile(
        &self,
        who: usize,
        kind: Attack,
        to: usize,
        f: Fighter,
    ) -> Fighter {
        let now = series::Moment {
            shots: self.rules.shots,
            ..Default::default()
        };
        self.offense_at(who, kind, to, f, now)
    }
    /// Dice that wounds take for walking and attacking in one turn. The hero's
    /// way to the target of a close attack counts from the start, so the dice
    /// that are shown are the dice that are rolled. A later step of a plan has
    /// no movement left, so nobody walks before it.
    pub(super) fn walk_penalty(&self, who: usize, kind: Attack, to: usize, f: Fighter) -> u8 {
        let ahead = if who == HERO && !kind.ranged() && f.mods.step <= 1 {
            self.walk_ahead(to, self.attack_range(HERO, kind, f.weapon) * METRE)
        } else {
            0.
        };
        // The first turn of a fight starts afresh.
        let moved = if self.phase == Phase::Explore {
            0.
        } else {
            self.units[who].condition.moved
        };
        Condition::move_penalty(f, moved + ahead)
    }
    /// Whether wounds and the way to this foe leave the hero nothing to roll.
    pub(super) fn spent_by_walking(&self, kind: Attack, to: usize) -> bool {
        let mut own = self.profile(HERO);
        self.numbed(HERO, &mut own);
        kind != Attack::Crush
            && to < self.units.len()
            && self.walk_penalty(HERO, kind, to, own) > 0
            && self.attack_profile(kind, to).attack_pool(kind) == 0
    }
    /// Whether only the way to this foe takes the last dice. Whoever walks
    /// up now and does nothing else can strike in the next turn.
    pub(super) fn closer_first(&self, kind: Attack, to: usize) -> bool {
        if kind.ranged() || !self.spent_by_walking(kind, to) {
            return false;
        }
        let mut own = self.profile(HERO);
        self.numbed(HERO, &mut own);
        let mut f = self.attack_profile(kind, to);
        let walk = self.walk_penalty(HERO, kind, to, own);
        f.mods.undo(Cause::Walk, walk);
        let reach = self.attack_range(HERO, kind, own.weapon) * METRE;
        self.walk_ahead(to, reach) > 0. && f.attack_pool(kind) > 0
    }
    /// The same conditions drive the actual roll and the selected foe
    /// example on an item card. Do not spend or preview a planned move.
    pub(super) fn gear_against(&self, who: usize, kind: Attack, to: usize, f: &mut Fighter) {
        let target = &self.units[to];
        // A close attack walks up to its target before it lands.
        let distance_m = distance(self.units[who].at, target.at) / METRE;
        f.mods.kit.near = !kind.ranged() || distance_m <= 3.;
        f.mods.kit.far = kind.ranged() && distance_m > 10.;
        f.mods.kit.enemy_hurt = target.f.wounds > 0;
        f.mods.kit.enemy_prone = target.condition.grounded(self.round);
        f.mods.kit.enemy_vampire = target.f.vampire;
        f.mods.kit.surprise = who == HERO && self.rules.surprise.is_some_and(|(foe, _)| foe == to);
    }

    /// The same attack at a later step of a plan. The step itself is in `f`.
    pub(super) fn offense_at(
        &self,
        who: usize,
        kind: Attack,
        to: usize,
        mut f: Fighter,
        now: series::Moment,
    ) -> Fighter {
        let target = &self.units[to];
        if let Some(cover) = self.hidden_from(who, to) {
            f.mods.cover = cover;
        }
        self.numbed(who, &mut f);
        self.charm_attack(who, Some(to), kind, now.used, &mut f);
        self.gear_against(who, kind, to, &mut f);
        let masked = target
            .rites()
            .ward
            .max(target.thought().mask)
            .max(u8::from(target.thought().fade > 0) * 2);
        f.mods.add(Cause::Masked, masked);
        if who < self.team() {
            if kind != Attack::Crush && !now.used.struck(to) {
                f.mods.add(Cause::Opening, target.condition.powers.opening);
            }
            if target.condition.powers.faded {
                f.mods.add(Cause::Faded, 2);
            }
        }
        f.mods.add(Cause::Walk, self.walk_penalty(who, kind, to, f));
        let (more, fewer) = self.zeal(who);
        f.mods.add(Cause::Fury, more);
        f.mods.add(Cause::Adrift, fewer);
        // Rage forgets to cover up.
        let reckless = to >= self.team() && self.furious(to);
        f.mods.add(Cause::Reckless, reckless.into());
        if who == HERO {
            // Whoever stands around the target counts once the hero is there.
            let at = if kind.ranged() || f.mods.step > 1 {
                self.hero().at
            } else {
                self.arrival(to, self.attack_range(HERO, kind, f.weapon) * METRE)
            };
            f.outnumbered = if self.unhindered(kind) {
                0
            } else {
                self.outnumbered_at(at, Some(to))
            };
            f.mods.cover = f.mods.cover.max(target.condition.shooter_cover);
            if kind.ranged()
                && kind
                    .fire()
                    .is_none_or(|s| s.mode == FireMode::Single && now.shots <= 1 && !s.off)
                && kind != Attack::Suppress
                && f.mods.step <= 1
                && let Some((i, dice)) = self.aim
                && i == to
            {
                f.mods.kit.aimed = true;
                let aim = kind
                    .fire()
                    .map_or(dice, |s| s.gun.aim(f.mods.firearms, 3, dice));
                f.mods.add(Cause::Aim, aim);
            }
            if self.campaign.bag.worn(Item::Blessed)
                && target.kind == Kind::Ahzra
                && f.weapon == Weapon::Sword
            {
                f.shift(Cause::Bane, 2);
            }
        }
        if let Some(s) = kind.fire() {
            f.mods.ballistic = s
                .gun
                .difficulty(distance(self.units[who].at, target.at) / METRE);
            if who == HERO {
                f.mods.shots = now.shots;
            }
        } else if kind.ranged() {
            let far = if who.min(to) >= self.team() {
                distance(self.units[who].at, target.at)
            } else {
                self.range(who.max(to))
            };
            let far = kind.range_penalty(f.weapon, far / METRE).unwrap_or(3);
            f.mods.add(Cause::Range, far);
        } else if target.attack_weapon() == Weapon::Spear && f.weapon != Weapon::Spear {
            f.mods.add(Cause::Reach, 1);
        }
        if target.condition.blinded > 0 || self.helpless(to) {
            f.mods.add(Cause::Reeling, 2);
        }
        if kind != Attack::Crush {
            f.mods.add(Cause::Flank, self.open_side(who, to));
        }
        let limb = &self.units[who].condition;
        if limb.crippled > 0 && matches!(kind, Attack::Kick | Attack::Sweep | Attack::Tackle)
            || limb.arm > 0
                && !matches!(
                    kind,
                    Attack::Kick | Attack::Bite | Attack::Feed(_) | Attack::Tackle | Attack::Crush
                )
                && (kind != Attack::Sweep || f.weapon == Weapon::Spear)
        {
            f.mods.add(Cause::Limb, 2);
        }
        self.relic_dice(relics::Aimed { who, to, kind, now }, &mut f);
        // Fear costs a die, but never the last one.
        let shaken = self.units[who].condition.nerve.mood == nerve::Mood::Shaken;
        if shaken && f.attack_pool(kind) > 1 {
            f.mods.add(Cause::Shaken, 1);
        }
        f
    }
    pub(super) fn can_open(&self, kind: Attack) -> bool {
        self.phase == Phase::Explore && self.action_free() && self.can_arm(kind)
    }
    /// Some foe could be attacked this way now, chosen or not. The next click
    /// names one.
    pub(super) fn can_arm(&self, kind: Attack) -> bool {
        self.ready() && (self.team()..self.units.len()).any(|i| self.possible(kind, i))
    }
    /// Why an attack is out of the question just now, whoever it is meant for.
    /// Between fights only what the attacker lacks counts, so that the bar
    /// looks the same with and without a foe in sight.
    pub(super) fn strike_block(&self, kind: Attack) -> Option<&'static str> {
        let own = self.hero();
        let grip = self.rules.grip;
        Some(match self.phase {
            _ if self.can_arm(kind) => return None,
            Phase::Explore => return self.hands_lack(kind),
            Phase::Enemy | Phase::Resolve => "Enemy turn.",
            Phase::Ally => "Ally turn.",
            Phase::React => "Choose a defense first.",
            Phase::Defeat => "Party defeated.",
            _ if own.acted => "No action left this turn.",
            _ if self.rules.extra.is_some() => "Use this move or end the turn.",
            _ if self.sprint => "Running leaves no time to attack this turn.",
            _ if grip.is_some_and(|g| g.clinch) => "Clinched. Crush or break free through Moves.",
            _ if grip.is_some_and(|g| g.holder != HERO) => "Break free first.",
            _ if own.condition.prone && !kind.ranged() => "Stand up first.",
            _ => self.hands_lack(kind).unwrap_or_else(|| self.nobody(kind)),
        })
    }
    /// What the hands, the pack or the wounds of the attacker do not allow.
    pub(super) fn hands_lack(&self, kind: Attack) -> Option<&'static str> {
        let b = &self.campaign.bag;
        if self.hero().wild().in_form() && kind.ranged() {
            return Some("Leave Wolf Form to use weapons.");
        }
        let f = self.profile(HERO);
        if kind != Attack::Crush && f.attack_pool(kind) == 0 {
            return Some("Wounds leave no attack dice.");
        }
        let bow = |n| b.bow().is_some() && b.count(Item::Arrow) >= n;
        let fits = match (kind.aimed(), kind) {
            (Some((Delivery::Bullet(s), ..)), _) => kind.legal_fire() && b.can_fire(s),
            (Some((Delivery::Bow, ..)), _) => bow(1),
            (Some((Delivery::Throw, ..)), _) => matches!(f.weapon, Weapon::Dagger | Weapon::Spear),
            (_, Attack::Suppress) => bow(3) && f.archery >= archery_for(Plan::Single(kind)),
            (_, Attack::Disarm) => !f.weapon.natural(),
            (_, Attack::Crush | Attack::Bite | Attack::Feed(_)) => self.rules.grip.is_some(),
            (_, Attack::Riposte) => self.rules.extra.is_some(),
            // Made for one foe, who has to stand there.
            (_, Attack::Water | Attack::Stake | Attack::Impale) => false,
            (_, Attack::Jet | Attack::Vial | Attack::Grenade | Attack::StakeBolt) => false,
            _ => true,
        };
        let why = || match kind {
            Attack::Bite | Attack::Feed(_) => "This requires a grapple.",
            _ => self.lacks(kind, None, f).unwrap_or(UNAVAILABLE),
        };
        (!fits).then(why)
    }
    /// The attacker is ready, but there is nobody for this attack.
    pub(super) fn nobody(&self, kind: Attack) -> &'static str {
        let seen = &self.hud.views.visible;
        let any = (self.team()..self.units.len()).any(|i| {
            let u = &self.units[i];
            u.alive()
                && !u.dormant()
                && !u.unseen()
                && (self.phase != Phase::Explore || seen.get(i).copied().unwrap_or(false))
        });
        if !any {
            "No foe in sight to attack."
        } else if kind.bypass() {
            BYPASS
        } else if kind.ranged() {
            "No foe in range."
        } else {
            "Nobody here can be attacked this way."
        }
    }
    pub(super) fn possible(&self, kind: Attack, to: usize) -> bool {
        if self.friend_due() == Some(to) {
            return self.may_hit_friend(kind, to);
        }
        if to < self.team()
            || to >= self.units.len()
            || (self.hero().wild().in_form() && kind.ranged())
            || self.relic_refusal(Plan::Single(kind), Some(to)).is_some()
        {
            return false;
        }
        let target = &self.units[to];
        let f = self.attack_profile(kind, to);
        let allowed = match self.phase {
            Phase::Player => target.engaged,
            Phase::Explore => {
                self.action_free() && self.hud.views.visible.get(to).copied().unwrap_or(false)
            }
            _ => false,
        };
        if !target.alive()
            || target.dormant()
            || target.unseen()
            || self.oath_blocks(to)
            || !allowed
            || self.hero().acted
            || self.sprint
            || self.hero().condition.prone && !kind.ranged()
            || self.rules.extra.is_some_and(|a| {
                a.attack != kind
                    || a.target != to
                        && !self.loose(a)
                        && (a.attack == Attack::Riposte
                            || a.attack.fire().is_some() && self.rules.shots > 1
                            || a.fixed && self.units[a.target].alive())
            })
            || self.rules.grip.is_some_and(|g| {
                if g.clinch {
                    !matches!(kind, Attack::Crush | Attack::Bite | Attack::Feed(_)) || g.foe != to
                } else {
                    g.holder != HERO
                }
            })
            || kind != Attack::Crush && f.attack_pool(kind) == 0
            || (kind.ranged() || self.rules.extra.is_some())
                && self
                    .range_cost(HERO, kind, f.weapon, self.range(to) / METRE)
                    .is_none()
            || f.mods.step > 0 && !self.compelled() && !kind.allowed_in_series(f, self.profile(to))
        {
            return false;
        }
        if self.rules.surprise.is_some_and(|(foe, _)| foe != to) {
            return false;
        }
        if kind == Attack::Riposte && (!self.rules.riposte_ok || self.rules.extra.is_none()) {
            return false;
        }
        self.equipped_for(kind, to, f)
    }
    /// Why no foe is left for a follow-up that is now the action at hand.
    pub(super) fn lost_follow_up(&self, a: Follow) -> String {
        let name = self.hero().name();
        if self.hero().condition.prone && !a.attack.ranged() {
            return format!("{name} is prone.");
        }
        if self
            .rules
            .grip
            .is_some_and(|g| g.clinch || g.holder != HERO)
        {
            return format!("{name} is in a grapple.");
        }
        let bound = a.fixed && !self.loose(a) && self.units[a.target].alive();
        let foes = (self.team()..self.units.len()).filter(|&i| {
            let u = &self.units[i];
            u.alive()
                && u.engaged
                && !u.dormant()
                && !u.unseen()
                && !self.oath_blocks(i)
                && (!bound || i == a.target)
        });
        let near: Vec<_> = foes
            .map(|i| (i, self.attack_profile(a.attack, i)))
            .filter(|&(i, f)| {
                let away = self.range(i) / METRE;
                self.range_cost(HERO, a.attack, f.weapon, away).is_some()
            })
            .collect();
        if near.is_empty() {
            "No foe is within reach.".into()
        } else if near.iter().all(|(_, f)| f.attack_pool(a.attack) == 0) {
            format!("{name} has no attack dice left.")
        } else if near
            .iter()
            .all(|&(i, f)| a.attack.difficulty(f, self.profile(i)) >= 10)
        {
            "The attack would reach difficulty 10.".into()
        } else {
            "The weapon or the target no longer allows this attack.".into()
        }
    }
    pub(super) fn equipped_for(&self, kind: Attack, to: usize, f: Fighter) -> bool {
        let b = &self.campaign.bag;
        let target = &self.units[to];
        if let Some((delivery, _, bypass)) = kind.aimed() {
            return (!bypass || kind.protected(target.f))
                && match delivery {
                    Delivery::Bullet(s) => {
                        kind.legal_fire() && b.can_fire(s) && (!s.off || self.rules.shots > 1)
                    }
                    Delivery::Melee => true,
                    Delivery::Bow => b.bow().is_some() && b.count(Item::Arrow) > 0,
                    Delivery::Throw => matches!(f.weapon, Weapon::Dagger | Weapon::Spear),
                };
        }
        match kind {
            Attack::Suppress => {
                b.bow().is_some()
                    && b.count(Item::Arrow) >= 3
                    && f.archery >= archery_for(Plan::Single(kind))
                    && self.range(to) >= METRE * 10.
            }
            Attack::Impale => {
                b.bow().is_some() && b.count(Item::Arrow) > 0 && target.kind == Kind::Ahzra
            }
            Attack::Stake => b.count(Item::Stake) > 0 && target.kind == Kind::Ahzra,
            Attack::Jet | Attack::Vial | Attack::Grenade | Attack::StakeBolt => false,
            Attack::Water => b.count(Item::Holy) > 0 && target.kind == Kind::Ahzra,
            Attack::Disarm => !target.attack_weapon().natural() && !f.weapon.natural(),
            Attack::Clinch | Attack::Hold => self.rules.grip.is_none(),
            Attack::Crush => self.rules.grip.is_some_and(|g| g.clinch && g.foe == to),
            Attack::Bite => self.bite_ready(to),
            Attack::Feed(n) => {
                self.bite_ready(to) && n > 0 && n <= self.drink_limit(feeding::Source::Opponent(to))
            }
            _ => true,
        }
    }
    pub(super) fn guard_threat(&self, first: bool) -> (usize, Attack) {
        if first && self.phase == Phase::React {
            (self.current(), self.maneuver())
        } else {
            let who = self.target.unwrap_or(HERO);
            (who, Attack::Strike)
        }
    }
    pub(super) fn can_guard(&self, d: Defense, step: u8) -> bool {
        let reacting = self.phase == Phase::React;
        if !reacting && (self.phase != Phase::Player || !self.action_free())
            || self.hero().acted
            || self.ridden(HERO)
            || !matches!(d, Defense::Parry(0) | Defense::Dodge(0) | Defense::Block(0))
            || self
                .rules
                .grip
                .is_some_and(|g| g.clinch || g.holder != HERO)
            || self.hero().condition.prone
            || self.rules.surprise.is_some()
            || self.relic_refusal(Plan::Guard(d), None).is_some()
        {
            return false;
        }
        let (who, incoming) = self.guard_threat(true);
        let mut f = self.defending(who, HERO, d);
        f.mods.step = step.max(self.kept_step());
        f.can_defend(d, incoming, self.profile(who))
    }
    /// Why this defense cannot answer the attack at hand, in the order in
    /// which `can_guard` asks.
    pub(super) fn guard_reason(&self, d: Defense) -> &'static str {
        if self.ridden(HERO) {
            frenzy::RIDDEN
        } else if self.hero().acted {
            "Your action is spent."
        } else if self
            .rules
            .grip
            .is_some_and(|g| g.clinch || g.holder != HERO)
        {
            "Held fast. Break free first."
        } else if self.hero().condition.prone {
            "Stand first."
        } else if self.rules.surprise.is_some() {
            "Too surprised to defend."
        } else {
            let (who, incoming) = self.guard_threat(true);
            let f = self.defending(who, HERO, d);
            match d {
                _ if incoming == Attack::Crush => "Nothing stops this hold.",
                _ if f.defense_pool(d) == 0 => "No dice left for it.",
                Defense::Parry(_) => "Shots and throws cannot be parried.",
                Defense::Block(_) if incoming.fire().is_some() => "Nothing blocks a bullet.",
                Defense::Block(_) => "Block lethal damage with armour or Fortitude.",
                _ => "Not possible now.",
            }
        }
    }
    pub(super) fn wp_roll(&mut self, n: u8, difficulty: u8) -> Roll {
        if n == 0 {
            return Roll::default();
        }
        let wp = std::mem::take(&mut self.rules.willpower);
        Roll::action(
            n,
            difficulty,
            false,
            wp,
            self.hero().f.mods.exploding,
            &mut || self.die(),
        )
    }

    pub(super) fn action_roll(&mut self, who: usize, n: u8, difficulty: u8) -> Roll {
        Roll::action(
            n,
            difficulty,
            false,
            false,
            self.units[who].f.mods.exploding,
            &mut || self.die(),
        )
    }
    pub(super) fn declare(&mut self, h: &Handle, plan: Plan) {
        if !self.ready() || !self.can_plan(plan) {
            self.note = self.plan_reason(plan).into();
            return;
        }
        self.panel = Panel::World;
        self.armed = None;
        let to = self.plan_target().unwrap_or(HERO);
        match plan {
            Plan::Single(a) if self.phase == Phase::Explore => {
                self.act(h, Action::Select(a));
            }
            Plan::Single(a) => {
                if to >= self.team() {
                    self.target = Some(to);
                }
                self.attack(h, a);
            }
            Plan::Guard(d) => self.defend(h, d),
            Plan::Pair(..) | Plan::Hail(_) | Plan::Series(_) | Plan::Ready(_) | Plan::Rise(_) => {
                self.declare_series(h, plan);
            }
            Plan::Will if self.beast_rides() => self.rein(),
            Plan::Pain | Plan::Will => {
                self.campaign.willpower -= 1;
                self.release_spell("Willpower");
                self.rules.spent = true;
                self.rules.pain = plan == Plan::Pain;
                self.rules.willpower = plan == Plan::Will;
                self.message(if plan == Plan::Pain {
                    "Willpower spent. Wound dice penalties suspended this round."
                } else {
                    "Willpower spent. One guaranteed success on the next action this round."
                });
            }
            Plan::Release => {
                self.rules.grip = None;
                self.units[HERO].condition.bite_foe = None;
                self.message("You release the hold.");
            }
            Plan::Escape => {
                self.contest(HERO, self.rules.grip.unwrap().foe);
                self.close_turn();
            }
            Plan::Feint => {
                // With the Ring of Manipulation once a round. The turn goes on.
                let free = self.free_feint(to);
                let f = self.facing(HERO, to);
                let difficulty = f.trial(6);
                let a = self.wp_roll(f.pool_for_in(&GUILE, false, &mut ()), difficulty);
                let d = self.action_roll(to, self.units[to].f.wits + 2, 6);
                let fooled = a.successes > d.successes;
                let foe = &mut self.units[to].condition;
                match (fooled, free) {
                    (true, true) => foe.distract_now(self.round),
                    (true, false) => foe.distract(self.round),
                    _ => {}
                }
                let when = if free { "this round" } else { "next turn" };
                self.opposed(
                    "Diversion",
                    (
                        HERO,
                        &a,
                        difficulty,
                        dice::pool(f, "Charisma + Subterfuge (base 5)".into(), false),
                    ),
                    (to, &d, 6, format!("Wits {} + 2", self.units[to].f.wits)),
                    if fooled { "Distracted" } else { "Resisted" },
                    &if fooled {
                        format!("+2 defense difficulty {when}.")
                    } else {
                        String::new()
                    },
                );
                self.trace(format!("Resist diversion   {}", dice::action(&d, 6)));
                self.trace_message(format!(
                    "Diversion   {}   /   {}",
                    dice::action(&a, difficulty),
                    if fooled {
                        format!("+2 to their defenses {when}.")
                    } else {
                        "No effect.".into()
                    }
                ));
                self.note_manner(relics::styles::Manner::Trick);
                if fooled {
                    self.deed(HERO, wonders::Cue::Ruse, Some(to));
                }
                self.feinted(to, free, fooled);
                if !free {
                    self.close_turn();
                }
            }
            Plan::Prone => {
                self.units[HERO].condition.prone = true;
                let name = self.hero().name();
                self.log(format!("{name} drops prone. Light cover against missiles."));
                self.close_turn();
            }
            Plan::Delay => self.delay(),
            Plan::Aim => self.hold(),
            Plan::Reload(off) => self.begin_reload(off),
            Plan::Run => self.act(h, Action::Sprint),
            Plan::Salve => self.act(h, Action::Heal),
            Plan::Antidote => self.act(h, Action::Item(Item::Remedy)),
            Plan::Torch => self.act(h, Action::Item(Item::Torch)),
            Plan::Hide | Plan::Swap | Plan::Sheathe | Plan::Dual => self.field_action(h, plan),
        }
    }

    pub(super) fn plan_target(&self) -> Option<usize> {
        if self.phase == Phase::React {
            Some(self.current())
        } else if let Some(grip) = self.rules.grip.filter(|p| p.clinch) {
            Some(grip.foe)
        } else {
            self.rules
                .extra
                .filter(|&a| {
                    a.attack == Attack::Riposte && !self.loose(a)
                        || a.attack.fire().is_some() && self.rules.shots > 1
                        || a.fixed && !self.loose(a) && self.units[a.target].alive()
                })
                .map(|a| a.target)
                .or(self.target)
        }
    }
    fn wolf_blocks_weapon(&self, p: Plan) -> bool {
        self.hero().wolf_form()
            && matches!(
                p,
                Plan::Swap | Plan::Dual | Plan::Sheathe | Plan::Reload(_) | Plan::Aim
            )
    }

    pub(super) fn can_plan(&self, p: Plan) -> bool {
        if !self.ready() || self.wolf_blocks_weapon(p) {
            return false;
        }
        if self.beast_rides() {
            return p == Plan::Will && self.beast_asks();
        }
        // An attack asks for each target, see `possible`.
        if !matches!(p, Plan::Single(_)) && self.relic_refusal(p, self.plan_target()).is_some() {
            return false;
        }
        let free = self.action_free();
        let player = self.phase == Phase::Player;
        if self.late_action()
            && matches!(
                p,
                Plan::Delay
                    | Plan::Feint
                    | Plan::Hide
                    | Plan::Hail(_)
                    | Plan::Pair(..)
                    | Plan::Series(_)
                    | Plan::Ready(_)
                    | Plan::Rise(true)
            )
        {
            return false;
        }
        let free_combat = player && free;
        let explore = self.phase == Phase::Explore;
        let to = self.plan_target();
        let b = &self.campaign.bag;
        let able = self
            .rules
            .grip
            .is_none_or(|g| !g.clinch && g.holder == HERO);
        let regular = able && self.rules.surprise.is_none();
        if self.rules.extra.is_some() && !matches!(p, Plan::Single(_) | Plan::Pain | Plan::Will) {
            return false;
        }
        match p {
            Plan::Single(a) => self.can_open(a) || to.is_some_and(|i| self.possible(a, i)),
            Plan::Guard(d) => self.can_guard(d, 0),
            Plan::Pair(..) | Plan::Hail(_) | Plan::Series(_) | Plan::Ready(_) | Plan::Rise(_) => {
                self.checked_series(p).is_ok()
            }
            Plan::Will | Plan::Pain => {
                (player && !self.hero().acted || self.phase == Phase::React)
                    && !self.rules.spent
                    && self.campaign.willpower > 0
                    && (p == Plan::Will || self.hero().f.penalty() > 0)
            }
            Plan::Escape => {
                free_combat
                    && self
                        .profile(HERO)
                        .pool_for(self.hero().f.strength_dice() + self.hero().f.brawl, false)
                        > 0
                    && self
                        .rules
                        .grip
                        .is_some_and(|g| g.clinch || g.holder != HERO)
            }
            Plan::Release => {
                free_combat
                    && self
                        .rules
                        .grip
                        .is_some_and(|g| !g.clinch && g.holder == HERO)
            }
            Plan::Feint => {
                free_combat
                    && regular
                    && self.profile(HERO).pool_for(5, false) > 0
                    && to.is_some_and(|i| {
                        i != HERO && self.units[i].engaged && self.units[i].alive()
                    })
            }
            Plan::Prone => free_combat && regular && !self.hero().condition.prone,
            Plan::Delay => regular && self.usable(Action::Delay),
            Plan::Aim => regular && self.usable(Action::Aim),
            Plan::Reload(off) => {
                regular && free && (player || explore) && self.reload_gun(off).is_some()
            }
            Plan::Run => regular && self.usable(Action::Sprint),
            Plan::Salve => regular && self.usable(Action::Heal),
            Plan::Antidote => {
                regular && self.campaign.infected && self.usable(Action::Item(Item::Remedy))
            }
            Plan::Torch => regular && self.usable(Action::Item(Item::Torch)),
            Plan::Hide => explore && free,
            Plan::Swap => regular && free && b.get(Slot::Ranged).is_some(),
            Plan::Sheathe => regular && free && b.get(Slot::Main).is_some(),
            Plan::Dual => regular && free && b.dagger_fits(),
        }
    }

    /// Why a move is refused. What stops any move comes first. The special
    /// condition of a move is named only when it is really missing.
    pub(super) fn plan_reason(&self, p: Plan) -> &'static str {
        if self.beast_rides() {
            return frenzy::RIDDEN;
        }
        if self.wolf_blocks_weapon(p) {
            return "Leave Wolf Form to use weapons.";
        }
        if matches!(
            p,
            Plan::Pair(..) | Plan::Hail(_) | Plan::Series(_) | Plan::Ready(_) | Plan::Rise(_)
        ) {
            return self
                .checked_series(p)
                .err()
                .unwrap_or("Choose before acting.");
        }
        if !self.in_turn(p) {
            return UNAVAILABLE;
        }
        self.hindered(p)
            .or_else(|| self.relic_refusal(p, self.plan_target()))
            .or_else(|| self.missing(p))
            .unwrap_or(UNAVAILABLE)
    }
    /// Is this the time for the move, and has the hero not acted yet?
    fn in_turn(&self, p: Plan) -> bool {
        let player = self.phase == Phase::Player;
        let react = self.phase == Phase::React;
        match p {
            // Healing and hiding answer this themselves.
            Plan::Hide | Plan::Salve => true,
            _ if !self.ready() => false,
            Plan::Will | Plan::Pain => react || player && !self.hero().acted,
            Plan::Guard(_) => (react || player && self.action_free()) && !self.hero().acted,
            Plan::Single(k) if let Some(a) = self.rules.extra => {
                player && a.attack == k && !self.hero().acted && !self.sprint
            }
            Plan::Single(_)
            | Plan::Reload(_)
            | Plan::Antidote
            | Plan::Torch
            | Plan::Swap
            | Plan::Sheathe
            | Plan::Dual => self.action_free(),
            _ => player && self.action_free(),
        }
    }
    /// Prone, held or without the Willpower that is the price.
    fn hindered(&self, p: Plan) -> Option<&'static str> {
        let stands = match p {
            Plan::Guard(_) | Plan::Aim | Plan::Delay => true,
            Plan::Single(k) => !k.ranged(),
            _ => false,
        };
        let free = !matches!(
            p,
            Plan::Will
                | Plan::Pain
                | Plan::Escape
                | Plan::Release
                | Plan::Hide
                | Plan::Single(Attack::Crush | Attack::Bite | Attack::Feed(_))
        );
        if stands && self.hero().condition.prone {
            Some("Stand first.")
        } else if free
            && self
                .rules
                .grip
                .is_some_and(|g| g.clinch || g.holder != HERO)
        {
            Some("Break free first.")
        } else if matches!(p, Plan::Will | Plan::Pain) && self.campaign.willpower == 0 {
            Some("No Willpower left.")
        } else {
            None
        }
    }
    fn missing(&self, p: Plan) -> Option<&'static str> {
        match p {
            Plan::Single(k) => {
                let to = self.plan_target();
                if to.is_some_and(|to| self.spent_by_walking(k, to)) {
                    return Some("Wounds and movement leave no attack dice.");
                }
                let f = to.map_or_else(|| self.profile(HERO), |to| self.attack_profile(k, to));
                self.lacks(k, to, f)
            }
            Plan::Aim | Plan::Delay if self.unsteady().is_some() => self.unsteady(),
            Plan::Aim => (self.takes_aim() && self.target.is_some_and(|to| self.outran(to)))
                .then_some("The target has moved too far to aim at."),
            Plan::Run => (self.hero().f.wound_level() > 3).then_some("Too badly wounded to run."),
            Plan::Feint => (self.profile(HERO).pool_for(5, false) == 0)
                .then_some("No dice left for a diversion."),
            Plan::Salve if self.campaign.vitae().is_some() => self.blood_reason(vitae::Power::Mend),
            Plan::Salve => self
                .best_heal()
                .map_or(Some("None left in this pack."), |i| self.item_reason(i)),
            Plan::Reload(off) => self
                .reload_gun(off)
                .is_none()
                .then_some("Check the magazine and spare rounds."),
            Plan::Escape | Plan::Release => self
                .rules
                .grip
                .is_none()
                .then_some("This requires a grapple."),
            Plan::Will | Plan::Pain if self.rules.spent => {
                Some("Only one Willpower point each round.")
            }
            Plan::Pain => {
                (self.hero().f.penalty() == 0).then_some("Ignore pain needs wounds that cost dice.")
            }
            Plan::Guard(d @ Defense::Block(_)) => {
                let (who, incoming) = self.guard_threat(true);
                let f = self.defending(who, HERO, d);
                (f.defense_pool(d) > 0
                    && incoming.fire().is_none()
                    && incoming != Attack::Crush
                    && !f.can_defend(d, incoming, self.profile(who)))
                .then_some("Block lethal damage with armour or Fortitude.")
            }
            Plan::Hide => (self.phase != Phase::Explore)
                .then_some("Hide between fights to attempt an ambush."),
            Plan::Dual => (!self.campaign.bag.dagger_fits()).then_some(
                "Requires a broadsword, blessed sword or Ainkurn, a spare dagger and no shield.",
            ),
            _ => None,
        }
    }
    /// The special condition of this attack that is missing. Without a target
    /// only the hero's own gear can be judged.
    pub(super) fn lacks(&self, k: Attack, to: Option<usize>, f: Fighter) -> Option<&'static str> {
        let b = &self.campaign.bag;
        let away = |i| self.range_cost(HERO, k, f.weapon, self.range(i) / METRE);
        let far = to.is_some_and(|i| away(i).is_none());
        let unfit = to.is_none_or(|i| !self.equipped_for(k, i, f));
        if self.hero().wolf_form() && (k.ranged() || k == Attack::Disarm) {
            return Some("Leave Wolf Form to use weapons.");
        }
        if k.bypass() && to.is_some_and(|i| !k.protected(self.units[i].f)) {
            return Some(BYPASS);
        }
        if let Some(s) = k.fire() {
            let loaded = k.legal_fire() && b.can_fire(s) && (!s.off || self.rules.shots > 1);
            return (!loaded || far).then_some("Check rounds, firing mode and range.");
        }
        match k {
            Attack::Throw | Attack::Called(Delivery::Throw, ..) => {
                (!matches!(f.weapon, Weapon::Dagger | Weapon::Spear))
                    .then_some("Equip a spear or dagger before throwing.")
            }
            Attack::Shot | Attack::Called(Delivery::Bow, ..) => {
                (b.bow().is_none() || b.count(Item::Arrow) == 0 || far)
                    .then_some("Equip a bow and carry arrows within shooting range.")
            }
            Attack::Suppress => {
                unfit.then_some("Needs Archery 3, 3 arrows and a target at least 10 m away.")
            }
            Attack::Water => unfit.then_some("Only works on Ahzra, with holy water in the pack."),
            Attack::Stake => unfit.then_some("Only works on Ahzra, with a stake in the pack."),
            Attack::Impale => {
                unfit.then_some("Only works on Ahzra, with a bow equipped and an arrow.")
            }
            Attack::Disarm => (f.weapon.natural()
                || to.is_some_and(|i| self.units[i].attack_weapon().natural()))
            .then_some("Both of you need a weapon in hand."),
            Attack::Crush => self
                .rules
                .grip
                .is_none()
                .then_some("This requires a grapple."),
            _ => None,
        }
    }
    /// Conditions for a test against one foe. The others crowd in.
    pub(super) fn facing(&self, who: usize, foe: usize) -> Fighter {
        let mut f = self.profile(who);
        if who == HERO {
            f.outnumbered = self.outnumbered(Some(foe));
        }
        f
    }

    pub(super) fn contest(&mut self, victim: usize, other: usize) -> bool {
        let [(attack, ad, source), (defense, dd, ds)] = [victim, other].map(|who| {
            let f = self.facing(who, victim.max(other));
            let n = f.pool_for_in(&wrestling(f), false, &mut ());
            let d = f.trial(6);
            let r = if who == HERO {
                self.wp_roll(n, d)
            } else {
                self.action_roll(who, n, d)
            }
            .with_potence(f.automatic_strength());
            self.trace(format!(
                "{}   Strength + Brawl{}   {}",
                self.units[who].name(),
                if f.potence > 0 { " + Potence" } else { "" },
                dice::action(&r, d)
            ));
            let mut source = format!("Strength {} + Brawl {}", f.strength, f.brawl);
            if f.potence > 0 && !f.mods.active_potence {
                source.push_str(&format!(" +{} Potence", f.potence));
            }
            (r, d, dice::pool(f, source, false))
        });
        let freed = attack.successes > defense.successes;
        self.opposed(
            "Break free",
            (victim, &attack, ad, source),
            (other, &defense, dd, ds),
            if freed { "Escaped" } else { "Held" },
            "",
        );
        if freed {
            if other == HERO {
                self.units[HERO].condition.bite_foe = None;
            }
            self.rules.grip = None;
        }
        self.trace_message(format!(
            "{} {}",
            self.units[victim].name(),
            if freed {
                "breaks free."
            } else {
                "remains held."
            }
        ));
        freed
    }
}
