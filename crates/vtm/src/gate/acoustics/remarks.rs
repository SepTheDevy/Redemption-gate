//! What the heroes say beside the fight: to something they cannot have, to an order for the
//! group and to a new leader. The original recorded a line for each of these moments and left
//! the ones for money, blood and clothes unused.
use super::*;
use crate::gate::ui::{sounds, window::Win};

impl Gate {
    /// Somebody of the group says something. Whoever is not here says nothing.
    pub(in crate::gate) fn remark(&mut self, who: Person, line: Line) {
        let party = &self.units[..self.team().min(self.units.len())];
        if let Some(u) = party.iter().find(|u| u.person == Some(who)) {
            self.sound.voices.ask(u, line);
        }
    }

    /// The refusal in the word line, in the words of whoever it is about.
    pub(in crate::gate) fn answer_no(&mut self) {
        if let Some((who, line)) = self.answer_to(&self.note) {
            self.remark(who, line);
        }
    }

    fn answer_to(&self, why: &str) -> Option<(Person, Line)> {
        let lead = self.campaign.party.lead;
        if sounds::broke(why) {
            return Some((lead, Line::Broke));
        }
        Some(match why {
            "No blood left." | "Requires one available blood." | "Not enough blood for that." => {
                (lead, Line::Dry)
            }
            // The one whose clothes are on the screen.
            "That does not fit there." => {
                let shown = self.ui.windows.person(Win::Character);
                (shown.unwrap_or(lead), Line::Misfit)
            }
            _ if why.starts_with("Too heavy") => (lead, Line::Laden),
            // An outfit names the thing before the person.
            _ => {
                let (name, _) = why.split_once(" cannot carry ")?;
                let mut people = self.campaign.people().into_iter();
                (people.find(|p| name.ends_with(p.name()))?, Line::Laden)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Person::*;

    /// Christof leads, and Wilhem goes with him.
    fn pair() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(1, Campaign::with_wilhem(), None);
        g.map = nav::Map::practice_floor();
        for (i, p) in [Christof, Wilhem].into_iter().enumerate() {
            let at = [40. * i as f32, 0., 0.];
            let mut u = Unit::new(1 + i as i32, i, Kind::Christof, at, 0);
            u.person = Some(p);
            g.units.push(u);
        }
        (g, h)
    }
    /// Who has something to say now. Then it is quiet again.
    fn said(g: &mut Gate) -> Option<(Person, Line)> {
        let (id, line) = g.sound.voices.hush()?;
        let u = g.units.iter().find(|u| u.id == id).expect("somebody here");
        Some((u.person.expect("a hero"), line))
    }

    #[test]
    fn a_refusal_is_answered_by_whoever_it_is_about() {
        let (mut g, _) = pair();
        for (note, answer) in [
            ("Not enough silver.", Some((Christof, Line::Broke))),
            ("Not enough money.", Some((Christof, Line::Broke))),
            ("Not enough cash.", Some((Christof, Line::Broke))),
            ("No blood left.", Some((Christof, Line::Dry))),
            ("Requires one available blood.", Some((Christof, Line::Dry))),
            ("Not enough blood for that.", Some((Christof, Line::Dry))),
            ("That does not fit there.", Some((Christof, Line::Misfit))),
            (
                "Too heavy to carry. Store something else first.",
                Some((Christof, Line::Laden)),
            ),
            ("Christof cannot carry more.", Some((Christof, Line::Laden))),
            (
                "Wilhem cannot carry more. Christof can.",
                Some((Wilhem, Line::Laden)),
            ),
            (
                "Chain mail: Wilhem cannot carry more.",
                Some((Wilhem, Line::Laden)),
            ),
            // Not in the group, so she cannot be heard here.
            ("Serena cannot carry more.", None),
            ("The door is locked.", None),
            ("", None),
        ] {
            g.note = note.into();
            g.hear_no();
            assert_eq!(said(&mut g), answer, "{note}");
        }
        // The other one leads, and the money is missing to them.
        g.campaign.party.lead = Wilhem;
        g.campaign.party.others[0].person = Christof;
        g.note = "Not enough silver.".into();
        g.hear_no();
        assert_eq!(said(&mut g), Some((Wilhem, Line::Broke)));
    }

    #[test]
    fn whoever_is_told_to_wait_or_to_come_says_so() {
        let (mut g, h) = pair();
        g.order_company(&h, Some(Wilhem));
        assert!(g.campaign.party.others[0].waiting, "{}", g.note);
        assert_eq!(said(&mut g), Some((Wilhem, Line::Stays)));
        g.order_company(&h, Some(Wilhem));
        assert!(!g.campaign.party.others[0].waiting);
        assert_eq!(said(&mut g), Some((Wilhem, Line::Follows)));
        // The leader goes alone, and then calls the others.
        g.order_company(&h, Some(Christof));
        assert_eq!(said(&mut g), Some((Christof, Line::Stays)));
        g.order_company(&h, Some(Christof));
        assert_eq!(said(&mut g), Some((Christof, Line::Gathers)));
        g.order_company(&h, None);
        assert_eq!(said(&mut g), Some((Christof, Line::Gathers)));
        // An order that is not possible has no answer.
        g.rules.stepping = true;
        g.order_company(&h, Some(Wilhem));
        g.order_company(&h, None);
        assert_eq!(said(&mut g), None, "{}", g.note);
    }

    /// The word of a new leader comes one time in five, and never takes a die of the fight.
    #[test]
    fn a_new_leader_has_a_word_now_and_then() {
        let (mut g, h) = pair();
        let dice = g.rng;
        let mut words = vec![];
        for n in 0..10 {
            let next = [Wilhem, Christof][n % 2];
            g.focus_person(&h, next);
            assert_eq!(g.campaign.party.lead, next, "{}", g.note);
            words.extend(said(&mut g).map(|word| (n, word)));
        }
        let leads = |who| (who, Line::Leads);
        assert_eq!(words, [(0, leads(Wilhem)), (5, leads(Christof))]);
        assert_eq!(g.rng, dice);
    }
}
