//! How the trader's window looks: your goods at the left, his at the right,
//! between them nothing but air, the money and the one button for the wares.
use super::*;
use crate::gate::ui::{
    look::{
        Button as Plate, Item as Look, PRICED, Size,
        hue::{IVORY, LABEL},
        plain, strong,
        stud::Stud,
        title,
    },
    windows::{kinds, tone_of},
};

/// Between the sides and the middle.
const GAP: f32 = 24.;
/// The middle is never narrower than this.
const MIDDLE: f32 = 196.;
/// Below this body width one side is shown at a time.
const BOTH: f32 = 860.;
/// Search field, sorting and filters above a pane.
const TOOLS: f32 = crate::gate::ui::windows::paint::TOOLS;
/// A headed row of sold things.
const BACK: f32 = 111.;
/// The tabs of a market above the trader's side.
const HALVES: f32 = 38.;
const SEARCH_HIS: &str = "Search the trader";

/// How many things stand in a row of each side, for a window this wide.
pub(in crate::gate) fn columns([_, _, w, _]: Rect) -> u16 {
    let body = w - 42.;
    let room = match body >= BOTH {
        true => (body - MIDDLE - 2. * GAP) / 2.,
        false => body - MIDDLE - GAP,
    };
    (((room - 8.) / 50.).floor() as u16).clamp(5, 9)
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let state = &p.ui.screen.windows.trade;
    let (sub, side) = (state.title.clone(), state.side);
    let (keys, says) = g.items_foot(p.ui, WIN);
    let says = says.unwrap_or_default();
    let head = Head {
        title: "Trade",
        sub: &sub,
        foot: Foot { keys, right: &says },
        ..Head::default()
    };
    let cols = columns(p.ui.windows.place(WIN));
    let pane = f32::from(cols) * 50. + 8.;
    p.window(WIN, &head, |p, [x, y, w, h]| {
        if w >= BOTH {
            let right = x + w - pane;
            let middle = [x + pane + GAP, y, w - 2. * (pane + GAP), h];
            yours(g, p, [x, y, pane, h]);
            money(g, p, middle);
            theirs(g, p, [right, y, pane, h], side);
        } else {
            let mw = w - pane - GAP;
            tabs(g, p, [x, y], side);
            let below = [x, y + 38., pane, h - 38.];
            match side {
                Side::Yours => yours(g, p, below),
                Side::Back => g.items_pane(p, below, WIN, 2),
                _ => goods(g, p, below),
            }
            money(g, p, [x + pane + GAP, y, mw, h]);
        }
    });
}

/// Where only one side fits, these choose it.
fn tabs(g: &Gate, p: &mut Paint<'_, '_>, at: [f32; 2], side: Side) {
    let back = g.items_order(Grid::Sold).len();
    let back = match back {
        0 => "Buy back".to_owned(),
        n => format!("Buy back ({n})"),
    };
    let market = g.trade_market();
    let ammo = g.story.market_ammo;
    let trader = !matches!(side, Side::Yours | Side::Back);
    let tab = |of: Side, text, on| Tab {
        id: Id::Button(Button::Other(SIDE + of as u16)),
        text,
        key: "",
        on,
    };
    let mut all = vec![tab(Side::Yours, "Yours", side == Side::Yours)];
    if market {
        all.push(tab(Side::Goods, "Weapons", trader && !ammo));
        all.push(tab(Side::Ammunition, "Ammunition", trader && ammo));
    } else {
        all.push(tab(Side::Goods, "For sale", trader));
    }
    all.push(tab(Side::Back, &back, side == Side::Back));
    p.small_tabs(at, &all);
}

/// The goods of the whole company.
fn yours(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let lead = Grid::Bag(g.campaign.party.lead);
    if h < 300. {
        return g.items_pane(p, [x, y, w, h], WIN, 0);
    }
    g.items_tools(p, [x, y, w], WIN, lead, "Search your goods");
    g.items_pane(p, [x, y + TOOLS, w, h - TOOLS], WIN, 0);
}

/// The trader: what he has and what you sold him. His name is in the head.
fn theirs(g: &Gate, p: &mut Paint<'_, '_>, [x, mut y, w, mut h]: Rect, side: Side) {
    // A market has two halves.
    if g.trade_market() {
        let ammo = g.story.market_ammo;
        let tab = |of: Side, text, on| Tab {
            id: Id::Button(Button::Other(SIDE + of as u16)),
            text,
            key: "",
            on,
        };
        let halves = [
            tab(Side::Goods, "Weapons", !ammo),
            tab(Side::Ammunition, "Ammunition", ammo),
        ];
        p.small_tabs([x, y + 3.], &halves);
        (y, h) = (y + HALVES, h - HALVES);
    }
    g.items_tools(p, [x, y, w], WIN, Grid::Trader, SEARCH_HIS);
    if h - TOOLS >= 2. * BACK + 40. {
        g.items_pane(p, [x, y + TOOLS, w, h - TOOLS - BACK - 10.], WIN, 1);
        g.items_pane(p, [x, y + h - BACK, w, BACK], WIN, 2);
    } else {
        // No room for both: what was sold has a switch of its own.
        let back = side == Side::Back;
        let pane = if back { 2 } else { 1 };
        g.items_pane(p, [x, y + TOOLS, w, h - TOOLS - 38.], WIN, pane);
        let tab = |of: Side, text, on| Tab {
            id: Id::Button(Button::Other(SIDE + of as u16)),
            text,
            key: "",
            on,
        };
        // Both sides stand here, so "yours" is the way back to his goods; the
        // halves of a market keep their own switches above.
        let both = [
            tab(Side::Yours, "For sale", !back),
            tab(Side::Back, "Buy back", back),
        ];
        p.small_tabs([x, y + h - 30.], &both);
    }
}

/// The trader's goods alone, where one side is shown at a time.
fn goods(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    if h < 300. {
        return g.items_pane(p, [x, y, w, h], WIN, 1);
    }
    g.items_tools(p, [x, y, w], WIN, Grid::Trader, SEARCH_HIS);
    g.items_pane(p, [x, y + TOOLS, w, h - TOOLS], WIN, 1);
}

/// The middle: the money, who buys, the wares and the button that sells them.
fn money(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let currency = g.campaign.currency();
    let mut name = currency.to_owned();
    name[..1].make_ascii_uppercase();
    p.heading([x, y, w, 24.], &name);
    let buyer = g.items_taker();
    let plate = [x, y + 32., w, 76.];
    p.well(plate);
    let side = if w >= 240. { 52. } else { 36. };
    let wealth = g.campaign.bag.wealth().to_string();
    let ink = title(34., IVORY);
    let long = p.wide(&wealth, ink).ceil() + 1.;
    let end = x + w - 14.;
    p.say([end - long, y + 48., long, 44.], &wealth, ink);
    p.c.stud(Stud::Coin, [end - long - 24., y + 62., 16., 16.]);
    let from = x + side + 24.;
    if w >= 240. {
        let room = end - long - 30. - from;
        p.say([from, y + 48., room, 44.], "Your party", strong(16., LABEL));
    }

    // From the lower edge up: the note, the button, the wares, who buys.
    let top = y + 118.;
    let mut low = y + h;
    let note = "Equipped items and favourites stay with you. Gems return to your bag.";
    let quiet = plain(15., LABEL).center();
    let high = p.tall(note, w, quiet);
    if low - high - 54. >= top {
        p.lines([x, low - high, w], note, 4, quiet);
        low -= high + 10.;
    }
    sell_button(p, [x, low - 44., w, 44.]);
    low -= 52.;
    let ware_top = low - PRICED[1] - 32.;
    if ware_top >= top {
        wares(p, [x, ware_top, w, PRICED[1] + 32.]);
        low = ware_top - 12.;
    }
    let people = g.campaign.people();
    let row = people.len() > 1 && top + 72. <= low;
    // Without the row of faces, this one hands the buying on.
    if people.len() > 1 && !row {
        let id = Id::Button(Button::Other(NEXT));
        p.face([x + 12. + side / 2., y + 70.], side, id, buyer, false, None);
    } else {
        g.small_face(p, [x + 12., y + 70. - side / 2., side, side], buyer);
    }
    if row {
        let line = format!("{} buys and carries", buyer.name());
        p.say([x, top, w, 20.], &line, plain(15., LABEL).center());
        let wide = ((w - 6. * (people.len() as f32 - 1.)) / people.len() as f32).min(40.);
        let all = people.len() as f32 * (wide + 6.) - 6.;
        let mut at = x + (w - all) / 2. + wide / 2.;
        for (n, &who) in people.iter().enumerate() {
            let id = Id::Button(Button::Other(FACE + n as u16));
            p.face(
                [at, top + 26. + wide / 2.],
                wide,
                id,
                who,
                who == buyer,
                None,
            );
            at += wide + 6.;
        }
    }
}

/// The first of the marked things with what each brings.
fn wares(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    p.heading([x, y, w, 24.], "Wares");
    let list = &p.ui.screen.windows.trade.wares.list;
    let all: Vec<_> = list
        .iter()
        .map(|w| (w.item, w.n, w.coins, w.quality))
        .collect();
    if all.is_empty() {
        let text = "Press V on an item to mark it.";
        p.nothing([x, y + 28., w, h - 28.], text);
        return;
    }
    let fit = (((w + 4.) / 50.) as usize).clamp(1, 8);
    let shown = if all.len() > fit { fit - 1 } else { all.len() };
    let slots = shown + usize::from(all.len() > shown);
    let mut at = x + (w - slots as f32 * 50. + 4.) / 2.;
    for (n, &(item, count, coins, quality)) in all.iter().take(shown).enumerate() {
        let id = Id::Button(Button::Other(WARE + n as u16));
        let mut look = Look::new(item.icon(), tone_of(quality))
            .count(count)
            .price(u32::from(coins), true);
        look.kind = kinds::sign(item);
        p.cell([at, y + 30., PRICED[0], PRICED[1]], id, &look);
        at += 50.;
    }
    if all.len() > shown {
        let more = format!("+{}", all.len() - shown);
        p.say([at, y + 30., 46., 46.], &more, strong(16., LABEL).center());
    }
}

/// One button that says how much it brings.
fn sell_button(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let wares = &p.ui.screen.windows.trade.wares;
    let count = wares.list.len();
    let coins = wares.coins.to_string();
    let off = (count == 0).then_some("Nothing is marked as ware.");
    let plate = Plate::new(Id::Button(Button::Sell), "")
        .size(Size::Large)
        .off(off);
    let plate = if off.is_none() { plate.main() } else { plate };
    p.button_in([x, y, w, h], plate);
    let ink = strong(18., if off.is_none() { IVORY } else { LABEL });
    if count == 0 {
        p.say([x, y, w, h], "Sell wares", ink.center());
        return;
    }
    let text = format!("Sell wares ({count})");
    let (a, b) = (p.wide(&text, ink).ceil(), p.wide(&coins, ink).ceil());
    let from = x + (w - a - b - 34.).max(0.) / 2.;
    p.say([from, y, a + 1., h], &text, ink);
    p.c.stud(Stud::Coin, [from + a + 12., y + h / 2. - 8., 16., 16.]);
    p.say([from + a + 34., y, b + 1., h], &coins, ink);
}
