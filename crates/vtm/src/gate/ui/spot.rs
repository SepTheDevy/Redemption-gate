//! One picture, one list of spots: every region that can react, in the order it
//! was drawn. Events are tested against the list the player was looking at.
use super::super::{Action, inventory::Slot, party::Person};
use super::window::Win;
use std::borrow::Cow;

pub type Rect = [f32; 4];
pub type Point = [f32; 2];
/// Why something cannot be done, in the words the player reads.
pub type Reason = Cow<'static, str>;

pub fn within([x, y, w, h]: Rect, [a, b]: Point) -> bool {
    a >= x && b >= y && a < x + w && b < y + h
}
pub fn meet(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    let (r, l) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    [x, y, (r - x).max(0.), (l - y).max(0.)]
}
pub fn overlap(a: Rect, b: Rect) -> bool {
    let m = meet(a, b);
    m[2] > 0. && m[3] > 0.
}
pub fn apart(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Turns design pixels into real pixels and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub scale: f32,
    pub origin: Point,
}
impl Default for Unit {
    fn default() -> Self {
        Self {
            scale: 1.,
            origin: [0., 0.],
        }
    }
}
impl Unit {
    /// The unit of the new surfaces: 1 at 1920x1080, times the interface size.
    /// `need` is the smallest area the open surface can live with.
    pub fn of(screen: [u32; 2], size: f32, need: Option<Point>) -> Self {
        let [w, h] = screen.map(|n| n.max(1) as f32);
        let size = if size.is_finite() {
            size.clamp(0.8, 2.)
        } else {
            1.
        };
        let mut scale = (w / 1920.).min(h / 1080.).max(0.8) * size;
        if let Some([a, b]) = need {
            scale = scale.min(w / a.max(1.)).min(h / b.max(1.));
        }
        Self {
            scale: scale.max(0.1),
            origin: [0., 0.],
        }
    }
    /// The whole screen in design pixels.
    pub fn area(self, screen: [u32; 2]) -> Point {
        screen.map(|n| n.max(1) as f32 / self.scale)
    }
    pub fn real(self, [x, y]: Point) -> Point {
        [
            x * self.scale + self.origin[0],
            y * self.scale + self.origin[1],
        ]
    }
    pub fn design(self, [x, y]: Point) -> Point {
        [
            (x - self.origin[0]) / self.scale,
            (y - self.origin[1]) / self.scale,
        ]
    }
    pub fn real_rect(self, [x, y, w, h]: Rect) -> Rect {
        let [x, y] = self.real([x, y]);
        [x, y, w * self.scale, h * self.scale]
    }
    pub fn design_rect(self, [x, y, w, h]: Rect) -> Rect {
        let [x, y] = self.design([x, y]);
        [x, y, w / self.scale, h / self.scale]
    }
}

/// What a region answers to beside the left button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Traits(u8);
impl Traits {
    pub const NONE: Self = Self(0);
    /// Has a tooltip.
    pub const TIP: Self = Self(1);
    /// Can be dragged once the pointer has moved six design pixels.
    pub const LIFT: Self = Self(2);
    /// Can receive a drop.
    pub const TAKES: Self = Self(4);
    /// Answers the right button.
    pub const MENU: Self = Self(8);
    /// Follows the pointer from the press on: scroll bars and sliders.
    pub const SLIDE: Self = Self(16);
    /// The left button opens the same menu.
    pub const OPENS: Self = Self(32);
    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl std::ops::BitOr for Traits {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The surface a spot was drawn on. A closed surface no longer catches the
/// pointer, even if its spots are still in the last picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    /// Things standing in the world. A press on them acts at once.
    World,
    /// The fixed parts of the screen and the old full windows.
    #[default]
    Screen,
    Win(Win),
    Menu,
    Ask,
}

/// Things that hold items. `Worn` lets a worn thing be carried like any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Grid {
    Bag(Person),
    Worn(Person),
    /// A body or chest, by the number the game knows it by.
    Found(u32),
    Storage,
    /// Our side of a trade, all bags in one list.
    Goods,
    Trader,
    /// What was sold here, until the shop is left.
    Sold,
}
/// Names a thing in a grid. `Key::pick` makes the order for `transfer` of it.
pub(in crate::gate) use super::super::transfer::Key;
/// Something that scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Track {
    Grid(Grid),
    Page(Win),
    List(List),
    Deck(u8),
    Log,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    /// Everything that fits a worn place.
    Fits,
    /// The sockets of the piece on the item card.
    Sockets,
    Moves,
    Powers,
    Defenses,
    Quests,
    Places,
    Saves,
    Traits,
    /// What is said about one creature, in its own window.
    Creature,
    People,
    Lines,
    Answers,
    /// What was said before, in a talk.
    Spoken,
    Settings,
    Keys,
    Help,
}
/// A line of text that can be edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Search(Win),
    /// The search over their things in a window that shows ours as well.
    Theirs(Win),
    /// The number or name inside a question.
    Question,
}
impl Field {
    /// The window whose search this is.
    pub fn searched(self) -> Option<Win> {
        match self {
            Self::Search(w) | Self::Theirs(w) => Some(w),
            Self::Question => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    TakeAll,
    Sort(Grid),
    Filter(Grid, u8),
    Sell,
    Party,
    Group,
    Sneak,
    EndTurn,
    /// Any other button of a screen, numbered by that screen.
    Other(u16),
}

/// Who a region is. Stable between pictures, so hover, press, drag and scroll
/// survive a redraw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Id {
    /// Nothing was hit: the pointer is in the world.
    World,
    /// Short form for `Canvas::zone(rect, action)` of the old windows.
    Act(Action),
    /// Ground of a surface: swallows the pointer.
    Block(Surface),
    Face(Person),
    Actor(u32),
    Bar(u8),
    Divider(u8),
    Cell(Grid, u16),
    Worn(Person, Slot),
    Title(Win),
    Close(Win),
    Grip(Win),
    Page(Win, u8),
    Thumb(Track),
    Rail(Track),
    Field(Field),
    Row(List, u32),
    Button(Button),
    /// Depth and row.
    Menu(u8, u8),
    /// The slider or key box of a question.
    Ask(u8),
    Answer(u8),
    Log(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Real pixels, the unit already applied.
    pub rect: Rect,
    pub id: Id,
    pub act: Option<Action>,
    pub traits: Traits,
    pub wheel: Option<Track>,
    /// A disabled spot stays a spot: it shows its reason instead of acting.
    pub off: Option<Reason>,
    pub on: Surface,
    /// The thing in a cell or worn place, filled in when the picture is done.
    pub key: Option<Key>,
}

/// Collects the spots of one picture.
#[derive(Clone, Debug, Default)]
pub struct Spots {
    pub list: Vec<Spot>,
    unit: Unit,
    on: Surface,
    clip: Option<Rect>,
    /// What the wheel moves over everything that follows.
    wheel: Option<Track>,
}
/// How a list of spots stood before a group.
#[derive(Clone, Copy, Debug)]
pub struct Before(Unit, Option<Rect>, Option<Track>);
impl Spots {
    pub fn new(unit: Unit) -> Self {
        Self {
            unit,
            ..Self::default()
        }
    }
    /// The same in the room of an older list.
    pub fn again(unit: Unit, mut list: Vec<Spot>) -> Self {
        list.clear();
        Self {
            list,
            ..Self::new(unit)
        }
    }
    /// Everything that follows belongs to this surface, and nothing is cut off.
    pub fn on(&mut self, surface: Surface) -> &mut Self {
        self.on = surface;
        self.clip = None;
        self.wheel = None;
        self
    }
    /// What follows has its own units and is cut to a box in real pixels.
    pub fn enter(&mut self, unit: Unit, clip: Option<Rect>) -> Before {
        let old = Before(self.unit, self.clip, self.wheel);
        (self.unit, self.clip) = (unit, clip);
        old
    }
    pub fn leave(&mut self, old: Before) {
        (self.unit, self.clip, self.wheel) = (old.0, old.1, old.2);
    }
    /// The wheel over what follows moves this, until it is left again.
    pub fn enter_wheel(&mut self, track: Track) -> Before {
        let old = Before(self.unit, self.clip, self.wheel);
        self.wheel = Some(track);
        old
    }
    #[cfg(test)]
    pub fn limit(&self) -> Option<Rect> {
        self.clip
    }
    pub fn surface(&self) -> Surface {
        self.on
    }
    /// Cuts what follows to a scroll area, given in design pixels.
    pub fn clip(&mut self, area: Option<Rect>) {
        self.clip = area.map(|r| self.unit.real_rect(r));
    }
    /// Adds a region given in design pixels. Outside the clip it cannot be hit.
    pub fn put(&mut self, rect: Rect, id: Id, traits: Traits) -> &mut Spot {
        let mut rect = self.unit.real_rect(rect);
        if let Some(clip) = self.clip {
            rect = meet(rect, clip);
        }
        let i = self.list.len();
        self.list.push(Spot {
            rect,
            id,
            act: None,
            traits,
            wheel: self.wheel,
            off: None,
            on: self.on,
            key: None,
        });
        &mut self.list[i]
    }
    /// Takes over the zones of an old surface, which are real pixels already.
    /// `traits` says which of them can be dragged. What a click there means
    /// depends on the place, so they pass it on instead of acting themselves.
    pub fn adopt(&mut self, zones: &[(Rect, Action)], traits: impl Fn(Action) -> Traits) {
        for &(rect, action) in zones {
            self.list.push(Spot {
                rect,
                id: Id::Act(action),
                act: None,
                traits: traits(action),
                wheel: None,
                off: None,
                on: self.on,
                key: None,
            });
        }
    }
    /// The region a thing was last drawn at.
    pub fn find(&self, id: Id) -> Option<&Spot> {
        self.list.iter().rev().find(|s| s.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn design_pixels_follow_the_screen_and_come_back() {
        for (screen, size, area) in [
            ([1920, 1080], 1., [1920., 1080.]),
            ([2560, 1600], 1., [1920., 1200.]),
            ([1280, 720], 1., [1600., 900.]),
            ([2560, 1600], 2., [960., 600.]),
        ] {
            let got = Unit::of(screen, size, None).area(screen);
            assert!(apart(got, area) < 0.1, "{screen:?} gives {got:?}");
        }
        let need = Unit::of([1280, 720], 2., Some([1200., 700.])).area([1280, 720]);
        assert!(need[0] >= 1199.9 && need[1] >= 699.9, "{need:?}");
        let unit = Unit {
            scale: 1.25,
            origin: [100., 40.],
        };
        assert_eq!(unit.real([8., 4.]), [110., 45.]);
        assert_eq!(unit.design(unit.real([8., 4.])), [8., 4.]);
        let r = [3., 5., 46., 50.];
        assert_eq!(unit.design_rect(unit.real_rect(r)), r);
        assert!(Unit::of([0, 0], f32::NAN, None).scale > 0.);
    }

    #[test]
    fn old_zones_become_spots_with_their_action() {
        let zones = [
            ([0., 0., 100., 50.], Action::Block),
            ([10., 10., 20.5, 20.], Action::End),
        ];
        let mut spots = Spots::default();
        let unit = Unit {
            scale: 1.5,
            origin: [0., 0.],
        };
        // The unit of the new surfaces does not move them.
        spots.enter(unit, None);
        spots.adopt(&zones, |a| match a {
            Action::End => Traits::LIFT,
            _ => Traits::NONE,
        });
        // The ground of an old window is the business of the old window.
        assert_eq!(spots.list[0].id, Id::Act(Action::Block));
        assert_eq!(spots.list[1].id, Id::Act(Action::End));
        assert_eq!(spots.list[1].act, None);
        assert_eq!(spots.list[1].traits, Traits::LIFT);
        assert_eq!(spots.list[1].rect, [10., 10., 20.5, 20.]);
    }

    #[test]
    fn a_clipped_spot_cannot_be_hit_outside_its_scroll_area() {
        let mut spots = Spots::default();
        spots.clip(Some([0., 0., 100., 40.]));
        spots.put([0., 30., 46., 46.], Id::Log(1), Traits::NONE);
        spots.put([0., 80., 46., 46.], Id::Log(2), Traits::NONE);
        assert!(within(spots.list[0].rect, [5., 35.]));
        assert!(!within(spots.list[0].rect, [5., 45.]));
        assert!(!within(spots.list[1].rect, [5., 85.]));
    }
}
