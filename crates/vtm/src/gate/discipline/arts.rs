//! DA20 pp.235–238. Presence is resolved against minds in the room.
//! Keep control brief and give named opponents a way to fight through it.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

macro_rules! arts {
    ($($name:ident => ($path:ident, $dot:expr, $label:literal, $icon:literal, $cost:expr, $pace:ident, $hint:literal)),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
        pub(in crate::gate) enum Art { $($name),+ }

        impl Art {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
            pub fn label(self) -> &'static str { match self {$(Self::$name => $label),+} }
            pub fn icon(self) -> &'static str { match self {$(Self::$name => $icon),+} }
            pub fn discipline(self) -> (usize,u8) { match self {$(Self::$name => (training::$path,$dot)),+} }
            pub fn cost(self) -> u8 { match self {$(Self::$name => $cost),+} }
            fn pace(self) -> Pace { match self {$(Self::$name => Pace::$pace),+} }
            pub fn hint(self) -> &'static str { match self {$(Self::$name => $hint),+} }
        }
    };
}

/// Who and what the leader sees nearby.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Around {
    /// Foes in sight within ten metres.
    pub foes: Vec<usize>,
    /// Whether a body lies in sight within six metres.
    pub remains: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Pace {
    Quick,
    Action,
}
arts! {
    Touch => (AUSPEX,3,"The Spirit’s Touch","spiritsTouchIcon",0,Quick,"Read a recent attack. Gain 1–2 defense dice against the next one."),
    Invade => (AUSPEX,4,"Invade the Mind","mesmerizeIcon",0,Action,"Plant a doubt. A foe cannot defend the next attack."),
    Flight => (AUSPEX,5,"Soul’s Flight","psychicProjectionIcon",0,Quick,"Search for hidden minds again. Allies gain a defense die for 2 rounds."),
    Mask => (OBFUSCATE,3,"Mask of a Thousand Faces","cloakOfShadowsDIcon",0,Quick,"A disguise costs your next attacker up to 3 dice."),
    Vanish => (OBFUSCATE,4,"Vanish","invisibilityIcon",0,Action,"Fade or disappear until your next action. Opposed by the keenest watcher."),
    Cloak => (OBFUSCATE,5,"Cloak the Gathering","cloakTheGatheringIcon",0,Action,"Extend Vanish to nearby companions. Attacking breaks concealment."),

    Seal => (BONE,1,"Seal of Abamixtra","vigorMortisIcon",1,Quick,"Order a corpse to shield you. Block up to 3 dice on the next attack."),
    Familiar => (BONE,2,"Homuncular Servant","FXsummonedIcon",1,Action,"Use remains to create a lookout. Gain 1 defense die this fight."),
    Exorcise => (BONE,4,"Baleful Exorcism","summonSoulIcon",0,Action,"Contest Willpower. A mortal or ghoul loses an action until struck."),
    Possess => (BONE,5,"Daemonic Possession","possessionIcon",0,Action,"Bind a spirit. Raised dead gain 1 Strength and 2 Brawl dice."),
    Flame => (FLAMES,1,"Lure of Flames","fireballIcon",1,Action,"Hurl aggravated fire. Each casting success gives 9 m reach."),
    Decay => (RUIN,1,"Decay","decayIcon",1,Quick,"Touch a foe’s gear. Remove 2 armour dice or 1 weapon damage die."),
    Gnarl => (RUIN,2,"Gnarl Wood","WoodBucklerIcon",1,Action,"Warp wood for 2 turns. No parry or block. Lose 1 attack die."),
    Acid => (RUIN,3,"Acidic Touch","acidicTouchIcon",1,Quick,"Sheathe weapons. Unarmed strikes deal aggravated damage this round."),
    Atrophy => (RUIN,4,"Atrophy","AtrophyIcon",1,Action,"Wither an arm on contact. Weaken attacks, parries and blocks."),
    Dust => (RUIN,5,"Turn to Dust","turnToDustIcon",1,Action,"Age a living foe. Weaken attacks and slow movement."),

    Whisper => (ANIMALISM,1,"Whispers to the Wild","feralWhispersIcon",0,Quick,"Command an animal to wait or distract a foe with vermin. Once per round."),
    Call => (ANIMALISM,2,"Call the Wild","beckoningIcon",0,Action,"Call a swarm. Foes within 10 m face +2 defense difficulty for 2 rounds."),
    Song => (ANIMALISM,3,"Song of Serenity","quellTheBeastIcon",0,Action,"Match Willpower over several turns to silence powers for 2 turns."),
    Subsume => (ANIMALISM,4,"Subsume the Spirit","subsumeSpiritIcon",0,Action,"Scout with an animal. Mark nearby foes for +2 dice on the next hit."),
    Unleash => (ANIMALISM,5,"Unleash the Beast","drawingOutTheBeastIcon",0,Action,"Pass your rage to a foe. They gain 2 attack dice but cannot defend."),
    Eyes => (PROTEAN,1,"Eyes of the Beast","eyesOfTheBeastIcon",0,Quick,"See in darkness out to 21 m. Click again to end."),
    Meld => (PROTEAN,3,"Earth Meld","earthMeldIcon",1,Action,"Sink out of reach until your next action. Can defend. Once per fight."),
    WolfForm => (PROTEAN,4,"Wolf Form","shapeOfTheBeastIcon",1,Action,"Double speed. Aggravated claws. Click again to revert for free."),
    Mist => (PROTEAN,5,"Mist Form","mistFormIcon",1,Action,"Escape a hold and run. Mundane attacks pass through until your next turn."),

    Awe => (PRESENCE,1,"Awe","aweIcon",1,Quick,"Nearby foes lose 2 dice against you until you attack them. 2 rounds."),
    Gaze => (PRESENCE,2,"Dread Gaze","dreadGazeIcon",0,Action,"Each success costs 1 attack die. At 3, a lesser foe cowers."),
    Charm => (PRESENCE,3,"Entrancement","entrancementIcon",1,Action,"A lesser foe stands down for 1–2 turns. Attacks break the spell."),
    Summon => (PRESENCE,4,"Summon","summonSoulIcon",1,Action,"Call a distant foe toward you. No strike on arrival."),
    Majesty => (PRESENCE,5,"Majesty","majestyIcon",0,Quick,"Foes test Courage to attack you. Each can falter once per fight."),
}
use Art::*;

impl Art {
    pub(in crate::gate) fn spends_will(self) -> bool {
        matches!(self, Majesty | Exorcise | Flight)
    }

    pub(in crate::gate) fn price(self) -> &'static str {
        if self.spends_will() {
            "1 Willpower"
        } else if self.cost() == 0 {
            "Free"
        } else {
            "1 blood"
        }
    }
    pub(in crate::gate) fn takes_action(self) -> bool {
        self.pace() == Pace::Action
    }
    pub(in crate::gate) fn timing(self) -> &'static str {
        if self.pace() == Pace::Action {
            "Action"
        } else {
            "Instant"
        }
    }
    pub fn learned(self, c: &Campaign) -> bool {
        let (path, dot) = self.discipline();
        c.has_dots(path) >= dot
    }
    pub(in crate::gate) fn aimed(self) -> bool {
        matches!(
            self,
            Touch
                | Invade
                | Gaze
                | Charm
                | Summon
                | Whisper
                | Song
                | Unleash
                | Exorcise
                | Flame
                | Decay
                | Gnarl
                | Atrophy
                | Dust
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Influence {
    pub art: Art,
    pub source: Person,
    pub strength: u8,
    pub rounds: u8,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Magic {
    pub wild: super::wild::Wild,
    pub mind: super::thought::Thought,
    pub rites: super::sorcery::Sorcery,
    pub influence: Option<Influence>,
    pub awe: Option<(Person, u8)>,
    pub majesty: u8,
    pub awed: bool,
    pub defiant: bool,
    pub presence: Option<bool>,
}
impl Magic {
    pub fn valid(&self) -> bool {
        self.mind.valid()
            && self.wild.valid()
            && self.rites.valid()
            && self.majesty <= 9
            && self.awe.is_none_or(|(_, r)| (1..=2).contains(&r))
            && self.influence.is_none_or(|m| {
                matches!(m.art, Gaze | Charm | Summon)
                    && (1..=3).contains(&m.strength)
                    && (1..=3).contains(&m.rounds)
            })
    }
    pub fn next_round(&mut self) {
        self.mind.next_round();
        self.wild.next_round();
        self.rites.next_round();
        if let Some((_, n)) = &mut self.awe {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.awe = None;
            }
        }
        if let Some(m) = &mut self.influence {
            m.rounds = m.rounds.saturating_sub(1);
            if m.rounds == 0 {
                self.influence = None;
            }
        }
    }
    pub fn penalty(&self, against: Person) -> u8 {
        let awe = if self.awe.is_some_and(|(p, _)| p == against) {
            2
        } else {
            0
        };
        awe.max(self.influence.map_or(0, |m| m.strength.min(2)))
    }
}
impl Unit {
    pub(in crate::gate) fn unyielding(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Ahzra
                | Kind::Resident(
                    Vaclav
                        | Mercurio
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
                )
        )
    }
    pub(in crate::gate) fn beast(&self) -> bool {
        matches!(
            self.kind,
            Kind::Resident(
                Resident::Wolf
                    | Resident::Alligator
                    | Resident::Spider
                    | Resident::SewerSpider
                    | Resident::Viper
            )
        ) || matches!(
            self.role,
            Role::Rat | Role::FeverRat | Role::Leader | Role::FeverLeader
        )
    }
    pub(in crate::gate) fn has_mind(&self) -> bool {
        use Resident::*;
        !self.beast()
            && !matches!(
                self.kind,
                Kind::Resident(
                    Corpse
                        | BoneSword
                        | BoneBow
                        | BoneGreat
                        | Maqqabah
                        | BoneWarden
                        | Wraith
                        | OldWraith
                        | Entombed
                        | Vozhd
                        | Hellhound
                        | WarBeast
                        | VileHopper
                        | BroodHopper
                        | Hopper
                )
            )
    }
    // Many original NPCs have no separate Courage or Willpower record.
    // These are encounter ratings, independent of health scaling.
    pub(in crate::gate) fn courage(&self) -> u8 {
        if self.unyielding() {
            5
        } else if self.f.vampire {
            3
        } else {
            2
        }
    }
    pub(in crate::gate) fn resolve_dots(&self) -> u8 {
        if self.unyielding() {
            8
        } else {
            (self.f.wits + self.courage()).clamp(3, 7)
        }
    }
}

/// The one who uses a power. The fight rolls for the hero, a sheet can show
/// any member.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Caster {
    pub who: Person,
    pub wits: u8,
    /// Self-Control as dice: never more than Humanity has dots, p. 112.
    pub control: Option<u8>,
    /// Mortals feel how much is left.
    pub humanity: Option<u8>,
}
/// A pool preserves the displayed attribute, ability and actual difficulty.
pub(in crate::gate) struct Pool(pub &'static str, pub u8, pub &'static str, pub u8, pub u8);
impl Pool {
    pub(super) fn dice(&self, f: Fighter, a: Art) -> u8 {
        self.dice_in(f, a, &mut ())
    }
    pub(in crate::gate) fn dice_in(&self, f: Fighter, a: Art, l: &mut impl Ledger) -> u8 {
        let base = [(self.0, self.1), (self.2, self.3)];
        f.geared_in(&base, focus(f, a.discipline().0), l)
    }
    pub(super) fn source(&self, f: Fighter, a: Art) -> String {
        dice::pool(
            f,
            with_focus(
                format!("{} {} + {} {}", self.0, self.1, self.2, self.3),
                focus(f, a.discipline().0),
            ),
            false,
        )
    }
}

impl Gate {
    /// Every foe the leader sees within some metres.
    pub(in crate::gate) fn visible_foes(&self, h: &Handle, metres: f32) -> Vec<usize> {
        (self.team()..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.alive()
                    && u.engaged
                    && !u.dormant()
                    && !u.unseen()
                    && self.hud.views.visible.get(i) == Some(&true)
                    && distance(u.at, self.hero().at) <= metres * METRE
                    && self.map.sight(h, self.hero().at, u.at)
            })
            .collect()
    }
    pub(in crate::gate) fn caster(&self) -> Caster {
        Caster {
            who: self.campaign.party.lead,
            wits: self.hero().f.wits,
            control: self.campaign.vitae().map(|v| v.control.min(v.humanity)),
            humanity: self.campaign.vitae().map(|v| v.humanity),
        }
    }
    fn presence_pool(&self, art: Art, to: Option<usize>) -> Option<Pool> {
        self.pool_by(self.caster(), art, to)
    }
    pub(in crate::gate) fn pool_by(&self, by: Caster, art: Art, to: Option<usize>) -> Option<Pool> {
        use Person::*;
        let who = by.who;
        // Adapted social traits for party sheets with only combat attributes.
        let charisma = match who {
            Lily => 4,
            Erik | Samuel => 2,
            _ => 3,
        };
        let fear = if matches!(who, Christof | Pink | Wilhem | Erik) {
            3
        } else {
            2
        };
        let u = to.and_then(|i| self.units.get(i));
        let mortal = u.is_some_and(Unit::mortal_vessel);
        let facing = |n| humanity::facing(n, by.humanity, mortal);
        Some(match art {
            Awe => Pool(
                "Charisma",
                charisma,
                "Performance",
                if who == Lily { 4 } else { 2 },
                7,
            ),
            Gaze => Pool(
                "Charisma",
                charisma,
                "Intimidation",
                fear,
                facing((u?.f.wits + u?.courage()).clamp(3, 10)),
            ),
            Charm => Pool(
                "Appearance",
                if who == Lily { 4 } else { 3 },
                "Empathy",
                if matches!(who, Serena | Lily) { 3 } else { 2 },
                facing(u?.resolve_dots()),
            ),
            Summon => Pool(
                "Charisma",
                charisma,
                "Subterfuge",
                if matches!(who, Pink | Lily | Samuel) {
                    3
                } else {
                    2
                },
                facing(match u?.condition.powers.magic.presence {
                    Some(true) => 4,
                    Some(false) => 8,
                    None => 7,
                }),
            ),
            Majesty => Pool("Charisma", charisma, "Intimidation", fear, 0),
            _ => {
                return self
                    .wild_pool(by, art, to)
                    .or_else(|| self.rite_pool(by, art))
                    .or_else(|| self.thought_pool(by, art, to));
            }
        })
    }

    pub(in crate::gate) fn art_lit(&self, a: Art) -> bool {
        let m = &self.hero().condition.powers.magic;
        match a {
            Majesty => m.majesty > 0,
            Flight => m.mind.sight > 0,
            Mask => m.mind.mask > 0,
            Vanish | Cloak => m.mind.shelter() || m.mind.fade > 0,
            Seal => m.rites.ward > 0,
            Familiar => m.rites.familiar,
            Possess => m.rites.possessed,
            Acid => m.rites.acid,
            Eyes => self.campaign.vitae().is_some_and(|v| v.eyes),
            WolfForm => m.wild.in_form(),
            Mist | Meld => m.wild.shelter == Some(a),
            Awe => self.units.iter().skip(self.team()).any(|u| {
                u.alive()
                    && u.condition
                        .powers
                        .magic
                        .awe
                        .is_some_and(|(p, _)| p == self.campaign.party.lead)
            }),
            _ => false,
        }
    }
    pub(in crate::gate) fn art_reason(&self, a: Art, v: Vitae) -> Option<&'static str> {
        if !a.learned(&self.campaign) {
            return Some("Requires training.");
        }
        if a == Eyes && self.phase != Phase::React && !self.late_action() {
            return None;
        }
        if a == WolfForm && self.hero().wild().in_form() && self.phase == Phase::Player {
            return None;
        }
        let react = a == Meld
            && self.phase == Phase::React
            && !self.hero().acted
            && self.rules.guard_step == 0
            && self.rules.extra.is_none();
        if !react
            && (self.phase != Phase::Player
                || !self.action_free()
                || self.late_action()
                || self.rules.surprise.is_some())
        {
            return Some(self.too_late());
        }
        let m = &self.hero().condition.powers.magic;
        if a.aimed() && self.focus_foe().is_none() {
            return Some("Select a visible foe.");
        }
        if a.aimed() && a.discipline().0 == training::PRESENCE {
            let Some(k) = self.focus_foe() else {
                return Some("Select a visible foe.");
            };
            let u = &self.units[k];

            let t = &u.condition.powers.magic;
            if !u.has_mind() {
                return Some("No human mind to sway.");
            }
            if t.influence.is_some() {
                return Some("Already under an influence.");
            }
            if matches!(a, Charm | Summon) && t.defiant {
                return Some("Already resisted control.");
            }
            if a == Summon && (self.range(k) < TOUCH * METRE || self.bound(k) || u.condition.prone)
            {
                return Some("Select a distant, mobile foe.");
            }
        }
        match a {
            Awe if m.awed => Some("Once per fight."),
            Majesty if m.majesty > 0 => Some("Already active."),
            _ if a.spends_will() && (self.rules.spent || self.campaign.willpower == 0) => {
                Some("Requires available Willpower.")
            }
            _ if v.pool < a.cost() => Some("No blood left."),
            _ if v.allowance() < a.cost() => Some("Blood limit reached this turn."),
            _ => self
                .wild_reason(a)
                .or_else(|| self.rite_reason(a))
                .or_else(|| self.mental_reason(a)),
        }
    }
    /// Compact cards identify the actual target before the click. Only
    /// inspect a target that the party can still see. Alt keeps the full roll.
    pub(in crate::gate) fn aimed_glance(
        &self,
        p: Power,
        blocked: Option<&str>,
    ) -> Option<Vec<String>> {
        let (cost, timing, desc) = match p {
            Power::Soul => ("Free", "Instant", "Add 1 or 2 dice to the next attack."),
            Power::Art(a) if a.aimed() => (a.price(), a.timing(), a.hint()),
            _ => return None,
        };
        let target = self
            .focus_foe()
            .map(|i| {
                format!(
                    "{}   {:.1} m   /   ",
                    self.units[i].name(),
                    self.range(i) / METRE
                )
            })
            .unwrap_or_default();
        let first = format!("{target}{cost}   /   {timing}");
        let second = if let Some(reason) = blocked {
            reason.to_owned()
        } else if p == Power::Art(Flame) {
            let n = self.casting_level(Flame);
            let (harm, _) = Self::flame_scale(n);
            let cycle = if self.campaign.has_dots(training::FLAMES) > 1 {
                if self.new_screen() {
                    "   /   Right-click for levels"
                } else if self.settings.locked {
                    "   /   Right-click rank"
                } else {
                    "   /   Right-click in Powers"
                }
            } else {
                ""
            };
            let kind = self
                .focus_foe()
                .map_or(Damage::Aggravated, |k| Self::burn_type(self.units[k].f))
                .label();
            format!("{harm} {kind}   /   Difficulty {}{cycle}", 3 + n)
        } else if let Power::Art(Charm | Summon | Gaze) = p
            && self.focus_foe().is_some_and(|k| self.units[k].unyielding())
        {
            "Resists control. Loses attack dice instead.".to_owned()
        } else {
            desc.to_owned()
        };
        Some(vec![first, second])
    }
    pub(in crate::gate) fn art_tip(&self, a: Art) -> Vec<String> {
        if a == WolfForm && self.hero().wild().in_form() {
            return vec!["End Wolf Form   /   Free".into()];
        }
        let price = a.price();
        let timing = a.timing();
        let path = a.discipline().0;
        let dot = self.casting_level(a);
        let mut lines = vec![
            format!(
                "{} {dot}   /   {price}   /   {timing}",
                training::lesson_name(path)
            ),
            a.hint().into(),
        ];
        let target = self.focus_foe().filter(|_| a.aimed());
        if let Some(i) = target {
            let u = &self.units[i];
            let target = format!("{}   /   {:.1} m", u.name(), self.range(i) / METRE);
            lines.push(
                if u.unyielding() && a.discipline().0 == training::PRESENCE {
                    format!("{target}   /   Resists control, loses dice")
                } else {
                    target
                },
            );
        }
        if matches!(path, training::FLAMES | training::RUIN) {
            lines.push(format!(
                "{}   /   Difficulty {}",
                with_focus("Willpower 6".into(), focus(self.profile(HERO), path)),
                3 + dot
            ));
            if a == Flame {
                let (n, d) = Self::flame_scale(dot);
                let kind = target
                    .map_or(Damage::Aggravated, |i| Self::burn_type(self.units[i].f))
                    .label();
                lines.push(format!("{n} {kind}   /   Fortitude at {d}"));
                if self.campaign.has_dots(training::FLAMES) > 1 {
                    lines.push(
                        if self.new_screen() {
                            "Right-click to change level"
                        } else if self.settings.locked {
                            "Right-click to change rank"
                        } else {
                            "Right-click in Powers to change rank"
                        }
                        .into(),
                    );
                }
            }
        }
        if a == Song
            && let Some(i) = target
        {
            let u = &self.units[i];
            lines.push(format!("Calm {} of {}", u.wild().calm, u.resolve_dots()));
        }
        let f = self.profile(HERO);
        if a == Exorcise {
            lines.push(format!(
                "{}   /   Difficulty 6",
                with_focus("Willpower 6".into(), focus(f, path))
            ));
        } else if let Some(p) = self.presence_pool(a, target)
            && p.4 > 0
        {
            lines.push(format!("{}   /   Difficulty {}", p.source(f, a), p.4));
        }
        if let Some(why) = self.blood_reason(Power::Art(a)) {
            lines.push(why.into());
        }
        lines
    }
    pub(in crate::gate) fn spend_art_action(&mut self) {
        self.units[HERO].acted = true;
        self.remaining = 0.;
        self.armed = None;
    }

    /// What the place itself forbids, after `blood_reason` has agreed.
    pub(in crate::gate) fn spot_reason(&self, h: &Handle, p: Power) -> Option<&'static str> {
        let clear = || {
            self.focus_foe()
                .is_some_and(|k| self.map.sight(h, self.hero().at, self.units[k].at))
        };
        let Power::Art(a) = p else {
            return (p == Power::Soul && !clear()).then_some("No clear view.");
        };
        if a.aimed() {
            return (!clear()).then_some("Select a foe in clear view.");
        }
        self.around_reason(p, &self.around(h))
    }
    /// Looks around the leader once, for all powers that need no aim.
    pub(in crate::gate) fn around(&self, h: &Handle) -> Around {
        Around {
            foes: self.visible_foes(h, AROUND),
            remains: self.visible_remains(h),
        }
    }
    /// What such a power misses here.
    pub(in crate::gate) fn around_reason(&self, p: Power, near: &Around) -> Option<&'static str> {
        let nobody = |mind: bool| {
            let mut all = near.foes.iter().filter_map(|&i| self.units.get(i));
            !all.any(|u| !mind || u.has_mind())
        };
        match p {
            Power::Hordes if !near.remains => Some("No visible body in reach."),
            Power::Art(Seal | Familiar) if !near.remains => {
                Some("No visible remains within six metres.")
            }
            Power::Art(Call | Subsume | Vanish | Cloak) if nobody(false) => {
                Some("No visible foes within 10 m.")
            }
            Power::Art(Awe | Majesty) if nobody(true) => Some("No susceptible foe within 10 m."),
            _ => None,
        }
    }

    pub(in crate::gate) fn use_art(&mut self, h: &Handle, a: Art) {
        let to = self.focus_foe().filter(|_| a.aimed());
        if let Some(why) = self.spot_reason(h, Power::Art(a)) {
            self.note = why.into();
            return;
        }
        if a == WolfForm && self.hero().wild().in_form() {
            self.cast_shape(a);
            return;
        }
        let visible = self.visible_foes(h, AROUND);
        if a.cost() > 0
            && !self
                .campaign
                .journey
                .vitae
                .as_mut()
                .is_some_and(|v| v.pay(a.cost()))
        {
            return;
        }
        if a.spends_will() {
            self.campaign.willpower -= 1;
            self.rules.spent = true;
        }
        if a.pace() == Pace::Action {
            self.spend_art_action();
        }
        if matches!(
            a,
            Flame | Decay | Gnarl | Atrophy | Dust | Call | Gaze | Exorcise
        ) {
            self.notice_caster(&visible);
        }
        match a.discipline().0 {
            training::ANIMALISM => return self.cast_wild(a, to, &visible),
            training::PROTEAN => return self.cast_shape(a),
            training::BONE => return self.cast_bone(a, to),
            training::AUSPEX | training::OBFUSCATE => return self.send_thought(h, a, to, &visible),
            training::FLAMES | training::RUIN => return self.cast_tome(h, a, to),
            _ => (),
        }
        let Some(pool) = self.presence_pool(a, to) else {
            return;
        };
        if a == Majesty {
            self.units[HERO].condition.powers.magic.majesty = (pool.1 + pool.3).min(9);
            self.power_cue(Power::Art(a), None, true);
            self.message("Majesty   /   1 Willpower   /   Foes must face your gaze");
            return;
        }
        let f = self.profile(HERO);
        let r = self.wp_roll(pool.dice(f, a), pool.4);
        let s = r.successes;
        let p = self.campaign.party.lead;
        let effect = if a == Awe {
            self.units[HERO].condition.powers.magic.awed = true;
            let mut candidates: Vec<_> = visible
                .into_iter()
                .filter(|&i| self.units[i].has_mind())
                .collect();
            candidates.sort_by_key(|&i| self.units[i].resolve_dots());
            let n = candidates
                .len()
                .min([0, 1, 2, 6, 20, usize::MAX][usize::from(s.min(5))]);
            for i in candidates.into_iter().take(n) {
                let t = &mut self.units[i].condition.powers.magic;
                t.awe = Some((p, 2));
                t.presence = Some(true);
                self.mark_recipient(i, a);
            }
            if n == 0 {
                "No effect".into()
            } else {
                format!("{n} awed   /   −2 attack dice against {}", p.name())
            }
        } else {
            let k = to.expect("checked targeted art");
            let u = &mut self.units[k];
            let name = u.name().to_owned();
            let hard = !u.unyielding() && !u.condition.powers.magic.defiant;
            let m = &mut u.condition.powers.magic;
            m.presence = Some(s > 0);
            if s == 0 {
                format!("{name} resisted")
            } else {
                let strength = if hard { s.min(3) } else { s.min(2) };
                let rounds = u8::from(u.acted) + 1 + u8::from(hard && a == Charm && s >= 3);
                let art = if hard { a } else { Gaze };
                m.influence = Some(Influence {
                    art,
                    source: p,
                    strength,
                    rounds,
                });
                match art {
                    Charm => format!("{name} stands down until hurt"),
                    Summon => format!("{name} must approach {}", p.name()),
                    _ if strength == 3 => format!("{name} cowers"),
                    _ => format!("{name}   /   −{strength} attack dice"),
                }
            }
        };
        self.art_result(a, &pool, &r, &effect);
    }
    pub(in crate::gate) fn art_result(&mut self, a: Art, pool: &Pool, r: &Roll, effect: &str) {
        let to = self.focus_foe().filter(|_| a.aimed());
        self.power_cue(Power::Art(a), to, r.successes > 0);
        self.note = format!("{}   /   {effect}", a.label());
        self.record_test(
            HERO,
            a.label(),
            r,
            pool.4,
            pool.source(self.profile(HERO), a),
            effect,
        );
        self.trace(format!(
            "{}   /   {}   /   {}   /   {effect}",
            self.hero().name(),
            a.label(),
            dice::action(r, pool.4)
        ));
    }

    pub(in crate::gate) fn break_truce(&mut self, who: usize, to: usize) {
        let Some(p) = self.units[who].person else {
            return;
        };
        let m = &mut self.units[to].condition.powers.magic;
        if m.awe.is_some_and(|(source, _)| source == p) {
            m.awe = None;
        }
        if m.influence.is_some_and(|v| v.art == Charm) {
            m.influence = None;
            m.defiant = true;
            self.log(format!(
                "{}   /   Entrancement broken",
                self.units[to].name()
            ));
        }
    }

    /// A command that takes the whole turn. Majesty asks for a roll instead.
    pub(in crate::gate) fn commanded(&self, who: usize) -> bool {
        let u = &self.units[who];
        u.wild().obey
            || u.has_mind()
                && self.rules.grip.is_none_or(|g| g.foe != who)
                && u.condition
                    .powers
                    .magic
                    .influence
                    .is_some_and(|v| matches!(v.art, Charm | Summon) || v.strength >= 3)
    }

    /// Run once, at the creature's own decision. A hard interruption cannot
    /// be chained by several party members or turn into an extra attack.
    pub(in crate::gate) fn influenced(&mut self, h: &Handle, who: usize) -> bool {
        let u = &self.units[who];
        if u.wild().obey {
            let unit = &mut self.units[who];
            unit.wild_mut().obey = false;
            unit.condition.powers.magic.defiant = true;
            self.message(format!(
                "{} waits   /   Whispers to the Wild",
                self.units[who].name()
            ));
            self.pass_enemy();
            return true;
        }
        if !u.has_mind() || self.rules.grip.is_some_and(|g| g.foe == who) {
            return false;
        }
        let name = u.name().to_owned();
        if let Some(v) = u.condition.powers.magic.influence
            && (matches!(v.art, Charm | Summon) || v.strength >= 3)
        {
            let m = &mut self.units[who].condition.powers.magic;
            m.defiant = true;
            if v.art != Charm {
                m.influence = None;
            }
            if v.art == Summon {
                let at = self.units[who].at;
                let caster = self
                    .units
                    .iter()
                    .take(self.team())
                    .find(|u| u.alive() && u.person == Some(v.source))
                    .map(|u| u.at);
                if let Some(pos) = caster
                    && self.map.sight(h, at, pos)
                    && !self.units[who].condition.prone
                {
                    let d = distance(at, pos);
                    let amount = (1. - 1.25 * METRE / d.max(1.)).clamp(0., 1.);
                    let dest = std::array::from_fn(|i| at[i] + (pos[i] - at[i]) * amount);
                    if amount > 0. && self.walk_to(h, who, dest, Goal::Circle) {
                        self.message(format!("{name} follows the summons"));
                        return true;
                    }
                }
            }
            self.message(format!("{name} hesitates   /   {}", v.art.label()));
            self.pass_enemy();
            return true;
        }
        let diff = self.hero().condition.powers.magic.majesty;
        if diff > 0 && !u.condition.powers.magic.defiant && self.map.sight(h, u.at, self.hero().at)
        {
            let courage = u.courage();
            let r = self.action_roll(who, courage, diff);
            let held = r.successes == 0;
            self.record_test(
                who,
                "Majesty",
                &r,
                diff,
                format!("Courage {courage}"),
                if held { "Falters" } else { "Resists" },
            );
            if held {
                self.units[who].condition.powers.magic.defiant = true;
                if self.units[who].unyielding() {
                    self.units[who].condition.powers.magic.awe =
                        Some((self.campaign.party.lead, 1));
                } else {
                    self.pass_enemy();
                    return true;
                }
            }
        }
        false
    }
}
