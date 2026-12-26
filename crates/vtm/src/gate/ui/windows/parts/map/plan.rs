//! The plan: the kept picture of the level with what is known on it.
use super::*;
use crate::gate::{canvas::Scope, ui::look::sign::Sign};

const GARNET: u32 = 0xffb01e39;
const OTHERS: u32 = 0xff7fb4e8;
const GROUND: u32 = 0xff0b0a10;
/// Pixels between the own sign and the next one.
const ASIDE: f32 = 25.;
/// How far a press moves before it drags.
const SLOP: f32 = 6.;

fn surface() -> Id {
    Id::Button(Button::Other(SURFACE))
}

/// A drag of the plan moves the look with the hand.
fn drag(p: &mut Paint<'_, '_>, g: &Gate) {
    let held = p.ui.gesture.hold().filter(|h| {
        let ours = h.hit.id == surface()
            || matches!(h.hit.id, Id::Button(Button::Other(n)) if n >= MARKERS);
        ours && h.hit.on == crate::gate::ui::spot::Surface::Win(WIN)
    });
    let held = held.map(|h| (h.at, h.since));
    let at = p.ui.gesture.at;
    let m = &mut p.ui.screen.windows.map;
    let (Some((from, since)), Some(view)) = (held, m.view) else {
        m.grab = None;
        return;
    };
    let by = [0, 1].map(|k| (at[k] - from[k]) / m.unit.max(0.01));
    if m.grab.is_none_or(|g| g.0 != since) {
        if by[0].hypot(by[1]) <= SLOP {
            return;
        }
        m.grab = Some((since, view));
    }
    if let Some((_, start)) = m.grab {
        let frame = g.map_frame([m.plan[2], m.plan[3]]);
        m.view = Some(start.drag(&frame, by));
        m.glide = None;
    }
}

/// Where everything stands in this picture.
struct Lay<'a> {
    g: &'a Gate,
    r: Rect,
    frame: crate::gate::story::view::Frame,
    view: View,
}
impl Lay<'_> {
    fn point(&self, at: Pos) -> [f32; 2] {
        let [x, y] = self.view.project(&self.frame, [at[0], at[1]]);
        [self.r[0] + x, self.r[1] + y]
    }
    fn within(&self, [x, y]: [f32; 2], margin: f32) -> bool {
        let [rx, ry, rw, rh] = self.r;
        x >= rx - margin && x <= rx + rw + margin && y >= ry - margin && y <= ry + rh + margin
    }
}

fn dot(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], r: f32, ink: u32) {
    p.c.disc(x - 0.5, y - 0.5, r, ink);
}
fn line(p: &mut Paint<'_, '_>, a: [f32; 2], b: [f32; 2], ink: u32) {
    p.c.line((a[0] - 0.5, a[1] - 0.5), (b[0] - 0.5, b[1] - 0.5), ink);
}
fn diamond(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], r: f32, ink: u32) {
    p.c.diamond(x - 0.5, y - 0.5, r, ink);
}
fn ring(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], r: f32, ink: u32) {
    p.c.ring(x - 0.5, y - 0.5, r, ink);
}
/// Small dots along a way.
fn dotted(p: &mut Paint<'_, '_>, points: &[[f32; 2]], every: f32, r: f32, ink: u32) {
    let mut next = 0.;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        while next <= long && long > 0. {
            let t = next / long;
            dot(
                p,
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
                r,
                ink,
            );
            next += every;
        }
        next -= long;
    }
}
fn small(p: &mut Paint<'_, '_>, sign: Sign, [x, y]: [f32; 2], side: f32, ink: u32) {
    p.c.sign(sign, [x - side / 2., y - side / 2., side, side], ink);
}

fn is_hero(s: &Place) -> bool {
    s.sign == Kind_::Member && s.action.is_none()
}

/// The sign of one place. `n`: the number of an own mark.
fn marker(p: &mut Paint<'_, '_>, s: &Place, at: [f32; 2], n: Option<usize>, hero: [f32; 2]) {
    let [x, y] = at;
    if s.goal {
        diamond(p, at, 11., 0xff0a090f);
        diamond(p, at, 9., IVORY);
        diamond(p, at, 7., GARNET);
        return;
    }
    match s.sign {
        Kind_::Member if s.action.is_none() => {
            let (at, unit) = (p.c.at(x, y), p.c.unit());
            crate::gate::ui::screen::map::leader(p.c.frame(), at, hero, unit);
        }
        Kind_::Member => {
            dot(p, at, 8., 0xff0a090f);
            dot(p, at, 6., OTHERS);
        }
        Kind_::Foe => {
            dot(p, at, 8., 0xff0a090f);
            dot(p, at, 6., RED);
        }
        Kind_::Chest => {
            p.fill([x - 7., y - 6., 14., 12.], 0xff0a090f);
            p.border([x - 6., y - 5., 12., 10.], AMBER);
            p.fill([x - 6., y - 1., 12., 2.], AMBER);
        }
        Kind_::Mark(_) => {
            diamond(p, at, 11., 0xff0a090f);
            diamond(p, at, 9., AMBER);
            if let Some(n) = n {
                let ink = strong(13., 0xff0a090f);
                let text = (n + 1).to_string();
                let w = p.wide(&text, ink);
                p.say([x - w / 2., y - 9., w + 1., 18.], &text, ink);
            }
        }
        Kind_::Unseen => {
            dot(p, at, 9., 0xe60a090f);
            ring(p, at, 9., RIM);
            let ink = strong(15., IVORY);
            let w = p.wide("?", ink);
            p.say([x - w / 2., y - 10., w + 1., 20.], "?", ink);
        }
        other => {
            let sign = match other {
                Kind_::Person => Sign::Person,
                Kind_::Merchant => Sign::Coin,
                Kind_::Exit | Kind_::Door => Sign::Door,
                Kind_::Lever => Sign::Hand,
                Kind_::Thing => Sign::Gem,
                _ => Sign::Star,
            };
            dot(p, at, 10., 0xe60a090f);
            small(p, sign, at, 16., IVORY);
        }
    }
}

/// A scale bar of a round number of metres.
fn scale_bar(p: &mut Paint<'_, '_>, lay: &Lay) {
    let [x, y, _, h] = lay.r;
    let metre = METRE * lay.view.scale;
    let long = [100, 50, 20, 10, 5, 2, 1]
        .into_iter()
        .find(|&m| m as f32 * metre <= 140.)
        .unwrap_or(1);
    let w = long as f32 * metre;
    let (left, base) = (x + 16., y + h - 18.);
    let ink = plain(14., LABEL);
    let text = format!("{long} m");
    let wide = p.wide(&text, ink) + 1.;
    p.fill([left - 8., base - 26., w + wide + 24., 34.], 0xb00a090f);
    p.fill([left, base - 1., w, 2.], IVORY);
    p.fill([left, base - 7., 2., 8.], IVORY);
    p.fill([left + w - 2., base - 7., 2., 8.], IVORY);
    p.say([left + w + 8., base - 16., wide, 20.], &text, ink);
}

fn compass(p: &mut Paint<'_, '_>, lay: &Lay) {
    let [x, y, w, h] = lay.r;
    let at = [x + w - 30., y + h - 34.];
    dot(p, at, 17., 0xc00a090f);
    ring(p, at, 17., RIM);
    let ink = title(15., IVORY);
    let n = p.wide("N", ink);
    p.say([at[0] - n / 2., at[1] - 7., n + 1., 18.], "N", ink);
    diamond(p, [at[0], at[1] - 12.], 3., GARNET);
}

fn buttons(p: &mut Paint<'_, '_>, lay: &Lay) {
    let [x, y, w, _] = lay.r;
    let (near, far) = super::ends(&lay.frame, lay.view);
    let at = x + w - 46.;
    for (k, (n, sign, off)) in [
        (
            NEARER,
            Sign::Plus,
            near.then_some("This is the closest look."),
        ),
        (
            FARTHER,
            Sign::Minus,
            far.then_some("Everything you have seen is in view."),
        ),
        (CENTRE, Sign::Person, None),
    ]
    .into_iter()
    .enumerate()
    {
        let r = [at, y + 12. + 42. * k as f32, 34., 34.];
        p.fill(r, 0xc00a090f);
        p.square(r, Id::Button(Button::Other(n)), sign, false, off);
    }
}

fn clash(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Where a name so wide stands beside its sign: below, else above, else at a
/// side. Never over another name and never over another sign.
fn beside(at: [f32; 2], w: f32, area: Rect, taken: &[Rect], signs: &[[f32; 2]]) -> Option<Rect> {
    let ([x, y], [rx, ry, rw, rh]) = (at, area);
    let places = [
        [x - w / 2., y + 12., w, 19.],
        [x - w / 2., y - 31., w, 19.],
        [x + 13., y - 9.5, w, 19.],
        [x - 13. - w, y - 9.5, w, 19.],
    ];
    places.into_iter().find(|&r| {
        let inside = r[0] >= rx && r[0] + w <= rx + rw && r[1] >= ry && r[1] + 19. <= ry + rh;
        let over = |q: &[f32; 2]| *q != at && clash([q[0] - 10., q[1] - 10., 20., 20.], r);
        inside && !taken.iter().any(|&t| clash(t, r)) && !signs.iter().any(over)
    })
}

/// Names beside the signs, the more important first.
fn names(p: &mut Paint<'_, '_>, lay: &Lay, spots: &[Place], points: &[(usize, [f32; 2])]) {
    let ink = plain(14., IVORY);
    let mut taken: Vec<Rect> = vec![];
    let signs: Vec<_> = points.iter().map(|q| q.1).collect();
    for &(i, at) in points {
        let s = &spots[i];
        if matches!(s.sign, Kind_::Member | Kind_::Foe | Kind_::Unseen) && !s.goal {
            continue;
        }
        let w = p.wide(&s.name, ink).min(220.) + 8.;
        let Some(r) = beside(at, w, lay.r, &taken, &signs) else {
            continue;
        };
        taken.push(r);
        p.fill(r, 0xb40a090f);
        p.say([r[0] + 4., r[1], w - 7., 19.], &s.name, ink);
    }
}

pub(super) fn show(g: &Gate, p: &mut Paint<'_, '_>, r: Rect) {
    let now = p.now;
    let motion = p.ui.motion;
    let origin = p.c.at(r[0], r[1]);
    let unit = p.c.unit();
    let pointer = p.pointer();
    let pointer = p.c.at(pointer[0], pointer[1]);
    let alt = p.ui.gesture.mods.alt;
    let hot = p.ui.hot.map(|h| h.0);
    let m = &mut p.ui.screen.windows.map;
    (m.plan, m.origin, m.unit, m.pointer, m.alt) = (r, origin, unit, pointer, alt);
    m.hot = hot.and_then(|id| m.of(id));
    drag(p, g);

    p.put(r, surface(), Traits::LIFT | Traits::MENU);
    p.fill(r, GROUND);
    let frame = g.map_frame([r[2], r[3]]);
    let m = &mut p.ui.screen.windows.map;
    if let (Some(to), Some(view)) = (m.go.take(), m.view) {
        let target = frame.on(to, view.scale);
        m.glide = Some(Glide::new(view, target, now, motion));
        m.view = Some(target);
    }
    let ready = m.sheet.ready.take();
    let Some(view) = m.seen(now) else {
        p.nothing(r, "The map is being drawn.");
        return;
    };
    if let Some((key, size, bytes)) = ready {
        p.c.map_upload(key, size, bytes);
    }
    let lay = Lay { g, r, frame, view };
    p.within(
        Scope {
            clip: Some(r),
            ..Scope::default()
        },
        |p| body(p, &lay),
    );
    let border = crate::gate::ui::look::hue::RIM;
    p.border(r, border);
    scale_bar(p, &lay);
    compass(p, &lay);
    buttons(p, &lay);
    if p.ui.screen.windows.map.setting {
        let ink = strong(16., AMBER);
        let text = "Click a place for the mark";
        let w = p.wide(text, ink) + 24.;
        let at = [r[0] + (r[2] - w) / 2., r[1] + 12., w, 30.];
        p.fill(at, 0xe60a090f);
        p.border(at, AMBER);
        p.say([at[0] + 12., at[1], w - 23., 30.], text, ink);
    }
}

fn body(p: &mut Paint<'_, '_>, lay: &Lay) {
    let g = lay.g;
    let m = &mut p.ui.screen.windows.map;
    let kept = m.sheet.kept.map(|k| k.0);
    if let Some(key) = kept {
        let whole = g.map_whole(lay.frame.size);
        let [x, y, w, h] = lay.view.picture(&lay.frame, &whole);
        if !p.c.map_sheet(key, [lay.r[0] + x, lay.r[1] + y, w, h]) {
            p.ui.screen.windows.map.sheet.kept = None;
        }
    } else {
        p.nothing(lay.r, "The map is being drawn.");
    }
    // Lists are taken out, so that drawing may borrow the screen.
    let m = &mut p.ui.screen.windows.map;
    let spots = std::mem::take(&mut m.spots);
    let doors = std::mem::take(&mut m.doors);
    let way = std::mem::take(&mut m.way);
    let (no_names, no_signs, hot) = (m.no_names, m.no_signs, m.hot);
    let chosen = m.chosen.clone();

    for d in &doors {
        let (a, b) = (lay.point(d.from), lay.point(d.to));
        let ink = if d.easy { IVORY } else { RED };
        line(p, a, b, ink);
        line(p, [a[0], a[1] + 1.], [b[0], b[1] + 1.], ink);
        if !d.easy {
            let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
            dot(p, mid, 8., 0xe60a090f);
            small(p, Sign::Lock, mid, 12., RED);
        }
    }
    let hero = g.units.first().map(|u| u.at);
    if let (Some(w), Some(hero)) = (g.walk.as_ref().filter(|w| w.who == 0), hero) {
        let points: Vec<_> = std::iter::once(hero)
            .chain(w.route.iter().copied())
            .map(|q| lay.point(q))
            .collect();
        dotted(p, &points, 9., 2., MINT);
    }
    if let (Some((_, way)), Some(hero)) = (&way, hero) {
        let points: Vec<_> = std::iter::once(hero)
            .chain(way.iter().copied())
            .map(|q| lay.point(q))
            .collect();
        dotted(p, &points, 10., 1.6, IVORY);
    }
    if let Some((at, end)) = g.hud.ping
        && g.hud.views.elapsed < end
    {
        let at = lay.point(at);
        let grow = ((end - g.hud.views.elapsed) / 52 % 12) as f32;
        ring(p, at, 9., crate::gate::ui::look::hue::SILVER);
        ring(p, at, 10. + grow, MINT);
    }
    let dir = g.units.first().map_or([0., -1.], |u| {
        let [x, y] = [u.condition.facing[0], u.condition.facing[1]];
        let long = x.hypot(y).max(0.01);
        [x / long, -y / long]
    });
    let mut points = vec![];
    for (i, s) in spots.iter().enumerate().take(usize::from(MOST_SIGNS)) {
        let at = lay.point(s.at);
        if !lay.within(at, 0.) || no_signs && s.mark.is_some() {
            continue;
        }
        points.push((i, at));
    }
    // The goal last, so that it lies on top, then the group.
    points.sort_by_key(|&(i, _)| (spots[i].goal, spots[i].sign == Kind_::Member));
    // Nobody can see or hit a sign under his own: it steps aside.
    let own = points.iter().find(|q| is_hero(&spots[q.0])).map(|q| q.1);
    if let Some(own) = own {
        for (i, at) in &mut points {
            let by = [at[0] - own[0], at[1] - own[1]];
            let far = by[0].hypot(by[1]);
            if !is_hero(&spots[*i]) && far < ASIDE {
                let by = if far < 1. {
                    [1., 0.]
                } else {
                    by.map(|v| v / far)
                };
                *at = [own[0] + by[0] * ASIDE, own[1] + by[1] * ASIDE];
            }
        }
    }
    let marked = g.marked_foe();
    for &(i, at) in &points {
        let s = &spots[i];
        marker(p, s, at, s.mark, dir);
        if s.locked {
            dot(p, [at[0] + 8., at[1] - 8.], 6., 0xff0a090f);
            small(p, Sign::Lock, [at[0] + 8., at[1] - 8.], 9., RED);
        }
        let foe = matches!(s.action, Some(Action::Target(n)) if Some(n) == marked);
        if foe && s.sign == Kind_::Foe {
            ring(p, at, 11., RED);
        }
        let id = Id::Button(Button::Other(MARKERS + i as u16));
        let lit = hot == Some(i) || matches!(&chosen, Some(Which::Spot(k)) if *k == key(s));
        if lit {
            ring(p, at, 13., IVORY);
        }
        let box_ = [at[0] - 13., at[1] - 13., 26., 26.];
        p.put(box_, id, Traits::TIP | Traits::MENU | Traits::LIFT);
    }
    if let Some(Which::Ground(at)) = &chosen {
        let at = lay.point(*at);
        ring(p, at, 8., IVORY);
        dot(p, at, 2., IVORY);
    }
    // The goal keeps its sign on the rim when it is outside.
    let goal = p.ui.screen.windows.map.goal.as_ref().and_then(|g| g.at);
    if let Some(at) = goal {
        let q = lay.view.project(&lay.frame, [at[0], at[1]]);
        if let Some((q, _)) = crate::gate::story::view::rim(&lay.frame, q, 20.) {
            let at = [lay.r[0] + q[0], lay.r[1] + q[1]];
            diamond(p, at, 9., IVORY);
            diamond(p, at, 7., GARNET);
        }
    }
    if !no_names {
        let mut order = points.clone();
        order.sort_by_key(|&(i, _)| !spots[i].goal);
        names(p, lay, &spots, &order);
    }
    let m = &mut p.ui.screen.windows.map;
    (m.spots, m.doors, m.way) = (spots, doors, way);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_never_covers_another_name_or_sign() {
        let area = [0., 0., 400., 300.];
        let (me, below) = ([200., 150.], [200., 170.]);
        assert_eq!(beside(me, 80., area, &[], &[me]).unwrap()[1], 162.);
        let above = beside(me, 80., area, &[], &[me, below]).unwrap();
        assert_eq!(above[1], 119.);
        let side = beside(me, 80., area, &[above], &[me, below]).unwrap();
        assert_eq!(side[0], 213.);
        assert!(beside(me, 80., [180., 130., 40., 40.], &[], &[me]).is_none());
    }
}
