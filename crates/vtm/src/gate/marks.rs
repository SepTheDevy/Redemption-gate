//! Labels, damage cues and path preview. Everything here is projected through
//! the active lens. The label collision search never changes an actor's hit box.
use super::{canvas::*, *};
use render::ui2d::Bend;

/// A fighter's plan and the opening left by spending it are different.
/// In particular a full defense stays live after its owner has acted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stance {
    Power(discipline::Gift),
    Attack,
    Circle,
    Guard,
    Earth,
    Mend,
    Rise,
    Open,
    Hold,
    Exit,
    Pin,
    Shield,
    Block,
    Fall,
    Flee,
    Yield,
    Wild,
}

impl Gate {
    pub(super) fn stance(&self, i: usize) -> Option<Stance> {
        let u = &self.units[i];
        if i < self.team() || !u.engaged || !u.alive() || self.round == 0 {
            return None;
        }
        let exit = u.condition.post.is_some_and(|p| p.exit);
        let job = self.job(i);
        let hold = match job {
            Some(pack::Job::Shield) => Stance::Shield,
            Some(pack::Job::Block) => Stance::Block,
            _ if exit => Stance::Exit,
            _ => Stance::Hold,
        };
        Some(if self.holds_door(i) {
            hold
        } else if let Some(d) = u.condition.full_guard
            && self.defending(HERO, i, d).defense_pool(d) > 0
            && u.condition.dazed != self.round
            && !u.condition.prone
            && !self.bound(i)
        {
            Stance::Guard
        } else if u.acted {
            Stance::Open
        } else if let Some(way) = self.giving_way(i) {
            if way == nerve::Way::Yield {
                Stance::Yield
            } else {
                Stance::Flee
            }
        } else if self.bound(i) {
            Stance::Attack
        } else if u.wild().rage > 0 {
            Stance::Wild
        } else if let Some(g) = self.ready_gift(i) {
            Stance::Power(g)
        } else if self.finds_its_feet(i) {
            Stance::Rise
        } else {
            match u.condition.intent {
                Intent::Press if job == Some(pack::Job::Pin) => Stance::Pin,
                Intent::Guard if job == Some(pack::Job::Retreat) => Stance::Fall,
                Intent::Press => Stance::Attack,
                Intent::Circle => Stance::Circle,
                Intent::Earth => Stance::Earth,
                Intent::Guard => Stance::Guard,
                Intent::Mend => Stance::Mend,
                Intent::Hold => hold,
                Intent::Flee => Stance::Flee,
            }
        })
    }
}

impl Stance {
    pub(super) fn colour(self) -> u32 {
        match self {
            Self::Attack | Self::Pin | Self::Wild => RED,
            Self::Earth | Self::Power(_) => 0xffb594ff,
            Self::Guard => MINT,
            Self::Mend => 0xffff718e,
            Self::Circle => AMBER,
            Self::Hold | Self::Exit | Self::Shield | Self::Block => 0xff8fb7e8,
            Self::Rise | Self::Open | Self::Fall | Self::Flee => SILVER,
            Self::Yield => IVORY,
        }
    }

    pub(super) fn hint(self) -> &'static str {
        match self {
            Self::Power(g) => g.label(),
            Self::Attack => "Pressing the attack",
            Self::Circle => "Circling   /   No attack",
            Self::Earth => "Strength of the Earth   /   Self   /   1 blood",
            Self::Guard => "Full defense",
            Self::Hold => "Holding the doorway   /   No attack",
            Self::Exit => "Blocking the way out   /   No attack",
            Self::Pin => "Reaching for its target",
            Self::Shield => "Shielding its master",
            Self::Block => "Keeping help away",
            Self::Fall => "Falling back   /   No attack",
            Self::Flee => "Running for its life   /   No attack",
            Self::Yield => "Giving up   /   No attack",
            Self::Wild => "Gone wild   /   No guard",
            Self::Mend => "Blood healing   /   Guard",
            Self::Rise => "Finding its feet   /   No attack",
            Self::Open => "Open   /   Action spent",
        }
    }

    /// Hand-drawn at HUD scale so the tiny silhouettes remain distinct
    /// without relying on colour, labels or downscaled equipment paintings.
    pub(super) fn draw(self, c: &mut Canvas, (x, y): Point) {
        let ink = self.colour();
        c.disc(x, y, 11, 0xf4090810);
        c.ring(x, y, 10, faded(ink, 0.76));
        let pen = |c: &mut Canvas, points: &[(i32, i32)]| {
            for pair in points.windows(2) {
                let [(a, b), (m, n)] = [pair[0], pair[1]];
                c.line((x + a, y + b), (x + m, y + n), ink);
            }
        };
        match self {
            Self::Guard => {
                pen(
                    c,
                    &[
                        (-6, -4),
                        (0, -6),
                        (6, -4),
                        (5, 2),
                        (0, 7),
                        (-5, 2),
                        (-6, -4),
                    ],
                );
                pen(c, &[(-4, -3), (0, -4), (0, 4), (-3, 1), (-4, -3)]);
                c.rect([x - 3, y - 3, 3, 5], ink);
            }
            Self::Power(g) => {
                c.icon(g.icon(), [x - 8, y - 8, 16, 16], 1.45);
                c.ring(x, y, 10, ink);
            }
            Self::Earth => {
                pen(c, &[(0, -7), (6, 3), (-6, 3), (0, -7)]);
                pen(c, &[(-6, 0), (6, 0)]);
            }
            Self::Attack => {
                pen(c, &[(-3, 1), (3, -5), (6, -6), (5, -3), (-1, 3)]);
                pen(c, &[(-5, -1), (1, 5)]);
                pen(c, &[(-5, 5), (5, -5)]);
                c.diamond(x - 5, y + 5, 1, ink);
            }
            Self::Circle => {
                pen(
                    c,
                    &[
                        (-6, 1),
                        (-5, -3),
                        (-1, -6),
                        (3, -5),
                        (6, -1),
                        (5, 3),
                        (1, 6),
                        (-3, 5),
                    ],
                );
                pen(c, &[(-7, -3), (-6, 2), (-2, -1)]);
                c.diamond(x + 1, y, 2, ink);
            }
            Self::Hold | Self::Exit => {
                pen(c, &[(-5, 7), (-5, -6), (5, -6), (5, 7)]);
                pen(c, &[(-7, 7), (-3, 7)]);
                pen(c, &[(3, 7), (7, 7)]);
                c.diamond(x, y + 1, 2, ink);
            }
            // Two hands closing in.
            Self::Pin => {
                pen(c, &[(-8, 0), (-3, 0)]);
                pen(c, &[(-5, -3), (-2, 0), (-5, 3)]);
                pen(c, &[(8, 0), (3, 0)]);
                pen(c, &[(5, -3), (2, 0), (5, 3)]);
            }
            // An arm over somebody.
            Self::Shield => {
                pen(c, &[(-7, -1), (-5, -5), (0, -7), (5, -5), (7, -1)]);
                c.diamond(x, y + 2, 3, ink);
                pen(c, &[(-4, 7), (4, 7)]);
            }
            // A barred way.
            Self::Block => {
                pen(c, &[(-6, -6), (-6, 6)]);
                pen(c, &[(6, -6), (6, 6)]);
                pen(c, &[(-6, -3), (6, 3)]);
                pen(c, &[(-6, 3), (6, -3)]);
            }
            Self::Fall => {
                pen(c, &[(6, 0), (-5, 0)]);
                pen(c, &[(-1, -5), (-6, 0), (-1, 5)]);
            }
            // Two strokes away from the fight.
            Self::Flee => {
                pen(c, &[(-1, -5), (-6, 0), (-1, 5)]);
                pen(c, &[(5, -5), (0, 0), (5, 5)]);
            }
            // A white flag.
            Self::Yield => {
                pen(c, &[(-4, 7), (-4, -7)]);
                pen(c, &[(-4, -6), (6, -5), (3, -2), (6, 1), (-4, 1)]);
            }
            // Three claw marks.
            Self::Wild => {
                pen(c, &[(-4, -6), (-7, 5)]);
                pen(c, &[(1, -7), (-2, 6)]);
                pen(c, &[(6, -6), (3, 5)]);
            }
            Self::Mend => {
                c.drop(x, y - 6, y + 2, 4, ink);
                c.line((x - 2, y + 2), (x - 1, y + 4), IVORY);
            }
            Self::Rise => {
                pen(c, &[(0, 3), (0, -6)]);
                pen(c, &[(-4, -2), (0, -6), (4, -2)]);
                pen(c, &[(-6, 6), (6, 6)]);
            }
            Self::Open => {
                pen(c, &[(-3, -5), (-7, 0), (-3, 5)]);
                pen(c, &[(3, -5), (7, 0), (3, 5)]);
                c.diamond(x, y, 2, ink);
            }
        }
    }
}

fn faded(colour: u32, amount: f32) -> u32 {
    let a = ((colour >> 24) as f32 * amount.clamp(0., 1.)).round() as u32;
    (colour & 0x00ff_ffff) | (a << 24)
}

/// Fade the preview where the projection would appear to run over
/// Christof's cloak. Keep the destination visible.
fn beside((a, b): ((f32, f32), (f32, f32)), p: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (sx, sy) = (p.0 - a.0, p.1 - a.1);
    let d = dx * dx + dy * dy;
    let t = ((sx * dx + sy * dy) / d.max(1.)).clamp(0., 1.);
    let r = (d.sqrt() * 0.22).clamp(14., 55.);
    (((sx - t * dx).hypot(sy - t * dy) - r * 0.68) / (r * 0.7)).clamp(0., 1.)
}

impl Canvas<'_> {
    /// A thin line in the world, weaker where it would run over the player.
    fn hairline(&mut self, from: (impl Num, impl Num), to: (impl Num, impl Num), colour: u32) {
        let (from, to) = ((from.0.f(), from.1.f()), (to.0.f(), to.1.f()));
        let place = |c: &Self, (x, y): (f32, f32)| c.at(x + 0.5, y + 0.5);
        let width = self.unit().max(1.);
        let Some(figure) = self.path_fade else {
            let (a, b) = (place(self, from), place(self, to));
            self.frame().line(a, b, width, 1., colour);
            return;
        };
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = dx.hypot(dy);
        if long < 0.01 {
            return;
        }
        let steps = (long / 8.).ceil().min(200.) as usize;
        let (sx, sy) = (-dy / long * width * 0.5, dx / long * width * 0.5);
        let bends: Vec<_> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let p = (from.0 + dx * t, from.1 + dy * t);
                let [x, y] = place(self, p);
                Bend {
                    left: [x - sx, y - sy],
                    right: [x + sx, y + sy],
                    along: 0.,
                    colour: faded(colour, beside(figure, p)),
                }
            })
            .collect();
        self.frame().strip(None, &bends, None);
    }

    pub(super) fn etched(
        &mut self,
        from: (impl Num, impl Num),
        to: (impl Num, impl Num),
        colour: u32,
    ) {
        let below = |p: (f32, f32)| (p.0, p.1 + 1.);
        let (from, to) = ((from.0.f(), from.1.f()), (to.0.f(), to.1.f()));
        self.hairline(below(from), below(to), 0x8408060d);
        self.hairline(from, to, colour);
    }

    pub(super) fn health_strip(&mut self, [x, y, w, h]: Box2, f: Fighter, colour: u32) {
        let total = i32::from(f.health()).max(1);
        let left = i32::from(f.health().saturating_sub(f.wounds));
        self.rect([x, y, w, h], 0xff361625);
        self.rect([x, y, w * left / total, h], colour);
        if left > 0 {
            self.rect([x, y, w * left / total, 1], 0x64ffb7a5);
        }
        if (f.ghoul || f.vampire) && f.aggravated > 0 {
            let burned = w * i32::from(f.aggravated) / total;
            self.rect([x + w - burned, y + h - 2, burned, 2], 0xffe18238);
        }
        if w / total >= 5 {
            for j in 1..total {
                self.rect([x + w * j / total, y, 1, h], 0xcc130d18);
            }
        }
    }

    pub(super) fn initiative_coin(&mut self, at: Point, score: i16, edge: u32) {
        let (x, y) = at;
        self.disc(x, y, 11, 0xf0090910);
        self.ring(x, y, 10, edge);
        self.ring(x, y, 8, 0x53555363);
        self.center(x, y + 4, &score.to_string(), IVORY, SMALL);
    }
}

fn overlap([x, y, w, h]: Box2, [l, t, a, b]: Box2) -> i32 {
    ((x + w).min(l + a) - x.max(l)).max(0) * ((y + h).min(t + b) - y.max(t)).max(0)
}

fn padded([x, y, w, h]: Box2, d: i32) -> Box2 {
    [x - d, y - d, w + d * 2, h + d * 2]
}

/// Closest positions first. Sacrifice proximity before covering a face, another
/// label, or a button. Clamping covers cropped views and four-row layouts.
fn place(at: Point, size: Point, viewport: Point, avoid: &[Box2], bodies: &[Box2]) -> Box2 {
    let ((x, y), (w, h), (width, bottom)) = (at, size, viewport);
    let mut best = [0; 4];
    let mut cost = i64::MAX;
    let mid = x - w / 2;
    let base = (y - h - 17).clamp(8, (bottom - h).max(8));
    for offset in [0, -1, 1, -2, 2, -3, 3] {
        let top = (base + offset * (h + 7)).clamp(8, (bottom - h).max(8));
        // Snapping a whole label width at a time skips narrow gaps. The
        // nearest free interval on this row starts or ends at an obstacle.
        let edges = avoid
            .iter()
            .chain(bodies)
            .filter(|&&[_, b, _, d]| b < top + h + 5 && b + d > top - 5)
            .flat_map(|&[a, _, c, _]| [a - w - 5, a + c + 5]);
        for candidate in std::iter::once(mid).chain(edges) {
            let left = candidate.clamp(8, (width - w - 8).max(8));
            let dx = (left - mid).abs();
            let gap = (dx - w / 2).max(0);
            let distance = i64::from(dx + 2 * gap + 2 * (top - base).abs() + (top + h - y).max(0));
            if distance >= cost {
                continue;
            }
            let r = [left, top, w, h];
            let room = padded(r, 5);
            let area = |rects: &[Box2]| {
                rects
                    .iter()
                    .map(|&q| i64::from(overlap(room, q)))
                    .sum::<i64>()
            };
            let value = distance + area(bodies) * 14 + area(avoid) * 2000;
            if value < cost {
                cost = value;
                best = r;
                if cost == 0 {
                    return r;
                }
            }
        }
    }
    best
}

fn party_column(figure: i32, badge: i32, companions: usize) -> Box2 {
    [
        0,
        120,
        76 + 3 * badge,
        6 + figure + 72 + companions as i32 * (figure + 49),
    ]
}

struct Mark {
    actor: usize,
    head: Point,
    hot: bool,
    marked: bool,
    incoming: bool,
}

impl Gate {
    fn floor_arc(&self, c: &mut Canvas, at: Pos, radius: f32, ink: u32, focus: bool) {
        let v = &self.hud.views;
        let mut last = None;
        for k in 0..=64 {
            let (sn, cs) = (k as f32 * std::f32::consts::TAU / 64.).sin_cos();
            let step = k % 16;
            let p = v.spot([at[0] + radius * sn, at[1] + radius * cs, at[2] + 2.]);
            if let (Some(a), Some(b)) = (last, p) {
                if (4..=12).contains(&step) {
                    c.etched(a, b, ink);
                } else if focus {
                    c.hairline(a, b, faded(ink, 0.42));
                }
            }
            if focus
                && step == 0
                && k > 0
                && let Some((x, y)) = p
            {
                c.diamond(x, y, 3, INK);
                c.diamond(x, y, 2, ink);
            }
            last = p;
        }
    }

    pub(super) fn unit_marks(&self, c: &mut Canvas) {
        let v = &self.hud.views;
        let layout = self.layout();
        let width = layout.size.0 as i32;
        let ordinary = matches!(self.panel, Panel::World | Panel::Context(..))
            && self.phase != Phase::React
            && !self.following();
        let bottom = layout.dy + self.dock_top() - if ordinary { 64 } else { 10 };
        let mut avoid = vec![
            party_column(
                self.settings.figure_px,
                self.settings.badge_px,
                self.campaign.party.others.len(),
            ),
            [width - 235, 0, 235, 236],
        ];
        if let Some(card) = self.hud.power_card() {
            avoid.push(card);
        }
        if self.phase != Phase::Explore {
            let count = self.order.len() as i32 + i32::from(self.torch_slot().is_some());
            let half = (count * 33 + 12).max(127);
            avoid.push([width / 2 - half, 0, half * 2, 117]);
        } else if self.settings.objective {
            avoid.push([0, 0, 365, 109]);
        }
        if self.settings.log {
            let [x, y, w, h] = self.log_rect();
            avoid.push([x + layout.dx, y + layout.dy, w, h]);
        }
        let mut bodies = Vec::new();
        if !self.new_screen()
            && self.campaign.journey.room == prague::Room::Place(34)
            && !self.campaign.journey.story.chantry.erik
            && let Some((i, s)) = self.sites.iter().enumerate().find(|(_, s)| s.key == 37)
            && v.near.get(i).copied().unwrap_or(false)
        {
            self.floor_arc(c, s.at, 100., 0xffbba2ff, true);
            self.floor_arc(c, s.at, 89., 0x996949d7, false);
        }
        // Keep the ghoul's label clear of Anezka's face and raised torch.
        if let Some(a) = &self.ally {
            let [x, y, z] = a.at;
            if let (Some((l, t)), Some((r, b))) = (v.screen([x, y, z + 128.]), v.screen(a.at)) {
                bodies.push([
                    l.min(r) - 58,
                    t.min(b) - 18,
                    (l - r).abs() + 116,
                    (t - b).abs() + 34,
                ]);
            }
        }
        // The new screen draws its own marks, only the places are the same.
        let new = self.new_screen();
        let mut shown = Vec::new();
        let mut compact = Vec::new();
        let selected = self.marked_foe();
        for (i, u) in self.units.iter().enumerate() {
            if !u.alive() || !v.visible.get(i).copied().unwrap_or(false) {
                continue;
            }
            let mut top = u.at;
            top[2] += u.kind.height();
            let (Some((x, y)), Some((a, b))) = (v.screen(top), v.screen(u.at)) else {
                continue;
            };
            let r = [
                x.min(a) - 39,
                y.min(b) - 15,
                (x - a).abs() + 78,
                (y - b).abs() + 22,
            ];
            if new && i < self.team() {
                if let Some(person) = u.person.filter(|_| i > 0) {
                    c.zone(r, Action::Focus(person));
                }
                continue;
            }
            if i < self.team() {
                if self.hunted(i) {
                    self.floor_arc(c, u.at, 58., RED, true);
                    c.center(x, y - 26, "In danger", RED, BODY);
                }
                if i > 0 {
                    let person = u.person.unwrap();
                    let hot = c.zone(r, Action::Focus(person));
                    if hot || self.hud.labels {
                        c.center(x, y - 8, person.name(), MINT, BODY);
                        c.health_strip([x - 27, y, 54, 6], u.f, MINT);
                    }
                }

                // Leave room for his raised sword as well as his head.
                bodies.push(padded(r, ((b - y).abs() / 4).clamp(35, 86)));
                continue;
            }
            if !new && (self.hud.cones || self.rules.sneaking) && !u.engaged && !u.kind.neutral() {
                let mut last = None;
                for k in 0..=84 {
                    let (sn, cs) = (k as f32 * std::f32::consts::TAU / 84.).sin_cos();
                    let d = u.alert_range([sn, cs], self.rules.sneaking, self.silence());
                    let p = v.spot([u.at[0] + sn * d, u.at[1] + cs * d, u.at[2] + 2.]);
                    if let (Some(a), Some(b)) = (last, p) {
                        c.etched(a, b, if d > 230. { 0xf6ef7751 } else { 0xd7d4a774 });
                        if k % 4 == 0 {
                            c.hairline((r[0] + r[2] / 2, r[1] + r[3] - 7), b, 0x33b75540);
                        }
                    }
                    last = p;
                }
            }
            let hot = c.zone(r, Action::Target(i)) && self.phase != Phase::React;
            if new {
                continue;
            }
            let marked = selected == Some(i);
            let incoming = self.phase == Phase::React && self.current() == i;
            if u.condition.earth > 0 {
                self.floor_arc(c, u.at, 54., 0xffcaafff, true);
                c.center(
                    x,
                    y - 29,
                    &format!("Earth   {}", u.condition.earth),
                    0xffcfbaff,
                    BODY,
                );
            }
            bodies.push(padded(r, 6));
            if hot
                || marked
                || incoming
                || self.target_choice(i).is_some()
                || self.hud.labels
                || self.hud.high
                || self.hud.held
                || self.armed.is_some_and(|k| self.possible(k, i))
                || self.hud.cones
            {
                let ink = if hot {
                    IVORY
                } else if incoming {
                    0xffff676d
                } else if marked {
                    RED
                } else {
                    0xaace8793
                };
                let radius = match u.kind {
                    Kind::Rat | Kind::Leader => 30.,
                    Kind::WarGhoul => 55.,
                    _ => 40.,
                };
                self.floor_arc(c, u.at, radius, ink, hot || marked);
                if overlap(r, [0, 0, width, layout.size.1 as i32]) > 0 {
                    shown.push(Mark {
                        actor: i,
                        head: (x, y),
                        hot,
                        marked,
                        incoming,
                    });
                }
            } else if let Some(icon) = self.stance(i)
                && x >= 0
                && x < width
                && y >= 0
                && y < bottom
            {
                compact.push((i, (x, y), icon));
            }
        }
        shown.sort_by_key(|m| (!m.incoming, !m.marked, !m.hot));
        for m in shown {
            self.plate(c, m, (width, bottom), &mut avoid, &bodies);
        }
        // Keep the other enemies' intentions visible without giving each a
        // full nameplate. The initiative strip is always available if there
        // isn't room beside a crowded actor.
        for (i, head, icon) in compact {
            let r = place(head, (24, 24), (width, bottom), &avoid, &bodies);
            let at = (r[0] + 12, r[1] + 12);
            if (at.0 - head.0).abs() > 70
                || (at.1 - head.1).abs() > 80
                || avoid
                    .iter()
                    .chain(&bodies)
                    .any(|&q| overlap(padded(r, 2), q) > 0)
            {
                continue;
            }
            c.etched(at, (head.0, head.1 - 4), faded(icon.colour(), 0.62));
            icon.draw(c, at);
            c.zone(r, Action::Target(i));
            c.tooltip(
                r,
                self.units[i].name(),
                self.plan_text(i).into_iter().collect(),
            );
            avoid.push(r);
        }
        // The new screen says it in its own words over the same head.
        if !new {
            self.order_caption(c, (width, bottom), &avoid, &bodies);
        }
    }

    /// What the leader calls out, until its own turn has passed.
    fn order_caption(&self, c: &mut Canvas, viewport: Point, avoid: &[Box2], bodies: &[Box2]) {
        let Some((i, line)) = self.order_given() else {
            return;
        };
        let u = &self.units[i];
        if u.acted || !self.hud.views.visible.get(i).copied().unwrap_or(false) {
            return;
        }
        let mut top = u.at;
        top[2] += u.kind.height();
        let Some((x, y)) = self.hud.views.screen(top) else {
            return;
        };
        if x < 0 || x >= viewport.0 || y < 0 || y >= viewport.1 {
            return;
        }
        let line = format!("\"{line}\"");
        let size = (c.width(BODY, &line) + 18, 24);
        // The round and whose turn it is stand just below the order of turns.
        let mut taken = avoid.to_vec();
        taken.push([viewport.0 / 2 - 110, 100, 220, 32]);
        let r = place((x, y - 22), size, viewport, &taken, bodies);
        c.rect(r, 0xd8090810);
        c.center(r[0] + r[2] / 2, r[1] + 16, &line, IVORY, BODY);
    }

    /// The name on the plate, with what weakens this foe right now.
    pub(super) fn caption(&self, i: usize) -> String {
        let u = &self.units[i];
        let state = if self.bound(i) {
            "   Grappled"
        } else if self.round > 0 && u.condition.dazed >= self.round {
            "   Dazed"
        } else if u.condition.blinded > 0 {
            "   Blind"
        } else if u.condition.crippled > 0 {
            "   Limping"
        } else {
            ""
        };
        let down = match u.condition.grounded(self.round) {
            true if state.is_empty() => "   Prone",
            true => ", prone",
            false => "",
        };
        format!("{}{state}{down}", u.name())
    }

    fn plate(
        &self,
        c: &mut Canvas,
        m: Mark,
        viewport: Point,
        avoid: &mut Vec<Box2>,
        bodies: &[Box2],
    ) {
        let Mark {
            actor: i,
            head,
            hot,
            marked,
            incoming,
        } = m;
        let u = &self.units[i];

        let shot = if incoming {
            Some(self.incoming_name().into())
        } else if matches!(self.panel, Panel::Targeting(..)) {
            self.target_choice(i).map(|(attack, switching)| {
                if switching {
                    return "Switch aim".into();
                }
                let f = self.attack_profile(attack, i);
                format!(
                    "{}% hit    {:.1} m",
                    attack.hit_chance(f, self.profile(i)),
                    self.range(i) / METRE
                )
            })
        } else {
            self.armed
                .or_else(|| self.hud.held.then(|| self.primary()))
                .filter(|&k| self.possible(k, i))
                .map(|k| {
                    let f = self.attack_profile(k, i);
                    let chance = k.hit_chance(f, self.profile(i));
                    if self.phase == Phase::Explore {
                        let mode = if !u.spots(self.hero().at) {
                            "Ambush roll"
                        } else {
                            "In view"
                        };
                        format!("{mode}   /   {:.1} m", self.range(i) / METRE)
                    } else {
                        format!("{chance}% hit    {:.1} m", self.range(i) / METRE)
                    }
                })
        };

        let stance = self.stance(i);
        let sigil = if stance.is_some() { 23 } else { 0 };
        let effects = self.foe_effects(i);
        let status = if effects.is_empty() { 0 } else { 24 };
        let coin = if u.engaged && self.phase != Phase::Explore {
            26
        } else {
            0
        };
        let hp = format!(
            "{}/{}",
            u.f.health().saturating_sub(u.f.wounds),
            u.f.health()
        );
        let title = self.caption(i);
        let name_w = c.width(BODY, &title);
        let hp_w = c.width(SMALL, &hp);
        let w = (name_w + hp_w + coin + sigil + status + 26)
            .max(shot.as_ref().map_or(0, |t| c.width(BODY, t) + 16));
        let h = if shot.is_some() { 46 } else { 28 };
        let region = place(head, (w, h), viewport, avoid, bodies);
        let [x, y, _, _] = region;
        let hover = c.zone(region, Action::Target(i)) || hot;
        if self.hud.labels || stance.is_some() || !effects.is_empty() {
            c.tooltip(region, u.name(), self.plan_text(i).into_iter().collect());
        }
        avoid.push(region);
        let colour = if incoming {
            0xffff7b7f
        } else if hover {
            IVORY
        } else if marked {
            SILVER
        } else {
            RIM
        };
        let start = (head.0.clamp(x + 8, x + w - 8), head.1.clamp(y + 2, y + h));
        let tip = (head.0, head.1 - 4);
        c.etched(start, tip, faded(colour, 0.64));
        if marked || hover {
            c.diamond(tip.0, tip.1, 5, INK);
            c.diamond(tip.0, tip.1, 4, colour);
            c.diamond(tip.0, tip.1, 2, RUBY);
        }
        c.rect([x - 1, y - 1, w + 2, h + 2], 0x9206040b);
        c.rect(region, if incoming { 0xe5300d1d } else { 0xe5111019 });
        c.rect([x, y, w, 1], faded(colour, 0.72));
        if coin > 0 {
            c.initiative_coin((x + 14, y + 12), u.score, colour);
        }
        c.txt(x + coin + 6, y + 17, &title, IVORY, BODY);
        if let Some(icon) = stance {
            icon.draw(c, (x + w - 14, y + 11));
        }
        if let Some(b) = effects.first() {
            let pos = [x + w - sigil - 24, y + 1, 20, 20];
            c.emblem(b.icon, pos, 1.3, MINT);
            c.border(pos, faded(MINT, 0.75));
        }
        c.right(
            x + w - sigil - status - 7,
            y + 16,
            &hp,
            if u.f.wounds == 0 { SILVER } else { RED },
            SMALL,
        );
        if let Some(label) = shot {
            c.rect(
                [x + 1, y + 23, w - 2, 18],
                if incoming { 0xf18a1729 } else { 0xc20a1b22 },
            );
            c.center(
                x + w / 2,
                y + 37,
                &label,
                if incoming { IVORY } else { MINT },
                BODY,
            );
        }
        c.health_strip([x + 2, y + h - 4, w - 4, 4], u.f, RUBY);
    }

    /// A small ring of four gems where a kept command will go.
    pub(super) fn kept_mark(&self, c: &mut Canvas) {
        if let Some(at) = self.kept_place() {
            self.floor_arc(c, at, 34., MINT, true);
        }
    }

    pub(super) fn travel_marks(&self, c: &mut Canvas) {
        let v = &self.hud.views;
        if self.panel != Panel::World
            || !self.movable()
            || self.armed.is_some()
            || !v.walkable
            || v.path.is_empty()
        {
            return;
        }
        let layout = self.layout();
        let walking = self.walk.is_some();
        let [log_x, log_y, w, h] = self.log_rect();
        let on_log =
            self.settings.log && inside([log_x + layout.dx, log_y + layout.dy, w, h], c.cursor);
        if !walking
            && (c.action().is_some()
                || on_log
                || inside([layout.dx + 1040, 0, 240, 235], c.cursor)
                || c.cursor.1 >= layout.dy + self.dock_top() - 40)
        {
            return;
        }
        let limited = self.phase == Phase::Player || self.rules.stepping;
        let budget = if limited {
            self.remaining.max(0.)
        } else {
            f32::INFINITY
        };
        let tone = if limited { MINT } else { 0xffecdfc3 };
        let mut p = self.hero().at;
        let mut head = p;
        head[2] += self.hero().kind.height() * 0.85;
        c.path_fade = v.spot(p).zip(v.spot(head));
        let mut d = 0.;
        let mut next = METRE * 1.35;
        let mut stop = None;
        for &q in &v.path {
            let n = distance(p, q);
            if n > 0.01 {
                let left = (budget - d).clamp(0., n);
                let boundary = nav::mix(p, q, left / n);
                if left < n && stop.is_none() {
                    stop = Some(boundary);
                }
                if left > 0.
                    && let (Some(a), Some(b)) = (v.spot(p), v.spot(boundary))
                {
                    c.etched(a, b, faded(tone, if walking { 0.50 } else { 0.76 }));
                }
                // Reachable sections are continuous. Even without colour, a
                // dashed extension separates next turn's movement.
                let mut z = left;
                while z < n {
                    let end = (z + 8.).min(n);
                    if let (Some(a), Some(b)) = (
                        v.spot(nav::mix(p, q, z / n)),
                        v.spot(nav::mix(p, q, end / n)),
                    ) {
                        c.etched(a, b, faded(RED, 0.70));
                    }
                    z += 15.;
                }
                while next < d + n {
                    let pos = (next - d) / n;
                    if next + 8. < budget
                        && let (Some(a), Some(b)) = (v.spot(p), v.spot(q))
                        && let Some((x, y)) = v.spot(nav::mix(p, q, pos))
                    {
                        let dx = b.0 - a.0;
                        let dy = b.1 - a.1;
                        let len = dx.hypot(dy).max(1.);
                        for side in [-3., 3.] {
                            c.etched(
                                (x, y),
                                (
                                    x - (dx * 6. + dy * side) / len,
                                    y - (dy * 6. - dx * side) / len,
                                ),
                                tone,
                            );
                        }
                    }
                    next += METRE * 1.8;
                }
                d += n;
            }
            p = q;
        }
        c.path_fade = None;
        if d < 3. {
            return;
        }
        if let Some(at) = stop
            && budget > 1.
            && let Some((x, y)) = v.screen(at)
        {
            c.diamond(x, y, 6, INK);
            c.diamond(x, y, 5, MINT);
            c.diamond(x, y, 3, SEA);
        }
        let ink = if stop.is_some() { RED } else { tone };
        self.floor_arc(c, p, 9., faded(ink, 0.91), false);
        if !walking && let Some(to) = v.aim {
            let dy = (to[2] - self.hero().at[2]) / METRE;
            let text = if self.hud.cones && !self.keys.shifted() && dy.abs() >= 0.5 {
                format!(
                    "Climb {dy:+.1} m   /   {}d10",
                    self.profile(HERO).active(self.hero().f.athletics)
                )
            } else if limited && (self.hud.labels || stop.is_some()) {
                format!("{:.1} / {:.1} m", d / METRE, budget / METRE)
            } else if limited || self.hud.labels {
                format!("{:.1} m", d / METRE)
            } else {
                return;
            };
            let w = c.width(BODY, &text) + 18;
            let x = (c.cursor.0 + 18).min(layout.dx + 1272 - w);
            let y = (c.cursor.1 - 29).max(6);
            c.rect([x, y, w, 22], 0xce0d0e16);
            c.rect([x, y, 2, 22], ink);
            c.center(x + w / 2 + 1, y + 16, &text, ink, BODY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chantry_effect_fits_by_the_affected_foe_under_initiative() {
        let avoid = [[463, 0, 354, 117], [1045, 0, 235, 236], [0, 120, 142, 377]];
        let bodies = [[741, 135, 110, 148]];
        let r = place((806, 156), (252, 28), (1280, 528), &avoid, &bodies);
        assert!(
            avoid.iter().chain(&bodies).all(|&b| overlap(r, b) == 0),
            "{r:?}"
        );
        assert!(
            (r[0] + r[2] - 806).abs() <= 82 && (r[1] - 156).abs() < 60,
            "{r:?}"
        );
    }

    #[test]
    fn party_and_tremere_in_the_chantry_keep_a_short_leader() {
        let avoid = [
            [0, 120, 142, 356],
            [1045, 0, 235, 236],
            [507, 433, 287, 90],
            [463, 0, 354, 117],
        ];
        let bodies = [
            [287, 496, 223, 130],
            [549, 368, 152, 157],
            [687, 122, 175, 186],
            [419, 45, 118, 130],
            [37, 142, 191, 129],
            [926, 90, 156, 130],
            [736, 133, 121, 129],
        ];
        let r = place((812, 154), (251, 28), (1280, 532), &avoid, &bodies);
        assert!(
            avoid
                .iter()
                .chain(&bodies)
                .all(|&b| overlap(padded(r, 5), b) == 0),
            "{r:?}"
        );
        assert!(
            (r[0] + r[2] - 812).abs() < 150 && (r[1] - 154).abs() < 72,
            "{r:?}"
        );
    }

    #[test]
    fn powers_and_companion_badges_stay_clear_during_a_reveal() {
        for (size, icon, n) in [(60, 22, 2), (76, 30, 3)] {
            let column = party_column(size, icon, n);
            let speed = [409, 432, 401, 92];
            let avoid = [column, speed];
            for head in [(83, 347), (420, 571)] {
                let label = place(head, (242, 28), (1280, 531), &avoid, &[]);
                assert!(
                    avoid.iter().all(|&r| overlap(label, r) == 0),
                    "{label:?} vs {avoid:?}"
                );
            }
        }
    }
    #[test]
    fn crowds_do_not_cover_the_sword_or_each_other() {
        for (width, bottom) in [(1280, 493), (1680, 343), (1280, 179), (1280, 709)] {
            let bodies = [[width / 2 - 127, 123, 254, 384]];
            let mut reserved = vec![
                [width / 2 - 150, 0, 300, 116],
                [width - 233, 0, 233, 238],
                [0, 0, 180, 118],
            ];
            for x in [-18, 0, 19, 70] {
                let r = place(
                    (x + width / 2, 275),
                    (155, 46),
                    (width, bottom),
                    &reserved,
                    &bodies,
                );
                assert!(
                    r[0] >= 8 && r[0] + r[2] <= width - 8 && r[1] >= 8 && r[1] + r[3] <= bottom
                );
                assert_eq!(
                    overlap(bodies[0], r),
                    0,
                    "{r:?} in {width}x{bottom} vs {reserved:?}"
                );
                assert!(
                    reserved.iter().all(|q| overlap(*q, r) == 0),
                    "{r:?} vs {reserved:?}"
                );
                reserved.push(r);
            }
        }
    }
    #[test]
    fn faded_edges_preserve_colour_and_scale_alpha() {
        assert_eq!(faded(RED, 0.5), 0x80ff8993);
        assert_eq!(faded(faded(MINT, 0.5), 0.5) >> 24, 64);
    }
}
