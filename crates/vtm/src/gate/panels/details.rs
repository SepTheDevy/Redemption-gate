//! The window with the details of one item.
use super::super::{canvas::*, *};

/// Room for a text between the margins of the window.
pub(super) const WIDTH: i32 = 482;
/// The upper edge of the window, and how far down it may reach.
const TOP: i32 = 205;
const LOWEST: i32 = 715;

/// A text of the window and the place of its first line.
pub(super) struct Row {
    pub y: i32,
    pub text: String,
    pub colour: u32,
    pub font: usize,
    /// How many of its lines there is room for.
    pub lines: usize,
}
/// The frame of the window and its texts from top to bottom. The buttons below
/// the texts stand `down` pixels under their usual place.
pub(super) struct Window {
    pub frame: Box2,
    pub rows: Vec<Row>,
    pub down: i32,
    /// The very piece of gear the window is about, if it was rolled.
    pub piece: Option<inventory::Piece>,
}

impl Gate {
    /// A long text takes further lines, which move everything below it down for
    /// as long as the window stays on the screen. `width` measures a text in the
    /// body font.
    pub(super) fn detail_window(&self, i: Item, width: impl Fn(&str) -> i32) -> Window {
        let b = &self.campaign.bag;
        let shared = self.shareable(i) && self.team() > 1;
        let height = if shared { 446 } else { 405 };
        let piece = self
            .hud
            .copy
            .filter(|_| i.slot().is_some())
            .map_or_else(|| b.displayed(i), |m| b.by_mark(m));
        // Its properties go in the heading, which grows upwards, so that the
        // texts below keep their room.
        let up = if piece.is_some() { 22 } else { 0 };
        let mut rows = vec![];
        let mut down = 0;
        let mut add = |y: i32, text: String, colour: u32, font: usize| {
            let room = (LOWEST - TOP - height - down) / 20;
            let more = match font {
                BODY => (wrap_text(&text, WIDTH, &width).len() as i32 - 1).min(room),
                _ => 0,
            };
            rows.push(Row {
                y: y + down,
                text,
                colour,
                font,
                lines: 1 + more as usize,
            });
            down += 20 * more;
        };
        let description = i.description(self.campaign.double_health);
        add(341, description.into(), IVORY, BODY);
        if let Some(s) = i.slot() {
            let worn = b.get(s);
            let name = worn.map_or("Empty", Item::name);
            add(378, format!("{}    /    {name}", s.name()), SILVER, TITLE);
            if let Some(e) = worn {
                add(408, e.note().into(), DIM, BODY);
            }
            if i.trade().is_some() || worn.and_then(Item::trade).is_some() {
                add(431, self.comparison(i), MINT, BODY);
            }
        } else {
            add(389, self.use_note(i).into(), DIM, BODY);
        }
        Window {
            frame: [372, TOP - up, 536, height + up + down],
            rows,
            down,
            piece,
        }
    }
    /// Can the thing in the window go to a companion or into storage? The
    /// piece in use has to come off first.
    pub(super) fn shareable(&self, i: Item) -> bool {
        let b = &self.campaign.bag;
        self.phase == Phase::Explore
            && if i.slot().is_some() {
                self.hud.copy.is_some() || !b.in_use(i)
            } else {
                b.spare(i) > 0
            }
    }
    /// What the window says about using an item that is not worn.
    fn use_note(&self, i: Item) -> &'static str {
        match (self.phase == Phase::Explore, i.consumable()) {
            // There are actions while exploring in turns.
            (true, true) if self.spends_action(i) => {
                "Exploration    /    Using a consumable costs one action."
            }
            (true, _) => "Exploration",
            (false, true) => "Combat    /    Using a consumable costs one action.",
            (false, false) => "Combat",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Every item over every worn one in the largest window. Gives the notes
    /// that need this many lines.
    fn all_fit(width: impl Fn(&str) -> i32) -> HashMap<Item, usize> {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.campaign.party.others = party::Partner::cast(false);
        g.phase = Phase::Explore;
        let need = |s: &str| wrap_text(s, WIDTH, &width).len();
        for &i in Item::ALL {
            let beside = |o: &&Item| i.slot().is_some() && o.slot() == i.slot();
            let worn = Item::ALL.iter().filter(beside).map(|&o| Some(o));
            let cases: Vec<_> = std::iter::once(None)
                .chain(worn)
                .flat_map(|w| [(w, false), (w, i.slot().is_some())])
                .collect();
            for (worn, rolled) in cases {
                g.campaign.bag = inventory::Bag::empty();
                g.campaign.bag.add(i, 2);
                if let Some(o) = worn {
                    g.campaign.bag.add(o, 1);
                    assert!(g.campaign.bag.equip(o));
                }
                if rolled {
                    let piece = inventory::Piece::example(i, 9, Item::Rain);
                    g.campaign.bag.pieces.0.push(piece);
                }
                // Over itself, the window of a further copy is the large one.
                let further = if rolled { 9 } else { 0 };
                g.hud.copy = (worn == Some(i)).then_some(further);
                let w = g.detail_window(i, &width);
                let case = format!("{} over {worn:?}, rolled {rolled}", i.name());
                let [_, top, _, height] = w.frame;
                // The line under the name stands at 312.
                let mut above = 312;
                for (k, row) in w.rows.iter().enumerate() {
                    assert!(row.y >= above + 20, "{case}: {}", row.text);
                    above = row.y + 20 * (row.lines as i32 - 1);
                    if row.font != BODY {
                        assert_eq!(row.lines, 1);
                    } else if row.lines != need(&row.text) {
                        // Only the texts about the worn item are ever cut, and
                        // only when nothing fits below them.
                        assert!(k > 0 && row.lines < need(&row.text), "{case}");
                        assert!(top + height + 5 > 700, "{case}: {}", row.text);
                    }
                }
                // The hotbar starts at 434 and the companions' buttons end
                // at 632, both moved down with the texts.
                assert!(above <= 431 + w.down, "{case}");
                assert!(top + height >= 632 + w.down, "{case}");
                assert!(top + height + 5 <= 720, "{case}");
            }
        }
        Item::ALL.iter().map(|&i| (i, need(i.note()))).collect()
    }
    /// The game font is not at hand here. Nine pixels for every letter and
    /// space is a cautious guess.
    #[test]
    fn long_texts_have_room_for_further_lines() {
        for px in 6..=9 {
            let need = all_fit(|s| s.chars().count() as i32 * px);
            // The longest texts really need the room this test asks for.
            for i in [Item::Afterglow, Item::WardenGem, Item::Ainkurn, Item::Cloth] {
                assert!(px < 9 || need[&i] > 1, "{}", i.name());
            }
            assert!(need[&Item::Spear] > 2, "{px} px");
        }
    }
    #[test]
    #[ignore = "uses the local game archives"]
    fn long_texts_have_room_in_the_installed_font() {
        use crate::{data::GameData, present::UiImages};
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut images = UiImages::new(GameData::open(std::path::Path::new(&root), None));
        let view = crate::gate::canvas::View {
            size: (1280, 720),
            scale: 1.,
            free: 1.,
            text: 1.,
            pointer: [0., 0.],
        };
        let c = Canvas::new(&mut images, view);
        let need = all_fit(|s| c.width(BODY, s));
        let long: Vec<_> = need.into_iter().filter(|n| n.1 > 2).collect();
        assert_eq!(long, [(Item::Spear, 3)]);
    }
    #[test]
    fn only_a_consumable_is_said_to_cost_an_action() {
        use Item::*;
        let mut g = Gate::new(1, Campaign::default(), None);
        let cost = "Using a consumable costs one action.";
        let used_up = [Minor, Elixir, Major, Flask, Remedy, Holy, Stake];
        for &i in Item::ALL.iter().filter(|i| i.slot().is_none()) {
            g.phase = Phase::Player;
            let said = g.use_note(i).ends_with(cost);
            assert_eq!(said, used_up.contains(&i), "{}", i.name());
            assert!(g.use_note(i).starts_with("Combat"));
            g.phase = Phase::Explore;
            assert_eq!(g.use_note(i), "Exploration");
            // Exploring in turns has actions too, but nobody to attack.
            g.rules.stepping = true;
            let said = g.use_note(i).ends_with(cost);
            let attack = matches!(i, Holy | Stake);
            assert_eq!(said, used_up.contains(&i) && !attack, "{}", i.name());
            assert!(g.use_note(i).starts_with("Exploration"));
            g.rules.stepping = false;
        }
    }
}
