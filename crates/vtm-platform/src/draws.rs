//! The attributed draw record: per tick, context, subject and rule
//! family, how many values the run took from the shared C-library generator. A debug output only: nothing of it
//! reaches the run directory or changes what the engine does.
//!
//! The generator's owner calls [`note`] for every value it gives out. The tick spans are opened by
//! [`begin_tick`] (the start of each tick point); the context of a value comes from the innermost [`context`] scope
//! (a tick point's context wins over every inner one, §6.7 "the first that applies"), its family from the innermost
//! [`family`] scope. A value taken outside every family scope is counted under [`UNTAGGED`], which no record of the
//! original holds, so a comparison shows it.
//!
//! The record is written only after [`start`]; until then every call is a no-op apart from a flag test.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// The family of a value taken outside every family scope (no rule of the specs).
pub const UNTAGGED: &str = "(untagged)";

/// The context of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// Taken while the tick point's scenario steps run (subject `-`).
    TickPoint,
    /// Taken in the whole update of a thing; subject: the updated thing.
    Update,
    /// Taken in the update of a particle emitter; subject: its owner (or last owner).
    Particles,
    /// Every other value of the span (subject `-`).
    Frame,
}

impl Context {
    /// The record's word for the context.
    pub fn word(self) -> &'static str {
        match self {
            Context::TickPoint => "tick point",
            Context::Update => "update",
            Context::Particles => "particles",
            Context::Frame => "frame",
        }
    }
}

/// The subject of an emitter that never had an owner.
pub const NO_OWNER: &str = "emitter without owner";
/// The subject of a thing the dump never names.
pub const NO_KEY: &str = "(no key)";

struct Row {
    context: Context,
    subject: Cow<'static, str>,
    family: Cow<'static, str>,
    draws: u64,
    first: u64,
}

struct Recorder {
    out: BufWriter<File>,
    /// Values taken since the record started (the next value's position).
    position: u64,
    /// The tick whose span is open.
    tick: u64,
    span_first: u64,
    span_draws: u64,
    rows: Vec<Row>,
    context: Context,
    subject: Cow<'static, str>,
    family: Option<Cow<'static, str>>,
}

impl Recorder {
    fn flush_span(&mut self) -> io::Result<()> {
        if self.span_draws > 0 {
            let t = self.tick;
            writeln!(
                self.out,
                "F\t{t}\t{t}\t-\t-\t-\t{}\t{}",
                self.span_draws, self.span_first
            )?;
            for r in &self.rows {
                writeln!(
                    self.out,
                    "D\t{t}\t{t}\t{}\t{}\t{}\t{}\t{}",
                    r.context.word(),
                    r.subject,
                    r.family,
                    r.draws,
                    r.first
                )?;
            }
        }
        self.rows.clear();
        self.span_draws = 0;
        self.span_first = self.position;
        Ok(())
    }

    fn note(&mut self) {
        // The span's first position is set when the span opens (`flush_span`, `start`).
        let pos = self.position;
        self.span_draws += 1;
        self.position = pos + 1;
        let fam: &str = self.family.as_deref().unwrap_or(UNTAGGED);
        let found = self.rows.iter().rposition(|r| {
            r.context == self.context && r.family == fam && r.subject == self.subject
        });
        match found {
            Some(i) => self.rows[i].draws += 1,
            None => self.rows.push(Row {
                context: self.context,
                subject: self.subject.clone(),
                family: self.family.clone().unwrap_or(Cow::Borrowed(UNTAGGED)),
                draws: 1,
                first: pos,
            }),
        }
    }
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static REC: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

/// Whether a record is being written.
pub fn active() -> bool {
    ON.with(Cell::get)
}

/// Starts writing the record to `path` (the header line; tick 0 open, context `frame`).
pub fn start(path: &Path) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(
        out,
        "kind\tframe\tt\tcontext\tsubject\tfamily\tdraws\tfirst"
    )?;
    REC.with(|r| {
        *r.borrow_mut() = Some(Recorder {
            out,
            position: 0,
            tick: 0,
            span_first: 0,
            span_draws: 0,
            rows: Vec::new(),
            context: Context::Frame,
            subject: Cow::Borrowed("-"),
            family: None,
        });
    });
    ON.with(|o| o.set(true));
    Ok(())
}

/// Ends the record: the open span is written and the file closed.
pub fn finish() -> io::Result<()> {
    ON.with(|o| o.set(false));
    let rec = REC.with(|r| r.borrow_mut().take());
    if let Some(mut rec) = rec {
        rec.flush_span()?;
        rec.out.flush()?;
    }
    Ok(())
}

/// Opens the span of tick `t` (the start of its tick point): the previous span is written; the context becomes
/// `tick point`.
pub fn begin_tick(t: u64) {
    if !active() {
        return;
    }
    REC.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            let _ = rec.flush_span();
            rec.tick = t;
            rec.context = Context::TickPoint;
            rec.subject = Cow::Borrowed("-");
        }
    });
}

/// The tick point's steps are done: the frame of the span follows (context `frame`).
pub fn begin_frame() {
    if !active() {
        return;
    }
    REC.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.context = Context::Frame;
            rec.subject = Cow::Borrowed("-");
        }
    });
}

/// One value taken from the shared generator.
pub fn note() {
    if !active() {
        return;
    }
    REC.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.note();
        }
    });
}

/// Restores the previous context when dropped.
#[must_use]
pub struct ContextScope(Option<(Context, Cow<'static, str>)>);

impl Drop for ContextScope {
    fn drop(&mut self) {
        if let Some((c, s)) = self.0.take() {
            REC.with(|r| {
                if let Some(rec) = r.borrow_mut().as_mut() {
                    rec.context = c;
                    rec.subject = s;
                }
            });
        }
    }
}

/// Sets the context of the values taken until the scope ends. `subject` is asked only while a record is written.
/// Inside a tick point nothing changes (its context applies first).
pub fn context(ctx: Context, subject: impl FnOnce() -> String) -> ContextScope {
    if !active() {
        return ContextScope(None);
    }
    REC.with(|r| {
        let mut b = r.borrow_mut();
        let Some(rec) = b.as_mut() else {
            return ContextScope(None);
        };
        if rec.context == Context::TickPoint && ctx != Context::TickPoint {
            return ContextScope(None);
        }
        let subject = match ctx {
            Context::TickPoint | Context::Frame => Cow::Borrowed("-"),
            _ => Cow::Owned(subject()),
        };
        let old_s = std::mem::replace(&mut rec.subject, subject);
        let old_c = std::mem::replace(&mut rec.context, ctx);
        ContextScope(Some((old_c, old_s)))
    })
}

/// Restores the previous family when dropped.
#[must_use]
pub struct FamilyScope(Option<Option<Cow<'static, str>>>);

impl Drop for FamilyScope {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            REC.with(|r| {
                if let Some(rec) = r.borrow_mut().as_mut() {
                    rec.family = f;
                }
            });
        }
    }
}

/// Counts the values taken until the scope ends under `name` (a row of `families.tsv`).
pub fn family(name: &'static str) -> FamilyScope {
    family_cow(|| Cow::Borrowed(name))
}

/// [`family`] with a name made only while a record is written (the foley entry choice with its event word).
pub fn family_with(name: impl FnOnce() -> String) -> FamilyScope {
    family_cow(|| Cow::Owned(name()))
}

fn family_cow(name: impl FnOnce() -> Cow<'static, str>) -> FamilyScope {
    if !active() {
        return FamilyScope(None);
    }
    REC.with(|r| {
        let mut b = r.borrow_mut();
        let Some(rec) = b.as_mut() else {
            return FamilyScope(None);
        };
        FamilyScope(Some(rec.family.replace(name())))
    })
}

/// Runs `f` with its values counted under `name`.
pub fn tagged<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    let _s = family(name);
    f()
}

/// The family names of `families.tsv` that the engine takes values under (the foley entry
/// choice is [`foley_entry`]).
pub mod fam {
    pub const TORCH_TRIPLE: &str = "render/world.md §14.1 torch triple";
    pub const FLUORESCENT_SWITCH: &str = "render/world.md §14.1 fluorescent switch";
    pub const AI_IDLE_FIDGET: &str = "ai.md §3.4 idle-fidget check";
    pub const AI_CHASE_POINT: &str = "ai.md §4.3 chase point";
    pub const AI_TAUNT: &str = "ai.md §4.3 taunt chance";
    pub const AI_ATTACK_DELAY: &str = "ai.md §4.3 attack delay";
    pub const AI_ATTACK_MODE: &str = "ai.md §4.3 attack mode";
    pub const AI_DAMAGE_NOTICE: &str = "ai.md §6.3 damage notice";
    pub const AI_DISCIPLINE_CAST: &str = "ai.md §7.2 discipline cast";
    pub const AI_FEED_ATTEMPT: &str = "ai.md §7.2 feed attempt";
    pub const AI_FEED_TIME: &str = "ai.md §7.4 feed time";
    pub const AI_FRENZIED_FEED: &str = "ai.md §8.1 frenzied feed chance";
    pub const AI_DAZED_STEP: &str = "ai.md §8.3 dazed step";
    pub const AI_AFRAID_BARK: &str = "ai.md §8.4 afraid bark chance";
    pub const AI_AFRAID_FLEE: &str = "ai.md §8.4 afraid flee point";
    pub const AI_PET_ATTACK_MODE: &str = "ai.md §9.2 attack mode";
    pub const AI_WALKER_STEP: &str = "ai.md §10.1 walker step";
    pub const AI_FLYER_STEP: &str = "ai.md §10.2 flyer step";
    pub const AI_PARTY_ATTACK_MODE: &str = "ai.md §11.1 attack mode";
    pub const AI_SIDEWAYS: &str = "ai.md §11.2 sideways move";
    pub const AI_STANCE_BARK: &str = "ai.md §11.2 stance bark chance";
    pub const AI_PARTY_ALERT: &str = "ai.md §11.5 party alert";
    pub const AI_TAB_BARK: &str = "ai.md §11.7 TAB bark chance";
    pub const ANIM_VARIABLE_SPEED: &str = "animation.md §4.3 variable clip speed";
    pub const ANIM_ENTRY_CHOICE: &str = "animation.md §8.1 motion entry choice";
    pub const MOVE_DETOUR: &str = "movement.md §4.3 detour";
    pub const COMBAT_ATTACK_BARK: &str = "combat.md §3.3 attack bark chance";
    pub const COMBAT_GRAB_THROW: &str = "combat.md §3.6 grab-throw chance";
    pub const COMBAT_HIT_ROLL: &str = "combat.md §4.2 hit roll";
    pub const COMBAT_MELEE_DAMAGE: &str = "combat.md §4.3 damage dice";
    pub const COMBAT_SPREAD: &str = "combat.md §5.2 spread";
    pub const COMBAT_DECAL_ROTATION: &str = "combat.md §6.5 decal rotation";
    pub const COMBAT_QUALITY_ROLL: &str = "combat.md §6.7 quality roll";
    pub const COMBAT_PROJECTILE_DAMAGE: &str = "combat.md §6.7 damage dice";
    pub const COMBAT_SOAK: &str = "combat.md §8.3 soak roll";
    pub const COMBAT_STAGGER: &str = "combat.md §9.1 stagger";
    pub const COMBAT_BEHEAD_CHANCE: &str = "combat.md §9.1 behead chance";
    pub const COMBAT_BEHEAD_COIN: &str = "combat.md §9.1 behead coin";
    pub const COMBAT_GIB_CHANCE: &str = "combat.md §9.1 gib chance";
    pub const COMBAT_TYPE_EFFECT: &str = "combat.md §9.1 type effect";
    pub const COMBAT_STAKING: &str = "combat.md §10.1 staking roll";
    pub const COMBAT_CREATE_COPIES: &str = "combat.md §11.1 CREATE copies";
    pub const COMBAT_DROP_TEMPLATE: &str = "combat.md §12 drop template";
    pub const COMBAT_DEATH_EFFECTS: &str = "combat.md §12.1 death effects";
    pub const COMBAT_GIB_BONE: &str = "combat.md §12.1 gib bone";
    pub const COMBAT_GIB_PUSH: &str = "combat.md §12.1 gib push";
    pub const COMBAT_SKELETON_SMOKE: &str = "combat.md §12.1 skeleton smoke";
    pub const DISC_FRENZY_HUMANITY: &str = "disciplines.md §7.2 frenzy humanity loss";
    pub const DISC_FEED_CHASE_BARK: &str = "disciplines.md §8.1 feed chase bark chance";
    pub const DISC_FEED_RESIST: &str = "disciplines.md §8.2 feed resist roll";
    pub const DISC_FEEDING_SOUND: &str = "disciplines.md §8.3 feeding sound chance";
    pub const DISC_FEED_STOP: &str = "disciplines.md §8.4 feed stop";
    pub const ITEMS_MONEY_BARK: &str = "items.md money gain bark chance";
    pub const PART_FIRE: &str = "particles.md §4.3 fire particle";
    pub const PART_FLAME: &str = "particles.md §4.3 flame particle";
    pub const PART_FIRE_TURBULENCE: &str = "particles.md §6 fire turbulence";
    pub const PART_GAS: &str = "particles.md §9.1 gas particle";
    pub const PART_GAS_TURBULENCE: &str = "particles.md §9.1 gas turbulence";
    pub const PART_LIQUID: &str = "particles.md §9.2 liquid";
    pub const PART_RAIN: &str = "particles.md §9.3 rain drop";
    pub const PART_SPARKS: &str = "particles.md §9.4 sparks";
    pub const PART_BEAM_JITTER: &str = "particles.md §9.6 beam jitter";
    pub const PART_MAGIC: &str = "particles.md §9.7 magic particle";
    pub const PART_SPURT: &str = "particles.md §9.10 spurt";

    /// `foley §3 entry choice: <event word>`.
    pub fn foley_entry(event_word: &str) -> String {
        format!("foley.md §3 entry choice: {event_word}")
    }

    /// Every constant above (tests check them against the vector).
    pub const ALL: &[&str] = &[
        TORCH_TRIPLE,
        FLUORESCENT_SWITCH,
        AI_IDLE_FIDGET,
        AI_CHASE_POINT,
        AI_TAUNT,
        AI_ATTACK_DELAY,
        AI_ATTACK_MODE,
        AI_DAMAGE_NOTICE,
        AI_DISCIPLINE_CAST,
        AI_FEED_ATTEMPT,
        AI_FEED_TIME,
        AI_FRENZIED_FEED,
        AI_DAZED_STEP,
        AI_AFRAID_BARK,
        AI_AFRAID_FLEE,
        AI_PET_ATTACK_MODE,
        AI_WALKER_STEP,
        AI_FLYER_STEP,
        AI_PARTY_ATTACK_MODE,
        AI_SIDEWAYS,
        AI_STANCE_BARK,
        AI_PARTY_ALERT,
        AI_TAB_BARK,
        ANIM_VARIABLE_SPEED,
        ANIM_ENTRY_CHOICE,
        MOVE_DETOUR,
        COMBAT_ATTACK_BARK,
        COMBAT_GRAB_THROW,
        COMBAT_HIT_ROLL,
        COMBAT_MELEE_DAMAGE,
        COMBAT_SPREAD,
        COMBAT_DECAL_ROTATION,
        COMBAT_QUALITY_ROLL,
        COMBAT_PROJECTILE_DAMAGE,
        COMBAT_SOAK,
        COMBAT_STAGGER,
        COMBAT_BEHEAD_CHANCE,
        COMBAT_BEHEAD_COIN,
        COMBAT_GIB_CHANCE,
        COMBAT_TYPE_EFFECT,
        COMBAT_STAKING,
        COMBAT_CREATE_COPIES,
        COMBAT_DROP_TEMPLATE,
        COMBAT_DEATH_EFFECTS,
        COMBAT_GIB_BONE,
        COMBAT_GIB_PUSH,
        COMBAT_SKELETON_SMOKE,
        DISC_FRENZY_HUMANITY,
        DISC_FEED_CHASE_BARK,
        DISC_FEED_RESIST,
        DISC_FEEDING_SOUND,
        DISC_FEED_STOP,
        ITEMS_MONEY_BARK,
        PART_FIRE,
        PART_FLAME,
        PART_FIRE_TURBULENCE,
        PART_GAS,
        PART_GAS_TURBULENCE,
        PART_LIQUID,
        PART_RAIN,
        PART_SPARKS,
        PART_BEAM_JITTER,
        PART_MAGIC,
        PART_SPURT,
    ];
}
