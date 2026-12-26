//! The question in the middle of the screen: a number, yes or no, a key, a name.
use super::super::{
    ask::{self, Ask, Then, What},
    carry::Load,
    field::Entry,
    flow::Verb,
    spot::{Field, Grid, Id, Rect, Surface, Traits},
    window::Win,
};
use super::{
    Button, Ink, Paint, Size, hue::*, inner, sign::Sign, strong, stud::Stud, title, words::Digits,
};

/// The small window for a number, a name or a key.
const WIDE: f32 = 380.;
/// The solemn one for yes or no.
const LARGE: f32 = 720.;

impl Paint<'_, '_> {
    /// Draws the open question and registers its answers. Everything behind it
    /// is darker and gets no input.
    pub(super) fn ask(&mut self) {
        let Some(ask) = self.ui.ask.take() else {
            return;
        };
        self.spots.on(Surface::Ask);
        let [w, h] = self.c.room();
        let dark = if matches!(ask.what, What::Confirm { .. }) {
            0xa605040a
        } else {
            0x6605040a
        };
        self.fill([0., 0., w, h], dark);
        self.put([0., 0., w, h], Id::Block(Surface::Ask), Traits::NONE);
        match &ask.what {
            What::Confirm { text, yes, no } => self.confirm(&ask, text, yes, no),
            _ => self.small_ask(&ask),
        }
        self.ui.ask = Some(ask);
        self.spots.on(Surface::Screen);
    }
    /// Yes or no: the seal, the title, what is at stake, two wide answers.
    fn confirm(&mut self, ask: &Ask, text: &str, yes: &str, no: &str) {
        let [w, h] = self.c.room();
        let wide = LARGE.min(w - 40.);
        let (words, quiet) = (strong(20., IVORY), strong(15., LABEL));
        let room = wide - 120.;
        let tall = |p: &Self, s: &str, ink: Ink| {
            if s.is_empty() {
                0.
            } else {
                p.tall(s, room, ink)
            }
        };
        let (a, b) = (tall(self, text, words), tall(self, &ask.about, quiet));
        let least = if a > 0. { 344. } else { 0. };
        let high = (158. + a + if b > 0. { b + 8. } else { 0. } + 24. + 93.).max(least);
        // It ends where the end of a chapter ends: the answers stay in place.
        let [_, top, _, tall] = Win::End.start([w, h]);
        let low = (top + tall - high).min(h - high - 16.).max(60.);
        let r = [(w - wide) / 2., low, wide, high].map(f32::round);
        self.shade(r, 24., 60., 0.8);
        self.moulding(r);
        self.stone(r, 0x6609080e);
        self.engraving(r, 42.);
        let [x, y, ..] = r;
        let middle = x + wide / 2.;
        // The seal of the turn control breaks through the upper edge.
        self.c.medallion(middle, y, false, false);
        let head = [x + 30., y + 68., wide - 60., 48.];
        self.say(head, &ask.title, title(36., IVORY).center());
        self.cross_rule([middle, y + 134.], wide * 0.31);
        let mut at = y + 158.;
        at += self.centred([x + 60., at, room], text, words);
        if b > 0. {
            self.centred([x + 60., at + 8., room], &ask.about, quiet);
        }
        let half = (wide - 80.) / 2.;
        let foot = r[1] + high - 33. - 60.;
        self.banner(
            [x + 32., foot, half, 60.],
            Id::Answer(ask::NO),
            no,
            "Esc",
            false,
        );
        let other = [x + wide - 32. - half, foot, half, 60.];
        self.banner(other, Id::Answer(ask::OK), yes, "Enter", true);
    }
    /// Lines in the middle. Returns their height.
    fn centred(&mut self, [x, y, w]: [f32; 3], s: &str, ink: Ink) -> f32 {
        if s.is_empty() {
            return 0.;
        }
        self.lines([x, y, w], s, 9, ink.center())
    }
    /// A silver line with a garnet in the middle and points at its ends.
    pub(in crate::gate) fn cross_rule(&mut self, [x, y]: [f32; 2], half: f32) {
        for (from, a, b) in [
            (x - half, 0xffa9a7b6, 0xffd8d6e2),
            (x + 16., 0xffd8d6e2, 0xffa9a7b6),
        ] {
            self.run([from, y, half - 16., 1.], &[(0., a), (1., b)]);
        }
        self.c.stud(Stud::Garnet, [x - 9., y - 8.5, 18., 18.]);
        for at in [x - half, x - 16., x + 16., x + half] {
            self.c.stud(Stud::Dot, [at - 3., y - 2.5, 6., 6.]);
        }
    }
    /// A wide answer without a box: a band that fades out, the chief one in
    /// ruby with a garnet at each end.
    pub(in crate::gate) fn banner(&mut self, r: Rect, id: Id, text: &str, key: &str, main: bool) {
        let feel = self.spot(r, id, Traits::TIP, None);
        let r = self.pressed(r, feel);
        let [x, y, w, h] = r;
        let (mid, line) = if main {
            (
                super::blend(0xe078182f, 0xff9a2440, feel.hot),
                super::blend(0xffb8546a, IVORY, feel.hot),
            )
        } else {
            (
                super::blend(0x90302d3a, 0xe0782a41, feel.hot),
                super::blend(0xff6d6b7b, IVORY, feel.hot),
            )
        };
        let thin = |c: u32| c & 0x00ff_ffff;
        self.run(r, &[(0., thin(mid)), (0.5, mid), (1., thin(mid))]);
        for at in [y, y + h - 1.] {
            let ends = [(0., thin(line)), (0.5, line), (1., thin(line))];
            self.run([x, at, w, 1.], &ends);
        }
        let ink = title(
            24.,
            if main || feel.hot > 0.5 {
                IVORY
            } else {
                SILVER
            },
        );
        // Without a key there is no cap and no gap before it.
        let cap = if key.is_empty() {
            -14.
        } else {
            self.cap_wide(key)
        };
        let long = self.wide(text, ink).min(w - cap - 80.);
        let from = x + (w - long - 14. - cap) / 2.;
        self.say([from, y, long + 1., h], text, ink);
        if !key.is_empty() {
            self.cap(from + long + 14., y + h / 2., key);
        }
        if main {
            for at in [x + 14., x + w - 14.] {
                self.c
                    .stud(Stud::Garnet, [at - 7., y + h / 2. - 7., 14., 14.]);
            }
        }
    }
    /// A small window with a bar, for everything that needs more than a click.
    fn small_ask(&mut self, ask: &Ask) {
        let [w, h] = self.c.room();
        let split = matches!(ask.what, What::Split { .. });
        let does = match ask.then {
            Then::Items(Verb::Split) => "Split",
            Then::Items(Verb::Sell) => "Sell",
            Then::Items(Verb::Buy) => "Buy",
            Then::Items(Verb::Drop) => "Drop",
            Then::Drop(Load::Items(Grid::Trader | Grid::Sold), ..) => "Buy",
            Then::Drop(_, Id::Cell(Grid::Trader | Grid::Sold, _), _) => "Sell",
            _ if split => "Move",
            _ => "Save",
        };
        let body = match &ask.what {
            What::Split { .. } => 158.,
            What::Name { .. } => 108.,
            _ => 88.,
        };
        let more = if ask.about.is_empty() || split {
            0.
        } else {
            22.
        };
        let high = 47. + 20. + body + more + 20.;
        let r = [(w - WIDE) / 2., (h - high) * 0.42, WIDE, high].map(f32::round);
        let [x, y, ..] = r;
        self.shade(r, 16., 50., 0.8);
        self.around(r, 0., 1., NIGHT);
        self.around(r, 1., 1., RIM);
        self.around(r, 2., 1., NIGHT);
        self.stone(r, 0x6009080e);
        let bar = [x + 3., y + 3., WIDE - 6., 44.];
        self.run(
            bar,
            &[(0., 0xa068162e), (0.6, 0x48280e18), (1., 0x0014111a)],
        );
        self.fill([x + 8., y + 47., WIDE - 16., 1.], 0xffa9a7b6);
        self.engraving(r, 26.);
        self.cross([x + WIDE - 45., y + 8., 34., 34.], Id::Answer(ask::NO));
        // A number has its verb above and the question beside the picture.
        let head = if split { does } else { ask.title.as_str() };
        let room = [x + 22., y + 3., WIDE - 76., 44.];
        self.say(room, head, title(23.5, IVORY));
        let mut at = y + 67.;
        let inside = [x + 22., WIDE - 44.];
        if more > 0. {
            let line = [inside[0], at - 6., inside[1], 20.];
            self.say(line, &ask.about, strong(15., LABEL));
            at += more;
        }
        let r = [inside[0], at, inside[1], body];
        match &ask.what {
            What::Split { most, entry } => self.split(r, ask, *most, entry, does),
            What::Name { entry } => self.name(r, entry, does),
            _ => {
                let at = [r[0], at, r[2], 44.];
                self.put(at, Id::Ask(1), Traits::NONE);
                self.well(at);
                let side = [at[0] + 14., at[1] + 11., 22., 22.];
                self.c.sign(Sign::Keys, side, LABEL);
                let words = [at[0] + 48., at[1], at[2] - 60., 44.];
                self.say(words, "Press the key you want", strong(16., SILVER));
                let foot = [x + WIDE - 22., at[1] + 58.];
                let no = Button::new(Id::Answer(ask::NO), "Cancel").key("Esc");
                self.button_left_of(foot, no.size(Size::Small));
            }
        }
    }
    fn name(&mut self, [x, y, w, h]: Rect, entry: &Entry, does: &str) {
        let field = [x, y, w, 40.];
        self.field(
            field,
            Id::Field(Field::Question),
            entry,
            "A name",
            true,
            None,
        );
        let off = entry.text().trim().is_empty();
        self.answer(
            [x + w, y + h - 36.],
            does,
            off.then_some("Enter a name first"),
        );
    }
    fn answer(&mut self, at: [f32; 2], does: &str, off: Option<&str>) {
        let b = Button::new(Id::Answer(ask::OK), does).main().key("Enter");
        self.button_left_of(at, b.off(off).size(Size::Middle));
    }
    fn split(&mut self, [x, y, w, h]: Rect, ask: &Ask, most: u16, entry: &Entry, does: &str) {
        let mut from = x;
        if let Some(icon) = ask.icon {
            let item = super::Item::new(icon, Default::default());
            self.thing([x, y, 56., 56.], &item, Default::default());
            from += 70.;
        }
        let box_ = [x + w - 76., y + 5., 76., 46.];
        self.number(box_, entry);
        let room = box_[0] - from - 12.;
        let (ink, quiet) = (strong(17., IVORY), strong(15., LABEL));
        let at = ask.number().map(|n| usize::from(n.saturating_sub(1)));
        let priced = at.and_then(|n| ask.worth.get(n));
        let about = priced.unwrap_or(&ask.about);
        if about.is_empty() {
            self.say([from, y, room, 56.], &ask.title, ink);
        } else {
            self.say([from, y + 6., room, 24.], &ask.title, ink);
            self.say([from, y + 30., room, 20.], about, quiet);
        }
        let end = Digits::new(most.into());
        let long = self.wide(&end, quiet);
        let line = y + 72.;
        self.say([x, line, 12., 28.], "1", quiet);
        self.say([x + w - long - 0.5, line, long + 1., 28.], &end, quiet);
        let track = [x + 22., line, w - 44. - long, 28.];
        self.slider(track, ask::SLIDER, ask.part(), None);
        let foot = y + h - 36.;
        let mut at = x;
        let now = ask.number();
        let half = (most / 2).max(1);
        for (id, text, n) in [
            (ask::ONE, "1", 1),
            (ask::HALF, "Half", half),
            (ask::ALL, "All", most),
        ] {
            let b = Button::new(Id::Answer(id), text).on(now == Some(n));
            at = self.button([at, foot], b.size(Size::Middle)) + 8.;
        }
        let off = now.is_none().then_some("Enter a number first");
        self.answer([x + w, foot], does, off);
    }
    /// The number that can be typed, with its caret or its mark.
    fn number(&mut self, r: Rect, entry: &Entry) {
        let [_, y, _, h] = r;
        self.put(r, Id::Field(Field::Question), Traits::NONE);
        self.fill(r, 0xe8060509);
        self.border(r, IVORY);
        self.border(inner(r, self.one()), RIM);
        let text = entry.text();
        let ink = strong(25., IVORY);
        let long = self.wide(&text, ink);
        let left = r[0] + (r[2] - long) / 2.;
        let upto = |p: &Self, n: usize| {
            let end = text.char_indices().nth(n).map_or(text.len(), |c| c.0);
            left + p.wide(&text[..end], ink)
        };
        let (from, to) = entry.chosen();
        if from != to {
            let (a, b) = (upto(self, from), upto(self, to));
            self.fill([a - 2., y + 8., b - a + 4., h - 16.], 0xff782a41);
        } else if (self.now / 530).is_multiple_of(2) {
            let at = upto(self, entry.caret());
            self.fill([at, y + 9., 1.5, h - 18.], IVORY);
        }
        self.say([left, y, long + 1., h], &text, ink);
    }
}
