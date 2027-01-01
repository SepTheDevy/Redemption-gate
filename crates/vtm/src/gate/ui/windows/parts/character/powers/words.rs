//! What a card says about a power in a few words. The whole text of the game
//! stands beside it.
use crate::gate::{
    discipline::Art,
    vitae::Power::{self, *},
};

pub(super) fn brief(p: Power) -> &'static str {
    match p {
        Mend => "Heals one level of wounds",
        Strength => "+1 Strength for this scene",
        Feed => "Hold, Clinch or Tackle first",
        Potence => "Sure successes with Strength",
        Celerity => "One more blow after the turns",
        Fortitude => "Sure successes on one soak",
        Senses => "Sees twice as far",
        Soul => "+1 or +2 dice on the next attack",
        Silence => "Moves without a sound",
        Unseen => "Unseen until you attack",
        Feral => "Claws, Strength + 1 damage",
        Hordes => "Raises up to 2 bodies",
        Art(a) => art(a),
    }
}
fn art(a: Art) -> &'static str {
    match a {
        Art::Touch => "1 to 2 dice for your defense",
        Art::Invade => "No defense for the next attack",
        Art::Flight => "Allies gain 1 defense die",
        Art::Mask => "Next attacker loses up to 3 dice",
        Art::Vanish => "Unseen until your next action",
        Art::Cloak => "Hides companions nearby",
        Art::Seal => "A corpse blocks up to 3 dice",
        Art::Familiar => "1 defense die for this fight",
        Art::Exorcise => "A mortal loses an action",
        Art::Possess => "Raised dead grow stronger",
        Art::Flame => "Hurls aggravated fire",
        Art::Decay => "Ruins armour or a weapon",
        Art::Gnarl => "Wood cannot parry or block",
        Art::Acid => "Aggravated unarmed damage",
        Art::Atrophy => "Withers an arm by touch",
        Art::Dust => "Ages a living foe",
        Art::Whisper => "Distracts a foe with vermin",
        Art::Call => "A swarm hinders foes nearby",
        Art::Song => "Silences powers for 2 turns",
        Art::Subsume => "+2 dice on the next hit",
        Art::Unleash => "A foe rages and cannot defend",
        Art::Eyes => "Sees 21 m in the dark",
        Art::Meld => "Sinks into the ground",
        Art::WolfForm => "Double speed and claws",
        Art::Mist => "Mundane attacks pass through",
        Art::Awe => "Foes lose 2 dice against you",
        Art::Gaze => "A foe loses attack dice",
        Art::Charm => "A lesser foe stands down",
        Art::Summon => "Calls a distant foe closer",
        Art::Majesty => "Foes need Courage to attack",
    }
}
