//! The sheet beside the list: everything about one power, and its buttons.
use super::*;

/// One line of the sheet beside the list.
pub(super) enum Piece {
    Text(String),
    Head(&'static str),
    Pair(String, String, u32),
    Sum(&'static str, String),
    Rule,
    /// Why it cannot be used now.
    Why(String),
}
pub(super) fn sheet(card: &Card, off: Option<String>) -> Vec<Piece> {
    use Piece::*;
    let k = &card.craft;
    let mut all = vec![Text(k.effect.to_string())];
    let pair = |name: &str, value: &str| Pair(name.into(), value.into(), IVORY);
    if let Some(why) = off.filter(|_| k.known) {
        all.push(Why(why));
    }
    if let Some((what, more)) = card.needs() {
        all.push(Pair("Needs".into(), what.into(), AMBER));
        match more.ends_with(" XP") {
            true => all.push(pair("Price", more)),
            false => all.push(Text(more.into())),
        }
    } else if let Some(needs) = &k.needs {
        all.push(Text(needs.clone()));
    }
    all.push(pair("Reach", &k.reach));
    // Once is enough for what stays with oneself.
    if k.area != k.reach {
        all.push(pair("Works on", &k.area));
    }
    all.push(pair("Lasts", k.lasts));
    let of = |all: &mut Vec<Piece>, head, f: &Figure| {
        all.push(Head(head));
        for part in &f.parts {
            let tint = match part.n {
                n if n < 0. => RED,
                _ if all
                    .iter()
                    .any(|p| matches!(p, Pair(_, v, _) if v.starts_with('+'))) =>
                {
                    MINT
                }
                _ => IVORY,
            };
            let n = crate::gate::figures::short(part.n);
            all.push(Pair(part.name.to_string(), n, tint));
        }
        if f.parts.len() > 1 {
            all.push(Rule);
        }
        if let Worth::Dice {
            dice,
            difficulty,
            sure,
        } = f.worth
        {
            all.push(Sum("Together", format!("{dice} dice")));
            if difficulty > 0 {
                all.push(pair("Each die needs", &format!("{difficulty} or higher")));
            }
            if sure > 0 {
                all.push(Pair(
                    "Sure success, from Willpower".into(),
                    sure.to_string(),
                    MINT,
                ));
            }
        } else {
            all.push(Sum("Together", f.value()));
        }
        if let Some(chance) = f.percent() {
            // A foe who has an answer is not known yet.
            let what = if k.casts {
                "Chance to cast"
            } else {
                "Chance now"
            };
            all.push(pair(what, &chance));
        }
        if !f.note.is_empty() {
            all.push(Text(f.note.to_string()));
        }
    };
    if let Some(roll) = &k.roll {
        of(&mut all, "Dice", roll);
    }
    if let Some(harm) = &k.harm {
        of(&mut all, "Damage", harm);
    }
    if let Some(against) = &k.against {
        of(&mut all, "Against it", against);
    }
    all
}
impl Piece {
    fn high(&self, p: &Paint<'_, '_>, w: f32) -> f32 {
        match self {
            Self::Text(s) | Self::Why(s) => p.tall(s, w, plain(16., LABEL)) + 10.,
            Self::Head(_) => 38.,
            Self::Pair(..) | Self::Sum(..) => 24.,
            Self::Rule => 9.,
        }
    }
    fn draw(&self, p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3]) {
        match self {
            Self::Text(s) => {
                p.lines([x, y, w], s, 9, plain(16., LABEL));
            }
            Self::Why(s) => {
                p.lines([x, y, w], s, 4, plain(16., AMBER));
            }
            Self::Head(s) => p.heading([x, y + 6., w, 28.], s),
            Self::Pair(name, value, tint) => p.pair([x, y, w, 24.], name, value, *tint),
            Self::Sum(name, value) => {
                p.say([x, y, w * 0.5, 24.], name, strong(16., IVORY));
                p.say([x, y, w, 24.], value, strong(16., IVORY).right());
            }
            Self::Rule => p.rule(x, y + 4., w),
        }
    }
}

/// Everything about one power.
pub(super) fn leaf(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, mine: &State, card: &Card) {
    p.panel(r);
    let k = &card.craft;
    let [x, y, w, h] = inner(r, 24.);
    let light = if k.known { 1. } else { 0.4 };
    p.c.icon(k.icon, [x + 2., y, 52., 52.], light);
    p.say([x + 68., y - 3., w - 68., 34.], k.name, title(28., IVORY));
    let kind = match k.path {
        Some((name, dot)) => format!("{name} {dot}"),
        None => "Blood, every vampire".into(),
    };
    p.say([x + 68., y + 34., w - 68., 22.], &kind, plain(16., LABEL));
    p.rule(x, y + 68., w);
    let end = cost_line(p, [x, y + 78., w], &card.costs);
    let ink = strong(16., IVORY).right();
    p.say([end, y + 78., x + w - end, 22.], k.timing, ink);
    p.rule(x, y + 110., w);
    let low = y + h - 44.;
    let ranks = !mine.ranks.is_empty();
    let foot = if ranks { low - 48. } else { low - 12. };
    let area = [x, y + 122., w + 12., foot - y - 122.];
    let pieces = &mine.sheet;
    let full: f32 = pieces.iter().map(|s| s.high(p, w - 8.)).sum();
    p.scroll(Track::Page(WIN), area, full, |p, r, _| {
        let mut at = r[1];
        let wide = (r[2] - 2.).min(w);
        for piece in pieces {
            piece.draw(p, [r[0], at, wide]);
            at += piece.high(p, w - 8.);
        }
    });
    if ranks {
        levels(p, [x, low - 42., w], &mine.ranks);
    }
    let off = mine.off(card);
    let half = ((w - 10.) / 2.).floor();
    let button = Knob::new(Id::Button(Button::Other(USE)), "Use now");
    p.button_in(
        [x, low, half, 44.],
        button.size(Size::Large).main().off(off.as_deref()),
    );
    let put = put_off(g, mine, card);
    let text = if card.bar.is_some() {
        "On the bar"
    } else {
        "Put on the bar"
    };
    let button = Knob::new(Id::Button(Button::Other(PUT)), text).off(put.as_deref());
    p.button_in([x + half + 10., low, w - half - 10., 44.], button);
}
/// The costs with their words: "1 action", "1 blood".
fn cost_line(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], costs: &[Cost]) -> f32 {
    let ink = strong(16., IVORY);
    if costs.is_empty() {
        return p.say([x, y, w, 22.], "Free", ink) + 12.;
    }
    let mut at = x;
    for cost in costs {
        let (word, side) = match cost {
            Cost::Action(_) => ("1 action", 17.),
            Cost::Will(_) => ("1 Willpower", 12.),
            Cost::Blood(1) => ("blood", 36.),
            _ => ("", 40.),
        };
        p.costs([at, y + 1.], 20., std::slice::from_ref(cost), false);
        at = p.say([at + side + 7., y, x + w - at - side - 7., 22.], word, ink) + 18.;
    }
    at
}
/// The levels a power can be cast at.
fn levels(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], ranks: &[(String, bool)]) {
    p.say([x, y, 60., 30.], "Level", plain(16., LABEL));
    let step = ((w - 60.) / 5.).min(44.);
    for (n, (_, on)) in (0..).zip(ranks) {
        let id = Id::Button(Button::Other(RANK + n));
        let digit = ["1", "2", "3", "4", "5"][usize::from(n.min(4))];
        let r = [x + 60. + step * f32::from(n), y, step - 6., 30.];
        p.choice(r, id, digit, *on, None);
    }
}
