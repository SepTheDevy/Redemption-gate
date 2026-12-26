//! Where every part of the main screen stands.
//!
//! One pure function: window size, interface size and a few switches go in, one rectangle and
//! one unit per part come out. Nothing else decides a position on the main screen, so exploring,
//! aiming, defending and waiting always show the same parts in the same places. A hidden part
//! leaves its place empty, the others never move up.
//!
//! Numbers are design pixels: one unit is one real pixel at 1920x1080 and 100 percent. A part
//! keeps the size the player asked for as long as all parts fit beside each other. When they do
//! not, the part shrinks as a whole, so nothing is ever cut off.

/// A part of the main screen.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Part {
    /// Cards of the party, left edge.
    Party,
    /// Order of the turns, top centre.
    Turns,
    /// Whoever is aimed at or pointed at, below the order of the turns.
    Target,
    /// Small map, top right.
    Map,
    /// Current goal, below the small map.
    Goal,
    /// Combat log, right edge above the bottom group.
    Log,
    /// Short words: "Your turn", "Round 4", "Game saved".
    Word,
    /// Defence question and other short choices, directly above the bottom group.
    Choice,
    /// Portrait, weapons, costs, hotbar and end of the turn, bottom centre.
    Dock,
}

impl Part {
    pub const ALL: [Part; 9] = [
        Part::Party,
        Part::Turns,
        Part::Target,
        Part::Map,
        Part::Goal,
        Part::Log,
        Part::Word,
        Part::Choice,
        Part::Dock,
    ];

    /// Name in interface.json. Never change one: players have them in their files.
    pub fn name(self) -> &'static str {
        match self {
            Part::Party => "party",
            Part::Turns => "turns",
            Part::Target => "target",
            Part::Map => "map",
            Part::Goal => "goal",
            Part::Log => "log",
            Part::Word => "word",
            Part::Choice => "choice",
            Part::Dock => "dock",
        }
    }
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// How far the log is open.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum LogSize {
    /// Only the button.
    Shut,
    #[default]
    Small,
    Middle,
    Tall,
}

impl LogSize {
    pub const ALL: [LogSize; 4] = [
        LogSize::Shut,
        LogSize::Small,
        LogSize::Middle,
        LogSize::Tall,
    ];
    /// Name in interface.json.
    pub fn name(self) -> &'static str {
        match self {
            LogSize::Shut => "shut",
            LogSize::Small => "small",
            LogSize::Middle => "middle",
            LogSize::Tall => "tall",
        }
    }
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
    fn height(self) -> f32 {
        match self {
            LogSize::Shut => LOG_BUTTON,
            LogSize::Small => 166.0,
            LogSize::Middle => 296.0,
            LogSize::Tall => 466.0,
        }
    }
}

/// What the player and the moment ask for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish {
    /// Real pixels of the window.
    pub size: [f32; 2],
    /// Interface size, 0.8 to 2.0.
    pub scale: f32,
    /// Cards in the party column, 1 to 4.
    pub heads: u8,
    pub log: LogSize,
    /// Rows of the hotbar, 2 to 4. The hotbar grows upwards.
    pub rows: u8,
}

/// A rectangle `[x, y, width, height]` in whole real pixels and the real pixels per unit in it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Place {
    pub rect: [f32; 4],
    pub unit: f32,
}

impl Place {
    /// Size in units: what the content of the part can work with.
    pub fn units(&self) -> [f32; 2] {
        [self.rect[2] / self.unit, self.rect[3] / self.unit]
    }

    pub fn right(&self) -> f32 {
        self.rect[0] + self.rect[2]
    }

    pub fn bottom(&self) -> f32 {
        self.rect[1] + self.rect[3]
    }
}

/// The finished arrangement.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen {
    places: [Place; Part::ALL.len()],
    /// Free ground for windows: right of the party, below the turns, above the bottom group.
    room: [f32; 4],
    size: [f32; 2],
    unit: f32,
}

/// Distance to the edge of the screen and between parts.
const EDGE: f32 = 16.0;
const GAP: f32 = 8.0;

/// Bottom group with two rows. From the lower edge: 10 free, tabs 30, 4, bar 120, 4, costs 36, 2,
/// one line 28. From the left: portrait 132, 10, weapons 104, 10, bar 832, 10, end of the turn
/// 132, 12, small button 58. Swapped: small button, end of the turn, bar, weapons, portrait.
pub const DOCK: [f32; 2] = [1300.0, 234.0];
/// The line of words at the upper edge of the bottom group.
pub const NOTE: f32 = 28.0;
/// Fewest and most rows of the hotbar.
pub const ROWS: [u8; 2] = [2, 4];
/// Height of one more row. Only the hotbar with its costs and the line above it goes up,
/// everything beside it stays.
pub const ROW: f32 = 54.0;
/// The hotbar stands between these two in the bottom group, whichever side the portrait is on.
const BAR: [f32; 2] = [212.0, 1088.0];
/// One card with room for the states at its right side.
pub const CARD: [f32; 2] = [78.0, 112.0];
pub const CARD_PITCH: f32 = 118.0;
const PARTY_W: f32 = 112.0;
/// Room for a round button above and one row of buttons below the cards.
pub const PARTY_ENDS: f32 = 42.0;
/// Tallest tile, with 10 above it.
const TURNS_H: f32 = 104.0;
/// Lower edge of the usual tiles: windows begin below it.
const TILES_END: f32 = 96.0;
pub const TARGET: [f32; 2] = [380.0, 72.0];
pub const MAP: [f32; 2] = [300.0, 292.0];
const GOAL_H: f32 = 64.0;
const LOG_W: f32 = 420.0;
pub const LOG_BUTTON: f32 = 44.0;
const WORD: [f32; 2] = [720.0, 72.0];
/// First line and four rows of 40.
pub const CHOICE: [f32; 2] = [680.0, 206.0];

/// Real pixels per unit before a part has to shrink.
pub fn unit(size: [f32; 2], scale: f32) -> f32 {
    (size[0] / 1920.0).min(size[1] / 1080.0).max(0.8) * scale.clamp(0.8, 2.0)
}

/// Places every part.
pub fn lay(wish: &Wish) -> Screen {
    let [w, h] = [wish.size[0].max(640.0), wish.size[1].max(400.0)];
    let unit = unit([w, h], wish.scale);
    // On very wide screens the parts at the edges come inwards: eyes and hand travel less.
    let wide = w.min(h * 2.4);
    let left = ((w - wide) / 2.0).round();
    let right = w - left;
    let centre = w / 2.0;

    // Bottom group. At most a third of the height, a little more with more rows: at the usual
    // sizes a new row makes the hotbar taller and not its letters smaller.
    let dock_h = DOCK[1] + f32::from(wish.rows.clamp(ROWS[0], ROWS[1]) - ROWS[0]) * ROW;
    let du = unit
        .min(wide / (DOCK[0] + 2.0 * GAP))
        .min(h * 0.34 / DOCK[1])
        .min(h * 0.42 / dock_h);
    let dock = place(
        centre - DOCK[0] * du / 2.0,
        h - dock_h * du,
        DOCK[0] * du,
        dock_h * du,
        du,
    );
    // Upper edge of what stands beside the hotbar. More rows do not lift it.
    let shoulder = (h - DOCK[1] * du).ceil();

    // Party column. Beside the bottom group it may use the full height, otherwise it stays above.
    let heads = f32::from(wish.heads.clamp(1, 4));
    let tall = heads * CARD_PITCH - (CARD_PITCH - CARD[1]) + 2.0 * PARTY_ENDS;
    let column = |u: f32| {
        let reach = left + (EDGE + PARTY_W + GAP) * u;
        let floor = if reach <= dock.rect[0] {
            h - EDGE * u
        } else if reach <= dock.rect[0] + BAR[0] * du {
            shoulder - GAP * u
        } else {
            dock.rect[1] - GAP * u
        };
        (floor - EDGE * u, floor)
    };
    // The unit decides whether the column fits beside the group, so try the wish first.
    let mut pu = unit;
    for _ in 0..3 {
        pu = pu.min(column(pu).0 / tall);
    }
    let (_, floor) = column(pu);
    let top = (h * 0.45 - tall * pu / 2.0)
        .min(floor - tall * pu)
        .max(EDGE * pu);
    let party = place(left + EDGE * pu, top, PARTY_W * pu, tall * pu, pu);

    // Small map and goal.
    let mu = unit
        .min(h * 0.42 / (MAP[1] + GOAL_H + GAP))
        .min(wide * 0.24 / MAP[0]);
    let map = place(right - MAP[0] * mu, 0.0, MAP[0] * mu, MAP[1] * mu, mu);
    let goal = place(map.rect[0], map.bottom(), map.rect[2], GOAL_H * mu, mu);

    // Order of the turns, as wide as the space between party and map allows on both sides.
    let tu = unit.min(h * 0.26 / (TURNS_H + TARGET[1] + GAP));
    let half = (centre - party.right() - GAP * tu).min(map.rect[0] - GAP * tu - centre);
    let turns = place(centre - half, 0.0, 2.0 * half, TURNS_H * tu, tu);
    let ou = tu.min(2.0 * half / TARGET[0]);
    let target = place(
        centre - TARGET[0] * ou / 2.0,
        turns.bottom(),
        TARGET[0] * ou,
        TARGET[1] * ou,
        ou,
    );

    // Log: above the bottom group when that reaches below it, otherwise down to the edge.
    let lu = unit.min(h * 0.22 / LogSize::Small.height());
    let log_w = (LOG_W * lu).min(wide * 0.24);
    let log_x = right - EDGE * lu - log_w;
    let log_floor = if dock.rect[0] + BAR[1] * du + GAP * lu > log_x {
        dock.rect[1] - GAP * lu
    } else if dock.right() + GAP * lu > log_x {
        shoulder - GAP * lu
    } else {
        h - EDGE * lu
    };
    let log_h = (wish.log.height() * lu).min(log_floor - goal.bottom() - GAP * lu);
    let log = place(log_x, log_floor - log_h, log_w, log_h, lu);

    // Choices stand between party and log, short words between target and choices.
    let side = (centre - party.right() - GAP * unit).min(log.rect[0] - GAP * unit - centre);
    let free = dock.rect[1] - target.bottom() - h * 0.072 - GAP * unit * 2.0;
    let cu = unit
        .min(2.0 * side / CHOICE[0])
        .min(h * 0.3 / CHOICE[1])
        .min(free / (CHOICE[1] + GAP));
    let choice = place(
        centre - CHOICE[0] * cu / 2.0,
        dock.rect[1] - GAP * cu - CHOICE[1] * cu,
        CHOICE[0] * cu,
        CHOICE[1] * cu,
        cu,
    );
    let word_w = (map.rect[0] - centre).min(centre - party.right()) * 2.0;
    let wu = unit
        .min((word_w - 2.0 * GAP) / WORD[0])
        .min(h * 0.072 / WORD[1]);
    let word = place(
        centre - WORD[0] * wu / 2.0,
        target.bottom() + GAP * wu * 0.5,
        WORD[0] * wu,
        WORD[1] * wu,
        wu,
    );

    let room_y = (TILES_END + GAP) * tu;
    let room_x = party.right() + GAP * unit.min(1.5);
    let room = [
        room_x.round(),
        room_y.round(),
        (right - EDGE * unit.min(1.5) - room_x).round(),
        (dock.rect[1] - GAP * du - room_y).round(),
    ];
    let mut screen = Screen {
        places: [Place::default(); Part::ALL.len()],
        room,
        size: [w, h],
        unit,
    };
    for (part, place) in [
        (Part::Party, party),
        (Part::Turns, turns),
        (Part::Target, target),
        (Part::Map, map),
        (Part::Goal, goal),
        (Part::Log, log),
        (Part::Word, word),
        (Part::Choice, choice),
        (Part::Dock, dock),
    ] {
        screen.places[part as usize] = place;
    }
    screen
}

impl Screen {
    pub fn at(&self, part: Part) -> Place {
        self.places[part as usize]
    }

    /// The panel of the foe goes to the upper edge while nobody waits for a turn.
    pub fn without_turns(mut self) -> Self {
        let target = &mut self.places[Part::Target as usize];
        target.rect[1] = (4.0 * target.unit).ceil();
        self
    }

    /// Ground on which windows do not hide the party, the turns or the bottom group.
    pub fn room(&self) -> [f32; 4] {
        self.room
    }

    /// Place for a window. `best` is the size it would like, `least` the smallest size its
    /// content still works in (it scrolls inside), both in units.
    ///
    /// The letters keep the size the player asked for. When the free ground is too small for
    /// that, the window grows over the bottom group first, then over the rest of the screen, and
    /// only a window that does not fit the whole screen shrinks.
    pub fn window(&self, best: [f32; 2], least: [f32; 2], x: Across) -> Place {
        let [w, h] = self.size;
        let edge = GAP;
        let u = self
            .unit
            .min((w - 2.0 * edge) / least[0])
            .min((h - 2.0 * edge) / least[1]);
        let [rx, ry, rw, rh] = self.room;
        let (mut x0, mut x1, mut y0, mut y1) = (rx, rx + rw, ry, ry + rh);
        if y1 - y0 < least[1] * u {
            y1 = h - edge;
        }
        if y1 - y0 < least[1] * u {
            y0 = edge;
        }
        if x1 - x0 < least[0] * u {
            x0 = edge;
            x1 = w - edge;
        }
        let wide = (best[0] * u).min(x1 - x0);
        let tall = (best[1] * u).min(y1 - y0);
        let at = match x {
            Across::Left => x0,
            Across::Middle => ((w - wide) / 2.0).clamp(x0, x1 - wide),
            Across::Right => x1 - wide,
        };
        place(at, y0, wide, tall, u)
    }
}

/// Side of the free ground a window starts at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Across {
    Left,
    Middle,
    Right,
}

/// Whole pixels keep edges and letters sharp. Rounds inwards, so neighbours never touch.
fn place(x: f32, y: f32, w: f32, h: f32, unit: f32) -> Place {
    let (x0, y0) = (x.ceil(), y.ceil());
    let (x1, y1) = ((x + w).floor(), (y + h).floor());
    Place {
        rect: [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)],
        unit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPES: [[f32; 2]; 9] = [
        [1280.0, 720.0],
        [1366.0, 768.0],
        [1600.0, 1200.0],
        [1920.0, 1080.0],
        [1920.0, 1200.0],
        [2560.0, 1600.0],
        [3440.0, 1440.0],
        [3840.0, 2160.0],
        [5120.0, 1440.0],
    ];
    const SIZES: [f32; 5] = [0.8, 1.0, 1.3, 1.6, 2.0];
    const LOGS: [LogSize; 4] = [
        LogSize::Shut,
        LogSize::Small,
        LogSize::Middle,
        LogSize::Tall,
    ];

    fn every(mut check: impl FnMut(&Wish, &Screen)) {
        for size in SHAPES {
            for scale in SIZES {
                for heads in 1..=4 {
                    for log in LOGS {
                        for rows in ROWS[0]..=ROWS[1] {
                            let wish = Wish {
                                size,
                                scale,
                                heads,
                                log,
                                rows,
                            };
                            check(&wish, &lay(&wish));
                        }
                    }
                }
            }
        }
    }

    fn overlap(a: Place, b: Place) -> bool {
        a.rect[0] < b.right()
            && b.rect[0] < a.right()
            && a.rect[1] < b.bottom()
            && b.rect[1] < a.bottom()
    }

    /// What a part really covers. The bottom group is a wide foot and the hotbar standing on it.
    fn covers(screen: &Screen, part: Part) -> [Place; 2] {
        let p = screen.at(part);
        if part != Part::Dock {
            return [p, p];
        }
        let top = (p.bottom() - DOCK[1] * p.unit).max(p.rect[1]);
        let foot = Place {
            rect: [p.rect[0], top, p.rect[2], p.bottom() - top],
            unit: p.unit,
        };
        let [from, to] = BAR.map(|x| p.rect[0] + x * p.unit);
        let bar = Place {
            rect: [from, p.rect[1], to - from, p.rect[3]],
            unit: p.unit,
        };
        [foot, bar]
    }

    #[test]
    fn every_part_stays_on_the_screen() {
        every(|wish, screen| {
            for part in Part::ALL {
                let p = screen.at(part);
                assert!(
                    p.rect[0] >= 0.0
                        && p.rect[1] >= 0.0
                        && p.right() <= wish.size[0]
                        && p.bottom() <= wish.size[1]
                        && p.rect[2] > 0.0
                        && p.rect[3] > 0.0,
                    "{part:?} {p:?} {wish:?}"
                );
            }
        });
    }

    #[test]
    fn no_part_covers_another() {
        every(|wish, screen| {
            for (i, a) in Part::ALL.into_iter().enumerate() {
                for b in Part::ALL.into_iter().skip(i + 1) {
                    for (x, y) in covers(screen, a)
                        .into_iter()
                        .flat_map(|x| covers(screen, b).map(|y| (x, y)))
                    {
                        assert!(!overlap(x, y), "{a:?} {x:?} over {b:?} {y:?} {wish:?}");
                    }
                }
            }
        });
    }

    #[test]
    fn letters_keep_a_readable_size() {
        every(|wish, screen| {
            let asked = unit(wish.size, wish.scale);
            for part in Part::ALL {
                let got = screen.at(part).unit;
                // At the usual sizes nothing shrinks by more than a tenth.
                let least = if wish.scale <= 1.0 && wish.size[1] >= 1080.0 {
                    asked * 0.9
                } else {
                    (asked * 0.45).min(0.62)
                };
                assert!(got >= least, "{part:?} {got} of {asked} {wish:?}");
            }
        });
    }

    #[test]
    fn at_full_hd_the_numbers_of_the_design_hold() {
        let wish = Wish {
            size: [1920.0, 1080.0],
            scale: 1.0,
            heads: 4,
            log: LogSize::Small,
            rows: 2,
        };
        let screen = lay(&wish);
        for part in Part::ALL {
            assert_eq!(screen.at(part).unit, 1.0, "{part:?}");
        }
        assert_eq!(screen.at(Part::Dock).rect, [310.0, 846.0, 1300.0, 234.0]);
        let four = lay(&Wish { rows: 4, ..wish });
        assert_eq!(four.at(Part::Dock).rect, [310.0, 738.0, 1300.0, 342.0]);
        assert_eq!(screen.at(Part::Party).rect[0], 16.0);
        assert_eq!(screen.at(Part::Map).rect, [1620.0, 0.0, 300.0, 292.0]);
        let window = screen.window([1040.0, 734.0], [760.0, 480.0], Across::Left);
        assert_eq!(window.rect, [136.0, 104.0, 1040.0, 734.0]);
    }

    #[test]
    fn a_change_of_the_moment_moves_nothing() {
        // Opening the log or losing a member never moves the other parts.
        every(|wish, screen| {
            let other = lay(&Wish {
                log: LogSize::Tall,
                ..*wish
            });
            for part in Part::ALL {
                if part != Part::Log {
                    assert_eq!(screen.at(part), other.at(part), "{part:?} {wish:?}");
                }
            }
            let full = lay(&Wish { heads: 4, ..*wish });
            assert_eq!(screen.at(Part::Dock), full.at(Part::Dock));
            assert_eq!(screen.at(Part::Map), full.at(Part::Map));
        });
    }

    #[test]
    fn more_rows_only_push_up_what_stands_on_the_hotbar() {
        every(|wish, screen| {
            let four = lay(&Wish { rows: 4, ..*wish });
            for part in [
                Part::Party,
                Part::Turns,
                Part::Target,
                Part::Map,
                Part::Goal,
                Part::Word,
            ] {
                // At very large sizes the whole group shrinks a little, so its neighbours may use
                // the ground it leaves.
                if screen.at(Part::Dock).unit == four.at(Part::Dock).unit {
                    assert_eq!(screen.at(part), four.at(part), "{part:?} {wish:?}");
                }
            }
            if wish.scale <= 1.3 && wish.size[1] >= 1080.0 {
                let [now, then] = [screen, &four].map(|s| s.at(Part::Dock));
                assert_eq!(now.unit, then.unit, "{wish:?}");
                assert_eq!([now.rect[0], now.bottom()], [then.rect[0], then.bottom()]);
            }
        });
        // The log beside the hotbar stays as well on the usual screens.
        for size in [
            [1920.0, 1080.0],
            [1920.0, 1200.0],
            [2560.0, 1440.0],
            [2560.0, 1600.0],
        ] {
            let wish = Wish {
                size,
                scale: 1.0,
                heads: 4,
                log: LogSize::Small,
                rows: 2,
            };
            assert_eq!(
                lay(&wish).at(Part::Log),
                lay(&Wish { rows: 4, ..wish }).at(Part::Log)
            );
        }
    }

    #[test]
    fn windows_fit_and_keep_their_letters() {
        every(|wish, screen| {
            for x in [Across::Left, Across::Middle, Across::Right] {
                let p = screen.window([1040.0, 734.0], [760.0, 480.0], x);
                assert!(p.rect[0] >= 0.0 && p.rect[1] >= 0.0, "{p:?} {wish:?}");
                assert!(
                    p.right() <= wish.size[0] && p.bottom() <= wish.size[1],
                    "{p:?} {wish:?}"
                );
                let asked = unit(wish.size, wish.scale);
                assert!(p.unit >= asked * 0.75, "{} of {asked} {wish:?}", p.unit);
                assert!(
                    p.units()[0] >= 758.0 && p.units()[1] >= 478.0,
                    "{p:?} {wish:?}"
                );
            }
        });
    }

    #[test]
    fn outside_a_fight_the_panel_of_the_foe_is_at_the_edge() {
        for size in SHAPES {
            for scale in SIZES {
                let usual = lay(&Wish {
                    size,
                    scale,
                    heads: 4,
                    log: LogSize::Small,
                    rows: 2,
                });
                let calm = usual.without_turns();
                let (at, was) = (calm.at(Part::Target), usual.at(Part::Target));
                assert!(at.rect[1] <= 5. * at.unit, "{size:?} {scale}");
                assert_eq!((at.rect[0], at.rect[2]), (was.rect[0], was.rect[2]));
                assert_eq!(calm.at(Part::Word), usual.at(Part::Word));
            }
        }
    }
}
