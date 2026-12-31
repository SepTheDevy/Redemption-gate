//! One command given while the figure is still busy waits here for a moment.
//!
//! Without it a click during a step or a swing was simply lost. The rule is a
//! small table: what kind of command it is, and what the figure is doing.
use super::super::canvas::{Box2, Canvas, INK, IVORY, MINT};
use super::super::turns::Maneuver;
use super::super::*;
use super::hotbar::Edit;

/// Real time a command waits. Long enough for a swing, short enough that the
/// player still remembers it.
pub(in crate::gate) const PATIENCE: u32 = 800;
/// Why nothing is done after the action, where there is little room.
pub(in crate::gate) const SPENT: &str = "No action left";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Order {
    Act(Action),
    Climb(Pos),
}

/// The moment a command was meant for. When it is over, so is the command.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    exploring: bool,
    round: u32,
    turn: usize,
    steps: u32,
    who: Option<Person>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Kept {
    order: Order,
    left: u32,
    /// The frame that brought the press does not count against it.
    fresh: bool,
    foe: Option<i32>,
    moment: Moment,
}

#[derive(Default)]
pub(in crate::gate) struct Queue(Option<Kept>);

impl Queue {
    pub(in crate::gate) fn holds(&self, a: Action) -> bool {
        self.0.is_some_and(|k| k.order == Order::Act(a))
    }
    pub(in crate::gate) fn waiting(&self) -> bool {
        self.0.is_some()
    }
}

/// What a command asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// Windows, choices and looks. They never wait.
    Free,
    /// Spends the action of the turn.
    Deed,
    /// Sends the figure somewhere.
    Walk,
    /// Small things that leave a walk as it was.
    Aside,
    End,
}

/// What keeps the figure busy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    /// Walking outside a fight.
    Roaming,
    /// Own turn, nothing spent yet.
    Moving,
    /// A power or another small act still plays, and nobody walks.
    Casting,
    /// Walking up to a foe to strike.
    Closing,
    /// The own blow is on its way.
    Striking,
    /// The action of this turn is gone.
    Spent,
    /// The blow has landed and another one may follow.
    Landed,
    /// Loading a weapon, which takes the action.
    Loading,
    /// An enemy strikes and a defence may be chosen.
    Warned,
    /// The Beast has taken the turn.
    Ridden,
    /// Somebody else acts.
    Others,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// Carry on as if nothing were in the way.
    Go,
    /// Stand still first, then do it.
    Halt,
    /// Stand still, do it, and walk on.
    Pause,
    Keep,
    Refuse,
}

/// The whole rule. Everything else in this file only carries it out.
fn verdict(class: Class, busy: Busy) -> Verdict {
    use Busy::*;
    use Class::*;
    match (class, busy) {
        (Free, _) | (End, Roaming | Ridden) => Verdict::Go,
        // A new destination replaces the old one at once.
        (Walk, Roaming | Moving | Closing) => Verdict::Go,
        (Deed, Roaming) => Verdict::Halt,
        (Aside, Roaming) => Verdict::Pause,
        (Deed | Aside | End, Moving) | (Deed | Walk | Aside | End, Casting | Landed) => {
            Verdict::Keep
        }
        // A second press during the own attack was meant for that attack.
        (Deed, Closing | Striking) => Verdict::Refuse,
        (Walk, Striking) => Verdict::Refuse,
        (Aside | End, Closing | Striking) => Verdict::Keep,
        (Deed | Walk, Spent) => Verdict::Refuse,
        (Aside | End, Spent) => Verdict::Keep,
        (Deed | Aside, Warned) => Verdict::Keep,
        // Taking the hit is an answer too.
        (End, Warned) => Verdict::Keep,
        (Walk, Warned) => Verdict::Refuse,
        (Aside | End, Loading) => Verdict::Keep,
        (_, Loading | Ridden | Others) => Verdict::Refuse,
    }
}

/// A slot arms an attack while its key strikes at once. Both show the same mark.
fn on_slot(slot: Action, order: Order) -> bool {
    let Order::Act(a) = order else {
        return false;
    };
    let attack = |a| match a {
        Action::Attack(k) | Action::Select(k) | Action::Against(_, k) => Some(k),
        Action::Plan(Plan::Single(k)) => Some(k),
        _ => None,
    };
    a == slot || attack(a).is_some() && attack(a) == attack(slot)
}

impl Gate {
    fn order_moment(&self) -> Moment {
        Moment {
            exploring: self.phase == Phase::Explore,
            round: self.round,
            turn: self.turn,
            steps: self.rules.steps,
            who: self.hero().person,
        }
    }

    /// None when the figure can act or nothing is left to play.
    fn busy(&self) -> Option<Busy> {
        if self.startup || self.cinematic() || self.reload.is_some() || self.phase == Phase::Defeat
        {
            return None;
        }
        if self.beast_rides() {
            return Some(Busy::Ridden);
        }
        if self.ready() {
            return None;
        }
        let own = self.walk.as_ref().filter(|w| w.who == HERO);
        Some(match self.phase {
            Phase::Explore if own.is_some() && !self.rules.stepping => Busy::Roaming,
            Phase::Explore if own.is_none() && self.rules.stepping && self.hero().acted => {
                Busy::Spent
            }
            Phase::Explore if own.is_none() => Busy::Casting,
            Phase::Explore => Busy::Moving,
            Phase::Player if self.rules.loading.is_some() => Busy::Loading,
            Phase::Player if own.is_some_and(|w| matches!(w.goal, Goal::Strike(..))) => {
                Busy::Closing
            }
            Phase::Player if self.rules.opening.is_some() => Busy::Striking,
            Phase::Player if self.hero().acted => Busy::Spent,
            Phase::Player if own.is_none() => Busy::Casting,
            Phase::Player => Busy::Moving,
            // The figure can be told what comes next as soon as the blow has landed.
            Phase::Resolve if self.pending.is_none() && self.current() == HERO => {
                if self.hero().acted && self.rules.extra.is_none() {
                    Busy::Spent
                } else {
                    Busy::Landed
                }
            }
            Phase::Resolve if self.pending.as_ref().map_or(self.current(), |p| p.who) == HERO => {
                Busy::Striking
            }
            Phase::React => Busy::Warned,
            _ => Busy::Others,
        })
    }

    /// The same for one kind of command. Running and mist still walk on when
    /// the action is gone.
    fn busy_for(&self, class: Class) -> Option<Busy> {
        let on_foot = class == Class::Walk && self.phase == Phase::Player && self.movable();
        match self.busy() {
            Some(Busy::Spent) if on_foot && self.walk.is_some() => Some(Busy::Moving),
            Some(Busy::Spent) if on_foot => Some(Busy::Casting),
            busy => busy,
        }
    }

    /// True when a click on this foe means an attack and not a mere choice.
    pub(in crate::gate) fn attack_click(&self, i: usize) -> bool {
        i >= self.team()
            && self
                .units
                .get(i)
                .is_some_and(|u| u.alive() && u.engaged && !u.unseen())
            && self.phase == Phase::Player
            && !self.hero().acted
            && (self.armed.is_some() || self.rules.extra.is_some())
    }

    fn class(&self, cmd: Action) -> Class {
        use Action as A;
        match cmd {
            A::Attack(_)
            | A::QuickAttack
            | A::Select(_)
            | A::Against(..)
            | A::WaitFor(_)
            | A::Aim
            | A::Delay
            | A::Sprint
            | A::Defend(_)
            | A::Heal => Class::Deed,
            // The answer to the Beast does not wait for it.
            A::Plan(Plan::Will) if self.beast_rides() => Class::Free,
            A::Plan(p) => match p {
                Plan::Torch | Plan::Hide | Plan::Will | Plan::Pain | Plan::Release => Class::Aside,
                _ => Class::Deed,
            },
            A::Item(i) | A::Ordinary(i) => self.item_class(i),
            A::Slot(s) => self
                .campaign
                .bag
                .get(s)
                .map_or(Class::Free, |i| self.item_class(i)),
            A::Target(i) if self.attack_click(i) => Class::Deed,
            A::Move(_) | A::Approach(_) | A::Site(_) | A::Route => Class::Walk,
            A::Blood(p) if p.reach() == vitae::Reach::Foe => Class::Free,
            A::Cast(..) | A::Blood(_) | A::Interact | A::Supplies | A::Guide | A::ToggleTurns => {
                Class::Aside
            }
            // Without turns there is nothing to wait for.
            A::End if self.phase == Phase::Explore && !self.rules.stepping => Class::Free,
            A::End => Class::End,
            // A habit chosen in front of a blow is the answer to it as well.
            A::Habit(_) if self.phase == Phase::React => Class::Deed,
            _ => Class::Free,
        }
    }

    fn item_class(&self, i: Item) -> Class {
        if i.is_stone() || i.is_scroll() {
            Class::Free
        } else if i == Item::Torch {
            Class::Aside
        } else {
            Class::Deed
        }
    }

    /// True when a step or a swing still plays and the table above has a word
    /// on this command. Then "not now" is no reason to refuse it.
    pub(in crate::gate) fn may_wait(&self, cmd: Action) -> bool {
        let cmd = match cmd {
            Action::Bar(Edit::Press(n)) => match self.bar_picture().get(n) {
                Some(&tile) if tile != bar::Tile::Gap => self.face(tile).3,
                _ => return false,
            },
            _ => cmd,
        };
        self.busy().is_some_and(|b| b != Busy::Ridden) && self.class(cmd) != Class::Free
    }

    /// While the Beast has the turn it takes no order of this kind.
    pub(in crate::gate) fn beast_bars(&self, cmd: Action) -> bool {
        use Action as A;
        if !self.beast_rides() {
            return false;
        }
        match cmd {
            A::End => false,
            A::Plan(Plan::Will) => !self.beast_asks(),
            A::Drink(_)
            | A::WoundBite
            | A::ConfirmAttack
            | A::Focus(_)
            | A::Lead(_)
            | A::Blood(_)
            | A::Give(..)
            | A::GiveCopy(..)
            | A::Copy(..)
            | A::DropCopy(..)
            | A::Drop(_)
            | A::Compose(_) => true,
            A::Target(i) if i < self.team() => true,
            _ => self.class(cmd) != Class::Free,
        }
    }

    /// True when the Beast is the end of this command.
    pub(in crate::gate) fn beast_refuses(&mut self, cmd: Action) -> bool {
        if self.beast_rides() && cmd == Action::End {
            // Without a question it is already on its way.
            if self.beast_asks() {
                self.let_it_rage();
            }
            return true;
        }
        let barred = self.beast_bars(cmd);
        if barred {
            self.note = frenzy::RIDDEN.into();
            self.hear_no();
        }
        barred
    }

    /// Takes a command that cannot be carried out in this frame. False means
    /// the caller should go on with it as usual.
    pub(in crate::gate) fn hold_back(&mut self, h: &Handle, cmd: Action) -> bool {
        let class = self.class(cmd);
        let Some(busy) = self.busy_for(class) else {
            // Anything newer than the kept command takes its place.
            if class != Class::Free {
                self.queue.0 = None;
            }
            return false;
        };
        // Other windows stop the clock, so nothing in them can wait for it.
        let paused = !matches!(
            self.panel,
            Panel::World | Panel::Maneuvers(_) | Panel::Context(..)
        );
        match verdict(class, busy) {
            Verdict::Go => {
                if class != Class::Free {
                    self.queue.0 = None;
                }
                false
            }
            Verdict::Halt => self.halt_for(h, cmd),
            Verdict::Pause => self.pause_for(h, cmd),
            Verdict::Keep if paused => false,
            Verdict::Keep => {
                self.keep(Order::Act(cmd));
                true
            }
            Verdict::Refuse => {
                self.note = self.busy_note(busy);
                self.hear_no();
                true
            }
        }
    }

    /// What the table says before anything is done: now, later or why not.
    pub(in crate::gate) fn prospect(&self, cmd: Action) -> Result<bool, String> {
        let class = self.class(cmd);
        let Some(busy) = self.busy_for(class) else {
            return Ok(false);
        };
        match verdict(class, busy) {
            Verdict::Go | Verdict::Halt | Verdict::Pause => Ok(false),
            Verdict::Keep => Ok(true),
            Verdict::Refuse => Err(self.busy_note(busy)),
        }
    }

    /// The same table for a climb, which has no command of its own.
    pub(in crate::gate) fn hold_climb(&mut self, h: &Handle, to: Pos) {
        let Some(busy) = self.busy() else {
            self.queue.0 = None;
            self.climb(h, to);
            return;
        };
        match busy {
            Busy::Roaming => {
                if !self.stop_player(h) && self.ready() {
                    self.climb(h, to);
                }
            }
            Busy::Moving | Busy::Casting => self.keep(Order::Climb(to)),
            _ => self.note = self.busy_note(busy),
        }
    }

    fn keep(&mut self, order: Order) {
        self.panel = Panel::World;
        let mut order = order;
        if let Order::Act(Action::Target(i)) = order {
            // The prepared attack or the held key may be gone by then.
            if self.rules.extra.is_none() {
                let k = self.armed.unwrap_or_else(|| self.primary());
                order = Order::Act(Action::Against(i, k));
            }
            self.target = Some(i);
        }
        if let Order::Act(Action::Against(i, _)) = order {
            self.target = Some(i);
        }
        let foe = match order {
            Order::Act(Action::WaitFor(i) | Action::Cast(_, i)) => Some(i),
            Order::Act(
                a @ (Action::Target(_)
                | Action::Against(..)
                | Action::Attack(_)
                | Action::QuickAttack
                | Action::Plan(_)),
            ) if self.phase == Phase::Player && self.needs_foe(a) => self.target,
            _ => None,
        };
        self.queue.0 = Some(Kept {
            order,
            left: PATIENCE,
            fresh: true,
            foe: foe.and_then(|i| self.units.get(i)).map(|u| u.id),
            moment: self.order_moment(),
        });
        self.note = format!("{} is next.", self.order_name(order));
    }

    /// A torch or a defence outlives the foe that was chosen when it was given.
    fn needs_foe(&self, a: Action) -> bool {
        match a {
            Action::Plan(p) => matches!(
                p,
                Plan::Single(_)
                    | Plan::Pair(..)
                    | Plan::Hail(_)
                    | Plan::Series(_)
                    | Plan::Feint
                    | Plan::Aim
            ),
            _ => true,
        }
    }

    /// Asks a question as if the walk were over, without touching the walk.
    fn as_if_still<T>(&mut self, ask: impl FnOnce(&Self) -> T) -> T {
        let walk = self.walk.take();
        let answer = ask(self);
        self.walk = walk;
        answer
    }

    /// Outside a fight the walk only gives way to a command that will work.
    fn halt_reason(&mut self, cmd: Action) -> Option<String> {
        self.as_if_still(|g| match cmd {
            Action::Item(i) | Action::Ordinary(i) => g.item_reason(i).map(Into::into),
            Action::Slot(s) => g
                .campaign
                .bag
                .get(s)
                .and_then(|i| g.item_reason(i))
                .map(Into::into),
            Action::Blood(p) => g.power_reason(p).map(Into::into),
            // The answer of the pointer has been asked before the press.
            Action::Against(..) | Action::Cast(..) => None,
            Action::Interact if g.nearby().is_none() => Some(g.nothing_near().into()),
            Action::ToggleTurns if !g.world_runs() => Some("Close this window first.".into()),
            Action::QuickAttack | Action::WaitFor(_) => Some(g.reason(cmd)),
            _ if g.usable(cmd) => None,
            _ => Some(g.reason(cmd)),
        })
    }

    fn halt_for(&mut self, h: &Handle, cmd: Action) -> bool {
        self.queue.0 = None;
        if let Some(why) = self.halt_reason(cmd) {
            self.note = why;
            return true;
        }
        // Standing still can be what gives the group away.
        if self.stop_player(h) || !self.ready() {
            return true;
        }
        self.act(h, cmd);
        true
    }

    fn pause_for(&mut self, h: &Handle, cmd: Action) -> bool {
        let old = self
            .walk
            .as_ref()
            .and_then(|w| Some((*w.route.back()?, w.goal)));
        self.halt_for(h, cmd);
        let onward = !matches!(
            cmd,
            Action::Interact | Action::Supplies | Action::Guide | Action::ToggleTurns
        );
        if let Some((to, goal)) = old
            && onward
            && self.walk.is_none()
            && self.ready()
            && self.phase == Phase::Explore
            && self.world_runs()
            && !self.cinematic()
        {
            self.walk_to(h, HERO, to, goal);
        }
        true
    }

    /// Runs once in every frame of the open world, after everything moved.
    pub(in crate::gate) fn settle_queue(&mut self, h: &Handle, dt: u32) {
        self.watch_queue();
        let Some(mut kept) = self.queue.0 else {
            return;
        };
        if self.busy().is_none() {
            self.queue.0 = None;
            if let Some(id) = kept.foe
                && !matches!(kept.order, Order::Act(Action::WaitFor(_)))
            {
                self.target = self.units.iter().position(|u| u.id == id);
            }
            match kept.order {
                Order::Act(a) => self.act(h, a),
                Order::Climb(to) => self.climb(h, to),
            }
            return;
        }
        // The own blow is not the fault of the player and no reason to forget.
        // The end of the turn is meant after the longest walk too.
        let ends = kept.order == Order::Act(Action::End);
        if !std::mem::take(&mut kept.fresh) && self.phase != Phase::Resolve && !ends {
            kept.left = kept.left.saturating_sub(dt);
        }
        self.queue.0 = Some(kept);
        if kept.left == 0 {
            self.drop_order("It had to wait too long.");
        }
    }

    /// Forgets the command when the world no longer fits it.
    pub(in crate::gate) fn watch_queue(&mut self) {
        let Some(kept) = self.queue.0 else {
            return;
        };
        let gone = kept.foe.is_some_and(|id| {
            !self
                .units
                .iter()
                .any(|u| u.id == id && u.alive() && !u.unseen())
        });
        if self.phase == Phase::Defeat || self.startup {
            self.queue.0 = None;
        } else if self.order_moment() != kept.moment {
            if kept.order == Order::Act(Action::End) {
                // It ended by itself, which is all the player wanted.
                self.queue.0 = None;
            }
            self.drop_order("The turn has changed.");
        } else if gone {
            self.drop_order("The target is gone.");
        } else if self.cinematic() || !self.world_runs() {
            self.drop_order("Another window is open.");
        }
    }

    fn drop_order(&mut self, why: &str) {
        if let Some(kept) = self.queue.0.take() {
            self.note = format!("{} dropped. {why}", self.order_name(kept.order));
        }
    }

    /// Esc and the right button take the kept command back.
    pub(in crate::gate) fn cancel_order(&mut self) -> bool {
        let Some(kept) = self.queue.0.take() else {
            return false;
        };
        self.note = format!("{} cancelled.", self.order_name(kept.order));
        true
    }

    fn order_name(&self, order: Order) -> String {
        let Order::Act(a) = order else {
            return "Climb".into();
        };
        match a {
            Action::Attack(k) | Action::Select(k) | Action::Against(_, k) => k.label().into(),
            Action::Item(i) | Action::Ordinary(i) => i.name().into(),
            Action::Slot(s) => self.campaign.bag.get(s).map_or("Item", |i| i.name()).into(),
            Action::Plan(Plan::Single(k)) => k.label().into(),
            Action::QuickAttack | Action::Target(_) => "Attack".into(),
            Action::Blood(p) | Action::Cast(p, _) => p.label().into(),
            Action::Defend(_) | Action::Plan(Plan::Guard(_)) | Action::Habit(_) => "Defense".into(),
            Action::Move(_) | Action::Site(_) | Action::Route | Action::Guide => "Move".into(),
            Action::Supplies | Action::Interact => "Use".into(),
            Action::Heal => "Healing".into(),
            Action::Aim => "Aim".into(),
            Action::Sprint => "Run".into(),
            Action::Delay | Action::WaitFor(_) => "Delay".into(),
            Action::End => "End turn".into(),
            Action::ToggleTurns => "Turn mode".into(),
            _ => "Move".into(),
        }
    }

    fn busy_note(&self, busy: Busy) -> String {
        match busy {
            Busy::Closing => "Already moving in. Right-click to stop.".into(),
            Busy::Striking => "Already attacking.".into(),
            Busy::Loading => "Reloading.".into(),
            Busy::Warned => "Choose a defense first.".into(),
            Busy::Ridden => frenzy::RIDDEN.into(),
            Busy::Spent => self.spent_note(),
            Busy::Others if self.phase == Phase::Ally => "Ally turn.".into(),
            _ => "Enemy turn.".into(),
        }
    }

    /// Whose moment it is, while the own figure cannot be told anything.
    pub(in crate::gate) fn moment_note(&self) -> Option<String> {
        let busy = match self.phase {
            Phase::React => Busy::Warned,
            _ if self.others_act() => Busy::Others,
            _ if self.beast_rides() => Busy::Ridden,
            Phase::Resolve => Busy::Striking,
            _ => return None,
        };
        Some(self.busy_note(busy))
    }

    pub(in crate::gate) fn spent_note(&self) -> String {
        format!(
            "Your action is spent. End your turn with {}.",
            self.keys.hint(Bind::End)
        )
    }

    /// After the last thing that could be done now. The other moves of a
    /// combined turn wait until everybody has acted.
    pub(in crate::gate) fn turn_over(&self) -> String {
        let end = format!("End your turn with {}.", self.keys.hint(Bind::End));
        match self.rules.queue.len() {
            n if n == 0 || !self.new_screen() => format!("Action spent. {end}"),
            1 => format!("Your next move comes when everyone has acted. {end}"),
            _ => format!("Your next moves come when everyone has acted. {end}"),
        }
    }

    /// The same cause where there is little room: in a menu or on a plate.
    pub(in crate::gate) fn brief(&self, why: &str) -> String {
        if why == self.spent_note() {
            SPENT.into()
        } else {
            why.into()
        }
    }

    /// Why a command does nothing at this moment.
    pub(in crate::gate) fn reason(&self, cmd: Action) -> String {
        use Action as A;
        if self.beast_bars(cmd) {
            return frenzy::RIDDEN.into();
        }
        let fight = self.phase != Phase::Explore;
        match cmd {
            A::Defend(d) if self.phase == Phase::React => return self.guard_reason(d).into(),
            A::Plan(p) => return self.plan_reason(p).into(),
            A::Item(i) | A::Ordinary(i) => {
                return self.item_reason(i).unwrap_or("Not possible now.").into();
            }
            A::Blood(p) => return self.power_reason(p).unwrap_or("Not possible now.").into(),
            A::Heal if self.campaign.vitae().is_some() => {
                return self.reason(A::Blood(vitae::Power::Mend));
            }
            A::ToggleTurns | A::Supplies | A::Interact | A::Site(_) | A::Route if fight => {
                return "Not during a fight.".into();
            }
            A::Aim | A::Delay | A::WaitFor(_) | A::Sprint | A::Defend(_) | A::QuickAttack
                if !fight =>
            {
                return "Only in a fight.".into();
            }
            A::End if !fight => return "There is no turn to end.".into(),
            A::Attack(k) | A::Select(k) if !fight => {
                return self.hands_lack(k).unwrap_or_else(|| self.nobody(k)).into();
            }
            _ => {}
        }
        match self.phase {
            Phase::Enemy | Phase::Resolve => return "Enemy turn.".into(),
            Phase::Ally => return "Ally turn.".into(),
            Phase::React => return "Choose a defense first.".into(),
            _ if self.hero().acted => return self.spent_note(),
            _ if self.rules.extra.is_some() => {
                return "Use this move or end the turn.".into();
            }
            _ => {}
        }
        match cmd {
            // The rules name these causes themselves.
            A::Aim if self.hero().wolf_form() || self.unsteady().is_some() => {
                self.plan_reason(Plan::Aim)
            }
            A::Delay | A::WaitFor(_) if self.unsteady().is_some() => self.plan_reason(Plan::Delay),
            A::Attack(_) | A::Select(_) | A::QuickAttack | A::Target(_)
                if self.target.is_none() =>
            {
                "Choose a foe first."
            }
            A::Attack(k) | A::Select(k) | A::Against(_, k) => self.plan_reason(Plan::Single(k)),
            A::Aim => "Needs a foe, a loaded ranged weapon and no movement this turn.",
            A::Delay | A::WaitFor(_) => "Delay before moving, while others still have to act.",
            A::Sprint if self.sprint => "Already running. Choose a destination.",
            A::Sprint => "Needs a free action and no serious wounds.",
            A::Defend(_) => "This defense is not possible now.",
            A::Move(_) | A::Guide if self.rules.grip.is_some() => "Break free first.",
            A::Move(_) | A::Guide => "No movement left.",
            A::Heal => match self.best_heal() {
                Some(i) => self.item_reason(i).unwrap_or("Needs a free action."),
                None => "Out of elixirs.",
            },
            _ => "Not possible now.",
        }
        .into()
    }

    /// Tells the player why a click did nothing.
    pub(in crate::gate) fn explain(&mut self, cmd: Action) {
        use Action as A;
        if self.phase == Phase::Defeat || self.startup || self.cinematic() {
            return;
        }
        if matches!(
            cmd,
            A::Attack(_)
                | A::Select(_)
                | A::QuickAttack
                | A::Aim
                | A::Delay
                | A::Sprint
                | A::Defend(_)
                | A::End
                | A::Heal
                | A::Guide
                | A::Supplies
                | A::Interact
                | A::Route
                | A::Move(_)
        ) {
            self.note = self.reason(cmd);
            self.hear_no();
        }
    }

    /// How much of its time is left for a kept command, 0 to 1. None when it is
    /// not this one.
    pub(in crate::gate) fn kept(&self, a: Action) -> Option<f32> {
        let kept = self.queue.0.filter(|k| on_slot(a, k.order))?;
        Some(kept.left as f32 / PATIENCE as f32)
    }

    /// The kept command stays visible: a ring and a clock line on its slot.
    pub(in crate::gate) fn kept_slot(&self, c: &mut Canvas, a: Action, r: Box2) {
        let Some(share) = self.kept(a) else {
            return;
        };
        let [x, y, w, h] = r;
        c.border([x - 1, y - 1, w + 2, h + 2], MINT);
        c.border(r, INK);
        c.border([x + 1, y + 1, w - 2, h - 2], MINT);
        let line = ((w - 6) as f32 * share) as i32;
        c.rect([x + 3, y + 3, w - 6, 3], INK);
        c.rect([x + 3, y + 3, line, 2], IVORY);
    }

    /// The place or foe of the kept command, drawn on the floor.
    pub(in crate::gate) fn kept_place(&self) -> Option<Pos> {
        let kept = self.queue.0?;
        match kept.order {
            Order::Climb(p) | Order::Act(Action::Move(p)) => Some(p),
            Order::Act(Action::Site(i)) => self.sites.get(i).map(|s| s.at),
            _ => {
                let id = kept.foe?;
                self.units.iter().find(|u| u.id == id).map(|u| u.at)
            }
        }
    }
}

#[cfg(test)]
mod tests;
