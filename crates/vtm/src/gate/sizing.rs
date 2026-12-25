//! The size of the interface and of its text in percent, and which parts of the
//! main screen are shown.
use super::{
    canvas::*,
    interface::{INTERFACE_SIZE, TEXT_SIZE},
    ui::screen::place::Part,
    *,
};

const SIZES: [(&str, [u32; 3]); 2] = [("Interface size", INTERFACE_SIZE), ("Text size", TEXT_SIZE)];
/// What a player can hide, and its name. The question box always comes.
const PARTS: [(Part, &str); 8] = [
    (Part::Party, "Party"),
    (Part::Turns, "Turn order"),
    (Part::Target, "Target"),
    (Part::Word, "Short messages"),
    (Part::Map, "Small map"),
    (Part::Goal, "Current goal"),
    (Part::Log, "Combat log"),
    (Part::Dock, "Actions"),
];
pub(super) fn step(i: usize) -> i32 {
    SIZES[i.min(SIZES.len() - 1)].1[2] as i32
}

impl Settings {
    fn percents(&self) -> [u32; SIZES.len()] {
        [self.interface_size, self.text_size]
    }

    /// Older files hold a size of their own for every part. They are read and
    /// not used any more: one number sets the whole interface.
    pub(super) fn sanitize_sizes(&mut self) {
        let d = Self::default();
        self.pitch_px = d.pitch_px;
        self.portrait_px = d.portrait_px;
        self.figure_px = d.figure_px;
        self.initiative_px = d.initiative_px;
        self.badge_px = d.badge_px;
        self.log_size = d.log_size;
    }

    pub(super) fn resize(&mut self, i: usize, delta: i32) {
        let Some(&(_, [least, most, _])) = SIZES.get(i) else {
            return;
        };
        let next = self.percents()[i]
            .saturating_add_signed(delta)
            .clamp(least, most);
        match i {
            0 => self.interface_size = next,
            _ => self.text_size = next,
        }
    }

    pub(super) fn reset_sizes(&mut self) {
        let d = Self::default();
        self.scale = d.scale;
        self.rows = d.rows;
        self.interface_size = d.interface_size;
        self.text_size = d.text_size;
        self.reset_widths();
    }
}

impl Gate {
    pub(super) fn hud_size_key(&mut self, k: Dik) {
        let n = SIZES.len();
        let i = self.menu.selection.min(n - 1);
        match k {
            Dik::UP => self.menu.selection = (i + n - 1) % n,
            Dik::DOWN | Dik::TAB => self.menu.selection = (i + 1) % n,
            Dik::LEFT => self.adjust(Adjust::Pixels(i, -step(i))),
            Dik::RIGHT => self.adjust(Adjust::Pixels(i, step(i))),
            _ => {}
        }
    }

    pub(super) fn hud_size_panel(&self, c: &mut Canvas) {
        let x = if self.startup { 350 } else { 164 };
        let y = if self.startup { 154 } else { 16 };
        c.panel([x, y, 580, 424]);
        c.txt(x + 24, y + 43, "Interface", SILVER, DISPLAY);
        c.button(
            [x + 306, y + 16, 132, 34],
            "Reset sizes",
            Action::Adjust(Adjust::ResetSizes),
            false,
        );
        c.button([x + 446, y + 16, 110, 34], "Back", Action::Close, false);
        c.line((x + 22, y + 61), (x + 558, y + 61), RIM);
        let values = self.settings.percents();
        for (i, (label, [least, most, step])) in SIZES.into_iter().enumerate() {
            let [lo, hi, step] = [least, most, step].map(|n| n as i32);
            let value = values[i] as i32;
            let at = y + 85 + 35 * i as i32;
            let edit = |n| Action::Adjust(Adjust::Pixels(i, n));
            let line = [x + 22, at - 16, 536, 33];
            let hot = c.zone(line, edit(0));
            let on = i == self.menu.selection;
            if on || hot {
                c.rect(line, if on { 0xff32262f } else { 0xff242129 });
            }
            if on {
                c.rect([x + 22, at - 16, 3, 33], MINT);
            }
            c.txt(x + 32, at + 5, label, if on { IVORY } else { SILVER }, BODY);
            let start = x + 225;
            let width = 240;
            let span = hi - lo;
            let end = (value - lo) * width / span;
            c.rect([start, at - 1, width, 3], RIM);
            c.rect([start, at - 1, end, 3], if on { MINT } else { SILVER });
            c.diamond(start + end, at, 7, INK);
            c.diamond(start + end, at, 5, if on { MINT } else { IVORY });
            if inside([start - 4, at - 14, width + 9, 29], c.cursor) {
                let target = lo + ((c.cursor.0 - start).clamp(0, width) * span + width / 2) / width;
                let target = (target + step / 2) / step * step;
                c.zone([start - 4, at - 14, width + 9, 29], edit(target - value));
            }
            c.button([x + 182, at - 15, 30, 30], "-", edit(-step), false);
            c.button([x + 478, at - 15, 30, 30], "+", edit(step), false);
            let ink = if on { MINT } else { IVORY };
            c.center(x + 533, at + 5, &format!("{value} %"), ink, BODY);
        }
        // What a full window cannot follow, small cards still do.
        let shown = self.shown_percent();
        let (hint, ink) = if shown < self.settings.interface_size {
            let hint = format!("This screen has room for {shown} %. Only cards grow further.");
            (hint, AMBER)
        } else {
            let hint = "Click a track or use the wheel and arrow keys.";
            (hint.to_owned(), SILVER)
        };
        c.center(x + 290, y + 160, &hint, ink, BODY);
        c.line((x + 22, y + 176), (x + 558, y + 176), RIM);
        c.txt(x + 32, y + 205, "Shown on the main screen", IVORY, TITLE);
        let screen = &self.settings.screen;
        for (n, (part, name)) in PARTS.into_iter().enumerate() {
            let n = n as i32;
            let r = [x + 32 + 262 * (n / 4), y + 220 + 37 * (n % 4), 254, 32];
            let on = screen.shows(part);
            let says = format!("{name}: {}", if on { "shown" } else { "hidden" });
            c.button(r, &says, Action::Adjust(Adjust::Part(part)), on);
        }
        c.button(
            [x + 32, y + 375, 516, 32],
            if screen.swapped {
                "Portrait on the right, End Turn on the left"
            } else {
                "Portrait on the left, End Turn on the right"
            },
            Action::Adjust(Adjust::Swap),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_sizes_are_read_and_not_used() {
        for (scale, pitch) in [40, 47, 56].into_iter().enumerate() {
            let mut s: Settings = serde_json::from_str(&format!(
                r#"{{"scale":{scale},"pitch_px":51,"portrait_px":90,"figure_px":50,
                "initiative_px":45,"badge_px":19,"log_size":[400,200]}}"#
            ))
            .unwrap();
            s.sanitize();
            let usual = Settings {
                scale,
                ..Settings::default()
            };
            assert_eq!(s.pitch(), pitch);
            let sizes = |s: &Settings| {
                let icons = [s.portrait_px, s.figure_px, s.initiative_px, s.badge_px];
                (icons, s.log_size)
            };
            assert_eq!(sizes(&s), sizes(&usual));
            let [a, b] = s.cuts;
            assert!(a >= 2 && b >= a + 2 && s.columns() - b >= 2);
        }
    }
    #[test]
    fn sizes_round_trip_clamp_and_reset_without_moving_pins_or_renouncing_rules() {
        let mut s = Settings {
            double_health: true,
            exploding: false,
            log: true,
            tab: 2,
            ..Default::default()
        };
        s.slots[0].reverse();
        s.sanitize();
        let pins = s.slots.clone();
        for (i, (_, [lo, hi, step])) in SIZES.into_iter().enumerate() {
            for (delta, want) in [(i32::MIN, lo), (i32::MAX, hi), (-(step as i32), hi - step)] {
                s.resize(i, delta);
                s.sanitize();
                assert_eq!(s.percents()[i], want);
            }
        }
        let mut t: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        t.sanitize();
        assert_eq!(t, s);
        t.reset_sizes();
        t.sanitize();
        assert_eq!(t.percents(), Settings::default().percents());
        assert_eq!(t.slots, pins);
        assert!(t.double_health && !t.exploding && t.log && t.tab == 2);
    }
    /// Every part has its switch, so nothing hidden is lost. Only the question
    /// box has none.
    #[test]
    fn every_part_can_be_brought_back() {
        let mut g = Gate::new(3, Campaign::default(), None);
        for part in Part::ALL {
            let named = PARTS.iter().any(|p| p.0 == part);
            assert_eq!(named, part != Part::Choice, "{part:?}");
            for want in [part == Part::Choice, true] {
                g.adjust(Adjust::Part(part));
                assert_eq!(g.settings.screen.shows(part), want, "{part:?}");
            }
        }
        g.adjust(Adjust::Swap);
        assert!(g.settings.screen.swapped);
    }
}
