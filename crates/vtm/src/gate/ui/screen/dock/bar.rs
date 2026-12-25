//! The bar: cells, dividers, lock, rows and pages. What stands here is decided
//! by `view::bar`, where it stands by `lay`.
use super::{Dock, lay::Spot};
use crate::gate::{
    Gate,
    ui::{
        look::{Dues, Paint, Power, Shine, sign::Sign},
        spot::{Id, Rect, Traits},
        view::{
            Toll,
            bar::{self, Cell, Held, View},
        },
    },
};

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    let v = bar::view(g, &p.ui.screen);
    let held = p.ui.screen.bar.held;
    let over = match held {
        Some(Held::Thing(_, over)) => over,
        _ => None,
    };
    // A pulled divider takes its cells along before it is let go.
    let group = dock.group.with_cuts(v.cuts);
    let at = |spot| dock.inside(group.at(spot));
    let tray = dock.inside(group.tray());
    p.tray(tray, !v.locked);
    p.put(tray, bar::GROUND, Traits::NONE);
    for (n, cell) in (0..).zip(&v.cells) {
        let r = at(Spot::Cell(n));
        p.slot(r, cell.id, &power(cell, &v, over == Some(n)));
        // While something is carried the whole cell takes it.
        if cell.variants && !cell.lifted && p.ui.carry.is_none() {
            p.forms(r, bar::more(n), cell.off.is_some());
        }
    }
    if v.arranged {
        for n in 0..2 {
            // The line is thin, the hand gets the whole gap.
            let [x, y, w, h] = at(Spot::Divider(n));
            let grip = [x - 2.5 * w, y, 6. * w, h];
            p.divider(grip, Id::Divider(n), !v.locked);
        }
        for (r, right) in ends(&v, at) {
            p.onward(r, right);
        }
    }
    p.seam(dock.inside(group.rail()));
    p.bolt(at(Spot::Lock), v.lock.id, !v.locked);
    for (spot, knob, sign) in [
        (Spot::Plus, v.plus, Sign::Plus),
        (Spot::Minus, v.minus, Sign::Minus),
    ] {
        let [x, y, w, h] = at(spot);
        let by = if knob.off.is_some() { 0.6 } else { 1. };
        p.faded(by, |p| {
            p.round([x + w / 2., y + h / 2.], w, knob.id, sign, false, knob.off);
        });
    }
    for (n, tab) in (0..).zip(&v.tabs) {
        p.bar_page(at(Spot::Tab(n)), tab.id, tab.name, tab.on);
    }
    if let Some(name) = v.plate {
        // In the free room between the last page and the end of the bar.
        let [x, y, w, h] = at(Spot::Tab(5));
        let gap = at(Spot::Tab(5))[0] - at(Spot::Tab(4))[0] - w;
        let from = x + w + 4. * gap;
        p.bar_plate([from, y, tray[0] + tray[2] - from, h], bar::PLATE, name);
    }
}

#[cfg(test)]
mod tests;

/// Where the parts go on: the cells at their ends, in the first row.
fn ends(v: &View, at: impl Fn(Spot) -> Rect) -> impl Iterator<Item = (Rect, bool)> {
    let starts = [0, v.cuts[0], v.cuts[1], super::lay::COLUMNS];
    (0..3).flat_map(move |d| {
        let ends = [starts[d], starts[d + 1].saturating_sub(1)];
        let there = [0, 1].map(|n| {
            let is = v.more[d][n] && starts[d] < starts[d + 1];
            is.then(|| (at(Spot::Cell(ends[n])), n == 1))
        });
        there.into_iter().flatten()
    })
}

fn power<'c>(cell: &'c Cell, v: &View, under: bool) -> Power<'c> {
    Power {
        icon: cell.icon.unwrap_or(""),
        key: &cell.key,
        count: cell.count,
        dues: match cell.mark {
            Some(Toll::Action) => Dues::Action,
            Some(Toll::Blood) => Dues::Blood,
            Some(Toll::Will) => Dues::Will,
            Some(Toll::Move) => Dues::Move,
            Some(Toll::Arrows) => Dues::Arrows,
            None => Dues::Free,
        },
        plus: cell.variants,
        off: cell.off,
        on: cell.aimed,
        lasts: cell.running,
        kept: cell.kept,
        fresh: cell.fresh,
        second: cell.second.unwrap_or(""),
        times: cell.times,
        rest: None,
        shine: if v.preview && (under || cell.lifted) {
            Shine::Now
        } else if cell.lifted {
            Shine::Taken
        } else if cell.changed {
            Shine::Goal
        } else {
            Shine::None
        },
    }
}
