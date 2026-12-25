//! What one thing is worth in silver before its quality counts. Prices that
//! a merchant of the original game asks are fixed, a test compares them with
//! the shops. Everything else is set to fit them and may be changed freely.
use super::*;
use Item::*;

/// Price, then how many that price buys, then the kinds.
pub(super) type Row = (u16, u16, &'static [Item]);

pub(super) const TABLE: &[Row] = &[
    // Sold by a merchant.
    (4, 1, &[Minor, Remedy]),
    (8, 1, &[Elixir, Stake, Dagger]),
    (12, 1, &[Helm]),
    (14, 1, &[Major]),
    (16, 1, &[Holy, Shield, Spear]),
    (18, 1, &[Sword]),
    (34, 1, &[Mail]),
    (55, 1, &[Bracelet]),
    (6, 1, &[Flask]),
    (4, 8, &[Arrow]),
    (105, 1, &[Revolver]),
    (135, 1, &[Pistol]),
    (190, 1, &[Shotgun]),
    (285, 1, &[Rifle]),
    (315, 1, &[Smg]),
    (380, 1, &[Assault]),
    (20, 15, &[Nine]),
    (12, 6, &[Cartridges]),
    (21, 7, &[HeavyRounds]),
    (44, 22, &[RifleAmmo]),
    (48, 20, &[Shells]),
    // Set to fit. Weapons follow their damage, armour its class.
    (2, 1, &[Torch]),
    (10, 1, &[Staff]),
    (20, 1, &[Bow]),
    (22, 1, &[Mace]),
    (26, 1, &[Scythe]),
    (28, 1, &[Halberd, Hammer]),
    (30, 1, &[Axe]),
    (36, 1, &[Claymore]),
    (165, 1, &[Magnum]),
    (170, 1, &[HeavyPistol]),
    (240, 1, &[Compact]),
    (260, 1, &[AutoShotgun]),
    (12, 1, &[Jerkin]),
    (14, 1, &[Cloth]),
    (18, 1, &[Pilgrim]),
    (20, 1, &[Quilted]),
    (28, 1, &[Acolyte]),
    (40, 1, &[Brigandine, Oilskin]),
    (42, 1, &[Splint]),
    (44, 1, &[BoneMail]),
    (55, 1, &[Riding]),
    (64, 1, &[Cuirass]),
    (75, 1, &[SoftVest]),
    (78, 1, &[Harness]),
    (95, 1, &[Plate, Siege]),
    (110, 1, &[Flak]),
    (130, 1, &[Carrier]),
    (170, 1, &[Tactical]),
    (16, 1, &[Kettle]),
    (20, 1, &[Sallet]),
    (24, 1, &[Visor]),
    (40, 1, &[Courier]),
    (60, 1, &[Ballistic]),
    (10, 1, &[Boots]),
    (14, 1, &[Slippers, Buskins]),
    (22, 1, &[Sabatons]),
    (24, 1, &[Waders]),
    (30, 1, &[Runners]),
    (36, 1, &[Treads]),
    (40, 1, &[Gloves, Amulet, Ring]),
    (
        60,
        1,
        &[ScrollVigor, ScrollWild, ScrollVeil, ScrollCourt, ScrollRite],
    ),
];
/// Gloves, necklaces and rings that trade one skill for another.
pub(super) const FINDS: u16 = 40;
/// Stones by tier.
pub(super) const STONES: [u16; 5] = [10, 20, 35, 55, 80];
/// London and New York ask more for these.
pub(super) const MODERN_FINDS: u16 = 80;
pub(super) const MODERN: &[Row] = &[(24, 1, &[Flask])];
/// Nobody buys these: money itself, and the two blades of the story.
pub(super) const NOT_FOR_SALE: &[Item] = &[Silver, Gold, Blessed, Ainkurn];

/// Per cent of the plain price.
pub(super) const fn quality(q: inventory::forge::Quality) -> u32 {
    use inventory::forge::Quality::*;
    match q {
        Common => 100,
        Fine => 125,
        Rare => 150,
        Epic => 175,
        Relic => 200,
    }
}
