//! The spoken lines of a film: a face, a name and the words at the lower edge of
//! the picture. Long lines turn like pages, sentence by sentence and with the
//! voice, and the strip rests between two lines instead of blinking.
use super::*;
use crate::gate::ui::look::Ink;
use std::ops::Range;
use vtm_game::rpg::conversation::reading::Reading;

/// The strip opens and closes in this time.
const OPEN: f32 = 180.;
const CLOSE: f32 = 260.;
/// Between two lines it stays with the last words for so long.
const HOLD: Ms = 320;
/// New words take so long to reach their full strength, and a new speaker.
/// Neither starts from nothing, so that no strip is ever seen empty.
const TURN: f32 = 140.;
const CAME: f32 = 220.;
const FAINT: f32 = 0.4;

/// The eye is a little ahead of the ear.
const AHEAD: u32 = 120;
/// A shorter sentence stands with its neighbour.
const BRIEF: usize = 32;
/// What the words of a film leave free at the lower edge.
const EDGE: f32 = 34.;
/// Above the words, with half of the name, and below them.
const OVER: f32 = 30.;
const UNDER: f32 = 18.;

/// The words that are seen, whose they are and since when.
#[derive(Clone, Default)]
struct Shown {
    who: String,
    text: String,
    face: Option<Face>,
    /// When the speaker and when the words changed.
    came: Ms,
    turned: Ms,
}
/// What the strip remembers between two pictures.
#[derive(Default)]
pub(super) struct Film {
    shown: Option<Shown>,
    /// How strong it stands in the picture, 0 to 1.
    strength: f32,
    /// The last picture, and the last one in which somebody spoke.
    seen: Ms,
    spoke: Ms,
    /// The line whose pages these are, with the room they were cut for.
    cut: (String, u32),
    pages: Vec<(Range<usize>, f32)>,
}
impl Film {
    pub(super) fn open(&self) -> bool {
        self.shown.is_some()
    }
    pub(super) fn close(&mut self) {
        (self.shown, self.strength) = (None, 0.);
    }
    /// Somebody speaks these words now.
    fn speak(&mut self, who: &str, text: &str, face: Option<Face>, now: Ms) {
        let step = now.saturating_sub(self.seen).min(50) as f32;
        (self.seen, self.spoke) = (now, now);
        self.strength = (self.strength + step / OPEN).clamp(FAINT, 1.);
        match &mut self.shown {
            Some(s) if s.who == who => {
                if s.text != text {
                    (s.text, s.turned) = (text.to_owned(), now);
                }
                s.face = face.or(s.face);
            }
            shown => {
                *shown = Some(Shown {
                    who: who.to_owned(),
                    text: text.to_owned(),
                    face,
                    came: now,
                    turned: now,
                });
            }
        }
    }
    /// Nobody speaks. The last words stay for a moment and leave together with
    /// their ground.
    fn rest(&mut self, now: Ms) {
        let step = now.saturating_sub(self.seen).min(50) as f32;
        self.seen = now;
        if now.saturating_sub(self.spoke) > HOLD {
            self.strength -= step / CLOSE;
        }
        if self.strength <= 0. {
            self.close();
        }
    }
    /// The page of a line that is heard, `t` of the whole being over.
    fn page<'t>(&mut self, text: &'t str, room: f32, t: f32, high: &dyn Fn(&str) -> u8) -> &'t str {
        let room = room.to_bits();
        if self.cut.0 != text || self.cut.1 != room {
            let reading = Reading::of(text);
            self.pages = pages(text, &reading, high)
                .into_iter()
                .map(|r| {
                    let from = if r.start == 0 {
                        0.
                    } else {
                        reading.at(r.start)
                    };
                    (r, from)
                })
                .collect();
            self.cut = (text.to_owned(), room);
        }
        let now = self.pages.iter().rev().find(|(_, from)| *from <= t);
        let page = now.or(self.pages.first());
        page.map_or(text, |(r, _)| text[r.clone()].trim())
    }
}
#[cfg(test)]
impl Film {
    pub(in crate::gate) fn test_shown(&self) -> Option<(&str, &str, f32)> {
        let s = self.shown.as_ref()?;
        Some((&s.who, &s.text, self.strength))
    }
}
/// From the faint beginning to the full strength.
fn since(began: Ms, now: Ms, long: f32) -> f32 {
    let t = now.saturating_sub(began) as f32 / long;
    (FAINT + (1. - FAINT) * t).min(1.)
}

/// Where a part of a line can end: the nearer to the middle the better, and
/// better after a sentence than between two words.
fn seam(s: &str) -> Option<usize> {
    let long = s.len() as f32;
    let cost = |i: usize| {
        let end = s[..i]
            .trim_end_matches(['"', '”', '’', '\''])
            .chars()
            .last();
        let kind = match end {
            Some('.' | '!' | '?' | '…') => 0.,
            Some(',' | ';' | ':' | '–' | '—') => 0.12,
            _ => 0.3,
        };
        (i as f32 / long - 0.5).abs() + kind
    };
    let ends = s.match_indices(' ').map(|(i, _)| i);
    ends.filter(|i| *i > 0 && !s[*i..].trim().is_empty())
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
}
/// A sentence in parts of no more than two rows.
fn halves(text: &str, part: Range<usize>, high: &dyn Fn(&str) -> u8, out: &mut Vec<Range<usize>>) {
    let s = &text[part.clone()];
    match seam(s) {
        Some(i) if high(s.trim()) > 2 => {
            halves(text, part.start..part.start + i, high, out);
            halves(text, part.start + i..part.end, high, out);
        }
        _ => out.push(part),
    }
}
/// A line in pages that follow each other under the picture. Every sentence has
/// its own, but short ones stand together. `high` counts the rows of some words.
fn pages(text: &str, reading: &Reading, high: &dyn Fn(&str) -> u8) -> Vec<Range<usize>> {
    let mut parts = vec![];
    let mut from = 0;
    let ends = reading.sentences.iter().skip(1).map(|s| s.text.start);
    for end in ends.chain([text.len()]) {
        halves(text, from..end, high, &mut parts);
        from = end;
    }
    let brief = |r: &Range<usize>| text[r.clone()].trim().len() < BRIEF;
    let mut out: Vec<Range<usize>> = vec![];
    for part in parts {
        if let Some(last) = out.last_mut() {
            let rows = high(text[last.start..part.end].trim());
            if rows == 1 || rows == 2 && (brief(last) || brief(&part)) {
                last.end = part.end;
                continue;
            }
        }
        out.push(part);
    }
    out
}

/// Where the parts of a spoken line stand under the picture of a film.
struct Strip {
    /// The dark ground of the words.
    ground: Rect,
    /// None for whom the game has no picture.
    face: Option<Rect>,
    words: [f32; 3],
    /// Room for the buttons beside the words, or else below them.
    beside: bool,
}
impl Strip {
    fn new([sw, sh]: [f32; 2], lead: f32, face: bool) -> Self {
        let w = (sw - 48.).min(1160.);
        let x = ((sw - w) / 2.).round();
        let beside = sw >= w + 520.;
        let low = sh - EDGE - if beside { 0. } else { 42. };
        // One row stands where the first of two does.
        let high = OVER + lead * 2. + UNDER;
        let ground = [x, low - high, w, high];
        let k = if sh < 700. { 0.72 } else { 1. };
        let face = face.then_some([x, low - 146. * k, 122. * k, 146. * k]);
        let left = x + face.map_or(28., |r| r[2] + 26.);
        Self {
            ground,
            face,
            // The ground is gone at its right end, so no word stands there.
            words: [left, low - high + OVER, x + w * 0.93 - left],
            beside,
        }
    }
    /// How much of the picture it covers from below, in units.
    fn high() -> f32 {
        EDGE + 146.
    }
}
/// The part of the height that a spoken line covers in a picture so many units
/// high.
pub(in crate::gate) fn covers(sh: f32) -> f32 {
    (Strip::high() / sh.max(1.)).clamp(0.08, 0.34)
}

fn ink() -> Ink {
    plain(24., IVORY).dark()
}

/// A spoken line of a film: the face, the name and the words on a dark ground
/// that fades into the picture. The buttons come when the hand moves. Gives back
/// what it covers.
pub(super) fn film(g: &Gate, p: &mut Paint<'_, '_>, board: &Board, [sw, sh]: [f32; 2]) -> Rect {
    let (ink, now) = (ink(), p.now);
    let lead = p.lead(ink);
    let mut film = std::mem::take(&mut p.ui.screen.windows.talk.film);
    let who = heading(board, Cue::Mine);
    let mut face = p.ui.screen.windows.talk.face;
    if face.is_none() {
        // The picture of the same speaker is only being drawn again.
        face = film
            .shown
            .as_ref()
            .filter(|s| s.who == who)
            .and_then(|s| s.face);
    }
    let strip = Strip::new([sw, sh], lead, face.is_some());
    let text = match g.story.lens.spoken(AHEAD) {
        Some(t) => {
            let room = strip.words[2];
            let high = |s: &str| (p.tall(s, room, ink) / lead).round().min(9.) as u8;
            film.page(&board.text, room, t, &high)
        }
        None => &board.text,
    };
    film.speak(who, text, face, now);
    paint(p, &film, &strip, [sw, sh]);
    p.ui.screen.windows.talk.film = film;

    let [gx, gy, gw, gh] = strip.ground;
    p.put(strip.ground, other(BAND), Traits::NONE);
    let state = &p.ui.screen.windows.talk;
    let (refused, awake) = (state.refused, state.awake());
    if let Some((_, why)) = refused {
        let ink = strong(15., AMBER).center().dark();
        p.say([0., gy - 64., sw, 24.], why, ink);
    }
    let up = if strip.beside {
        gy + (gh - Size::Small.high()) / 2.
    } else {
        sh - EDGE + 6. - Size::Small.high()
    };
    let any = !board.earlier.is_empty();
    p.faded(awake, |p| {
        let skip = Push::new(other(SKIP), "Skip").key("Esc");
        let x = p.button_left_of([sw - 28., up], skip.size(Size::Small)) - 10.;
        let next = Push::new(other(NEXT), "Next").key("Space");
        p.button_left_of([x, up], next.size(Size::Small));
        if any {
            let back = Push::new(other(BACK), "What was said").key("Wheel");
            p.button([28., up], back.size(Size::Small));
        }
    });
    let top = strip.face.map_or(gy, |r| r[1]).min(gy);
    [gx, top, gw, gy + gh - top]
}

/// A pause between two lines: the last words rest, and then the strip goes.
pub(super) fn pause(p: &mut Paint<'_, '_>, screen: [f32; 2]) {
    let now = p.now;
    let mut film = std::mem::take(&mut p.ui.screen.windows.talk.film);
    film.rest(now);
    if let Some(face) = film.shown.as_ref().map(|s| s.face.is_some()) {
        let strip = Strip::new(screen, p.lead(ink()), face);
        paint(p, &film, &strip, screen);
    }
    p.ui.screen.windows.talk.film = film;
}

/// What the strip shows now.
fn paint(p: &mut Paint<'_, '_>, film: &Film, strip: &Strip, [sw, sh]: [f32; 2]) {
    let Some(shown) = &film.shown else {
        return;
    };
    let (now, still, ink) = (p.now, p.ui.motion.less, ink());
    let words = since(shown.turned, now, TURN);
    let came = since(shown.came, now, CAME);
    let [_, gy, ..] = strip.ground;
    let [tx, ty, tw] = strip.words;
    let slide = if still {
        0.
    } else {
        (1. - came).powi(2) * -28.
    };
    let down = ((p.lead(ink) * 2. - p.tall(&shown.text, tw, ink)) / 2.).max(0.);
    p.faded(film.strength, |p| {
        // Dark enough to read on snow, and no box.
        p.fall(
            [0., gy - 70., sw, sh - gy + 70.],
            &[(0., 0), (1., 0x9a04030a)],
        );
        ground(p, strip.ground);
        p.faded(came, |p| {
            if let Some([x, y, w, h]) = strip.face {
                let r = [x + slide, y, w, h];
                portrait(p, r, shown.face);
                for (a, b) in [(0., 0.), (w, 0.), (0., h), (w, h)] {
                    p.garnet(r[0] + a, r[1] + b, 5.);
                }
            }
            let long = p.wide(&shown.who, title(21., IVORY)) + 48.;
            let r = [tx - 6. + slide, gy - 19., long, 37.];
            plate(p, r, &shown.who, 21., 5.5);
        });
        p.faded(words, |p| {
            p.lines([tx, ty + down, tw], &shown.text, 40, ink)
        });
    });
}

/// The ground of the words: night with a breath of wine, between two silver
/// rules that leave to the right like the ground itself.
fn ground(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    p.run(
        [x, y, w, h],
        &[(0., 0xe00b0811), (0.6, 0xc80a0810), (1., 0x000a0810)],
    );
    p.run([x, y, w * 0.55, h], &[(0., 0x705f1b30), (1., 0x005f1b30)]);
    for (at, up) in [(y, 1.), (y + h, -1.)] {
        p.run(
            [x, at, w, 1.5],
            &[(0., 0xffc9c7d6), (0.55, 0xc877758a), (1., 0x0077758a)],
        );
        p.run(
            [x, at + 4. * up, w * 0.8, 1.],
            &[(0., 0xb08f2a48), (1., 0x008f2a48)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows of forty letters.
    fn high(s: &str) -> u8 {
        s.len().div_ceil(40) as u8
    }
    fn cut(text: &str) -> Vec<&str> {
        pages(text, &Reading::of(text), &high)
            .into_iter()
            .map(|r| text[r].trim())
            .collect()
    }

    #[test]
    fn every_sentence_has_its_page_and_short_ones_share() {
        let line = "Come then. Kill me if thou can. I await the sacrament of thy blade, \
                    and the chains of Orsi the betrayer. Strike.";
        let pages = cut(line);
        assert_eq!(pages[0], "Come then. Kill me if thou can.");
        assert!(pages.iter().all(|p| high(p) <= 2 && !p.is_empty()));
        assert_eq!(pages.join(" "), line, "no word is lost");
    }
    #[test]
    fn a_sentence_without_an_end_is_cut_between_words() {
        let line = "and so the night went on over the roofs of the old town while nobody \
                    in the whole of the quarter dared to light a lamp or speak a word";
        let pages = cut(line);
        assert!(pages.len() > 1 && pages.iter().all(|p| high(p) <= 2));
        assert_eq!(pages.join(" "), line);
        assert_eq!(cut("Aye."), ["Aye."]);
        assert_eq!(cut(""), [""]);
        let one = "x".repeat(200);
        assert_eq!(cut(&one), [one.as_str()], "one word stays whole");
    }
    #[test]
    fn pages_turn_with_the_voice() {
        let line =
            "I await the sacrament of thy blade tonight. And the chains of Orsi the betrayer.";
        let mut film = Film::default();
        assert!(film.page(line, 400., 0., &high).starts_with("I await"));
        assert!(film.page(line, 400., 0.2, &high).starts_with("I await"));
        assert!(film.page(line, 400., 0.8, &high).starts_with("And the"));
        assert!(film.page(line, 400., 1., &high).starts_with("And the"));
        assert_eq!(film.page("Aye.", 400., 0.9, &high), "Aye.");
    }
    #[test]
    fn the_strip_is_never_empty_and_rests_between_lines() {
        let mut film = Film::default();
        film.speak("Luther", "I am he.", None, 1000);
        let (_, text, strength) = film.test_shown().unwrap();
        assert!(text == "I am he." && strength >= FAINT);
        for now in (1020..1400).step_by(20) {
            film.speak("Luther", "I am he.", None, now);
        }
        assert_eq!(film.test_shown().unwrap().2, 1.);
        // A short pause changes nothing, and the next line follows on it.
        for now in (1400..1640).step_by(20) {
            film.rest(now);
            assert_eq!(film.test_shown().unwrap(), ("Luther", "I am he.", 1.));
        }
        film.speak("Christof", "Aye.", None, 1640);
        assert_eq!(film.test_shown().unwrap(), ("Christof", "Aye.", 1.));
        // A long one lets it go together with its words.
        let mut before = 1.;
        for now in (1660..2400).step_by(20) {
            film.rest(now);
            let strength = film.test_shown().map_or(0., |s| s.2);
            assert!(strength <= before);
            before = strength;
        }
        assert!(film.test_shown().is_none());
    }
}
