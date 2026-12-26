//! The window of one creature: its picture and state on top, the rest below.
use super::{
    facts::{AFTER, Block, CHANCE, HEALTH, Top, row},
    *,
};
use crate::gate::ui::{
    look::{
        Bar, Button as Push, Points, Pour, Size,
        hue::{AMBER, IVORY, LABEL, OFF, RIM},
        inner, plain,
        sign::Sign,
        strong, title,
    },
    spot::Track,
};

const FACE: [f32; 2] = [120., 132.];
/// The top: the picture and the facts beside it.
const TOP: f32 = 138.;
const LINE: f32 = 22.;
const ROW: f32 = 25.;
const HEAD: f32 = 36.;
const FOOT: f32 = 46.;
/// Below this height the button for the target scrolls with the rest.
const LOW: f32 = 300.;

pub(super) fn show(g: &Gate, p: &mut Paint<'_, '_>, n: u8) {
    let i = usize::from(n);
    let mine = &p.ui.screen.windows.foe;
    let open = mine.of(n);
    let gone = open.and_then(|o| lost(g, o));
    let gone = gone.or_else(|| g.units.get(i).is_none().then(|| "It is gone.".into()));
    let title = match open {
        Some(o) if gone.is_some() => o.name.clone(),
        _ if g.units.get(i).is_some() => g.log_name(i),
        _ => String::new(),
    };
    let key = g.keys.name(Bind::Examine);
    let mut keys = vec![(key.as_str(), "Close")];
    if gone.is_none() && next(g, n).is_some() {
        keys.push(("Tab", "Next foe"));
    }
    let head = Head {
        title: &title,
        foot: Foot {
            keys: &keys,
            // Nobody moves behind a window.
            right: match g.others_act() {
                true => "The fight waits for this window",
                false => "",
            },
        },
        ..Head::default()
    };
    p.window(Win::Foe(n), &head, |p, body| match &gone {
        Some(why) => {
            p.put(
                body,
                Id::Button(Button::Other(GONE + u16::from(n))),
                Traits::NONE,
            );
            p.nothing(body, why);
        }
        None => creature(g, p, n, body),
    });
}

fn creature(g: &Gate, p: &mut Paint<'_, '_>, n: u8, [x, y, w, h]: Rect) {
    let i = usize::from(n);
    let button = g.can_select(i);
    // In a low window the button scrolls too, or it leaves room for nothing.
    let fixed = button && h >= LOW;
    let below = if fixed { FOOT } else { 0. };
    let top = facts::top(g, i);
    let blocks = facts::blocks(g, i);
    // A name too long even for the smallest title is said again in full, with
    // its number.
    let name = g.log_name(i);
    let long = p.wide(&name, title(17., IVORY)) > w - 60.;
    let over = if long { LINE + 4. } else { 0. };
    let last = if button && !fixed { FOOT } else { 0. };
    let full = over + TOP + last + blocks.iter().map(|b| high(p, b, w - 12.)).sum::<f32>();
    let area = [x, y, w, h - below];
    p.scroll(Track::Page(Win::Foe(n)), area, full, |p, area, seen| {
        let [x, mut y, w, _] = area;
        // What the scrolling has moved away takes no touch.
        let shows = |y: f32, h: f32| y + h > seen[0] && y < seen[1];
        if long && shows(y, over) {
            p.say([x, y, w, LINE], &name, strong(16., IVORY));
        }
        y += over;
        if shows(y, TOP) {
            face(g, p, i, [x, y, FACE[0], FACE[1]]);
            beside(p, n, &top, [x + FACE[0] + 14., y, w - FACE[0] - 14.]);
        }
        y += TOP;
        for b in &blocks {
            let tall = high(p, b, w);
            if shows(y, tall) {
                block(g, p, n, b, [x, y, w, tall]);
            }
            y += tall;
        }
        if last > 0. && shows(y, last) {
            select(g, p, n, [x, y, w]);
        }
    });
    if fixed {
        select(g, p, n, [x, y + h - FOOT, w]);
    }
}

fn select(g: &Gate, p: &mut Paint<'_, '_>, n: u8, [x, y, w]: [f32; 3]) {
    let chosen = g.target == Some(usize::from(n));
    let text = if chosen {
        "Your target"
    } else {
        "Select target"
    };
    let id = Id::Button(Button::Other(SELECT + u16::from(n)));
    let push = Push::new(id, text).size(Size::Large).main();
    let push = push.off(chosen.then_some("It is your target already."));
    p.button_in([x, y + 8., w, FOOT - 10.], push);
}

fn face(g: &Gate, p: &mut Paint<'_, '_>, i: usize, r: Rect) {
    p.fill(r, 0xff1d1a25);
    let at = r.map(|v| v.round() as i32);
    if !p.c.bust(g.units[i].portrait(), at, false) {
        p.c.sign(Sign::Person, inner(r, r[2] * 0.2), 0xff77758a);
    }
    p.border(r, RIM);
}

fn beside(p: &mut Paint<'_, '_>, n: u8, top: &Top, [x, mut y, w]: [f32; 3]) {
    p.say([x, y, w, LINE], top.kind, plain(16., LABEL));
    y += LINE + 2.;
    if let Some((word, now, most)) = top.health {
        let long = p.say([x, y, w * 0.5, LINE], word, strong(16., IVORY)) - x;
        let from = x + (long + 10.).max(78.);
        let text = format!("{now} / {most}");
        let bar = Bar {
            part: now as f32 / most.max(1) as f32,
            pour: Pour::Health,
            text: &text,
            ..Bar::default()
        };
        p.meter([from, y + 2., x + w - from, LINE - 3.], &bar);
        p.put([x, y, w, LINE], row(n, HEALTH), Traits::TIP);
        y += LINE + 2.;
    }
    if top.penalty > 0 {
        let die = if top.penalty == 1 { "die" } else { "dice" };
        let text = format!("-{} {die} on all it does", top.penalty);
        p.say([x, y, w, LINE], &text, strong(16., AMBER));
        y += LINE;
    }
    for line in [&top.turn, &top.away] {
        if !line.is_empty() {
            p.say([x, y, w, LINE], line, plain(16., LABEL));
            y += LINE;
        }
    }
    match &top.chance {
        Some(Ok(odds)) => {
            let text = format!("{odds} to hit");
            p.say([x, y, w, LINE], &text, strong(16., IVORY));
            p.put([x, y, w, LINE], row(n, CHANCE), Traits::TIP);
        }
        Some(Err(why)) => {
            p.say([x, y, w, LINE], why, plain(15., OFF));
            p.put([x, y, w, LINE], row(n, CHANCE), Traits::TIP);
        }
        None => {}
    }
}

/// How high a block is at this width.
fn high(p: &Paint<'_, '_>, b: &Block, w: f32) -> f32 {
    match b {
        Block::Head(_) => HEAD,
        Block::After { why, .. } => 24. + p.tall(why, w - 52., plain(15., LABEL)).max(20.),
        Block::Pair { icon, .. } => ROW + if icon.is_some() { 3. } else { 0. },
        Block::Boxes(_) => 46.,
        Block::Power { .. } => ROW + 3.,
        Block::Title(_) => LINE,
        Block::Words(text) => p.tall(text, w, plain(15., LABEL)) + 6.,
    }
}

fn block(g: &Gate, p: &mut Paint<'_, '_>, n: u8, b: &Block, [x, y, w, h]: Rect) {
    match b {
        Block::Head(text) => p.heading([x, y + 10., w, 22.], text),
        Block::After { who, name, why } => {
            let mut from = x;
            if let Some(who) = *who {
                g.small_face(p, [x, y + 2., 40., 40.], who);
                from += 52.;
            }
            let wide = x + w - from;
            p.say([from, y, wide, LINE], name, strong(16., IVORY));
            let ink = plain(15., LABEL);
            p.lines([from, y + LINE, wide], why, 4, ink);
            p.put([x, y, w, h], row(n, AFTER), Traits::TIP);
        }
        Block::Pair {
            key,
            icon,
            name,
            value,
        } => {
            let id = row(n, *key);
            p.row([x - 4., y, w + 8., h - 1.], id, Traits::TIP, false, None);
            let mut from = x;
            if let Some(icon) = icon {
                p.c.icon(icon, [x, y + h / 2. - 11., 22., 22.], 1.);
                from += 30.;
            }
            p.pair([from, y, x + w - from, h - 1.], name, value, IVORY);
        }
        Block::Boxes(boxes) => {
            let wide = w / 5.;
            for (k, (key, name, value)) in boxes.iter().enumerate() {
                let r = [x + k as f32 * wide, y, wide, h - 4.];
                p.row(r, row(n, *key), Traits::TIP, false, None);
                p.say([r[0], y, wide, 22.], value, strong(18., IVORY).center());
                p.say([r[0], y + 22., wide, 18.], name, plain(14., LABEL).center());
            }
        }
        Block::Power {
            key,
            icon,
            name,
            dots,
        } => {
            let id = row(n, *key);
            p.row([x - 4., y, w + 8., h - 1.], id, Traits::TIP, false, None);
            p.c.icon(icon, [x, y + h / 2. - 11., 22., 22.], 1.);
            let most = (*dots).max(5);
            let room = 11. * 1.32 * f32::from(most);
            p.say(
                [x + 30., y, w - 38. - room, h - 1.],
                name,
                strong(16., IVORY),
            );
            let points = Points {
                have: *dots,
                most,
                ..Points::default()
            };
            p.dots([x + w - room, y + h / 2. - 6.], 11., points);
        }
        Block::Title(text) => {
            p.say([x, y, w, h], text, strong(16., IVORY));
        }
        Block::Words(text) => {
            p.lines([x, y, w], text, 12, plain(15., LABEL));
        }
    }
}
