//! The small boxes over things and heads, and where they stand. Neighbours make
//! room for each other, and no box lies over a part of the screen. They are
//! drawn below the screen and are pressed like the thing they name.
use super::{
    super::{
        look::{Paint, hue::*, inner, sign::Sign, strong},
        screen::place::{Part, Screen},
        spot::{Point, Rect, within},
        window::Win,
    },
    names::Name,
    *,
};
use crate::gate::{canvas::Canvas, prague::Visit};

/// Between two boxes, and from a box to the head below it.
const GAP: f32 = 4.;
pub(super) const NOTCH: f32 = 7.;
/// A head above the picture is spoken of from here.
const EDGE: f32 = 8.;
pub(super) const HIGH: f32 = 28.;
/// Names further away than this from their thing say nothing any more.
const FAR: f32 = 190.;

/// A box that looks for its place.
#[derive(Clone, Debug, Default)]
pub(super) struct Wish {
    /// The point it speaks of. The box stands above it.
    pub head: Point,
    pub size: [f32; 2],
    /// Stays in the picture whatever happens.
    pub must: bool,
}

/// Finds a place for every box, the first ones first. None: there is no room,
/// or what it names lies below a part of the screen.
pub(super) fn spread(wishes: &[Wish], taken: &[Rect], room: Rect) -> Vec<Option<Rect>> {
    let mut placed: Vec<Rect> = Vec::with_capacity(wishes.len());
    wishes
        .iter()
        .map(|w| {
            let hidden = taken.iter().any(|r| within(*r, w.head)) || !within(room, w.head);
            if hidden && !w.must {
                return None;
            }
            let r = nearest(w, &placed, taken, room)
                .or_else(|| w.must.then(|| kept(above(w, [0.; 2]), room)))?;
            placed.push(r);
            Some(r)
        })
        .collect()
}
fn above(w: &Wish, [dx, dy]: Point) -> Rect {
    let [x, y] = w.head;
    let [wide, high] = w.size;
    [x - wide / 2. + dx, y - NOTCH - high + dy, wide, high]
}
/// The free place with the shortest way from the usual one.
fn nearest(w: &Wish, placed: &[Rect], taken: &[Rect], room: Rect) -> Option<Rect> {
    let mut best: Option<(f32, Rect)> = None;
    let mut offer = |dx: f32, dy: f32| {
        // Upwards is better than sideways, and below lies the figure.
        let price = dx.abs() + dy.abs() * if dy > 0. { 2.5 } else { 0.9 };
        if price > FAR || best.is_some_and(|b| b.0 <= price) {
            return;
        }
        let r = above(w, [dx, dy]);
        let inside = r[0] >= room[0]
            && r[1] >= room[1]
            && r[0] + r[2] <= room[0] + room[2]
            && r[1] + r[3] <= room[1] + room[3];
        if inside && !placed.iter().chain(taken).any(|&o| meet(r, o)) {
            best = Some((price, r));
        }
    };
    offer(0., 0.);
    // Close to an edge the box stays whole.
    let free = above(w, [0.; 2]);
    let edge = kept(free, room);
    offer(edge[0] - free[0], edge[1] - free[1]);
    // The places that just touch one of the others are enough to look at.
    for o in placed.iter().chain(taken) {
        let up = o[1] - GAP - (free[1] + free[3]);
        let down = o[1] + o[3] + GAP - free[1];
        let left = o[0] - GAP - (free[0] + free[2]);
        let right = o[0] + o[2] + GAP - free[0];
        for (dx, dy) in [(0., up), (0., down), (left, 0.), (right, 0.)] {
            offer(dx, dy);
        }
        for q in placed {
            let over = q[1] - GAP - (free[1] + free[3]);
            offer(left, over);
            offer(right, over);
        }
    }
    best.map(|b| b.1)
}
fn meet(a: Rect, b: Rect) -> bool {
    let room = GAP - 0.5;
    a[0] < b[0] + b[2] + room
        && b[0] < a[0] + a[2] + room
        && a[1] < b[1] + b[3] + room
        && b[1] < a[1] + a[3] + room
}
/// The same box inside the picture.
pub(super) fn kept([x, y, w, h]: Rect, [rx, ry, rw, rh]: Rect) -> Rect {
    [
        x.clamp(rx, (rx + rw - w).max(rx)),
        y.clamp(ry, (ry + rh - h).max(ry)),
        w,
        h,
    ]
}

/// The dark box with a small point down to what it names.
pub(super) fn sheet(p: &mut Paint<'_, '_>, r: Rect, head: Point, line: u32) {
    p.fall(r, &[(0., 0xe816131c), (1., 0xe80a080e)]);
    p.around(r, 0., 1., 0xe005040a);
    p.border(r, line);
    let low = r[1] + r[3];
    let foot = foot(r, head);
    if head[1] >= low && !gave_way(r, head) {
        let points = [
            p.c.at(foot - 5., low),
            p.c.at(foot + 5., low),
            p.c.at(foot, low + 5.),
        ];
        p.c.frame().polygon(&points, line);
    }
}

fn kept_in(head: Option<Point>, foot: Option<Point>) -> Option<Point> {
    match (head, foot.filter(|f| f[1] > 60.)) {
        (Some([x, y]), Some(_)) => Some([x, y.max(EDGE)]),
        (None, Some([x, _])) => Some([x, EDGE]),
        (head, None) => head,
    }
}

/// Where on its lower edge a box points down.
fn foot([x, _, w, _]: Rect, head: Point) -> f32 {
    head[0].clamp(x + 8., x + w - 8.)
}
fn gave_way(r: Rect, head: Point) -> bool {
    let away = head[1] - r[1] - r[3];
    away >= 0. && ((head[0] - foot(r, head)).abs() > 1. || away > 2.5 * NOTCH)
}
/// A thin line leads back from a box that had to give way.
fn lead_back(p: &mut Paint<'_, '_>, r: Rect, head: Point) {
    let (a, b) = (p.c.at(foot(r, head), r[1] + r[3]), p.c.at(head[0], head[1]));
    let hair = p.c.hair();
    p.c.frame().line(a, b, hair * 3., 1., 0x90050409);
    p.c.frame().line(a, b, hair, 1., 0xff8c8794);
}

/// Everything over things and heads in one picture. Gives back the rows of
/// signs, in real pixels, and whose they are.
pub(in crate::gate) fn show(
    g: &Gate,
    p: &mut Paint<'_, '_>,
    screen: &Screen,
) -> Vec<(Rect, usize)> {
    let mut rows = Vec::new();
    p.ui.screen.tags.clear();
    p.ui.screen.named = None;
    if g.hud.hidden || g.cinematic() || !matches!(g.panel, Panel::World | Panel::Context(..)) {
        return rows;
    }
    let unit = p.ui.unit;
    let taken: Vec<Rect> = Part::ALL
        .into_iter()
        // Words and questions come and go. Nothing jumps because of them.
        .filter(|&part| !matches!(part, Part::Word | Part::Choice))
        .filter(|&part| g.fills(part))
        .map(|part| unit.design_rect(screen.at(part).rect))
        .collect();
    let mut all = plates::figures(g, p);
    all.extend(things(g, p));
    all.sort_by_key(|b| b.rank);
    let wishes: Vec<Wish> = all.iter().map(|b| b.wish.clone()).collect();
    let pixels = g.layout().pixels;
    let [w, h] = unit.design([pixels.0 as f32, pixels.1 as f32]);
    let places = spread(&wishes, &taken, [6., 6., w - 12., h - 12.]);
    let mut boxes = std::mem::take(&mut p.ui.screen.tags);
    boxes.clear();
    // The lines lie below every box, none is crossed out.
    for (b, r) in all.iter().zip(&places) {
        let plate = matches!(&b.what, What::Figure(f) if !f.boxed(p));
        let lies = |r: Rect| p.ui.windows.over(r, 0.1, p.now, p.ui.motion) > 0.;
        if let Some(r) = r.filter(|&r| !plate && gave_way(r, b.wish.head) && !lies(r)) {
            lead_back(p, r, b.wish.head);
        }
    }
    for (b, r) in all.into_iter().zip(places) {
        let Some(r) = r else { continue };
        // Half a name would look out from under a window.
        let shown = match b.what {
            What::Figure(_) => 1.,
            _ => 1. - p.ui.windows.over(r, 0.1, p.now, p.ui.motion),
        };
        if shown <= 0. {
            continue;
        }
        if b.rank > 0 {
            boxes.push(r);
        }
        let does = b.does;
        if let Some(does) = does {
            let area = p.c.area(r);
            p.c.regions.push((area, does));
        }
        match &b.what {
            What::Thing(t) => {
                if let (Some(_), Some(Action::Site(i))) = (&t.key, does) {
                    p.ui.screen.named = Some(i);
                }
                p.faded(shown, |p| t.draw(p, r, b.wish.head));
            }
            What::Figure(f) => {
                if let Some(row) = f.draw(g, p, r, b.wish.head) {
                    let area = p.c.area(row);
                    if let Some(does) = plates::press(g, f.i) {
                        p.c.regions.push((area, does));
                    }
                    rows.push((area, f.i));
                }
            }
            What::Said(line) => {
                p.faded(shown, |p| {
                    sheet(p, r, b.wish.head, 0xff8c3a4a);
                    let ink = super::super::look::lean(17., IVORY).center();
                    p.say(inner(r, 4.), line, ink);
                });
            }
        }
    }
    p.ui.screen.tags = boxes;
    rows
}

pub(super) struct Boxed {
    /// Smaller ones choose their place first.
    pub rank: u8,
    pub wish: Wish,
    /// What a press on it does.
    pub does: Option<Action>,
    pub what: What,
}
pub(super) enum What {
    Thing(Thing),
    Figure(Box<plates::Figure>),
    Said(String),
}

/// The name of a thing, with what is special about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Thing {
    sign: Option<Sign>,
    /// The key that uses it, while it is the nearest.
    key: Option<String>,
    text: String,
    state: Option<&'static str>,
    hot: bool,
}
impl Thing {
    fn wide(&self, p: &Paint<'_, '_>) -> f32 {
        let ink = strong(16., IVORY);
        let sign = if self.sign.is_some() { 21. } else { 0. };
        let key = (self.key.as_ref()).map_or(0., |k| p.wide(k, strong(14., IVORY)) + 20.);
        20. + sign
            + key
            + p.wide(&self.text, ink)
            + self
                .state
                .map_or(0., |s| p.wide(", ", ink) + p.wide(s, strong(16., LABEL)))
    }
    fn draw(&self, p: &mut Paint<'_, '_>, r: Rect, head: Point) {
        let quiet = self.state == Some("Empty");
        let line = match (self.hot, quiet) {
            (true, _) => IVORY,
            (_, true) => 0xff55525f,
            _ => 0xff8c8794,
        };
        sheet(p, r, head, line);
        let [x, y, w, h] = r;
        let ink = strong(16., if quiet { LABEL } else { IVORY });
        let mut from = x + 10.;
        if let Some(key) = &self.key {
            from += p.cap(from, y + h / 2., key) + 6.;
        }
        if let Some(sign) = self.sign {
            p.c.sign(sign, [from, y + (h - 16.) / 2., 16., 16.], ink.color);
            from += 21.;
        }
        let state = self.state.map(str::to_lowercase).unwrap_or_default();
        let mut parts = vec![(self.text.as_str(), ink)];
        if !state.is_empty() {
            parts.push((", ", ink));
            parts.push((&state, strong(16., LABEL)));
        }
        p.mixed([from, y, x + w - 6. - from, h], &parts);
    }
}

/// Names of things and bodies while the names are on, of the thing under the
/// pointer, and of the nearest one that can be used.
fn things(g: &Gate, p: &Paint<'_, '_>) -> Vec<Boxed> {
    let calm = matches!(g.phase, Phase::Explore | Phase::Player) && g.reload.is_none();
    if !calm {
        return Vec::new();
    }
    let hot = g.hud.world.aim.as_deref().map(|a| a.on);
    // What the window shows the inside of is not closed.
    let looks_in = p.ui.windows.open(Win::Loot);
    let near = (g.phase == Phase::Explore).then(|| g.nearby()).flatten();
    let mut names: Vec<Name> = g.hud.world.names.clone();
    names.retain(|n| match n.on {
        Target::Thing(i) => i < g.sites.len(),
        // The living have a plate of their own.
        Target::Foe(i) => g.units.get(i).is_some_and(|u| !u.alive()),
        _ => false,
    });
    let single = near.into_iter().chain(match hot {
        Some(Target::Thing(i)) => Some(i),
        _ => None,
    });
    for i in single {
        if names.iter().all(|n| n.on != Target::Thing(i)) && i < g.sites.len() {
            names.push(g.thing_name(i));
        }
    }
    let boxed = |n: Name| {
        let (does, mut top) = match n.on {
            Target::Thing(i) => (Action::Site(i), g.site_head(i)),
            Target::Foe(i) => (Action::Target(i), n.at),
            _ => return None,
        };
        if matches!(n.on, Target::Foe(_)) {
            top[2] += 24.;
        }
        let hot = hot == Some(n.on);
        let nearest = near.is_some_and(|i| n.on == Target::Thing(i));
        let t = Thing {
            sign: match n.on {
                Target::Thing(i) => g.site_sign(i, n.state),
                _ => None,
            },
            key: nearest.then(|| g.keys.hint(Bind::Slot12)),
            text: n.text,
            state: n.state.filter(|s| !(looks_in && *s == "Closed")),
            hot,
        };
        Some(Boxed {
            rank: match (hot, nearest) {
                (true, _) => 1,
                (_, true) => 2,
                _ => 5,
            },
            wish: Wish {
                head: g.head_on_screen(p, top, n.at)?,
                size: [t.wide(p).min(360.), HIGH],
                must: false,
            },
            does: Some(does),
            what: What::Thing(t),
        })
    };
    names.into_iter().filter_map(boxed).collect()
}

impl Gate {
    /// Whether this part can lie over the world now. Between fights nothing
    /// stands at the upper edge, and whoever is seen there has a name.
    pub(in crate::gate::ui) fn fills(&self, part: Part) -> bool {
        let fight = matches!(part, Part::Turns | Part::Target);
        self.settings.screen.shows(part) && !(fight && self.phase == Phase::Explore)
    }
    /// A place of the world in units of the interface.
    pub(super) fn on_screen(&self, p: &Paint<'_, '_>, at: Pos) -> Option<Point> {
        let (x, y) = self.hud.views.spot(at)?;
        let old = self.layout().scale;
        Some(p.ui.unit.design([x * old, y * old]))
    }
    /// The same for a head. One above the picture stays at the upper edge as
    /// long as the figure is in the picture.
    pub(super) fn head_on_screen(&self, p: &Paint<'_, '_>, top: Pos, foot: Pos) -> Option<Point> {
        kept_in(self.on_screen(p, top), self.on_screen(p, foot))
    }
    /// The name of one thing, without the held key.
    fn thing_name(&self, i: usize) -> Name {
        Name {
            on: Target::Thing(i),
            at: self.sites[i].at,
            text: self.sites[i].name.into(),
            state: self.thing_state(i),
        }
    }
    /// Over the thing, where its name begins.
    fn site_head(&self, i: usize) -> Pos {
        let s = &self.sites[i];
        let pickup =
            (self.map.pickups.get(&s.key)).filter(|_| s.kind == SiteKind::Loot || s.container);
        let mut at = pickup.map_or(s.at, |p| p.target);
        at[2] += match s.kind {
            _ if pickup.is_some() && s.container => 44.,
            _ if pickup.is_some() => 14.,
            SiteKind::Prague(Visit::Door(_)) => 148.,
            SiteKind::Prague(Visit::Sword) => 95.,
            SiteKind::Prague(_) => 140.,
            _ => 45.,
        };
        at
    }
    fn site_sign(&self, i: usize, state: Option<&str>) -> Option<Sign> {
        let s = &self.sites[i];
        if state == Some("Locked") {
            return Some(Sign::Lock);
        }
        match s.kind {
            _ if s.container => Some(Sign::Chest),
            SiteKind::Loot | SiteKind::Dropped => Some(Sign::Bag),
            SiteKind::Prague(Visit::Door(_)) => Some(Sign::Door),
            SiteKind::Prague(Visit::Hunt(_) | Visit::Vessel | Visit::Sire) => Some(Sign::Blood),
            _ => None,
        }
    }
    /// The places in the world that answer the pointer, without any drawing.
    pub(in crate::gate) fn site_zones(&self, c: &mut Canvas) {
        let v = &self.hud.views;
        for (i, s) in self.sites.iter().enumerate() {
            if v.near.get(i) != Some(&true) {
                continue;
            }
            let pickup =
                (self.map.pickups.get(&s.key)).filter(|_| s.kind == SiteKind::Loot || s.container);
            let person = matches!(s.kind, SiteKind::Prague(k)
                if !matches!(k, Visit::Door(_) | Visit::Sword));
            let at = match pickup {
                Some(p) => p.target,
                None if s.kind == SiteKind::Dropped => s.at,
                None => self.site_head(i),
            };
            let Some((x, y)) = v.screen(at) else { continue };
            if person && let Some((_, foot)) = v.screen(s.at) {
                self.wards(c, s.key, (x, y), 100);
                c.zone(figure_box([x, y], foot), Action::Site(i));
                continue;
            }
            self.wards(c, s.key, (x, y), 100);
            let r = match pickup {
                Some(_) if !s.container => [x - 17, y - 17, 34, 34],
                Some(_) => [x - 28, y - 28, 56, 56],
                None => [x - 24, y - 24, 48, 48],
            };
            c.zone(r, Action::Site(i));
        }
    }
}

/// Where a person answers the pointer: as tall as the figure is seen, and
/// never too small to hit.
fn figure_box([x, y]: [i32; 2], foot: i32) -> [i32; 4] {
    let high = (foot - y).clamp(26, 260) + 8;
    let wide = (high * 2 / 5).max(22);
    [x - wide / 2, y - 4, wide, high]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_answers_from_head_to_foot_near_and_far() {
        let [x, y, w, h] = figure_box([500, 300], 480);
        assert!(y <= 300 && y + h >= 480 && x <= 470 && x + w >= 530);
        // Far away the figure is small, the target is not.
        let [_, _, w, h] = figure_box([500, 300], 306);
        assert!(w >= 22 && h >= 30);
    }

    fn wish(x: f32, y: f32) -> Wish {
        Wish {
            head: [x, y],
            size: [100., 28.],
            must: false,
        }
    }
    const ROOM: Rect = [0., 0., 1000., 600.];

    #[test]
    fn neighbours_make_room_and_stay_near() {
        let crowd: Vec<_> = (0..6).map(|n| wish(400. + 24. * n as f32, 300.)).collect();
        let places = spread(&crowd, &[], ROOM);
        for (n, r) in places.iter().enumerate() {
            let r = r.expect("six fit");
            for o in places[..n].iter().flatten() {
                assert!(!meet(r, *o), "{n}: {r:?} over {o:?}");
            }
            let middle = r[0] + r[2] / 2.;
            assert!((middle - crowd[n].head[0]).abs() < FAR, "{n}");
        }
        // The first one stands where it wants to.
        assert_eq!(places[0], Some(above(&crowd[0], [0.; 2])));
    }

    #[test]
    fn a_figure_with_its_head_above_the_picture_has_a_name() {
        assert_eq!(kept_in(Some([5., -90.]), Some([5., 91.])), Some([5., EDGE]));
        assert_eq!(kept_in(Some([5., 40.]), Some([5., 200.])), Some([5., 40.]));
        // Of somebody outside the picture nothing is said.
        assert_eq!(kept_in(Some([5., -90.]), Some([5., 4.])), Some([5., -90.]));
    }

    #[test]
    fn a_name_at_the_edge_stays_whole() {
        let [_, y, _, _] = spread(&[wish(500., 10.)], &[], ROOM)[0].expect("the head is seen");
        assert_eq!(y, 0.);
        let [x, _, w, _] = spread(&[wish(980., 300.)], &[], ROOM)[0].unwrap();
        assert_eq!(x + w, 1000.);
    }

    #[test]
    fn a_line_leads_back_only_from_a_box_that_gave_way() {
        let r = [100., 100., 100., 28.];
        assert!(!gave_way(r, [150., 135.]));
        assert!(gave_way(r, [150., 190.]) && gave_way(r, [250., 135.]));
        // Pushed down over the figure itself there is nothing to lead to.
        assert!(!gave_way(r, [150., 110.]));
    }

    #[test]
    fn nothing_lies_over_a_part_of_the_screen() {
        let part = [350., 200., 200., 100.];
        // The thing is seen, its usual place is covered.
        let r = spread(&[wish(400., 310.)], &[part], ROOM)[0].unwrap();
        assert!(!meet(r, part), "{r:?}");
        // The thing itself lies below the part.
        assert_eq!(spread(&[wish(400., 250.)], &[part], ROOM)[0], None);
        // At the edge the plate of the marked foe stays in the picture.
        let must = Wish {
            must: true,
            ..wish(990., 4.)
        };
        let [x, y, w, h] = spread(&[must], &[], ROOM)[0].unwrap();
        assert!(x >= 0. && y >= 0. && x + w <= 1000. && y + h <= 600.);
    }
}
