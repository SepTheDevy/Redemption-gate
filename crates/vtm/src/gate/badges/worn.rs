//! What relics, bargains and gem stones keep up on heroes and on foes.
//!
//! Only what outlasts the blow that made it has a mark. The words of a price
//! stay when the piece has been taken off, because the price stays as well.
use super::*;
use inventory::gems::Family;
use relics::{Bargain, styles::Manner};

type List = Vec<Badge>;

/// The mark of a relic, or of any other piece with a rule of its own.
fn piece(item: Item, text: &'static str) -> Badge {
    Badge::new(item.icon(), item.name(), text)
}

/// The mark of a bargain. The gear that carries it lends it a picture.
fn bargain(g: &Gate, i: usize, b: Bargain, text: &'static str) -> Badge {
    let bag = g.kit_bag(i);
    let mut worn = bag.pieces.0.iter().filter(|p| p.active(bag, false));
    let icon = worn
        .find(|p| p.bargain() == Some(b))
        .map_or("bondsIcon", |p| p.item.icon());
    Badge::new(icon, b.name(), text)
}

/// On a member of the party.
pub(super) fn wearer(g: &Gate, i: usize, list: &mut List) {
    let left = g.rage_rounds(i);
    if left > 0 {
        let text = if g.numb(i) {
            "2 more attack dice and no wound penalties. No defense"
        } else {
            "No defense"
        };
        list.push(bargain(g, i, Bargain::Muzzle, text).until(Lasts::Rounds(left)));
    }
    if let Some(lasts) = Lasts::span(g.burnt_out(i), g.candle_burns(i)) {
        let b = bargain(g, i, Bargain::Candle, "No turn and no defense");
        list.push(b.until(lasts));
    }
    if let Some(foe) = g.sworn(i) {
        let text = if g.bargain(i, Bargain::Sworn) {
            "2 more attack dice against {}, 2 fewer against others"
        } else {
            "2 fewer attack dice against anyone but {}"
        };
        list.push(bargain(g, i, Bargain::Sworn, text).about(foe));
    }
    if let Some(foe) = g.oath_foe(i)
        && g.burdened(i, Item::Knot)
    {
        let text = "2 fewer attack dice against anyone but {}";
        list.push(piece(Item::Knot, text).about(foe));
    }
    if g.jacket_penalty(i) {
        let text = "One defense die fewer until Pink acts";
        list.push(piece(Item::Jacket, text));
    }
    let loans = g.loans(i);
    if loans > 0 {
        let text = "Potence and Celerity on credit. 2 blood each are due after the fight";
        let b = bargain(g, i, Bargain::Moneylender, text);
        list.push(b.number(loans).until(Lasts::Fight));
    }
    stones(g, i, list);
}

/// Two styles of the gem stones remember something from turn to turn.
fn stones(g: &Gate, i: usize, list: &mut List) {
    let memory = &g.units[i].condition.relics.styles;
    if memory.dice > 0
        && let Some(stone) = g.stone(i, Family::Diamond)
    {
        let text = "Extra dice on your next attack. A fall or a hold loses them";
        list.push(Badge::new(stone.icon(), "Vigil", text).number(memory.dice));
    }
    if let Some(last) = memory.last
        && g.colours(i).rosary()
    {
        let text = match last {
            Manner::Blow => "Last action a blow. Any other kind of attack gets 2 more dice",
            Manner::Shot => "Last action a shot. Any other kind of attack gets 2 more dice",
            Manner::Grip => "Last action a grip. Any other kind of attack gets 2 more dice",
            Manner::Trick => "Last action a trick. Any other kind of attack gets 2 more dice",
            Manner::Guard => "Last action full defense. Your next attack gets 2 more dice",
        };
        list.push(Badge::new("reliquaryStJohnIcon", "Rosary", text));
    }
}

/// On a foe. The one who gains by it is named.
pub(super) fn target(g: &Gate, n: usize, list: &mut List) {
    for i in 0..g.team() {
        if g.sworn(i) == Some(n) && g.bargain(i, Bargain::Sworn) {
            let text = "{} has 2 more attack dice against it";
            list.push(bargain(g, i, Bargain::Sworn, text).about(i));
        }
        if g.oath_foe(i) == Some(n) && g.relic(i, Item::Knot) {
            list.push(piece(Item::Knot, "Goes for {} alone").about(i));
        }
        if g.pelt_returns(i, n) && g.relic(i, Item::Pelt) {
            let text = "{} has 2 more attack dice on the next attack against it";
            list.push(piece(Item::Pelt, text).about(i));
        }
    }
    if g.finger_on(n) {
        let text = "If it falls first, its body gets up and fights for you";
        list.push(piece(Item::Finger, text));
    }
    if g.open_wound(n).is_some() {
        let text = "Loses 1 health when it next walks";
        list.push(piece(Item::FineCut, text));
    }
    if g.blade_in(n).is_some() {
        let text = "A close hit by another ally deals 2 more damage dice";
        list.push(piece(Item::SisterBlades, text).until(Lasts::Rounds(1)));
    }
    if let Some(lasts) = g.slowed(n) {
        let b = Badge::new(Item::Hammer.icon(), "Slowed", "Acts last");
        list.push(b.until(lasts));
    }
}
