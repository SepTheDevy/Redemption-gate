//! Up to four moves in one turn: each step with the dice it has left, how much
//! being one of several costs it, and what is done with the row.
use super::{
    super::*,
    CLEAR, CROSS, KEEP, NAME, PLUS, ROOM, STEP, STRIKE, State,
    row::{self, MOST, Row},
    words,
};
use crate::gate::{
    canvas::RUBY,
    figures::arms::Beat,
    series::{Series, Step},
    ui::{
        look::{
            Button as Knob, Edge, Feel, Ink, Size, blend, faint, plain, sign::Sign, strong,
            stud::Stud,
        },
        spot::Traits,
        tip::Cost,
    },
};

/// How much room the row takes below the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// Large steps with a heading.
    #[default]
    Full,
    /// Small ones, in a low or narrow window.
    Strip,
    /// One line where even that takes the list its room.
    Line,
}
impl Form {
    pub fn of([_, _, w, h]: Rect) -> Self {
        if h >= 470. && w >= 860. {
            Self::Full
        } else if h >= 300. {
            Self::Strip
        } else {
            Self::Line
        }
    }
    pub fn high(self) -> f32 {
        match self {
            Self::Full => 44. + 146.,
            Self::Strip => 26. + 56.,
            Self::Line => 40.,
        }
    }
}
const SIDE: f32 = 230.;
/// The same where all of it stands in one line.
const LINE: f32 = 276.;
const LOSS: [&str; 2] = [
    "Each move, the first too: 1 die less, difficulty +1",
    "Each move: 1 die less, difficulty +1",
];

fn id(n: u16) -> Id {
    Id::Button(Button::Other(n))
}

/// What the row would be if the hand did what it is about to do.
struct Coming {
    steps: Series,
    beats: Vec<Beat>,
    /// These steps are new.
    new: std::ops::Range<usize>,
}
fn coming(g: &Gate, ui: &Ui, mine: &State) -> Option<Coming> {
    let old = mine.row.steps;
    let after = if let Some(c) = &ui.carry {
        let (onto, _) = c.over.as_ref()?;
        row::landed(g, old, c.load, place(*onto)?)?.ok()?
    } else {
        let (Id::Button(Button::Other(n)), _) = ui.hot? else {
            return None;
        };
        let n = n.checked_sub(PLUS).map(usize::from)?;
        let card = mine.cards.get(n)?;
        row::joined(old, card.steps?, None).ok()?
    };
    let same = |(a, b): &(&Option<Step>, &Option<Step>)| a == b;
    let (a, b) = (old.0, after.0);
    let (had, has) = (old.count(), after.count());
    let head = a.iter().zip(&b).take_while(same).count().min(had).min(has);
    let most = had.min(has) - head;
    let tail = (a[..had].iter().rev())
        .zip(b[..has].iter().rev())
        .take(most)
        .take_while(same)
        .count();
    Some(Coming {
        steps: after,
        beats: g.drafted_figures(after),
        new: head..(has - tail).max(head),
    })
}
/// The place of the row a spot stands for. The inner None is the whole row.
pub fn place(onto: Id) -> Option<Option<usize>> {
    match onto {
        Id::Button(Button::Other(ROOM)) => Some(None),
        Id::Button(Button::Other(n)) if (STEP..STEP + 4).contains(&n) => {
            Some(Some(usize::from(n - STEP)))
        }
        _ => None,
    }
}

/// One step as it is drawn.
struct Card<'a> {
    n: usize,
    step: Step,
    beat: &'a Beat,
    aim: &'a str,
    /// It is only about to come.
    new: bool,
    /// It is in the hand.
    gone: bool,
}

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, form: Form, mine: &State) {
    if !mine.leads {
        return p.nothing(r, &mine.idle);
    }
    p.put(r, id(ROOM), Traits::TAKES);
    let next = coming(g, p.ui, mine);
    let row = &mine.row;
    let steps = next.as_ref().map_or(row.steps, |c| c.steps);
    let gone = p.ui.carry.as_ref().and_then(|c| match c.load {
        Load::Step(n, _) if n != row::FRESH && next.is_none() => Some(usize::from(n)),
        _ => None,
    });
    let beats = next.as_ref().map_or(&row.beats, |c| &c.beats);
    let [x, y, w, h] = r;
    let full = form == Form::Full;
    let (side, gap, top) = match form {
        Form::Full => (SIDE + 26., 28., 44.),
        Form::Strip => (190. + 12., 8., 26.),
        Form::Line => (LINE + 8., 6., 0.),
    };
    let wide = ((w - side - gap * 3.) / 4.).floor();
    // The hand learns what is wrong before it lets go or clicks.
    let hard = next.as_ref().and_then(|c| row::too_hard(g, c.steps));
    // The longest that has room, the tooltip of the button tells all.
    let ink = plain(if full { 16. } else { 15. }, LABEL);
    let room = w - side - if full { 236. } else { 0. };
    let note = match hard {
        Some(why) => why.to_owned(),
        None => {
            let mut all = notes(g, mine);
            let fits = all.iter().position(|s| p.wide(s, ink) + 12. <= room);
            all.swap_remove(fits.unwrap_or(all.len() - 1))
        }
    };
    let tint = if hard.is_some() || row.why.is_some() && row.count() > 0 {
        AMBER
    } else {
        LABEL
    };
    if full {
        let long = (p.wide(&note, plain(16., tint)) + 12.).min(w - side - 236.);
        p.heading([x, y, w - side - long, 28.], "Combine up to four moves");
        let ink = plain(16., tint).right();
        p.say([x + w - side - long, y, long, 28.], &note, ink);
    } else if form == Form::Strip {
        p.say([x, y, w - side, 22.], &note, plain(15., tint));
    }
    for n in 0..MOST {
        let r = [x + n as f32 * (wide + gap), y + top, wide, h - top];
        if n > 0 && full {
            let lit = steps.0[n].is_some();
            let at = [r[0] - gap / 2. - 9., r[1] + r[3] / 2. - 9., 18., 18.];
            p.c.sign(Sign::Right, at, if lit { SILVER } else { OFF });
        }
        let (Some(step), Some(beat)) = (steps.0[n], beats.get(n)) else {
            empty(p, r, n, steps.count(), full);
            continue;
        };
        let aim = match &next {
            Some(_) => "",
            None => row.aims.get(n).map_or("", String::as_str),
        };
        let card = Card {
            n,
            step,
            beat,
            aim,
            new: next.as_ref().is_some_and(|c| c.new.contains(&n)),
            gone: gone == Some(n),
        };
        match form {
            Form::Full => large(p, r, &card),
            Form::Strip => small(p, r, &card),
            Form::Line => tiny(p, r, &card),
        }
    }
    let r = [x + w - SIDE, y, SIDE, h];
    match form {
        Form::Full => beside(p, r, mine),
        Form::Strip => near(p, [x + w - 190., y, 190., h], mine),
        Form::Line => line(p, [x + w - LINE, y, LINE, h], mine),
    }
}
/// What the row costs and what is left, or why it cannot be done. The longest
/// comes first.
fn notes(g: &Gate, mine: &State) -> Vec<String> {
    let row = &mine.row;
    if row.count() == 0 {
        return LOSS.map(Into::into).into();
    }
    if let Some(why) = row.why {
        return vec![why.into()];
    }
    let cost = spent(g, row);
    match later(row.steps) {
        Some(when) => {
            let short = when.replace(REACH, "");
            vec![format!("{cost}. {when}"), format!("{cost}. {short}"), cost]
        }
        None => vec![cost],
    }
}
/// The words that a short line leaves out.
const REACH: &str = ", on a foe in reach";
/// Every strike but the first waits until all have had their turn. Without this
/// line the row looks as if only one of them counted.
pub fn later(row: Series) -> Option<String> {
    let steps = row.0.iter().enumerate().skip(1);
    let all: Vec<_> = steps
        .filter(|(_, s)| matches!(s, Some(Step::Attack(..))))
        .map(|(n, _)| (n + 1).to_string())
        .collect();
    Some(match all.as_slice() {
        [] => return None,
        [one] => format!("Step {one} comes when all have acted, on a foe in reach."),
        [many @ .., last] => {
            let many = many.join(", ");
            format!("Steps {many} and {last} come when all have acted, on a foe in reach.")
        }
    })
}
/// What there is to know of a row in one or two sentences.
pub fn advice(g: &Gate, row: Series) -> String {
    match g.sequence_summary(row) {
        crate::gate::planner::LATER => {
            later(row).unwrap_or_else(|| crate::gate::planner::LATER.into())
        }
        text => text.into(),
    }
}
/// "1 action, 2 of 5 blood, 3 of 20 arrows".
pub fn spent(g: &Gate, row: &Row) -> String {
    let mut all = vec!["1 action".to_owned()];
    let mut blood = 0;
    let mut arrows = 0;
    for cost in &row.costs {
        match cost {
            Cost::Blood(n) => blood += n,
            Cost::Arrows(n) => arrows += n,
            Cost::Move(_) => all.push("your movement".into()),
            _ => (),
        }
    }
    if let Some(v) = g.campaign.vitae().filter(|_| blood > 0) {
        all.push(format!("{blood} of {} blood", v.allowance()));
    }
    let walk = g.row_walk(row.steps);
    if walk > 0. {
        all.push(format!("a walk of {walk:.1} m"));
    }
    if arrows > 0 {
        all.push(format!(
            "{arrows} of {} arrows",
            g.campaign.bag.count(crate::gate::Item::Arrow)
        ));
    }
    all.join(", ")
}

fn empty(p: &mut Paint<'_, '_>, r: Rect, n: usize, count: usize, full: bool) {
    p.put(r, id(STEP + n as u16), Traits::TAKES | Traits::TIP);
    let bad = matches!(&p.ui.carry, Some(c) if matches!(&c.over,
        Some((over, Verdict::No(_))) if *over == id(STEP + n as u16)));
    if bad {
        return p.goal(r, false);
    }
    p.fill(r, 0x50100e15);
    p.dashes(r, 0xff57546a);
    let ready = n == count;
    let tint = if ready { LABEL } else { OFF };
    let text = match (n, ready) {
        (0, _) => "First move",
        (_, true) => "Next move",
        _ => "Empty",
    };
    let middle = r[1] + r[3] / 2.;
    if full {
        number(p, r, n, false);
        p.c.sign(
            Sign::Plus,
            [r[0] + r[2] / 2. - 12., middle - 18., 24., 24.],
            tint,
        );
        let ink = plain(16., tint).center();
        p.say([r[0] + 6., middle + 10., r[2] - 12., 22.], text, ink);
    } else {
        p.c.sign(Sign::Plus, [r[0] + 12., middle - 9., 18., 18.], tint);
        let ink = plain(15., tint);
        if p.wide(text, ink) <= r[2] - 42. {
            p.say([r[0] + 38., middle - 11., r[2] - 40., 22.], text, ink);
        }
    }
}
/// The number of a step on its upper edge.
fn number(p: &mut Paint<'_, '_>, r: Rect, n: usize, lit: bool) {
    let x = r[0] + r[2] / 2.;
    p.c.stud(Stud::Garnet, [x - 19., r[1] - 19., 38., 38.]);
    let digit = ["1", "2", "3", "4"][n.min(3)];
    let ink = strong(16., if lit { IVORY } else { SILVER }).center();
    p.say([x - 12., r[1] - 10., 24., 20.], digit, ink);
}
fn ground(p: &mut Paint<'_, '_>, r: Rect, card: &Card) -> Feel {
    let spot = id(STEP + card.n as u16);
    let traits = Traits::TIP | Traits::MENU | Traits::LIFT | Traits::TAKES;
    p.put(r, spot, traits);
    let feel = p.feel(spot);
    if card.new {
        p.goal(r, true);
    } else if card.gone {
        p.fill(r, 0x70100e15);
        p.dashes(r, RUBY);
    } else {
        let edge = Edge {
            hot: feel.hot,
            sunk: feel.sunk,
            on: false,
            off: false,
        };
        p.slab(r, edge);
    }
    feel
}
fn cross(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], n: usize) {
    let spot = id(CROSS + n as u16);
    let feel = p.feel(spot);
    let r = [x, y, 26., 26.];
    p.put(r, spot, Traits::TIP);
    if feel.hot > 0. {
        p.fill(r, faint(RED, feel.hot * 0.35));
    }
    let tint = if feel.hot > 0.5 { IVORY } else { SILVER };
    p.c.sign(Sign::Close, [x + 5., y + 5., 16., 16.], tint);
}
fn from(up: u8) -> String {
    match up {
        0 => "dice".into(),
        n => format!("dice at {n}"),
    }
}
fn large(p: &mut Paint<'_, '_>, r: Rect, card: &Card) {
    ground(p, r, card);
    number(p, r, card.n, true);
    let [x, y, w, h] = r;
    let light = if card.gone { 0.35 } else { 1. };
    p.c.icon(card.step.icon(), [x + 12., y + 20., 36., 36.], light);
    let name = if card.new { MINT } else { IVORY };
    p.say(
        [x + 58., y + 17., w - 66., 22.],
        card.step.label(),
        strong(16., name),
    );
    let ink = plain(15., LABEL);
    let mut aim = String::new();
    if let Some(chance) = card.beat.roll.percent() {
        aim = format!("{chance}{}", if card.aim.is_empty() { "" } else { ", " });
    }
    // The end of a long name is what tells two foes apart.
    let mut foe = card.aim;
    while p.wide(&format!("{aim}{foe}"), ink) > w - 66.
        && let Some((_, rest)) = foe.split_once(' ')
        && rest.contains(' ')
    {
        foe = rest;
    }
    aim.push_str(foe);
    p.say([x + 58., y + 38., w - 66., 20.], &aim, ink);
    p.rule(x + 12., y + 70., w - 24.);
    if let Some((dice, up)) = words::dice(&card.beat.roll) {
        let at = [x + 14., y + 77., w - 24., 32.];
        let end = p.say(at, &dice.to_string(), strong(28., IVORY));
        let rest = [end + 7., y + 80., x + w - end - 13., 28.];
        let text = from(up);
        let text = if p.wide(&text, plain(15., LABEL)) > rest[2] {
            format!("at {up}")
        } else {
            text
        };
        p.say(rest, &text, plain(15., LABEL));
    } else {
        p.say(
            [x + 14., y + 80., w - 24., 28.],
            "No roll",
            strong(16., IVORY),
        );
    }
    let lost = words::lost_short(&card.beat.roll);
    let (text, tint) = if lost.is_empty() {
        ("Full dice".to_owned(), LABEL)
    } else {
        (lost, AMBER)
    };
    if words::dice(&card.beat.roll).is_some() {
        p.say(
            [x + 14., y + h - 32., w - 48., 22.],
            &text,
            plain(15., tint),
        );
    }
    if !card.new && !card.gone {
        cross(p, [x + w - 34., y + h - 34.], card.n);
    }
}
fn small(p: &mut Paint<'_, '_>, r: Rect, card: &Card) {
    ground(p, r, card);
    let [x, y, w, h] = r;
    let mut from_x = x + 10.;
    if w >= 140. {
        let light = if card.gone { 0.35 } else { 1. };
        p.c.icon(card.step.icon(), [x + 7., y + 13., 30., 30.], light);
        from_x = x + 43.;
    }
    let room = x + w - from_x - 30.;
    let name = if card.new { MINT } else { IVORY };
    p.say(
        [from_x, y + 6., room, 22.],
        card.step.label(),
        strong(15., name),
    );
    let less = words::loss(&card.beat.roll) != (0, 0);
    let tint = if less { AMBER } else { LABEL };
    let ink = plain(15., tint);
    let text = brief(p, card, ink, room).unwrap_or("No roll".into());
    p.say([from_x, y + 28., room, 21.], &text, ink);
    if !card.new && !card.gone {
        cross(p, [x + w - 29., y + h / 2. - 13.], card.n);
    }
}
/// The chance of a step and its dice, as much of it as there is room for.
fn brief(p: &Paint<'_, '_>, card: &Card, ink: Ink, room: f32) -> Option<String> {
    let (n, up) = words::dice(&card.beat.roll)?;
    let dice = |long: bool| match (up, long) {
        (0, true) => format!("{n} dice"),
        (0, false) => n.to_string(),
        (up, true) => format!("{n} dice at {up}"),
        (up, false) => format!("{n} at {up}"),
    };
    let first = card.beat.roll.percent().map(|c| format!("{c}, "));
    let first = first.unwrap_or_default();
    let ways = [
        format!("{first}{}", dice(true)),
        format!("{first}{}", dice(false)),
        dice(false),
    ];
    let fits = ways.into_iter().find(|t| p.wide(t, ink) <= room);
    Some(fits.unwrap_or_else(|| n.to_string()))
}
/// Only its picture, its chance and its dice.
fn tiny(p: &mut Paint<'_, '_>, r: Rect, card: &Card) {
    ground(p, r, card);
    let [x, y, w, h] = r;
    let light = if card.gone { 0.35 } else { 1. };
    p.c.icon(
        card.step.icon(),
        [x + 6., y + h / 2. - 13., 26., 26.],
        light,
    );
    let less = words::loss(&card.beat.roll) != (0, 0);
    let tint = match (card.new, less) {
        (true, _) => MINT,
        (_, true) => AMBER,
        _ => IVORY,
    };
    let room = w - 38. - 28.;
    let ink = strong(16., tint);
    let text = brief(p, card, ink, room).unwrap_or_default();
    p.say([x + 38., y, room, h], &text, ink);
    if !card.new && !card.gone {
        cross(p, [x + w - 29., y + h / 2. - 13.], card.n);
    }
}

pub fn verb(row: &Row) -> &'static str {
    let mut all = row.steps.0.iter().flatten();
    if all.clone().count() > 0 && all.clone().all(|&s| words::guards(s)) {
        "Defend"
    } else if row.count() == 0 || all.any(|s| matches!(s, Step::Attack(..))) {
        "Strike"
    } else {
        "Use now"
    }
}
/// The name of a new own move and what is done with the row.
fn beside(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, mine: &State) {
    let row = &mine.row;
    let title = if row.kept() {
        "Kept under Custom"
    } else if row.edits.is_some() {
        "Change the custom move"
    } else {
        "Save as a custom move"
    };
    p.heading([x, y, w, 28.], title);
    let top = y + 44.;
    p.well([x, top, 44., 44.]);
    if let Some(step) = row.steps.0[0] {
        p.c.icon(step.icon(), [x + 6., top + 6., 32., 32.], 1.);
    }
    name(p, [x + 52., top, w - 52., 44.], row);
    let half = ((w - 8.) / 2.).floor();
    let keep = Knob::new(id(KEEP), "Save").off(row.keep);
    p.button_in([x, top + 52., half, 38.], keep);
    let none = (row.count() == 0).then_some("The row is empty.");
    let clear = Knob::new(id(CLEAR), "Clear").off(none);
    p.button_in([x + half + 8., top + 52., w - half - 8., 38.], clear);
    let strike = Knob::new(id(STRIKE), verb(row));
    let strike = strike.size(Size::Large).main().off(row.why.or(none));
    p.button_in([x, y + h - 46., w, 46.], strike);
}
fn name(p: &mut Paint<'_, '_>, r: Rect, row: &Row) {
    let spot = id(NAME);
    p.put(r, spot, Traits::TIP);
    let feel = p.feel(spot);
    p.well(r);
    p.border(r, blend(RIM, IVORY, feel.hot));
    let [x, y, w, h] = r;
    p.c.sign(Sign::Quill, [x + w - 28., y + h / 2. - 9., 18., 18.], LABEL);
    let (text, tint) = match &row.stands {
        _ if !row.name.is_empty() => (row.name.as_str(), IVORY),
        Some(name) => (name.as_str(), IVORY),
        None => ("Give it a name", LABEL),
    };
    p.say([x + 12., y, w - 46., h], text, plain(16., tint));
}
/// The same in two low lines.
fn near(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, mine: &State) {
    let row = &mine.row;
    let none = (row.count() == 0).then_some("The row is empty.");
    let high = ((h - 6.) / 2.).floor();
    let strike = Knob::new(id(STRIKE), verb(row)).main();
    p.button_in([x, y, w, high], strike.off(row.why.or(none)));
    let half = ((w - 6.) / 2.).floor();
    let low = y + h - high;
    let keep = Knob::new(id(KEEP), "Save").off(row.keep);
    p.button_in([x, low, half, high], keep);
    let clear = Knob::new(id(CLEAR), "Clear").off(none);
    p.button_in([x + half + 6., low, w - half - 6., high], clear);
}
/// The same in one line.
fn line(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, mine: &State) {
    let row = &mine.row;
    let none = (row.count() == 0).then_some("The row is empty.");
    let side = 82.;
    let strike = Knob::new(id(STRIKE), verb(row)).main();
    let wide = w - 2. * (side + 6.);
    p.button_in([x, y, wide, h], strike.off(row.why.or(none)));
    let keep = Knob::new(id(KEEP), "Save").off(row.keep);
    p.button_in([x + wide + 6., y, side, h], keep);
    let clear = Knob::new(id(CLEAR), "Clear").off(none);
    p.button_in([x + w - side, y, side, h], clear);
}
