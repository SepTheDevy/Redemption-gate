//! The list beside the plan: the goal, the known places and the own marks.
use super::*;
use crate::gate::ui::{
    look::{Button as Press, sign::Sign},
    spot::List,
};

const ROW: f32 = 36.;
const HEAD: f32 = 32.;
/// The switches and the button under the list.
const BOTTOM: f32 = 86.;

enum Line_ {
    Head(&'static str, Option<usize>),
    Goal,
    Results,
    Spot(usize),
    Nothing(&'static str),
    /// The switches and the button, where the list is too low to keep them
    /// standing under it.
    Switches,
    Marking,
}
fn high(l: &Line_) -> f32 {
    match l {
        Line_::Head(..) => HEAD,
        Line_::Goal => ROW + 16.,
        Line_::Results => 44.,
        Line_::Switches | Line_::Marking => 42.,
        _ => ROW,
    }
}

fn listed(g: &Gate, m: &State) -> Vec<Line_> {
    let mut all = vec![];
    if m.goal.is_some() {
        all.push(Line_::Head("Goal", None));
        all.push(Line_::Goal);
    } else if g.phase == Phase::Explore && !g.campaign.city() {
        all.push(Line_::Head("Goal", None));
        all.push(Line_::Results);
    }
    all.push(Line_::Head("Places", None));
    let place = |s: &Place| {
        s.mark.is_none() && !matches!(s.sign, Kind_::Member | Kind_::Foe | Kind_::Unseen)
    };
    let before = all.len();
    all.extend(
        (0..m.spots.len())
            .filter(|&i| place(&m.spots[i]))
            .map(Line_::Spot),
    );
    if all.len() == before {
        all.push(Line_::Nothing("Nothing is known yet."));
    }
    let unseen: Vec<usize> = (0..m.spots.len())
        .filter(|&i| m.spots[i].sign == Kind_::Unseen)
        .collect();
    all.push(Line_::Head(
        "Not seen yet",
        Some(unseen.len()).filter(|&n| n > 0),
    ));
    if unseen.is_empty() {
        all.push(Line_::Nothing("You have seen all that can be reached."));
    }
    all.extend(unseen.into_iter().map(Line_::Spot));
    let marks: Vec<usize> = (0..m.spots.len())
        .filter(|&i| m.spots[i].mark.is_some())
        .collect();
    all.push(Line_::Head(
        "Your marks",
        Some(marks.len()).filter(|&n| n > 0),
    ));
    if marks.is_empty() {
        all.push(Line_::Nothing("No marks yet."));
    }
    all.extend(marks.into_iter().map(Line_::Spot));
    all
}

/// Rows are grouped under headings, so their display order need not match
/// the order in which the map found them.
pub(in crate::gate) fn row_below(g: &Gate, row: u32, target: u32) -> bool {
    below(&listed(g, &g.ui.screen.windows.map), row, target)
}
fn below(rows: &[Line_], row: u32, target: u32) -> bool {
    let index = |n: u32| {
        rows.iter()
            .position(|l| matches!(l,Line_::Spot(k) if *k == n as usize))
    };
    index(row) < index(target)
}

fn far(v: Option<u32>) -> String {
    v.map_or_else(String::new, |m| format!("{m} m"))
}

/// A line with a sign, a name and a distance.
fn entry(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, id: Id, on: bool, name: &str, right: &str) {
    p.row([x, y, w, h - 2.], id, Traits::MENU | Traits::TIP, on, None);
    let ink = plain(14., LABEL).right();
    let wide = if right.is_empty() {
        0.
    } else {
        p.wide(right, ink) + 8.
    };
    p.say([x + w - wide - 4., y, wide, h - 2.], right, ink);
    let text = strong(16., IVORY);
    p.say([x + 38., y, w - 46. - wide, h - 2.], name, text);
}

fn sign_of(s: &Place) -> (Sign, u32) {
    match s.sign {
        Kind_::Person => (Sign::Person, IVORY),
        Kind_::Merchant => (Sign::Coin, AMBER),
        Kind_::Exit | Kind_::Door => (Sign::Door, IVORY),
        Kind_::Lever => (Sign::Hand, IVORY),
        Kind_::Chest => (Sign::Chest, AMBER),
        Kind_::Thing => (Sign::Gem, IVORY),
        Kind_::Mark(_) => (Sign::Star, AMBER),
        _ => (Sign::Star, IVORY),
    }
}

fn line(g: &Gate, p: &mut Paint<'_, '_>, l: &Line_, [x, y, w]: [f32; 3], m: &State) {
    let h = high(l);
    match l {
        Line_::Head(text, count) => {
            p.heading([x, y + 4., w - 34., 24.], text);
            if let Some(n) = count {
                let ink = plain(14., LABEL).right();
                p.say([x + w - 34., y + 4., 30., 24.], &n.to_string(), ink);
            }
        }
        Line_::Goal => {
            let Some(goal) = &m.goal else {
                return;
            };
            let id = Id::Button(Button::Other(GOAL));
            let on = goal.at.is_some_and(|a| m.chosen == Some(Which::Ground(a)));
            p.row([x, y, w, h - 2.], id, Traits::MENU | Traits::TIP, on, None);
            p.c.diamond(x + 17.5, y + 18.5, 7., 0xffb01e39);
            let ink = plain(14., LABEL).right();
            let right = far(goal.far);
            let wide = if right.is_empty() {
                0.
            } else {
                p.wide(&right, ink) + 8.
            };
            p.say([x + w - wide - 4., y + 8., wide, 20.], &right, ink);
            let text = strong(16., IVORY);
            p.lines(
                [x + 38., y + 7., w - 46. - wide],
                g.campaign.objective(),
                2,
                text,
            );
        }
        Line_::Results => {
            let id = Id::Button(Button::Other(RESULTS));
            p.button_in(
                [x + 4., y + 4., w - 8., 36.],
                Press::new(id, "View results").main(),
            );
        }
        &Line_::Spot(i) => {
            let s = &m.spots[i];
            let id = Id::Row(List::Places, i as u32);
            let on = m.hot == Some(i) || matches!(&m.chosen, Some(Which::Spot(k)) if *k == key(s));
            let locked = s.locked;
            let name = if locked {
                format!("{}, locked", s.name)
            } else {
                s.name.clone()
            };
            let here = m.far[i].is_some_and(|d| d < 3);
            let right = if here {
                "Here".to_owned()
            } else {
                far(m.far[i])
            };
            entry(p, [x, y, w, h], id, on, &name, &right);
            let mid = [x + 18., y + h / 2. - 1.];
            if let Some(n) = s.mark {
                p.c.diamond(mid[0] - 0.5, mid[1] - 0.5, 8., AMBER);
                let ink = strong(12., 0xff0a090f);
                let text = (n + 1).to_string();
                let wide = p.wide(&text, ink);
                p.say(
                    [mid[0] - wide / 2., mid[1] - 8., wide + 1., 16.],
                    &text,
                    ink,
                );
            } else if s.sign == Kind_::Unseen {
                let ink = strong(18., SILVER);
                let wide = p.wide("?", ink);
                p.say([mid[0] - wide / 2., mid[1] - 11., wide + 1., 22.], "?", ink);
            } else {
                let (sign, tint) = sign_of(s);
                let sign = if locked { Sign::Lock } else { sign };
                p.c.sign(sign, [mid[0] - 9., mid[1] - 9., 18., 18.], tint);
            }
        }
        Line_::Nothing(text) => {
            p.say([x + 12., y, w - 16., h], text, lean(15., LABEL));
        }
        Line_::Switches => switches(p, [x, y, w], m),
        Line_::Marking => marking(p, [x, y, w], m),
    }
}

fn switches(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], m: &State) {
    p.fill([x, y, w, 1.], crate::gate::ui::look::hue::RIM);
    let half = w / 2.;
    for (k, (n, on, text)) in [(NAMES, !m.no_names, "Names"), (SIGNS, !m.no_signs, "Marks")]
        .into_iter()
        .enumerate()
    {
        let at = x + half * k as f32;
        let id = Id::Button(Button::Other(n));
        p.switch([at, y + 10.], id, on, None);
        p.say(
            [at + 56., y + 7., half - 60., 32.],
            text,
            strong(16., LABEL),
        );
    }
}

fn marking(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], m: &State) {
    let mark = Press::new(Id::Button(Button::Other(MARKING)), "Set a mark")
        .sign(Sign::Star)
        .on(m.setting);
    p.button_in([x, y + 4., w, 34.], mark);
}

pub(super) fn show(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let m = std::mem::take(&mut p.ui.screen.windows.map);
    let mut lines = listed(g, &m);
    // At least three lines of the list stay in sight above the controls.
    let standing = h - BOTTOM >= HEAD + 3. * ROW;
    if !standing {
        lines.extend([Line_::Switches, Line_::Marking]);
    }
    let full: f32 = lines.iter().map(high).sum();
    let area = [x, y, w, if standing { h - BOTTOM } else { h }];
    p.scroll(
        Track::List(List::Places),
        area,
        full,
        |p, [rx, ry, rw, _], [from, to]| {
            let mut at = ry;
            for l in &lines {
                // A sliver is not drawn: a button in it could not be hit.
                if at + high(l) > from + 8. && at + 8. < to {
                    line(g, p, l, [rx, at, rw], &m);
                }
                at += high(l);
            }
        },
    );
    if standing {
        switches(p, [x, y + area[3] + 4., w], &m);
        marking(p, [x, y + area[3] + 46., w], &m);
    }
    p.ui.screen.windows.map = m;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_follows_the_headings_and_not_the_numbers() {
        // The map found two ways before the chests and a mark in between.
        let rows = [
            Line_::Head("Places", None),
            Line_::Spot(3),
            Line_::Spot(5),
            Line_::Head("Not seen yet", Some(2)),
            Line_::Spot(0),
            Line_::Spot(1),
            Line_::Head("Your marks", Some(1)),
            Line_::Spot(2),
        ];
        assert!(below(&rows, 3, 0) && below(&rows, 5, 1) && below(&rows, 1, 2));
        assert!(!below(&rows, 0, 5) && !below(&rows, 2, 3) && !below(&rows, 1, 0));
    }
}
