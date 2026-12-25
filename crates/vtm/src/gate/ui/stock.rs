//! The icons any window may ask for, read before one is opened.
use crate::gate::{discipline::Art, inventory::Item};
use std::sync::LazyLock;

/// Icons that belong to neither an item nor a discipline. A name that is
/// spelled in two ways stands here twice, as it is asked for.
const OTHERS: [&str; 103] = [
    "ShieldCrossIcon",
    "ShieldNormanIcon",
    "CelerityIcon",
    "FortitudeIcon",
    "EyesOfTheBeastIcon",
    "TrueSightIcon",
    "AtrophyIcon",
    "DaggerThornsIcon",
    "scorpionsTouchIcon",
    "PotenceIcon",
    "BloodStaminaIcon",
    "beckoningIcon",
    "bondsIcon",
    "bloodRageIcon",
    "FlashIcon",
    "boneKeyIcon",
    "mirrorVisageIcon",
    "earthMeldIcon",
    "vigorMortisIcon",
    "etriusJournalIcon",
    "bloodHealingIcon",
    "trueFaithIcon",
    "BloodStrengthIcon",
    "BookIcon",
    "CloakOfShadowsIcon",
    "GauntletsDodgeIcon",
    "GauntletsStaminaIcon",
    "GiovanniAccessCodesIcon",
    "JournalIcon",
    "ShortBowIcon",
    "ammoStakesIcon",
    "archersSwordIcon",
    "auraPerceptionIcon",
    "bloodDexterityIcon",
    "bloodStrengthIcon",
    "brassKnucklesIcon",
    "cloakOfShadowsIcon",
    "compositeBowIcon",
    "cursorAttack",
    "cursorDefault",
    "cursorUse",
    "devNullTransmitterIcon",
    "feedingIcon",
    "ferrelClawsIcon",
    "fortitudeIcon",
    "heightenedSensesIcon",
    "journalIcon",
    "lucretiasHeartIcon",
    "pocketWatchIcon",
    "quarterstaffIcon",
    "reliquaryStJohnIcon",
    "sapGlovesIcon",
    "shamblingHordesIcon",
    "spsbcharacterbuttondep",
    "spsbinventorybuttondep",
    "swordBastardIcon",
    "swordBroadIcon",
    "swordScimitarIcon",
    "throwingKnifeIcon",
    "EyesOfTheSerpentIcon",
    "FXsummonedIcon",
    "Pistol9mmIcon",
    "TongueOfTheAspIcon",
    "WoodBucklerIcon",
    "acidicTouchIcon",
    "assaultBootIcon",
    "aweIcon",
    "bloodStoneIcon",
    "cloakOfShadowsDIcon",
    "cloakTheGatheringIcon",
    "commandIcon",
    "decayIcon",
    "diamondsIcon",
    "drawingOutTheBeastIcon",
    "dreadGazeIcon",
    "emeraldsIcon",
    "entrancementIcon",
    "eyesOfTheBeastIcon",
    "feralWhispersIcon",
    "fireballIcon",
    "hunterBootIcon",
    "invisibilityIcon",
    "majestyIcon",
    "mesmerizeIcon",
    "mistFormIcon",
    "possessionIcon",
    "psychicProjectionIcon",
    "quellTheBeastIcon",
    "roadBootIcon",
    "rubiesIcon",
    "runnerBootIcon",
    "sapphiresIcon",
    "shapeOfTheBeastIcon",
    "skinOfTheAdderIcon",
    "spiritsTouchIcon",
    "steelBootIcon",
    "subsumeSpiritIcon",
    "summonSoulIcon",
    "theftOfVitaeIcon",
    "turnToDustIcon",
    "vesperBootIcon",
    "walkTheAbyssIcon",
    "wharfBootIcon",
];

static NAMES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    let mut names: Vec<_> = (OTHERS.into_iter())
        .chain(Item::ALL.iter().map(|i| i.icon()))
        .chain(Art::ALL.iter().map(|a| a.icon()))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
});

pub(in crate::gate) fn names() -> &'static [&'static str] {
    &NAMES
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_icon_comes_once() {
        let seen = names();
        assert!(seen.is_sorted() && seen.windows(2).all(|w| w[0] != w[1]));
        assert!(seen.contains(&Item::Sword.icon()));
    }

    /// An icon that is not in the stock is read when its window opens, and
    /// holds up the game for three milliseconds and more.
    #[test]
    fn every_icon_in_the_source_is_in_the_stock() {
        fn icons(folder: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(folder).expect("the source").flatten() {
                let path = e.path();
                if path.is_dir() {
                    icons(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("text");
                    let words = text.split('"').filter(|w| {
                        w.len() > 6
                            && (w.ends_with("Icon") || w.starts_with("cursor"))
                            && w.bytes().all(|b| b.is_ascii_alphanumeric())
                    });
                    out.extend(words.map(str::to_owned));
                }
            }
        }
        let mut found = vec![];
        icons(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gate"),
            &mut found,
        );
        assert!(found.len() > 100, "{}", found.len());
        found.retain(|name| !names().contains(&&**name));
        assert!(found.is_empty(), "{found:?}");
    }
}
