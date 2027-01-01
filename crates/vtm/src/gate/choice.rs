//! Why an enemy did what it did. Each decision keeps its best options and the
//! reason for the winner, so a marker, a line, the log and a test all read the
//! same row. Writing a row never changes a fight.
use super::*;
use discipline::Gift;

/// The question an enemy answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
pub(super) enum Ask {
    Target,
    Stance,
    Power,
    Attack,
    Defense,
    /// How well an enemy still stands the fight.
    Nerve,
    Turn,
}

/// What a finished enemy turn amounted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
pub(super) enum Act {
    Attack,
    Advance,
    Circle,
    Guard,
    Cast,
    Earth,
    Reload,
    Struggle,
    Vanish,
    /// Held back by suppressive fire.
    Pinned,
    /// Fear, a command or another power took the turn.
    Swayed,
    /// The target cannot be seen or touched.
    Lost,
    /// Too hurt to fight on. A step away from the nearest blade.
    Retreat,
    /// Back on its feet after a fall, or steady again.
    Rise,
    /// No dice, no route and nothing else to do.
    Idle,
    /// Runs or walks away from the fight.
    Flee,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub(super) enum Pick {
    /// A person, never a slot. Control swaps party members between slots.
    Hero(Person),
    Stance(Intent),
    Power(Gift),
    Attack(Attack),
    Defense(Defense),
    Mood(nerve::Mood),
    Turn(Act),
}

macro_rules! reasons {
    ($($name:ident = $label:literal,)*) => {
        /// Plain reasons. Each one must make sense to somebody watching the fight.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
        pub(super) enum Why {
            $($name,)*
        }
        impl Why {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)*];
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }
        }
    };
}
reasons! {
    // Shared by several questions.
    Held = "in a grapple",
    Prone = "knocked down",
    Hurt = "hurt",
    BadlyHurt = "badly hurt",
    Unhurt = "not hurt enough",
    NoDice = "no attack dice left",
    NoGuard = "no defense dice left",
    InReach = "within reach",
    TooClose = "too close",
    TooFar = "too far away",
    Early = "too early in the fight",
    Second = "second choice",
    Used = "already used",
    Boss = "never holds back",
    Mends = "can heal bad wounds",
    Earth = "calls on the earth",
    Ready = "ready to use",
    Footing = "regaining its footing",

    // Target
    Only = "the only one standing",
    Ambush = "walked into its ambush",
    Covering = "holding it back with covering fire",
    Loose = "not in the grapple",
    Quiet = "not the one shooting at it",
    Open = "out in the open",
    Sheltered = "sheltered from attack",
    Nearest = "nearest",
    Farther = "farther away",
    AsNear = "just as near",
    Grudge = "hurt it last",
    Foe = "still its opponent",
    Spared = "was its target last round",
    Merciful = "is badly hurt already",
    Prey = "its natural prey",
    Weakest = "easiest to hurt",
    Busy = "others are already on it",
    Together = "the others are on it too",
    Sorcery = "saw this one cast a hostile power",

    // Stance
    Leads = "leads the attack",
    Led = "another leads the attack",
    Joins = "joins the attack at once",
    Opening = "its target is open to attack",
    NoOpening = "its target shows no opening",
    Crowded = "enough of them attack already",
    Space = "makes room for the others",
    Breather = "hurt them last round and takes its time",
    HeldOff = "held off last round and still out of reach",
    Lame = "a wounded leg",
    Feeding = "busy feeding",
    Veteran = "trained to cover up",
    Outnumbered = "outnumbered at the start",
    Helpless = "cannot attack",
    Silenced = "its powers are silenced",
    Unseen = "strikes from hiding",

    // Attack
    Bites = "its last attack opened a bite",
    Unready = "not ready this round",
    Tongue = "its serpent tongue is out",
    Claws = "its wolf claws are out",
    Loaded = "its gun is loaded",
    Empty = "its gun is empty",
    Vampire = "its target is a vampire",
    Mortal = "its target is no vampire",
    Unspent = "has one ready",
    Room = "has room to shoot",
    Rhythm = "its special move",
    Finishes = "could finish its target",
    Topples = "wants its target on the ground",
    Grabs = "wants to grab its target",
    Lames = "goes for the legs",
    Weakens = "goes for the weapon arm",
    Gap = "aims past the armour",
    Reeling = "its target is still reeling",
    Usual = "its usual attack",
    Bare = "nothing better at hand",
    Fallback = "falls back on a plain attack",

    // Defense
    Invaded = "its mind is laid open",
    Frenzied = "in a frenzy",
    Surprised = "caught by surprise",
    Dazed = "dazed",
    Acted = "already used its action",
    Tied = "acts at the same moment",
    OwnTurn = "caught in its own turn",
    Guarding = "already on full defense",
    Misfit = "its full defense is no use now",
    Alert = "noticed the ambush in time",
    Bent = "its weapon is twisted",
    Useless = "no use against this attack",
    NoneWorks = "no defense works here",
    Saves = "saves its action for its own turn",
    Costs = "would cost its action",
    Defensive = "not set on attacking",
    Dying = "close to falling",
    Danger = "the blow is too dangerous",
    Sole = "the only defense that works",
    Odds = "best odds",
    Worse = "no better odds",
    Counter = "can hurt a bare hand",

    // Power
    NoBlood = "not enough blood",
    Unable = "cannot use it now",
    DryPool = "no dice for it",
    Taken = "a companion already cast this round",
    Spelled = "its target is already under a spell",
    Braced = "its target is braced against it",
    Willful = "its target's will is too strong",
    Support = "not the one pressing the attack",
    NoShots = "no shots to hide from",
    Unseeing = "its target cannot see",
    Blind = "blinded",
    NoEyes = "no eye contact",
    Elder = "its target's blood is too strong",
    NoHelp = "no one to follow it up",
    Faced = "its target has faced it before",
    Drained = "its target has little blood",
    Full = "its own blood is full",
    Settled = "past the opening round",
    Lavish = "does not save its blood",

    // Turn
    Shot = "has a shot",
    Closed = "closed in first",
    Closing = "closing in",
    Heavy = "too heavy to walk and strike",
    Stance = "as planned for this round",
    NoWay = "cannot get around its target",
    Aimed = "a gun or bow covers the way",
    Paid = "already spent blood this round",
    TooWeak = "too weak to crush",
    NoSight = "cannot see its target",
    Hidden = "its target is hidden from it",
    NoShot = "no clear shot",
    NoRoute = "no way through",
    Rooted = "cannot move",
    Untouchable = "its target cannot be touched",
    Stopped = "stopped before it could act",
    Obeys = "obeys a whispered command",
    Charmed = "under a spell",
    Awed = "falters before its target",
    Covered = "held back by covering fire",
    Evades = "spent its action fending off covering fire",
    CutDown = "cut down by covering fire",
    Stunned = "knocked out of its turn by covering fire",
    Flank = "came in from the side",
    Behind = "got behind its target",
    Shelter = "shoots from cover",
    Vantage = "moves to a better firing spot",
    Cover = "runs for cover",
    Doorway = "holds the doorway",
    Exit = "blocks the way out",
    Passed = "its doorway no longer helps",
    Pins = "holds its target for another",
    Follows = "strikes while another holds",
    Line = "keeps the line",
    Shields = "steps in front of its master",
    Blocks = "keeps help away",
    Rearguard = "covers the retreat",
    FallsBack = "falls back to recover",
    Planned = "chosen in the plan for this round",
    Cruel = "its target is about to fall",
    Runs = "runs for its life",
    Yields = "gives up the fight",
    Wild = "goes wild",
    Rallied = "a leader steadies the others",
    Recovers = "takes heart again",
    Returns = "has its breath back and returns",
    Cornered = "has nowhere to run",
    Torch = "keeps away from the torch",
    Strays = "its target stands alone",
    Reckless = "never waits its turn",
    Slips = "strikes, then slips away",
    Servants = "lets its servants go first",
    Frozen = "leaves the frozen one for last",
    Rescue = "goes for whoever holds a packmate",
    Haunts = "haunts one hero",
    Revenge = "wants blood for its kin",
    Blindly = "fights blindly without its master",
    Gazes = "waits for its gaze to work",
    Torn = "an open wound",
    Tangled = "would strike its own friend",
    Guarded = "a guard stands in its way",
    Dared = "challenged it",
    Slipped = "slipped away from it",
    Answers = "answers a challenge",
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub(super) struct Reason {
    pub pick: Pick,
    pub why: Why,
}

/// One decision. The first option won. The rest are the best that lost.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(super) struct Choice {
    pub round: u32,
    /// Scene key, stable across swaps, saves and deaths.
    pub key: usize,
    pub name: &'static str,
    /// The party member this enemy was dealing with at the time.
    pub hero: Person,
    pub ask: Ask,
    pub options: Vec<Reason>,
}

impl Act {
    /// Which of several actions says more about the same turn.
    fn weight(self) -> u8 {
        match self {
            Self::Attack => 4,
            Self::Cast | Self::Earth | Self::Reload | Self::Vanish => 3,
            Self::Advance
            | Self::Circle
            | Self::Guard
            | Self::Struggle
            | Self::Retreat
            | Self::Flee
            | Self::Rise => 2,
            Self::Pinned | Self::Swayed | Self::Lost => 1,
            Self::Idle => 0,
        }
    }
}

impl Pick {
    pub fn why(self, why: Why) -> Reason {
        Reason { pick: self, why }
    }
    fn label(self) -> String {
        match self {
            Self::Hero(p) => p.name().into(),
            Self::Stance(i) => format!("{i:?}"),
            Self::Power(g) => g.label().into(),
            Self::Attack(k) => turns::Maneuver::label(k).into(),
            Self::Defense(Defense::None) => "No defense".into(),
            Self::Defense(d) => Step::Guard(d).label().into(),
            Self::Mood(m) => format!("{m:?}"),
            Self::Turn(a) => format!("{a:?}"),
        }
    }
}

/// Rows weighed by one function, best first, as options for the record.
pub(super) fn options<T>(pick: fn(T) -> Pick, rows: Vec<(T, Why)>) -> Vec<Reason> {
    rows.into_iter().map(|(x, why)| pick(x).why(why)).collect()
}

impl Choice {
    pub fn line(&self) -> String {
        let row = |r: &Reason| format!("{} ({})", r.pick.label(), r.why.label());
        let mut rows = self.options.iter().map(row);
        let first = rows.next().unwrap_or_default();
        let rest = rows.collect::<Vec<_>>().join(", ");
        let over = if rest.is_empty() { "" } else { "   over   " };
        format!(
            "Round {}   {} [{}]   {:?}   {first}{over}{rest}",
            self.round, self.name, self.key, self.ask
        )
    }
}

/// The latest decisions of the current session. Not part of a save.
#[derive(Default)]
pub(super) struct Ledger {
    rows: VecDeque<Choice>,
    /// The enemy turn being played.
    now: Option<Now>,
    /// Turns with a Celerity action still to come.
    held: Vec<Choice>,
    /// The enemy attack last written down in this turn.
    pub attack: Option<Attack>,
    /// The reasons behind the attack settled for this turn.
    pub reasons: Vec<Reason>,
}

struct Now {
    key: usize,
    from: Pos,
    told: bool,
    /// Its first account was that nothing came of the turn.
    idle: bool,
}

impl Ledger {
    const ROWS: usize = 96;

    fn push(&mut self, c: Choice) {
        log::debug!("{}", c.line());
        if self.rows.len() == Self::ROWS {
            self.rows.pop_front();
        }
        self.rows.push_back(c);
    }
    /// The better account of a turn that had an earlier action.
    fn merge(&mut self, c: Choice) -> Choice {
        let weight = |c: &Choice| match c.options[0].pick {
            Pick::Turn(a) => a.weight(),
            _ => 0,
        };
        match self.held.iter().position(|old| old.key == c.key) {
            Some(n) => {
                let old = self.held.remove(n);
                if weight(&old) >= weight(&c) { old } else { c }
            }
            None => c,
        }
    }
    #[cfg(test)]
    pub fn drain(&mut self) -> Vec<Choice> {
        self.rows.drain(..).collect()
    }
}

impl Gate {
    /// The winner and no more than three that lost.
    const OPTIONS: usize = 4;

    fn choice(&self, who: usize, ask: Ask, mut options: Vec<Reason>) -> Choice {
        options.truncate(Self::OPTIONS);
        let u = &self.units[who];
        Choice {
            round: self.round,
            key: u.key,
            name: u.name(),
            hero: self.hero().person.unwrap_or_default(),
            ask,
            options,
        }
    }

    /// Write down a decision after it is made. Never a cause of one.
    pub(super) fn chose(&mut self, who: usize, ask: Ask, options: Vec<Reason>) {
        if who < self.team() || options.is_empty() {
            return;
        }
        let c = self.choice(who, ask, options);
        self.choices.push(c);
    }

    /// An enemy comes up in the order. Its Celerity action belongs to the
    /// turn that bought it, so that one adds nothing to a finished account.
    pub(super) fn open_turn(&mut self, who: usize) {
        let u = &self.units[who];
        let told = u.condition.powers.late && !self.choices.held.iter().any(|c| c.key == u.key);
        self.choices.now = (who >= self.team()).then_some(Now {
            key: u.key,
            from: u.at,
            told,
            idle: false,
        });
    }
    /// The turn of this enemy that is ending came to nothing.
    pub(super) fn idled(&self, who: usize) -> bool {
        let key = self.units[who].key;
        let now = self.choices.now.as_ref();
        who >= self.team() && now.is_some_and(|n| n.key == key && n.idle)
    }

    /// What this enemy turn amounted to. The first account stands.
    pub(super) fn turned(&mut self, who: usize, act: Act, why: Why) {
        self.tell_turn(who, vec![Pick::Turn(act).why(why)]);
    }

    /// The attack never came. Covering ground still counts for something.
    pub(super) fn fell_short(&mut self, who: usize, act: Act, why: Why, cause: Why) {
        let (act, why) = if self.stepped(who) {
            (Act::Advance, Why::Closing)
        } else {
            (act, why)
        };
        let mut options = vec![Pick::Turn(act).why(why)];
        if why != cause {
            options.push(Pick::Turn(Act::Attack).why(cause));
        }
        self.tell_turn(who, options);
    }

    fn tell_turn(&mut self, who: usize, options: Vec<Reason>) {
        let u = &self.units[who];
        if who < self.team() {
            return;
        }
        if let Some(now) = self.choices.now.as_mut().filter(|n| n.key == u.key) {
            if std::mem::replace(&mut now.told, true) {
                return;
            }
            now.idle = matches!(
                options[0].pick,
                Pick::Turn(Act::Pinned | Act::Swayed | Act::Lost | Act::Idle)
            );
        }
        let more = u.alive() && u.condition.powers.pending > 0;
        let c = self.choice(who, Ask::Turn, options);
        let attacked = c.options[0].pick == Pick::Turn(Act::Attack);
        let c = self.choices.merge(c);
        if more && !attacked {
            self.choices.held.push(c);
        } else {
            self.choices.push(c);
        }
    }

    /// The Celerity action may never come.
    pub(super) fn settle_turns(&mut self) {
        for c in std::mem::take(&mut self.choices.held) {
            self.choices.push(c);
        }
    }

    /// An enemy turn that ends without any account of itself.
    pub(super) fn turn_untold(&self, who: usize) -> bool {
        let key = self.units[who].key;
        self.choices
            .now
            .as_ref()
            .is_some_and(|n| n.key == key && !n.told)
    }

    /// Whether this enemy has covered ground in this turn. Movement from a
    /// free ambush earlier in the round is not part of it.
    pub(super) fn stepped(&self, who: usize) -> bool {
        let u = &self.units[who];
        match &self.choices.now {
            Some(n) if n.key == u.key => distance(n.from, u.at) > 0.1 * METRE,
            _ => u.condition.moved > 0.,
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
