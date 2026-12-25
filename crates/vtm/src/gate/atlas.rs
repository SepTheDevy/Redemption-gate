//! Both maps trace walkable surfaces from the loaded mine. Disconnected
//! chambers and the lower tunnels keep their level heights when clicked.
use super::{canvas::*, ui::memo::bits, *};

const PAGE: usize = 8;
fn street_row(index: usize) -> Box2 {
    [819, 210 + index as i32 * 41, 310, 36]
}

/// The box of whole units around a place.
fn around_place((x, y): Place, r: i32) -> Box2 {
    [
        x.round() as i32 - r,
        y.round() as i32 - r,
        2 * r + 1,
        2 * r + 1,
    ]
}

/// A place on the map in units, between them as well.
type Place = (f32, f32);

struct Chart {
    center: Pos,
    origin: Point,
    scale: f32,
    rect: Box2,
    small: bool,
}
impl Chart {
    // Keep individual markers selectable where several items share a table,
    // or an enemy stands on the same spot as a container.
    fn marker(&self, c: &mut Canvas, occupied: &mut Vec<Place>, p: Place) -> Place {
        if self.small {
            return p;
        }
        let [l, t, w, h] = self.rect.map(|v| v as f32);
        let mut marker = p;
        for i in 0..180 {
            let d = (i as f32).sqrt() * 4.6;
            let (s, a) = (i as f32 * 2.3999631).sin_cos();
            marker = (
                (p.0 + (d * a).round()).clamp(l + 10., l + w - 10.),
                (p.1 + (d * s).round()).clamp(t + 10., t + h - 10.),
            );
            if occupied
                .iter()
                .all(|&(x, y)| (marker.0 - x).abs() >= 16. || (marker.1 - y).abs() >= 16.)
            {
                break;
            }
        }
        occupied.push(marker);
        if marker != p {
            c.line(p, marker, 0xb7e3bc76);
            c.disc(p.0, p.1, 1, SILVER);
        }
        marker
    }
    fn project(&self, p: Pos) -> Place {
        (
            self.origin.0 as f32 + (p[0] - self.center[0]) * self.scale,
            self.origin.1 as f32 - (p[1] - self.center[1]) * self.scale,
        )
    }
    fn contains(&self, (x, y): Place) -> bool {
        if self.small {
            (x - self.origin.0 as f32).hypot(y - self.origin.1 as f32) < 78.
        } else {
            let [l, t, w, h] = self.rect.map(|v| v as f32);
            (l..l + w).contains(&x) && (t..t + h).contains(&y)
        }
    }
    fn pick(&self, g: &Gate, p: Place) -> Option<Pos> {
        let at = g.hero().at;
        let raw = [
            (p.0 - self.origin.0 as f32) / self.scale + self.center[0],
            (self.origin.1 as f32 - p.1) / self.scale + self.center[1],
            at[2],
        ];
        let mut best = f32::MAX;
        let mut target = None;
        for f in &g.map.faces {
            if f.corners.is_empty() {
                continue;
            }
            let q = f.project(raw);
            let d = (q[0] - raw[0]).hypot(q[1] - raw[1]) * self.scale;
            let score = d + (raw[2] - q[2]).abs() * 0.001;
            if d < 5. && score < best {
                best = score;
                target = Some(q);
            }
        }
        target
    }
    /// The way from the player to a place, in metres and in steps.
    fn trail(&self, g: &Gate, to: Pos) -> Option<(f32, Vec<Pos>)> {
        let player = g.hero().at;
        let path = g.map.route(&g.map.tree(player), player, to);
        path.map(|path| (nav::length(player, &path) / METRE, path))
    }
    fn draw(&self, c: &mut Canvas, g: &Gate) -> Option<usize> {
        let player = g.hero().at;
        c.ground(
            &g.map,
            player,
            self.center,
            self.origin,
            self.scale,
            self.rect,
        );
        for door in &g.map.doors {
            let at = nav::mix(door.lo, door.hi, 0.5);
            if player[2] + 36. < door.lo[2] - 84. || player[2] + 36. > door.hi[2] + 84. {
                continue;
            }
            let axis = usize::from(door.hi[1] - door.lo[1] > door.hi[0] - door.lo[0]);
            let (mut a, mut b) = (at, at);
            a[axis] = door.lo[axis];
            b[axis] = door.hi[axis];
            let (a, b) = (self.project(a), self.project(b));
            if self.contains(a) && self.contains(b) {
                let color = if door.access == doors::Access::Approach {
                    IVORY
                } else {
                    RED
                };
                c.line(a, b, color);
                c.diamond(
                    (a.0 + b.0) / 2.,
                    (a.1 + b.1) / 2.,
                    if self.small { 1 } else { 3 },
                    color,
                );
            }
        }
        let [px, py] = c.pointer().map(|v| v - 0.5);
        if !self.small && self.contains((px, py)) {
            let key = (bits([px, py]), bits(player), g.map.ways());
            let found = c.kept("map trail", key, || {
                self.pick(g, (px, py)).map(|to| self.trail(g, to))
            });
            if let Some(trail) = &*found {
                c.ring(px, py, 6, IVORY);
                if let Some((long, path)) = trail {
                    let mut from = player;
                    for &to in path {
                        c.line(self.project(from), self.project(to), MINT);
                        from = to;
                    }
                    c.right(778, 590, &format!("{long:.1} m"), IVORY, BODY);
                }
            }
        }
        let mut last = self.project(player);
        if let Some(w) = &g.walk
            && w.who == 0
        {
            for &p in &w.route {
                let q = self.project(p);
                c.line(last, q, MINT);
                last = q;
            }
        }
        let quest = g
            .objective_target()
            .filter(|_| !self.small || g.settings.objective);
        if self.small
            && let Some((_, at, _)) = quest
        {
            let p = self.project(at);
            if !self.contains(p) {
                let (x, y) = self.origin;
                let (x, y) = (x as f32, y as f32);
                let a = (p.1 - y).atan2(p.0 - x);
                let point =
                    |r: f32, offset: f32| (x + r * (a + offset).cos(), y + r * (a + offset).sin());
                let arrow = point(80., 0.);
                for d in [-0.074, 0.074] {
                    c.line(arrow, point(71., d), SILVER);
                    c.line(point(79., 0.), point(70., d), SILVER);
                }
                let (a, b) = point(71., 0.);
                c.diamond(a, b, 4, INK);
                c.diamond(a, b, 3, SILVER);
            }
        }
        let mut occupied = vec![self.project(player)];
        let mut hovered = None;
        let focused = (!self.small && g.campaign.city())
            .then(|| {
                g.street_ids()
                    .into_iter()
                    .skip(g.hud.scroll.max(0) as usize * PAGE)
                    .take(PAGE)
                    .enumerate()
                    .find(|(row, _)| inside(street_row(*row), c.cursor))
                    .map(|(_, i)| i)
            })
            .flatten();
        for (i, s) in g.sites.iter().enumerate().filter(|(_, s)| !s.used) {
            if self.small
                && g.campaign.city()
                && s.kind == SiteKind::Loot
                && distance(player, s.at) > 600.
            {
                continue;
            }
            let p = self.project(s.at);
            if !self.contains(p) {
                continue;
            }
            let (x, y) = self.marker(c, &mut occupied, p);
            let available = g.available(s) && g.barrier(i).is_none();
            let (r, col) = if !available {
                (5, DIM)
            } else {
                match s.kind {
                    SiteKind::Loot | SiteKind::Dropped => (4, AMBER),
                    SiteKind::Mechanism | SiteKind::Lever => (8, 0xffffae39),
                    SiteKind::Prague(prague::Visit::Door(_)) | SiteKind::Gate { .. } => (7, MINT),
                    SiteKind::Prague(_) => (6, AMBER),
                }
            };
            let objective = quest.is_some_and(|(a, ..)| a == Action::Site(i));
            let person_or_item =
                matches!(s.kind, SiteKind::Prague(v) if !matches!(v, prague::Visit::Door(_)));
            let col = if objective && g.campaign.city() {
                AMBER
            } else if person_or_item {
                SILVER
            } else {
                col
            };
            c.diamond(x, y, r + 1, INK);
            c.diamond(x, y, r, col);
            if objective {
                c.ring(x, y, r + 4, AMBER);
                c.ring(x, y, r + 5, INK);
            }
            if r > 4 && !person_or_item {
                c.diamond(x, y, r - 2, INK);
            }
            if !self.small {
                let b = around_place((x, y), 7);
                let hot = c.zone(b, Action::Site(i));
                if g.campaign.city() && s.kind != SiteKind::Dropped && (hot || focused == Some(i)) {
                    hovered = Some(i);
                    c.ring(x, y, r + 7, INK);
                    c.ring(x, y, r + 8, IVORY);
                }
                if hot {
                    let hint = if let Some(reason) = g.barrier(i) {
                        reason.to_owned()
                    } else if !available {
                        "Sealed passage".into()
                    } else if s.kind == SiteKind::Loot && s.loot.is_empty() {
                        "Read document".into()
                    } else if matches!(s.kind, SiteKind::Loot | SiteKind::Dropped) {
                        if let [(i, n)] = s.loot.as_slice()
                            && i.name() == s.name
                        {
                            format!(
                                "{} owned    /    {n} here\n{}",
                                g.campaign.bag.count(*i),
                                i.description(g.campaign.double_health)
                            )
                        } else {
                            s.loot
                                .iter()
                                .map(|(i, n)| format!("{} x{n}", i.name()))
                                .collect::<Vec<_>>()
                                .join(", ")
                        }
                    } else {
                        "Click to walk there and interact.".into()
                    };
                    c.tooltip(
                        b,
                        s.name,
                        if available && g.campaign.city() && s.kind != SiteKind::Dropped {
                            vec![]
                        } else {
                            vec![hint]
                        },
                    );
                }
            }
        }
        for (i, u) in g.units.iter().enumerate().skip(1) {
            if !u.alive()
                || u.dormant()
                || i >= g.team() && !g.hud.views.visible.get(i).copied().unwrap_or(false)
            {
                continue;
            }
            let p = self.project(u.at);
            if !self.contains(p) {
                continue;
            }
            let (x, y) = self.marker(c, &mut occupied, p);
            let r = if matches!(u.kind, Kind::Ahzra | Kind::Captain | Kind::WarGhoul) {
                6
            } else {
                4
            };
            c.disc(x, y, r + 1, INK);
            c.disc(
                x,
                y,
                r,
                if i < g.team() {
                    MINT
                } else if u.engaged {
                    RED
                } else if u.kind.neutral() {
                    SILVER
                } else {
                    RUBY
                },
            );
            if quest.is_some_and(|(a, ..)| a == Action::Target(i)) {
                c.ring(x, y, r + 5, AMBER);
            }
            if g.marked_foe() == Some(i) {
                c.ring(x, y, r + 3, IVORY);
            }
            if !self.small {
                let b = around_place((x, y), 6);
                c.zone(b, Action::Target(i));
                c.tooltip(
                    b,
                    u.name(),
                    vec![format!(
                        "{:.1} m   /   {} health",
                        g.range(i) / METRE,
                        u.f.health() - u.f.wounds
                    )],
                );
            }
        }
        if let Some((at, end)) = g.hud.ping
            && g.hud.views.elapsed < end
            && self.contains(self.project(at))
        {
            let (x, y) = self.project(at);
            c.ring(x, y, 9, SILVER);
            c.ring(
                x,
                y,
                10 + ((end - g.hud.views.elapsed) / 52 % 12) as i32,
                MINT,
            );
        }
        let (x, y) = self.project(player);
        let f = g.hud.views.forward;
        let dir = (-f[1]).atan2(f[0]);
        let d = |t: f32| (t.cos() * 12. + x, t.sin() * 12. + y);
        c.disc(x, y, 6, INK);
        c.line((x, y), d(dir), IVORY);
        c.line(d(dir), d(dir + 0.68), MINT);
        c.line(d(dir), d(dir - 0.68), MINT);
        c.diamond(x, y, 5, MINT);
        c.diamond(x, y, 2, IVORY);
        hovered
    }
}
impl Gate {
    pub(super) fn minimap(&self, c: &mut Canvas) {
        let (x, y) = (1163, 111);
        let hot = c.zone([x - 91, y - 91, 182, 182], Action::Open(Panel::Map));
        c.disc(x, y, 94, 0xec090b10);
        c.round_clip(x, y, 87);
        Chart {
            center: self.hero().at,
            origin: (x, y),
            scale: [0.075, 0.127, 0.19, 0.27][self.settings.zoom],
            rect: [x - 90, y - 90, 180, 180],
            small: true,
        }
        .draw(c, self);
        c.end_clip();
        c.bezel(x, y, 91, hot);
        for i in 0..48 {
            let (s, t) = (std::f32::consts::TAU * i as f32 / 48.).sin_cos();
            let at = |r: f32| (x as f32 + r * t, y as f32 + r * s);
            c.line(at(88.), at(if i % 6 == 0 { 81. } else { 86. }), SILVER);
        }
        c.diamond(x, y - 90, 14, INK);
        c.center(x, y - 84, "N", SILVER, CAPS);
        for (dy, by, label) in [(-77, 1, "+"), (-47, -1, "-")] {
            let (cx, cy) = (x - 95, y + dy);
            let r = [cx - 12, cy - 12, 25, 25];
            let hot = c.zone(r, Action::Adjust(Adjust::Zoom(by)));
            c.disc(cx, cy, 12, INK);
            c.bezel(cx, cy, 11, hot);
            c.center(cx, cy + 5, label, if hot { IVORY } else { SILVER }, BODY);
            c.tooltip(
                r,
                "Minimap zoom",
                vec![format!(
                    "Level {} of 4   /   Scroll over the map",
                    self.settings.zoom + 1
                )],
            );
        }
        let title = self.campaign.title();
        let tw = c.width(CAPS, title) + 24;
        c.rect([x - tw / 2, y + 97, tw, 22], 0xe40d090a);
        c.center(x, y + 114, title, SILVER, CAPS);
        for (dx, dy, p, icon, name) in [
            (
                -85,
                66,
                Panel::Inventory,
                "spsbinventorybuttondep",
                format!("Inventory   [{}]", self.keys.hint(Bind::Inventory)),
            ),
            (
                83,
                66,
                Panel::Journal,
                "JournalIcon",
                format!("Journal   [{}]", self.keys.hint(Bind::Journal)),
            ),
            (
                93,
                -65,
                Panel::Menu,
                "spsbcharacterbuttondep",
                "Menu   [Esc]".to_string(),
            ),
        ] {
            let (x, y) = (x + dx, y + dy);
            let r = [x - 17, y - 17, 34, 34];
            let hot = c.zone(r, Action::Open(p));
            c.disc(x, y, 16, INK);
            c.icon(icon, [x - 11, y - 11, 22, 22], 1.2);
            c.bezel(x, y, 16, hot);
            c.tooltip(r, name, vec![]);
        }
    }
    fn chart(&self) -> Chart {
        let rect = [109, 126, 684, 482];
        let (a, b) = (self.map.min, self.map.max);
        Chart {
            center: nav::mix(a, b, 0.5),
            origin: (451, 367),
            scale: (638. / (b[0] - a[0])).min(445. / (b[1] - a[1])),
            rect,
            small: false,
        }
    }
    pub(super) fn map_destination(&self, p: Point) -> Option<Pos> {
        let (chart, p) = (self.chart(), (p.0 as f32, p.1 as f32));
        if !chart.contains(p) {
            return None;
        }
        chart.pick(self, p)
    }
    fn street_ids(&self) -> Vec<usize> {
        let mut ids: Vec<_> = self
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.used && s.kind != SiteKind::Dropped)
            .map(|(i, _)| i)
            .collect();
        ids.sort_by_key(|&i| match self.sites[i].kind {
            SiteKind::Mechanism if self.sites[i].name == "Open door" => 2,
            SiteKind::Mechanism => 1,
            SiteKind::Loot => 3,
            _ => 0,
        });
        ids
    }
    pub(super) fn turn_street_page(&mut self, by: i32) {
        let max = self.street_ids().len().saturating_sub(1) / PAGE;
        self.hud.scroll = (self.hud.scroll + by).clamp(0, max as i32);
    }
    fn street_map(&self, c: &mut Canvas, hovered: Option<usize>) {
        let target = self.objective_target().map(|(a, ..)| a);
        c.txt(820, 189, "Choose a destination", DIM, BODY);
        let ids = self.street_ids();
        let pages = ids.len().div_ceil(PAGE).max(1);
        let page = (self.hud.scroll.max(0) as usize).min(pages - 1);
        for (row, i) in ids.into_iter().skip(page * PAGE).take(PAGE).enumerate() {
            let s = &self.sites[i];
            let on = target == Some(Action::Site(i));
            let barrier = self.barrier(i);
            let color = if barrier.is_some() {
                DIM
            } else if on {
                AMBER
            } else if matches!(s.kind, SiteKind::Prague(prague::Visit::Door(_))) {
                MINT
            } else {
                SILVER
            };
            let r = street_row(row);
            let y = r[1];
            let hot = c.zone(r, Action::Site(i)) || hovered == Some(i);
            c.rect(r, if hot { 0xff48212e } else { 0xff201c26 });
            c.border(
                r,
                if hot {
                    IVORY
                } else if on {
                    AMBER
                } else {
                    EDGE
                },
            );
            c.diamond(841, y + 18, 6, color);
            if matches!(s.kind, SiteKind::Prague(prague::Visit::Door(_))) {
                c.diamond(841, y + 18, 3, INK);
            }
            c.txt(
                861,
                y + 24,
                &c.fit(s.name, BODY, 256),
                if hot { IVORY } else { color },
                BODY,
            );
            if hot && let Some(reason) = barrier {
                c.tooltip(r, s.name, vec![reason.to_owned()]);
            }
        }
        if self.campaign.city() && self.campaign.population() > 0 {
            c.txt(
                820,
                554,
                &format!(
                    "{} / {} defeated",
                    self.campaign.level().defeated.len(),
                    self.campaign.population()
                ),
                DIM,
                BODY,
            );
        }
        if pages > 1 {
            if page > 0 {
                c.button([819, 564, 78, 32], "Prev", Action::Scroll(-1), false);
            }
            if page + 1 < pages {
                c.button([1051, 564, 78, 32], "Next", Action::Scroll(1), false);
            }
            c.center(974, 586, &format!("{} / {}", page + 1, pages), SILVER, BODY);
        }
        c.txt(111, 640, self.campaign.objective(), IVORY, BODY);
        if self.phase == Phase::Explore && target.is_some() {
            c.button([819, 606, 310, 39], "Follow objective", Action::Route, true);
        } else {
            c.button([819, 606, 310, 39], "Return", Action::Close, false);
        }
    }
    pub(super) fn large_map(&self, c: &mut Canvas) {
        let chart = self.chart();
        c.rect(chart.rect, 0xff121117);
        c.border(chart.rect, EDGE);
        let hovered = chart.draw(c, self);
        c.center(451, 147, "N", SILVER, CAPS);
        c.txt(820, 160, self.campaign.title(), SILVER, TITLE);
        if self.campaign.city() {
            self.street_map(c, hovered);
            return;
        }
        let n = self.campaign.level().defeated.len();
        c.txt(
            820,
            193,
            &format!(
                "{n} / {} enemies defeated",
                campaign::ROSTER[self.campaign.floor as usize - 1]
            ),
            IVORY,
            BODY,
        );
        for (i, (col, name)) in [
            (MINT, "Christof"),
            (RED, "Enemy"),
            (AMBER, "Equipment or supplies"),
            (MINT, "Open passage"),
            (DIM, "Sealed passage"),
            (0xffffae39, "Waterwheel lever"),
        ]
        .iter()
        .enumerate()
        {
            let y = 231 + i as i32 * 28;
            c.diamond(830, y - 4, 6, *col);
            if i > 2 {
                c.diamond(830, y - 4, 4, INK);
            }
            c.txt(850, y, name, DIM, BODY);
        }
        c.txt(820, 427, "Travel", SILVER, TITLE);
        c.txt(820, 456, "Click a tunnel to walk there.", IVORY, BODY);
        c.txt(
            820,
            479,
            "Click a marker to approach and interact.",
            DIM,
            BODY,
        );
        c.txt(
            820,
            502,
            "Light passages are near your elevation.",
            DIM,
            BODY,
        );
        c.txt(
            820,
            524,
            "Alt + right-click to ping a location.",
            MINT,
            BODY,
        );
        c.button(
            [819, 542, 310, 38],
            "Return to the mines",
            Action::Close,
            false,
        );
        c.txt(111, 640, self.campaign.objective(), IVORY, BODY);
        if self.phase == Phase::Explore {
            let label = self.objective_target().map_or_else(
                || "View results".to_string(),
                |(_, _, name)| format!("Route to {name}"),
            );
            c.button(
                [819, 606, 310, 39],
                &c.fit(&label, BODY, 300),
                Action::Route,
                true,
            );
        }
    }
}
