//! The explosion script runner: command timing, `SETDAMAGE` pulses and the `CREATE` placement.
//!
//! [`ScriptRun::update`] gives the commands due at a game time, in file order; the combat system carries them out on
//! the world (`system::Combat::explosion_update`). The `.nex` commands come from `vtm_formats::ent::explosions`.

use vtm_formats::ent::explosions::{Command, MaybeRandom, Op};

/// The area damage stored by `SETDAMAGE`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageSpec {
    pub min: f32,
    pub max: f32,
    pub pulse_ms: i32,
    pub damage_type: i32,
    pub radius: f32,
}

/// What an update asks the system to do, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Due {
    /// A command whose time has come (file order).
    Command(Command),
    /// A pulse of the stored area damage.
    Pulse(DamageSpec),
    /// The last command has run: the explosion is removed.
    Remove,
}

/// The running script of one explosion.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptRun {
    pub created_ms: u64,
    commands: Vec<Command>,
    ran: Vec<bool>,
    /// The stored area damage.
    pub damage: Option<DamageSpec>,
    /// The due time of the next pulse: a pulse happens in an update whose game time is above it.
    pulse_due_ms: Option<i64>,
    pub removed: bool,
}

impl ScriptRun {
    pub fn new(commands: Vec<Command>, created_ms: u64) -> ScriptRun {
        let n = commands.len();
        ScriptRun {
            created_ms,
            commands,
            ran: vec![false; n],
            damage: None,
            pulse_due_ms: None,
            removed: false,
        }
    }

    /// The commands due at game time `now`: first a pulse when one is due, then every command not yet run
    /// whose time is at most the time elapsed since the creation, in file order; [`Due::Remove`] in the update in
    /// which the last command ran. A script without commands is removed at once.
    ///
    /// Pulses: a `SETDAMAGE` with a non-zero pulse P, run in an update at game time T, sets the due
    /// time to T; one without a pulse (or with 0) ends any repetition. A pulse happens in an update whose game time is
    /// above the due time, at most one per update, and moves the due time on by P (T + P, T + 2P, …); it needs a
    /// non-zero max.
    pub fn update(&mut self, now: u64) -> Vec<Due> {
        let mut out = Vec::new();
        if self.removed {
            return out;
        }
        let elapsed = now.saturating_sub(self.created_ms);
        if let (Some(spec), Some(due)) = (self.damage, self.pulse_due_ms)
            && now as i64 > due
        {
            if spec.max != 0.0 {
                out.push(Due::Pulse(spec));
            }
            self.pulse_due_ms = Some(due + i64::from(spec.pulse_ms));
        }
        for (i, c) in self.commands.iter().enumerate() {
            if self.ran[i] || i64::from(c.time) > elapsed as i64 {
                continue;
            }
            self.ran[i] = true;
            if let Op::SetDamage {
                min,
                max,
                pulse,
                damage_type,
                radius,
            } = c.op
            {
                let spec = DamageSpec {
                    min: min as f32,
                    max: max as f32,
                    pulse_ms: pulse,
                    damage_type,
                    radius,
                };
                self.damage = Some(spec);
                self.pulse_due_ms = (pulse != 0).then_some(now as i64);
            }
            out.push(Due::Command(c.clone()));
        }
        if self.ran.iter().all(|&r| r) {
            self.removed = true;
            out.push(Due::Remove);
        }
        out
    }
}

/// The copies of one `CREATE`: for each of `repeat` copies (0 means 1), a chance draw when the chance is not 1
/// (skipped when u > chance), then one draw per random offset component (x, y, z) and one for a random distance; the
/// offset is normalised, turned into the explosion's axes (rows right, forward, up), scaled by the distance and added
/// to the explosion's position. Returns the positions of the copies made.
pub fn create_positions(
    repeat: i32,
    chance: f32,
    distance: MaybeRandom,
    offset: [MaybeRandom; 3],
    position: [f32; 3],
    rows: [[f32; 3]; 3],
    mut draw: impl FnMut() -> f64,
) -> Vec<[f32; 3]> {
    let copies = if repeat == 0 { 1 } else { repeat.max(0) };
    let mut out = Vec::new();
    for _ in 0..copies {
        if chance != 1.0 {
            let u = draw();
            if u > f64::from(chance) {
                continue;
            }
        }
        let mut o = [0.0f32; 3];
        for k in 0..3 {
            o[k] = if offset[k].random {
                (f64::from(offset[k].value) * (1.0 - 2.0 * draw())) as f32
            } else {
                offset[k].value
            };
        }
        let dist = if distance.random {
            (f64::from(distance.value) * draw()) as f32
        } else {
            distance.value
        };
        let len = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
        let n = if len > 0.0 {
            [o[0] / len, o[1] / len, o[2] / len]
        } else {
            [0.0; 3]
        };
        let mut p = position;
        for k in 0..3 {
            p[k] += (n[0] * rows[0][k] + n[1] * rows[1][k] + n[2] * rows[2][k]) * dist;
        }
        out.push(p);
    }
    out
}

/// The time of the last command of a script (its lifetime, §11.2).
pub fn last_time(commands: &[Command]) -> i32 {
    commands.iter().map(|c| c.time).max().unwrap_or(0)
}
