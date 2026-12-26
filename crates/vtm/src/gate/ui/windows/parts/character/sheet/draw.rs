//! The sheet page: the body on the left, the traits in two columns, what comes
//! out of them and the experience on the right.
use super::{book::*, *};
use crate::gate::{
    figures::{body::HealthBox, growth::Standing},
    ui::{
        look::{
            BAR, Button as Push, Size,
            hue::{AMBER, IVORY, LABEL, RED, RIM},
            plain, strong,
        },
        spot::Track,
    },
};
use vtm_game::rpg::dark_ages::Damage;

const LEFT: f32 = 256.;
const COLUMN: f32 = 244.;
const GAP: f32 = 20.;
/// The least width of the column with what comes out, beside the others.
const OUT: f32 = 236.;
const HEAD: f32 = 26.;
const BUTTON: f32 = 64.;
const NOTE: u32 = 0xffc9c6d5;

/// How far the lines stand apart, from 0 for the closest to 1. The page takes
/// as much as fills its frame, so that no lower half stays empty.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Air(pub f32);
impl Air {
    fn of(self, least: f32, more: f32) -> f32 {
        least + more * self.0
    }
    pub(super) fn row(self) -> f32 {
        self.of(25., 9.)
    }
    /// A line with its name in two rows.
    fn tall(self) -> f32 {
        self.of(40., 4.)
    }
    fn between(self) -> f32 {
        self.of(12., 32.)
    }
    fn value(self) -> f32 {
        self.of(28., 9.)
    }
    fn pair(self) -> f32 {
        self.of(22., 6.)
    }
    /// The plus with the price.
    fn button(self) -> f32 {
        self.of(21., 5.)
    }
    /// The most that fits this height. All heights grow in straight lines, and
    /// the highest stack counts, so the page is never higher than this says.
    fn filling(high: f32, full: impl Fn(Self) -> f32) -> Self {
        let [least, most] = [0., 1.].map(|n| full(Self(n)));
        if most <= least {
            return Self(0.);
        }
        Self(((high - least) / (most - least)).clamp(0., 1.))
    }
}

/// Whether any of a box shows. What the scrolling has moved away takes no touch.
fn shows(seen: [f32; 2], [_, y, _, h]: Rect) -> bool {
    y + h > seen[0] && y < seen[1]
}

fn row_id(key: u32) -> Id {
    Id::Row(List::Traits, key)
}

fn heading(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], text: &str, note: &str) {
    let mut wide = w;
    if !note.is_empty() {
        let ink = plain(15., NOTE).right();
        let long = p.wide(note, ink).min(w * 0.6);
        p.say([x + w - long - 0.5, y, long + 0.5, HEAD - 4.], note, ink);
        wide = w - long - 10.;
    }
    p.heading([x, y, wide, HEAD - 4.], text);
}

/// The size the name of a line can be written in, or none if it needs two rows.
fn name_size(p: &Paint<'_, '_>, e: &Entry) -> Option<f32> {
    let pips = e
        .word
        .as_ref()
        .map_or_else(|| pips::width(e.pips), |w| p.wide(w, strong(16., IVORY)));
    let room = COLUMN - BUTTON - 7. - pips - 8. - 4.;
    [16., 14.]
        .into_iter()
        .find(|&s| p.wide(&e.name, plain(s, LABEL)) <= room)
}

fn row_high(p: &Paint<'_, '_>, e: &Entry, air: Air) -> f32 {
    match name_size(p, e) {
        Some(_) => air.row(),
        None => air.tall(),
    }
}

fn line(
    p: &mut Paint<'_, '_>,
    v: &View,
    air: Air,
    [x, y]: [f32; 2],
    e: &Entry,
    seen: [f32; 2],
) -> f32 {
    let size = name_size(p, e);
    let high = row_high(p, e, air);
    let lesson = v.lesson(e.key);
    let r = [x, y, COLUMN, high - 1.];
    if !shows(seen, r) {
        return high;
    }
    let traits = Traits::TIP | Traits::MENU;
    let marked = lesson.is_some_and(|l| l.standing == Standing::Planned);
    p.row(r, row_id(e.key), traits, marked, None);
    let dots = e
        .word
        .as_ref()
        .map_or_else(|| pips::width(e.pips), |w| p.wide(w, strong(16., IVORY)));
    let end = x + COLUMN - BUTTON - 7.;
    let from = end - dots;
    let name = from - 8. - x - 4.;
    let ink = if e.pips.shown() == 0 && e.word.is_none() {
        0xffb7b4c3
    } else {
        LABEL
    };
    let ink = plain(size.unwrap_or(14.), ink);
    match size {
        Some(_) => {
            p.say([x + 6., y, name, high], &e.name, ink);
        }
        None => {
            let rows = p.tall(&e.name, name, ink).min(2. * p.lead(ink));
            let top = y + (high - rows) / 2.;
            p.lines([x + 6., top, name], &e.name, 2, ink);
        }
    }
    match &e.word {
        Some(word) => {
            p.say([from, y, dots + 0.5, high], word, strong(16., IVORY));
        }
        None => pips::draw(p, [from, y + high / 2.], e.pips),
    }
    if let Some(l) = lesson {
        let tall = air.button();
        price(
            p,
            [
                x + COLUMN - BUTTON - 2.,
                y + (high - tall) / 2.,
                BUTTON,
                tall,
            ],
            l,
        );
    }
    high
}

/// The plus with the price, the minus that takes the mark back, or a grey
/// plus while the points do not reach.
fn price(p: &mut Paint<'_, '_>, r: Rect, l: &crate::gate::figures::growth::Lesson) {
    let id = Id::Button(Button::Other(PRICE + l.slot as u16));
    let (text, off) = match l.standing {
        Standing::Open => (format!("+{}", l.price), None),
        Standing::Planned => (format!("-{}", l.price), None),
        Standing::Closed(why @ "Need more XP.") => (format!("+{}", l.price), Some(why)),
        Standing::Closed(_) => return,
    };
    let planned = l.standing == Standing::Planned;
    let button = Push::new(id, &text).size(Size::Small).on(planned).off(off);
    p.button_in(r, button);
    // A right click on the plus lists the same as one on the line.
    if let Some(s) = p.spots.list.iter_mut().rev().find(|s| s.id == id) {
        s.traits = s.traits | Traits::MENU;
    }
    if planned {
        p.around(r, 0., 2., AMBER);
    }
}

fn group_high(p: &Paint<'_, '_>, group: &Group, air: Air) -> f32 {
    let lines = group.lines.iter().map(|e| row_high(p, e, air));
    HEAD + lines.sum::<f32>() + air.between()
}

fn column_high(p: &Paint<'_, '_>, groups: &[Group], air: Air) -> f32 {
    groups.iter().map(|g| group_high(p, g, air)).sum()
}

fn column(
    p: &mut Paint<'_, '_>,
    v: &View,
    air: Air,
    [x, mut y, _]: [f32; 3],
    groups: &[Group],
    seen: [f32; 2],
) {
    for group in groups {
        heading(p, [x, y, COLUMN], group.title, group.note);
        y += HEAD;
        for e in &group.lines {
            y += line(p, v, air, [x, y], e, seen);
        }
        y += air.between();
    }
}

const PENALTY_HIGH: f32 = 18.;
const WILL_HIGH: f32 = 26.;
const HEALTH_BOX: f32 = 34.;
/// Each way of sleeping off wounds has a row, so its price is read in full.
const HEAL: f32 = 34.;
const DROP: f32 = 21.;

/// How many blood boxes stand in one row, and how far apart. They move closer
/// before one or two of them would stand alone in a second row.
fn blood_row(most: u8, wide: f32) -> (usize, f32) {
    let room = wide + 4.;
    let rows = (f32::from(most.max(1)) * 17. / room).ceil().max(1.);
    let per = (f32::from(most.max(1)) / rows).ceil();
    (per as usize, (room / per).min(DROP))
}

fn health_high(v: &View, air: Air) -> f32 {
    let mut h = HEAD + HEALTH_BOX + 4. + PENALTY_HIGH;
    if !v.heal_note.is_empty() {
        h += 20.;
    }
    h += v.heal.len() as f32 * HEAL;
    h + air.between()
}

fn blood_high(v: &View, air: Air, wide: f32) -> f32 {
    match v.blood.first().map(|f| f.worth) {
        Some(crate::gate::figures::Worth::Left { most, .. }) => {
            let rows = usize::from(most).div_ceil(blood_row(most, wide).0).max(1);
            HEAD + rows as f32 * 24. + air.between()
        }
        _ => 0.,
    }
}

fn left_high(v: &View, air: Air, wide: f32) -> f32 {
    let states = match v.states.len() {
        0 => 0.,
        n => HEAD + n as f32 * air.row() + air.between(),
    };
    let about = HEAD + v.about.len() as f32 * air.pair() + air.between();
    let will = HEAD + WILL_HIGH + air.between();
    health_high(v, air) + blood_high(v, air, wide) + will + about + states
}

/// A box of one level, or of two for the thick-skinned: a cross when whole, a
/// stroke when half.
fn wound_box(p: &mut Paint<'_, '_>, r: Rect, levels: &[HealthBox]) {
    p.fill(r, 0xff1d1a25);
    let hurt = levels.iter().filter(|l| l.filled.is_some()).count();
    let color = match levels
        .iter()
        .filter_map(|l| l.filled)
        .max_by_key(|d| *d as u8)
    {
        Some(Damage::Bashing) => 0xffb7b4c3,
        Some(Damage::Lethal) => RED,
        Some(Damage::Aggravated) => AMBER,
        None => RIM,
    };
    let [x, y, w, h] = r;
    p.border(r, if hurt > 0 { color } else { RIM });
    let strokes = if hurt == 0 {
        0
    } else if hurt == levels.len() {
        2
    } else {
        1
    };
    for turn in 0..strokes {
        let steps = 24;
        for n in 0..=steps {
            let t = n as f32 / steps as f32;
            let across = if turn == 0 { t } else { 1. - t };
            let at = [x + 5. + across * (w - 12.), y + 5. + t * (h - 12.)];
            p.fill([at[0], at[1], 2.5, 2.5], color);
        }
    }
}

fn health(p: &mut Paint<'_, '_>, v: &View, air: Air, [x, y, wide]: [f32; 3], seen: [f32; 2]) {
    let all = [
        x,
        y,
        wide,
        health_high(v, air) - air.between() - v.heal.len() as f32 * HEAL,
    ];
    if !shows(seen, [x, y, wide, health_high(v, air)]) {
        return;
    }
    p.row(all, row_id(HEALTH), Traits::TIP, false, None);
    heading(p, [x, y, wide], "Health", &v.wound);
    let per = if v.halves { 2 } else { 1 };
    let boxes = v.health.len().div_ceil(per).max(1);
    let gap = 5.;
    let cell = ((wide - gap * (boxes as f32 - 1.)) / boxes as f32).min(35.);
    let top = y + HEAD;
    let now = v.health.iter().filter(|b| b.filled.is_some()).count();
    for (n, levels) in v.health.chunks(per).enumerate() {
        let at = x + n as f32 * (cell + gap);
        let r = [at, top, cell, HEALTH_BOX];
        wound_box(p, r, levels);
        let last = levels.last().map_or(0, |l| l.penalty);
        let text = if n + 1 == boxes && levels.iter().any(|l| l.name == "Incapacitated") {
            "Out".to_owned()
        } else if last == 0 {
            "0".to_owned()
        } else {
            format!("-{last}")
        };
        let current = now > 0 && (now - 1) / per == n;
        let ink = if current {
            strong(14., IVORY)
        } else {
            plain(14., NOTE)
        };
        p.say(
            [at, top + HEALTH_BOX + 4., cell, PENALTY_HIGH],
            &text,
            ink.center(),
        );
    }
    let mut at = top + HEALTH_BOX + 4. + PENALTY_HIGH;
    if !v.heal_note.is_empty() {
        p.say([x, at, wide, 20.], &v.heal_note, plain(15., NOTE));
        at += 20.;
    }
    for (k, &(levels, blood)) in v.heal.iter().enumerate() {
        let text = format!("Heal {levels}, {blood} blood");
        let id = Id::Button(Button::Other(RECOVER + u16::from(levels)));
        let r = [x, at + 3. + k as f32 * HEAL, wide, 30.];
        p.button_in(r, Push::new(id, &text).size(Size::Small));
    }
}

fn blood(p: &mut Paint<'_, '_>, v: &View, air: Air, [x, y, wide]: [f32; 3], seen: [f32; 2]) {
    use crate::gate::figures::Worth;
    let [pool, turn, ..] = v.blood.as_slice() else {
        return;
    };
    let (Worth::Left { now, most }, Worth::Count(left)) = (pool.worth, turn.worth) else {
        return;
    };
    let all = [x, y, wide, blood_high(v, air, wide) - air.between()];
    if !shows(seen, all) {
        return;
    }
    p.row(all, row_id(BLOOD), Traits::TIP, false, None);
    let text = format!("{now} of {most}, {left} this turn");
    heading(p, [x, y, wide], "Blood", &text);
    let (per, far) = blood_row(most, wide);
    let side = (far - 4.).floor();
    for n in 0..most {
        let (col, row) = (usize::from(n) % per, usize::from(n) / per);
        let at = [x + col as f32 * far, y + HEAD + 2. + row as f32 * 24.];
        let r = [at[0], at[1], side, side];
        p.fill(r, 0xff1d1a25);
        p.border(r, RIM);
        if n < now {
            p.fall(
                [r[0] + 2., r[1] + 2., side - 4., side - 4.],
                &[(0., 0xffd12a49), (1., 0xff6d0f23)],
            );
            if i32::from(now - n) <= left {
                p.fill([r[0], r[1] + side + 2., side, 2.], IVORY);
            }
        }
    }
}

fn willpower(p: &mut Paint<'_, '_>, v: &View, [x, y, wide]: [f32; 3], seen: [f32; 2]) {
    use crate::gate::{figures::Worth, ui::look::Points};
    let Some(will) = &v.will else {
        return;
    };
    let Worth::Left { now, most } = will.worth else {
        return;
    };
    if !shows(seen, [x, y, wide, HEAD + WILL_HIGH]) {
        return;
    }
    p.row(
        [x, y, wide, HEAD + WILL_HIGH],
        row_id(WILL),
        Traits::TIP,
        false,
        None,
    );
    let text = format!("{now} of {most}");
    heading(p, [x, y, wide], "Willpower", &text);
    let points = Points {
        have: now,
        more: 0,
        spend: 0,
        most: most.min(20),
    };
    p.stones([x, y + HEAD + 2.], 22., points);
}

fn about(p: &mut Paint<'_, '_>, v: &View, air: Air, [x, y, wide]: [f32; 3], seen: [f32; 2]) {
    let title = if v.blood.is_empty() {
        "Mortal"
    } else {
        "Vampire"
    };
    let all = [x, y, wide, HEAD + v.about.len() as f32 * air.pair()];
    if !shows(seen, all) {
        return;
    }
    p.row(all, row_id(ABOUT), Traits::TIP, false, None);
    heading(p, [x, y, wide], title, "");
    for (n, (name, value)) in v.about.iter().enumerate() {
        let high = air.pair();
        let r = [x, y + HEAD + n as f32 * high, wide, high];
        p.pair(r, name, value, IVORY);
    }
}

fn states(p: &mut Paint<'_, '_>, v: &View, air: Air, [x, mut y, wide]: [f32; 3], seen: [f32; 2]) {
    if v.states.is_empty() {
        return;
    }
    heading(p, [x, y, wide], "Condition", "");
    y += HEAD;
    let high = air.row();
    for (n, state) in v.states.iter().enumerate() {
        let r = [x, y, wide, high - 1.];
        if !shows(seen, r) {
            continue;
        }
        p.row(r, row_id(STATES + n as u32), Traits::TIP, false, None);
        p.c.icon(state.icon, [x + 2., y + (high - 21.) / 2., 20., 20.], 1.);
        let note = match state.rounds {
            Some(1) => "1 round".to_owned(),
            Some(n) => format!("{n} rounds"),
            None => String::new(),
        };
        p.pair([x + 28., y, wide - 28., high - 1.], state.name, &note, NOTE);
        y += high;
    }
}

fn left(p: &mut Paint<'_, '_>, v: &View, air: Air, [x, mut y, wide]: [f32; 3], seen: [f32; 2]) {
    health(p, v, air, [x, y, wide], seen);
    y += health_high(v, air);
    blood(p, v, air, [x, y, wide], seen);
    y += blood_high(v, air, wide);
    willpower(p, v, [x, y, wide], seen);
    y += HEAD + WILL_HIGH + air.between();
    about(p, v, air, [x, y, wide], seen);
    y += HEAD + v.about.len() as f32 * air.pair() + air.between();
    states(p, v, air, [x, y, wide], seen);
}

fn fight(
    p: &mut Paint<'_, '_>,
    v: &View,
    air: Air,
    [x, mut y, w]: [f32; 3],
    seen: [f32; 2],
) -> f32 {
    heading(p, [x, y, w], "In a fight", "");
    y += HEAD;
    let high = air.value();
    for (n, value) in v.fight.iter().enumerate() {
        let r = [x, y, w, high - 1.];
        if shows(seen, r) {
            p.row(r, row_id(FIGHT + n as u32), Traits::TIP, false, None);
        }
        let ink = strong(17., IVORY).right();
        let long = p.wide(&value.text, ink).min(w * 0.62);
        p.say(
            [x + w - long - 4., y, long + 0.5, high - 1.],
            &value.text,
            ink,
        );
        p.say(
            [x + 4., y, w - long - 14., high - 1.],
            value.name,
            plain(16., LABEL),
        );
        y += high;
    }
    y + air.between()
}

/// Gives back where it ends.
fn experience(
    p: &mut Paint<'_, '_>,
    v: &View,
    air: Air,
    [x, mut y, w]: [f32; 3],
    seen: [f32; 2],
) -> f32 {
    let note = format!("{} to spend", v.xp);
    let top = [x, y, w, HEAD - 4.];
    if shows(seen, top) {
        p.row(top, row_id(EXPERIENCE), Traits::TIP, false, None);
    }
    heading(p, [x, y, w], "Experience", &note);
    y += HEAD;
    if v.marks.is_empty() {
        let text = if v.xp == 0 {
            "No experience yet. Fights, goals and the story bring it.".into()
        } else if let Some(n) = v.saves_for() {
            format!("Not enough for a dot. The cheapest costs {n} XP.")
        } else if let Some(why) = v.why {
            why.into()
        } else if v.offers() {
            "Click + to mark a dot. Nothing is paid before Learn.".into()
        } else {
            String::from("Nothing left to raise here.")
        };
        p.lines([x, y, w], &text, 3, plain(15., NOTE));
        y += 60.;
    } else {
        for mark in &v.marks {
            let r = [x, y, w, air.pair()];
            p.pair(r, &mark.text, &format!("-{}", mark.price), AMBER);
            y += air.pair();
        }
        p.fill([x, y + 2., w, 1.], RIM);
        y += 6.;
        p.pair(
            [x, y, w, air.row() - 1.],
            "Left after it",
            &v.left.to_string(),
            IVORY,
        );
        y += air.row() + 4.;
        if let Some(why) = v.why {
            p.lines([x, y, w], why, 2, plain(15., RED));
            y += 40.;
        }
    }
    y
}

const ACTION: f32 = 44.;

/// How many rows of buttons stand below the page.
fn actions(v: &View) -> f32 {
    f32::from(!v.marks.is_empty()) + f32::from(v.chapter)
}

/// Learn, Undo and the next chapter stay in sight however far the page is
/// scrolled.
fn act(p: &mut Paint<'_, '_>, v: &View, [x, mut y, w]: [f32; 3]) {
    if !v.marks.is_empty() {
        let half = (w - 8.) / 2.;
        let undo = Push::new(Id::Button(Button::Other(UNDO)), "Undo").size(Size::Middle);
        p.button_in([x, y + 6., half, 36.], undo);
        let learn = Push::new(Id::Button(Button::Other(LEARN)), "Learn")
            .size(Size::Middle)
            .main()
            .off(v.why);
        p.button_in([x + half + 8., y + 6., half, 36.], learn);
        y += ACTION;
    }
    if v.chapter {
        let text = "Continue the chronicle";
        let next = Push::new(Id::Button(Button::Other(CONTINUE)), text).size(Size::Middle);
        p.button_in([x, y + 6., w, 36.], next);
    }
}

/// Room for this many marked dots is kept above the traits where all stands in
/// one column, so that no price moves away under the pointer.
const KEPT: usize = 2;

fn right_high(v: &View, air: Air, kept: usize) -> f32 {
    let fight = HEAD + v.fight.len() as f32 * air.value() + air.between();
    let marks = v.marks.len().max(kept) as f32 * air.pair() + 90.;
    fight + HEAD + marks
}

/// How far the lines stand apart in the traits, and beside them.
#[derive(Clone, Copy)]
struct Airs {
    traits: Air,
    side: Air,
}

/// Where the four stacks of the page stand: the body, two columns of traits and
/// what comes out of them. Each is x, y and width.
struct Places {
    body: [f32; 3],
    traits: [[f32; 3]; 2],
    out: [f32; 3],
    /// How high the traits are, and what stands beside them.
    high: [f32; 2],
}
impl Places {
    fn full(&self) -> f32 {
        self.high[0].max(self.high[1])
    }
}

/// Four columns side by side, or fewer with the rest below where the window is
/// narrow. Nothing is ever wider than the window.
fn places(p: &Paint<'_, '_>, v: &View, air: Airs, w: f32) -> Places {
    let traits: [f32; 2] = [0, 1].map(|k| column_high(p, &v.columns[k], air.traits));
    let air = air.side;
    let step = COLUMN + GAP;
    let right = right_high(v, air, 0);
    if w >= LEFT + 2. * step + OUT + GAP {
        let a = LEFT + GAP;
        let c = a + 2. * step;
        return Places {
            body: [0., 0., LEFT],
            traits: [[a, 0., COLUMN], [a + step, 0., COLUMN]],
            out: [c, 0., w - c],
            high: [traits[0].max(traits[1]), left_high(v, air, LEFT).max(right)],
        };
    }
    if w >= COLUMN + 2. * step {
        let side = w - 2. * step;
        let body = left_high(v, air, side);
        return Places {
            body: [0., 0., side],
            traits: [[side + GAP, 0., COLUMN], [side + GAP + step, 0., COLUMN]],
            out: [0., body, side],
            high: [traits[0].max(traits[1]), body + right],
        };
    }
    // Two columns, or one under the other in the smallest of windows.
    if w >= COLUMN + step {
        let side = w - step;
        let body = left_high(v, air, side);
        let x = side + GAP;
        return Places {
            body: [0., 0., side],
            traits: [[x, 0., COLUMN], [x, traits[0], COLUMN]],
            out: [0., body, side],
            high: [traits[0] + traits[1], body + right],
        };
    }
    let body = left_high(v, air, w);
    let a = body + right_high(v, air, KEPT);
    Places {
        body: [0., 0., w],
        traits: [[0., a, COLUMN], [0., a + traits[0], COLUMN]],
        out: [0., body, w],
        high: [a + traits[0] + traits[1]; 2],
    }
}

pub(super) fn page(p: &mut Paint<'_, '_>, v: &View, body: Rect) {
    let [x, y, w, h] = body;
    // The traits stand as they would with Learn and Undo in sight, whatever is
    // marked, so that a second click hits what the eye chose before the first.
    let button = v.marks.is_empty() && v.offers();
    let kept = h - (actions(v) + f32::from(button)) * ACTION;
    let h = h - actions(v) * ACTION;
    let with = |p: &Paint<'_, '_>, air: Air, k: usize| {
        let same = Airs {
            traits: air,
            side: air,
        };
        places(p, v, same, w).high[k]
    };
    let traits = Air::filling(kept, |air| with(p, air, 0));
    let side = Air::filling(h, |air| with(p, air, 1));
    let air = Airs {
        traits,
        side: Air(side.0.min(traits.0)),
    };
    let mut at = places(p, v, air, w);
    if at.full() > h + 0.5 {
        at = places(p, v, air, w - BAR);
    }
    let track = Track::Page(Win::Character);
    let (mut end, mut under) = (y + h, [x, w]);
    p.scroll(track, [x, y, w, h], at.full(), |p, area, seen| {
        let shift = |[a, b, c]: [f32; 3]| [area[0] + a, area[1] + b, c];
        left(p, v, air.side, shift(at.body), seen);
        column(p, v, air.traits, shift(at.traits[0]), &v.columns[0], seen);
        column(p, v, air.traits, shift(at.traits[1]), &v.columns[1], seen);
        let [c, top, wide] = shift(at.out);
        let next = fight(p, v, air.side, [c, top, wide], seen);
        end = experience(p, v, air.side, [c, next, wide], seen);
        under = [c, wide.min(270.)];
    });
    // Right under what is marked, and in sight however far that has scrolled.
    let at = if end > y { end.min(y + h) } else { y + h };
    act(p, v, [under[0], at, under[1]]);
}
