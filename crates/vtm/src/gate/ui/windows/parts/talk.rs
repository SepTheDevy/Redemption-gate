//! Talks: who speaks, what is said and what can be answered. A talk is no
//! window: a calm band stands at the lower edge of the running scene.
use super::*;
use crate::gate::{
    Action, Unit,
    portrait::Face,
    prague::{dialogue::Cue, speaker_name},
    story::talk::{Board, Press, Reply as Answer},
    ui::{
        gesture::Ms,
        look::{Button as Push, Size, hue::*, plain, sign::Sign, strong, title},
        spot::Track,
        tip::Row,
    },
};

mod film;
pub(in crate::gate) use film::covers;
use film::film;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;

/// The scene around the band and the band itself: a click there goes on.
const SCENE: u16 = 6900;
const BAND: u16 = 6901;
const NEXT: u16 = 6902;
const SKIP: u16 = 6903;
/// Opens and closes what was said before.
const BACK: u16 = 6904;
const SHUT: u16 = 6905;
const PAGE: u16 = 6906;
/// The menu, while something waits for an answer. Escape does nothing there.
const MENU: u16 = 6907;
/// The members of the group, from here on.
const WHO: u16 = 6910;

const SPOKEN: Track = Track::List(List::Spoken);
const ANSWERS: Track = Track::List(List::Answers);
/// Words of an answer that was given before.
const GIVEN: u32 = 0xffa5a2b1;
const FOOT: f32 = 46.;
/// After an answer going on waits this long.
const REST: Ms = 350;
/// How long the foot says why nothing was saved.
const TOLD: Ms = 4000;
/// Buttons of a film leave the picture when the hand rests for so long, and
/// how long they take to go.
const CALM: Ms = 3200;
const LEAVE: Ms = 500;

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// The clock of the interface, noted in every frame. The short calm of
    /// new answers is counted on it.
    now: Ms,
    /// When an answer was given. The second click of a double click on it must
    /// not skip the first line of the reply.
    answered: Option<Ms>,
    /// Somebody wanted to save or load, when, and why it was not possible.
    refused: Option<(Ms, &'static str)>,
    board: Option<Board>,
    face: Option<Face>,
    /// What was said before lies open.
    back: bool,
    /// Pages by which the keys turn it.
    turn: f32,
    /// It was just opened, or other words are spoken now.
    newest: bool,
    top: bool,
    /// When the hand moved last, and where to. A scene that begins counts.
    stirred: Ms,
    hand: [f32; 2],
    scene: bool,
    /// The spoken line under the picture of a film.
    film: film::Film,
}
impl State {
    /// How strong the buttons of a film stand in the picture, 0 to 1.
    pub(in crate::gate) fn awake(&self) -> f32 {
        let calm = self.now.saturating_sub(self.stirred);
        let left = (CALM + LEAVE).saturating_sub(calm);
        (left as f32 / LEAVE as f32).min(1.)
    }
    /// The last words of a film still stand under its picture.
    pub(super) fn rests(&self) -> bool {
        self.film.open()
    }

    fn answer(&mut self, press: Press) -> Vec<Does> {
        self.answered = Some(self.now);
        pressed(press)
    }
    fn go_on(&self) -> Vec<Does> {
        match self.answered {
            Some(t) if self.now.saturating_sub(t) < REST => vec![],
            _ => pressed(Press::Next),
        }
    }
    fn open_back(&mut self) {
        let any = self.board.as_ref().is_some_and(|b| !b.earlier.is_empty());
        self.newest |= any && !self.back;
        self.back |= any;
    }
}
#[cfg(test)]
impl State {
    pub(in crate::gate) fn test_board(&self) -> Option<&Board> {
        self.board.as_ref()
    }
    /// Who is seen to say what under the picture of a film, and how strongly.
    pub(in crate::gate) fn test_film(&self) -> Option<(&str, &str, f32)> {
        self.film.test_shown()
    }
    pub(in crate::gate) fn test_back(&self) -> bool {
        self.back
    }
    pub(in crate::gate) fn test_refused(&self) -> bool {
        self.refused.is_some()
    }
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Press(Press),
}
pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    let Deed::Press(press) = d;
    // The talk decides what it means; the scene takes it with its next step.
    if let Some(action) = g.talk_press(press, g.ui.wire.now) {
        g.ui.wire.scene.get_or_insert(action);
    }
}
fn pressed(press: Press) -> Vec<Does> {
    vec![Does::Order(Order::Deed(super::Deed::Talk(Deed::Press(
        press,
    ))))]
}
/// The way to the saves, the settings and out of the game. The talk waits.
fn menu() -> Vec<Does> {
    vec![Does::Act(Action::Open(Panel::Menu))]
}
fn other(n: u16) -> Id {
    Id::Button(Button::Other(n))
}

pub struct Own;
impl Page for Own {
    fn touch(&self, _: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let s = &mut s.windows.talk;
        match (t.kind, t.id) {
            (Kind::Wheel(steps), _) if steps > 0. => s.open_back(),
            (Kind::Wheel(_), _) => s.back = false,
            (Kind::Click(1), Id::Row(List::Answers, i)) => {
                return s.answer(Press::Reply(i as usize));
            }
            (Kind::Click(_), Id::Button(Button::Other(n))) => match n {
                SCENE | BAND if s.back => s.back = false,
                SCENE | BAND | NEXT => return s.go_on(),
                SKIP => return pressed(Press::Escape),
                MENU => return menu(),
                BACK if s.back => s.back = false,
                BACK => s.open_back(),
                SHUT => s.back = false,
                _ => {}
            },
            _ => {}
        }
        vec![]
    }
    fn tip(&self, _: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let board = s.windows.talk.board.as_ref()?;
        let tip = |title: &str, text: String| Tip {
            title: title.to_owned(),
            rows: vec![Row::Text(text)],
            ..Tip::default()
        };
        match id {
            Id::Button(Button::Other(n)) if n >= WHO => {
                let who = board.group.get(usize::from(n - WHO))?;
                Some(tip(&who.name, who.why.to_owned()))
            }
            _ => None,
        }
    }
    /// A talk takes all its keys, so that nothing answers behind its back.
    fn press(&self, g: &Gate, s: &mut view::State, k: Dik, _: Mods) -> Option<Vec<Does>> {
        g.story.talk.as_ref()?;
        let s = &mut s.windows.talk;
        match g.bound_key(k) {
            Some(Action::Load)
                if g.saves
                    .as_ref()
                    .is_some_and(|d| !d.join("quick.json").exists()) =>
            {
                s.refused = Some((s.now, "There is no quicksave yet."));
                return Some(vec![]);
            }
            Some(Action::Load) => return Some(vec![Does::Act(Action::Load)]),
            Some(Action::Save) => {
                s.refused = Some((s.now, NO_SAVE));
                return Some(vec![]);
            }
            _ => {}
        }
        let press = match k {
            Dik::ESCAPE | Dik::SPACE | Dik::RETURN | Dik::NUMPADENTER if s.back => {
                s.back = false;
                return Some(vec![]);
            }
            Dik::PRIOR | Dik::UP => {
                if s.back {
                    s.turn += 1.;
                } else {
                    s.open_back();
                }
                return Some(vec![]);
            }
            Dik::NEXT | Dik::DOWN => {
                s.turn -= 1.;
                return Some(vec![]);
            }
            Dik::SPACE | Dik::RETURN | Dik::NUMPADENTER => return Some(s.go_on()),
            Dik::ESCAPE => Press::Escape,
            Dik(n @ 2..=10) => return Some(s.answer(Press::Digit(n - 1))),
            _ => return None,
        };
        Some(pressed(press))
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let s = &mut s.windows.talk;
        // Without a frame behind it there is no clock to count the calm on.
        if s.now == 0 {
            return;
        }
        let board = g.talk_board(s.now);
        let words = |b: &Option<Board>| b.as_ref().map(|b| (b.speaker.clone(), b.text.clone()));
        s.top |= words(&s.board) != words(&board);
        let whose = board.as_ref().and_then(|b| face(g, &b.speaker));
        s.face = whose.filter(|f| g.hud.views.ready(*f));
        s.board = board;
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let now = g.ui.wire.now;
        let (hand, scene) = (g.ui.gesture.at, g.cinematic());
        let s = &mut g.ui.screen.windows.talk;
        s.now = now;
        if hand != s.hand || scene && !s.scene {
            (s.hand, s.stirred) = (hand, now);
        }
        s.scene = scene;
        if !scene {
            s.film.close();
        }
        if g.story.talk.is_none() {
            (s.board, s.back, s.refused) = (None, false, None);
        }
        if s.refused.is_some_and(|(t, _)| now.saturating_sub(t) > TOLD) {
            s.refused = None;
        }
    }
}

/// Keys that would answer or go on in a talk that a window covers.
pub(in crate::gate) fn covered(g: &Gate, k: Dik) -> bool {
    let goes_on = matches!(k, Dik::SPACE | Dik::RETURN | Dik::NUMPADENTER | Dik(2..=10));
    goes_on && g.story.talk.is_some()
}

/// Who speaks at this moment and has not sat for a portrait yet.
pub(in crate::gate) fn missing(g: &mut Gate) -> Option<Face> {
    let board = g.talk_board(g.ui.wire.now)?;
    face(g, &board.speaker).filter(|f| !g.hud.views.ready(*f))
}
/// The picture of who speaks. None where the game has none.
fn face(g: &Gate, speaker: &str) -> Option<Face> {
    // Christof chooses where nobody speaks.
    let name = if speaker.is_empty() {
        Person::Christof.name()
    } else {
        speaker_name(speaker)
    };
    let standing = g.units.iter().find(|u| u.name() == name);
    if let Some(unit) = standing {
        return Some(unit.portrait());
    }
    if name == "Anezka" && g.ally.is_some() {
        return Some(Face::Anezka);
    }
    if let Some(person) = Person::called(name) {
        return Some(Face::Companion(person));
    }
    // Whoever is not here lends the key of the hero, and that is no face.
    let key = g.story.heard?;
    let own = g.units.iter().any(|u| u.person.is_some() && u.key == key);
    (!own).then_some(Face::Cast(key))
}

/// Draws the talk over the running scene. Nothing while a shop is open.
pub(in crate::gate) fn over(g: &Gate, p: &mut Paint<'_, '_>) {
    let (w, h) = g.layout().pixels;
    let unit = p.c.unit();
    let screen = [w as f32 / unit, h as f32 / unit];
    let Some(talk) = &g.story.talk else {
        if g.story.shop.is_some() {
            // The last line goes with its picture.
            p.ui.screen.windows.talk.film.close();
        } else if let Some(board) = p.ui.screen.windows.talk.board.take() {
            film(g, p, &board, screen);
            p.ui.screen.windows.talk.board = Some(board);
        } else if g.cinematic() {
            film::pause(p, screen);
        } else {
            p.ui.screen.windows.talk.film.close();
        }
        return;
    };
    p.put([0., 0., screen[0], screen[1]], other(SCENE), Traits::NONE);
    // A pause of the scene: only its bands.
    if talk.silent() {
        let called = g.subtitled() && g.story.originals.bark().is_some();
        match p.ui.screen.windows.talk.board.take() {
            Some(board) if called => {
                film(g, p, &board, screen);
                p.ui.screen.windows.talk.board = Some(board);
            }
            _ => quiet(g, p, talk.cue, screen),
        }
        return;
    }
    let Some(board) = p.ui.screen.windows.talk.board.take() else {
        return;
    };
    let r = if g.subtitled() && board.answers.is_empty() {
        film(g, p, &board, screen)
    } else {
        p.ui.screen.windows.talk.film.close();
        let lay = Lay::new(p, &board, talk.cue, screen);
        band(g, p, &board, talk.cue, &lay);
        lay.r
    };
    if p.ui.screen.windows.talk.back {
        history(p, &board, r, screen);
    }
    p.ui.screen.windows.talk.board = Some(board);
}

/// The name of the speaker on wine, held by two garnets.
fn plate(p: &mut Paint<'_, '_>, r: Rect, name: &str, size: f32, gem: f32) {
    p.around(r, 1., 3., 0x66000000);
    p.fall(r, &[(0., 0xff5f1b30), (1., 0xff2f0d19)]);
    p.around(r, 0., 1., NIGHT);
    p.border(r, SILVER);
    let ink = title(size, IVORY).center();
    p.say([r[0] + 12., r[1], r[2] - 24., r[3]], name, ink);
    p.garnet(r[0], r[1] + r[3] / 2., gem);
    p.garnet(r[0] + r[2], r[1] + r[3] / 2., gem);
}

fn quiet(g: &Gate, p: &mut Paint<'_, '_>, cue: Cue, [sw, sh]: [f32; 2]) {
    const INK: u32 = 0xff0c0a10;
    if cue == Cue::Collapse {
        let all = if g.subtitled() {
            [0., 0., sw, sh]
        } else {
            [0., 40., sw, sh - 90.]
        };
        p.fill(all, 0xe106040a);
    }
    if g.subtitled() {
        if cue == Cue::Collapse {
            p.ui.screen.windows.talk.film.close();
        } else {
            film::pause(p, [sw, sh]);
        }
        let up = sh - 34. - Size::Small.high();
        let awake = p.ui.screen.windows.talk.awake();
        p.faded(awake, |p| {
            let skip = Push::new(other(SKIP), "Skip").key("Esc");
            p.button_left_of([sw - 28., up], skip.size(Size::Small));
        });
        return;
    }
    p.fill([0., 0., sw, 40.], INK);
    let ink = strong(15., SILVER).center();
    p.say([0., 0., sw, 40.], g.campaign.title(), ink);
    p.fill([0., sh - 50., sw, 50.], INK);
    let skip = Push::new(other(SKIP), "Skip").key("Esc");
    p.button_left_of([sw - 20., sh - 43.], skip);
}

/// Where everything of the band stands.
struct Lay {
    r: Rect,
    /// None for whom the game has no picture: an empty box says nothing.
    face: Option<Rect>,
    plate: Rect,
    /// The line and the answers, above the foot.
    body: Rect,
    words: f32,
    text: f32,
    /// From the top of the body to the first answer.
    rows: f32,
    high: Vec<f32>,
    /// All of the body; more than it shows scrolls.
    full: f32,
    /// The width of the column of the group.
    who: f32,
}
const WHO_WIDE: f32 = 282.;
/// From the left edge of a row to its words.
const LEAD_IN: f32 = 104.;

impl Lay {
    fn new(p: &Paint<'_, '_>, board: &Board, cue: Cue, [sw, sh]: [f32; 2]) -> Self {
        let bw = (sw - 32.).min(1240.);
        let bx = ((sw - bw) / 2.).round();
        let ink = plain(20., IVORY);
        let waiting = !board.answers.is_empty();
        let column = waiting && board.group.len() > 1 && bw >= 1000.;
        let seen = p.ui.screen.windows.talk.face.is_some() || heart(board, cue);
        let measure = |small: bool| {
            let (pw, ph, pad) = if small {
                (64., 72., 24.)
            } else {
                (152., 182., 30.)
            };
            let who = if column && !small { WHO_WIDE } else { 0. };
            let tx = if small || !seen {
                bx + pad
            } else {
                bx + pad + pw + 26.
            };
            let tw = bx + bw - pad - tx;
            let text = p.tall(&board.text, tw, ink);
            // From the top of the band to the line, and from there to the
            // answers, which stay below the portrait.
            let above = if small { 44. } else { 48. };
            let rows = if small || !seen {
                text + if small { 12. } else { 20. }
            } else {
                (text + 16.).max(150. - above)
            };
            let wide = bw - 2. * pad - if who > 0. { who + 30. } else { 0. };
            let high: Vec<f32> = board
                .answers
                .iter()
                .map(|a| {
                    let room = wide - LEAD_IN - right_of(p, a) - 16.;
                    (told_high(p, a, room) + 16.).max(40.)
                })
                .collect();
            let answers: f32 = high.iter().sum();
            let group = if who > 0. {
                34. + 62. * board.group.len() as f32
            } else {
                0.
            };
            let full = if waiting {
                rows + answers.max(group) + 10.
            } else {
                rows
            };
            (small, [pw, ph, pad], who, [tx, tw], above, rows, high, full)
        };
        // Room above the band for the portrait.
        let most = |small: bool| sh - 22. - if small { 44. } else { 64. };
        let mut m = measure(sh < 700.);
        if !m.0 && m.4 + m.7 + FOOT > most(false) {
            m = measure(true);
        }
        let (small, [pw, ph, pad], who, [tx, tw], above, rows, high, full) = m;
        // The body ends two units above the foot.
        let h = (above + full + FOOT + 2.).min(most(small)).ceil();
        let by = sh - 22. - h;
        let up = if small { 36. } else { 40. };
        let face = seen.then_some([bx + pad, by - up, pw, ph]);
        let name = heading(board, cue);
        let px = match face {
            Some(r) => r[0] + pw + if small { 16. } else { 26. },
            None => bx + pad,
        };
        let ink = title(26., IVORY);
        let long = (p.wide(name, ink) + 56.).min(bx + bw - 16. - px);
        let plate = [px, by - 22., long, 46.];
        Self {
            r: [bx, by, bw, h],
            face,
            plate,
            body: [bx + pad, by + above, bw - 2. * pad, h - above - FOOT - 2.],
            words: tx - bx - pad,
            text: tw,
            rows,
            high,
            full,
            who,
        }
    }
}

fn heart(board: &Board, cue: Cue) -> bool {
    cue == Cue::HeartChoice && !board.answers.is_empty()
}

fn heading(board: &Board, cue: Cue) -> &str {
    if heart(board, cue) {
        "Lucretia’s heart"
    } else if board.speaker.is_empty() {
        "Choose a reply"
    } else {
        speaker_name(&board.speaker)
    }
}

/// How high the words of an answer stand, with what it stakes.
fn told_high(p: &Paint<'_, '_>, a: &Answer, room: f32) -> f32 {
    let words = p.tall(&a.text, room, plain(18., IVORY));
    let under = a.risk.as_ref().map(|r| {
        let ink = plain(14., LABEL);
        p.tall(&r.told(), room, ink) + 2.
    });
    words + under.unwrap_or(0.)
}

/// What stands at the right end of a row.
fn right_of(p: &Paint<'_, '_>, a: &Answer) -> f32 {
    let mut wide = 0.;
    if let Some(risk) = &a.risk {
        wide += 76. + p.wide(risk.skill, strong(15., LABEL)) + 12.;
    }
    if a.said {
        wide += p.wide("said before", plain(15., GIVEN)) + 14.;
    }
    wide
}

fn band(g: &Gate, p: &mut Paint<'_, '_>, board: &Board, cue: Cue, lay: &Lay) {
    let [bx, by, bw, bh] = lay.r;
    // The scene steps back behind the band.
    let bottom = by + bh + 22.;
    p.fall(
        [0., by - 90., bx * 2. + bw, bottom - by + 90.],
        &[(0., 0), (1., 0xb004030a)],
    );
    p.stand(lay.r);
    p.put(lay.r, other(BAND), Traits::NONE);
    body(g, p, board, lay);
    foot(p, board, lay);
    if let Some(r) = lay.face {
        portrait(p, r, p.ui.screen.windows.talk.face);
    }
    plate(p, lay.plate, heading(board, cue), 26., 7.);
}

/// The face of the speaker, or the heart that is spoken about.
fn portrait(p: &mut Paint<'_, '_>, r: Rect, face: Option<Face>) {
    p.around(r, 1., 4., 0x66000000);
    p.fall(r, &[(0., 0xff3a1424), (1., 0xff121017)]);
    // A face is square: the box shows its middle.
    let side = r[2].max(r[3]);
    let square = [
        r[0] + (r[2] - side) / 2.,
        r[1] + (r[3] - side) / 2.,
        side,
        side,
    ];
    let drawn = p.cut(r, |p| {
        face.is_some_and(|f| p.c.bust(f, square.map(|v| v.round() as i32), false))
    });
    if !drawn {
        let small = r[2] * 0.5;
        let at = [r[0] + (r[2] - small) / 2., r[1] + (r[3] - small) / 2.];
        p.c.sign(Sign::Heart, [at[0], at[1], small, small], 0xff8d8a9a);
    }
    p.around(r, 0., 1., NIGHT);
    p.border(r, SILVER);
}

fn body(g: &Gate, p: &mut Paint<'_, '_>, board: &Board, lay: &Lay) {
    let [x, y, w, h] = lay.body;
    if std::mem::take(&mut p.ui.screen.windows.talk.top) {
        p.ui.scrolls.set(ANSWERS, 0., p.now);
    }
    let draw = |p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3]| {
        p.lines(
            [x + lay.words, y, lay.text],
            &board.text,
            40,
            plain(20., IVORY),
        );
        if board.answers.is_empty() {
            return;
        }
        let wide = if lay.who > 0. { w - lay.who - 30. } else { w };
        let mut at = y + lay.rows;
        for (i, (a, high)) in board.answers.iter().zip(&lay.high).enumerate() {
            answer(p, i, a, [x, at, wide, *high]);
            at += high;
        }
        if lay.who > 0. {
            group(g, p, board, [x + wide + 30., y + lay.rows, lay.who]);
        }
    };
    if lay.full <= h + 0.5 {
        draw(p, [x, y, w]);
    } else {
        p.scroll(ANSWERS, lay.body, lay.full, |p, [x, y, w, _], _| {
            draw(p, [x, y, w]);
        });
    }
}

fn answer(p: &mut Paint<'_, '_>, i: usize, a: &Answer, r: Rect) {
    let [x, y, w, h] = r;
    p.row(
        r,
        Id::Row(List::Answers, i as u32),
        Traits::NONE,
        false,
        None,
    );
    let middle = y + h / 2.;
    if a.number <= 9 {
        p.cap(x + 18., middle, &a.number.to_string());
    }
    if a.said {
        p.c.sign(Sign::Check, [x + 66., middle - 10., 20., 20.], GIVEN);
    } else if a.risk.is_some() {
        p.c.sign(Sign::Die, [x + 66., middle - 10., 20., 20.], SILVER);
    } else {
        p.c.diamond(x + 76., middle, 3., LABEL);
    }
    let ink = plain(18., if a.said { GIVEN } else { IVORY });
    let room = w - LEAD_IN - right_of(p, a) - 16.;
    let top = middle - told_high(p, a, room) / 2.;
    let under = top + p.tall(&a.text, room, ink) + 2.;
    p.lines([x + LEAD_IN, top, room], &a.text, 9, ink);
    if let Some(risk) = &a.risk {
        let ink = plain(14., LABEL);
        p.lines([x + LEAD_IN, under, room], &risk.told(), 9, ink);
    }
    let mut end = x + w - 12.;
    if let Some(risk) = &a.risk {
        let number = risk.number();
        p.say([end - 64., y, 64., h], &number, strong(18., IVORY).right());
        end -= 76.;
        let long = p.wide(risk.skill, strong(15., LABEL)) + 1.;
        p.say(
            [end - long, y, long, h],
            risk.skill,
            strong(15., LABEL).right(),
        );
        end -= long + 14.;
    }
    if a.said {
        let ink = plain(15., GIVEN).right();
        let long = p.wide("said before", ink) + 1.;
        p.say([end - long, y, long, h], "said before", ink);
    }
}

/// Who stands there and who answers. Only Christof does in these talks.
fn group(g: &Gate, p: &mut Paint<'_, '_>, board: &Board, [x, y, w]: [f32; 3]) {
    let head = strong(16., IVORY);
    p.garnet(x + 6., y + 12., 4.);
    let end = p.say([x + 20., y, w - 20., 24.], "Who speaks", head);
    p.hair_line(end + 12., y + 12., (x + w - end - 12.).max(0.));
    for (n, who) in board.group.iter().enumerate() {
        let r = [x, y + 34. + 62. * n as f32, w, 58.];
        p.row(r, other(WHO + n as u16), Traits::TIP, who.answers, None);
        let at = [r[0] + 36., r[1] + r[3] / 2.];
        p.disc(at, 23., [0xff2d2a36, 0xff15131b], 0.);
        let face = g.units.get(n).map(Unit::portrait);
        let (centre, unit) = (p.c.at(at[0], at[1]), p.c.unit());
        p.c.frame().push_round_clip(centre, 20.4 * unit);
        let square = [at[0] - 21., at[1] - 21., 42., 42.].map(|v| v.round() as i32);
        if !face.is_some_and(|f| p.c.bust(f, square, !who.answers)) {
            let small = [at[0] - 11., at[1] - 11., 22., 22.];
            p.c.sign(Sign::Person, small, 0xff77758a);
        }
        p.c.frame().pop_clip();
        let tx = r[0] + 72.;
        let room = r[0] + r[2] - tx - 8.;
        p.say([tx, r[1] + 8., room, 22.], &who.name, strong(16., IVORY));
        let does = if who.answers { "Answers" } else { "Listens" };
        p.say([tx, r[1] + 30., room, 20.], does, plain(14., LABEL));
    }
}

const NO_SAVE: &str = "You can save when this talk is over.";

fn foot(p: &mut Paint<'_, '_>, board: &Board, lay: &Lay) {
    let [bx, by, bw, bh] = lay.r;
    let top = by + bh - FOOT;
    p.hair_line(bx + 14., top, bw - 28.);
    let (middle, up) = (top + FOOT / 2., top + 8.);
    let mut x = bx + 30.;
    let ink = strong(15., LABEL);
    let back = Push::new(other(BACK), "What was said")
        .key("Wheel")
        .size(Size::Small);
    let any = !board.earlier.is_empty();
    let refused = p.ui.screen.windows.talk.refused;
    if board.answers.is_empty() {
        let next = Push::new(other(NEXT), "Next").key("Space").main();
        x = p.button([x, up], next.size(Size::Small)) + 10.;
        let skip = Push::new(other(SKIP), "Skip").key("Esc");
        x = p.button([x, up], skip.size(Size::Small)) + 16.;
        if let Some((_, why)) = refused {
            p.say([x, top, bw / 2., FOOT], why, strong(15., AMBER));
        }
        if any {
            p.button_left_of([bx + bw - 24., up], back);
        }
        return;
    }
    let keys = match board.answers.len() {
        1 => "Space".to_owned(),
        n => format!("1–{}", n.min(9)),
    };
    x += p.cap(x, middle, &keys) + 8.;
    let long = p.wide("Answer", ink) + 1.;
    x = p.say([x, top, long, FOOT], "Answer", ink) + 22.;
    if any {
        x = p.button([x, up], back) + 10.;
    }
    let menu = Push::new(other(MENU), "Menu");
    let end = p.button([x, up], menu.size(Size::Small));
    if let Some((_, why)) = refused {
        let ink = strong(15., AMBER).right();
        let long = p.wide(why, ink) + 1.;
        p.say([bx + bw - 30. - long, top, long, FOOT], why, ink);
    } else if (board.answers.iter()).any(|a| a.risk.as_ref().is_some_and(|r| r.roll.is_some())) {
        let note = "The number is your chance";
        let ink = strong(15., SILVER).right();
        let long = p.wide(note, ink) + 1.;
        if end + 16. + long < bx + bw - 30. {
            p.say([bx + bw - 30. - long, top, long, FOOT], note, ink);
        }
    }
}

/// What was said before, above the band where there is room for it.
fn history(p: &mut Paint<'_, '_>, board: &Board, r: Rect, [sw, sh]: [f32; 2]) {
    let by = r[1];
    let bw = (sw - 32.).min(1240.);
    let bx = ((sw - bw) / 2.).round();
    let mut low = by - 50.;
    if low < 220. {
        low = sh - 16.;
    }
    let high = (low - 16.).min(440.);
    let r = [bx, low - high, bw, high];
    p.sheet(r);
    p.put(r, other(PAGE), Traits::NONE);
    let ink = title(22., IVORY);
    p.say([r[0] + 24., r[1] + 8., bw - 90., 36.], "What was said", ink);
    let shut = [r[0] + bw - 44., r[1] + 9., 34., 34.];
    p.square(shut, other(SHUT), Sign::Close, false, None);
    p.hair_line(r[0] + 14., r[1] + 50., bw - 28.);
    let area = [r[0] + 24., r[1] + 58., bw - 36., high - 68.];
    let room = area[2] - 24.;
    let (name, words) = (strong(15., LABEL), plain(17., IVORY));
    let line = p.lead(name);
    let tall: Vec<f32> = board
        .earlier
        .iter()
        .map(|s| line + p.tall(&s.text, room, words) + 12.)
        .collect();
    let full: f32 = tall.iter().sum();
    let state = &mut p.ui.screen.windows.talk;
    let (newest, turn) = (
        std::mem::take(&mut state.newest),
        std::mem::take(&mut state.turn),
    );
    p.ui.scrolls.measure(SPOKEN, area[3], full);
    if newest {
        // It opens at the newest line, without gliding there.
        let most = p.ui.scrolls.get(SPOKEN).most();
        p.ui.scrolls.set(SPOKEN, most, 0);
    } else if turn != 0. {
        let to = p.ui.scrolls.get(SPOKEN).to - turn * (area[3] - 40.);
        p.ui.scrolls.set(SPOKEN, to, p.now);
    }
    p.scroll(SPOKEN, area, full, |p, [x, y, _, _], [from, to]| {
        let mut at = y;
        for (said, high) in board.earlier.iter().zip(&tall) {
            if at + high >= from && at <= to {
                let who = match said.who.as_str() {
                    "" => "Christof",
                    name => speaker_name(name),
                };
                p.say([x, at, room, line], who, name);
                p.lines([x, at + line, room], &said.text, 40, words);
            }
            at += high;
        }
    });
}
