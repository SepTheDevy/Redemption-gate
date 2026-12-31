//! The journal as a tree: goals with the open ones first, people, clues, and
//! the notes about the person who leads. Every text comes from the state of
//! the story, so a loaded save always has the right journal.
use super::{
    people::{CLUES, PEOPLE, Page},
    quests::{QUESTS, Quest},
    *,
};
use campaign::Campaign;
use prague::Room;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::gate) enum Section {
    Goals,
    People,
    Clues,
    Notes,
}
impl Section {
    pub const ALL: [Self; 4] = [Self::Goals, Self::People, Self::Clues, Self::Notes];
    pub fn name(self) -> &'static str {
        match self {
            Self::Goals => "Goals",
            Self::People => "People",
            Self::Clues => "Clues",
            Self::Notes => "Notes",
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub(in crate::gate) enum Block {
    Head(&'static str),
    Line(String),
}
/// Where a goal waits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::gate) enum Place {
    /// The very spot the route to the objective leads to.
    Objective,
    /// Behind the door of this place.
    Room(Room),
}
#[derive(Clone, PartialEq, Debug)]
pub(in crate::gate) struct Entry {
    /// Stays the same as long as the campaign lives.
    pub id: String,
    pub section: Section,
    pub title: &'static str,
    /// The town of the entry.
    pub chapter: &'static str,
    pub text: Vec<Block>,
    pub done: bool,
    pub new: bool,
    pub place: Option<Place>,
    stamp: u16,
}
impl Entry {
    fn new(section: Section, title: &'static str, chapter: &'static str) -> Self {
        Self {
            id: format!("{}/{title}", section.name()),
            section,
            title,
            chapter,
            text: vec![],
            done: false,
            new: false,
            place: None,
            stamp: 0,
        }
    }
    fn head(mut self, name: &'static str) -> Self {
        self.text.push(Block::Head(name));
        self
    }
    fn line(mut self, text: impl Into<String>) -> Self {
        self.text.push(Block::Line(text.into()));
        self
    }
    fn done(mut self, done: bool) -> Self {
        self.done = done;
        self
    }
    fn at(mut self, place: Place) -> Self {
        if !self.done {
            self.place = Some(place);
        }
        self
    }
}
/// A short number for a text: the entry is news again when its words change.
fn stamp<'a>(words: impl IntoIterator<Item = &'a str>) -> u16 {
    let hash = words
        .into_iter()
        .flat_map(|w| w.bytes().chain([0]))
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    (hash ^ hash >> 16) as u16
}

/// Everything except the notes about the person who leads.
pub(in crate::gate) fn entries(c: &Campaign) -> Vec<Entry> {
    let mut all = goals(c);
    all.extend(pages(c, Section::People, PEOPLE));
    all.extend(pages(c, Section::Clues, CLUES));
    for e in &mut all {
        e.new = !e.done && c.notes.begun() && !c.notes.is_read(&e.id, e.stamp);
    }
    all
}
/// How many entries wait to be read.
pub(in crate::gate) fn unread(c: &Campaign) -> usize {
    entries(c).iter().filter(|e| e.new).count()
}
/// Called when the text of an entry is on the screen.
pub(in crate::gate) fn read(c: &mut Campaign, id: &str) {
    begin(c);
    if let Some(e) = entries(c).into_iter().find(|e| e.id == id && e.new) {
        c.notes.set_read(&e.id, e.stamp);
    }
}
/// "Mark all as read".
pub(in crate::gate) fn read_all(c: &mut Campaign) {
    c.notes.begin();
    for e in entries(c) {
        if e.new {
            c.notes.set_read(&e.id, e.stamp);
        }
    }
}
/// A campaign of an earlier build has no record of what was read. All it
/// knows today counts as read, and what comes later is news.
pub(in crate::gate) fn begin(c: &mut Campaign) {
    if !c.notes.begun() {
        read_all(c);
    }
}
/// The entries the tree shows. `hide` leaves out the finished ones.
pub(in crate::gate) fn shown(all: &[Entry], hide: bool) -> impl Iterator<Item = &Entry> {
    all.iter().filter(move |e| !hide || !e.done)
}

/// A short number for the goals that are finished. The merchants get new goods
/// whenever it changes.
pub(in crate::gate) fn finished(c: &Campaign) -> u16 {
    stamp(goals(c).iter().filter(|e| e.done).map(|e| e.title))
}

fn goals(c: &Campaign) -> Vec<Entry> {
    // From the last to the first, then the open ones move to the front.
    let mut all: Vec<_> = if c.vitae().is_some() {
        let mut all = chapters(c);
        all.extend(first_nights(c));
        all
    } else {
        first_nights(c)
    };
    // Of the open ones, the main story comes before the errands.
    all.sort_by_key(|e| (e.done, !e.done && e.place != Some(Place::Objective)));
    all
}
fn chapters(c: &Campaign) -> Vec<Entry> {
    let s = &c.journey.story;
    let now = QUESTS
        .iter()
        .position(|q| q.name == s.quest_name())
        .unwrap_or(0);
    let ended = s.cathedral.ending.is_some();
    let over = |q: &Quest| q.over.map(|f| f(s));
    QUESTS
        .iter()
        .enumerate()
        .rev()
        .filter(|(i, q)| *i == now || (q.open)(s) && (*i < now || over(q) == Some(true)))
        .map(|(i, q)| {
            let done = ended || i != now && over(q).unwrap_or(true);
            chapter(c, q, i == now, done)
        })
        .collect()
}
fn chapter(c: &Campaign, q: &Quest, now: bool, done: bool) -> Entry {
    let s = &c.journey.story;
    let mut e = Entry::new(Section::Goals, q.name, q.place).done(done);
    let past: Vec<_> = q.steps.iter().filter(|p| (p.1)(s)).map(|p| p.0).collect();
    e.stamp = stamp(past.iter().copied());
    if now && !done {
        e = e.head("Now").line(c.objective()).at(Place::Objective);
        e.stamp = stamp([c.objective()]);
    }
    if !past.is_empty() {
        e = past.into_iter().fold(e.head("So far"), Entry::line);
    }
    if done {
        e.head("Outcome").line(q.end)
    } else {
        e
    }
}
const MINES: [&str; 3] = ["I. Upper galleries", "II. Waterwheel", "III. The crypt"];
/// The mortal nights, from the last to the first.
fn first_nights(c: &Campaign) -> Vec<Entry> {
    let (j, bitten) = (&c.journey, c.vitae().is_some());
    let goal = |name, place| Entry::new(Section::Goals, name, place);
    let mut all = vec![];
    // An expedition begun in the mines never saw Prague before.
    let walked = bitten || j.oath.is_some() || c.city() || !j.night.defeated.is_empty();
    if c.returning() || bitten {
        all.extend(returning(c));
    }
    if walked && !bitten && j.oath.is_some() && !c.returning() {
        all.extend(errands(c));
    }
    if !walked || j.guards || bitten {
        all.push(mines(c));
    }
    if walked {
        let crossed = j.guards || bitten;
        if j.oath.is_some() || crossed {
            let e = goal("Cross Prague", "Prague").done(crossed);
            let e = e.line(if crossed {
                "You left through the East Gate of Old Town."
            } else {
                "Old Town, East Gate"
            });
            all.push(now(c, e));
        }
        let sworn = j.oath.is_some() || bitten;
        let saved = j.night.defeated.len() >= 2 || sworn;
        if saved {
            let e = goal("At the convent", "Prague").done(sworn);
            all.push(now(
                c,
                e.line(match j.oath {
                    Some(true) => "You spoke to Anezka. Humanity +1, 5 XP.",
                    Some(false) => "You spoke to Anezka. Humanity -1, 5 XP.",
                    None if sworn => "You spoke to Anezka.",
                    None => "Speak to Anezka.",
                }),
            ));
        }
        let e = goal("The night attack", "Prague").done(saved);
        all.push(now(
            c,
            e.line(if saved {
                "You took up the sword and saved Anezka."
            } else {
                "Take up the sword and save Anezka."
            }),
        ));
        later(&mut all);
    }
    all
}
/// The road to the mines is known from the first night on.
fn later(all: &mut [Entry]) {
    let road = [
        ("At the convent", "Speak to Anezka."),
        ("Cross Prague", "Old Town, East Gate"),
        ("The Silver Mines", "Descend through the three levels."),
    ];
    let rest: Vec<_> = road
        .iter()
        .filter(|(name, _)| all.iter().all(|e| e.title != *name))
        .map(|(name, text)| Block::Line(format!("{name}: {text}")))
        .collect();
    if let (Some(e), false) = (all.iter_mut().find(|e| !e.done), rest.is_empty()) {
        e.text.push(Block::Head("Later"));
        e.text.extend(rest);
    }
}
/// The open goal of the main story says what to do now.
fn now(c: &Campaign, mut e: Entry) -> Entry {
    if !e.done {
        e.text.splice(
            0..0,
            [Block::Head("Now"), Block::Line(c.objective().into())],
        );
        e.stamp = stamp([c.objective()]);
        e.place = Some(Place::Objective);
    }
    e
}
fn mines(c: &Campaign) -> Entry {
    let done = c.done() || c.vitae().is_some();
    let mut e = Entry::new(Section::Goals, "The Silver Mines", "Silver Mines").done(done);
    e = match (c.journey.saint_jude, done) {
        (true, _) => e.line("Recovered the Amulet of Saint Jude."),
        (_, true) => e.line("Ahzra is defeated."),
        _ => e.line("Descend through the three levels."),
    };
    if c.lever {
        if !done {
            e = e.head("So far");
        }
        e = e.line("The wheel is turning. The west crossing is open.");
    } else if !done {
        e = e.line("Find the lever near the waterwheel on level II.");
    }
    for (k, f) in c.floors.iter().enumerate() {
        let (fights, chests) = (f.fights, f.opened.len());
        e = e.head(MINES[k]).line(format!(
            "{} of {} {} defeated in {fights} {}. {chests} {} opened.",
            f.defeated.len(),
            campaign::ROSTER[k],
            if campaign::ROSTER[k] == 1 {
                "foe"
            } else {
                "foes"
            },
            if fights == 1 { "fight" } else { "fights" },
            if chests == 1 { "find" } else { "finds" },
        ));
    }
    if c.loot_seed != 0 {
        e = e.head("Treasures").line(format!(
            "{} of 12 for hands, neck and ring found.",
            c.finds()
        ));
    }
    if !done {
        e = e
            .head("Advice")
            .line("Search the chest by the crypt entrance for a blessed blade.")
            .line("Use holy water or stake Ahzra through the heart.");
    }
    now(c, e)
}
fn errands(c: &Campaign) -> Vec<Entry> {
    let j = &c.journey;
    let goal = |name, text: &str, done, room| {
        let mut e = Entry::new(Section::Goals, name, "Prague")
            .done(done)
            .line(text)
            .at(Place::Room(room));
        e.stamp = stamp([text]);
        e
    };
    vec![
        goal(
            "The smithy",
            if j.golden || j.unorna {
                "Jiri trades in armour. Anezka heals you at the convent."
            } else {
                "Find Jiri at the smithy and trade for armour. Come back to Anezka if you are hurt."
            },
            j.golden || j.unorna,
            Room::Smithy,
        ),
        goal(
            "Four Stags Inn",
            if j.inn {
                "The innkeeper gave you an elixir."
            } else {
                "Speak to the innkeeper."
            },
            j.inn,
            Room::Inn,
        ),
        goal(
            "Golden Lane",
            if j.unorna {
                "Unorna sells remedies in Golden Lane."
            } else if j.golden {
                "Jiri mentioned Unorna. Cross Judith Bridge."
            } else {
                "Cross Judith Bridge to reach the apothecary."
            },
            j.unorna,
            Room::Bridge,
        ),
    ]
}
fn returning(c: &Campaign) -> Vec<Entry> {
    let j = &c.journey;
    let bitten = c.vitae().is_some();
    let w = &j.watch;
    let goal = |name, text: String, done: bool| {
        Entry::new(Section::Goals, name, "Prague")
            .done(done)
            .line(text)
    };
    let mut all = vec![];
    if w.heard {
        let safe = w.rescued() || bitten;
        let mut e = goal(
            "The sisters",
            if safe {
                "The sisters are safe. +30 XP".into()
            } else {
                format!(
                    "Convent: {} of 3 attackers defeated",
                    w.convent.defeated.len()
                )
            },
            safe,
        );
        if w.locket {
            e = e.line("Anezka’s locket. +5 XP");
        }
        all.push(now(c, e));
    }
    if w.sworn {
        let text = format!(
            "Old Town: {} of 5 threats defeated",
            w.street.defeated.len()
        );
        all.push(now(c, goal("The night watch", text, w.heard || bitten)));
    }
    let met = w.reunion || bitten;
    let e = goal(
        "Return to the convent",
        if w.reunion {
            "Reunited with Anezka. +15 XP"
        } else if bitten {
            "The Embrace came before you could return."
        } else {
            "Visit Anezka after speaking with Geza."
        }
        .into(),
        met,
    );
    all.push(if j.reported || met {
        now(c, e)
    } else {
        e.at(Place::Room(Room::Convent))
    });
    all.push(now(
        c,
        goal(
            "Archbishop Geza",
            if j.reported {
                "Report delivered. +10 XP"
            } else if bitten {
                "The Embrace came before your report."
            } else {
                "Take the road to St. Thomas from Old Town."
            }
            .into(),
            j.reported || bitten,
        ),
    ));
    all
}
fn pages(c: &Campaign, section: Section, all: &'static [Page]) -> Vec<Entry> {
    all.iter()
        .rev()
        .filter(|p| (p.2[0].1)(c))
        .map(|(name, town, lines)| {
            let known: Vec<_> = lines.iter().filter(|l| (l.1)(c)).map(|l| l.0).collect();
            let mut e = Entry::new(section, name, town);
            e.stamp = stamp(known.iter().copied());
            known.into_iter().fold(e, Entry::line)
        })
        .collect()
}

impl Gate {
    /// The whole journal: `entries` and the notes about the person who leads.
    pub(in crate::gate) fn journal_entries(&self) -> Vec<Entry> {
        let mut all = entries(&self.campaign);
        all.extend(self.journal_notes());
        all
    }
    fn journal_notes(&self) -> Vec<Entry> {
        let s = &self.campaign;
        let note = |title| Entry::new(Section::Notes, title, s.region());
        let mut all = vec![];
        if let Some(v) = s.vitae() {
            let mut e = note("Yourself")
                .head(self.hero().name())
                .line(
                    s.identity()
                        .split('/')
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join(", "),
                )
                .line(format!(
                    "Humanity {}, Conscience {}, Self-Control {}",
                    v.humanity, v.conscience, v.control
                ))
                .line(format!(
                    "Courage {}, Willpower {} of 6",
                    v.courage, s.willpower
                ))
                .line(ui::view::line::plain(self.journal_note()))
                .head("Disciplines");
            for (path, name, _, dots) in s.discipline_list() {
                e = e.line(format!(
                    "{name} {dots}. {}",
                    training::known(path, dots).join(" ")
                ));
            }
            all.push(e);
            let mut e = note("Humanity")
                .head(self.hero().name())
                .line(format!("Humanity {} of 10", v.humanity));
            e = s.road_words().into_iter().fold(e, Entry::line);
            let deeds = s.road_history();
            if !deeds.is_empty() {
                e = deeds.into_iter().fold(e.head("History"), Entry::line);
            }
            all.push(e);
            all.push(
                note("Blood")
                    .line(format!(
                        "{} of {} blood, {} per turn",
                        v.pool,
                        v.limits().0,
                        v.limits().1
                    ))
                    .line("Spend one to mend a wound or raise Strength.")
                    .line("Only blood can heal you now."),
            );
            if s.journey.story.joined {
                all.push(
                    note("Coterie")
                        .line("Choose a portrait to change character.")
                        .line("Learn at the sarcophagus in the haven."),
                );
            } else {
                all.push(note("Ecaterina’s offer").line(if v.accepted {
                    "You took one draught from your sire."
                } else {
                    "Her offer is yours to refuse."
                }));
            }
        }
        let fight = [
            "Roll Dexterity + Wits + Celerity + 1d10 each round.",
            "Use Combine before acting. Follow-ups resolve last.",
            "Roll d10s against the difficulty. Each 1 cancels a hit.",
            "Net attack successes add dice to the damage roll.",
            "Lethal damage is reduced by armour. Heavy blows can break it.",
            "Each further defense in a round rolls one less die.",
            "A superior parry can wound an unarmed attacker.",
            if s.double_health {
                "At fourteen wounds Christof falls. Then try again."
            } else {
                "At seven wounds Christof falls. Then try again."
            },
        ];
        all.push(fight.into_iter().fold(note("Fight"), Entry::line));
        let keys = [
            (Bind::Slot9, "Scout"),
            (Bind::Supplies, "Supplies"),
            (Bind::Slot12, "Interact"),
            (Bind::Examine, "Examine"),
            (Bind::Slot1, "Strike"),
            (Bind::Slot4, "Bow"),
            (Bind::Slot7, "Parry"),
            (Bind::Slot8, "Dodge"),
            (Bind::Slot11, "Heal"),
            (Bind::Skills, "Moves"),
            (Bind::Reactions, "Defense"),
            (Bind::End, "End turn"),
            (Bind::Step, "Explore in turns"),
            (Bind::Sneak, "Hide"),
            (Bind::Run, "Full run"),
            (Bind::Inventory, "Bag"),
            (Bind::Map, "Map"),
            (Bind::Resolve, "Willpower"),
            (Bind::Camera, "Camera"),
        ];
        all.push(keys.into_iter().fold(note("Controls"), |e, (key, what)| {
            e.line(format!("{}: {what}", self.keys.hint(key)))
        }));
        all
    }
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod tests;
