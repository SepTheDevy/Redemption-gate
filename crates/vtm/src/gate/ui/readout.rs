//! What a script and a test read off the picture: every place that can be
//! clicked, named by the command a click there gives.
use super::{
    gesture::{Kind, Touch},
    menu::Does,
    screen::hand,
    spot::{Id, Point, Rect, Surface},
    tip::Row,
    view::State,
};
use crate::gate::{Action, Gate};

impl Gate {
    /// The places of the new parts, in the order they were drawn, in pixels.
    pub(in crate::gate) fn clickable(&self) -> Vec<(Rect, Action)> {
        let mut state = State::default();
        let spots = self.ui.spots.iter();
        spots
            .filter_map(|s| Some((s.rect, self.meaning(s.id, &mut state)?)))
            .collect()
    }
    /// The command of a click there. Ground without one is a block, the world
    /// is nothing.
    pub(in crate::gate) fn click_gives(&self, at: Point) -> Option<Action> {
        let hit = self.ui.hit(at);
        if hit.id == Id::World {
            return None;
        }
        let command = self.meaning(hit.id, &mut State::default());
        command.or((hit.on != Surface::World).then_some(Action::Block))
    }
    /// The words of the open menu, with the reasons of the lines that are off.
    pub(in crate::gate) fn menu_words(&self) -> Vec<String> {
        let Some(menu) = &self.ui.menu else {
            return Vec::new();
        };
        let sub = menu.sub.and(menu.hot);
        let open = sub.and_then(|row| menu.rows.get(usize::from(row)));
        let rows = menu
            .rows
            .iter()
            .chain(open.into_iter().flat_map(|l| &l.sub));
        let words = rows.flat_map(|l| [Some(l.text.clone()), l.off.clone()]);
        std::iter::once(menu.title.clone())
            .chain(words.flatten())
            .collect()
    }
    /// The words of the tooltip for the place under the pointer.
    pub(in crate::gate) fn tip_words(&self) -> Vec<String> {
        let ui = &self.ui;
        let Some(tip) = (ui.hot).and_then(|h| hand::tip(self, &ui.screen, h.0, false)) else {
            return Vec::new();
        };
        let mut words = vec![tip.title, tip.kind, tip.foot];
        words.extend(tip.rows.into_iter().filter_map(|r| match r {
            Row::Text(s) | Row::Reason(s) => Some(s),
            _ => None,
        }));
        words
    }
    /// Only what a part answers from a fresh start is told apart here. What it
    /// remembers, such as an open list, may lead to another command.
    fn meaning(&self, id: Id, state: &mut State) -> Option<Action> {
        let does = match id {
            Id::Act(a) => return Some(a),
            Id::Menu(depth, row) => {
                let menu = self.ui.menu.as_ref()?;
                let rows = match depth {
                    0 => &menu.rows,
                    _ => &menu.rows.get(usize::from(menu.hot?))?.sub,
                };
                rows.get(usize::from(row))?.does?
            }
            _ => {
                let touch = Touch {
                    kind: Kind::Click(1),
                    id,
                    at: [0.; 2],
                    mods: Default::default(),
                };
                super::windows::parts::menus::displayed_row(self, id)
                    .or_else(|| hand::touch(self, state, &touch).into_iter().next())?
            }
        };
        Some(match does {
            Does::Act(a) => a,
            Does::Order(o) => Action::Ui(o),
        })
    }
}
