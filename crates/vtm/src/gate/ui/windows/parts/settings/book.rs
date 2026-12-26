//! The page Controls: two keys for every command, what the mouse does, and the
//! sets of keys.
use super::*;
use crate::gate::{
    keys::{Gap, Gesture, Line as KeyLine},
    ui::{
        look::{
            Button as Knob, Ink, Paint, Size, hue::*, plain, sign::Sign, strong, stud::Stud, title,
        },
        spot::Traits,
    },
};

/// The groups of the list, in the order of the pages at the left.
const GROUPS: [&str; 7] = [
    "Windows",
    "Party",
    "World and fight",
    "Mouse",
    "Camera",
    "Hotbar",
    "Saving and screen",
];
/// The groups of the two columns.
const COLUMNS: [&[usize]; 2] = [&[0, 1, 4, 6], &[2, 3, 5]];
const MOUSE: usize = 3;
/// Width of a key and of the room between two columns.
const CAP: f32 = 95.;
const BETWEEN: f32 = 45.;
/// Below this width the groups stand in one column.
const TWO: f32 = 790.;
const ROW: f32 = 30.;
const HEAD: f32 = 38.;

fn group_of(line: &KeyLine) -> usize {
    use Bind::*;
    let b = line.bind;
    if matches!(
        b,
        QuickSave | QuickLoad | Retry | HideUi | Fullscreen | Borderless | LightLab | Bigger
    ) || b == Smaller
    {
        6
    } else if b == Help {
        0
    } else if matches!(b, Party | Person1 | Person2 | Person3 | Person4 | Focus) {
        1
    } else if matches!(
        b,
        Belt1 | Belt2 | Belt3 | AddRow | LessRow | Lock | CycleBar
    ) {
        5
    } else {
        match line.section {
            "Panels" => 0,
            "Camera" => 4,
            "Hotbar" => 5,
            _ => 2,
        }
    }
}

enum Part {
    Head(usize),
    Key(Box<KeyLine>),
    Gesture(Gesture),
    /// Another command has the key that was pressed.
    Clash(Clash, Bind, usize),
    Refused(usize),
}

/// The list as it is measured, before it is drawn.
pub(super) struct Lay {
    /// What stands in each column, from where to where.
    columns: Vec<Vec<(f32, f32, Part)>>,
    gaps: Vec<Gap>,
    /// Commands in each group, without the search.
    pub counts: [(&'static str, usize); 7],
    /// Where each group begins.
    tops: [Option<f32>; 7],
    wide: f32,
    full: f32,
    query: String,
}
impl Lay {
    /// Where the question about a key stands and how high it is.
    fn question(&self) -> Option<(f32, f32)> {
        let mut parts = self.columns.iter().flatten();
        let found = parts.find(|p| matches!(p.2, Part::Clash(..) | Part::Refused(_)));
        found.map(|p| (p.0, p.1))
    }
    /// The group at the upper edge of what is seen.
    pub fn current(&self, p: &Paint) -> usize {
        let state = &p.ui.screen.windows.settings;
        if let Some(jump) = state.jump {
            return usize::from(jump);
        }
        let to = p.ui.scrolls.get(TRACK).to;
        // Two groups stand side by side: the one jumped to stays marked.
        if let Some((group, at)) = state.jumped
            && at == to
        {
            return usize::from(group);
        }
        // Of two that begin together the first counts.
        let seen = self.tops.iter().enumerate().rev();
        seen.filter_map(|(n, top)| Some((n, (*top)?)))
            .filter(|(_, top)| *top <= to - state.head + ROW)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(n, _)| n)
    }
}

fn effect_ink() -> Ink {
    plain(15., IVORY)
}
fn gesture_wide(p: &Paint, g: &Gesture) -> f32 {
    p.wide(g.1, strong(15., IVORY)).min(190.) + 26.
}

pub(super) fn lay(g: &Gate, p: &Paint, w: f32, query: &str) -> Lay {
    let state = &p.ui.screen.windows.settings;
    let mut counts = GROUPS.map(|name| (name, 0));
    for line in g.keys.book("") {
        counts[group_of(&line)].1 += 1;
    }
    counts[MOUSE].1 = g.keys.mouse_book("").len();
    let mut groups: [Vec<Part>; 7] = Default::default();
    for line in g.keys.book(query) {
        let (bind, group) = (line.bind, group_of(&line));
        groups[group].push(Part::Key(Box::new(line)));
        if let Some((clash, of, col)) = state.clash
            && of == bind
        {
            groups[group].push(Part::Clash(clash, of, col));
        }
        if let Some((of, col)) = state.refused
            && of == bind
        {
            groups[group].push(Part::Refused(col));
        }
    }
    groups[MOUSE] = (g.keys.mouse_book(query).into_iter())
        .map(Part::Gesture)
        .collect();
    let two = w >= TWO;
    let wide = if two { (w - BETWEEN) / 2. } else { w };
    let orders: Vec<Vec<usize>> = if two {
        COLUMNS.iter().map(|c| c.to_vec()).collect()
    } else {
        vec![(0..7).collect()]
    };
    let gaps: Vec<_> = if query.is_empty() {
        g.keys.gaps().into_iter().take(4).collect()
    } else {
        vec![]
    };
    let start = gaps.len() as f32 * 46.;
    let mut tops = [None; 7];
    let mut full = start;
    let mut columns = vec![];
    for order in orders {
        let mut at = start;
        let mut column = vec![];
        for group in order {
            let parts = std::mem::take(&mut groups[group]);
            if parts.is_empty() {
                continue;
            }
            if at > start {
                at += 10.;
            }
            tops[group] = Some(at);
            column.push((at, HEAD, Part::Head(group)));
            at += HEAD;
            for part in parts {
                let high = match &part {
                    Part::Head(_) => HEAD,
                    Part::Key(_) => ROW,
                    Part::Gesture(gesture) => {
                        let room = wide - gesture_wide(p, gesture) - 14.;
                        let text = p.tall(&gesture.2, room, effect_ink());
                        ROW.max(text.min(3. * p.lead(effect_ink())) + 9.)
                    }
                    Part::Clash(clash, ..) => {
                        let text = clash.text(&g.keys);
                        let lines = p.tall(&text, wide - 30., strong(16., IVORY));
                        lines.min(2. * p.lead(strong(16., IVORY))) + 62.
                    }
                    Part::Refused(_) => 46.,
                };
                column.push((at, high, part));
                at += high;
            }
        }
        full = full.max(at);
        columns.push(column);
    }
    if columns.iter().all(Vec::is_empty) {
        full = start + 130.;
    }
    Lay {
        columns,
        gaps,
        counts,
        tops,
        wide,
        full: full + 6.,
        query: query.to_owned(),
    }
}

/// The search, the sets of keys and under them the list.
pub(super) fn show(g: &Gate, p: &mut Paint, lay: Lay, [x, y, w, h]: [f32; 4]) {
    let set = g.keys.set();
    let knobs: Vec<_> = Set::ALL.iter().enumerate().rev().collect();
    let long: f32 = knobs
        .iter()
        .map(|(_, s)| p.wide(s.label(), strong(16., IVORY)) + 30.)
        .sum();
    // The sets stand beside the search where both have room.
    let beside = w - long > 250.;
    let head = if beside { 46. } else { 88. };
    // In a low window the two scroll away with the list, which would have
    // next to no room below them.
    let inside = if h - head < 5. * ROW { head } else { 0. };
    p.ui.screen.windows.settings.head = inside;
    let search_and_sets = |p: &mut Paint, y: f32| {
        let set_y = if beside { y } else { y + 42. };
        let mut right = x + w;
        for &(k, s) in &knobs {
            let wide = (p.wide(s.label(), strong(16., IVORY)) + 26.).ceil();
            right -= wide;
            let id = Id::Button(Button::Other(id::SET + k as u16));
            p.choice([right, set_y, wide, 36.], id, s.label(), *s == set, None);
            right -= 4.;
        }
        let search = if beside { right - x - 8. } else { w };
        p.search(
            [x, y, search, 36.],
            WIN,
            "Search an action or press its key",
        );
    };

    let (list_y, h) = (y + head - inside, h - head + inside);
    if inside == 0. {
        search_and_sets(p, y);
    }
    let full = lay.full + inside;
    if std::mem::take(&mut p.ui.screen.windows.settings.follow) {
        p.ui.screen.windows.settings.cursor = None;
    }
    if let Some(jump) = p.ui.screen.windows.settings.jump.take()
        && let Some(top) = lay.tops[usize::from(jump)]
    {
        p.ui.scrolls.measure(TRACK, h, full);
        p.ui.scrolls.set(TRACK, top + inside, p.now);
        let to = p.ui.scrolls.get(TRACK).to;
        p.ui.screen.windows.settings.jumped = Some((jump, to));
    }
    // The row of the key and under it the question. Where both have no room
    // the question alone: it names the key.
    if std::mem::take(&mut p.ui.screen.windows.settings.reveal)
        && let Some((at, high)) = lay.question()
    {
        let at = at + inside;
        let (top, need) = match ROW + high <= h {
            true => (at - ROW, ROW + high),
            false => (at, high),
        };
        p.ui.scrolls.measure(TRACK, h, full);
        p.ui.scrolls.show(TRACK, top, need, p.now);
    }
    p.scroll(TRACK, [x, list_y, w + 18., h], full, |p, inner, seen| {
        if inside > 0. {
            search_and_sets(p, inner[1]);
        }
        list(g, p, &lay, [x, inner[1] + inside, w], seen);
    });
}

fn list(g: &Gate, p: &mut Paint, lay: &Lay, [x, y, w]: [f32; 3], [from, to]: [f32; 2]) {
    let mut top = y;
    for (n, gap) in lay.gaps.iter().enumerate() {
        let r = [x, top + 2., w, 40.];
        p.fill(r, 0x30f0a040);
        p.border(r, AMBER);
        p.c.sign(Sign::Warn, [x + 10., top + 12., 20., 20.], AMBER);
        let text = format!("Give it {}", gap.offer);
        let id = Id::Button(Button::Other(id::GAP + n as u16));
        let left = p.button_left_of(
            [x + w - 5., top + 7.],
            Knob::new(id, &text).size(Size::Small),
        );
        let words = format!("{} has no key now.", gap.name);
        let room = [x + 40., top + 2., left - x - 50., 40.];
        p.say(room, &words, strong(16., IVORY));
        top += 46.;
    }
    if lay.columns.iter().all(Vec::is_empty) {
        nothing(g, p, lay, [x, top, w]);
        return;
    }
    for (column, parts) in lay.columns.iter().enumerate() {
        let x = x + column as f32 * (lay.wide + BETWEEN);
        for (at, high, part) in parts {
            let at = y + at;
            if at + high < from || at > to {
                continue;
            }
            let r = [x, at, lay.wide, *high];
            match part {
                Part::Head(group) => {
                    let ink = title(23., IVORY);
                    let end = p.say([x + 3., at + 3., r[2], 30.], GROUPS[*group], ink);
                    if end + 14. < x + r[2] {
                        p.rule(end + 14., at + 19., x + r[2] - end - 14.);
                    }
                }
                Part::Key(line) => key_row(g, p, line, r),
                Part::Gesture(gesture) => gesture_row(p, gesture, r),
                Part::Clash(clash, bind, col) => conflict(g, p, *clash, (*bind, *col), r),
                Part::Refused(_) => refused(p, r),
            }
        }
    }
}

fn nothing(g: &Gate, p: &mut Paint, lay: &Lay, [x, y, w]: [f32; 3]) {
    p.nothing([x, y, w, 80.], "Nothing matches that.");
    let found = g.find_settings(&lay.query).len();
    if found > 0 {
        let settings = if found == 1 {
            "setting has"
        } else {
            "settings have"
        };
        let text = format!("{found} {settings} these words.");
        let id = Id::Button(Button::Other(id::ACROSS));
        let knob = Knob::new(id, "Show them").size(Size::Small);
        let long = p.wide(&text, plain(15., LABEL));
        let wide = long + 14. + p.button_wide(&knob);
        let from = x + (w - wide) / 2.;
        p.say([from, y + 80., long + 1., 30.], &text, plain(15., LABEL));
        p.button([from + long + 14., y + 80.], knob);
    }
}

/// The plate of a key that can be pressed. An empty one is only outlined.
fn cap(p: &mut Paint, r: [f32; 4], id: Id, text: &str, mark: Cap) {
    p.put(r, id, Traits::MENU | Traits::TIP);
    let hot = p.feel(id).hot > 0. || (p.over(r) && !p.ui.windows.covered(WIN));
    let line = if hot { IVORY } else { 0xff77758a };
    if text.is_empty() && mark == Cap::Plain {
        let dash = if hot { IVORY } else { 0xff57546a };
        dashed(p, r, dash);
        return;
    }
    let ground = match mark {
        Cap::Taken => [(0., 0xff6e1a2c), (1., 0xff45101c)],
        _ => [(0., 0xff34313f), (1., 0xff191721)],
    };
    p.fall(r, &ground);
    p.border(
        r,
        match mark {
            Cap::Plain => line,
            Cap::Listening => 0xffd12a49,
            Cap::Taken => RED,
        },
    );
    p.fill([r[0] + 2., r[1] + r[3] - 2., r[2] - 4., 1.], line);
    if mark == Cap::Listening {
        p.border([r[0] + 2., r[1] + 2., r[2] - 4., r[3] - 4.], 0xffd12a49);
    }
    let ink = strong(15., IVORY).center();
    p.say([r[0] + 3., r[1], r[2] - 6., r[3] - 1.], text, ink);
    if mark == Cap::Taken {
        // Said by a sign as well, not by the colour alone.
        let (x, y) = (r[0] + r[2], r[1] + 1.);
        p.c.stud(Stud::Action, [x - 10., y - 10., 20., 20.]);
        p.say([x - 6., y - 9., 12., 18.], "!", strong(14., IVORY).center());
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Cap {
    Plain,
    Listening,
    Taken,
}
fn dashed(p: &mut Paint, [x, y, w, h]: [f32; 4], color: u32) {
    let one = p.one();
    let mut at = 0.;
    while at < w {
        let long = 4_f32.min(w - at);
        p.fill([x + at, y, long, one], color);
        p.fill([x + at, y + h - one, long, one], color);
        at += 7.;
    }
    let mut at = 0.;
    while at < h {
        let long = 4_f32.min(h - at);
        p.fill([x, y + at, one, long], color);
        p.fill([x + w - one, y + at, one, long], color);
        at += 7.;
    }
}

fn key_row(g: &Gate, p: &mut Paint, line: &KeyLine, [x, y, w, h]: [f32; 4]) {
    let b = line.bind as u32;
    let r = [x - 4., y, w + 8., h];
    p.put(r, Id::Row(List::Keys, 2 * MARK + b), Traits::MENU);
    if p.over(r) && !p.ui.windows.covered(WIN) {
        p.run(r, &[(0., 0x906a243a), (1., 0x503b1422)]);
    }
    p.fill([x, y + h - 1., w, 1.], 0x5057546a);
    let room = w - 2. * CAP - 7. - if line.changed { 32. } else { 4. };
    p.say([x + 2., y, room, h], &line.name, plain(16., IVORY));
    if line.changed {
        let id = Id::Row(List::Keys, MARK + b);
        let at = [x + w - 2. * CAP - 35., y + 3., 24., 24.];
        p.square(at, id, Sign::Undo, false, None);
    }
    let state = &p.ui.screen.windows.settings;
    let pending = state.clash.filter(|c| c.1 == line.bind);
    let wanted = state.clash.map(|c| (c.0.owner, c.0.key_name()));
    for col in 0..2 {
        let at = x + w - CAP - (1 - col) as f32 * (CAP + 7.);
        let r = [at, y + 2., CAP, h - 5.];
        let id = Id::Row(List::Keys, 2 * b + col as u32);
        let key = &line.keys[col];
        if g.keys.listen == Some((line.bind, col)) {
            cap(p, r, id, "Press…", Cap::Listening);
        } else if let Some((clash, ..)) = pending.filter(|c| c.2 == col) {
            cap(p, r, id, &clash.key_name(), Cap::Taken);
        } else {
            let taken = !key.is_empty()
                && wanted
                    .as_ref()
                    .is_some_and(|(owner, k)| *owner == line.bind && k == key);
            let mark = if taken { Cap::Taken } else { Cap::Plain };
            cap(p, r, id, key, mark);
        }
    }
}

/// A gesture of the mouse: what it does, and at the right how it is made.
fn gesture_row(p: &mut Paint, gesture: &Gesture, [x, y, w, h]: [f32; 4]) {
    p.fill([x, y + h - 1., w, 1.], 0x5057546a);
    let right = gesture_wide(p, gesture);
    let room = w - right - 14.;
    let ink = effect_ink();
    let lines = (p.tall(&gesture.2, room, ink) / p.lead(ink)).round();
    let lines = (lines as usize).clamp(1, 3);
    let top = y + (h - lines as f32 * p.lead(ink)) / 2.;
    p.lines([x + 2., top, room], &gesture.2, lines, ink);
    let sign = if gesture.1.contains("ight-click") {
        Sign::MouseRight
    } else if gesture.1.contains("heel") || gesture.1.contains("middle") {
        Sign::MouseWheel
    } else {
        Sign::MouseLeft
    };
    let r = [x + w - right, y, right - 24., h];
    p.say(r, gesture.1, strong(15., IVORY).right());
    p.c.sign(sign, [x + w - 18., y + h / 2. - 8., 16., 16.], SILVER);
}

/// Under the row: who has the key, and the ways out.
fn conflict(
    g: &Gate,
    p: &mut Paint,
    clash: Clash,
    (bind, col): (Bind, usize),
    [x, y, w, h]: [f32; 4],
) {
    let r = [x, y + 6., w, h - 12.];
    p.fill(r, 0xf0381018);
    p.border(r, 0xffd8606c);
    // A notch that points at the key in question.
    let tip = x + w - 1.5 * CAP - 7. + col as f32 * (CAP + 7.);
    let (top, unit) = (p.c.at(tip, r[1] - 6.), p.c.unit());
    for side in [-7., 7.] {
        let foot = p.c.at(tip + side, r[1]);
        p.c.frame().line(foot, top, 1.5 * unit, 1., 0xffd8606c);
    }
    let ink = strong(16., IVORY);
    let text = clash.text(&g.keys);
    let high = p.lines([x + 14., r[1] + 8., w - 28.], &text, 2, ink);
    let book = g.keys.book("");
    let old = book
        .iter()
        .find(|l| l.bind == bind)
        .map(|l| l.keys[col].clone())
        .unwrap_or_default();
    let owner = g.keys.description(clash.owner);
    let swap = format!("Swap: {owner} gets {old}");
    let keep = match old.is_empty() {
        true => "Cancel".to_owned(),
        false => format!("Keep {old}"),
    };
    let button = |n: u16| Id::Button(Button::Other(n));
    let mut knobs = vec![];
    if !old.is_empty() {
        knobs.push(Knob::new(button(id::SWAP), &swap).main());
    }
    knobs.push(Knob::new(button(id::TAKE), "Take it"));
    knobs.push(Knob::new(button(id::STOP), &keep));
    let top = r[1] + 14. + high;
    let mut at = x + 14.;
    // A long name of a command leaves the three less room each.
    let wanted: f32 = knobs.iter().map(|k| p.button_wide(k) + 6.).sum();
    let share = ((w - 28.) / wanted).min(1.);
    for knob in knobs.into_iter().map(|k| k.size(Size::Small)) {
        let wide = (p.button_wide(&knob) * share).floor();
        p.button_in([at, top, wide, 30.], knob);
        at += wide + 6. * share;
    }
}
fn refused(p: &mut Paint, [x, y, w, h]: [f32; 4]) {
    let r = [x, y + 4., w, h - 8.];
    p.fill(r, 0xf0381018);
    p.border(r, 0xffd8606c);
    let knob = Knob::new(Id::Button(Button::Other(id::STOP)), "Close").size(Size::Small);
    let left = p.button_left_of([x + w - 5., r[1] + 4.], knob);
    let room = [x + 14., r[1], left - x - 20., r[3]];
    p.say(room, "Windows needs that key.", strong(16., IVORY));
}
