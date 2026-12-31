//! Inventory and gear for the human part of the chronicle. Item quantities
//! count everything owned, even while worn. Equipped copies cannot be dropped.
use serde::{Deserialize, Serialize};
use vtm_game::rpg::dark_ages::{Attack, Fighter, KNIGHT, Technique, Trade, Weapon};

pub(super) mod affix;
#[cfg(test)]
mod balance;
pub(super) mod counts;
pub(super) mod forge;
pub(super) mod gems;
pub(super) mod pieces;
pub(super) mod rewards;
pub(super) mod shelves;
pub(super) use pieces::{District, Piece, Stock};
pub(super) mod finds;
pub(crate) use finds::new_seed;
pub(super) use finds::{Stall, merchant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Head,
    Neck,
    Body,
    Hands,
    Main,
    Off,
    Ranged,
    Ring,
    Feet,
}
impl Slot {
    pub const ALL: [Slot; 9] = [
        Self::Head,
        Self::Neck,
        Self::Body,
        Self::Hands,
        Self::Main,
        Self::Off,
        Self::Ranged,
        Self::Ring,
        Self::Feet,
    ];
    pub fn name(self) -> &'static str {
        [
            "Head", "Neck", "Armour", "Hands", "Melee", "Shield", "Ranged", "Ring", "Boots",
        ][self as usize]
    }
}
// Equipment notes and roll effects share a single definition.
macro_rules! technique {
    (Weapon) => {
        "armed melee"
    };
    (Bow) => {
        "bow"
    };
    (Body) => {
        "plain body attacks"
    };
    (Called) => {
        "non-body shots or blows"
    };
    (Head) => {
        "head or eye"
    };
    (Gap) => {
        "armour gaps"
    };
    (Throw) => {
        "throws incl. holy water"
    };
    (Grapple) => {
        "clinch, hold or tackle"
    };
    (Control) => {
        "disarm or sweep"
    };
    (Great) => {
        "great blow"
    };
    (Counter) => {
        "riposte"
    };
    (Brawl) => {
        "unarmed attacks"
    };
    (Follow) => {
        "follow-up attacks"
    };
    (Dodge) => {
        "dodge"
    };
    (Block) => {
        "block"
    };
    (Parry) => {
        "parry"
    };
}
// How a note with a rule after its trade begins.
macro_rules! gain {
    (Weapon) => {
        "Armed melee"
    };
    (Bow) => {
        "Bow"
    };
    (Gap) => {
        "Armour gaps"
    };
    (Grapple) => {
        "Grapple"
    };
    (Control) => {
        "Disarm and sweep"
    };
    (Counter) => {
        "Riposte"
    };
    (Brawl) => {
        "Unarmed attacks"
    };
    (Dodge) => {
        "Dodge"
    };
    (Block) => {
        "Block"
    };
    (Parry) => {
        "Parry"
    };
}
macro_rules! dice {
    (1) => {
        "+1 die"
    };
    (2) => {
        "+2 dice"
    };
}
macro_rules! items {
    (@note $s:literal) => { $s };
    (@note ($n:literal,$up:ident,$down:ident)) => {
        concat!("+", stringify!($n), " ", technique!($up), "  /  -1 ", technique!($down))
    };
    (@note ($n:tt,$up:ident,$down:ident,$rule:literal)) => {
        concat!(gain!($up), " ", dice!($n), ", ", technique!($down), " -1. ", $rule)
    };
    (@trade $s:literal) => { None };
    (@trade ($n:literal,$up:ident,$down:ident $(,$rule:literal)?)) => {
        Some(Trade { dice:$n, gain:Technique::$up, cost:Technique::$down })
    };
    (@trade ($n:literal,$up:ident,$down:ident,$rule:literal)) => {
        items!(@trade ($n,$up,$down))
    };
    ($($id:ident : ($name:literal,$icon:literal,$slot:expr,$weight:literal,$note:tt)),+ $(,)?;
      $($gem:ident: ($tier:literal,$family:ident,$label:literal,$tag:literal,[$($edge:ident:$n:literal),+],$echo:ident,$hint:literal)),+ $(,)?;
      $($relic:ident: ($title:literal,$image:literal,$place:expr,$load:literal,$card:literal)),+ $(,)?)=>{
        #[derive(Clone,Copy,PartialEq,Eq,Hash,Debug,Serialize,Deserialize)]
        pub enum Item { $($id),+, $($gem),+, $($relic),+ }
        impl Item {
            pub const ALL:&[Self]=&[$(Self::$id),+,$(Self::$gem),+,$(Self::$relic),+];
            pub(in crate::gate) const STONES:&[Self]=&[$(Self::$gem),+];
            pub(in crate::gate) const RELICS:&[Self]=&[$(Self::$relic),+];
            pub fn name(self)->&'static str { match self {$(Self::$id=>$name),+,$(Self::$gem=>$label),+,$(Self::$relic=>$title),+} }
            pub fn icon(self)->&'static str { match self {$(Self::$id=>concat!($icon,"Icon")),+,$(Self::$gem=>gems::Family::$family.icon()),+,$(Self::$relic=>concat!($image,"Icon")),+} }
            pub fn slot(self)->Option<Slot> { match self {$(Self::$id=>$slot),+,$(Self::$relic=>$place),+,_=>None} }
            pub fn weight(self)->u16 { match self {$(Self::$id=>$weight),+,$(Self::$relic=>$load),+,_=>0} }
            pub fn note(self)->&'static str { match self {$(Self::$id=>items!(@note $note)),+,$(Self::$gem=>$hint),+,$(Self::$relic=>$card),+} }
            pub fn trade(self)->Option<Trade> { match self {$(Self::$id=>items!(@trade $note)),+,_=>None} }
            pub(in crate::gate) fn cut(self)->Option<gems::Cut> {
                match self {$(Self::$gem=>Some(gems::Cut{
                    tier:$tier, family:gems::Family::$family, tag:$tag,
                    stats:&[$((vtm_game::rpg::dark_ages::Edge::$edge,$n)),+],
                    echo:gems::Echo::$echo
                })),+,_=>None}
            }
        }
    };
}
use Slot::{Body, Hands, Head, Main, Neck, Off, Ranged};
items! {
    Sword:("Broadsword","swordBroad",Some(Main),15,"Strength + 2 lethal, +3 two-handed. +1 difficulty to hit you in melee."),
    Dagger:("Dagger","dagger",Some(Main),4,"Strength + 1 lethal. Piercing 2 in melee. Parry at 5. Against a held foe it ignores armour."),
    Spear:("Spear","spear",Some(Main),20,"Strength + 2 lethal, +3 two-handed. Piercing 2. Foes: -2 initiative, -1 die to hit you in melee. Delay: strike the first foe that comes within reach, before it strikes."),
    Blessed:("Blessed sword","blessedBroadSword",Some(Main),15,"Broadsword. Two extra damage dice against Ahzra."),
    Bow:("Shortbow","ShortBow",Some(Ranged),10,"2 lethal + net successes. Piercing 2. One arrow per shot."),
    Shield:("Norman shield","ShieldNorman",Some(Off),25,"Attackers without firearms face +1 difficulty. Doesn't stack with a sword. Parries with a free hand."),
    Cloth:("Padded coat","studdedLeather",Some(Body),25,"Class II. Body, heart and arms. Soak 2, penalty 1. Breaks at 4."),
    Mail:("Chain mail","chainMail",Some(Body),70,"Class III. Body, heart, arms and legs. Soak 3. Breaks at 6."),
    Helm:("Iron cap","helmetSkullCapDA",Some(Head),12,"Class I. Head and eyes only. Soak 1, no penalty. Breaks at 2."),
    Gloves:("Dueling gloves","GauntletsAccuracy",Some(Hands),4,"Adds one die to Melee, including parries."),
    Amulet:("Amulet of wits","amuletOfWits",Some(Neck),1,"Raises Wits by one, for initiative and some Disciplines."),
    Ring:("Griffin ring","GriffinRing",Some(Slot::Ring),1,"Adds one die to Archery."),
    Arrow:("Arrows","ammoCompositeBowDA",None,1,"Ammunition for the shortbow."),
    Minor:("Small elixir","healthMinor",None,2,"Restores one health level."),
    Elixir:("Healing elixir","health",None,2,"Restores three health levels."),
    Major:("Greater elixir","healthMajor",None,3,"Restores five health levels."),
    Holy:("Holy water","holyWater",None,3,"Throw at Ahzra. Four dice plus net hits, no soak."),
    Stake:("Wooden stake","stake",None,2,"Against Ahzra, difficulty 9. Three wounds paralyse."),
    Remedy:("Antidote","healDisease",None,2,"Cures fever from infected foes."),
    Torch:("Torch","torchDA",None,6,"Light or extinguish a travelling flame."),
    Silver:("Silver coins","silverCoinsDA",None,0,"Collected silver. Counts toward your expedition haul."),
    Gold:("Gold pouch","goldCoinsDA",None,0,"A pouch worth twenty silver coins."),
    // Keep the first 22 indices stable for the pack and camp in old saves.
    Hewer:("Hewer's grips","GauntletsStrength",Some(Hands),3,(2,Great,Dodge)),
    Kestrel:("Kestrel gloves","leatherGloves",Some(Hands),3,(1,Bow,Parry)),
    Warden:("Warden's fists","GauntletsHeavy",Some(Hands),3,(2,Block,Bow,"A foe that would pass within 2 m of you to reach an ally attacks you instead.")),
    FineCut:("Surgeon's grip","blackGloves",Some(Hands),3,(2,Gap,Body,"Foes hurt by a called shot lose 1 health when they next walk.")),
    Gallows:("Gallows grip","gauntlets",Some(Hands),3,(2,Grapple,Bow,"Walk up to 3 m with a foe you hold. Allies hit it with +2 damage dice.")),
    Swift:("Runner's cuffs","GauntletsDodge",Some(Hands),3,(1,Dodge,Weapon)),
    Relay:("Relay gloves","GauntletsDexterity",Some(Hands),3,(2,Follow,Parry)),
    Bell:("Bell keeper","sapGloves",Some(Hands),3,(2,Control,Great,"Your Sweep also knocks down up to 2 more foes within 2 m.")),
    Vow:("Votive cross","holyRelicCross",Some(Neck),1,(1,Weapon,Bow)),
    Hunter:("Hunter's eye","amuletOfPerception",Some(Neck),1,(1,Bow,Dodge)),
    IronCollar:("Iron collar","neckGuard",Some(Neck),1,(1,Parry,Dodge)),
    Maker:("Assayer's lens","amuletOfIntelligence",Some(Neck),1,(2,Called,Body)),
    Fang:("Wolf tooth","berserkerFang",Some(Neck),1,(1,Brawl,Weapon,"A vampire can bite a foe that an ally is holding.")),
    Mercy:("Pilgrim's cord","serenityAmulet",Some(Neck),1,(1,Dodge,Bow,"Once a fight for each ally: end your walk beside them to free them and get them up.")),
    Ash:("Ash locket","BloodNecklace",Some(Neck),1,(2,Follow,Block)),
    Censer:("Silver censer","necklaceSilver",Some(Neck),1,(2,Throw,Parry)),
    Boar:("Boar signet","ringGold",Some(Slot::Ring),1,(1,Weapon,Dodge,"Start your turn 4 m away, close in and wound a foe: it falls.")),
    Yew:("Yew seal","ringPewter",Some(Slot::Ring),1,(1,Bow,Weapon,"Delay with a bow drawn: shoot the first foe that comes at you or an ally within 10 m, before it strikes.")),
    Sentinel:("Sentinel band","RingChrysostom",Some(Slot::Ring),1,(1,Parry,Bow,"Stand still since your last turn and your second and third Parry lose no dice.")),
    Star:("North Star","ringDiamond",Some(Slot::Ring),1,(2,Head,Body)),
    Wrestler:("Wrestler's knot","bloodRing",Some(Slot::Ring),1,(2,Grapple,Parry,"While you hold a foe, the first blow aimed at you each round strikes the foe you hold.")),
    Wind:("Wind knot","serenityRing",Some(Slot::Ring),1,(1,Dodge,Parry,"Dodge a close blow by 2 or more and you stand behind the attacker.")),
    Twins:("Twin embers","FlameRing",Some(Slot::Ring),1,(2,Follow,Dodge)),
    Raven:("Raven signet","ringOnyx",Some(Slot::Ring),1,(2,Counter,Great,"After a clean defense, Riposte may strike any foe within reach.")),
    Halberd:("Halberd","halberd",Some(Main),35,"Two hands. Strength + 4 lethal. +1 difficulty. Reaches 3 m."),
    Flask:("Vitae","vitae",None,2,"A sealed draught. Restores one blood point."),
    Hammer:("Warhammer","warhammer",Some(Main),40,"Two hands. Strength + 4 bashing. A Great blow that wounds makes the foe act last next round."),
Ainkurn:("Ainkurn","ainkurnSword",Some(Main),30,"Strength + 2 lethal, +3 two-handed. +1 difficulty to hit you in melee. 10% to drain one blood."),
Revolver:("Light revolver","Magnum",Some(Ranged),10,"4 lethal / 12 m / 6 rounds"),
Magnum:("Heavy revolver","Magnum",Some(Ranged),16,"6 lethal / 35 m / 6 rounds"),
Pistol:("9 mm pistol","pistol9mm",Some(Ranged),9,"4 lethal / 20 m / 15+1"),
HeavyPistol:("Heavy pistol","pistol9mm",Some(Ranged),12,"5 lethal / 25 m / 13+1"),
Rifle:("Scoped rifle","sniperRifle",Some(Ranged),35,"8 lethal / 200 m / 3+1 / Scope"),
Compact:("Compact SMG","uzi",Some(Ranged),14,"4 lethal / 20 m / 17+1 / Burst and auto"),
Smg:("Submachine gun","uzi",Some(Ranged),27,"4 lethal / 50 m / 30+1 / Burst and auto"),
Assault:("Assault rifle","rifle",Some(Ranged),37,"7 lethal / 150 m / 30+1 / Burst and auto"),
Shotgun:("Pump shotgun","shotgun12gauge",Some(Ranged),32,"8 lethal / 20 m / 5+1. Within 3 m a hit drives the foe back 2 m."),
AutoShotgun:("Semi-auto shotgun","shotgun12gauge",Some(Ranged),34,"8 lethal / 20 m / 6+1. Within 3 m a hit drives the foe back 2 m."),
Nine:("9 mm rounds","ammo9mm",None,0,"Pistols and submachine guns."),
Cartridges:("Revolver rounds","ammoRevolver",None,0,"Revolvers only."),
HeavyRounds:("Heavy pistol rounds","ammo9mm",None,0,"Heavy pistols only."),
RifleAmmo:("Rifle rounds","ammoRifle",None,0,"Rifles only."),
Shells:("Shotgun shells","ammoShotgun",None,0,"Shotguns only."),
Bracelet:("Silver bracelet","braceletSilver",Some(Hands),1,"Lily’s silver bracelet."),
    // Keep every original index through Bracelet. Never insert into the old prefix.
    Boots:("Road boots","roadBoot",Some(Slot::Feet),7,"Sturdy travelling boots. +1 m movement."),
    Jerkin:("Miner's jerkin","leatherVest",Some(Body),12,"Class I. +1 m movement in light leather."),
    Quilted:("Hospice gambeson","HolyStuddedLeather",Some(Body),30,"Class II. +1 die to block."),
    Brigandine:("Watch brigandine","LeatherPlateArmor",Some(Body),54,"Class III. +1 parry die, -1 dodge die."),
    Pilgrim:("Pilgrim's mantle","HolyLeatherPlateArmor",Some(Body),16,"Class I. +1 die to dodge."),
    Splint:("Bohemian splint","ScaleMail",Some(Body),66,"Class III. +1 grapple die."),
    Cuirass:("Guild cuirass","chestPlate",Some(Body),85,"Class IV. +1 armed melee die, -1 m movement."),
    Acolyte:("Cantor's coat","HolyChainMail",Some(Body),41,"Class II. +1 die on Presence rolls."),
    Harness:("Teutonic harness","HalfPlate",Some(Body),104,"Class IV. +1 die to parry."),
    Plate:("Knight's plate","plateMail",Some(Body),124,"Class V. +1 die to Great Blow. Heavy."),
    BoneMail:("Ossuary mail","UnholyChainMail",Some(Body),69,"Class III. +1 die to Bone Path rituals."),
    Siege:("Siege plate","UnholyPlateMail",Some(Body),118,"Class V. +1 block die, -1 m movement."),
    Oilskin:("Thames oilskin","LeatherTrenchCoat",Some(Body),18,"Class I. +1 die on single shots."),
    Riding:("Courier leathers","leatherJacket",Some(Body),29,"Class II. +1 m movement."),
    SoftVest:("Undercover vest","lightBallisticVest",Some(Body),38,"Class II. +1 die to dodge, -1 block die."),
    Flak:("Dockyard flak","flakJacket",Some(Body),62,"Class III. +1 die to suppress or burst."),
    Carrier:("Police carrier","mediumBallisticVest",Some(Body),75,"Class III. +1 die to shots from cover."),
    Tactical:("Breach vest","tacticalJacket",Some(Body),95,"Class IV. +1 die at close range. -1 m movement."),
    Kettle:("Guard's kettle","helmetHalfDA",Some(Head),16,"Head soak 1. +1 die to parry, -1 die to dodge."),
    Sallet:("Viennese sallet","fullHelmDA",Some(Head),22,"Head soak 1. +1 block die, -1 bow die."),
    Visor:("Closed bascinet","HelmetFullDA",Some(Head),28,"Head soak 1. +1 die to armed melee, -1 die to dodge."),
    Courier:("Dispatch helmet","motorcycleHelmet",Some(Head),14,"Head soak 1. +1 die at close range, -1 parry die."),
    Ballistic:("Ballistic helmet","militaryHelmet",Some(Head),18,"Head soak 1. +1 die to bursts, -1 die to dodge."),
    Slippers:("Vesper shoes","vesperBoot",Some(Slot::Feet),4,"+1 die to dodge."),
    Sabatons:("Steel sabatons","steelBoot",Some(Slot::Feet),18,"+2 dice to Sweep, -1 m movement."),
    Buskins:("Hunter's buskins","hunterBoot",Some(Slot::Feet),9,"+1 die to bow shots."),
    Waders:("Wharf boots","wharfBoot",Some(Slot::Feet),11,"+1 die to clinch, hold and tackle."),
    Runners:("Messenger boots","runnerBoot",Some(Slot::Feet),6,"+2 m movement, -1 block die."),
    Treads:("Assault boots","assaultBoot",Some(Slot::Feet),13,"+1 die to follow-up attacks."),
    Staff:("Quarterstaff","quarterstaff",Some(Main),19,"Two hands. Strength + 3 bashing. +2 dice to Sweep. Parry by 2 or more and the attacker stumbles."),
    Mace:("Morning star","pointymace",Some(Main),26,"One hand. Strength + 3 lethal."),
    Axe:("Battleaxe","BattleAxe",Some(Main),40,"Two hands. Strength + 4 lethal."),
    Claymore:("Greatsword","greatSword",Some(Main),43,"Two hands. Strength + 4 lethal. A Great blow that kills carries its spare damage to the next foe in reach."),
    Scythe:("War scythe","scythe",Some(Main),36,"Two hands. Strength + 3 lethal. +1 die to Sweep. Wound a leg and the foe falls."),
    ScrollVigor:("Scroll of the Blood","scrollAttack",None,0,"Potence or Celerity. Choose a new Discipline at the bench."),
    ScrollWild:("Scroll of the Beast","scrollEvil",None,0,"Animalism or Protean. Choose a new Discipline at the bench."),
    ScrollVeil:("Scroll of the Veil","scroll",None,0,"Auspex or Obfuscate. Choose a new Discipline at the bench."),
    ScrollCourt:("Scroll of the Court","scrollControl",None,0,"Fortitude or Presence. Choose a new Discipline at the bench."),
    ScrollRite:("Scroll of the Rite","scrollBuff",None,0,"Bone Path, Lure of Flames or Hands of Destruction."),
    ;
    // Stone definitions. Tier, family, name, short effect, live stats, once-per-fight event, compact hint.
    Thorn: (1, Emerald, "Briar", "Parry", [Parry:1], None, "+1 parry die"),
    Vine: (1, Emerald, "Hop vine", "Hold", [Clinch:1], None, "+1 die to grapple"),
    Cinder: (1, Ruby, "Forge spark", "Blow", [Great:1], None, "+1 die to Great Blow"),
    Fletching: (1, Ruby, "Fletcher", "Bow", [Bow:1], None, "+1 bow die"),
    Rain: (1, Sapphire, "Rain", "Evade", [Dodge:1], None, "+1 dodge die"),
    Ford: (1, Sapphire, "River ford", "Step", [Stride:1], None, "+1 m movement"),
    Quill: (1, Diamond, "Quill", "Gap", [Gap:1], None, "+1 die to attack armour gaps"),
    Matins: (1, Diamond, "Matins", "Swift", [Quick:1], None, "+1 initiative"),
    Pulse: (1, Bloodstone, "First blood", "Fresh", [Fresh:1], None, "+1 attack die against unhurt foes"),
    Scar: (1, Bloodstone, "Scab", "Reply", [Reprisal:1], None, "+1 attack die while wounded"),
    Noose: (2, Emerald, "Hangman's knot", "Grip", [Clinch:2, Dodge:-1], None, "+2 grapple / -1 dodge"),
    Hook: (2, Emerald, "Reaping hook", "Trip", [Sweep:1, Maul:1], None, "+1 Sweep and +1 against prone foes"),
    Fencer: (2, Ruby, "Bell tower", "Feint", [Disarm:1, Counter:1], None, "+1 Disarm and Riposte"),
    Bold: (2, Ruby, "Forest fire", "Rush", [Opening:2, FirstGuard:-1], None, "+2 attacks / -1 defense in round one"),
    Harbour: (2, Sapphire, "Harbour", "Block", [Surrounded:1, Block:1], None, "+1 block, +1 defense when outnumbered"),
    Chalice: (2, Sapphire, "Chalice", "Duel", [Duel:1, Brace:1], None, "+1 defense at full health and on repeat guards"),
    Canticle: (2, Diamond, "Chorus", "Voice", [Voice:1, Quick:1], None, "+1 Presence die and +1 initiative"),
    Hawk: (2, Diamond, "Kestrel eye", "Skull", [Skull:1, Far:1], None, "+1 head shots and +1 beyond 10 m"),
    Harvest: (2, Bloodstone, "Supper bell", "Feed", [Feed:1, Fists:1], None, "+1 bite or feed and +1 brawling"),
    Jackal: (2, Bloodstone, "Jackal", "Hunt", [Quarry:2, Fresh:-1], None, "+2 attacks vs hurt foes / -1 vs unhurt"),
    ThornKing: (3, Emerald, "Thorn court", "Claw", [Beast:1, Claws:1], None, "+1 Animalism and +1 feral strikes"),
    Hedge: (3, Emerald, "Living wall", "Bind", [Block:1], Bind, "+1 block. Stop a blow to spoil their next attack"),
    Executioner: (3, Ruby, "Executioner", "Heavy", [HeavyBlow:1, Great:1, Parry:-1], None, "+1 Great Blow hit and damage / -1 parry"),
    RedGlass: (3, Ruby, "Red glass", "Riposte", [Return:1, Counter:1], None, "+1 Riposte hit and damage"),
    Silence: (3, Sapphire, "Quiet cloister", "Veil", [Mind:1, Ambush:1], None, "+1 Auspex or Obfuscate and +1 surprise"),
    Current: (3, Sapphire, "Blue current", "Dash", [Stride:1, Follow:1], None, "+1 m movement and +1 follow-up attacks"),
    Sextant: (3, Diamond, "Sextant", "Aim", [Sighted:2], None, "+2 dice on aimed shots"),
    Reliquary: (3, Diamond, "Reliquary", "Bones", [Bone:1, FirstGuard:1], None, "+1 Bone Path and +1 first-round defense"),
    Hunger: (3, Bloodstone, "Leech's tooth", "Drain", [Feed:1], Drain, "+1 bite or feed. First melee wound drains 1 blood"),
    Court: (3, Bloodstone, "Burning seal", "Rites", [Sorcery:2, Quick:-2], None, "+2 blood sorcery dice / -2 initiative"),
    Ward: (4, Emerald, "Gargoyle", "Guard", [Heavy:1, FirstGuard:1, Stride:-1], None, "+1 lethal armour soak and opening defense / -1 m"),
    Breaker: (4, Emerald, "Silken garrotte", "Mark", [Heart:2, Body:-1], Mark, "+2 heart / -1 body. First heart wound marks"),
    Gale: (4, Emerald, "Green gale", "Flow", [Dodge:1], Flow, "+1 dodge. First stop gives +3 m next move"),
    WardenGem: (4, Emerald, "March warden", "Rally", [Brace:1, Surrounded:1], Rally, "+1 repeat and outnumbered defense. On a stop, restore 1 WP to whoever has least"),
    Spite: (4, Ruby, "Spite", "Crack", [Disarm:2], Crack, "+2 Disarm. Disarm gives +1 die on the next attack against that foe"),
    Sear: (4, Ruby, "Witchfire", "Flame", [Sorcery:1, Blade:1], None, "+1 blood sorcery and armed melee"),
    Razor: (4, Ruby, "Saw tooth", "Pierce", [Shear:1, Gap:1, Body:-1], None, "+1 piercing and gap attacks / -1 body"),
    Duelist: (4, Ruby, "Red reflection", "Riposte", [Counter:2, Block:-1], Answer, "+2 Riposte / -1 block. First counter wound grants 1 WP"),
    Flurry: (4, Sapphire, "Thames tide", "Flurry", [Follow:2, Quick:-1], Wind, "+2 follow-ups / -1 initiative. First follow-up wound gives +4 m next move"),
    Mirror: (4, Sapphire, "Silver mirror", "Mind", [Voice:1, Mind:1], None, "+1 Presence and Auspex or Obfuscate"),
    Flood: (4, Sapphire, "Deep water", "Light", [Light:1, Block:1], None, "+1 bashing armour soak and block"),
    Glasswing: (4, Sapphire, "Glasswing", "Shot", [Single:1, Far:1], None, "+1 single gunshots and +1 beyond 10 m"),
    HunterGlass: (4, Diamond, "Night scope", "Sight", [Sighted:1, Skull:1], None, "+1 aimed shots and head shots"),
    Flint: (4, Diamond, "Flint", "Edge", [Shear:1, Opening:1], None, "+1 weapon piercing and +1 attack in round one"),
    Rush: (4, Diamond, "Signal fire", "Burst", [Burst:2, Single:-1], None, "+2 burst, spray or suppression / -1 single gunshots"),
    Locksmith: (4, Diamond, "Locksmith", "Limb", [Limb:2, Knee:1], None, "+2 arms or hands, +1 legs"),
    Wolf: (4, Bloodstone, "Red moon", "Claws", [Claws:2, Blade:-2], None, "+2 claw attacks / -2 armed melee"),
    Sacrament: (4, Bloodstone, "Last sacrament", "Mend", [Last:2], Mend, "+2 attacks at half health. First kill mends one normal level"),
    Debt: (4, Bloodstone, "Blood price", "Bite", [Fangs:1, Feed:1, Dodge:-1], None, "+1 bite damage and bite or feed / -1 dodge"),
    Remnant: (4, Bloodstone, "Ashen veil", "Kin", [Bone:2, Quick:-1], Kin, "+2 Bone Path / -1 initiative. First kill heals one level on an ally"),
    Basilisk: (5, Emerald, "Basilisk", "Snare", [Knee:2], Hobble, "+2 leg attacks. First leg wound halves the foe’s next move"),
    Stag: (5, Emerald, "White stag", "Scout", [Stride:2, Ambush:1], None, "+2 m movement and +1 surprise attacks"),
    Pit: (5, Emerald, "Serpent pit", "Pin", [Tackle:2, Clinch:1, Parry:-2], Bind, "+2 tackle, +1 grapple / -2 parry. Spoil one attack after a stop"),
    Hollow: (5, Emerald, "Hollow king", "Shell", [Heavy:1, BloodiedGuard:2, Duel:-2], None, "+1 lethal armour soak, +2 hurt defense / -2 at full"),
    Kingslayer: (5, Ruby, "Kingslayer", "Slayer", [Hunter:2, Skull:1, Quick:-2], None, "+2 vs vampires, +1 head attacks / -2 initiative"),
    Afterglow: (5, Ruby, "Afterglow", "Shock", [HeavyBlow:1, Sweep:1], Shock, "+1 Great Blow damage and Sweep. Great Blow wound: foe attacks and defends at +1 difficulty next round"),
    Oathbreaker: (5, Ruby, "Oathbreaker", "Skull", [KillShot:1, Skull:2, Body:-2], None, "+1 head damage, +2 head attacks / -2 body"),
    WarDrum: (5, Ruby, "War drum", "Aid", [Clinch:1, Kick:2], Rescue, "+1 grapple and +2 kick. First grapple restores 1 WP"),
    BlackIce: (5, Sapphire, "Black ice", "Cover", [Covered:2, Burst:1], None, "+2 shots from cover, +1 burst or spray"),
    Tempest: (5, Sapphire, "Tempest", "Tempo", [Follow:1, Stride:1], Cadence, "+1 follow-ups and +1 m. First follow-up wound grants 1 WP"),
    SentinelGem: (5, Sapphire, "Last watch", "Shield", [Surrounded:2, Parry:1], Rally, "+2 outnumbered defense, +1 parry. On a stop, restore 1 WP to whoever has least"),
    Whirlpool: (5, Sapphire, "Whirlpool", "Volley", [Crossfire:1, Gun:1, Quick:-2], None, "+1 gun damage and gunfire / -2 initiative"),
    Northlight: (5, Diamond, "North light", "Swift", [Quick:2, Opening:1], None, "+2 initiative and +1 attack in round one"),
    ThornShot: (5, Diamond, "Silver flight", "Arrow", [Arrow:1, Bow:2, Dodge:-2], None, "+1 bow damage, +2 bow shots / -2 dodge"),
    Prism: (5, Diamond, "Broken prism", "Halt", [Sighted:1, Single:1], Pin, "+1 aimed and single shots. First gun wound spoils next attack"),
    Aurora: (5, Diamond, "Dawn choir", "Aura", [Mind:2, Voice:1, FirstGuard:-2], None, "+2 senses or concealment, +1 Presence / -2 opening defense"),
    Eclipse: (5, Bloodstone, "Eclipse", "Leech", [Fangs:1, Claws:1], Drain, "+1 bite damage and claws. First melee wound drains 1 blood"),
    Bishop: (5, Bloodstone, "Red bishop", "Spirit", [Sorcery:1, Bone:1], Kin, "+1 sorcery and Bone Path. First kill heals one level on an ally"),
    Penitent: (5, Bloodstone, "Penitent", "Mercy", [Last:2, Dodge:1, Vigor:-2], Mend, "+2 desperate attacks, +1 dodge / -2 unhurt attacks. Mend on kill"),
    NightCourt: (5, Bloodstone, "Night court", "Dread", [Beast:2, Voice:1], Dread, "+2 Animalism and +1 Presence. First bite spoils next attack."),
    ;
    // The named relics. Each exists once in a campaign and every copy is the
    // same. Saves store the place in this list, so only ever add at the end.
    HeartShield:("Heart Shield","HeartShield",Some(Off),25,"Full defence guards allies within 2 m. First blow stopped: a strike at round's end. No Dodge or Run."),
    Manipulation:("Ring of Manipulation","ringOfManipulation",Some(Slot::Ring),1,"Once a round, a free Feint within 10 m. -2 dice against a foe you have not fooled this round."),
    Femur:("Toomler's Femur","FemurToomler",Some(Main),14,"Strength + 2 bashing. Sweep a foe off its feet: an extra strike at round's end. No Parry."),
    Wraps:("Pit fighter's wraps","rags",Some(Hands),2,"Once a round, a Kick that lands keeps your turn. The next action pays -2 dice, +2 difficulty."),
    LongCount:("The Long Count","orbOfUlain",Some(Slot::Ring),1,"Act last in a round and you act first in the next. Never two rounds running."),
    GiantsBlood:("Giant's Blood","giantsBlood",Some(Neck),1,"Your Kick does no damage and drives a foe back 3 m. Stopped short, it loses its next turn, once a fight."),
    EvilAxe:("Evil Axe","EvilAxe",Some(Main),40,"Two hands. Strength + 3 lethal. A fight's first kill: strike the nearest body within 2 m, friend or foe."),
    SisterBlades:("The Sister Blades","poignard",Some(Main),8,"Strength + 1 lethal. Piercing 2 in melee. A thrown blade sticks. The next ally to hit deals 2 more dice."),
    // The heirlooms of the companions, see `Item::heir`. The seventh is the
    // bracelet that Lily has always worn. Then nine finds.
    Knot:("Anezka's Knot","locketStJude",Some(Neck),1,"Your first attack swears a foe to you. It goes for you alone. 2 dice fewer against others until it falls."),
    Conrad:("The Hand of Conrad","handConrad",Some(Hands),3,"Struck at up close before you have acted, take the blow and strike back at once. It cannot defend."),
    Finger:("The Sire's Finger","siresFinger",Some(Slot::Ring),1,"It points at the strongest foe that can rise. If that one falls first, its body fights for you."),
    Pelt:("The Grey Pelt","paddedClothing",Some(Body),20,"Light armour. Wound a foe with claws, teeth or bare hands and you may walk up to 4 m at once."),
    Jacket:("Pink's Jacket","reinforcedClothing",Some(Body),29,"Shoot past an ally within 2 m: 2 more dice. That ally defends with 1 die fewer until your next turn."),
    Hood:("The Warren Hood","itemHelm",Some(Head),4,"With another hero in sight you begin a fight unseen. Your first blow from hiding cannot be defended."),
    Nail:("The Dolorous Nail","dolorousNail",Some(Neck),1,"Wound a foe in the leg and it cannot walk until you do."),
    IvoryBow:("The Ivory Bow","ivoryBow",Some(Ranged),10,"2 lethal + net successes. Piercing 2. Called shots at a held, prone or off-balance foe cost 1 at most."),
    ThiefHand:("The Thief's Hand","GauntletsPower",Some(Hands),3,"Disarm a foe and you throw its weapon at the nearest other foe within 20 m when the round ends."),
    BerserkerHammer:("The Berserker Hammer","berserkerHammer",Some(Main),40,"Two hands. Strength + 4 bashing. Wounds add up to 2 dice to a Great Blow. Nothing heals you in a fight."),
    SixthBullet:("The Sixth Bullet","ammoAssaultRifle",Some(Neck),1,"The last round in your gun ignores cover and wounds vampires like the living. A wound loads the gun."),
    Soles:("The Courier's Soles","runnerBoot",Some(Slot::Feet),6,"End a Run beside an ally and they stand where your turn began. Any hold on them breaks. Once a round."),
    BloodPearl:("The Blood Pearl","bloodPearl",Some(Neck),1,"Drink from a vampire and it loses its next turn, once for each foe."),
    Charisma:("The Ring of Charisma","ringOfCharisma",Some(Slot::Ring),1,"End your turn without doing anything and the last ally who acted takes another turn. Once a fight."),
    Gauntlets:("The Gauntlets of Fortitude","GauntletsFortitude",Some(Hands),3,"Arms Block shots and thrown blades. Weapon attacks lose 2 dice."),
}
use Item::*;
impl Item {
    pub fn description(self, double_health: bool) -> &'static str {
        match (self, double_health) {
            (Minor, true) => "Restores one level (2 health).",
            (Elixir, true) => "Restores three levels (6 health).",
            (Major, true) => "Restores five levels (10 health).",
            _ => self.note(),
        }
    }
    /// One of the named relics, heirlooms among them. `Quality::Relic` is only the best
    /// workmanship that any piece can have.
    pub(in crate::gate) fn relic(self) -> bool {
        Self::RELICS.contains(&self)
    }
    /// The name, with the number behind it when there are several.
    pub(in crate::gate) fn counted(self, n: u16) -> String {
        if n > 1 {
            format!("{} x{n}", self.name())
        } else {
            self.name().to_owned()
        }
    }
    pub fn tint(self) -> u32 {
        if let Some(stone) = self.cut() {
            return stone.family.colour();
        }
        if self.is_scroll() {
            return 0xffe6b658;
        }
        match self {
            Blessed | Ainkurn => 0xffe6a848,
            Amulet | Gloves | Ring => 0xffa688da,
            Mail | Shield | Helm | Spear | Holy => 0xff7299cf,
            _ if self.relic() => forge::Quality::Relic.colour(),
            _ if self.trade().is_some() => 0xff65d3bd,
            _ => super::canvas::RIM,
        }
    }
    pub fn healing(self) -> u8 {
        match self {
            Minor => 1,
            Elixir => 3,
            Major => 5,
            _ => 0,
        }
    }
    pub fn template(self) -> Option<&'static str> {
        match self {
            Sword => Some("broadsword"),
            Dagger => Some("dagger"),
            Spear => Some("spear"),
            // The original drew one hammer and one short bow for each pair.
            Hammer | BerserkerHammer => Some("warhammer"),
            Axe => Some("battleaxe"),
            Claymore => Some("greatsword"),
            Staff => Some("quarterstaff"),
            Mace => Some("pointymace"),
            Scythe => Some("scythe"),
            Halberd => Some("halberd"),
            Femur => Some("femur"),
            EvilAxe => Some("evilaxe"),
            SisterBlades => Some("poignard"),
            Blessed => Some("broadswordholy"),
            Ainkurn => Some("ainkurnsword"),
            Bow | IvoryBow => Some("shortbow"),
            Revolver => Some("magnum"),
            Magnum => Some("magnum"),
            Pistol => Some("pistol"),
            HeavyPistol => Some("pistol"),
            Rifle => Some("rifle"),
            Compact => Some("submachinegun"),
            Smg => Some("submachinegun"),
            Assault => Some("assaultRifle"),
            Shotgun => Some("shotgun12gauge"),
            AutoShotgun => Some("shotgun12gauge"),
            _ => None,
        }
    }
    /// Shot with a string and arrows.
    pub(in crate::gate) fn bow(self) -> bool {
        matches!(self, Bow | IvoryBow)
    }
    pub fn category(self) -> usize {
        if self.slot().is_some() {
            1
        } else if self.rounds() || matches!(self, Silver | Gold | Arrow | Torch) {
            3
        } else {
            2
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bag {
    #[serde(default)]
    pub(super) magazines: [super::Load; 10],
    #[serde(with = "counts")]
    counts: [u16; Item::ALL.len()],
    #[serde(deserialize_with = "pieces::slots")]
    gear: [Option<Item>; Slot::ALL.len()],
    #[serde(default, skip_serializing_if = "Stock::is_empty")]
    pub(super) pieces: Stock,
    pub order: Vec<Item>,
    pub lit: bool,
    #[serde(default)]
    pub ranged: bool,
    #[serde(default)]
    pub sheathed: bool,
    #[serde(default)]
    pub dual: bool,
    /// The copy of each kind that was worn last: the mark of a rolled copy or
    /// 0 for the ordinary one. A kind that is missing here is not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) last_worn: Vec<(Item, u64)>,
}
impl Default for Bag {
    fn default() -> Self {
        let mut b = Self::empty();
        for (i, n) in [
            (Sword, 1),
            (Cloth, 1),
            (Bow, 1),
            (Dagger, 1),
            (Arrow, 16),
            (Elixir, 4),
            (Minor, 2),
            (Remedy, 2),
            (Torch, 1),
        ] {
            b.add(i, n);
        }
        for i in [Bow, Cloth, Sword] {
            b.equip(i);
        }
        b
    }
}
impl Bag {
    pub fn spare_armor(&self) -> Option<Item> {
        self.order
            .iter()
            .copied()
            .filter(|&i| i.class() > 0 && self.spare(i) > 0)
            .max_by_key(|i| i.class())
    }
    pub(super) fn empty() -> Self {
        Self {
            counts: [0; Item::ALL.len()],
            magazines: Default::default(),
            gear: [None; Slot::ALL.len()],
            pieces: Stock::default(),
            order: vec![],
            lit: false,
            ranged: false,
            sheathed: false,
            dual: false,
            last_worn: vec![],
        }
    }
    pub fn count(&self, i: Item) -> u16 {
        self.counts[i as usize]
    }
    pub fn get(&self, slot: Slot) -> Option<Item> {
        self.gear[slot as usize]
    }
    pub fn worn(&self, i: Item) -> bool {
        i.slot().is_some_and(|s| self.get(s) == Some(i))
    }
    /// The bow in its place, whichever it is.
    pub(in crate::gate) fn bow(&self) -> Option<Item> {
        self.get(Ranged).filter(|i| i.bow())
    }
    /// Worn, or held in the off hand.
    pub fn in_use(&self, i: Item) -> bool {
        self.worn(i) || self.dual && i == Dagger
    }
    pub fn spare(&self, i: Item) -> u16 {
        self.count(i).saturating_sub(u16::from(self.in_use(i)))
    }
    pub fn wealth(&self) -> u32 {
        self.count(Silver) as u32 + self.count(Gold) as u32 * 20
    }
    pub fn weight_tenths(&self) -> u32 {
        self.order
            .iter()
            .map(|&i| u32::from(i.weight()) * u32::from(self.count(i)))
            .sum()
    }
    pub fn weight(&self) -> f32 {
        self.weight_tenths() as f32 * 0.1
    }
    pub fn add(&mut self, i: Item, n: u16) {
        if n == 0 {
            return;
        }
        if self.count(i) == 0 {
            self.order.push(i);
        }
        self.counts[i as usize] = self.count(i).saturating_add(n);
    }
    fn subtract(&mut self, i: Item) -> bool {
        if self.spare(i) == 0 {
            return false;
        }
        self.counts[i as usize] -= 1;
        if self.count(i) == 0 {
            self.order.retain(|&x| x != i);
            if let Some(g) = i.gun() {
                use super::ballistics::Equipment;
                let load = std::mem::take(&mut self.magazines[g as usize]);
                self.add(g.ammo(), u16::from(load.total()));
            }
            if i == Torch {
                self.lit = false;
            }
        }
        true
    }
    /// Put on the copy that is shown for this kind, or take the worn one off.
    pub fn equip(&mut self, i: Item) -> bool {
        let Some(s) = i.slot() else { return false };
        if !self.worn(i) {
            return self.put_on(i, self.displayed(i).map_or(0, |p| p.mark));
        }
        self.clear_slot(s);
        self.draw(s);
        true
    }
    /// Whatever changes in the hands is drawn at once, and the off-hand dagger
    /// goes back when it no longer fits beside the main weapon.
    fn draw(&mut self, s: Slot) {
        if matches!(s, Main | Off | Ranged) {
            self.sheathed = false;
            self.ranged = s == Ranged && self.get(Ranged).is_some();
            if self.dual && !self.dagger_fits() {
                self.hold_dagger(false);
            }
        }
    }
    /// The off-hand dagger needs a one-handed blade in the main hand.
    pub(super) fn dagger_fits(&self) -> bool {
        self.count(Dagger) > 0
            && self.get(Off).is_none()
            && matches!(self.get(Main), Some(Sword | Blessed | Ainkurn))
    }
    /// Torso class (p. 350). The cap only covers head and eye attacks.
    pub fn armor(&self) -> u8 {
        self.get(Body).map_or(0, Item::class)
    }
    pub fn break_armor(&mut self) {
        self.shatter(Body);
    }
    pub fn break_armor_at(&mut self, hit: Attack) {
        // Never consume an unhit piece or a spare, even on simultaneous hits.
        if hit.hits_helmet() {
            self.shatter(Head);
        } else {
            self.break_armor();
        }
    }
    pub fn adjust_load(&self, f: &mut Fighter, limit: u32) {
        let load = self.weight_tenths();
        f.mods.overburdened = load > limit;
        f.mods.speed_divisor = if load >= limit * 2 {
            0
        } else {
            1 << (load.saturating_sub(limit) / 100)
        };
    }
    /// The named relics at work on this body. A weapon or a shield has to be
    /// drawn for it.
    pub(in crate::gate) fn relics(&self) -> impl Iterator<Item = Item> + '_ {
        let drawn = !self.ranged && !self.sheathed;
        Slot::ALL
            .iter()
            .filter(move |s| drawn || !matches!(s, Main | Off))
            .filter_map(|&s| self.get(s))
            .filter(|i| i.relic())
    }
    /// Everything on this body with a rule of its own: the relics, the finds
    /// that have woken, the plain weapons with a habit and Lily's bracelet,
    /// whoever wears it. `Gate::relic` knows for whom it works. A blade or a shield
    /// has to be drawn for it, a gun held ready.
    pub(in crate::gate) fn ruled(&self) -> impl Iterator<Item = Item> + '_ {
        Slot::ALL
            .iter()
            .filter(|s| match s {
                Main | Off => !self.ranged && !self.sheathed,
                Ranged => self.ranged && !self.sheathed,
                _ => true,
            })
            .filter_map(|&s| self.get(s))
            .filter(|i| i.relic() || i.woken() || i.heir().is_some())
    }
    pub fn fighter(&self, wounds: u8, infected: bool) -> Fighter {
        let drawn = !self.ranged && !self.sheathed;
        let (weapon, bonus) = if drawn {
            match self.get(Main) {
                Some(Sword | Blessed | Ainkurn) => (Weapon::Sword, 2),
                Some(Spear) => (Weapon::Spear, 2),
                Some(Hammer | BerserkerHammer) => (Weapon::Hammer, 4),
                Some(Axe) => (Weapon::Battleaxe, 4),
                Some(Claymore) => (Weapon::Greatsword, 4),
                Some(Mace) => (Weapon::Morningstar, 3),
                Some(Staff) => (Weapon::Staff, 3),
                Some(Scythe) => (Weapon::Scythe, 3),
                Some(Halberd) => (Weapon::Halberd, 4),
                Some(Dagger | SisterBlades) => (Weapon::Dagger, 1),
                Some(EvilAxe) => (Weapon::Battleaxe, 3),
                Some(Femur) => (Weapon::Club, 2),
                _ => (Weapon::Unarmed, 0),
            }
        } else {
            (Weapon::Unarmed, 0)
        };
        // Both shields cover the arm alike. Nothing else lives in this slot.
        let shield = drawn && self.get(Off).is_some();
        let two_handed = matches!(weapon, Weapon::Sword | Weapon::Spear) && !shield && !self.dual;

        let mut mods = KNIGHT.mods;
        mods.kit = self.kit(0, false);
        mods.parrying_dagger = weapon == Weapon::Sword && self.dual;
        for r in self.relics() {
            r.restrain(&mut mods.relic);
        }
        for b in self.bargains() {
            b.restrain(&mut mods.relic);
        }
        let mut f = Fighter {
            mods,
            weapon,
            damage: KNIGHT.strength + bonus + u8::from(two_handed),
            wounds,
            armor: self.armor(),
            helmet: self.get(Head).is_some(),
            shield,
            dex: KNIGHT.dex - u8::from(infected),
            wits: KNIGHT.wits + u8::from(self.worn(Amulet)),
            skill: KNIGHT.skill + u8::from(self.worn(Gloves)),
            archery: KNIGHT.archery + u8::from(self.worn(Ring)),
            gear: [Hands, Neck, Slot::Ring].map(|s| self.get(s).and_then(Item::trade)),
            ..KNIGHT
        };
        self.adjust_load(&mut f, 100 * u32::from(KNIGHT.strength));
        f
    }
    pub fn valid(&self) -> bool {
        self.pieces.valid(|i| self.count(i), |i| self.worn(i))
            && (!self.ranged || self.get(Ranged).is_some())
            && super::Gun::ALL.into_iter().all(|gun| {
                use super::ballistics::Equipment;
                self.load(gun).valid(gun)
                    && (self.load(gun).total() == 0 || self.count(gun.item()) > 0)
            })
            && (!self.get(Main).is_some_and(Item::two_hands) || self.get(Off).is_none())
            && (!self.dual || self.dagger_fits())
            && self
                .gear
                .iter()
                .enumerate()
                .all(|(k, i)| i.is_none_or(|i| i.slot() == Some(Slot::ALL[k]) && self.count(i) > 0))
            && Item::ALL.iter().all(|&i| {
                self.order.iter().filter(|&&a| a == i).count() == usize::from(self.count(i) > 0)
            })
            && (!self.lit || self.count(Torch) > 0)
    }
}
/// Supply caches are scenario loot attached to actual scene containers.
pub fn contents(floor: u8, index: usize, name: &str, seed: u64) -> Vec<(Item, u16)> {
    let mut loot = match name {
        "potionminorhealth" => vec![(Minor, 1)],
        "potionhealth" => vec![(Elixir, 1)],
        "potionmajorhealth" => vec![(Major, 1)],
        "potiondisease" => vec![(Remedy, 1)],
        "silvercoins" => vec![(Silver, 3)],
        "silvercoinsstack" => vec![(Silver, 12)],
        "goldbag" => vec![(Gold, 1)],
        "holywater" => vec![(Holy, 1)],
        "stake" => vec![(Stake, 1)],
        "torchu" => vec![(Torch, 1)],
        "shield" => vec![(Shield, 1)],
        "container_fancychest" => vec![(Mail, 1), (Ring, 1), (Arrow, 12), (Elixir, 2)],
        "container_smallchest" => vec![(Gloves, 1), (Amulet, 1), (Major, 1)],
        "fleshchest_md" => vec![(Blessed, 1), (Holy, 1), (Stake, 1), (Major, 1)],
        "container_barrel1" | "container_barrel2" => match (floor, index) {
            (1, 126) => vec![(Helm, 1), (Elixir, 1), (Arrow, 6)],
            (1, 160) => vec![(Spear, 1), (Elixir, 2)],
            (1, 187) => vec![(Shield, 1), (Remedy, 1)],
            (2, 149) => vec![(Mail, 1), (Elixir, 2)],
            (2, 147) => vec![(Holy, 1), (Remedy, 1), (Arrow, 6)],
            _ => vec![(Elixir, 1), (Arrow, 5), (Silver, 4)],
        },
        _ => vec![],
    };
    if loot.len() > 1
        && let Some(item) = finds::find(seed, floor, index)
    {
        loot.push((item, 1));
    }
    loot
}
#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::rpg::dark_ages::{Damage, Defense, RAT, strike};
    #[test]
    fn swap_consume_and_break() {
        let mut b = Bag::default();
        assert!(!b.take(Sword));
        assert!(!b.equip(Mail));
        b.equip(Dagger);
        assert!(b.take(Sword));
        assert!(b.worn(Dagger));
        b.add(Mail, 1);
        b.equip(Mail);
        assert_eq!(b.fighter(2, false).armor, 3);
        b.break_armor();
        assert_eq!(b.count(Mail), 0);
        assert_eq!(b.get(Body), None);
        assert!(b.valid());
    }
    #[test]
    fn stacking_and_roundtrip() {
        let mut b = Bag::default();
        b.add(Elixir, 2);
        b.take(Elixir);
        assert!(b.valid());
        assert_eq!(b.count(Elixir), 5);
        assert_eq!(
            serde_json::from_slice::<Bag>(&serde_json::to_vec(&b).unwrap()).unwrap(),
            b
        );
    }

    #[test]
    fn iron_cap_covers_only_the_head_and_never_adds_innate_soak() {
        let mut b = Bag::default();
        b.add(Helm, 1);
        b.add(Mail, 1);
        b.equip(Helm);
        for (change, rating, cap) in [
            (None, 2, 1),
            (Some(Mail), 3, 1),
            (Some(Mail), 0, 1),
            (Some(Helm), 0, 0),
        ] {
            if let Some(item) = change {
                b.equip(item);
            }
            let f = b.fighter(3, false);
            assert!(!f.vampire);
            assert_eq!(f.innate_soak, 0);
            assert_eq!(f.armor, rating);
            assert_eq!(f.soak(Damage::Lethal, 0, false), rating);
            assert_eq!(f.soak(Damage::Bashing, 0, false), rating + f.stamina);
            assert_eq!(Attack::Head.soak_pool(KNIGHT, f), cap);
            assert_eq!(Attack::Precise.soak_pool(KNIGHT, f), cap);
            assert_eq!(
                f.can_defend(Defense::Block(0), Attack::Head, KNIGHT),
                cap > 0
            );
            assert_eq!(Attack::Bypass.soak_pool(KNIGHT, f), 0);
            assert_eq!(Attack::Shot.soak_pool(KNIGHT, f), rating.saturating_sub(2));
            assert_eq!(f.can_block(Damage::Lethal), rating > 0);
        }
    }

    #[test]
    fn armor_break_removes_only_the_hit_piece_even_after_a_tie_or_reload() {
        for attack in [Attack::Strike, Attack::Head] {
            let mut b = Bag::default();
            b.add(Helm, 2);
            b.add(Cloth, 1);
            b.equip(Helm);
            let mut f = b.fighter(0, false);
            let result = strike(&mut RAT.clone(), &mut f, Defense::None, attack, || 9);
            assert!(result.broken);
            b.break_armor_at(attack);
            b.break_armor_at(attack);
            let b: Bag = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
            let restored = b.fighter(0, false);
            assert_eq!((restored.armor, restored.helmet), (f.armor, f.helmet));
            assert_eq!(b.worn(Helm), attack == Attack::Strike);
            assert_eq!(b.worn(Cloth), attack == Attack::Head);
            assert_eq!(b.spare(Helm), 1);
            assert_eq!(b.spare(Cloth), 1);
            assert!(b.valid());
        }
    }

    #[test]
    fn one_hand_gear_is_inactive_while_sheathed_or_using_the_bow() {
        let mut b = Bag::default();
        assert_eq!(b.fighter(0, false).damage, KNIGHT.strength + 3);
        b.dual = true;
        let f = b.fighter(0, false);
        assert_eq!(f.damage, KNIGHT.strength + 2);
        assert_eq!(f.parry_weapon().weapon, Weapon::Dagger);
        assert!(!b.take(Dagger));
        for ranged in [true, false] {
            b.ranged = ranged;
            b.sheathed = !ranged;
            let f = b.fighter(0, false);
            assert_eq!(f.weapon, Weapon::Unarmed);
            assert!(!f.can_parry() && !f.mods.parrying_dagger);
        }
        b.add(Shield, 1);
        b.equip(Shield);
        let f = b.fighter(0, false);
        assert!(f.shield && !b.dual && !f.mods.parrying_dagger);
        assert_eq!(f.damage, KNIGHT.strength + 2);
        assert_eq!(Attack::Shot.difficulty(RAT, f), 7);
        assert_eq!(Attack::Strike.difficulty(RAT, f), 7);
    }

    /// The hero with that weapon in hand, alone or beside a shield.
    fn armed(item: Item, shield: bool) -> Fighter {
        let mut b = Bag::default();
        b.add(item, 1);
        if !b.worn(item) {
            b.equip(item);
        }
        if shield {
            b.add(Shield, 1);
            b.equip(Shield);
        }
        b.fighter(0, false)
    }
    fn melee_weapons() -> impl Iterator<Item = Item> {
        Item::ALL.iter().copied().filter(|i| i.slot() == Some(Main))
    }

    /// Everybody strikes at 2 m. The halberd of a hero adds a metre, its card
    /// says so and no other one does.
    #[test]
    fn only_the_halberd_card_promises_a_longer_reach() {
        use super::super::Resident::{Adept, Archivist, Buried, Cantor, Curator};
        let cards = melee_weapons().map(|i| (armed(i, false).weapon, i.note()));
        let scythes = [Archivist, Curator, Cantor, Buried, Adept];
        let foes = scythes.map(|r| (r.fighter().weapon, r.tip().1));
        for (weapon, text) in cards.chain(foes) {
            // The longer one is for heroes alone, see `Gate::attack_range`.
            assert_eq!(Attack::Strike.range(weapon), 2., "{text}");
            let longer = text.contains("Reaches 3 m.");
            assert_eq!(longer, weapon == Weapon::Halberd, "{text}");
            assert!(longer || !text.to_lowercase().contains("reaches"), "{text}");
        }
    }

    #[test]
    fn weapon_cards_show_the_values_the_rules_use() {
        // The blessed sword's card points to the broadsword.
        for item in melee_weapons().filter(|&i| i != Blessed) {
            let (card, f) = (item.note(), armed(item, false));
            let beside_a_shield = armed(item, true);
            let one_hand = beside_a_shield.weapon == f.weapon;
            let least = if one_hand { beside_a_shield } else { f };
            let kind = match Attack::Strike.damage_type(f) {
                Damage::Bashing => "bashing",
                _ => "lethal",
            };
            let damage = format!("Strength + {} {kind}", least.damage - f.strength);
            assert!(card.contains(&damage), "{card}");
            assert_eq!(card.contains("Two hands."), !one_hand, "{card}");
            if let Some((bonus, _)) = card.split_once(" two-handed") {
                let both = (f.damage - f.strength).to_string();
                assert!(bonus.ends_with(&both), "{card}");
            }
            let pierce = Attack::Strike.piercing(f);
            assert_eq!(card.contains("Piercing"), pierce > 0, "{card}");
            assert!(card.contains(&format!("Piercing {pierce}")) || pierce == 0);
        }
        let (sword, mace) = (armed(Sword, false), armed(Mace, false));
        let guard = |k: Attack| k.difficulty(RAT, sword) - k.difficulty(RAT, mace);
        assert_eq!((guard(Attack::Strike), guard(Attack::Throw)), (1, 0));
        let card = Sword.note();
        assert!(card.contains("+1 difficulty to hit you in melee"), "{card}");
    }

    #[test]
    fn gun_cards_show_the_values_the_rules_use() {
        use super::super::{Gun, ballistics::Equipment};
        for gun in Gun::ALL {
            let (p, card) = (gun.profile(), gun.item().note());
            let rating = format!("{} lethal / {} m / {}", p.damage, p.range, p.capacity);
            assert!(card.starts_with(&rating), "{card}");
            assert_eq!(card.contains("+1"), p.chamber, "{card}");
            assert_eq!(card.contains("Burst and auto"), p.automatic, "{card}");
        }
        let shot = Attack::Shot;
        let rating = format!("{} lethal", shot.rated_damage(KNIGHT));
        assert!(Bow.note().starts_with(&rating));
        let pierce = format!("Piercing {}", shot.piercing(KNIGHT));
        assert!(Bow.note().contains(&pierce));
    }

    #[test]
    fn the_shield_note_leaves_out_the_attackers_it_does_not_hamper() {
        use vtm_game::rpg::firearms::{Gun, Mode};
        let mut b = Bag::empty();
        b.add(Shield, 1);
        let bare = b.fighter(0, false);
        b.equip(Shield);
        let f = b.fighter(0, false);
        for (firearms, attacks) in [
            (
                false,
                [
                    Attack::Strike,
                    Attack::Hold,
                    Attack::Shot,
                    Attack::Throw,
                    Attack::Jet,
                ]
                .as_slice(),
            ),
            (
                true,
                &[
                    Gun::Pistol.shot(Mode::Single),
                    Attack::StakeBolt,
                    Attack::Grenade,
                ],
            ),
        ] {
            for k in attacks {
                assert_eq!(k.traits(KNIGHT).2 == "Firearms", firearms, "{k:?}");
                let added = k.difficulty(KNIGHT, f) - k.difficulty(KNIGHT, bare);
                assert_eq!(added, u8::from(!firearms), "{k:?}");
            }
        }
        let note = Shield.note();
        assert!(
            note.starts_with("Attackers without firearms face +1 difficulty."),
            "{note}"
        );
    }

    #[test]
    fn weapon_notes_show_the_damage_in_one_hand_and_in_two() {
        for i in [Sword, Spear, Ainkurn] {
            let mut b = Bag::empty();
            b.add(i, 1);
            b.add(Shield, 1);
            b.equip(i);
            let two = b.fighter(0, false).damage - KNIGHT.strength;
            b.equip(Shield);
            let one = b.fighter(0, false).damage - KNIGHT.strength;
            let text = format!("Strength + {one} lethal, +{two} two-handed.");
            assert!(i.note().starts_with(&text), "{}: {}", i.name(), i.note());
        }
    }

    /// A piece with a rule of its own says it behind its numbers. The words are
    /// the ones the rules were built from.
    #[test]
    fn a_woken_piece_says_its_numbers_and_its_rule() {
        let rules = [
            (
                Gallows,
                "Walk up to 3 m with a foe you hold. Allies hit it with +2 damage dice.",
            ),
            (
                Wrestler,
                "While you hold a foe, the first blow aimed at you each round strikes the foe you hold.",
            ),
            (Fang, "A vampire can bite a foe that an ally is holding."),
            (
                Warden,
                "A foe that would pass within 2 m of you to reach an ally attacks you instead.",
            ),
            (
                Bell,
                "Your Sweep also knocks down up to 2 more foes within 2 m.",
            ),
            (
                Wind,
                "Dodge a close blow by 2 or more and you stand behind the attacker.",
            ),
            (
                Raven,
                "After a clean defense, Riposte may strike any foe within reach.",
            ),
            (
                Sentinel,
                "Stand still since your last turn and your second and third Parry lose no dice.",
            ),
            (
                Yew,
                "Delay with a bow drawn: shoot the first foe that comes at you or an ally within 10 m, before it strikes.",
            ),
            (
                Boar,
                "Start your turn 4 m away, close in and wound a foe: it falls.",
            ),
            (
                FineCut,
                "Foes hurt by a called shot lose 1 health when they next walk.",
            ),
            (
                Mercy,
                "Once a fight for each ally: end your walk beside them to free them and get them up.",
            ),
            (Dagger, "Against a held foe it ignores armour."),
            (
                Spear,
                "Delay: strike the first foe that comes within reach, before it strikes.",
            ),
            (Staff, "Parry by 2 or more and the attacker stumbles."),
            (
                Hammer,
                "A Great blow that wounds makes the foe act last next round.",
            ),
            (
                Claymore,
                "A Great blow that kills carries its spare damage to the next foe in reach.",
            ),
            (Scythe, "Wound a leg and the foe falls."),
            (Halberd, "Reaches 3 m."),
            (Shotgun, "Within 3 m a hit drives the foe back 2 m."),
            (AutoShotgun, "Within 3 m a hit drives the foe back 2 m."),
        ];
        let said: Vec<_> = rules.iter().map(|r| r.0).collect();
        for item in Item::ALL {
            assert_eq!(said.contains(item), item.woken(), "{}", item.name());
        }
        for (item, rule) in rules {
            let note = item.note();
            let numbers = note.strip_suffix(rule).unwrap_or_else(|| panic!("{note}"));
            assert!(numbers.ends_with(". "), "{note}");
            assert!(!note.contains(['!', '–', '—']), "{note}");
            let Some(t) = item.trade() else { continue };
            let dice = if t.dice == 1 { "die" } else { "dice" };
            assert!(
                numbers.contains(&format!(" +{} {dice}, ", t.dice)),
                "{note}"
            );
            assert!(numbers.ends_with(" -1. "), "{note}");
        }
        // The other finds are the trade and nothing else.
        for item in finds::placed(1).chain((0..24).map(|i| finds::later(1, i))) {
            assert_eq!(
                item.note().contains("  /  -1 "),
                !item.woken(),
                "{}",
                item.note()
            );
        }
    }

    #[test]
    fn fever_suppresses_footwork_and_load_slows_movement() {
        let mut b = Bag::default();
        let dodge = Defense::Dodge(0);
        assert!(b.fighter(0, false).defense_specialty(dodge));
        assert!(!b.fighter(0, true).defense_specialty(dodge));
        for (load, movement) in [(300, 16.), (301, 16.), (400, 8.), (500, 4.), (600, 0.)] {
            b.add(Arrow, (load - b.weight_tenths()) as u16);
            let f = b.fighter(0, false);
            assert_eq!(f.movement(), movement);
            assert_eq!(f.mods.overburdened, load > 300);
        }
    }

    /// Every blade that is harder to strike past says so, and nothing else.
    #[test]
    fn a_card_promises_a_guard_only_where_the_rules_give_one() {
        let hard = |i| Attack::Strike.difficulty(RAT, armed(i, false));
        // The blessed sword's card points to the broadsword.
        for item in melee_weapons().filter(|&i| i != Blessed) {
            let says = item.note().contains("+1 difficulty to hit you in melee");
            assert_eq!(says, hard(item) > hard(Mace), "{}", item.note());
        }
    }
}
