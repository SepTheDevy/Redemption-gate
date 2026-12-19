//! The player's world input: a click on the running game view (no cursor pane, follow camera) becomes an order of the
//! controlled character.
//!
//! * the bindings: the left button is the primary button, the middle button the primary button with SHIFT
//!   held, the right button the use button; the keys held at the press give the click's flags (SHIFT 1, CTRL 2, ALT 4,
//!   SPACE 8; the middle button adds 1) ([`Keys`], [`click_flags`]);
//! * the primary press on a target by its interaction ([`Interaction`], `hud` §13.1 point 3 table): an attack in
//!   mode 2 with flag 1, else mode 1, with the click's flags, a consumed weapon on the
//!   cursor wielded as a temporary weapon; a pick-up only with nothing on the cursor (`items` rev 9
//!   §3.4); a use order (`ActorActionActivate`, reach 75); an unstake order;
//! * the primary press without a target on the ground pick: an attack at the point
//!   (ALT with a ranged weapon or a consumed weapon on the cursor), a drop order with an item on the cursor,
//!   else a walk order on a walkable surface (`movement` §3.6; SPACE turns
//!   only; CTRL stops the party first);
//! * the right press: a scroll on the cursor casts its discipline, another item goes back into the inventory, else
//!   the current discipline is cast; the dismissable effect icon; the developer
//!   placement;
//! * the refusals (a search ended by a blocking thing, a frenzied … dominated player character), [`Order::Refused`];
//! * the repeats of the held left button on a 200 ms lattice of game time ([`WalkRepeat`], `movement` §3.6,
//!   `held_repeat.tsv`);
//! * the drop at once and the walk to drop ([`drop_at_once`], [`drop_runs`], `floor_drop.tsv`);
//! * the cursor image of the game view.

use vtm_platform::input::Dik;

/// Thing id (the script guid).
pub type Id = i32;

/// The interaction a target offers the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    /// A live actor or player with `THING_AF_TALKTO`, or an actor with `THING_AF_PICKUP`.
    UseTalk,
    /// Another live actor or player without `THING_AF_NEUTRAL`, not on the viewer's side.
    Attack,
    /// A live friend with `THING_AF_STAKED`.
    Unstake,
    /// An item, weapon or armour.
    PickUp,
    /// A prop.
    UseProp,
    /// A container that is not broken and can be attacked.
    AttackContainer,
    /// Any other container that is not broken.
    UseContainer,
    /// No interaction: the thing qualifies only through a discipline.
    None,
}

impl Interaction {
    /// The highlight colour (R, G, B) of the interaction.
    pub fn colour(self) -> [u8; 3] {
        match self {
            Interaction::UseTalk => [0, 0, 80],
            Interaction::Attack | Interaction::AttackContainer => [96, 0, 0],
            Interaction::PickUp => [0, 80, 80],
            Interaction::UseProp | Interaction::UseContainer => [80, 80, 0],
            Interaction::Unstake | Interaction::None => [16, 64, 64],
        }
    }

    /// Whether a click on the thing starts an attack.
    pub fn attacks(self) -> bool {
        matches!(self, Interaction::Attack | Interaction::AttackContainer)
    }
}

/// The kind of a target for the cursor image: its kind and flags, not its interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorTarget {
    /// An actor or player with `THING_AF_TALKTO`.
    Talk,
    /// Otherwise an actor or player with `THING_AF_PICKUP`.
    ActorPickup,
    /// Otherwise an actor or player on the viewer's side.
    Friend,
    /// Any other actor or player (dead and neutral ones included).
    Actor,
    /// An item, weapon or armour.
    Item,
    /// A prop, a container, any other thing.
    Other,
}

/// The cursor image chosen in a UI update of the game view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorChoice {
    /// `cursorNegative` while the negative flash runs.
    Negative,
    /// The icon of the item carried on the cursor.
    Carried,
    /// A shipped cursor image.
    Image(&'static str),
    /// The image of the previous frame stays.
    Unchanged,
}

pub const CURSOR_DEFAULT: &str = "cursorDefault.tga";
pub const CURSOR_TALK: &str = "cursorTalk.tga";
pub const CURSOR_PICKUP: &str = "cursorPickup.tga";
pub const CURSOR_ATTACK: &str = "cursorAttack.tga";

/// §13.7: the flash first, then the carried item, then this frame's target (`None`: no target, or no search made).
pub fn cursor_image(flash: bool, carried: bool, target: Option<CursorTarget>) -> CursorChoice {
    if flash {
        return CursorChoice::Negative;
    }
    if carried {
        return CursorChoice::Carried;
    }
    match target {
        None | Some(CursorTarget::Other) => CursorChoice::Image(CURSOR_DEFAULT),
        Some(CursorTarget::Talk) => CursorChoice::Image(CURSOR_TALK),
        Some(CursorTarget::ActorPickup | CursorTarget::Item) => CursorChoice::Image(CURSOR_PICKUP),
        Some(CursorTarget::Friend) => CursorChoice::Unchanged,
        Some(CursorTarget::Actor) => CursorChoice::Image(CURSOR_ATTACK),
    }
}

/// The ground pick of a click: the point P on the nearest level surface S the cursor line meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// P.
    pub point: [f64; 3],
    /// S's plane normal.
    pub normal: [f64; 3],
    /// S's group has flag 0x1000 (`nil` §6.5.1).
    pub walkable: bool,
}

/// The length of the ground pick: in effect unlimited, larger than any level (§5.6; the hull clipping of §5.1 bounds
/// the segment in every sector tested).
pub const GROUND_PICK_LENGTH: f64 = 1.0e7;

/// What the controlled character holds on the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Nothing,
    /// An item.
    Item(Id),
    /// A weapon item whose current mode has bit 0x20 (consumed): wielded as a temporary weapon by an attack click.
    Throwable(Id),
    /// A scroll (item type 11) and whether the character may use it.
    Scroll(Id, bool),
}

impl Held {
    pub fn item(self) -> Option<Id> {
        match self {
            Held::Nothing => None,
            Held::Item(i) | Held::Throwable(i) | Held::Scroll(i, _) => Some(i),
        }
    }
}

/// The mouse buttons of the game view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The primary button.
    Left,
    /// The primary press with SHIFT held.
    Middle,
    /// The use button.
    Right,
}

/// The keys held at a press (left or right key of each pair, §13.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub space: bool,
}

impl Keys {
    /// The keys held now (`down` tells whether a key is held).
    pub fn held(down: impl Fn(Dik) -> bool) -> Keys {
        Keys {
            shift: down(Dik::LSHIFT) || down(Dik::RSHIFT),
            ctrl: down(Dik::LCONTROL) || down(Dik::RCONTROL),
            alt: down(Dik::LMENU) || down(Dik::RMENU),
            space: down(Dik::SPACE),
        }
    }
}

/// The click flags.
pub const FLAG_SHIFT: i32 = 1;
pub const FLAG_CTRL: i32 = 2;
pub const FLAG_ALT: i32 = 4;
pub const FLAG_SPACE: i32 = 8;

/// The flags of a press: SHIFT 1, CTRL 2, ALT 4, SPACE 8; the middle button adds 1.
pub fn click_flags(button: Button, k: &Keys) -> i32 {
    let mut f = 0;
    if k.shift || button == Button::Middle {
        f |= FLAG_SHIFT;
    }
    if k.ctrl {
        f |= FLAG_CTRL;
    }
    if k.alt {
        f |= FLAG_ALT;
    }
    if k.space {
        f |= FLAG_SPACE;
    }
    f
}

/// The attack mode of a click (the 0-based mode index of `ActorActionAttack`): mode 2 with flag 1, else mode 1.
pub fn attack_mode(flags: i32) -> i32 {
    i32::from(flags & FLAG_SHIFT != 0)
}

/// The current discipline of the character for the use button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentDiscipline {
    None,
    /// A discipline with flag 0x02 (TARGET AREA).
    TargetArea,
    Other,
}

/// The state of a press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub button: Button,
    pub keys: Keys,
    /// The target of the UI update of the previous frame and its interaction.
    pub target: Option<(Id, Interaction)>,
    /// That target search was ended by a thing with `THING_FLAG_BLOCKSELECT` that does not qualify.
    pub blocked: bool,
    /// The ground pick (`None`: nothing picked).
    pub ground: Option<Ground>,
    pub held: Held,
    /// The controlled character is the player character and its brain is frenzied, mesmerised, dazed or afraid,
    /// dominated or a pet's.
    pub barred: bool,
    /// The current mode of the wielded weapon is ranged (bit 0x1).
    pub ranged: bool,
    /// The cursor is over the icon of a dismissable effect (flag 0x200) of the viewer: its id.
    pub effect_icon: Option<i32>,
    /// Developer keys enabled (`-devmode`).
    pub devmode: bool,
    pub discipline: CurrentDiscipline,
}

/// Where a cast is aimed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CastAim {
    Thing(Id),
    Point([f64; 3]),
    None,
}

/// Where an attack is aimed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AttackAim {
    Thing(Id),
    Point([f64; 3]),
}

/// The order of a press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Nothing happens (no flash).
    Nothing,
    /// The press is refused: the negative cursor flashes.
    Refused,
    /// A walk order to the point: `run` (flag 1) or the 300-unit rule; `party_stop` (CTRL).
    Walk {
        point: [f64; 3],
        run: bool,
        party_stop: bool,
    },
    /// SPACE on walkable ground: the character only turns to face the point.
    Turn([f64; 3]),
    /// A drop order of the carried item at the point: at once with SPACE, else a walk to drop
    /// (`run`: flag 1).
    Drop {
        item: Id,
        point: [f64; 3],
        at_once: bool,
        run: bool,
    },
    /// A pick-up order; `at_once` with SPACE.
    PickUp { item: Id, at_once: bool },
    /// A use order (`ActorActionActivate`, reach 75); `at_once` with SPACE.
    Use { target: Id, at_once: bool },
    /// An unstake order.
    Unstake(Id),
    /// An attack order with the click's flags; `temporary`: the carried consumed weapon wielded for it.
    Attack {
        aim: AttackAim,
        mode: i32,
        flags: i32,
        temporary: Option<Id>,
    },
    /// A cast: the scroll's discipline (`scroll`), else the current discipline.
    Cast {
        aim: CastAim,
        scroll: Option<Id>,
        flags: i32,
    },
    /// The carried item goes back into the inventory; when it does not fit, `else_cast` (the current discipline on
    /// a target, with the click's flags, `hud` §13.6), else refused.
    PutBack {
        item: Id,
        else_cast: Option<(Id, i32)>,
    },
    /// The dismissable effect under the cursor ends.
    Dismiss(i32),
    /// Developer placement: the walk ends and the character is put at the point, or only turned to it.
    DevPlace { point: [f64; 3], turn_only: bool },
}

impl Order {
    /// Whether an accepted order shows the walk-target marker: a click's walk order
    /// and a walk to drop.
    pub fn marker(&self) -> bool {
        matches!(
            self,
            Order::Walk { .. } | Order::Drop { at_once: false, .. }
        )
    }
}

/// The order of a press.
pub fn order(c: &Click) -> Order {
    if c.blocked {
        return Order::Refused;
    }
    match c.button {
        Button::Left | Button::Middle => primary(c),
        Button::Right => use_press(c),
    }
}

/// A primary press (left, or middle with flag 1 added).
fn primary(c: &Click) -> Order {
    if c.barred {
        return Order::Refused;
    }
    let flags = click_flags(c.button, &c.keys);
    let mode = attack_mode(flags);
    let temporary = match c.held {
        Held::Throwable(i) => Some(i),
        _ => None,
    };
    if let Some((t, i)) = c.target {
        return match i {
            Interaction::Attack | Interaction::AttackContainer => Order::Attack {
                aim: AttackAim::Thing(t),
                mode,
                flags,
                temporary,
            },
            Interaction::PickUp => match c.held {
                Held::Nothing => Order::PickUp {
                    item: t,
                    at_once: c.keys.space,
                },
                _ => Order::Refused,
            },
            Interaction::UseTalk | Interaction::UseProp | Interaction::UseContainer => Order::Use {
                target: t,
                at_once: c.keys.space,
            },
            Interaction::Unstake => Order::Unstake(t),
            Interaction::None => Order::Refused,
        };
    }
    let Some(g) = c.ground else {
        return Order::Refused;
    };
    if c.keys.alt && temporary.is_some() {
        return Order::Attack {
            aim: AttackAim::Point(g.point),
            mode,
            flags,
            temporary,
        };
    }
    if let Some(item) = c.held.item() {
        return Order::Drop {
            item,
            point: g.point,
            at_once: c.keys.space,
            run: flags & FLAG_SHIFT != 0,
        };
    }
    if c.keys.alt && c.ranged {
        return Order::Attack {
            aim: AttackAim::Point(g.point),
            mode,
            flags,
            temporary: None,
        };
    }
    if !g.walkable {
        return Order::Refused;
    }
    if c.keys.space {
        return Order::Turn(g.point);
    }
    Order::Walk {
        point: g.point,
        run: flags & FLAG_SHIFT != 0,
        party_stop: c.keys.ctrl,
    }
}

/// A right press (the use button).
fn use_press(c: &Click) -> Order {
    let flags = click_flags(c.button, &c.keys);
    if let Some((t, _)) = c.target {
        if c.barred {
            return Order::Refused;
        }
        return match c.held {
            Held::Scroll(i, true) => Order::Cast {
                aim: CastAim::Thing(t),
                scroll: Some(i),
                flags,
            },
            Held::Scroll(_, false) => Order::Refused,
            Held::Item(i) | Held::Throwable(i) => Order::PutBack {
                item: i,
                else_cast: Some((t, flags)),
            },
            Held::Nothing => Order::Cast {
                aim: CastAim::Thing(t),
                scroll: None,
                flags,
            },
        };
    }
    if let Some(e) = c.effect_icon {
        return Order::Dismiss(e);
    }
    if c.devmode && c.keys.alt {
        return c.ground.map_or(Order::Nothing, |g| Order::DevPlace {
            point: g.point,
            turn_only: c.keys.space,
        });
    }
    if c.barred {
        return Order::Refused;
    }
    // A cast at the picked point needs a point: with nothing picked it is refused.
    let at_point = |scroll| {
        c.ground.map_or(Order::Refused, |g| Order::Cast {
            aim: CastAim::Point(g.point),
            scroll,
            flags,
        })
    };
    match c.held {
        Held::Scroll(i, true) => at_point(Some(i)),
        Held::Scroll(i, false) | Held::Item(i) | Held::Throwable(i) => Order::PutBack {
            item: i,
            else_cast: None,
        },
        Held::Nothing => match c.discipline {
            CurrentDiscipline::TargetArea => at_point(None),
            CurrentDiscipline::Other => Order::Cast {
                aim: CastAim::None,
                scroll: None,
                flags,
            },
            CurrentDiscipline::None => Order::Nothing,
        },
    }
}

/// The held-button attack: the left button held repeats in mode 1, else the middle
/// button held in mode 2; flag 8 when SPACE is held, else none (never 2). `None` when neither button is held.
pub fn held_attack(left: bool, middle: bool, space: bool) -> Option<(i32, i32)> {
    let flags = if space { FLAG_SPACE } else { 0 };
    if left {
        Some((0, flags))
    } else if middle {
        Some((1, flags))
    } else {
        None
    }
}

// ---- the held left button

/// The lattice step of the walk repeats (ms of game time) and the distance beyond which a repeat walks.
pub const REPEAT_MS: u64 = 200;
pub const REPEAT_DISTANCE: f64 = 50.0;
/// The 300-unit rule of `movement` §3.1.
pub const WALK_DISTANCE: f64 = 300.0;

/// What the repeat check of a frame sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepeatInputs {
    /// The controlled character is frenzied, mesmerised, dazed or afraid, dominated or a pet.
    pub barred: bool,
    pub left_held: bool,
    /// The left button was pressed in this frame.
    pub fresh_press: bool,
    pub pane_holds_cursor: bool,
    /// The ground pick under the cursor (`None`: nothing picked).
    pub ground: Option<Ground>,
    /// The 3-D distance from the character's position to the picked point.
    pub distance: f64,
    pub shift: bool,
}

/// The outcome of a frame for the repeats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RepeatStep {
    /// No repeats run, or the check is not due.
    Idle,
    /// The check is due but waits (the character is barred).
    Waits,
    /// A check without a repeat, with its reason.
    NoRepeat(NoRepeat),
    /// A check that repeats the walk order: the point and whether it runs.
    Repeat { point: [f64; 3], run: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoRepeat {
    NotHeld,
    Pressed,
    Pane,
    NothingPicked,
    NotWalkable,
    Near,
}

/// The repeats of a click's walk order: checks on a 200 ms lattice of game time from the order's frame; the
/// first in the first frame whose game time is more than 200 ms after the order's, each next one more than 200 ms
/// after its own frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalkRepeat {
    /// The game time after which the next check is due; `None` while no click walk runs.
    after_ms: Option<u64>,
}

impl WalkRepeat {
    /// A click's walk order was accepted in the frame of game time `now_ms`.
    pub fn start(&mut self, now_ms: u64) {
        self.after_ms = Some(now_ms + REPEAT_MS);
    }

    /// The walk ended (arrival, `Stop`, another action or order): no further check.
    pub fn stop(&mut self) {
        self.after_ms = None;
    }

    pub fn active(&self) -> bool {
        self.after_ms.is_some()
    }

    /// The game time after which the next check is due.
    pub fn due_after(&self) -> Option<u64> {
        self.after_ms
    }

    /// The check of a frame of game time `now_ms`.
    pub fn step(&mut self, now_ms: u64, i: &RepeatInputs) -> RepeatStep {
        let Some(after) = self.after_ms else {
            return RepeatStep::Idle;
        };
        if now_ms <= after {
            return RepeatStep::Idle;
        }
        if i.barred {
            return RepeatStep::Waits;
        }
        self.after_ms = Some(now_ms + REPEAT_MS);
        let reason = if !i.left_held {
            NoRepeat::NotHeld
        } else if i.fresh_press {
            NoRepeat::Pressed
        } else if i.pane_holds_cursor {
            NoRepeat::Pane
        } else {
            match i.ground {
                None => NoRepeat::NothingPicked,
                Some(g) if !g.walkable => NoRepeat::NotWalkable,
                Some(_) if i.distance <= REPEAT_DISTANCE => NoRepeat::Near,
                Some(g) => {
                    return RepeatStep::Repeat {
                        point: g.point,
                        run: i.shift || i.distance >= WALK_DISTANCE,
                    };
                }
            }
        };
        RepeatStep::NoRepeat(reason)
    }
}

// ---- the drop on the floor

/// The reach of a drop (3-D distance).
pub const DROP_REACH: f64 = 50.0;
/// The interval of the walk to drop's distance tests (ms of game time).
pub const DROP_TEST_MS: u64 = 500;

/// Why a drop at once is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropRefusal {
    /// No walkable polygon below the point Q.
    NoFloor,
}

/// The drop at once (SPACE): at P when it lies within 50 units (3-D) of the character's position, else at the point Q
/// 50 units from the position towards P when `floor_below(Q)` (a walkable polygon below Q). Q itself is the drop point.
pub fn drop_at_once(
    pos: [f64; 3],
    p: [f64; 3],
    floor_below: impl FnOnce([f64; 3]) -> bool,
) -> Result<[f64; 3], DropRefusal> {
    let d = dist(pos, p);
    if d <= DROP_REACH {
        return Ok(p);
    }
    let q: [f64; 3] = std::array::from_fn(|k| pos[k] + DROP_REACH * (p[k] - pos[k]) / d);
    if floor_below(q) {
        Ok(q)
    } else {
        Err(DropRefusal::NoFloor)
    }
}

/// The pace of a walk to drop: run with SHIFT or the middle button, else run when P is at least 300 units away (3-D).
pub fn drop_runs(run: bool, distance: f64) -> bool {
    run || distance >= WALK_DISTANCE
}

/// The 3-D distance of two points.
pub fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
