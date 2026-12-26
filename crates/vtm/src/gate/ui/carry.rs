//! Drag and drop: one state for everything that can be carried.
use super::super::{party::Person, series::Step, tactics::Plan};
use super::{
    gesture::Mods,
    spot::{Grid, Id, Point, Reason, Rect, Surface, Track},
    window::Win,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Load {
    /// The selection of this grid. The things themselves are named there.
    Items(Grid),
    Bar(u8),
    Card(Plan),
    /// A step of the row of moves, with its place there.
    Step(u8, Step),
    Power(super::super::vitae::Power),
    Face(Person),
    Window(Win),
    Grip(Win),
    Divider(u8),
    Thumb(Track),
    /// The slider of a question.
    Slider,
    /// Something of an old window. The old half of the controls knows what.
    Old,
}
impl Load {
    /// Moves something of the interface itself. It needs no target.
    pub fn own(self) -> bool {
        matches!(
            self,
            Self::Window(_)
                | Self::Grip(_)
                | Self::Divider(_)
                | Self::Thumb(_)
                | Self::Slider
                | Self::Old
        )
    }
}

/// Whether a drop is possible, and the word shown at the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Yes(Reason),
    No(Reason),
}

/// How it was before, for a cancelled drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Before {
    Nothing,
    /// The place shown, and the one the player had chosen before, if any.
    Place(Rect, Option<Rect>),
    Scroll(f32),
    Number(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Carry {
    pub load: Load,
    pub from: Id,
    pub on: Surface,
    /// Where the press was and where the pointer is, in design pixels.
    pub start: Point,
    pub at: Point,
    pub mods: Mods,
    /// The target under the pointer and what a drop there would do.
    pub over: Option<(Id, Verdict)>,
    pub before: Before,
}
impl Carry {
    pub fn moved(&self) -> Point {
        [self.at[0] - self.start[0], self.at[1] - self.start[1]]
    }
    /// Place of a window that is being moved or resized. `least` is its
    /// smallest size.
    pub fn place(&self, least: Point, area: Point) -> Option<Rect> {
        let Before::Place([x, y, w, h], _) = self.before else {
            return None;
        };
        let [dx, dy] = self.moved();
        Some(match self.load {
            Load::Window(_) => super::window::pull([x + dx, y + dy, w, h], area),
            _ => {
                let size = |v: f32, least: f32, room: f32| v.min(room).max(least);
                [
                    x,
                    y,
                    size(w + dx, least[0], area[0] - x),
                    size(h + dy, least[1], area[1] - y),
                ]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_follows_the_pointer_and_stays_inside() {
        let mut c = Carry {
            load: Load::Window(Win::Loot),
            from: Id::Title(Win::Loot),
            on: Surface::Win(Win::Loot),
            start: [110., 110.],
            at: [160., 90.],
            mods: Mods::default(),
            over: None,
            before: Before::Place([100., 100., 400., 300.], None),
        };
        let area = [1000., 700.];
        let place = |c: &Carry| c.place([266., 244.], area).unwrap();
        assert_eq!(place(&c), [150., 80., 400., 300.]);
        c.at = [5000., -50.];
        assert_eq!(place(&c), [600., 0., 400., 300.]);
        c.load = Load::Grip(Win::Loot);
        assert_eq!(place(&c), [100., 100., 900., 244.]);
        assert!(c.load.own() && !Load::Bar(1).own());
    }
}
