//! The rows of a settings page, and what a search finds. A row is a name, one
//! sentence, the mark of a changed value and one control.
use super::*;
use crate::gate::ui::{
    look::{
        Button as Knob, Ink, Paint, Size, hue::*, plain, sign::Sign, strong, stud::Stud, title,
    },
    settings::{Kind as What, Rescue},
};

/// Width of the controls at the right end of a row.
const CONTROL: f32 = 300.;
/// Below this width the sentence goes under the name.
const WIDE: f32 = 760.;
/// The least height of a row.
const ROW: f32 = 39.;
const HEAD: f32 = 38.;

/// The place of a control of a setting, by its place in the table.
pub(super) fn control_id(at: usize, choice: usize) -> Id {
    Id::Button(Button::Other(id::CONTROL + (at * 6 + choice) as u16))
}
fn words() -> Ink {
    plain(15., LABEL)
}

enum Block<'t> {
    Rescue(usize, &'t Rescue),
    State,
    Head(&'static str),
    /// A row and its place in the table.
    Row(usize, &'t Setting),
    Chips,
    /// How many commands of the Controls page have the words of the search.
    Across(usize),
    Nothing,
}

struct Rows<'t> {
    g: &'t Gate,
    table: &'t [Setting],
    query: String,
    /// Left edge and width of the rows.
    x: f32,
    w: f32,
}

impl Rows<'_> {
    /// The sentence under or beside the name.
    fn sentence(&self, s: &Setting) -> &'static str {
        if let Some(why) = why(self.g, s.id, s.value) {
            return why;
        }
        if s.id == "window" && self.g.setting("screen") != Some(0) {
            return "Used when the screen mode is Windowed.";
        }
        match s.kind {
            What::Choice(list) if !only_at_title(s.id) => {
                let hint = list.get(s.value as usize).map_or("", |c| c.1);
                if hint.is_empty() { s.hint } else { hint }
            }
            _ => s.hint,
        }
    }
    /// The settings of the Picture page have room for their choices.
    fn big(&self, s: &Setting) -> bool {
        matches!(s.kind, What::Choice(_)) && page_of_id(s.id) == 0
    }
    /// Left edge and width of the sentence, and the lines it takes.
    fn text_box(&self, p: &Paint, s: &Setting) -> (f32, f32, usize) {
        let (x, w) = if self.big(s) {
            let left = if self.w >= WIDE { 256. } else { 4. };
            let room = if s.id == "screen" { 180. } else { 0. };
            (self.x + left, self.w - left - room)
        } else if self.w >= WIDE {
            let room = if self.runs_on(p, s) { 370. } else { 570. };
            (self.x + 220., self.w - room)
        } else {
            (self.x + 4., self.w - CONTROL - 44.)
        };
        let lines = (p.tall(self.sentence(s), w, words()) / p.lead(words())).round();
        (x, w, (lines as usize).clamp(1, 3))
    }
    /// A switch with a long sentence: the sentence runs on to the switch and
    /// the mark stands close to it.
    fn runs_on(&self, p: &Paint, s: &Setting) -> bool {
        matches!(s.kind, What::Switch)
            && self.w >= WIDE
            && p.wide(self.sentence(s), words()) > self.w - 570.
    }
    fn state_high(&self) -> f32 {
        let note = !self.g.display.message.is_empty();
        if note { 62. } else { 40. }
    }
    fn high(&self, p: &Paint, block: &Block) -> f32 {
        match block {
            // As high as the sentence needs beside its button.
            Block::Rescue(n, rescue) => {
                let knob = p.button_wide(&warned(*n, rescue));
                let room = self.w - knob - 55.;
                (p.tall(&rescue.text, room, warning())
                    .min(2. * p.lead(warning()))
                    + 8.)
                    .max(40.)
                    + 6.
            }
            Block::State => self.state_high(),
            Block::Head(_) => HEAD,
            Block::Row(_, s) => {
                let text = self.text_box(p, s).2 as f32 * p.lead(words());
                if self.big(s) {
                    let top = if self.w >= WIDE { 39. } else { 62. };
                    top + text + 8.
                } else if self.w >= WIDE {
                    ROW.max(text + 14.)
                } else {
                    (26. + text + 10.).max(52.)
                }
            }
            Block::Chips if self.w < WIDE => 52.,
            Block::Chips => ROW,
            Block::Across(_) => 44.,
            Block::Nothing => 120.,
        }
    }
}

/// The rows of the page, or with words in the search field those of all pages.
pub(super) fn show(g: &Gate, p: &mut Paint, table: &[Setting], page: u8, area: [f32; 4]) {
    let query = p.ui.search(WIN).text();
    let [x, y, w, h] = area;
    let sheet = Rows {
        g,
        table,
        query,
        x,
        w,
    };
    // What the graphics card draws stands at the lower edge of the Picture
    // page, or in a low window as the last of its rows.
    let state = sheet.query.is_empty() && page == 0;
    let pinned = state && h >= 360.;
    let h = if pinned { h - sheet.state_high() } else { h };
    if pinned {
        sheet.state(p, y + h);
    }
    let rescues = g.rescues(LEAST);
    let mut blocks = vec![];
    let place = |id: &str| table.iter().position(|s| s.id == id);
    if sheet.query.is_empty() {
        blocks.extend(rescues.iter().enumerate().map(|(n, r)| Block::Rescue(n, r)));
        for (name, ids) in LAYOUT[usize::from(page)] {
            blocks.push(Block::Head(name));
            for &id in *ids {
                if id == CHIPS {
                    blocks.push(Block::Chips);
                } else if let Some(n) = place(id) {
                    blocks.push(Block::Row(n, &table[n]));
                }
            }
        }
        if state && !pinned {
            blocks.push(Block::State);
        }
    } else {
        let mut last = None;
        for id in order(g, page, &sheet.query) {
            let on = page_of_id(id);
            if last != Some(on) {
                blocks.push(Block::Head(Sheet::ALL[usize::from(on)].name()));
                last = Some(on);
            }
            if let Some(n) = place(id) {
                blocks.push(Block::Row(n, &table[n]));
            }
        }
        let keys = g.keys.book(&sheet.query).len();
        if keys > 0 {
            blocks.push(Block::Across(keys));
        }
        if blocks.is_empty() {
            blocks.push(Block::Nothing);
        }
    }
    let highs: Vec<f32> = blocks.iter().map(|b| sheet.high(p, b)).collect();
    let full = highs.iter().sum::<f32>() + 4.;
    let cursor = p.ui.screen.windows.settings.cursor;
    if std::mem::take(&mut p.ui.screen.windows.settings.follow) {
        let mut top = 0.;
        for (block, high) in blocks.iter().zip(&highs) {
            let holds = match block {
                Block::Row(_, s) => cursor == Some(s.id),
                Block::Chips => cursor.is_some_and(|c| PARTS.contains(&c)),
                _ => false,
            };
            if holds {
                p.ui.scrolls.measure(TRACK, h, full);
                p.ui.scrolls.show(TRACK, top, *high, p.now);
            }
            top += high;
        }
    }
    p.scroll(TRACK, [x, y, w + 18., h], full, |p, inner, [from, to]| {
        let mut at = inner[1];
        for (block, high) in blocks.iter().zip(&highs) {
            if at + high >= from && at <= to {
                sheet.draw(p, block, at, *high);
            }
            at += high;
        }
    });
}

/// The button that brings the window back into reach.
fn warned(n: usize, rescue: &Rescue) -> Knob<'_> {
    let id = Id::Button(Button::Other(id::RESCUE + n as u16));
    Knob::new(id, rescue.button).size(Size::Small)
}
fn warning() -> Ink {
    strong(16., IVORY)
}

impl Rows<'_> {
    fn draw(&self, p: &mut Paint, block: &Block, y: f32, h: f32) {
        let (x, w) = (self.x, self.w);
        match *block {
            Block::Rescue(n, rescue) => {
                let r = [x, y + 2., w, h - 6.];
                p.fill(r, 0x30f0a040);
                p.border(r, AMBER);
                let middle = y + 2. + r[3] / 2.;
                p.c.sign(Sign::Warn, [x + 10., middle - 10., 20., 20.], AMBER);
                let left = p.button_left_of([x + w - 5., middle - 15.], warned(n, rescue));
                // In a narrow window the sentence takes a second line.
                let (room, ink) = (left - x - 50., warning());
                let high = p.tall(&rescue.text, room, ink).min(2. * p.lead(ink));
                p.lines([x + 40., middle - high / 2., room], &rescue.text, 2, ink);
            }
            Block::State => self.state(p, y),
            Block::Head(name) => {
                let ink = title(23., IVORY);
                let end = p.say([x + 3., y + 3., w, 30.], name, ink);
                if end + 14. < x + w {
                    p.rule(end + 14., y + 19., x + w - end - 14.);
                }
            }
            Block::Row(n, s) => self.row(p, n, s, y, h),
            Block::Chips => self.chips(p, y, h),
            Block::Across(count) => {
                let knob =
                    Knob::new(Id::Button(Button::Other(id::ACROSS)), "Show them").size(Size::Small);
                let left = p.button_left_of([x + w - 2., y + 8.], knob);
                let commands = if count == 1 { "command" } else { "commands" };
                let have = if count == 1 { "has" } else { "have" };
                let text = format!("{count} {commands} on the Controls page {have} these words.");
                p.say([x + 4., y + 4., left - x - 14., 36.], &text, words());
            }
            Block::Nothing => p.nothing([x, y, w, h], "Nothing matches that."),
        }
    }
    /// What the graphics card draws now.
    fn state(&self, p: &mut Paint, y: f32) {
        let (x, w) = (self.x, self.w);
        let r = [x, y + 2., w, 33.];
        p.fill(r, 0xc0060509);
        p.border(r, 0xff57546a);
        let line = self.g.picture_line();
        let parts: Vec<_> = line.trim_start_matches("Active: ").split(", ").collect();
        let (head, ink) = (strong(16., MINT), plain(15., IVORY));
        // The room of a diamond between two parts.
        const APART: f32 = 32.;
        let long =
            p.wide("Active", head) + parts.iter().map(|s| APART + p.wide(s, ink)).sum::<f32>();
        let from = x + ((w - long) / 2.).max(12.);
        let mut at = p.say([from, r[1], 80., 33.], "Active", head);
        for part in parts {
            let wide = p.wide(part, ink).min(x + w - at - APART - 6.);
            if wide < 20. {
                break;
            }
            p.c.stud(Stud::Garnet, [at + 12., r[1] + 12.5, 8., 8.]);
            at = p.say([at + APART, r[1], wide + 1., 33.], part, ink);
        }
        let message = &self.g.display.message;
        p.say([x + 12., y + 37., w - 24., 22.], message, plain(15., AMBER));
    }
    /// The ground of a row: its spot, the light under the pointer, the cursor
    /// and the mark that puts it back.
    fn ground(&self, p: &mut Paint, row: u32, r: [f32; 4], lit: bool, mark: Option<u32>) {
        let traits = if row == CHIP_ROW {
            Traits::NONE
        } else {
            Traits::MENU
        };
        p.put(r, Id::Row(List::Settings, row), traits);
        if p.over(r) && !p.ui.windows.covered(WIN) {
            p.run(r, &[(0., 0x906a243a), (1., 0x503b1422)]);
        }
        p.fill([r[0], r[1] + r[3] - 1., r[2], 1.], 0x5057546a);
        if lit {
            p.border(r, SILVER);
        }
        if let Some(mark) = mark {
            let at = if self.w >= WIDE {
                self.x + self.w - CONTROL - 40.
            } else {
                self.x + self.w - CONTROL - 36.
            };
            let y = r[1] + (r[3].min(ROW) - 28.) / 2.;
            let id = Id::Row(List::Settings, mark);
            p.square([at, y, 28., 28.], id, Sign::Undo, false, None);
        }
    }
    fn row(&self, p: &mut Paint, n: usize, s: &Setting, y: f32, h: f32) {
        let (x, w) = (self.x, self.w);
        let state = &p.ui.screen.windows.settings;
        let lit = state.by_keys && state.cursor == Some(s.id);
        let mark = changed(self.g, s).then(|| MARK + n as u32);
        let big = self.big(s);
        let (at, room, lines) = self.text_box(p, s);
        let name = strong(16., IVORY);
        // Where the middle of the control is, and where the sentence starts.
        let (middle, text_y) = if big {
            let top = if w >= WIDE { 39. } else { 62. };
            (y + if w >= WIDE { 20. } else { 43. }, y + top)
        } else if w >= WIDE {
            let high = lines as f32 * p.lead(words());
            (y + h / 2., y + (h - high) / 2.)
        } else {
            (y + h / 2., y + 27.)
        };
        // The mark of a big row stands before its choices.
        let ground = [x - 4., y, w + 8., h];
        let close = self.runs_on(p, s);
        self.ground(p, n as u32, ground, lit, mark.filter(|_| !big && !close));
        if let Some(mark) = mark
            && close
        {
            let id = Id::Row(List::Settings, mark);
            let at = [x + w - 142., y + (h.min(ROW) - 28.) / 2., 28., 28.];
            p.square(at, id, Sign::Undo, false, None);
        }
        if big {
            if let Some(mark) = mark {
                let id = Id::Row(List::Settings, mark);
                let at = if w >= WIDE { x + 220. } else { x + w - 28. };
                let top = if w >= WIDE { y + 6. } else { y + 1. };
                p.square([at, top, 28., 28.], id, Sign::Undo, false, None);
            }
            let head = if w >= WIDE { y + 4. } else { y + 1. };
            p.say([x + 4., head, 210., 31.], s.name, name);
        } else if w >= WIDE {
            p.say([x + 4., y, 210., h], s.name, name);
        } else {
            p.say([x + 4., y + 3., w - CONTROL - 44., 22.], s.name, name);
        }
        let sentence = self.sentence(s);
        let tint = if why(self.g, s.id, s.value).is_some() {
            OFF
        } else {
            LABEL
        };
        p.lines([at, text_y, room], sentence, lines, words().color(tint));
        let (wide, high) = self.g.display.pixels;
        if s.id == "screen" && wide > 0 {
            let text = format!("Output {wide} x {high}");
            let r = [x + w - 180., text_y, 176., p.lead(words())];
            p.say(r, &text, strong(15., MINT).right());
        }
        self.control(p, n, s, middle);
    }
    fn control(&self, p: &mut Paint, n: usize, s: &Setting, middle: f32) {
        let (x, w) = (self.x, self.w);
        match s.kind {
            What::Switch => {
                let off = why(self.g, s.id, 1 - s.value);
                let on = s.value == 1;
                let r = [x + w - 48., middle - 13.];
                p.switch(r, control_id(n, 0), on, off);
                let word = if on { "On" } else { "Off" };
                let ink = strong(16., IVORY).right();
                p.say([x + w - 106., middle - 13., 50., 26.], word, ink);
            }
            What::Slider { least, most, .. } => {
                let held = p.ui.screen.windows.settings.drag.as_ref();
                let value = held.filter(|d| d.id == s.id).map_or(s.value, |d| d.value);
                let part = |v: i32| (v - least) as f32 / (most - least).max(1) as f32;
                let r = [x + w - 288., middle - 14., 206., 28.];
                let knob = r[3] * 0.9;
                for v in [least, s.start, most] {
                    let at = r[0] + knob / 2. + (r[2] - knob) * part(v);
                    p.fill([at, middle + 9., 1., 6.], 0xff77758a);
                }
                let off = why(self.g, s.id, value);
                p.slider(r, control_id(n, 0), part(value), off);
                let ink = strong(16., IVORY).right();
                let r = [x + w - 76., middle - 13., 74., 26.];
                p.say(r, &s.kind.text(value), ink);
            }
            What::Choice(list) => {
                let (from, long) = if !self.big(s) {
                    (x + w - CONTROL, CONTROL)
                } else if w >= WIDE {
                    (x + 256., w - 256.)
                } else {
                    (x, w)
                };
                let each = (long - (list.len() as f32 - 1.) * 4.) / list.len() as f32;
                let unused = s.id == "window" && self.g.setting("screen") != Some(0);
                for (v, (name, _)) in list.iter().enumerate() {
                    let r = [from + v as f32 * (each + 4.), middle - 16., each, 32.];
                    let on = v as i32 == s.value;
                    let off = why(self.g, s.id, v as i32);
                    let name = if s.id == "patterns" { "" } else { name };
                    p.choice(r, control_id(n, v), name, on && !unused, off);
                    if on && unused {
                        // Chosen, but not in use now.
                        p.border(r, SILVER);
                        p.fill([r[0] + 8., r[1] + r[3] - 4., r[2] - 16., 2.], 0xffb01e39);
                    }
                    if s.id == "patterns" {
                        sample(p, r, v == 1);
                    }
                }
            }
        }
    }
    /// The parts of the screen as eight buttons.
    fn chips(&self, p: &mut Paint, y: f32, h: f32) {
        const SIGNS: [Sign; 8] = [
            Sign::Group,
            Sign::Order,
            Sign::Look,
            Sign::Map,
            Sign::Goal,
            Sign::Log,
            Sign::Scroll,
            Sign::Bar,
        ];
        let (x, w) = (self.x, self.w);
        let parts = PARTS.map(|id| self.table.iter().position(|s| s.id == id));
        let state = &p.ui.screen.windows.settings;
        let cursor = state.cursor.filter(|_| state.by_keys);
        let lit = cursor.is_some_and(|c| PARTS.contains(&c));
        let any = parts.iter().flatten().any(|&n| self.table[n].changed);
        let ground = [x - 4., y, w + 8., h];
        self.ground(p, CHIP_ROW, ground, lit, any.then_some(MARK + CHIP_ROW));
        let name = strong(16., IVORY);
        let text = "Click a part of the screen to hide it or show it.";
        if w >= WIDE {
            p.say([x + 4., y, 210., h], "Shown parts", name);
            let lines = p.tall(text, w - 570., words());
            p.lines([x + 220., y + (h - lines) / 2., w - 570.], text, 2, words());
        } else {
            p.say(
                [x + 4., y + 3., w - CONTROL - 44., 22.],
                "Shown parts",
                name,
            );
            p.say(
                [x + 4., y + 27., w - CONTROL - 16., 20.],
                "Click to hide.",
                words(),
            );
        }
        for (k, n) in parts.into_iter().enumerate() {
            let Some(n) = n else { continue };
            let s = &self.table[n];
            let on = s.value == 1;
            let r = [
                x + w - CONTROL + k as f32 * 38.,
                y + (h - 32.) / 2.,
                34.,
                32.,
            ];
            p.choice(r, control_id(n, 0), "", on, None);
            let sign = [r[0] + 8., r[1] + 7., 18., 18.];
            p.c.sign(SIGNS[k], sign, if on { IVORY } else { DIM });
            if !on {
                // Hidden is crossed out, not only dark.
                let (a, b) = (p.c.at(r[0] + 7., r[1] + 25.), p.c.at(r[0] + 27., r[1] + 7.));
                let thick = 2. * p.c.unit();
                p.c.frame().line(a, b, thick, 1., SILVER);
            }
            if cursor == Some(s.id) {
                p.border(r, IVORY);
            }
        }
    }
}

/// A ring under a friend and one under a foe, as the figures will wear them.
fn sample(p: &mut Paint, r: [f32; 4], pattern: bool) {
    let unit = p.c.unit();
    let y = r[1] + r[3] / 2.;
    let [friend, foe] = [r[0] + r[2] / 2. - 17., r[0] + r[2] / 2. + 17.];
    let centre = p.c.at(friend, y);
    p.c.frame().ring(centre, 7. * unit, 2. * unit, SEA);
    let centre = p.c.at(foe, y);
    p.c.frame().ring(centre, 7. * unit, 2. * unit, RED);
    if pattern {
        for k in 0..8 {
            let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let at = |far: f32| [centre[0] + cos * far * unit, centre[1] + sin * far * unit];
            let (a, b) = (at(8.), at(12.));
            p.c.frame().line(a, b, 2. * unit, 1., RED);
        }
    }
}
