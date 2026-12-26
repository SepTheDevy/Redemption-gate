//! The front door and pause screen share the same actions, artwork and settings.
use super::{canvas::*, *};
mod audio;
pub(super) use audio::{Audio, Edit};

const GOLD: u32 = 0xffdfb777;
const PALE: u32 = 0xffffe8bb;
const BRONZE: u32 = 0xff8a6643;
const WINE: u32 = 0xff661829;
/// Room for the line below the level of the enemies.
const HINT: i32 = 26;

#[derive(Default)]
pub(super) struct State {
    pub story: bool,
    pub art: Option<PathBuf>,
    pub mixer: Option<crate::sound::SharedMixer>,
    pub drag: Option<usize>,
    pub audio_row: usize,
    pub selection: usize,
    pub cursor: Option<Point>,
    pub back: Vec<(Panel, usize)>,
    /// The player has been told that leaving now loses progress.
    pub warned: bool,
}
impl State {
    pub fn clear(&mut self) {
        self.back.clear();
        self.warned = false;
        self.selection = 0;
        self.drag = None;
    }
    pub fn push(&mut self, from: Panel) {
        self.back.push((from, self.selection));
        self.selection = 0;
    }
    pub fn pop(&mut self) -> Option<Panel> {
        let (p, i) = self.back.pop()?;
        self.selection = i;
        Some(p)
    }
    /// An aspect-filled copy of the in-engine Prague view. Leaves the tower to
    /// the right of the lettering and keeps menus usable without the gallery.
    /// `unit`: pixels for one unit of the lettering.
    fn background(&self, (width, height): (u32, u32), unit: f32) -> Vec<u8> {
        let source = self
            .art
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|b| crate::hd::read_png(&b).ok());
        let (w, h) = (width as f32, height as f32);
        let (sw, sh) = source
            .as_ref()
            .map_or((1., 1.), |p| (p.width as f32, p.height as f32));
        let scale = (sw / (w * 0.84)).min(sh / h);
        let offset = (w * 0.16).min((w - 720. * unit) * 0.4);
        let row = |y: usize, line: &mut [u8]| {
            let y = y as f32;
            let edge = (2. * y / h - 1.).powi(4);
            let v = (sh * 0.46 + (y - h * 0.46) * scale).clamp(0., sh - 1.);
            for (x, p) in line.chunks_exact_mut(4).enumerate() {
                let x = x as f32;
                let u = (sw * 0.46 + (x - w * 0.54 - offset * 0.35) * scale).clamp(0., sw - 1.);
                let t = ((x - w * 0.5 + 430. * unit) / (500. * unit)).clamp(0., 1.);
                let fade = t * t * (3. - 2. * t);
                let light = (0.04 + 0.96 * fade) * (1. - 0.50 * edge);
                let glow = (1. - edge) * (1. - fade);
                let ink = [11. + glow * 16., 8. + glow * 4., 14. + glow * 5.];
                let art = source
                    .as_ref()
                    .map_or(ink, |a| between(&a.rgba, sw as usize, [u, v]));
                for k in 0..3 {
                    p[k] = (ink[k] * (1. - light) + art[k] * light + 0.5) as u8;
                }
                p[3] = 255;
            }
        };
        // Four million pixels on a large screen: every core helps.
        let mut pixels = vec![0; (width * height * 4) as usize];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(12));
        let part = (height as usize).div_ceil(threads).max(1);
        let line = (width * 4) as usize;
        std::thread::scope(|s| {
            for (n, rows) in pixels.chunks_mut(part * line).enumerate() {
                let row = &row;
                s.spawn(move || {
                    for (i, r) in rows.chunks_exact_mut(line).enumerate() {
                        row(n * part + i, r);
                    }
                });
            }
        });
        pixels
    }
}
/// The colour of a picture between its pixels.
fn between(rgba: &[u8], width: usize, [u, v]: [f32; 2]) -> [f32; 3] {
    let (x, y) = (u as usize, v as usize);
    let (fx, fy) = (u.fract(), v.fract());
    let at = |x: usize, y: usize, k: usize| {
        let i = (y * width + x.min(width - 1)) * 4 + k;
        rgba.get(i).map_or(0., |&p| f32::from(p))
    };
    let below = if (y + 1) * width * 4 < rgba.len() {
        y + 1
    } else {
        y
    };
    [0, 1, 2].map(|k| {
        let top = at(x, y, k) * (1. - fx) + at(x + 1, y, k) * fx;
        let low = at(x, below, k) * (1. - fx) + at(x + 1, below, k) * fx;
        top * (1. - fy) + low * fy
    })
}
fn flourish(c: &mut Canvas, x: i32, y: i32, r: i32) {
    for s in [-1, 1] {
        c.line((x + s * 14, y), (x + s * r, y), BRONZE);
        c.diamond(x + s * r, y, 2, GOLD);
        c.diamond(x + s * 15, y, 3, GOLD);
        c.line((x, y - 8), (x + s * 8, y), GOLD);
        c.line((x, y + 8), (x + s * 8, y), GOLD);
    }
    c.diamond(x, y, 5, RUBY);
    c.diamond(x - 1, y - 2, 1, PALE);
}
fn frame(c: &mut Canvas, [x, y, w, h]: Box2) {
    c.rect([x - 6, y - 6, w + 12, h + 12], 0x98050009);
    c.rect([x, y, w, h], 0xfc130e14);
    c.border([x, y, w, h], BRONZE);
    c.border([x + 5, y + 5, w - 10, h - 10], 0xff452630);
    for a in [x + 5, x + w - 6] {
        for b in [y + 5, y + h - 6] {
            c.diamond(a, b, 4, GOLD);
            c.diamond(a, b, 2, WINE);
        }
    }
}

impl Gate {
    pub(super) fn paint_title(&self, c: &mut Canvas) {
        let (size, unit) = (c.size(), c.unit());
        let key = (&self.menu.art, size, unit.to_bits());
        let whole = [0., 0., size.0 as f32, size.1 as f32];
        c.scene(key, size, whole, || Some(self.menu.background(size, unit)));
        if self.panel != Panel::Start {
            c.rect(c.whole(), 0x8609060e);
        }
    }

    fn choices(&self) -> Vec<(&'static str, Action)> {
        use Action::*;
        let story = if self.menu.story { Story } else { New };
        let mut rows = Vec::with_capacity(7);
        match self.panel {
            Panel::Start => rows.extend([
                ("New Game", story),
                ("Load My Saves", Open(Panel::Saves)),
                ("Settings", Open(Panel::Options)),
                ("Quit Game", Open(Panel::Quit)),
            ]),
            Panel::Menu => {
                rows.extend([
                    ("Resume", Close),
                    ("Save / Load", Open(Panel::Saves)),
                    ("Settings", Open(Panel::Options)),
                ]);
                if self.lab.available() {
                    rows.push(("World Lighting", Light(lighting::Edit::Open)));
                }
                let leave = if self.phase == Phase::Explore {
                    Title
                } else {
                    Open(Panel::ReturnToTitle)
                };
                rows.extend([("Main Menu", leave), ("Quit Game", Open(Panel::Quit))]);
            }
            Panel::Options => {
                rows.extend([
                    ("Sound", Open(Panel::Audio)),
                    ("Display and Interface", Open(Panel::Display)),
                    ("Controls", Open(Panel::Keys)),
                ]);
                if self.startup {
                    rows.push((
                        if self.settings.double_health {
                            "Health    Double"
                        } else {
                            "Health    Standard"
                        },
                        ToggleHealth,
                    ));
                    rows.push((
                        if self.settings.exploding {
                            "Tens    Exploding"
                        } else {
                            "Tens    Specialties"
                        },
                        ToggleTens,
                    ));
                }
                rows.push((self.shown_level().row(), ToggleLevel));
                rows.push(("Back", Close));
            }
            Panel::ReturnToTitle => rows.extend([("Cancel", Close), ("Main Menu", Title)]),
            Panel::Saves if self.startup => {
                for (i, s) in self.hud.slots.iter().enumerate() {
                    if s.loadable {
                        rows.push(("Load", ReadSlot(i)));
                    }
                }
                if self.hud.playtest.is_some() {
                    rows.push(("Switch saves", BrowsePlaytest));
                }
                rows.push(("Back", Close));
            }
            Panel::Quit => rows.extend([("Cancel", Close), ("Quit Game", Exit)]),
            Panel::Departure if self.leaving_vienna() => {
                rows.extend([("Stay in Vienna", Close), ("Return to Prague", Depart)])
            }
            Panel::Departure => {
                rows.extend([("Stay in Prague", Close), ("Leave for Vienna", Depart)])
            }
            Panel::Confirm => rows.extend([
                ("Cancel", Close),
                (
                    "Start New Game",
                    if self.story.new_story { Story } else { New },
                ),
            ]),
            _ => {}
        }
        rows
    }
    pub(super) fn selected_save(&self) -> Option<Action> {
        self.startup
            .then(|| self.choices().get(self.menu.selection).map(|row| row.1))
            .flatten()
    }
    pub(super) fn menu_hover(&mut self, cursor: Point) {
        if self.menu.cursor.replace(cursor) == Some(cursor) {
            return;
        }
        if matches!(
            self.panel,
            Panel::Start
                | Panel::Options
                | Panel::Menu
                | Panel::Departure
                | Panel::Confirm
                | Panel::ReturnToTitle
                | Panel::Quit
                | Panel::Saves
        ) && let Some(a) = self.hud.hit(cursor)
            && let Some(i) = self.choices().iter().position(|row| row.1 == a)
        {
            self.menu.selection = i;
        }
    }
    pub(super) fn menu_key(&mut self, h: &Handle, k: Dik) -> bool {
        if self.panel == Panel::Audio {
            return self.audio_key(h, k);
        }
        let rows = self.choices();
        let n = rows.len();
        if n == 0 {
            return false;
        }
        let idx = self.menu.selection.min(n - 1);
        match k {
            Dik::HOME => self.menu.selection = 0,
            Dik::END => self.menu.selection = n - 1,
            Dik::UP => self.menu.selection = (idx + n - 1) % n,
            Dik::DOWN | Dik::TAB => self.menu.selection = (idx + 1) % n,
            Dik::RETURN | Dik::NUMPADENTER | Dik::SPACE => self.act(h, rows[idx].1),
            Dik::ESCAPE if self.panel == Panel::Start => self.act(h, Action::Open(Panel::Quit)),
            Dik::ESCAPE => self.act(h, Action::Close),
            _ => {
                let allowed = match self.panel {
                    Panel::Start => matches!(
                        self.bound_key(k),
                        Some(Action::Open(Panel::Keys) | Action::Load)
                    ),
                    Panel::Menu => matches!(
                        self.bound_key(k),
                        Some(
                            Action::Open(Panel::Keys)
                                | Action::Load
                                | Action::Light(_)
                                | Action::Save
                        )
                    ),
                    _ => false,
                };
                return !allowed;
            }
        }
        true
    }
    pub(super) fn draw_menu(&self, c: &mut Canvas) {
        let start = self.panel == Panel::Start;
        let rules = self.panel == Panel::Options && self.startup;
        // The new title draws its own rows over the picture and the logo.
        let own = ui::windows::parts::menus::titled(self);
        let rows = if own { Vec::new() } else { self.choices() };
        let x = if start { 302 } else { 640 };
        let n = rows.len() as i32;
        let step = if start { 62 } else { 52 };
        let y = if start {
            if render::DLSS_SDK {
                c.center(x, 625, "NVIDIA RTX (TM)", IVORY, BODY);
                c.center(x, 649, "Uses the NVIDIA DLSS SDK", IVORY, BODY);
            }
            // A new window over the title would cut its words in two.
            if own && self.ui.windows.front().is_some() {
                return;
            }
            c.center(x, 134, "D A R K    A G E S", GOLD, CAPS);
            c.heading(x + 2, 199, "Redemption Gate", 462, 0xff100914);
            c.heading(x, 197, "Redemption Gate", 462, PALE);
            flourish(c, x, 222, 172);
            c.center(
                x,
                259,
                if self.menu.story {
                    "Prague to New York"
                } else {
                    "The Silver Mines"
                },
                GOLD,
                TITLE,
            );
            310
        } else {
            let (title, extra) = match self.panel {
                Panel::Menu => ("Paused", 0),
                Panel::Options => ("Settings", if rules { 42 + HINT } else { HINT }),
                Panel::Departure if self.leaving_vienna() => ("Leave Vienna?", 94),
                Panel::Departure => ("Leave Prague?", 94),
                Panel::Confirm => ("New Game", 70),
                Panel::ReturnToTitle => ("Main Menu?", if self.menu.warned { 70 } else { 48 }),
                _ if self.startup => ("Quit Game?", 0),
                _ => ("Quit Game?", if self.menu.warned { 70 } else { 48 }),
            };
            let height = 141 + n * step + extra;
            let top = 360 - height / 2;
            frame(c, [378, top, 524, height]);
            c.heading(x, top + 59, title, c.width(TITLE, title) * 2, PALE);
            flourish(c, x, top + 81, 177);
            if self.panel == Panel::Departure {
                c.center(x, top + 116, self.departure_warning(), IVORY, BODY);
                c.center(
                    x,
                    top + 141,
                    if self.leaving_vienna() {
                        "Vienna’s shops and streets will close."
                    } else {
                        "All four travel together. Prague shops close."
                    },
                    DIM,
                    BODY,
                );
                c.center(
                    x,
                    top + 166,
                    if self.leaving_vienna() {
                        "Your Vienna save keeps this moment."
                    } else {
                        "A Departure save keeps this moment."
                    },
                    MINT,
                    BODY,
                );
            } else if self.panel == Panel::Confirm {
                let lines = if self.unreadable {
                    [
                        "Your autosave could not be read.",
                        "Starting over will replace it.",
                    ]
                } else {
                    [
                        "Your current autosave moves to Previous.",
                        "Quick and manual saves stay in place.",
                    ]
                };
                c.center(x, top + 119, lines[0], IVORY, BODY);
                c.center(x, top + 144, lines[1], DIM, BODY);
            } else if matches!(self.panel, Panel::ReturnToTitle | Panel::Quit) && self.menu.warned {
                c.center(
                    x,
                    top + 119,
                    "Your autosave could not be written.",
                    IVORY,
                    BODY,
                );
                c.center(
                    x,
                    top + 144,
                    "Leaving now loses your latest progress.",
                    DIM,
                    BODY,
                );
            } else if matches!(self.panel, Panel::ReturnToTitle | Panel::Quit) && !self.startup {
                c.center(
                    x,
                    top + 124,
                    if self.phase == Phase::Explore {
                        "Save your progress and exit?"
                    } else {
                        "Leave combat? Unsaved turns will be lost."
                    },
                    IVORY,
                    BODY,
                );
            }
            top + 109
                + if self.panel == Panel::Options {
                    0
                } else {
                    extra
                }
        };
        let hint = rows.iter().position(|r| r.1 == Action::ToggleLevel);
        let bounds = |i: usize| {
            let y = y + i as i32 * step + if rules && i >= 3 { 42 } else { 0 };
            let y = y + if hint.is_some_and(|h| i > h) { HINT } else { 0 };
            [x - 185, y, 370, step - 7]
        };
        if rules {
            let top = y + 3 * step;
            c.center(x, top + 24, "New games only", GOLD, CAPS);
        }
        if let Some(i) = hint {
            let r = bounds(i);
            c.center(x, r[1] + r[3] + 18, self.shown_level().hint(), DIM, SMALL);
        }
        let selected = self.menu.selection;
        for (i, (label, a)) in rows.into_iter().enumerate() {
            let r = bounds(i);
            c.zone(r, a);
            let y = r[1] + r[3] / 2;
            let active = i == selected;
            if active {
                // Fades to both sides, first slowly and then fast.
                let ink = |j: i32| {
                    let alpha = 212 - (j.unsigned_abs() * 212 / 185).pow(2) / 212;
                    alpha << 24 | 0x791329
                };
                for j in (0..184).step_by(23) {
                    c.fall([x + j, r[1], 23, r[3]], ink(j), ink(j + 23));
                    c.fall([x - j - 23, r[1], 23, r[3]], ink(j + 23), ink(j));
                }
                for v in [r[1], r[1] + r[3] - 1] {
                    c.line((x - 166, v), (x + 166, v), BRONZE);
                }
                for a in [x - 167, x + 167] {
                    c.diamond(a, y, 5, GOLD);
                    c.diamond(a, y, 2, WINE);
                }
            } else if i > 0
                && selected != i - 1
                && !(rules && i == 3)
                && hint.is_none_or(|h| i != h + 1)
            {
                c.line((x - 111, r[1] - 4), (x + 111, r[1] - 4), 0xff583438);
            }
            c.center(x + 1, y + 8, label, 0xff0a0507, TITLE);
            c.center(
                x,
                y + 7,
                label,
                if active { PALE } else { 0xffe6d4c6 },
                TITLE,
            );
        }
        if self.panel == Panel::Confirm && !self.hud.slot_message.is_empty() {
            c.center(x, 552, &c.fit(&self.hud.slot_message, BODY, 490), RED, BODY);
        }
    }
}
