//! Every wait of a fight, in milliseconds. The rules name their waits here and
//! nowhere else, so the pace of a fight can be read and changed in one place.
use std::ops::RangeInclusive;

/// Nothing to show: the rules go on with the next step.
pub(in crate::gate) const NEXT: u32 = 1;
/// An enemy looks around before acting.
pub(in crate::gate) const THINK: u32 = 200;
/// From the impact of an own blow until the figure can act again.
const AFTER_BLOW: u32 = 250;
/// The same after a kill. The fall goes on by itself.
const AFTER_KILL: u32 = 300;
/// After a blow of somebody we do not command.
const AFTER_FOE: u32 = 300;
/// Between two blows that land at the same moment.
pub(in crate::gate) const TOGETHER: u32 = 120;
/// A foe goes on after our covering shot.
pub(in crate::gate) const RESUME: u32 = 100;
/// An enemy takes its guard or gets up.
pub(in crate::gate) const GUARD: u32 = 200;
/// An enemy uses a power, longer when there is fire or theft to see.
pub(in crate::gate) const POWER: u32 = 250;
pub(in crate::gate) const GREAT_POWER: u32 = 400;
/// An own power until its harm shows.
const OWN_POWER: u32 = 380;
/// Loading a weapon.
pub(in crate::gate) const RELOAD: u32 = 600;
/// A save from before the shorter wait may hold this much.
pub(in crate::gate) const RELOAD_SAVED: u32 = 800;
/// The first command of a fight waits this long at most for figures that get up.
pub(in crate::gate) const RISE: u32 = 900;
/// A swing of a figure without a clip, and where its blow may land.
pub(in crate::gate) const SWING: u32 = 650;
pub(in crate::gate) const CONTACT: RangeInclusive<u32> = 170..=550;
/// The sound of a swing starts this long before the blow lands.
pub(in crate::gate) const SWING_SOUND: u32 = 145;
pub(in crate::gate) const BOW_SOUND: u32 = 165;
/// The torch of Anezka meets its foe at this moment of the clip.
pub(in crate::gate) const TORCH: u32 = 500;

/// The Beast breaks loose. Its clip may be shorter or longer than that.
pub(in crate::gate) const FRENZY: RangeInclusive<u32> = 700..=1600;

/// The choices of the setting "Enemy turns", in thousandths of the normal speed.
pub(in crate::gate) const SPEEDS: [(&str, u32); 3] =
    [("Normal", 1_000), ("Quick", 1_600), ("Fastest", 2_500)];
/// Space during a foe's turn.
pub(in crate::gate) const HURRY: u32 = 4;
/// Holding the key counts after this time, so that the press that ended the own turn does not.
pub(in crate::gate) const HOLD: u32 = 300;
/// A second press this soon was a nervous one. It ends no turn.
pub(in crate::gate) const QUIET: u32 = 300;

/// The wait after wounds were dealt.
pub(in crate::gate) fn after_wounds(own: bool, killed: bool) -> u32 {
    match (own, killed) {
        (_, true) => AFTER_KILL,
        (true, _) => AFTER_BLOW,
        _ => AFTER_FOE,
    }
}

/// The wait until the harm of a power shows.
pub(in crate::gate) fn power(own: bool) -> u32 {
    if own { OWN_POWER } else { GREAT_POWER }
}
