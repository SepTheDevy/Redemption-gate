//! Same signal for the same power on either side. The first name is the
//! original NDD discipline (including the installed cast sound). The other
//! names are NPD particle definitions from the player's copy of the game.
use super::{Art, Gift, Power};
use crate::scene3d::atmosphere::magic::Nature;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Mantle,
    Hands,
    Circle,
    Gaze,
    Veil,
    Rush,
    Arise,
    Fire,
    Drain,
    Thaw,
}
use Shape::*;

#[derive(Clone, Copy)]
pub(super) struct Style {
    pub source: &'static [u8],
    pub pad: &'static [u8],
    pub cloud: &'static [u8],
    pub tone: u32,
    pub shape: Shape,
}
macro_rules! cues {
    ($($tag:ident => ($origin:literal,$pad:literal,$cloud:literal,$tone:literal,$shape:ident)),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub(in crate::gate) enum Sign { $($tag),+ }
        impl Sign {
            pub(super) const ALL:&[Self]=&[$(Self::$tag),+];
            pub(super) fn style(self)->Style {
                match self { $(Self::$tag=>Style{
                    source:$origin.as_bytes(), pad:$pad.as_bytes(), cloud:$cloud.as_bytes(),
                    tone:$tone, shape:$shape
                }),+ }
            }
        }
    }
}

cues! {
    Mend => ("BloodHealing","ankhsPadRed","redMagic",0xe63544,Mantle),
    Might => ("Potence","sawToothBlue","ringTower",0x82a8ff,Hands),
    Vigor => ("BloodStrength","dexterityPadRed","redMagic",0xe85547,Hands),
    Speed => ("Celerity","dexterityPadBlue","blueMagic",0x74bfff,Rush),
    Iron => ("Fortitude","sawToothBlue","invshockwave",0xbad6fd,Mantle),
    Sense => ("HeightenedSenses","ringOfEyesBlue","blueMagic",0x67c7eb,Gaze),
    Read => ("AuraPerception","ringOfEyesBlue","blueMagic",0x7fbce8,Gaze),
    Touch => ("SpiritsTouch","rosettePad","blueMagic",0x86b9ff,Mantle),
    Mind => ("Mesmerize","ankhs2PadYellow","yellowMagic",0xffca74,Gaze),
    Flight => ("PsychicProjection","ankhsPad","blueMagic",0xadeaff,Mantle),
    Quiet => ("CloakOfShadows","rosettePad","blackMagic",0x7384b3,Veil),
    Hide => ("CloakOfShadows","dexterityPadBlue","whiteMist",0x7a86ac,Veil),
    Mask => ("Mask1000Faces","ringOfEyesGreen","greenMagic",0x73c5ad,Gaze),
    Vanish => ("CloakOfShadows","rosettePad","blackMagic",0x787bad,Veil),
    Cloak => ("CloakTheGathering","rosettePadYellow","yellowMagic",0xbba979,Veil),
    Reveal => ("TrueSight","ankhsPad","whiteMist",0xa2c8e8,Arise),
    Awe => ("Awe","ringOfEyesYellow","yellowMagic",0xffcb65,Circle),
    Dread => ("DreadGaze","ringOfEyesRed","redMagic",0xff3746,Gaze),
    Charm => ("Entrancement","ringOfEyesBlue","blueMagic",0x9caaff,Gaze),
    Summon => ("Beckoning","ankhsPadYellow","yellowMagic",0xf1c468,Gaze),
    Crown => ("Majesty","rosettePadYellow","yellowMagic",0xffca56,Circle),
    Whisper => ("FeralWhispers","ringOfWolvesYellow","yellowMagic",0xffc475,Gaze),
    Call => ("Beckoning","ringOfWolvesYellow","yellowMagic",0xdcb361,Circle),
    Calm => ("QuellBeast","ringOfWolvesBlue","blueMagic",0x88afee,Gaze),
    Borrow => ("SubsumeTheSpirit","ringOfWolvesRed","yellowMagic",0xe5a34d,Circle),
    Rage => ("DrawingOutBeast","ringOfWolvesRed","redMagic",0xf85726,Gaze),
    Eyes => ("EyesOfTheBeast","ringOfWolvesRed","redMagic",0xf9492e,Gaze),
    Claws => ("FeralClaws","thornedRingRed","redMagic",0xe24935,Hands),
    Earth => ("EarthMeld","thornedRingYellow","dust",0xc39760,Veil),
    Wolf => ("ShapeOfTheBeast","ringOfWolvesRed","whiteMist",0xe88448,Arise),
    Mist => ("MistForm","rosettePadGreen","greenMist",0x99dbb8,Veil),
    Seal => ("VigorMortis","ringOfSkullsBlue","coldMist",0x9dcbee,Mantle),
    Servant => ("SummonSoul","swirlingSkullsBlue","blueMagic",0x83a8ff,Arise),
    Hordes => ("ShamblingHordes","ringOfSkullsBlue","blackMagic",0x8e9ae9,Arise),
    Exile => ("SummonSoul","swirlingSkullsYellow","invshockwave_y",0xdbb57f,Gaze),
    Possess => ("Possession","ankhs2PadYellow","yellowMagic",0xfed675,Circle),
    Flame => ("Fireball","flamePadRed","fireballSmall",0xff8939,Fire),
    Decay => ("Decay","swirlingSkullsYellow","invshockwave_y",0xc8b14d,Hands),
    Warp => ("Decay","thornedRingGreen","greenMagic",0xb4ca78,Hands),
    Acid => ("AcidicTouch","thornedRingGreen","greenMagic",0x98ed53,Hands),
    Atrophy => ("Atrophy","swirlingSkullsYellow","invshockwave_y",0xc9a750,Hands),
    Dust => ("TurnToDust","swirlingSkullsRed","dust",0xd28f58,Hands),
    Command => ("Command","rosettePadYellow","yellowMagic",0xf9c460,Gaze),
    Coil => ("EyesOfTheSerpent","ringOfSerpentsGreen","greenMagic",0x8ce853,Gaze),
    Maw => ("TongueOfTheAsp","ringOfSerpentsRed","greenMagic",0xbade66,Hands),
    Skin => ("SkinOfTheAdder","ringOfSerpentsGreen","greenMagic",0x81d95b,Mantle),
    Steal => ("TheftOfVitae","ankhsPadRed","bloodstream",0xf82e37,Drain),
    Bone => ("Atrophy","swirlingSkullsRed","redMagic",0xd55147,Gaze),
    Wisp => ("TheHaunting","ringOfSkullsBlue","blueMagic",0x85e2ef,Gaze),
    Shadow => ("WalkTheAbyss","ringOfEyesBlue","blackMagic",0x534381,Veil),
    Cold => ("VigorMortis","ringOfSkullsBlue","coldMist",0x8bc4ef,Mantle),
    Rigor => ("PrisonOfIce","swirlingSkullsBlue","coldMist",0x8fbded,Gaze),
    Release => ("TrueFaith","ankhsPadYellow","invshockwave_y",0xf4ddae,Thaw),
}

impl Sign {
    /// How it lights the place it is worked in.
    pub(super) fn nature(self) -> Nature {
        match self {
            Self::Steal | Self::Vigor | Self::Bone => Nature::Blood,
            Self::Mend => Nature::Healing,
            Self::Flame => Nature::Fire,
            Self::Speed | Self::Might => Nature::Storm,
            Self::Cold | Self::Seal | Self::Rigor => Nature::Frost,
            Self::Warp | Self::Atrophy => Nature::Sorcery,
            Self::Awe | Self::Charm | Self::Summon | Self::Crown => Nature::Presence,
            Self::Dread => Nature::Terror,
            Self::Rage | Self::Eyes | Self::Claws | Self::Wolf | Self::Mist => Nature::Beast,
            Self::Decay | Self::Dust => Nature::Decay,
            Self::Acid => Nature::Acid,
            Self::Coil | Self::Maw | Self::Skin => Nature::Serpent,
            Self::Hordes | Self::Servant | Self::Exile | Self::Possess => Nature::Death,
            Self::Shadow => Nature::Shadow,
            Self::Quiet | Self::Hide | Self::Vanish | Self::Cloak | Self::Earth => Nature::Hiding,
            _ => Nature::Mind,
        }
    }

    pub(super) fn power(p: Power) -> Option<Self> {
        use Art as A;
        use Power as P;
        Some(match p {
            P::Feed => return None,
            P::Mend => Self::Mend,
            P::Strength => Self::Vigor,
            P::Potence => Self::Might,
            P::Celerity => Self::Speed,
            P::Fortitude => Self::Iron,
            P::Senses => Self::Sense,
            P::Soul => Self::Read,
            P::Silence => Self::Quiet,
            P::Unseen => Self::Hide,
            P::Feral => Self::Claws,
            P::Hordes => Self::Hordes,
            P::Art(a) => match a {
                A::Touch => Self::Touch,
                A::Invade => Self::Mind,
                A::Flight => Self::Flight,
                A::Mask => Self::Mask,
                A::Vanish => Self::Vanish,
                A::Cloak => Self::Cloak,
                A::Seal => Self::Seal,
                A::Familiar => Self::Servant,
                A::Exorcise => Self::Exile,
                A::Possess => Self::Possess,
                A::Flame => Self::Flame,
                A::Decay => Self::Decay,
                A::Gnarl => Self::Warp,
                A::Acid => Self::Acid,
                A::Atrophy => Self::Atrophy,
                A::Dust => Self::Dust,
                A::Whisper => Self::Whisper,
                A::Call => Self::Call,
                A::Song => Self::Calm,
                A::Subsume => Self::Borrow,
                A::Unleash => Self::Rage,
                A::Eyes => Self::Eyes,
                A::Meld => Self::Earth,
                A::WolfForm => Self::Wolf,
                A::Mist => Self::Mist,
                A::Awe => Self::Awe,
                A::Gaze => Self::Dread,
                A::Charm => Self::Charm,
                A::Summon => Self::Summon,
                A::Majesty => Self::Crown,
            },
        })
    }

    pub(super) fn gift(g: Gift) -> Self {
        use Gift as G;
        match g {
            G::Read => Self::Read,
            G::Rigor => Self::Rigor,
            G::Call => Self::Call,
            G::Command => Self::Command,
            G::Fear => Self::Dread,
            G::Awe => Self::Awe,
            G::Gaze => Self::Coil,
            G::Maw => Self::Maw,
            G::Skin => Self::Skin,
            G::Flame => Self::Flame,
            G::Theft => Self::Steal,
            G::Shape => Self::Wolf,
            G::Bone => Self::Bone,
            G::Rage => Self::Rage,
            G::Speed => Self::Speed,
            G::Might => Self::Might,
            G::Endurance => Self::Iron,
            G::Wisp => Self::Wisp,
            G::Cold => Self::Cold,
            G::Shadow => Self::Shadow,
        }
    }
}
