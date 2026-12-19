//! Worth and prices.

use vtm_formats::ent::effects::Effect;

use super::data::{ItemEffect, flag};

/// Worth of one effect for an item of amount `a`: with a duration d ≠ 0, dc · value · d · a;
/// otherwise pc · value; value is the effect's value field as a real (not rounded first), the product in double
/// precision, then truncated toward zero to an integer on its own. An effect not in `effects.ned` is worth 0.
pub fn effect_worth(effect: &ItemEffect, data: Option<&Effect>, amount: i32) -> i64 {
    let Some(e) = data else { return 0 };
    let value = f64::from(effect.value);
    let w = if effect.duration_ms != 0 {
        f64::from(e.dc) * value * f64::from(effect.duration_ms) * f64::from(amount)
    } else {
        f64::from(e.pc) * value
    };
    trunc_i64(w)
}

fn trunc_i64(x: f64) -> i64 {
    // `as` truncates toward zero and saturates (NaN: 0).
    x.trunc() as i64
}

/// Worth from a value and the effects' integer worths: the value, plus the effects when they count, added as
/// integers, and then at least 1. A negative sum for an owned item is not defined by the goldens (I).
fn worth_with(value: i32, effects: Option<i64>) -> i32 {
    match effects {
        None => value,
        Some(e) => {
            let w = i64::from(value).saturating_add(e);
            (w.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32).max(1)
        }
    }
}

/// Worth of a shop offer: its value plus, unless PRECOMPCOST or UNIQUECOST, its effects' worth (the sum of
/// [`effect_worth`]).
pub fn offer_worth(value: i32, flags: u32, effects_worth: i64) -> i32 {
    let counted = flags & (flag::PRECOMPCOST | flag::UNIQUECOST) == 0;
    worth_with(value, counted.then_some(effects_worth))
}

/// Worth of an item the player owns: its value, plus the effects' worth (the sum of [`effect_worth`]) only
/// when IDENTIFIED and neither PRECOMPCOST nor UNIQUECOST.
pub fn owned_worth(value: i32, flags: u32, effects_worth: i64) -> i32 {
    let counted =
        flags & flag::IDENTIFIED != 0 && flags & (flag::PRECOMPCOST | flag::UNIQUECOST) == 0;
    worth_with(value, counted.then_some(effects_worth))
}

fn trunc_i32(x: f64) -> i32 {
    x.trunc().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// f_buy = (M × 0.01) × (−0.6) + 1.3 in double precision.
pub fn buy_factor(m: f32) -> f64 {
    (f64::from(m) * 0.01) * (-0.6) + 1.3
}

/// f_sell = (M × 0.01) × 0.6 + 0.7 in double precision.
pub fn sell_factor(m: f32) -> f64 {
    (f64::from(m) * 0.01) * 0.6 + 0.7
}

/// Buy price: max(1, ⌊f_buy · w′⌋), w′ = w for UNIQUECOST, else ⌊w · r_buy⌋.
pub fn buy_price(worth: i32, flags: u32, buy_rate: f32, m: f32) -> i32 {
    let w = if flags & flag::UNIQUECOST != 0 {
        f64::from(worth)
    } else {
        f64::from(trunc_i32(f64::from(worth) * f64::from(buy_rate)))
    };
    trunc_i32(buy_factor(m) * w).max(1)
}

/// Sell price: max(1, ⌊f_sell · c′⌋), c = ⌊w · r_sell⌋, c′ = c for IDENTIFIED, else ⌊c / 4⌋.
pub fn sell_price(worth: i32, flags: u32, sell_rate: f32, m: f32) -> i32 {
    let c = trunc_i32(f64::from(worth) * f64::from(sell_rate));
    let c = if flags & flag::IDENTIFIED != 0 {
        c
    } else {
        c / 4
    };
    trunc_i32(sell_factor(m) * f64::from(c)).max(1)
}
