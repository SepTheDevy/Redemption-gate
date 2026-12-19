//! The event catalogue: every callback the
//! engine looks up per script class, with its JVM descriptor, its recipient rule and how its result is used.
//!
//! `tick(F)V` (cb-001) is listed for completeness only: it is never looked up and never invoked.

use crate::host::RetKind;

/// Who receives an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    /// Never delivered (`tick`, §5.3).
    Never,
    /// The one instance the event concerns.
    Own,
    /// The thing's own script (capture value 0), then its capturers, newest capture first (capture value).
    ThingCap,
    /// The thing's own script only (`created`).
    ThingOwnOnly,
    /// The bound scripts of the world's things in broadcast order, then the chronicle scripts.
    WorldChron,
    /// As [`Rule::WorldChron`] without the chronicle scripts.
    World,
    /// The chronicle scripts, in chronicle order.
    Chron,
    /// The world's thing scripts (`restored(param)`), or the chronicle scripts (`restored(1)`), §7.5.
    Restored,
    /// The effect's own script.
    Effect,
    /// The discipline's own script.
    Discipline,
    /// The instance that started the activity (conversation, shop, camera path, video owner).
    Owner,
    /// The text owner, then the reader's capturers except the owner (`textended`).
    TextOwner,
    /// The weapon's and the owner's scripts and capturers with the quirk of §6.4 item 2.
    Hit,
    /// The actor's script and capturers with the quirk of §6.4 item 3.
    ActorCast,
}

/// Every callback of §9, in the order of `callbacks.tsv` (`cb-001` … `cb-043`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Callback {
    Tick,
    Timer,
    Clicked,
    Pickup,
    Worn,
    Unworn,
    Used,
    CastThing,
    CastSelf,
    CastGround,
    Arrived,
    Created,
    Killed,
    Entered,
    Exited,
    ConvEnded,
    ConvReached,
    BeginScene,
    EndScene,
    BuySellEnded,
    Awaken,
    Save,
    Restore,
    Restored,
    PathEnded,
    Triggered,
    Advance,
    EffectStarted,
    EffectEnded,
    Hit,
    ActorCast,
    ConvChosen,
    ActorFeed,
    TextEnded,
    Touched,
    CanCast,
    VideoEnded,
    WeatherChanged,
    ActorUnstill,
    CanUse,
    ExitStateChanged,
    Joined,
    /// `buysellquery(ZI)Z` (row `cb-043`, contract revision 5): no shipped class declares it.
    BuySellQuery,
}

/// Number of callbacks the engine resolves per class.
pub const RESOLVED_COUNT: usize = 42;

impl Callback {
    /// All 43 rows of `callbacks.tsv`, in order.
    pub const ALL: [Callback; 43] = [
        Callback::Tick,
        Callback::Timer,
        Callback::Clicked,
        Callback::Pickup,
        Callback::Worn,
        Callback::Unworn,
        Callback::Used,
        Callback::CastThing,
        Callback::CastSelf,
        Callback::CastGround,
        Callback::Arrived,
        Callback::Created,
        Callback::Killed,
        Callback::Entered,
        Callback::Exited,
        Callback::ConvEnded,
        Callback::ConvReached,
        Callback::BeginScene,
        Callback::EndScene,
        Callback::BuySellEnded,
        Callback::Awaken,
        Callback::Save,
        Callback::Restore,
        Callback::Restored,
        Callback::PathEnded,
        Callback::Triggered,
        Callback::Advance,
        Callback::EffectStarted,
        Callback::EffectEnded,
        Callback::Hit,
        Callback::ActorCast,
        Callback::ConvChosen,
        Callback::ActorFeed,
        Callback::TextEnded,
        Callback::Touched,
        Callback::CanCast,
        Callback::VideoEnded,
        Callback::WeatherChanged,
        Callback::ActorUnstill,
        Callback::CanUse,
        Callback::ExitStateChanged,
        Callback::Joined,
        Callback::BuySellQuery,
    ];

    /// The callbacks the engine looks up per class (every row but `tick`), §5.2.
    pub fn resolved() -> impl Iterator<Item = Callback> {
        Callback::ALL.into_iter().skip(1)
    }

    /// Row number in `callbacks.tsv` minus one.
    pub fn row(self) -> usize {
        self as usize
    }

    /// Slot in a class's table of resolved callbacks (`None` for `tick`, which is never resolved).
    pub fn slot(self) -> Option<usize> {
        self.row().checked_sub(1)
    }

    /// The vector id (`cb-001` …).
    pub fn vector_id(self) -> String {
        format!("cb-{:03}", self.row() + 1)
    }

    /// Java method name.
    pub fn name(self) -> &'static str {
        match self {
            Callback::Tick => "tick",
            Callback::Timer => "timer",
            Callback::Clicked => "clicked",
            Callback::Pickup => "pickup",
            Callback::Worn => "worn",
            Callback::Unworn => "unworn",
            Callback::Used => "used",
            Callback::CastThing | Callback::CastSelf | Callback::CastGround => "cast",
            Callback::Arrived => "arrived",
            Callback::Created => "created",
            Callback::Killed => "killed",
            Callback::Entered => "entered",
            Callback::Exited => "exited",
            Callback::ConvEnded => "convended",
            Callback::ConvReached => "convreached",
            Callback::BeginScene => "beginscene",
            Callback::EndScene => "endscene",
            Callback::BuySellEnded => "buysellended",
            Callback::Awaken => "awaken",
            Callback::Save => "save",
            Callback::Restore => "restore",
            Callback::Restored => "restored",
            Callback::PathEnded => "pathended",
            Callback::Triggered => "triggered",
            Callback::Advance => "advance",
            Callback::EffectStarted => "effectstarted",
            Callback::EffectEnded => "effectended",
            Callback::Hit => "hit",
            Callback::ActorCast => "actorcast",
            Callback::ConvChosen => "convchosen",
            Callback::ActorFeed => "actorfeed",
            Callback::TextEnded => "textended",
            Callback::Touched => "touched",
            Callback::CanCast => "cancast",
            Callback::VideoEnded => "videoended",
            Callback::WeatherChanged => "weatherchanged",
            Callback::ActorUnstill => "actorunstill",
            Callback::CanUse => "canuse",
            Callback::ExitStateChanged => "exitstatechanged",
            Callback::Joined => "joined",
            Callback::BuySellQuery => "buysellquery",
        }
    }

    /// JVM descriptor, exactly as declared by the shipped classes.
    pub fn descriptor(self) -> &'static str {
        match self {
            Callback::Tick => "(F)V",
            Callback::Timer => "(IFFFF)V",
            Callback::Clicked
            | Callback::Worn
            | Callback::Arrived
            | Callback::Killed
            | Callback::Entered
            | Callback::Exited
            | Callback::Awaken
            | Callback::Touched
            | Callback::EndScene => "(III)V",
            Callback::Pickup | Callback::Unworn | Callback::Used | Callback::CanUse => "(III)Z",
            Callback::CastThing => "(III)I",
            Callback::CastSelf => "(II)I",
            Callback::CastGround => "(IIFFF)I",
            Callback::Created
            | Callback::Save
            | Callback::Restore
            | Callback::Restored
            | Callback::PathEnded
            | Callback::TextEnded
            | Callback::VideoEnded
            | Callback::Joined => "(I)V",
            Callback::ConvEnded => "(IZI)V",
            Callback::ConvReached | Callback::ConvChosen => "(IIIII)V",
            Callback::BeginScene | Callback::Advance | Callback::ActorUnstill => "(II)V",
            Callback::BuySellEnded => "(Z)V",
            Callback::Triggered => "(IIIFFFFI)V",
            Callback::EffectStarted | Callback::EffectEnded | Callback::ActorFeed => "(IIII)V",
            Callback::Hit => "(IIFI)V",
            Callback::ActorCast => "(ILjava/lang/String;III)V",
            Callback::CanCast => "(IIIFFFZ)Z",
            Callback::BuySellQuery => "(ZI)Z",
            Callback::WeatherChanged | Callback::ExitStateChanged => "()V",
        }
    }

    /// Return kind of the Java method.
    pub fn ret(self) -> RetKind {
        RetKind::of_descriptor(self.descriptor()).unwrap_or(RetKind::Void)
    }

    /// Recipient rule.
    pub fn rule(self) -> Rule {
        match self {
            Callback::Tick => Rule::Never,
            Callback::Timer | Callback::Save | Callback::Restore => Rule::Own,
            Callback::Created => Rule::ThingOwnOnly,
            Callback::Clicked
            | Callback::Pickup
            | Callback::Worn
            | Callback::Unworn
            | Callback::Used
            | Callback::Arrived
            | Callback::Killed
            | Callback::Entered
            | Callback::Exited
            | Callback::Awaken
            | Callback::Triggered
            | Callback::Touched
            | Callback::CanUse
            | Callback::ActorFeed
            | Callback::ActorUnstill => Rule::ThingCap,
            Callback::BeginScene
            | Callback::EndScene
            | Callback::WeatherChanged
            | Callback::Joined => Rule::WorldChron,
            Callback::ExitStateChanged => Rule::World,
            Callback::Advance => Rule::Chron,
            Callback::Restored => Rule::Restored,
            Callback::EffectStarted | Callback::EffectEnded => Rule::Effect,
            Callback::CastThing | Callback::CastSelf | Callback::CastGround | Callback::CanCast => {
                Rule::Discipline
            }
            Callback::ConvEnded
            | Callback::ConvReached
            | Callback::ConvChosen
            | Callback::BuySellEnded
            | Callback::BuySellQuery
            | Callback::PathEnded
            | Callback::VideoEnded => Rule::Owner,
            Callback::TextEnded => Rule::TextOwner,
            Callback::Hit => Rule::Hit,
            Callback::ActorCast => Rule::ActorCast,
        }
    }

    /// A `boolean` result that vetoes the action: the chain stops at the first `false`.
    pub fn is_veto(self) -> bool {
        matches!(
            self,
            Callback::Pickup
                | Callback::Unworn
                | Callback::Used
                | Callback::CanUse
                | Callback::CanCast
                | Callback::BuySellQuery
        )
    }

    /// Whether the last Java argument is the capture value.
    pub fn takes_capture(self) -> bool {
        matches!(self.rule(), Rule::ThingCap | Rule::Hit | Rule::ActorCast)
    }
}
