//! The person at the keyboard, at three levels. One routine plays all of them
//! and the levels differ only in [`Traits`].
//!
//! [`Mind`] reads the screen and picks one [`Input`] without touching the game.
//! [`send`] then enters it through the same functions as the real controls.
use super::*;
use Focus::*;
use tactics::Plan;
use vitae::Power;

mod drill;
mod gear;
mod guard;
mod heed;
mod odds;
mod powers;
mod tests;
mod turn;

/// Which foe draws the eye.
#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Nearest,
    Hurt,
    /// The whole party works on one foe.
    Shared,
}

/// The habits of one level. Plain numbers are chances out of 100.
struct Traits {
    /// Ends a turn with the action still unspent.
    lapse: u8,
    /// Misses the better choice and takes the obvious one.
    slip: u8,
    focus: Focus,
    /// Gives the whole action to a defence when attacked: unhurt, then hurt.
    guard: [u8; 2],
    /// Splits the action into a defence and an attack instead.
    split: u8,
    /// Defends with an action that has no other use.
    spare: u8,
    /// Heals from this wound level on.
    mend: u8,
    /// Uses a power that fits the moment.
    power: u8,
    /// How many of a hero's favourite powers come to mind.
    known: usize,
    /// Blood kept back for healing.
    reserve: u8,
    /// Spends Willpower to break a spell or a hold, or to ignore pain.
    will: u8,
    /// Spends a spare point of Willpower on a blow.
    effort: u8,
    /// Throws holy water at Ahzra.
    water: u8,
    /// Uses the second half of a split action.
    follow: u8,
    /// Compares attacks and defences by the dice the game shows.
    weighs: bool,
    /// Plays by the rule of a boss once it was told.
    heeds: u8,
}

const NEW: Traits = Traits {
    lapse: 12,
    slip: 30,
    focus: Nearest,
    guard: [12, 25],
    split: 0,
    spare: 10,
    mend: 5,
    power: 8,
    known: 1,
    reserve: 0,
    will: 25,
    effort: 10,
    water: 10,
    follow: 60,
    weighs: false,
    heeds: 35,
};
const AVERAGE: Traits = Traits {
    lapse: 3,
    slip: 15,
    focus: Hurt,
    guard: [20, 50],
    split: 40,
    spare: 75,
    mend: 3,
    power: 50,
    known: 2,
    reserve: 2,
    will: 70,
    effort: 50,
    water: 60,
    follow: 92,
    weighs: false,
    heeds: 80,
};
const EXPERT: Traits = Traits {
    lapse: 0,
    slip: 3,
    focus: Shared,
    // Unused: an expert weighs these by the dice.
    guard: [0, 0],
    split: 0,
    spare: 100,
    mend: 2,
    power: 95,
    known: usize::MAX,
    reserve: 3,
    will: 100,
    effort: 100,
    water: 100,
    follow: 100,
    weighs: true,
    heeds: 100,
};

/// The turn that notes belong to: round, place in the order, hero, and whether
/// it is a Celerity action or a follow-up.
type Moment = (u32, usize, Option<Person>, bool, bool);

/// What this player remembers during one fight, with a random stream that
/// never touches the combat dice.
pub(super) struct Habits {
    pub skill: Skill,
    seed: u64,
    moment: Moment,
    /// This turn's target.
    mark: Option<usize>,
    /// The foe the party struck last.
    shared: Option<usize>,
    /// Walks and powers already tried this turn.
    walks: u8,
    tried: Vec<Power>,
    entered: u32,
    last: Option<Input>,
    /// Where each foe was last seen, by unit.
    seen: Vec<(usize, Pos)>,
    /// The last round with a foe on the screen.
    sighted: u32,
    /// Knows the rules of old finds and plain weapons, see [gear].
    pub finds: bool,
    /// Wearer and friend of every rescue with the Pilgrim's cord.
    freed: Vec<[Option<Person>; 2]>,
    pub inputs: u32,
    /// Inputs that changed nothing. Each one means a misread rule.
    pub rescues: Vec<String>,
}

impl Habits {
    pub fn new(seed: u64, skill: Skill) -> Self {
        Self {
            skill,
            seed: (seed ^ 0x504c_4159).max(1),
            moment: Default::default(),
            mark: None,
            shared: None,
            walks: 0,
            tried: vec![],
            entered: 0,
            last: None,
            seen: vec![],
            sighted: 0,
            finds: false,
            freed: vec![],
            inputs: 0,
            rescues: vec![],
        }
    }

    /// Look at the screen. True on the first look of a turn.
    fn look(&mut self, g: &Gate) -> bool {
        for (i, u) in g.units.iter().enumerate().skip(g.team()) {
            if g.hud.views.visible[i] && u.alive() {
                self.seen.retain(|s| s.0 != i);
                self.seen.push((i, u.at));
                if u.engaged {
                    self.sighted = g.round;
                }
            }
        }
        // Everybody lost sight of them and this spot is empty: search around it,
        // wider every round.
        if g.round > self.sighted + 2 {
            let far = 1.5 * METRE * (g.round - self.sighted) as f32;
            for (i, at) in &mut self.seen {
                let u = &g.units[*i];
                let hidden = u.dormant() || u.unseen() || distance(*at, u.at) > far;
                if !hidden && distance(*at, g.hero().at) <= METRE {
                    *at = u.at;
                }
            }
        }
        let now = moment(g);
        if self.moment == now {
            return false;
        }
        self.moment = now;
        self.mark = None;
        self.walks = 0;
        self.entered = 0;
        self.tried.clear();
        true
    }
}

fn moment(g: &Gate) -> Moment {
    (
        g.round,
        g.turn,
        g.hero().person,
        g.late_action(),
        g.rules.extra.is_some(),
    )
}

/// One input from a real player.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    /// Let a motion or a reload finish.
    Wait,
    /// Take the blow and keep the action.
    Swing,
    End,
    Attack(usize, Attack),
    /// Walk to a foe.
    Close(usize),
    Walk(Pos),
    /// Walk up to a friend in trouble.
    Beside(usize, Pos),
    Declare(Option<usize>, Plan),
    Blood(Option<usize>, Power),
    Act(Action),
}

/// A question the player decides by temperament. The answer stays the same
/// for the whole turn, however often it is asked.
#[derive(Clone, Copy)]
enum Ask {
    Lapse,
    Slip,
    Guard,
    Split,
    Spare,
    Power,
    Will,
    Follow,
    Other,
    Effort,
    Water,
    Heed,
    Find,
}

/// What one player sees and thinks right now. It never changes the game.
struct Mind<'a> {
    g: &'a Gate,
    h: &'a Handle,
    me: &'a Habits,
    t: &'static Traits,
    paths: std::cell::OnceCell<nav::Tree>,
}

impl<'a> Mind<'a> {
    fn new(g: &'a Gate, h: &'a Handle, me: &'a Habits) -> Self {
        let t = match me.skill {
            Skill::New => &NEW,
            Skill::Average => &AVERAGE,
            Skill::Expert => &EXPERT,
        };
        Self {
            g,
            h,
            me,
            t,
            paths: Default::default(),
        }
    }

    fn choose(&self) -> Input {
        match self.g.phase {
            Phase::React => self.answer(),
            _ => self.turn(),
        }
    }

    fn chance(&self, ask: Ask, percent: u8) -> bool {
        let (round, turn, who, late, extra) = self.me.moment;
        let mut x = self.me.seed;
        for part in [
            u64::from(round),
            turn as u64,
            who.map_or(9, |p| p as u64),
            u64::from(late) * 2 + u64::from(extra),
            ask as u64,
        ] {
            x = (x ^ part).wrapping_add(0x9e37_79b9_7f4a_7c15);
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            x ^= x >> 31;
        }
        x % 100 < u64::from(percent)
    }
}

/// Everything an input can change. Two equal shots mean it did nothing.
fn shot(g: &Gate) -> impl PartialEq + use<> {
    let state = (&g.rules, &g.campaign.bag, &g.campaign.journey.vitae);
    let units: Vec<_> = g
        .units
        .iter()
        .map(|u| (&u.condition, u.at, u.acted, u.f.wounds))
        .collect();
    (
        (g.phase, g.round, g.turn, g.order.clone()),
        (g.timer, g.walk.is_some(), g.pending.is_some(), g.target),
        (
            g.remaining.to_bits(),
            g.campaign.willpower,
            g.waking.1.len(),
        ),
        serde_json::to_string(&(state, units)).unwrap(),
    )
}

fn send(g: &mut Gate, h: &Handle, me: &mut Habits, input: Input) {
    let aim = match input {
        Input::Attack(i, _) | Input::Close(i) => Some(i),
        Input::Declare(i, _) | Input::Blood(i, _) => i,
        _ => None,
    };
    if aim.is_some() {
        g.target = aim;
        me.mark = aim;
    }
    match input {
        Input::Wait => g.advance(h, 10_000),
        Input::Swing => g.enemy_swing(h),
        Input::End => g.end_turn(),
        Input::Attack(i, k) => {
            g.attack(h, k);
            me.shared = Some(i);
        }
        Input::Close(i) => {
            g.walk_to(h, HERO, g.units[i].at, Goal::Enemy(i));
        }
        Input::Walk(at) => {
            g.walk_to(h, HERO, at, Goal::Ground);
        }
        Input::Beside(i, at) => {
            me.freed.push([g.hero().person, g.units[i].person]);
            g.walk_to(h, HERO, at, Goal::Ground);
        }
        Input::Declare(_, p) => g.declare(h, p),
        Input::Blood(_, p) => {
            me.tried.push(p);
            // The card may turn out greyed for the new target.
            if g.usable(Action::Blood(p)) {
                g.blood_power(h, p);
            }
        }
        Input::Act(a) => g.act(h, a),
    }
    me.walks += u8::from(g.walk.is_some());
}

/// Make exactly one input in [`Phase::Player`] or [`Phase::React`], after a
/// [`redraw`]. Each call changes the state, so that the fight always moves on.
pub(super) fn decide(g: &mut Gate, h: &Handle, habits: &mut Habits) {
    // The Beast only leaves one question open: a point of Willpower or none.
    if g.beast_rides() {
        habits.look(g);
        let mind = Mind::new(g, h, habits);
        if g.beast_asks() && mind.chance(Ask::Will, mind.t.will) {
            g.act(h, Action::Plan(Plan::Will));
        } else {
            g.give_in(h);
        }
        return;
    }
    if habits.look(g) {
        let phase = g.phase;
        g.advance(h, 16);
        if g.phase != phase || moment(g) != habits.moment {
            return;
        }
    }
    habits.inputs += 1;
    habits.entered += 1;
    // Nobody needs this many clicks for one turn.
    let input = if habits.entered > 30 {
        habits.rescues.push("Endless turn".into());
        give_up(g)
    } else {
        Mind::new(g, h, habits).choose()
    };
    habits.last = Some(input);
    let before = shot(g);
    send(g, h, habits, input);
    if shot(g) != before {
        return;
    }
    habits
        .rescues
        .push(format!("{input:?} / {} / {}", g.hero().name(), g.note));
    let k = g.primary();
    if g.phase == Phase::Player
        && let Some(i) = (g.team()..g.units.len())
            .find(|&i| g.possible(k, i) && (k == Attack::Crush || g.can_hit(h, HERO, i, k)))
    {
        send(g, h, habits, Input::Attack(i, k));
    }
    if shot(g) == before {
        let last = give_up(g);
        send(g, h, habits, last);
    }
}

fn give_up(g: &Gate) -> Input {
    if g.phase == Phase::React {
        Input::Swing
    } else {
        Input::End
    }
}
