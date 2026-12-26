//! Five loose jewels of one cut become one of the next, as at the old bench.
//! The line shows the new jewel before it is made.
use super::*;
use crate::gate::ui::menu::Line;
use inventory::Item;

/// The line in the menu of a jewel in somebody's bag.
pub(in crate::gate) fn row(g: &Gate, who: Person, gem: Item) -> Line {
    let more = |rows| Line::more("Recut five", rows).sign(Sign::Swap);
    let short = |why: &str| why.strip_suffix('.').unwrap_or(why).to_owned();
    if let Err(why) = g.may_rework() {
        return more(vec![]).off(&short(&why));
    }
    let i = g.campaign.party.index(who).unwrap_or(0);
    match g.sheet_of(i).recipe(gem) {
        Err(why) => more(vec![]).off(&short(why)),
        Ok(new) => {
            let does = super::super::super::Deed::Bag(Deed::Recut(who, gem, new));
            let mut line = Line::new(new.name(), Does::Order(Order::Deed(does)));
            line.icon = Some(new.icon());
            more(vec![line.note("5 become 1")])
        }
    }
}
pub fn run(g: &mut Gate, h: &Handle, who: Person, gem: Item, new: Item) {
    // Why it was refused stands in the line of the game.
    let _ = g.rework(h, |c| {
        let k = c.party.index(who).ok_or("Nobody there.")?;
        c.swap_sheet(k);
        let done = c.recut(gem, new);
        c.swap_sheet(k);
        done?;
        Ok(format!("Five of {} became {}.", gem.name(), new.name()))
    });
    g.items.stale();
}
