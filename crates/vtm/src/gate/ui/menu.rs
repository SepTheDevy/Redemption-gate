//! Menus: rows with their reason, one level of submenu, the pointer and the
//! keys. All lengths are design pixels.
use super::super::{Action, party::Person};
use super::{
    field::{Code, Stroke},
    flow::Order,
    gesture::Ms,
    look::sign::Sign,
    spot::{Id, Point, Rect, Spots, Surface, Traits, within},
};

pub const ROW: f32 = 32.;
/// Height of the title with its line.
pub const HEAD: f32 = 44.;
pub const PAD: f32 = 8.;
/// Height of a dividing line before a row.
pub const GAP: f32 = 9.;
/// A pointer that stands still for so long on its way to the submenu has
/// changed its mind.
const PAUSE: Ms = 200;

/// What a row or an answer does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Act(Action),
    Order(Order),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub icon: Option<&'static str>,
    /// A small sign instead of a picture, or the face of a person.
    pub sign: Option<Sign>,
    pub who: Option<Person>,
    pub text: String,
    /// The key that does the same, as printed on it.
    pub key: String,
    /// A quiet remark at the right end, such as a weight.
    pub note: String,
    pub does: Option<Does>,
    /// Why it is not possible. The row keeps its place.
    pub off: Option<String>,
    /// What a double-click would do, in bold.
    pub strong: bool,
    /// A dividing line stands before it.
    pub gap: bool,
    pub sub: Vec<Line>,
}
impl Line {
    pub fn new(text: &str, does: Does) -> Self {
        Self {
            text: text.to_owned(),
            does: Some(does),
            ..Self::default()
        }
    }
    pub fn more(text: &str, sub: Vec<Line>) -> Self {
        Self {
            text: text.to_owned(),
            sub,
            ..Self::default()
        }
    }
    pub fn sign(mut self, sign: Sign) -> Self {
        self.sign = Some(sign);
        self
    }
    pub fn key(mut self, key: &str) -> Self {
        key.clone_into(&mut self.key);
        self
    }
    pub fn note(mut self, note: &str) -> Self {
        note.clone_into(&mut self.note);
        self
    }
    /// A dividing line stands before it.
    pub fn gap(mut self) -> Self {
        self.gap = true;
        self
    }
    /// What a double-click does.
    pub fn main(mut self) -> Self {
        self.strong = true;
        self
    }
    /// Stands small below the name of the row, so one sentence has no full stop.
    pub fn off(mut self, reason: &str) -> Self {
        let bare = reason.strip_suffix('.').filter(|s| !s.contains(". "));
        self.off = Some(bare.unwrap_or(reason).to_owned());
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub at: Point,
    pub title: String,
    /// Pictures before the title and a remark at its right end.
    pub icons: Vec<&'static str>,
    pub note: String,
    pub rows: Vec<Line>,
    pub hot: Option<u8>,
    /// The hot row of the open submenu, which belongs to the row `hot`.
    pub sub: Option<Option<u8>>,
    /// Widths of both levels. Estimated at first, the drawing may measure them.
    pub wide: [f32; 2],
    /// Where the pointer was last, for the way to the submenu.
    seen: Option<(Point, Ms)>,
    /// It is over another row, but heading for the submenu.
    crossing: bool,
}
/// What a key or click on a menu leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Stay,
    Close,
    Run(Does),
    Off(String),
}

fn width(rows: &[Line], title: &str) -> f32 {
    let one = |l: &Line| {
        let off = l.off.as_ref().map_or(0, |r| r.chars().count() + 2);
        l.text.chars().count() + l.key.chars().count() + l.note.chars().count() + off
    };
    let most = rows.iter().map(one).max().unwrap_or(0);
    (most.max(title.chars().count()) as f32 * 9. + 84.).clamp(180., 520.)
}
fn height(rows: &[Line]) -> f32 {
    let one = |l: &Line| ROW + if l.gap { GAP } else { 0. };
    rows.iter().map(one).sum::<f32>() + 2. * PAD
}

impl Menu {
    pub fn new(at: Point, title: String, rows: Vec<Line>) -> Self {
        let subs = rows.iter().map(|r| width(&r.sub, ""));
        Self {
            at,
            wide: [width(&rows, &title), subs.fold(0., f32::max)],
            title,
            icons: vec![],
            note: String::new(),
            rows,
            hot: None,
            sub: None,
            seen: None,
            crossing: false,
        }
    }
    fn head(&self) -> f32 {
        if self.title.is_empty() { 0. } else { HEAD }
    }
    /// The box of the menu: the first row to the lower right of the pointer,
    /// turned over at the borders.
    pub fn frame(&self, area: Point) -> Rect {
        let (w, h) = (self.wide[0], height(&self.rows) + self.head());
        let [x, y] = self.at;
        let x = if x + w <= area[0] { x } else { x - w };
        let top = y - self.head() - PAD;
        let y = if top + h <= area[1] { top } else { y - h };
        let inside = |v: f32, size: f32, room: f32| v.clamp(0., (room - size).max(0.));
        [inside(x, w, area[0]), inside(y, h, area[1]), w, h]
    }
    /// The box of the open submenu, level with its row.
    pub fn sub_frame(&self, area: Point) -> Option<Rect> {
        self.sub?;
        let row = self.row(0, self.hot?, area)?;
        let [x, _, w, _] = self.frame(area);
        let (sw, sh) = (self.wide[1], height(self.lines(1)));
        let right = x + w + sw <= area[0] || x < sw;
        let sx = if right { x + w } else { x - sw };
        let inside = |v: f32, size: f32, room: f32| v.clamp(0., (room - size).max(0.));
        Some([
            inside(sx, sw, area[0]),
            inside(row[1] - PAD, sh, area[1]),
            sw,
            sh,
        ])
    }
    pub fn lines(&self, depth: u8) -> &[Line] {
        if depth == 0 {
            return &self.rows;
        }
        self.hot
            .and_then(|h| self.rows.get(usize::from(h)))
            .map_or(&[], |r| &r.sub)
    }
    pub fn row(&self, depth: u8, row: u8, area: Point) -> Option<Rect> {
        let ([x, y, w, _], head) = match depth {
            0 => (self.frame(area), self.head()),
            _ => (self.sub_frame(area)?, 0.),
        };
        let lines = self.lines(depth).get(..=usize::from(row))?;
        let above = height(lines) - PAD - ROW;
        Some([x + PAD, y + head + above, w - 2. * PAD, ROW])
    }
    /// Registers the menu: ground first, then its rows.
    pub fn spots(&self, area: Point, spots: &mut Spots) {
        spots.on(Surface::Menu);
        let frames = [Some(self.frame(area)), self.sub_frame(area)];
        for (depth, frame) in (0u8..).zip(frames) {
            let Some(frame) = frame else { continue };
            spots.put(frame, Id::Block(Surface::Menu), Traits::NONE);
            for row in 0..self.lines(depth).len() as u8 {
                if let Some(r) = self.row(depth, row, area) {
                    spots.put(r, Id::Menu(depth, row), Traits::NONE);
                }
            }
        }
    }
    fn light(&mut self, row: Option<u8>) {
        self.crossing = false;
        self.hot = row;
        self.sub = None;
        if !self.lines(1).is_empty() && self.open_row(0, row).is_some() {
            self.sub = Some(None);
        }
    }
    fn open_row(&self, depth: u8, row: Option<u8>) -> Option<&Line> {
        let line = self.lines(depth).get(usize::from(row?))?;
        line.off.is_none().then_some(line)
    }
    /// The pointer is at `at`, over the row `over` if any. On its way to the
    /// open submenu it may cross other rows.
    pub fn over(&mut self, at: Point, over: Option<(u8, u8)>, now: Ms, area: Point) {
        let before = self.seen;
        if before.is_some_and(|b| b.0 == at) {
            // A still pointer leaves the row to the keys, unless it gave up its
            // way to the submenu.
            if let Some((0, row)) = over
                && self.crossing
                && before.is_some_and(|b| now.saturating_sub(b.1) >= PAUSE)
            {
                self.light(Some(row));
            }
            return;
        }
        self.seen = Some((at, now));
        if before.is_none() && self.hot.is_some() {
            // Opened by a key: its first row holds until the pointer moves.
            return;
        }
        self.crossing = false;
        match over {
            Some((1, row)) => {
                if self.sub.is_some() {
                    self.sub = Some(Some(row));
                }
            }
            Some((_, row)) if self.hot != Some(row) => {
                let sub = self.sub_frame(area);
                self.crossing = sub.zip(before).is_some_and(|(sub, b)| toward(b.0, at, sub));
                if !self.crossing {
                    self.light(Some(row));
                }
            }
            Some(_) => {
                if let Some(s) = &mut self.sub {
                    *s = None;
                }
            }
            // Beside the menu the open submenu stays.
            None => {
                if self.sub.is_none() {
                    self.hot = None;
                }
            }
        }
    }
    fn run(&mut self, depth: u8, row: u8) -> Pick {
        let Some(line) = self.lines(depth).get(usize::from(row)) else {
            return Pick::Stay;
        };
        if let Some(reason) = &line.off {
            return Pick::Off(reason.clone());
        }
        if depth == 0 && !line.sub.is_empty() {
            if self.hot != Some(row) || self.sub.is_none() {
                self.light(Some(row));
            }
            return Pick::Stay;
        }
        line.does.map_or(Pick::Stay, Pick::Run)
    }
    pub fn click(&mut self, depth: u8, row: u8) -> Pick {
        self.run(depth, row)
    }
    /// Up, down, right, left, Enter, Esc. Other keys do nothing while it is open.
    pub fn stroke(&mut self, s: Stroke) -> Pick {
        let inner = self.sub.flatten().is_some();
        let depth = u8::from(inner);
        let n = self.lines(depth).len() as u8;
        let hot = if inner { self.sub.flatten() } else { self.hot };
        let to = match s.code {
            Code::Esc => return Pick::Close,
            Code::Enter if !s.repeat => {
                let Some(row) = hot else { return Pick::Stay };
                let pick = self.run(depth, row);
                if pick == Pick::Stay && !inner && self.sub.is_some() {
                    self.sub = Some(Some(0));
                }
                return pick;
            }
            Code::Right => {
                if !inner && self.sub.is_some() {
                    self.sub = Some(Some(0));
                }
                return Pick::Stay;
            }
            Code::Left => {
                if inner {
                    self.sub = Some(None);
                }
                return Pick::Stay;
            }
            _ if n == 0 => return Pick::Stay,
            Code::Down => hot.map_or(0, |h| (h + 1) % n),
            Code::Up => hot.map_or(n - 1, |h| (h + n - 1) % n),
            Code::Home => 0,
            Code::End => n - 1,
            _ => return Pick::Stay,
        };
        if inner {
            self.sub = Some(Some(to));
        } else {
            self.light(Some(to));
        }
        Pick::Stay
    }
}

/// Whether the way from `from` to `to` leads into the triangle that the near
/// edge of the submenu forms with `from`.
fn toward(from: Point, to: Point, [x, y, w, h]: Rect) -> bool {
    let edge = if from[0] < x { x } else { x + w };
    let (dx, way) = (to[0] - from[0], edge - from[0]);
    if dx * way <= 0. || within([x, y, w, h], from) {
        return false;
    }
    let part = dx / way;
    let (top, foot) = (y - from[1], y + h - from[1]);
    let dy = to[1] - from[1];
    dy >= top * part - 1. && dy <= foot * part + 1.
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Point = [1920., 1080.];
    fn menu(at: Point) -> Menu {
        let act = Does::Act(Action::Heal);
        let give = ["Wilhem", "Serena", "Erik"].map(|n| Line::new(n, act));
        Menu::new(
            at,
            "Broadsword".into(),
            vec![
                Line::new("Wear", Does::Act(Action::End)),
                Line::new("Split", act).off("Only one"),
                Line::more("Give to", give.to_vec()),
                Line::new("Drop", act),
                Line::new("Examine", act),
            ],
        )
    }
    fn key(m: &mut Menu, name: &str) -> Pick {
        m.stroke(Stroke::parse(name).unwrap())
    }

    #[test]
    fn it_opens_at_the_pointer_and_turns_over_at_the_borders() {
        let m = menu([500., 400.]);
        let first = m.row(0, 0, AREA).unwrap();
        assert_eq!([first[0] - PAD, first[1]], [500., 400.]);
        for at in [[1919., 1079.], [0., 0.], [1919., 0.], [0., 1079.]] {
            let mut m = menu(at);
            m.light(Some(2));
            for r in [m.frame(AREA), m.sub_frame(AREA).unwrap()] {
                assert!(r[0] >= 0. && r[1] >= 0., "{at:?} {r:?}");
                assert!(r[0] + r[2] <= 1920. && r[1] + r[3] <= 1080., "{at:?}");
            }
        }
    }

    #[test]
    fn keys_walk_open_and_run() {
        let mut m = menu([500., 400.]);
        assert_eq!(key(&mut m, "Down"), Pick::Stay);
        assert_eq!(key(&mut m, "Enter"), Pick::Run(Does::Act(Action::End)));
        key(&mut m, "Down");
        assert_eq!(key(&mut m, "Enter"), Pick::Off("Only one".into()));
        key(&mut m, "Down");
        assert_eq!(m.sub, Some(None), "open without a delay");
        key(&mut m, "Right");
        key(&mut m, "Up");
        assert_eq!((m.hot, m.sub), (Some(2), Some(Some(2))));
        key(&mut m, "Left");
        assert_eq!(m.sub, Some(None));
        key(&mut m, "Enter");
        assert_eq!(key(&mut m, "Enter"), Pick::Run(Does::Act(Action::Heal)));
        key(&mut m, "Left");
        key(&mut m, "Down");
        assert_eq!((m.hot, m.sub), (Some(3), None));
        key(&mut m, "End");
        key(&mut m, "Down");
        assert_eq!(m.hot, Some(0));
        assert_eq!(key(&mut m, "Esc"), Pick::Close);
    }

    #[test]
    fn the_way_to_the_submenu_may_cross_other_rows() {
        let mut m = menu([500., 400.]);
        let row = m.row(0, 2, AREA).unwrap();
        let start = [row[0] + 40., row[1] + 30.];
        m.over(start, Some((0, 2)), 0, AREA);
        assert_eq!(m.sub, Some(None));
        // Down and to the right, over the row below.
        let cross = [start[0] + 60., start[1] + 20.];
        m.over(cross, Some((0, 3)), 16, AREA);
        assert_eq!((m.hot, m.sub), (Some(2), Some(None)));
        m.over(cross, Some((0, 3)), 100, AREA);
        assert_eq!(m.hot, Some(2), "a short stop");
        m.over(cross, Some((0, 3)), 216, AREA);
        assert_eq!(m.hot, Some(3), "it stays there");
        m.over(start, Some((0, 2)), 300, AREA);
        m.over([start[0], start[1] + 20.], Some((0, 3)), 316, AREA);
        assert_eq!(m.hot, Some(3), "straight down is no way to the submenu");
    }
}
