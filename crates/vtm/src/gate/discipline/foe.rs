//! Enemy decisions use the same actor, condition and round as the party.
//! A Discipline replaces an attack unless it is a physical activation.
//! No second cast after a reaction, an interrupt or a save and reload.
use super::*;
use Resident::*;

mod cast;
mod tactics_ai;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) enum Gift {
    Read,
    Rigor,
    Call,
    Command,
    Fear,
    Awe,
    Gaze,
    Maw,
    Skin,
    Flame,
    Theft,
    Shape,
    Bone,
    Rage,
    Speed,
    Might,
    Endurance,
    Wisp,
    Cold,
    Shadow,
}
use Gift::*;

impl Gift {
    pub fn label(self) -> &'static str {
        match self {
            Read => "Read the Soul",
            Rigor => "Rigor Mortis",
            Call => "Call the Wild",
            Command => "Command",
            Fear => "Dread Gaze",
            Awe => "Awe",
            Gaze => "Enchanting Gaze",
            Maw => "Typhonic Maw",
            Skin => "Serpent’s Flesh",
            Flame => "Lure of Flames",
            Theft => "Theft of Vitae",
            Shape => "Wolf Form",
            Bone => "Rend the Osseous Frame",
            Rage => "Unleash the Beast",
            Speed => "Celerity",
            Might => "Potence",
            Endurance => "Fortitude",
            Wisp => "Summon Wisp",
            Cold => "Algor Mortis",
            Shadow => "Shadow Play",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Read => Power::Soul.icon(),
            Rigor => "vigorMortisIcon",
            Call => "beckoningIcon",
            Command => "commandIcon",
            Fear => "dreadGazeIcon",
            Awe => "aweIcon",
            Gaze => "EyesOfTheSerpentIcon",
            Maw => "TongueOfTheAspIcon",
            Skin => "skinOfTheAdderIcon",
            Flame => "fireballIcon",
            Theft => "theftOfVitaeIcon",
            Shape => "shapeOfTheBeastIcon",
            Bone => "AtrophyIcon",
            Rage => "drawingOutTheBeastIcon",
            Speed => Power::Celerity.icon(),
            Might => Power::Potence.icon(),
            Endurance => Power::Fortitude.icon(),
            Wisp => "summonSoulIcon",
            Cold => "vigorMortisIcon",
            Shadow => "walkTheAbyssIcon",
        }
    }
    pub fn rank(self, actor: &Unit) -> Rank {
        let (name, dots, tip) = match self {
            Rigor => (
                "Grave’s Decay",
                2,
                "Rigor Mortis binds movement and blood. Willpower breaks it.",
            ),
            Call => ("Animalism", 2, "A swarm makes dodging or parrying harder."),
            Rage => (
                "Animalism",
                5,
                "Unleash the Beast trades defense for aggression.",
            ),
            Command => (
                "Dominate",
                1,
                "An order requires eye contact and blood at least as strong as yours.",
            ),
            Fear => (
                "Presence",
                2,
                "Dread Gaze costs attack dice. Use Willpower to resist.",
            ),
            Awe => (
                "Presence",
                1,
                "Awe reduces attacks until you resist or the effect ends.",
            ),
            Gaze => (
                "Serpentis",
                1,
                "Enchanting Gaze ends on danger or a successful act of will.",
            ),
            Maw => ("Serpentis", 2, "Typhonic Maw inflicts aggravated wounds."),
            Skin => (
                "Serpentis",
                3,
                "Serpent’s Flesh protects even against claws. Fire still burns.",
            ),
            Flame => (
                "Lure of Flames",
                actor.flame_rank(),
                "An aimed burst of fire. Only Fortitude can soak it.",
            ),
            Theft => (
                "Path of Blood",
                4,
                "Steals up to two blood within 15 m. Break line of sight.",
            ),
            Shape => ("Protean", 4, "Wolf Form grants speed and aggravated claws."),
            Bone => (
                "Vicissitude",
                3,
                "Strength and Body Crafts shape bone weapons.",
            ),
            Wisp => (
                "Path of Haunting",
                2,
                "A ghost light distracts for one exchange. Willpower can resist.",
            ),
            Cold => (
                "Corpse in the Monster",
                2,
                "Ignore wound penalties for two rounds. Deathly cold dulls the pain.",
            ),
            Shadow => (
                "Obtenebration",
                1,
                "Shadow Play adds 1 difficulty to ranged attacks. Close to melee.",
            ),
            _ => return (self.label(), self.icon(), 1, "Physical Discipline"),
        };
        (name, self.icon(), dots, tip)
    }
    fn quick(self) -> bool {
        matches!(self, Maw | Skin | Might | Speed | Endurance | Cold | Shadow)
    }
    fn cost(self) -> u8 {
        u8::from(!matches!(
            self,
            Read | Rigor | Fear | Gaze | Call | Command | Rage | Cold
        ))
    }
    fn control(self) -> bool {
        matches!(
            self,
            Command | Rigor | Gaze | Awe | Fear | Call | Rage | Wisp
        )
    }
    fn flag(self) -> u32 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Spell {
    pub art: Gift,
    pub dice: u8,
    pub left: u8,
}
impl Spell {
    pub fn root(self) -> bool {
        matches!(self.art, Rigor | Command | Gaze)
    }
    pub fn effect(self) -> &'static str {
        match self.art {
            Rigor => "No movement or blood. Willpower breaks the spell.",
            Wisp => "+1 difficulty on the next exchange. Combat breaks the trance.",
            Command => "Cannot move. Use Willpower or take a stationary action.",
            Gaze => "Cannot move. Danger breaks the gaze.",
            Call => "Harder to defend. Willpower disperses the distraction.",
            Rage => "Extra attack dice, harder defense. Willpower restores control.",
            _ => "Fewer attack dice. Use Willpower to resist.",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Hostile {
    pub spell: Option<Spell>,
    pub protection: u8,
    pub gaze_faced: bool,
    pub scales: u8,
    pub cold: u8,
    pub fangs: bool,
    pub used: Vec<Gift>,
    pub paid: bool,
    pub cast: bool,
    pub iron: bool,
    pub precision: u8,
    pub bone: u8,
    /// Round of its last fire.
    pub burnt: u32,
    /// Its shadows are gone for this fight.
    pub torn: bool,
}
impl Hostile {
    pub fn valid(&self) -> bool {
        let mut flags = 0;
        self.used.len() <= 10
            && self.used.iter().all(|a| {
                let new = flags & a.flag() == 0;
                flags |= a.flag();
                new
            })
            && (!self.fangs || self.paid && self.raised(Maw))
            && self.protection <= 3
            && self.cold <= 2
            && (self.cold == 0 || self.raised(Cold))
            && self.scales <= 2
            && (self.scales == 0 || self.raised(Skin))
            && self.precision <= 2
            && self.bone <= 2
            && self.spell.is_none_or(|s| {
                s.art.control() && (1..=2).contains(&s.dice) && (1..=2).contains(&s.left)
            })
    }
    pub fn next_round(&mut self) {
        self.paid = false;
        self.cast = false;
        self.iron = false;
        self.fangs = false;
        self.scales = self.scales.saturating_sub(1);
        self.cold = self.cold.saturating_sub(1);
        self.protection = self.protection.saturating_sub(1);
        if let Some(s) = &mut self.spell {
            s.left = s.left.saturating_sub(1);
            if s.left == 0 {
                self.spell = None;
            }
        }
    }
    pub fn bound(&self) -> bool {
        self.spell.is_some_and(Spell::root)
    }
    pub fn locked(&self) -> bool {
        self.spell.is_some_and(|s| s.art == Rigor)
    }
    pub fn threatens(&self) -> bool {
        self.spell.is_some_and(|s| s.art == Gaze)
    }
    /// A spent activation is remembered after its visible effect ends.
    /// The Maw is one attack, scales last two rounds, Wolf Form is a scene.
    pub fn active(&self, a: Gift) -> bool {
        match a {
            Maw => self.fangs,
            Skin => self.scales > 0,
            Cold => self.cold > 0,
            Shadow => self.raised(a) && !self.torn,
            _ => self.raised(a),
        }
    }
    pub fn raised(&self, a: Gift) -> bool {
        self.used.contains(&a)
    }
    pub fn defense(&self) -> u8 {
        self.spell
            .filter(|s| matches!(s.art, Call | Rage))
            .map_or(0, |s| s.dice)
    }
    pub fn modify(&self, f: &mut Fighter) {
        f.mods.active_fortitude |= self.iron;
        f.mods.ignore_pain |= self.cold > 0;
        if let Some(s) = self.spell {
            match s.art {
                Rage => f.mods.add(Cause::Inspired, s.dice),
                Wisp => f.mods.add(Cause::Lights, 1),
                Fear | Awe | Rigor => f.mods.add(Cause::Fear, s.dice),
                _ => (),
            }
        }
        f.mods.add(Cause::Precision, self.precision);
        if self.active(Maw) || self.raised(Shape) {
            f.weapon = Weapon::Feral;
            f.damage = f.strength + u8::from(self.raised(Shape));
            f.shield = false;
            f.mods.add(Cause::Jaws, self.active(Maw).into());
        }
        if self.bone > 0 {
            f.shift(Cause::Bones, self.bone as i8);
        }
        f.mods.serpent_skin = self.active(Skin);
        f.mods.shadow_play = self.active(Shadow);
    }
}

impl Unit {
    pub(in crate::gate) fn hostile(&self) -> &Hostile {
        &self.condition.powers.hostile
    }
    pub(in crate::gate) fn hostile_mut(&mut self) -> &mut Hostile {
        &mut self.condition.powers.hostile
    }

    // Source families from misc/AI/*.nai. Redemption rates individual
    // moves. Use the book's dot for the actual move, not the AI weight.
    pub(in crate::gate) fn gifts(&self) -> &'static [Gift] {
        let Kind::Resident(r) = self.kind else {
            return &[];
        };
        match r {
            Archivist | Curator | Adept => &[Read],
            Cantor | Buried => &[Rigor],
            Mercurio => &[Rigor, Call, Read],
            Stalker | DockSabbat | Warden | Stowaway | SewerLauncher | Ravager | Whisper => &[Call],
            Vaclav | Underprince | StowawayElder => &[Call, Rage],
            Magus => &[Flame, Command],
            Apprentice | Sorcerer | Virstania | Regent | Etrius => &[Flame],
            Ardan => &[Flame, Command],
            // Lasombra retainers can learn their master's first dot
            // (DA20 p.400). Use V20 p.188's ranged cover in combat.
            BowGhoul | SwordGhoul | GreatGhoul | AxeGhoul => &[Shadow],
            // The flesh of a revenant family is no longer quite human.
            RevenantGuard => &[Bone],
            TzimFledgling | TzimNeonate => &[Call],
            TzimElder => &[Bone, Call],
            Wraith | OldWraith | Entombed => &[Fear],
            Vukodlak => &[Theft, Rage],
            Cultist if self.key.is_multiple_of(4) => &[Gaze, Skin],
            Cultist => &[Gaze],
            SerpentGun | SerpentFire | Grenadier | Harpoon => &[Skin, Gaze],
            SerpentBlade => &[Maw],
            Lucretia => &[Gaze, Maw, Skin],
            Cobra => &[Skin],
            GioBat | GioFist | GioStake => &[Command],
            GioPipe | GioSaw => &[Cold],
            GioRevolver | GioRifle => &[Wisp],
            GioAuto | GioRocket => &[Rigor],
            VenShot | VenBat | VenPipe => &[Awe],
            VenFire | VenPistol | VenSaw => &[Fear],
            ModernOrsi => &[Fear, Shape],
            _ => &[],
        }
    }
    pub(in crate::gate) fn flame_rank(&self) -> u8 {
        match self.kind {
            Kind::Resident(Ardan | Sorcerer | Virstania | Regent) => 2,
            Kind::Resident(Etrius) => 3,
            _ => 1,
        }
    }
    fn sorcerer_generation(&self) -> u8 {
        match self.kind {
            Kind::Resident(Ardan) => 7,
            Kind::Resident(GioBat | GioPipe | GioFist | GioRevolver | GioStake) => 8,
            _ => 10,
        }
    }
    pub(in crate::gate) fn add_specialties(&self, rows: &mut Vec<Rank>) {
        for &g in self.gifts() {
            if g == Read {
                continue;
            }
            let r = g.rank(self);
            if let Some(old) = rows.iter_mut().find(|old| old.0 == r.0) {
                if old.2 < r.2 {
                    *old = r;
                }
            } else {
                rows.push(r);
            }
        }
    }
}
