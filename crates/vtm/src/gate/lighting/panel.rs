//! Paused light editor. The detached room and an active game use the
//! same profiles and renderer. Only the detached room can reload levels.
use super::*;
use crate::gate::canvas::*;

const W: i32 = 350;
const H: i32 = 688;
const LEFT: i32 = 25;
const SPAN: i32 = W - 2 * LEFT;
pub(in crate::gate) const AO: usize = ROWS.len();
pub(in crate::gate) const CLOUDS: usize = AO + 1;
pub(in crate::gate) const WET: usize = AO + 2;
const GLOW: usize = AO + 3;
const MOOD: usize = AO + 4;
const ROWS: [(&str, i32, i32); 10] = [
    ("Bearing", -60, 60),
    ("Elevation", 12, 74),
    ("Intensity", 0, 320),
    ("Warmth", 0, 100),
    ("Shadow softness", 0, 80),
    ("Light shafts", 0, 400),
    ("Fog density", 0, 300),
    ("Floor mist", 0, 300),
    ("Candlelight", 0, 300),
    ("Exposure", 30, 210),
];

fn rows(place: Place) -> [(&'static str, i32, i32); 10] {
    let mut list = ROWS;
    if place.outdoor() {
        list[0] = ("Bearing", -180, 180);
    }
    list
}

// Keep the old control indices for existing keyboard and mouse controls.
fn order(place: Place) -> &'static [usize] {
    // Prague by day has colours of its own and no look.
    if place.prague_day() {
        &[0, 1, 2, 3, 4, CLOUDS, WET, 5, 6, 7, 8, 9, AO]
    } else if place.damp() {
        &[0, 1, 2, 3, 4, WET, 5, 6, 7, 8, 9, GLOW, MOOD, AO]
    } else {
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, GLOW, MOOD, AO]
    }
}
fn row_bounds(place: Place, index: usize, i: usize) -> (i32, i32) {
    let n = index as i32;
    let (top, height, gap) = match i {
        AO => return (556, 32),
        GLOW | MOOD => return (524, 32),
        _ if place.prague_day() => (144, 31, 6),
        _ if place.damp() => (144, 30, 6),
        _ => (146, 33, 8),
    };
    (top + n * height + if n >= 5 { gap } else { 0 }, height)
}
/// Where a slider begins and how long it is. Glow and colour share a row.
fn track(i: usize) -> (i32, i32) {
    match i {
        GLOW => (LEFT, SPAN / 2 - 10),
        MOOD => (LEFT + SPAN / 2 + 10, SPAN / 2 - 10),
        _ => (LEFT, SPAN),
    }
}
/// Top of the row with the quality of the fog, below the sliders of a place.
fn fog_row(place: Place) -> i32 {
    if place.prague_day() { 526 } else { 490 }
}
fn slider_info(place: Place, i: usize) -> (&'static str, i32, i32) {
    match i {
        CLOUDS => ("Cloud cover", 0, 100),
        WET => ("Wet ground", 0, 100),
        AO => ("Ambient occlusion", 0, 200),
        GLOW => ("Glow", 0, 100),
        MOOD => ("Colour mood", 0, 100),
        _ => rows(place)[i],
    }
}

impl Look {
    pub(super) fn sanitize(&mut self, place: Place) {
        for (i, &(_, lo, hi)) in rows(place).iter().enumerate() {
            let v = self.control(i);
            *v = (*v).clamp(lo, hi);
        }
        self.quality = self.quality.min(2);
        self.cloud_cover = self.cloud_cover.clamp(0, 100);
        self.wetness = self.wetness.clamp(0, 100);
    }
    fn control(&mut self, row: usize) -> &mut i32 {
        match row {
            0 => &mut self.bearing,
            1 => &mut self.elevation,
            2 => &mut self.power,
            3 => &mut self.warmth,
            4 => &mut self.soft,
            5 => &mut self.beams,
            6 => &mut self.fog,
            7 => &mut self.floor,
            8 => &mut self.flames,
            9 => &mut self.exposure,
            CLOUDS => &mut self.cloud_cover,
            WET => &mut self.wetness,
            _ => unreachable!(),
        }
    }
    fn preset(place: Place, n: usize, quality: usize) -> Self {
        let night = place.night();
        let natural = Self {
            quality,
            ..Self::for_place(place)
        };
        match n {
            0 if place.prague_day() => Self {
                elevation: 46,
                power: 113,
                warmth: 60,
                soft: 25,
                fog: 32,
                floor: 18,
                beams: 86,
                exposure: 103,
                cloud_cover: 18,
                wetness: 4,
                ..natural
            },
            2 if place.prague_day() => Self {
                elevation: 20,
                power: 164,
                warmth: 96,
                soft: 50,
                fog: natural.fog + 14,
                floor: natural.floor + 20,
                beams: 144,
                exposure: 108,
                cloud_cover: 46,
                wetness: 78,
                ..natural
            },
            0 => Self {
                fog: 13,
                floor: 0,
                beams: 80,
                soft: 10,
                exposure: 107,
                ..natural
            },
            2 if !place.convent() => Self {
                fog: (natural.fog * 3 / 2).min(260),
                floor: (natural.floor + 48).min(260),
                beams: natural.beams + 45,
                power: natural.power + 16,
                warmth: if night {
                    natural.warmth.saturating_sub(12).max(0)
                } else {
                    (natural.warmth + 18).min(100)
                },
                flames: natural.flames + 26,
                exposure: natural.exposure - 5,
                soft: natural.soft + 8,
                ..natural
            },
            2 if night => Self {
                bearing: -14,
                elevation: 34,
                beams: 185,
                fog: 124,
                floor: 170,
                warmth: 0,
                power: 104,
                flames: 166,
                exposure: 93,
                soft: 38,
                ..natural
            },
            2 => Self {
                bearing: -28,
                elevation: 23,
                warmth: 100,
                power: 213,
                soft: 32,
                beams: 186,
                fog: 105,
                floor: 107,
                flames: 124,
                exposure: 101,
                ..natural
            },
            _ => natural,
        }
    }
}

impl Profiles {
    /// The strengths that every location shares.
    fn shared(&mut self, row: usize) -> Option<&mut i32> {
        match row {
            AO => Some(&mut self.occlusion),
            GLOW => Some(&mut self.glow),
            MOOD => Some(&mut self.mood),
            _ => None,
        }
    }
    fn control(&mut self, place: Place, row: usize) -> i32 {
        match self.shared(row) {
            Some(v) => *v,
            None => *self.get(place).control(row),
        }
    }
    fn set(&mut self, place: Place, row: usize, value: i32) {
        let (_, lo, hi) = slider_info(place, row);
        let value = value.clamp(lo, hi);
        if let Some(v) = self.shared(row) {
            *v = value;
            // Changing a global preference should not create a room preset.
            if self.get(place).enabled {
                return;
            }
        } else {
            *self.current(place).control(row) = value;
        }
        self.current(place).enabled = true;
    }
    fn slider(&mut self, place: Place, row: usize, x: i32) {
        let (left, span) = track(row);
        let (_, lo, hi) = slider_info(place, row);
        let t = (x - left).clamp(0, span);
        // Mouse events use 640 virtual columns. A centre click can
        // land two layout pixels either side on ultrawide displays.
        let value = if row == AO && (t - span / 2).abs() <= 2 {
            100
        } else {
            lo + (t * (hi - lo) + span / 2) / span
        };
        self.set(place, row, value);
    }
}

impl Gate {
    pub(in crate::gate) fn open_lighting(&mut self) {
        if self.startup || self.cinematic() || !self.lab.available() {
            self.note = "Return to the world to adjust lighting.".into();
            return;
        }
        self.lab.preview = true;
        self.lab.locations = false;
        self.lab.hidden = false;
        self.lab.compare = false;
        self.lab.bypass_occlusion = false;
        self.lab.message = "";
        self.lab.drag = None;
        self.hud.drag = None;
        self.hud.zones.clear();
        self.hud.places.clear();
    }
    fn light_origin(&self) -> (i32, i32) {
        let (w, h) = self.layout().size;
        (w as i32 - W - 16, (h as i32 - H) / 2)
    }
    pub(in crate::gate) fn light_edit(&mut self, edit: Edit) {
        use Edit::*;
        let place = self.lab.place;
        let night = place.night();
        let here = self.campaign.journey.room;
        let lab = &mut self.lab;
        lab.message = "";
        lab.drag = None;
        if lab.dedicated {
            match edit {
                Locations => {
                    lab.locations = !lab.locations;
                    lab.page = views::page(here);
                    self.hud.zones.clear();
                    return;
                }
                Page(step) if lab.locations => {
                    let pages = views::PAGES.len() as i32;
                    lab.page = (lab.page as i32 + i32::from(step)).rem_euclid(pages) as usize;
                    self.hud.zones.clear();
                    return;
                }
                Travel(_) | Chapter(_) => {
                    lab.locations = false;
                    lab.view = 0;
                    lab.selected = 0;
                    lab.torch = false;
                    lab.reset_camera = true;
                    match edit {
                        Travel(i)
                            if i < STOPS.len()
                                && (STOPS[i] != place || matches!(here, Room::Place(_))) =>
                        {
                            self.reload = Some(visit(STOPS[i]))
                        }
                        Chapter(i)
                            if here != Room::Place(i) && !chronicle::location(i).1.is_empty() =>
                        {
                            self.reload = Some(Campaign::default().enter(Room::Place(i), 0))
                        }
                        _ => {}
                    }
                    self.hud.zones.clear();
                    return;
                }
                _ => {}
            }
        }
        // Inspecting a location must not create an override.
        let mut look = lab.profiles.get(place);
        match edit {
            Preset(i) => look = Look::preset(place, i, look.quality),
            Quality(i) => {
                look.enabled = true;
                look.quality = i.min(2)
            }
            Original => look.enabled = !look.enabled,
            Dust => {
                look.dust = !look.dust;
                look.enabled = true;
            }
            Flashes => lab.profiles.soft_flashes = !lab.profiles.soft_flashes,
            Show => lab.profiles.full_show = !lab.profiles.full_show,
            Row(i) => {
                lab.selected = i;
                lab.drag = Some(i);
            }
            View(i) if lab.dedicated => {
                lab.view = i;
                lab.reset_camera = true;
            }
            Night(to) if lab.dedicated && place.convent() && night != to => {
                self.reload = Some(scene(to));
                self.hud.zones.clear();
            }
            Save => lab.save(),
            Revert => lab.profiles = lab.saved.clone(),
            Hide => {
                lab.hidden = !lab.hidden;
                self.hud.zones.clear()
            }
            Close if lab.dedicated => self.exit = true,
            Close => {
                lab.profiles = lab.saved.clone();
                lab.preview = false;
                lab.compare = false;
                lab.bypass_occlusion = false;
                lab.hidden = false;
                self.hud.zones.clear();
            }
            Torch if lab.dedicated && place.cave() => lab.torch = !lab.torch,
            _ => {}
        }
        if matches!(edit, Preset(_) | Quality(_) | Original | Dust) {
            *lab.profiles.current(place) = look;
        }
    }
    // Positions refer to the original floor plan.
    fn review_camera(&mut self, h: &Handle, orbit: [f32; 2], wheel: f32, dt: u32) {
        if self.lab.spot.is_some() {
            self.spot_camera(h, orbit, wheel, dt);
            return;
        }
        let hero = self.hero().at;
        let (target, yaw, pitch, scale) = views::angle(self.lab.place, self.lab.view, hero);
        let offset = std::array::from_fn(|k| target[k] - hero[k] - if k == 2 { 48. } else { 0. });
        let reset = std::mem::take(&mut self.lab.reset_camera);
        h.run(|r, _| {
            r.camera.set_mines_viewport(self.target_size(), 0.);
            if reset {
                let pitch = if self.lab.view == 4 {
                    pitch
                } else {
                    pitch.min(340.)
                };
                r.camera.frame_review(offset, yaw, pitch, scale);
            }
            r.camera.tactical_view(
                offset,
                orbit,
                wheel,
                dt,
                self.lab.place.prague_day(),
                vtm_game::camera::Framing::Preview,
            );
        });
    }
    pub(in crate::gate) fn light_input(&mut self, h: &Handle, input: &mut Input, dt: u32) {
        use Edit::*;
        let cursor = input.cursor();
        let place = self.lab.place;
        let night = place.night();
        let keys = input.take_key_events().events;
        let mouse = input.take_mouse_events().events;
        let motion = input.take_mouse_delta();
        let _ = input.take_chars();
        self.lab.compare = input.key_down(Dik::SPACE);
        self.lab.bypass_occlusion = input.key_down(Dik::O);
        for k in keys {
            self.keys.update_modifier(k.dik, k.down);
            if !k.down || !self.lab.preview {
                continue;
            }
            if let Some(Action::Screen(m)) = self.bound_key(k.dik) {
                self.act(h, Action::Screen(m));
                continue;
            }
            let row = self.lab.selected;
            match k.dik {
                Dik::ESCAPE if self.lab.locations => self.light_edit(Locations),
                Dik::ESCAPE => self.light_edit(if self.lab.hidden { Hide } else { Close }),
                Dik::LBRACKET | Dik::PRIOR if self.lab.locations => self.light_edit(Page(-1)),
                Dik::RBRACKET | Dik::NEXT if self.lab.locations => self.light_edit(Page(1)),
                Dik::LBRACKET | Dik::PRIOR if self.lab.dedicated => {
                    self.light_edit(views::neighbour(self.campaign.journey.room, place, true))
                }
                Dik::RBRACKET | Dik::NEXT if self.lab.dedicated => {
                    self.light_edit(views::neighbour(self.campaign.journey.room, place, false))
                }
                Dik::M if self.lab.dedicated && !self.lab.hidden => self.light_edit(Locations),
                _ if self.lab.locations => {}
                Dik::H => self.light_edit(Hide),
                Dik::T if place.cave() && self.lab.dedicated => self.light_edit(Torch),
                Dik::TAB if self.lab.dedicated && place.convent() => self.light_edit(Night(!night)),
                Dik::TAB if self.lab.dedicated => {
                    self.light_edit(views::neighbour(self.campaign.journey.room, place, false))
                }
                Dik(n @ 2..=5) if self.lab.dedicated => self.light_edit(View(usize::from(n - 2))),
                Dik(6) if self.lab.dedicated && place.prague_day() => self.light_edit(View(4)),
                _ if self.keys.lookup(k.dik) == Some(Bind::LightLab) => {
                    self.light_edit(if self.lab.dedicated || self.lab.hidden {
                        Hide
                    } else {
                        Close
                    })
                }
                _ if self.lab.hidden => {}
                Dik::RETURN | Dik::NUMPADENTER => self.light_edit(Save),
                Dik::UP | Dik::DOWN => {
                    let rows = order(place);
                    let current = rows.iter().position(|&i| i == row).unwrap_or_default();
                    let step = if k.dik == Dik::UP { rows.len() - 1 } else { 1 };
                    self.lab.selected = rows[(current + step) % rows.len()];
                }
                Dik::LEFT | Dik::RIGHT => {
                    let delta = if k.dik == Dik::LEFT { -1 } else { 1 };
                    let profiles = &mut self.lab.profiles;
                    let value = profiles.control(place, row);
                    profiles.set(place, row, value + delta);
                    self.lab.message = "";
                }
                _ => {}
            }
        }
        if !self.lab.preview || self.exit || self.reload.is_some() {
            return;
        }
        let hit = self.hud.hit(cursor);
        let x = cursor.0 - self.light_origin().0;
        for e in mouse {
            match e.kind {
                MouseEventKind::Button(MouseButton::Left, true) => {
                    if let Some(Action::Light(edit)) = hit {
                        self.light_edit(edit);
                        if !self.lab.preview || self.exit || self.reload.is_some() {
                            return;
                        }
                        if let Row(i) = edit {
                            self.lab.profiles.slider(place, i, x);
                        }
                    }
                }
                MouseEventKind::Button(MouseButton::Left, false) => self.lab.drag = None,
                MouseEventKind::Button(MouseButton::Right, true) => {
                    if let Some(Action::Light(Row(i))) = hit {
                        self.lab.selected = i;
                        self.lab.message = "";
                        self.lab.drag = None;
                        let natural = Profiles::default().control(place, i);
                        self.lab.profiles.set(place, i, natural);
                    }
                }
                _ => {}
            }
        }
        if let Some(i) = self.lab.drag {
            if input.button_down(MouseButton::Left) {
                self.lab.profiles.slider(place, i, x);
            } else {
                self.lab.drag = None;
            }
        }
        if self.lab.dedicated {
            let orbit = if input.button_down(MouseButton::Middle) {
                [-0.26 * motion.dx as f32, 0.18 * motion.dy as f32]
            } else {
                [0.; 2]
            };
            let wheel = if hit.is_none() {
                motion.dz as f32 / 120.
            } else {
                0.
            };
            self.review_camera(h, orbit, wheel, dt);
        }
    }

    pub(in crate::gate) fn light_panel(&self, c: &mut Canvas) {
        use Edit::*;
        let lab = &self.lab;
        if lab.hidden {
            return;
        }
        let place = self.lab.place;
        let night = place.night();
        let look = self.look();
        let accent = if night { 0xff99cee9 } else { 0xffffca75 };
        let glaze = if night { 0xff253648 } else { 0xff493327 };
        let button = |c: &mut Canvas, r: Box2, label: &str, edit, lit: bool| {
            let hot = c.zone(r, Action::Light(edit));
            let [x, y, w, h] = r;
            c.rect(
                r,
                if hot {
                    0xff562739
                } else if lit {
                    glaze
                } else {
                    0xff201e27
                },
            );
            c.border(
                r,
                if hot {
                    IVORY
                } else if lit {
                    accent
                } else {
                    0xff494452
                },
            );
            c.center(
                x + w / 2,
                y + h / 2 + 5,
                label,
                if hot {
                    IVORY
                } else if lit {
                    accent
                } else {
                    SILVER
                },
                BODY,
            );
        };
        let (ox, oy) = self.light_origin();
        c.anchor(ox, oy);
        c.zone([0, 0, W, H], Action::Block);
        c.rect([-4, -3, W + 8, H + 9], 0x83000000);
        c.rect([0, 0, W, H], 0xf7111018);
        c.border([0, 0, W, H], 0xff917753);
        c.border([4, 4, W - 8, H - 8], 0xff433741);
        for x in [4, W - 5] {
            for y in [4, H - 5] {
                c.diamond(x, y, 3, accent);
            }
        }
        if night {
            c.disc(40, 38, 14, accent);
            c.disc(46, 32, 12, 0xff121119);
            c.diamond(52, 36, 3, accent);
        } else {
            for i in 0..12 {
                let a = std::f32::consts::TAU * i as f32 / 12.;
                let at = |r: f32| {
                    (
                        40 + (r * a.cos()).round() as i32,
                        38 + (r * a.sin()).round() as i32,
                    )
                };
                c.line(at(12.), at(17.), accent);
            }
            c.disc(40, 38, 9, accent);
        }
        c.txt(69, 32, "World lighting", IVORY, TITLE);
        let state = if !lab.message.is_empty() {
            lab.message
        } else if lab.profiles != lab.saved {
            "Unsaved"
        } else if lab.dedicated {
            "Preview"
        } else {
            "Paused"
        };
        c.txt(70, 51, place.name(), accent, SMALL);
        c.right(
            W - LEFT,
            45,
            state,
            if state == "Save failed" { RED } else { DIM },
            BODY,
        );
        if lab.locations && lab.dedicated {
            let here = self.campaign.journey.room;
            button(c, [LEFT, 68, 42, 30], "<", Page(-1), false);
            c.center(W / 2, 88, views::PAGES[lab.page].0, accent, BODY);
            button(c, [W - LEFT - 42, 68, 42, 30], ">", Page(1), false);
            let row = |i: usize| [LEFT, 106 + i as i32 * 35, SPAN, 31];
            if lab.page == 0 {
                for (i, p) in STOPS.iter().enumerate() {
                    button(
                        c,
                        row(i),
                        p.name(),
                        Travel(i),
                        *p == place && !matches!(here, Room::Place(_)),
                    );
                }
            } else {
                for (i, (id, p)) in views::chapters(lab.page).enumerate() {
                    button(c, row(i), p.name(), Chapter(id), here == Room::Place(id));
                }
            }
            button(c, [LEFT, 637, SPAN, 31], "Back   Esc", Locations, false);
            return;
        }
        if lab.dedicated && place.convent() {
            button(c, [LEFT, 68, 95, 30], "Day", Night(false), !night);
            button(c, [LEFT + 101, 68, 95, 30], "Night", Night(true), night);
        } else if lab.dedicated {
            button(
                c,
                [LEFT, 68, 42, 30],
                "<",
                views::neighbour(self.campaign.journey.room, place, true),
                false,
            );
            button(c, [LEFT + 47, 68, 102, 30], "Locations", Locations, false);
            button(
                c,
                [LEFT + 154, 68, 42, 30],
                ">",
                views::neighbour(self.campaign.journey.room, place, false),
                false,
            );
        } else {
            c.txt(
                LEFT,
                89,
                if place.cave() {
                    "Lanterns and mist"
                } else if place == Place::Shop {
                    "Alchemy and glass"
                } else if place == Place::Smithy {
                    "Forge and smoke"
                } else if place.enclosed() {
                    "Candlelight"
                } else if place.outdoor() {
                    "Sun and sky"
                } else if night {
                    "Moon and candles"
                } else {
                    "Sun and candles"
                },
                DIM,
                BODY,
            );
        }
        button(
            c,
            [LEFT + 202, 68, 98, 30],
            "Original",
            Original,
            !look.enabled || lab.compare,
        );
        for (i, s) in ["Clear", "Natural", if night { "Mist" } else { "Golden" }]
            .iter()
            .enumerate()
        {
            button(
                c,
                [LEFT + i as i32 * 101, 105, if i == 2 { 98 } else { 95 }, 30],
                s,
                Preset(i),
                look == Look::preset(place, i, look.quality),
            );
        }
        let mut profiles = lab.profiles.clone();
        for (index, &i) in order(place).iter().enumerate() {
            let (s, lo, hi) = slider_info(place, i);
            let (y, height) = row_bounds(place, index, i);
            let (left, span) = track(i);
            if index == 5 {
                c.rect(
                    [LEFT, y - if place.prague_day() { 4 } else { 5 }, SPAN, 1],
                    EDGE,
                );
            }
            let hot = c.zone([left - 8, y, span + 16, height], Action::Light(Row(i)));
            let active = lab.selected == i || (i == AO && lab.bypass_occlusion);
            if hot || active {
                c.rect(
                    [left - 9, y, span + 18, height - 1],
                    if hot { 0x91444150 } else { 0x53373244 },
                );
            }
            if active {
                c.diamond(left - 13, y + 16, 3, accent);
            }
            let v = if i == AO && lab.bypass_occlusion {
                0
            } else {
                profiles.control(place, i)
            };
            let name = match i {
                0 if place.enclosed() => "Lamp reach",
                1 if place.enclosed() => "Mist height",
                2 if place.enclosed() => "Ambient light",
                2 if night => "Moonlight",
                2 => "Sunlight",
                4 if place.enclosed() => "Shadow softness",
                5 if place.enclosed() => "Lamp glow",
                8 if matches!(place, Place::District(_)) => "Local lights",
                8 if place.cave() => "Lanterns",
                8 if place == Place::Smithy => "Furnace",
                8 if place == Place::Shop => "Flames",
                8 if place.outdoor() => "Firelight",
                _ => s,
            };
            c.txt(
                left,
                y + 15,
                name,
                if hot || active { IVORY } else { SILVER },
                BODY,
            );
            let display = match i {
                0 if place.enclosed() => format!("{}%", v + 100),
                1 if place.enclosed() => format!("{}%", v * 3),
                0 | 1 => format!("{v} deg"),
                4 => format!("{:.1}", v as f32 * 0.1),
                AO | GLOW | MOOD if v == 0 => "Off".to_owned(),
                _ => format!("{v}%"),
            };
            c.right(
                left + span,
                y + 15,
                &display,
                if look.enabled { accent } else { DIM },
                BODY,
            );
            let x = (v - lo) * span / (hi - lo);
            c.rect([left, y + 24, span, 3], 0xff47434f);
            c.rect(
                [left, y + 24, x, 3],
                if look.enabled { accent } else { RIM },
            );
            c.diamond(left + x, y + 25, 7, INK);
            c.diamond(left + x, y + 25, 5, if hot { IVORY } else { accent });
            c.diamond(left + x, y + 25, 2, glaze);
        }
        let fog = fog_row(place);
        c.txt(LEFT, fog + 20, "Fog", DIM, BODY);
        button(
            c,
            [LEFT + 237, fog, 63, 28],
            if place == Place::Smithy {
                "Sparks"
            } else {
                "Dust"
            },
            Dust,
            look.dust && look.enabled,
        );
        for (i, s) in ["Low", "High", "Ultra"].iter().enumerate() {
            button(
                c,
                [LEFT + 42 + i as i32 * 62, fog, 59, 28],
                s,
                Quality(i),
                look.quality == i,
            );
        }
        c.txt(LEFT, 607, "All areas", DIM, BODY);
        button(
            c,
            [LEFT + 85, 590, 113, 25],
            "Soft flashes",
            Flashes,
            lab.profiles.soft_flashes && look.enabled,
        );
        button(
            c,
            [LEFT + 204, 590, 96, 25],
            "Full show",
            Show,
            lab.profiles.full_show && look.enabled,
        );
        button(c, [LEFT, 621, 85, 31], "Revert", Revert, false);
        button(c, [LEFT + 91, 621, 116, 31], "Save looks", Save, true);
        button(
            c,
            [LEFT + 213, 621, 87, 31],
            if lab.dedicated { "Exit" } else { "Close" },
            Close,
            false,
        );
        c.center(
            W / 2,
            671,
            if lab.bypass_occlusion {
                "Release O to restore occlusion"
            } else if lab.profiles != lab.saved {
                "Esc discards changes    /    Enter saves"
            } else {
                "Hold O to compare ambient occlusion"
            },
            DIM,
            BODY,
        );

        // Keep the windows clear. All preview tools live below the scene
        // or in the inspector, including on narrow 4:3 displays.
        let h = self.layout().size.1 as i32;
        let compare = if lab.compare {
            "Showing original"
        } else if !look.enabled {
            "Original lighting"
        } else if lab.bypass_occlusion || lab.profiles.occlusion == 0 {
            "Occlusion off"
        } else {
            "Hold Space for original"
        };
        if lab.dedicated {
            c.anchor((ox - 770) / 2, h - 84);
            c.zone([0, 0, 770, 68], Action::Block);
            c.rect([0, 0, 770, 68], 0xeb111018);
            c.border([0, 0, 770, 68], 0xff766348);
            let step = if place.prague_day() { 79 } else { 99 };
            for (i, s) in views::labels(place).iter().enumerate() {
                button(
                    c,
                    [8 + step * i as i32, 8, step - 3, 30],
                    s,
                    View(i),
                    i == lab.view,
                );
            }
            if place.prague_day() {
                button(
                    c,
                    [8 + 4 * step, 8, step - 3, 30],
                    "Skyline",
                    View(4),
                    lab.view == 4,
                );
            }
            button(c, [409, 8, 95, 30], "Places M", Locations, false);
            button(c, [510, 8, 76, 30], "Hide H", Hide, false);
            c.center(679, 28, compare, accent, SMALL);
            let tip = if place.prague_day() {
                "1 - 5   Camera    /    Middle drag   Orbit    /    Wheel   Zoom    /    [  ]   Change room"
            } else if place.convent() {
                "1 - 4   Camera    /    Middle drag   Orbit    /    Wheel   Zoom    /    Tab   Day or night"
            } else if place.cave() {
                button(c, [8, 41, 126, 23], "Test torch   T", Torch, lab.torch);
                "1 - 4   Camera    /    Middle drag   Orbit    /    Wheel   Zoom    /    [  ]   Travel"
            } else {
                "1 - 4   Camera    /    Middle drag   Orbit    /    Wheel   Zoom    /    [  ]   Change room"
            };
            c.center(if place.cave() { 447 } else { 385 }, 57, tip, SILVER, BODY);
        } else {
            c.anchor(16, h - 57);
            c.rect([0, 0, 345, 40], 0xed111018);
            c.border([0, 0, 345, 40], 0xff766348);
            button(c, [7, 6, 91, 28], "Hide   H", Hide, false);
            c.center(221, 25, compare, accent, BODY);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_covers_every_chapter_once() {
        let mut ids = Vec::new();
        for page in 1..views::PAGES.len() {
            assert!(views::chapters(page).count() <= STOPS.len());
            for (id, p) in views::chapters(page) {
                assert_eq!(views::page(Room::Place(id)), page);
                assert!(!p.name().is_empty());
                ids.push(id);
            }
        }
        assert_eq!(
            ids,
            (0..=u8::MAX)
                .filter(|&i| !chronicle::location(i).1.is_empty())
                .collect::<Vec<_>>()
        );
        assert_eq!(ids.len(), 100);
        for (i, id) in ids.iter().enumerate() {
            let here = Room::Place(*id);
            assert_eq!(
                views::neighbour(here, Place::Convent, false),
                Edit::Chapter(ids[(i + 1) % ids.len()])
            );
            assert_eq!(
                views::neighbour(here, Place::Convent, true),
                Edit::Chapter(ids[(i + ids.len() - 1) % ids.len()])
            );
        }
    }
    #[test]
    fn slider_rows_fit_between_the_buttons() {
        for place in STOPS.into_iter().chain(
            (1..views::PAGES.len())
                .flat_map(views::chapters)
                .map(|(_, p)| p),
        ) {
            let mut bottom = 135;
            for (index, &i) in order(place).iter().enumerate() {
                let (y, h) = row_bounds(place, index, i);
                if i == MOOD {
                    let (left, span) = track(GLOW);
                    assert!(left + span + 18 <= track(MOOD).0);
                    assert_eq!(y + h, bottom);
                    continue;
                }
                assert!(y >= bottom);
                if matches!(i, AO | GLOW) {
                    assert!(y >= fog_row(place) + 28 && y + h <= 590);
                } else {
                    assert!(y + h <= fog_row(place));
                }
                bottom = y + h;
            }
        }
    }
    #[test]
    fn all_slider_limits_agree_with_saved_settings() {
        for place in STOPS.into_iter().chain(
            (1..views::PAGES.len())
                .flat_map(views::chapters)
                .map(|(_, p)| p),
        ) {
            for preset in 0..3 {
                let mut look = Look::preset(place, preset, 1);
                let before = look;
                look.sanitize(place);
                assert_eq!(look, before);
                let mut profiles = Profiles::default();
                *profiles.current(place) = look;
                for &i in order(place) {
                    let (_, lo, hi) = slider_info(place, i);
                    profiles.slider(place, i, 0);
                    assert_eq!(profiles.control(place, i), lo);
                    profiles.slider(place, i, W);
                    assert_eq!(profiles.control(place, i), hi);
                }
            }
        }
    }

    #[test]
    fn shared_strengths_never_replace_a_room_preset() {
        let mut p = Profiles::default();
        p.day.fog = 74;
        p.night.flames = 173;
        let original = p.clone();
        for place in STOPS {
            p.slider(place, AO, 0);
            assert_eq!(p.occlusion, 0);
            p.slider(place, AO, W);
            assert_eq!(p.occlusion, 200);
            for dx in -2..=2 {
                p.slider(place, AO, W / 2 + dx);
                assert_eq!(p, original);
            }
            for row in [GLOW, MOOD] {
                p.slider(place, row, 0);
                assert_ne!(p, original);
                p.slider(place, row, W);
                assert_eq!(p, original);
            }
        }
    }
}
