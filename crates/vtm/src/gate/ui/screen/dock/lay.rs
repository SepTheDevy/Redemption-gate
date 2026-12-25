//! Where everything in the bottom group stands: portrait, weapons, bar, End Turn.
//!
//! Like the places of the parts, this is one pure description. Drawing, clicking and dropping
//! all ask it, so a thing is always touched exactly where it is seen. Numbers in this file are
//! design pixels inside the group; everything handed out is in real pixels, on whole ones.
//!
//! More rows make the group higher, never wider, and only the bar itself, the costs and the
//! line above it move up. Portrait, weapons, tabs, lock, plus, minus and End Turn keep their
//! place, measured from the lower edge.

use super::super::place::{DOCK, Place, ROW, ROWS};

/// Columns of the bar.
pub const COLUMNS: u8 = 14;
/// Pages of the bar, in the order of the tabs.
pub const TABS: u8 = 6;

/// Width of the bar's plate and where it starts when the portrait is on the left.
const TRAY: [f32; 2] = [256.0, 832.0];
/// Upper edge of the plate with two rows, and its height.
const PLATE: [f32; 2] = [70.0, 120.0];
/// First cell field inside the plate.
const FIRST: [f32; 2] = [8.0, 6.0];
/// Room a divider takes between two columns.
const GATE: f32 = 12.0;
const CELL: f32 = 50.0;
/// The thin line between the cells and the column of the lock.
const RAIL: f32 = 789.0;
/// Middle of the column with lock, plus and minus.
const KNOBS: f32 = 808.0;

/// Something in the bottom group that can be drawn, pointed at and clicked.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Spot {
    Portrait,
    /// The weapon in the hand (0) and the one ready to change to (1).
    Weapon(u8),
    /// The four small buttons below the weapons: change, put away, grip, guard.
    Arm(u8),
    /// A place on the bar, counted from the upper left, row after row.
    Cell(u8),
    /// The mark before the powers (0) and before the items (1).
    Divider(u8),
    Lock,
    Plus,
    Minus,
    Tab(u8),
    /// The large medallion: ends the turn.
    End,
    /// The small round button beside it.
    Side,
}

/// The bottom group with everything that decides where its parts stand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Group {
    place: Place,
    rows: u8,
    /// First column of the powers and first column of the items.
    cuts: [u8; 2],
    swapped: bool,
}

impl Group {
    pub fn new(place: Place, rows: u8, cuts: [u8; 2], swapped: bool) -> Group {
        let rows = rows.clamp(ROWS[0], ROWS[1]);
        let first = cuts[0].min(COLUMNS);
        Group {
            place,
            rows,
            cuts: [first, cuts[1].clamp(first, COLUMNS)],
            swapped,
        }
    }

    /// The same group while a divider is pulled and stands somewhere else.
    pub fn with_cuts(self, cuts: [u8; 2]) -> Group {
        Group::new(self.place, self.rows, cuts, self.swapped)
    }

    pub fn rows(&self) -> u8 {
        self.rows
    }

    pub fn unit(&self) -> f32 {
        self.place.unit
    }

    /// Every spot of the group, in the order the keyboard walks through them.
    pub fn spots(&self) -> impl Iterator<Item = Spot> + use<> {
        let cells = self.rows * COLUMNS;
        std::iter::once(Spot::Portrait)
            .chain((0..2).map(Spot::Weapon))
            .chain((0..4).map(Spot::Arm))
            .chain((0..cells).map(Spot::Cell))
            .chain((0..2).map(Spot::Divider))
            .chain([Spot::Lock, Spot::Plus, Spot::Minus])
            .chain((0..TABS).map(Spot::Tab))
            .chain([Spot::End, Spot::Side])
    }

    /// Where a spot is drawn.
    pub fn at(&self, spot: Spot) -> [f32; 4] {
        self.real(self.inside(spot))
    }

    /// The marble plate under the cells, with the column of the lock.
    pub fn tray(&self) -> [f32; 4] {
        self.real([self.bar(), PLATE[0], TRAY[1], PLATE[1] + self.more()])
    }

    /// The plate under the weapons.
    pub fn arms(&self) -> [f32; 4] {
        self.real([
            self.mirror(142.0, 104.0),
            PLATE[0] + self.more(),
            104.0,
            120.0,
        ])
    }

    /// The row with action, metres, blood, willpower and shots, directly above the bar.
    pub fn costs(&self) -> [f32; 4] {
        self.real([self.bar(), 30.0, TRAY[1], 36.0])
    }

    /// The one line of words above the costs.
    pub fn line(&self) -> [f32; 4] {
        self.real([self.bar(), 0.0, TRAY[1], 28.0])
    }

    /// The thin line between the cells and the column of the lock.
    pub fn rail(&self) -> [f32; 4] {
        self.real([self.bar() + RAIL, PLATE[0] + 9.0, 2.0, 102.0 + self.more()])
    }

    /// Places for the parts of the row of costs, `widths` wide in real pixels, centred as one.
    /// They move closer together, down to a fifth of the usual gap, before one is left out.
    pub fn cost_places(&self, widths: &[f32]) -> Vec<[f32; 4]> {
        let row = self.costs();
        let sum: f32 = widths.iter().sum();
        let gaps = widths.len().saturating_sub(1) as f32;
        let usual = 34.0 * self.place.unit;
        let gap = if gaps > 0.0 {
            ((row[2] - sum) / gaps).clamp(usual / 5.0, usual)
        } else {
            0.0
        };
        let mut x = row[0] + ((row[2] - sum - gap * gaps) / 2.0).max(0.0);
        let mut places = Vec::with_capacity(widths.len());
        for &width in widths {
            if x + width > row[0] + row[2] + 1.0 {
                break;
            }
            places.push([x.round(), row[1], width.round(), row[3]]);
            x += width + gap;
        }
        places
    }

    /// The spot under the pointer. The gaps between cells belong to the nearer cell, so there is
    /// no dead strip on the bar. The dividers only answer while the bar is unlocked.
    pub fn hit(&self, at: [f32; 2], unlocked: bool) -> Option<Spot> {
        let p = self.units(at);
        for spot in self.spots() {
            let field = match spot {
                Spot::Cell(place) => {
                    let [x, y] = self.corner(place);
                    [x, y, ROW, ROW]
                }
                Spot::Divider(which) => {
                    let mark = self.mark(which);
                    [
                        mark - 6.0,
                        PLATE[0] + FIRST[1],
                        GATE,
                        ROW * f32::from(self.rows),
                    ]
                }
                _ => self.inside(spot),
            };
            let inside = if round(spot) {
                let r = field[2] / 2.0;
                let [dx, dy] = [p[0] - field[0] - r, p[1] - field[1] - r];
                dx * dx + dy * dy <= r * r
            } else {
                within(field, p)
            };
            if inside {
                match spot {
                    Spot::Divider(_) if !unlocked => return self.drop(at).map(Spot::Cell),
                    _ => return Some(spot),
                }
            }
        }
        None
    }

    /// Whether a click here belongs to the group, also where no spot is. The world stays
    /// clickable around the round parts, and through the costs and the line.
    pub fn solid(&self, at: [f32; 2]) -> bool {
        within(self.tray(), at) || within(self.arms(), at) || self.hit(at, false).is_some()
    }

    /// The place a dragged thing falls into. Everything left of the thin line counts, so nobody
    /// has to aim at a gap.
    pub fn drop(&self, at: [f32; 2]) -> Option<u8> {
        let p = self.units(at);
        let left = self.bar();
        let top = PLATE[0];
        let height = PLATE[1] + self.more();
        if !within([left, top, RAIL, height], p) {
            return None;
        }
        let row = ((p[1] - top - FIRST[1]) / ROW).floor();
        let row = row.clamp(0.0, f32::from(self.rows - 1)) as u8;
        // A gap between two columns is shared by both.
        let border = |column: u8| {
            let gates = self.cuts.iter().filter(|&&cut| column == cut).count() as f32;
            self.column(column) - gates * GATE / 2.0
        };
        let column = (1..COLUMNS)
            .rev()
            .find(|&column| p[0] >= border(column))
            .unwrap_or(0);
        Some(row * COLUMNS + column)
    }

    /// The column a divider would stand before if it were let go here.
    pub fn cut(&self, which: u8, at: [f32; 2]) -> u8 {
        let p = self.units(at);
        let from = self.bar() + FIRST[0] + GATE / 2.0 + f32::from(which) * GATE;
        let column = ((p[0] - from) / ROW).round();
        column.clamp(1.0, f32::from(COLUMNS - 1)) as u8
    }

    /// The frame that is mint green while the bar is unlocked, two units around the plate.
    pub fn open_frame(&self) -> [f32; 4] {
        self.real([
            self.bar() - 2.0,
            PLATE[0] - 2.0,
            TRAY[1] + 4.0,
            PLATE[1] + self.more() + 4.0,
        ])
    }

    /// Additional height of the bar over two rows.
    fn more(&self) -> f32 {
        f32::from(self.rows - ROWS[0]) * ROW
    }

    fn mirror(&self, x: f32, width: f32) -> f32 {
        if self.swapped { DOCK[0] - x - width } else { x }
    }

    /// Left edge of the plate.
    fn bar(&self) -> f32 {
        self.mirror(TRAY[0], TRAY[1])
    }

    /// Left edge of a column's field.
    fn column(&self, column: u8) -> f32 {
        let gates = self.cuts.iter().filter(|&&cut| column >= cut).count() as f32;
        self.bar() + FIRST[0] + f32::from(column) * ROW + gates * GATE
    }

    /// Upper left corner of a cell's field.
    fn corner(&self, place: u8) -> [f32; 2] {
        let row = f32::from(place / COLUMNS);
        [
            self.column(place % COLUMNS),
            PLATE[0] + FIRST[1] + row * ROW,
        ]
    }

    /// Middle of a divider.
    fn mark(&self, which: u8) -> f32 {
        let which = which.min(1);
        let before = f32::from(self.cuts[usize::from(which)]);
        self.bar() + FIRST[0] + before * ROW + GATE / 2.0 + f32::from(which) * GATE
    }

    /// A spot in design pixels, measured from the upper left corner of the group.
    fn inside(&self, spot: Spot) -> [f32; 4] {
        // Everything but the bar hangs on the lower edge.
        let low = self.more();
        let arms = self.mirror(142.0, 104.0);
        let knob = |y: f32, size: f32| {
            [
                self.bar() + KNOBS - size / 2.0,
                PLATE[0] + low + y - size / 2.0,
                size,
                size,
            ]
        };
        match spot {
            Spot::Portrait => [self.mirror(0.0, 132.0), 64.0 + low, 132.0, 132.0],
            Spot::Weapon(which) => [
                arms + 6.0 + 47.0 * f32::from(which.min(1)),
                79.0 + low,
                45.0,
                45.0,
            ],
            Spot::Arm(which) => [
                arms + 5.0 + 24.0 * f32::from(which.min(3)),
                141.0 + low,
                22.0,
                22.0,
            ],
            Spot::Cell(place) => {
                let [x, y] = self.corner(place);
                [x + 2.0, y + 2.0, CELL, CELL]
            }
            Spot::Divider(which) => [
                self.mark(which) - 1.0,
                PLATE[0] + 8.0,
                2.0,
                104.0 + self.more(),
            ],
            Spot::Lock => knob(25.0, 34.0),
            Spot::Plus => knob(63.0, 27.0),
            Spot::Minus => knob(96.0, 27.0),
            Spot::Tab(which) => {
                let x = self.bar() + 116.0 + 100.0 * f32::from(which.min(TABS - 1));
                [x, 194.0 + low, 99.0, 30.0]
            }
            Spot::End => [self.mirror(1098.0, 132.0), 64.0 + low, 132.0, 132.0],
            Spot::Side => [self.mirror(1242.0, 58.0), 101.0 + low, 58.0, 58.0],
        }
    }

    /// The exact upper left corner of the group. Its place is given in whole pixels, so what
    /// was rounded away is shared by both sides, and the lower edge counts from below.
    fn origin(&self) -> [f32; 2] {
        let [left, top, width, height] = self.place.rect;
        let unit = self.place.unit;
        [
            left + (width - DOCK[0] * unit) / 2.0,
            top + height - (DOCK[1] + self.more()) * unit,
        ]
    }

    /// From design pixels in the group to whole real pixels on the screen. Corner and size are
    /// rounded for themselves, so equal things are equally large everywhere.
    fn real(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [left, top] = self.origin();
        let unit = self.place.unit;
        [
            (left + x * unit).round(),
            (top + y * unit).round(),
            (w * unit).round().max(1.0),
            (h * unit).round().max(1.0),
        ]
    }

    /// From real pixels on the screen to design pixels in the group.
    fn units(&self, at: [f32; 2]) -> [f32; 2] {
        let [left, top] = self.origin();
        [
            (at[0] - left) / self.place.unit,
            (at[1] - top) / self.place.unit,
        ]
    }
}

/// Whether a spot is a disc and not a rectangle.
pub fn round(spot: Spot) -> bool {
    use Spot::*;
    matches!(spot, Portrait | Arm(_) | Lock | Plus | Minus | End | Side)
}

fn within([x, y, w, h]: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}

#[cfg(test)]
mod tests {
    use super::super::super::place::{LogSize, Part, Wish, lay};
    use super::*;

    const SIZES: [[f32; 2]; 7] = [
        [1280.0, 720.0],
        [1280.0, 960.0],
        [1366.0, 768.0],
        [1920.0, 1080.0],
        [2560.0, 1600.0],
        [3440.0, 1440.0],
        [3840.0, 2160.0],
    ];

    fn place(size: [f32; 2], scale: f32, rows: u8) -> Place {
        let log = LogSize::Small;
        lay(&Wish {
            size,
            scale,
            heads: 4,
            log,
            rows,
        })
        .at(Part::Dock)
    }

    fn all(mut look: impl FnMut(Group, Place)) {
        for size in SIZES {
            for scale in [0.8, 1.0, 1.5, 2.0] {
                for rows in 2..=4 {
                    let place = place(size, scale, rows);
                    for cuts in [[8, 11], [1, 2], [12, 13], [5, 5]] {
                        for swapped in [false, true] {
                            look(Group::new(place, rows, cuts, swapped), place);
                        }
                    }
                }
            }
        }
    }

    fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
        [x + w / 2.0, y + h / 2.0]
    }

    #[test]
    fn approved_picture() {
        // The picture was drawn at 1920x1200 with two rows.
        let group = Group::new(place([1920.0, 1200.0], 1.0, 2), 2, [8, 11], false);
        for (spot, rect) in [
            (Spot::Portrait, [310.0, 1030.0, 132.0, 132.0]),
            (Spot::Weapon(0), [458.0, 1045.0, 45.0, 45.0]),
            (Spot::Weapon(1), [505.0, 1045.0, 45.0, 45.0]),
            (Spot::Arm(3), [529.0, 1107.0, 22.0, 22.0]),
            (Spot::Cell(0), [576.0, 1044.0, 50.0, 50.0]),
            (Spot::Cell(8), [1020.0, 1044.0, 50.0, 50.0]),
            (Spot::Cell(27), [1302.0, 1098.0, 50.0, 50.0]),
            (Spot::Lock, [1357.0, 1044.0, 34.0, 34.0]),
            (Spot::Tab(0), [682.0, 1160.0, 99.0, 30.0]),
            (Spot::End, [1408.0, 1030.0, 132.0, 132.0]),
            (Spot::Side, [1552.0, 1067.0, 58.0, 58.0]),
        ] {
            assert_eq!(group.at(spot), rect, "{spot:?}");
        }
        assert_eq!(group.tray(), [566.0, 1036.0, 832.0, 120.0]);
        assert_eq!(group.costs(), [566.0, 996.0, 832.0, 36.0]);
        let four = Group::new(place([1920.0, 1200.0], 1.0, 4), 4, [8, 11], false);
        assert_eq!(four.tray(), [566.0, 928.0, 832.0, 228.0]);
        assert_eq!(four.at(Spot::Cell(0)), [576.0, 936.0, 50.0, 50.0]);
        assert_eq!(four.at(Spot::Lock), group.at(Spot::Lock));
    }

    #[test]
    fn inside_and_apart() {
        all(|group, place| {
            let [x, y, w, h] = place.rect;
            let spots: Vec<Spot> = group.spots().collect();
            for (i, &a) in spots.iter().enumerate() {
                let r = group.at(a);
                assert!(
                    r[0] >= x - 1.0 && r[0] + r[2] <= x + w + 1.0,
                    "{a:?} {group:?}"
                );
                assert!(
                    r[1] >= y - 1.0 && r[1] + r[3] <= y + h + 1.0,
                    "{a:?} {group:?}"
                );
                for &b in &spots[i + 1..] {
                    let s = group.at(b);
                    let wide = (r[0] + r[2]).min(s[0] + s[2]) - r[0].max(s[0]);
                    let high = (r[1] + r[3]).min(s[1] + s[3]) - r[1].max(s[1]);
                    let apart = wide <= 1.0 || high <= 1.0;
                    // Two dividers may stand at the same column when a part of the bar is empty.
                    assert!(apart, "{a:?} lies on {b:?} {group:?}");
                }
            }
        });
    }

    #[test]
    fn only_the_bar_moves_with_the_rows() {
        for size in SIZES {
            // Only where the group keeps its size: on low windows more rows shrink it.
            let two = place(size, 1.0, 2);
            for rows in 3..=4 {
                let more = place(size, 1.0, rows);
                if (more.unit - two.unit).abs() > 0.001 {
                    continue;
                }
                for swapped in [false, true] {
                    let a = Group::new(two, 2, [8, 11], swapped);
                    let b = Group::new(more, rows, [8, 11], swapped);
                    for spot in a.spots() {
                        if matches!(spot, Spot::Cell(_) | Spot::Divider(_)) {
                            continue;
                        }
                        let [r, s] = [a.at(spot), b.at(spot)];
                        assert!((r[0] - s[0]).abs() <= 1.0, "{spot:?} at {size:?}");
                        assert!((r[1] - s[1]).abs() <= 1.0, "{spot:?} at {size:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn clicks_find_what_is_seen() {
        all(|group, _| {
            for spot in group.spots() {
                let hit = group.hit(middle(group.at(spot)), true);
                let same = matches!((spot, hit), (Spot::Divider(_), Some(Spot::Divider(_))));
                assert!(
                    hit == Some(spot) || same,
                    "{spot:?} gave {hit:?} in {group:?}"
                );
            }
        });
    }

    #[test]
    fn no_dead_strip() {
        let group = Group::new(place([2560.0, 1600.0], 1.0, 4), 4, [8, 11], false);
        let first = group.at(Spot::Cell(0));
        let last = group.at(Spot::Cell(55));
        let mut y = first[1];
        while y < last[1] + last[3] {
            let mut x = first[0];
            while x < last[0] + last[2] {
                assert!(
                    matches!(group.hit([x, y], false), Some(Spot::Cell(_))),
                    "{x} {y}"
                );
                assert_eq!(group.hit([x, y], false), group.drop([x, y]).map(Spot::Cell));
                x += 1.0;
            }
            y += 3.0;
        }
        let lock = middle(group.at(Spot::Lock));
        assert_eq!(group.drop(lock), None);
        assert!(group.solid([first[0] - 5.0, first[1]]));
        assert!(
            !group.solid(middle(group.costs())),
            "the world is seen through the costs"
        );
    }

    #[test]
    fn dividers_stay_where_they_are_let_go() {
        for cuts in [[8, 11], [3, 9], [1, 13]] {
            for swapped in [false, true] {
                let group = Group::new(place([1920.0, 1080.0], 1.0, 2), 2, cuts, swapped);
                for which in 0..2 {
                    let at = middle(group.at(Spot::Divider(which)));
                    assert_eq!(group.cut(which, at), cuts[usize::from(which)]);
                    let next = [at[0] + 54.0, at[1]];
                    let column = (cuts[usize::from(which)] + 1).min(COLUMNS - 1);
                    assert_eq!(group.cut(which, next), column);
                }
            }
        }
    }

    #[test]
    fn costs_fit() {
        let group = Group::new(place([1920.0, 1080.0], 1.0, 2), 2, [8, 11], false);
        let row = group.costs();
        let places = group.cost_places(&[90.0, 70.0, 150.0, 120.0, 40.0]);
        assert_eq!(places.len(), 5);
        let left = places[0][0] - row[0];
        let right = row[0] + row[2] - places[4][0] - places[4][2];
        assert!((left - right).abs() <= 2.0);
        assert_eq!(group.cost_places(&[400.0, 380.0, 200.0]).len(), 2);
        assert!(group.cost_places(&[]).is_empty());
    }
}
