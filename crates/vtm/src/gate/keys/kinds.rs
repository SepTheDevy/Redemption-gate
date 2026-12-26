//! What answers an attack, for each kind of attack on its own. The answer for
//! everything, the one of the shield in the dock, sets all four at once.
use super::{Habit, Keys, Reaction};
use crate::gate::{Attack, Gate};
use serde::{Deserialize, Serialize};
use vtm_game::rpg::dark_ages::Weapon;

/// What somebody attacks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Against {
    Weapons,
    Missiles,
    Hands,
    Teeth,
}
impl Against {
    pub const ALL: [Self; 4] = [Self::Weapons, Self::Missiles, Self::Hands, Self::Teeth];
    pub fn of(kind: Attack, weapon: Weapon) -> Self {
        let claws = weapon.natural() && weapon != Weapon::Unarmed;
        match kind {
            _ if kind.ranged() => Self::Missiles,
            Attack::Bite | Attack::Feed(_) => Self::Teeth,
            Attack::Punch | Attack::Kick | Attack::Tackle => Self::Hands,
            Attack::Clinch | Attack::Hold | Attack::Crush => Self::Hands,
            _ if !kind.unarmed(weapon) => Self::Weapons,
            _ if claws => Self::Teeth,
            _ => Self::Hands,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Weapons => "Weapons",
            Self::Missiles => "Missiles",
            Self::Hands => "Hands",
            Self::Teeth => "Teeth and claws",
        }
    }
}

/// The answer to one kind, with the same three parts as the one for all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Answer {
    never: bool,
    reaction: Reaction,
    usual: Reaction,
}
impl Answer {
    fn habit(self) -> Habit {
        match self.reaction {
            _ if self.never => Habit::Never,
            Reaction::Ask => Habit::Ask,
            r => Habit::Auto(r),
        }
    }
    /// The defense the player chose, if there ever was a choice.
    fn wished(self) -> Option<Reaction> {
        let all = [self.reaction, self.usual];
        all.into_iter().find(|&r| r != Reaction::Ask)
    }
}
impl Keys {
    fn answer(&self, to: Against) -> Answer {
        let p = &self.profile;
        p.kinds[to as usize].unwrap_or(Answer {
            never: p.never,
            reaction: p.reaction,
            usual: p.usual,
        })
    }
    /// What happens when somebody attacks like this. The old screen knows only
    /// the one answer for everything.
    pub fn habit_for(&self, to: Against) -> Habit {
        if self.places {
            self.answer(to).habit()
        } else {
            self.habit()
        }
    }
    /// The defense that is made by itself, or stands first in the question.
    pub fn first_for(&self, to: Against) -> Reaction {
        self.wished(to).unwrap_or(Reaction::Dodge)
    }
    pub fn wished(&self, to: Against) -> Option<Reaction> {
        self.answer(to).wished()
    }
    /// Four equal answers are one answer for everything again.
    fn set_answer(&mut self, to: Against, new: Answer) {
        let mut all = Against::ALL.map(|k| self.answer(k));
        all[to as usize] = new;
        self.profile.kinds = all.map(Some);
        if all.iter().all(|&a| a == new) {
            (self.profile.never, self.profile.reaction) = (new.never, new.reaction);
            self.profile.usual = new.usual;
            self.profile.kinds = [None; 4];
        }
    }
}
impl Gate {
    /// From now on attacks of this kind are answered like this.
    pub(in crate::gate) fn choose_habit_for(&mut self, to: Against, habit: Habit) {
        let usual = self.keys.first_for(to);
        self.keys.set_answer(
            to,
            Answer {
                never: habit == Habit::Never,
                reaction: match habit {
                    Habit::Auto(r) => r,
                    _ => Reaction::Ask,
                },
                usual: match habit {
                    Habit::Auto(r) => r,
                    _ => usual,
                },
            },
        );
        self.keys.persist(self.saves.as_deref());
    }
    /// The defense that comes first against this kind. Where nothing was
    /// defended before, it now is.
    pub(in crate::gate) fn choose_first(&mut self, to: Against, first: Reaction) {
        let habit = match self.keys.habit_for(to) {
            Habit::Ask => Habit::Ask,
            _ => Habit::Auto(first),
        };
        self.choose_habit_for(to, Habit::Auto(first));
        self.choose_habit_for(to, habit);
    }
}
impl Gate {
    /// The answer to one kind becomes the answer to everything.
    pub(in crate::gate) fn same_for_all(&mut self, to: Against) {
        let one = self.keys.answer(to);
        for kind in Against::ALL {
            self.keys.set_answer(kind, one);
        }
        self.keys.persist(self.saves.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::keys::saved::Profile;
    fn keys() -> Keys {
        Keys {
            places: true,
            ..Keys::default()
        }
    }
    fn by_itself(r: Reaction) -> Answer {
        Answer {
            never: false,
            reaction: r,
            usual: r,
        }
    }

    #[test]
    fn one_kind_differs_until_all_are_the_same_again() {
        let mut k = keys();
        k.set_habit(Habit::Ask);
        assert_eq!(k.wished(Against::Teeth), None);
        k.set_answer(Against::Teeth, by_itself(Reaction::Dodge));
        assert_eq!(k.habit_for(Against::Teeth), Habit::Auto(Reaction::Dodge));
        assert_eq!(k.habit_for(Against::Weapons), Habit::Ask);
        assert_eq!(k.habit(), Habit::Ask, "the shield keeps the general one");
        for to in Against::ALL {
            k.set_answer(to, by_itself(Reaction::Dodge));
        }
        assert_eq!(k.profile.kinds, [None; 4]);
        assert_eq!(k.habit(), Habit::Auto(Reaction::Dodge));
        k.set_answer(Against::Hands, by_itself(Reaction::Block));
        k.set_habit(Habit::Never);
        assert!(Against::ALL.map(|to| k.habit_for(to)) == [Habit::Never; 4]);
    }
    /// The old screen has one answer for everything and never "never".
    #[test]
    fn the_old_screen_does_not_know_the_kinds() {
        let mut k = keys();
        k.set_answer(Against::Teeth, by_itself(Reaction::Block));
        k.places = false;
        assert_eq!(k.habit_for(Against::Teeth), k.habit());
    }
    /// A file without the kinds loads, and so does one with nonsense in it.
    #[test]
    fn files_of_other_builds_load() {
        let mut k = keys();
        k.set_answer(Against::Teeth, by_itself(Reaction::Block));
        let mut file = serde_json::to_value(&k.profile).unwrap();
        let read = |v: &serde_json::Value| Profile::decode(v.to_string().as_bytes()).unwrap();
        assert_eq!(read(&file).kinds, k.profile.kinds);
        file["kinds"] = serde_json::json!(["x", 7]);
        assert_eq!(read(&file).kinds, [None; 4]);
        file.as_object_mut().unwrap().remove("kinds");
        assert_eq!(read(&file).kinds, [None; 4]);
    }
}
