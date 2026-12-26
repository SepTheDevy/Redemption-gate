//! Questions in front of everything: how many, are you sure, which key, what
//! name. They hold what is to happen after the answer.
use super::{
    carry::Load,
    field::{Code, Entry, Stroke},
    flow::Verb,
    gesture::Mods,
    menu::Does,
    spot::Id,
};

/// Answers of every question.
pub const OK: u8 = 0;
pub const NO: u8 = 1;
/// Answers of `What::Split`.
pub const ONE: u8 = 2;
pub const HALF: u8 = 3;
pub const ALL: u8 = 4;
/// The slider of `What::Split`.
pub const SLIDER: Id = Id::Ask(0);

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Split {
        most: u16,
        entry: Entry,
    },
    Confirm {
        text: String,
        yes: String,
        no: String,
    },
    /// Waits for the next key.
    Capture,
    Name {
        entry: Entry,
    },
}
/// What the answer belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Then {
    /// A drop with Shift.
    Drop(Load, Id, Mods),
    /// A command for the selection.
    Items(Verb),
    Do(Does),
    /// A question the game asked, by its own number.
    Game(u16),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Number(u16),
    Yes,
    Key(Stroke),
    Name(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Stay,
    /// Esc or "no": nothing happens.
    Drop,
    Give(Reply),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub title: String,
    /// A quiet line below: "12 in Christof's bag", or what else is at stake.
    pub about: String,
    /// The thing it is about.
    pub icon: Option<&'static str>,
    pub what: What,
    pub then: Then,
    /// What the n-th number costs or brings, where money is at stake.
    pub worth: Vec<String>,
    /// Parts of a notch from a smooth wheel.
    pub(super) spare: f32,
}
impl Ask {
    /// Half is offered first, and selected so that typing replaces it.
    pub fn split(title: &str, most: u16, then: Then) -> Self {
        Self {
            title: title.to_owned(),
            about: String::new(),
            icon: None,
            what: What::Split {
                most: most.max(1),
                entry: Entry::number((most / 2).max(1)),
            },
            then,
            worth: Vec::new(),
            spare: 0.,
        }
    }
    /// Adds the quiet line and the picture of the thing.
    pub fn about(mut self, line: &str, icon: Option<&'static str>) -> Self {
        line.clone_into(&mut self.about);
        self.icon = icon;
        self
    }
    pub fn confirm(title: &str, text: &str, yes: &str, no: &str, then: Then) -> Self {
        let [text, yes, no] = [text, yes, no].map(str::to_owned);
        Self {
            title: title.to_owned(),
            about: String::new(),
            icon: None,
            what: What::Confirm { text, yes, no },
            then,
            worth: Vec::new(),
            spare: 0.,
        }
    }
    pub fn capture(title: &str, then: Then) -> Self {
        Self {
            title: title.to_owned(),
            about: String::new(),
            icon: None,
            what: What::Capture,
            then,
            worth: Vec::new(),
            spare: 0.,
        }
    }
    pub fn name(title: &str, now: &str, then: Then) -> Self {
        Self {
            title: title.to_owned(),
            about: String::new(),
            icon: None,
            what: What::Name {
                entry: Entry::new(now, 40),
            },
            then,
            worth: Vec::new(),
            spare: 0.,
        }
    }
    /// The line of text in it, for the caret.
    pub fn entry(&self) -> Option<&Entry> {
        match &self.what {
            What::Split { entry, .. } | What::Name { entry } => Some(entry),
            _ => None,
        }
    }
    /// The number chosen now. `None` while the line is empty or zero.
    pub fn number(&self) -> Option<u16> {
        let What::Split { most, entry } = &self.what else {
            return None;
        };
        let n = entry.text().parse::<u32>().ok()?;
        (n > 0).then(|| n.min(u32::from(*most)) as u16)
    }
    fn set(&mut self, n: i32) {
        if let What::Split { most, entry } = &mut self.what {
            *entry = Entry::number(n.clamp(1, i32::from(*most)) as u16);
        }
    }
    /// One more or less per notch.
    pub fn wheel(&mut self, steps: f32) {
        if !steps.is_finite() {
            return;
        }
        let sum = self.spare + steps.clamp(-999., 999.);
        self.spare = sum.fract();
        if sum.trunc() != 0. {
            let now = self.number().map_or(0, i32::from);
            self.set(now + sum.trunc() as i32);
        }
    }
    /// The slider stands at this part of its rail, 0 to 1.
    pub fn slide(&mut self, part: f32) {
        if let What::Split { most, .. } = self.what {
            let n = 1. + part.clamp(0., 1.) * f32::from(most - 1);
            self.set(n.round() as i32);
        }
    }
    /// Where the slider stands.
    pub fn part(&self) -> f32 {
        match (&self.what, self.number()) {
            (What::Split { most, .. }, Some(n)) if *most > 1 => {
                f32::from(n - 1) / f32::from(most - 1)
            }
            _ => 0.,
        }
    }
    fn done(&self) -> Answer {
        match &self.what {
            What::Split { .. } => self
                .number()
                .map_or(Answer::Stay, |n| Answer::Give(Reply::Number(n))),
            What::Confirm { .. } => Answer::Give(Reply::Yes),
            What::Capture => Answer::Stay,
            What::Name { entry } => {
                let name = entry.text().trim().to_owned();
                if name.is_empty() {
                    Answer::Stay
                } else {
                    Answer::Give(Reply::Name(name))
                }
            }
        }
    }
    pub fn click(&mut self, answer: u8) -> Answer {
        let What::Split { most, .. } = self.what else {
            return match answer {
                OK => self.done(),
                NO => Answer::Drop,
                _ => Answer::Stay,
            };
        };
        match answer {
            OK => return self.done(),
            NO => return Answer::Drop,
            ONE => self.set(1),
            HALF => self.set(i32::from(most / 2)),
            ALL => self.set(i32::from(most)),
            _ => {}
        }
        Answer::Stay
    }
    /// Every key belongs to the question.
    pub fn stroke(&mut self, s: Stroke) -> Answer {
        match s.code {
            Code::Esc => return Answer::Drop,
            _ if self.what == What::Capture => {
                return if s.repeat {
                    Answer::Stay
                } else {
                    Answer::Give(Reply::Key(s))
                };
            }
            // Held since before the question opened, it must not answer it.
            Code::Enter if s.repeat => return Answer::Stay,
            Code::Enter => return self.done(),
            Code::Up => self.wheel(1.),
            Code::Down => self.wheel(-1.),
            _ => {}
        }
        if let What::Split { entry, .. } | What::Name { entry } = &mut self.what {
            entry.stroke(s);
        }
        // More than there are becomes all of them while typing.
        if let What::Split { most, entry } = &mut self.what
            && entry
                .text()
                .parse::<u32>()
                .is_ok_and(|n| n > u32::from(*most))
        {
            let mut all = Entry::number(*most);
            all.go(usize::MAX, false);
            *entry = all;
        }
        Answer::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(a: &mut Ask, names: &[&str]) -> Answer {
        let mut last = Answer::Stay;
        for n in names {
            last = a.stroke(Stroke::parse(n).unwrap());
        }
        last
    }
    const THEN: Then = Then::Game(1);

    #[test]
    fn how_many() {
        let mut a = Ask::split("Arrows", 20, THEN);
        assert_eq!(a.number(), Some(10));
        assert_eq!(
            keys(&mut a, &["7", "Enter"]),
            Answer::Give(Reply::Number(7))
        );
        keys(&mut a, &["Ctrl+A", "9", "9"]);
        assert_eq!(a.number(), Some(20));
        a.wheel(-1.);
        assert_eq!(a.number(), Some(19));
        a.click(ONE);
        a.wheel(-1.);
        assert_eq!((a.number(), a.part()), (Some(1), 0.));
        a.click(HALF);
        assert_eq!(a.number(), Some(10));
        a.slide(1.);
        assert_eq!((a.number(), a.part()), (Some(20), 1.));
        assert_eq!(keys(&mut a, &["Back", "Enter"]), Answer::Stay, "empty");
        assert_eq!(a.click(NO), Answer::Drop);
        a.click(ALL);
        assert_eq!(a.click(OK), Answer::Give(Reply::Number(20)));
        assert_eq!(keys(&mut a, &["Esc"]), Answer::Drop);
        assert_eq!(Ask::split("One", 1, THEN).number(), Some(1));
    }

    #[test]
    fn yes_a_key_and_a_name() {
        let mut a = Ask::confirm(
            "Overwrite",
            "The old one is lost.",
            "Overwrite",
            "Back",
            THEN,
        );
        assert_eq!(keys(&mut a, &["x"]), Answer::Stay);
        let held = Stroke {
            repeat: true,
            ..Stroke::parse("Enter").unwrap()
        };
        assert_eq!(a.stroke(held), Answer::Stay);
        assert_eq!(keys(&mut a, &["Enter"]), Answer::Give(Reply::Yes));
        let mut a = Ask::capture("Press a key", THEN);
        let key = Stroke::parse("Ctrl+Enter").unwrap();
        assert_eq!(a.stroke(key), Answer::Give(Reply::Key(key)));
        assert_eq!(keys(&mut a, &["Esc"]), Answer::Drop);
        let mut a = Ask::name("Name", "Prague", THEN);
        assert_eq!(keys(&mut a, &["Delete", "Space", "Enter"]), Answer::Stay);
        assert_eq!(
            keys(&mut a, &["o", "k", "Enter"]),
            Answer::Give(Reply::Name("ok".into()))
        );
    }
}
