//! The frame of a window: marble, silver, title, tabs, foot, grip. One call
//! draws it with everything that moves, closes and resizes it.
use super::super::{
    spot::{Id, Surface, Traits},
    window::Win,
};
use super::{Paint, Rect, Scope, Tab, hue::*, strong, stud::Stud, title, words::Digits};

/// What stands in the frame of a window.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Head<'t> {
    pub title: &'t str,
    /// Quiet words beside the title.
    pub sub: &'t str,
    /// Another count there instead, with its word.
    pub tally: Option<(u32, &'t str)>,
    /// Coins at the right end of the title bar.
    pub purse: Option<u32>,
    /// Their name: the money of the time. Empty for silver.
    pub money: &'t str,
    pub tabs: &'t [Tab<'t>],
    /// Room at the right end of the tabs, for the faces.
    pub side: f32,
    /// A quieter frame for a window that only helps another one.
    pub thin: bool,
    pub foot: Foot<'t>,
}
/// The line at the lower edge: keys with what they do, and one remark.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Foot<'t> {
    pub keys: &'t [(&'t str, &'t str)],
    pub right: &'t str,
}
impl Foot<'_> {
    fn any(&self) -> bool {
        !self.keys.is_empty() || !self.right.is_empty()
    }
}

/// Loot, trade and the like have the rich frame, a pinned tooltip has not.
fn strong_frame(win: Win, head: &Head) -> bool {
    !head.thin && !matches!(win, Win::Tip(_))
}

/// Heights of the parts of a frame.
struct Parts {
    /// From the edge of the window to the bars.
    edge: f32,
    bar: f32,
    tabs: f32,
    foot: f32,
    pad: [f32; 2],
}
impl Parts {
    fn of(strong: bool, head: &Head) -> Self {
        let tabs = if head.tabs.is_empty() { 0. } else { 48. };
        let foot = head.foot.any();
        if strong {
            Self {
                edge: 5.,
                bar: 52.,
                tabs,
                foot: if foot { 40. } else { 0. },
                pad: [16., 14.],
            }
        } else {
            Self {
                edge: 3.,
                bar: 44.,
                tabs,
                foot: if foot { 38. } else { 0. },
                pad: [14., 12.],
            }
        }
    }
}
/// The size a window needs for a body of this size.
pub(in crate::gate) fn around(win: Win, head: &Head, [w, h]: [f32; 2]) -> [f32; 2] {
    let p = Parts::of(strong_frame(win, head), head);
    let high = p.edge * 2. + p.bar + 5. + p.tabs + p.foot + 2. * p.pad[1];
    [w + 2. * (p.edge + p.pad[0]), h + high]
}

impl Paint<'_, '_> {
    /// Draws an open window and its body. The place, the order and the fading
    /// come from the window list. `None` if it is closed.
    pub fn window<R>(
        &mut self,
        win: Win,
        head: &Head,
        body: impl FnOnce(&mut Paint<'_, '_>, Rect) -> R,
    ) -> Option<R> {
        let window = *self.ui.windows.drawn().iter().find(|w| w.win == win)?;
        let r = self.ui.windows.place(win);
        let (by, rise) = window.look(self.now, self.ui.motion);
        let covered = self.ui.windows.covered(win);
        self.spots.on(Surface::Win(win));
        let before = self.spots.list.len();
        let scope = Scope {
            fade: (by < 1.).then_some(by),
            shift: [0., rise],
            ..Scope::default()
        };
        let result = self.within(scope, |p| {
            p.put(r, Id::Block(Surface::Win(win)), Traits::NONE);
            let (main, wing) = p.ui.windows.frames(win);
            let inside = p.frame(main, win, head, covered);
            let result = body(p, inside);
            p.grip(r, win);
            if covered {
                p.behind(main, strong_frame(win, head));
                if let Some(wing) = wing {
                    p.behind(wing, false);
                }
            }
            result
        });
        if window.dies.is_some() {
            // It is still seen, but no longer reacts.
            self.spots.list.truncate(before);
        }
        self.spots.on(Surface::Screen);
        Some(result)
    }
    /// The quiet second frame of a window that has one (`Windows::want`), to
    /// be drawn from the window's body: title, a cross with the given id and an
    /// empty foot. Returns the boxes of its body and its foot.
    pub fn wing(&mut self, win: Win, name: &str, cross: Id) -> Option<(Rect, Rect)> {
        let r = self.ui.windows.frames(win).1?;
        let front = !self.ui.windows.covered(win);
        self.shade(r, 16., 40., 0.7);
        self.around(r, 0., 1., NIGHT);
        self.around(r, 1., 1., RIM);
        self.around(r, 2., 1., NIGHT);
        self.stone(r, 0x4d09080e);
        let [x, y, w, h] = r;
        let stops: &[(f32, u32)] = if front {
            &[(0., 0x8068162e), (0.55, 0x48280e18), (1., 0x0014111a)]
        } else {
            &[(0., 0xb022202a), (1., 0x6610080f)]
        };
        self.run([x + 3., y + 3., w - 6., 44.], stops);
        let close = [x + w - 3. - 8. - 34., y + 8., 34., 34.];
        self.cross(close, cross);
        let ink = title(23.5, if front { IVORY } else { LABEL });
        self.say([x + 20., y + 3., close[0] - 14. - x - 20., 44.], name, ink);
        self.double([x + 8., y + 47., w - 16., 5.], false);
        let foot = [x + 3., y + h - 41., w - 6., 38.];
        self.fall(foot, &[(0., 0x5914111a), (1., 0x9908070c)]);
        self.fill([foot[0], foot[1], foot[2], 1.], 0xff4f4d5b);
        self.engraving(r, 26.);
        let body = [x + 17., y + 64., w - 34., (foot[1] - 12. - y - 64.).max(0.)];
        Some((body, foot))
    }
    /// The frame of a menu: no bar and no cross, darker marble and the seal on
    /// its upper edge. The world behind it goes dark and takes no click. Draws
    /// nothing if the window is closed.
    pub fn menu_window(&mut self, win: Win, body: impl FnOnce(&mut Paint<'_, '_>, Rect)) {
        let Some(window) = self.ui.windows.drawn().iter().find(|w| w.win == win) else {
            return;
        };
        let (by, rise) = window.look(self.now, self.ui.motion);
        let dies = window.dies.is_some();
        let r = self.ui.windows.place(win);
        let before = self.spots.list.len();
        let fade = Scope {
            fade: (by < 1.).then_some(by),
            ..Scope::default()
        };
        self.within(fade, |p| {
            let [w, h] = p.c.room();
            p.put([0., 0., w, h], Id::Block(Surface::Screen), Traits::NONE);
            p.fill([0., 0., w, h], 0xb805_0409);
        });
        self.spots.on(Surface::Win(win));
        let scope = Scope {
            fade: (by < 1.).then_some(by),
            shift: [0., rise],
            ..Scope::default()
        };
        self.within(scope, |p| {
            p.put(r, Id::Block(Surface::Win(win)), Traits::NONE);
            p.shade(r, 24., 60., 0.72);
            p.shade(r, 6., 16., 0.6);
            p.moulding(r);
            p.stone(r, 0x8009070d);
            p.engraving(r, 42.);
            body(p, r);
            // A window that fills the screen has no room above it for the seal.
            if r[1] >= 40. {
                p.c.medallion(r[0] + r[2] / 2., r[1], false, false);
            }
        });
        if dies {
            self.spots.list.truncate(before);
        }
        self.spots.on(Surface::Screen);
    }
    /// The frame alone. Returns the box for the body.
    fn frame(&mut self, r: Rect, win: Win, head: &Head, covered: bool) -> Rect {
        let strong = strong_frame(win, head);
        let parts = Parts::of(strong, head);
        if strong {
            self.shade(r, 24., 60., 0.72);
            self.shade(r, 6., 16., 0.6);
            self.moulding(r);
        } else {
            self.shade(r, 16., 40., 0.7);
            self.around(r, 0., 1., NIGHT);
            self.around(r, 1., 1., RIM);
            self.around(r, 2., 1., NIGHT);
        }
        self.stone(r, 0x4d09080e);
        let [x, y, w, h] = r;
        let e = parts.edge;
        let bar = [x + e, y + e, w - 2. * e, parts.bar];
        self.title_bar(bar, win, head, !covered, strong);
        let mut top = bar[1] + bar[3];
        if parts.tabs == 0. {
            self.double([x + e + 5., top, w - 2. * e - 10., 5.], strong);
        }
        top += 5.;
        if parts.tabs > 0. {
            let line = [x + e + 5., top, w - 2. * e - 10., parts.tabs];
            self.fill([line[0], top + line[3] - 1., line[2], 1.], 0xffa9a7b6);
            let room = [line[0] + 12., top, line[2] - 24. - head.side, line[3]];
            self.tabs(room, head.tabs);
            top += parts.tabs;
        }
        let mut foot = y + h - e;
        if parts.foot > 0. {
            foot -= parts.foot;
            self.foot(
                [x + e, foot, w - 2. * e, parts.foot],
                &head.foot,
                win.least().is_some(),
            );
        }
        self.engraving(r, if strong { 42. } else { 26. });
        if strong && !covered {
            // The crest breaks through the upper edge.
            let at = [x + w / 2. - 18., y - 21., 36., 36.];
            self.c.stud(Stud::Crest, at);
            self.garnet(x + w / 2., y - 3., 9.);
        }
        let [a, b] = parts.pad;
        let (left, up) = (x + e + a, top + b);
        [left, up, w - 2. * (e + a), (foot - b - up).max(0.)]
    }
    /// A long title is written smaller before anything of it is cut.
    fn title_size(&self, text: &str, strong_: bool, room: f32) -> f32 {
        let size = if strong_ { 31. } else { 23.5 };
        let long = self.wide(text, title(size, IVORY));
        if long <= room {
            return size;
        }
        (size * room / long * 0.99).max(17.)
    }
    fn title_bar(&mut self, r: Rect, win: Win, head: &Head, front: bool, strong_: bool) {
        self.put(r, Id::Title(win), Traits::LIFT);
        let [x, y, w, h] = r;
        let stops: &[(f32, u32)] = match (front, strong_) {
            (true, true) => &[
                (0., 0xa868162e),
                (0.38, 0x78400e20),
                (0.78, 0x4d14111a),
                (1., 0x4d14111a),
            ],
            (true, false) => &[(0., 0x8068162e), (0.55, 0x48280e18), (1., 0x0014111a)],
            _ => &[(0., 0xb022202a), (1., 0x6610080f)],
        };
        self.run(r, stops);
        let (pad, close) = if strong_ { (21., 11.) } else { (17., 8.) };
        let cross = [x + w - close - 34., y + (h - 34.) / 2., 34., 34.];
        self.cross(cross, Id::Close(win));
        let mut right = cross[0] - 14.;
        if let Some((count, word)) = head.tally {
            let text = format!("{count} {word}");
            let ink = strong(18., IVORY);
            let long = self.wide(&text, ink);
            self.say([right - long - 0.5, y, long + 1., h], &text, ink);
            right -= long + 14.;
        }
        if let Some(coins) = head.purse {
            let text = Digits::new(coins);
            let ink = strong(18., IVORY);
            let money = if head.money.is_empty() {
                "silver"
            } else {
                head.money
            };
            let coins = self.wide(&text, ink) + self.wide(" ", ink);
            let long = coins + self.wide(money, ink);
            let from = right - long - 0.5;
            self.say([from, y, coins + 1., h], &text, ink);
            self.say([from + coins, y, long - coins + 1., h], money, ink);
            let coin = [right - long - 23., y + h / 2. - 7.5, 15., 15.];
            self.c.stud(Stud::Coin, coin);
            right = coin[0] - 14.;
        }
        let size = self.title_size(head.title, strong_, right - x - pad);
        let ink = title(size, if front { IVORY } else { LABEL });
        let end = self.say([x + pad, y, right - x - pad, h], head.title, ink);
        if !head.sub.is_empty() && end + 40. < right {
            let ink = strong(16., LABEL);
            self.say([end + 14., y + 1., right - end - 14., h], head.sub, ink);
        }
    }
    /// The line below the title: two silver ones, a garnet at its start.
    fn double(&mut self, [x, y, w, _]: Rect, strong_: bool) {
        self.fill([x, y, w, 1.], 0xffa9a7b6);
        if strong_ {
            self.fill([x, y + 3., w, 1.], 0xff4f4d5b);
            self.c.stud(Stud::Garnet, [x + 13., y - 4.5, 11., 11.]);
        }
    }
    fn foot(&mut self, r: Rect, foot: &Foot, grip: bool) {
        let [x, y, w, h] = r;
        self.fall(r, &[(0., 0x5914111a), (1., 0x9908070c)]);
        self.fill([x, y, w, 1.], 0xff4f4d5b);
        let ink = strong(15., LABEL);
        let end = x + w - if grip { 30. } else { 19. };
        let right = if foot.right.is_empty() {
            end
        } else {
            let long = self.wide(foot.right, ink).min(w * 0.5);
            let bright = strong(15., SILVER);
            self.say([end - long - 0.5, y, long + 0.5, h], foot.right, bright);
            end - long - 18.
        };
        let mut at = x + 19.;
        for (key, does) in foot.keys {
            let long = self.wide(does, ink);
            // A word alone, how many or why not, may be cut.
            if key.is_empty() {
                at = self.say([at, y, (right - at).clamp(0., long + 0.5), h], does, ink) + 22.;
                continue;
            }
            let need = self.cap_wide(key) + 8. + long;
            // A key without its word would be a riddle.
            if at + need > right {
                break;
            }
            at += self.cap(at, y + h / 2., key) + 8.;
            at = self.say([at, y, long + 0.5, h], does, ink) + 22.;
        }
    }
    fn grip(&mut self, [x, y, w, h]: Rect, win: Win) {
        if win.least().is_none() {
            return;
        }
        let r = [x + w - 30., y + h - 30., 30., 30.];
        self.put(r, Id::Grip(win), Traits::LIFT);
        let feel = self.feel(Id::Grip(win));
        let c = super::blend(RIM, IVORY, feel.hot);
        let (one, end) = (self.c.hair(), self.c.at(x + w - 7., y + h - 7.));
        let u = self.c.unit();
        for long in [5., 10., 15.] {
            let (a, b) = ([end[0] - long * u, end[1]], [end[0], end[1] - long * u]);
            self.c.frame().line(a, b, one * 1.4, 1., c);
        }
    }
    /// A window behind another one steps back.
    fn behind(&mut self, r: Rect, strong_: bool) {
        let by = if strong_ { 6. } else { 3. };
        self.fill(
            [r[0] - by, r[1] - by, r[2] + 2. * by, r[3] + 2. * by],
            0x7507060b,
        );
    }
}
/// The place for faces at the right end of the tabs of a window's body box.
pub(in crate::gate) fn beside_tabs(body: Rect, side: f32) -> Rect {
    [body[0] + body[2] - side, body[1] - 14. - 46., side, 42.]
}
