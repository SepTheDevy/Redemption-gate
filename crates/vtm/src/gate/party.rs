//! The player's focus occupies the control slot. Exchange it only at a decision
//! boundary. Stable character identities outlive scene keys, GUIDs and turn order.
use super::*;
use choice::{Ask, Pick, Why};
use serde::{Deserialize, Serialize};
use std::mem::swap;
mod formation;
pub(super) use formation::{Formation, March};
use vtm_game::world::{
    World,
    thing::{Key, Origin},
};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub(super) enum Person {
    #[default]
    Christof,
    Wilhem,
    Serena,
    Erik,
    Pink,
    Lily,
    Samuel,
}
impl Person {
    pub fn called(name: &str) -> Option<Self> {
        let all = [
            Self::Christof,
            Self::Wilhem,
            Self::Serena,
            Self::Erik,
            Self::Pink,
            Self::Lily,
            Self::Samuel,
        ];
        all.into_iter().find(|p| p.name() == name)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Christof => "Christof",
            Self::Wilhem => "Wilhem",
            Self::Erik => "Erik",
            Self::Serena => "Serena",
            Self::Pink => "Pink",
            Self::Lily => "Lily",
            Self::Samuel => "Samuel",
        }
    }
    pub fn generation(self) -> u8 {
        match self {
            Self::Erik => 7,
            Self::Pink => 8,
            Self::Christof | Self::Lily => 9,
            Self::Wilhem | Self::Serena | Self::Samuel => 10,
        }
    }
    pub fn model(self) -> &'static [u8] {
        match self {
            Self::Christof => b"christof.nod",
            Self::Wilhem => b"Wilhem.nod",
            Self::Erik => b"Erik.nod",
            Self::Pink => b"pink.nod",
            Self::Lily => b"Lily.nod",
            Self::Samuel => b"samuel.nod",
            Self::Serena => b"Serena.nod",
        }
    }
    pub(super) fn apply(self, f: &mut Fighter) {
        match self {
            Self::Christof => (),
            Self::Samuel => {
                f.stamina += 1;
                f.dex += 1;
                f.brawl = 2;
                f.skill = f.skill.saturating_sub(1);
            }
            Self::Lily => {
                f.strength = f.strength.saturating_sub(1);
                f.damage = f.damage.saturating_sub(1);
                f.brawl = 1;
                f.wits = 3;
                f.athletics = 3;
                f.skill = f.skill.saturating_sub(1);
            }
            Self::Pink => {
                f.brawl = 3;
                f.wits = 3;
                f.athletics = 3;
                f.skill = f.skill.saturating_sub(1);
                f.mods.firearms += 2;
            }
            Self::Erik => {
                f.strength += 1;
                f.damage += 1;
                f.stamina += 1;
                f.dex -= 1;
                f.wits -= 1;
                f.skill = f.skill.saturating_sub(1);
                f.fortitude = 2;
                f.brawl = 3;
                f.athletics = 2;
            }
            Self::Serena => {
                // misc/serena.npc. A scholar, trained in Auspex, Fortitude and Mortis.
                f.strength -= 1;
                f.damage = f.damage.saturating_sub(1);
                f.dex -= 1;
                f.skill = f.skill.saturating_sub(1);
                f.wits = 4;
                f.fortitude = 1;
                f.brawl = 1;
                f.athletics = 2;
            }
            Self::Wilhem => {
                f.strength += 1;
                f.damage += 1;
                f.wits -= 1;
                f.brawl += 1;
                f.athletics -= 1;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub(super) struct Party {
    pub lead: Person,
    #[serde(default)]
    pub waiting: bool,
    pub others: Vec<Partner>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Partner {
    pub person: Person,
    #[serde(default)]
    pub waiting: bool,
    pub bag: inventory::Bag,
    pub belt: [Item; 3],
    pub vitality: Option<vitae::Vitae>,
    pub training: [bool; 4],
    #[serde(default)]
    pub trained_gun: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub study: Vec<training::Advance>,
    pub wounds: u8,
    pub bashing: u8,
    pub willpower: u8,
    pub at: Option<Pos>,
}

impl Partner {
    #[cfg(test)]
    pub(super) fn cast(modern: bool) -> Vec<Self> {
        if modern {
            vec![Self::pink(), Self::lily(), Self::samuel()]
        } else {
            vec![Self::wilhem(), Self::serena(), Self::erik()]
        }
    }
    // Resource.nob, Misc/WilhemDA.NPC. 120/120 maps to the full 10th
    // generation pool. Use the actual starting weapons and four reserves.
    pub(super) fn wilhem() -> Self {
        use Item::*;
        let mut bag = inventory::Bag::empty();
        for (i, n) in [(Halberd, 1), (Bow, 1), (Arrow, 20), (Flask, 4)] {
            bag.add(i, n);
        }
        bag.equip(Bow);
        bag.equip(Halberd);
        let mut v = vitae::Vitae::christof(true);
        v.generation = 10;
        v.pool = v.limits().0;
        v.instructed = true;
        v.celerity = 0;
        v.presence = 0;
        Self {
            person: Person::Wilhem,
            waiting: false,
            bag,
            belt: [Flask, Item::Minor, Item::Elixir],
            vitality: Some(v),
            training: [false; 4],
            trained_gun: false,
            study: vec![],
            wounds: 0,
            bashing: 0,
            willpower: 5,
            at: None,
        }
    }
    pub(super) fn erik() -> Self {
        let mut m = Self::wilhem();
        m.person = Person::Erik;
        m.bag = inventory::Bag::empty();
        m.bag.add(Item::Hammer, 1);
        m.bag.equip(Item::Hammer);
        m.bag.add(Item::Flask, 2);
        let v = m.vitality.as_mut().unwrap();
        v.generation = m.person.generation();
        v.pool = v.limits().0;
        v.potence = 0;
        v.humanity = 6;
        m
    }
    // Misc/Pink.npc. Convert the full pool to the DA20 cap for his generation.
    pub(super) fn pink() -> Self {
        let mut m = Self::wilhem();
        m.person = Person::Pink;
        let mut bag = inventory::Bag::empty();
        for (i, n) in [
            (Item::Shotgun, 1),
            (Item::Pistol, 1),
            (Item::Flask, 4),
            (Item::Silver, 500),
            (Item::Nine, 15),
            (Item::Shells, 6),
        ] {
            bag.add(i, n);
        }
        bag.reload(Gun::Pistol);
        bag.reload(Gun::Shotgun);
        // Top off the tube after chambering the first round.
        bag.reload(Gun::Shotgun);
        bag.equip(Item::Pistol);
        m.bag = bag;
        let v = m.vitality.as_mut().unwrap();
        v.generation = m.person.generation();
        v.pool = v.limits().0;
        v.humanity = 4;
        v.potence = 2;
        v.celerity = 2;
        v.presence = 2;
        m
    }
    // Misc/Lily.NPC. Her two throwing knives use the existing dagger throws.
    fn lily() -> Self {
        let mut m = Self::wilhem();
        m.person = Person::Lily;
        let mut b = inventory::Bag::empty();
        for (i, n) in [
            (Item::Bracelet, 1),
            (Item::Silver, 50),
            (Item::Flask, 3),
            (Item::Dagger, 2),
        ] {
            b.add(i, n);
        }
        b.equip(Item::Bracelet);
        b.equip(Item::Dagger);
        m.bag = b;
        let v = m.vitality.as_mut().unwrap();
        v.generation = m.person.generation();
        v.pool = v.limits().0;
        v.humanity = 6;
        v.potence = 0;
        v.celerity = 1;
        v.presence = 0;
        m
    }
    // Misc/Samuel.npc. Generation ten, four bags of plasma, no weapon.
    pub(super) fn samuel() -> Self {
        let mut m = Self::wilhem();
        m.person = Person::Samuel;
        m.bag = inventory::Bag::empty();
        m.bag.add(Item::Flask, 4);
        m.bag.add(Item::Silver, 50);
        let v = m.vitality.as_mut().unwrap();
        v.humanity = 6;
        v.potence = 0;
        m
    }
    pub(super) fn serena() -> Self {
        let mut m = Self::wilhem();
        m.person = Person::Serena;
        m.bag = inventory::Bag::empty();
        m.bag.add(Item::Dagger, 1);
        m.bag.equip(Item::Dagger);
        m.bag.add(Item::Flask, 4);
        let v = m.vitality.as_mut().unwrap();
        v.potence = 0;
        v.humanity = 5;
        m
    }
    pub(super) fn valid(&self, c: &Campaign) -> bool {
        c.standing(self.wounds, self.bashing, self.vitality.is_some())
            && self.bashing <= self.wounds
            && self.willpower <= 6
            && self.bag.valid()
            && self.valid_study(c)
            && self
                .at
                .is_none_or(|p| p.into_iter().all(|n| n.abs() < 10000.))
            && self.vitality.is_some_and(|v| {
                v.generation == c.journey.story.generation(self.person)
                    && v.instructed
                    && v.valid(self.wounds, self.bashing)
            })
    }
}
impl Party {
    pub fn size(&self) -> usize {
        self.others.len() + 1
    }
    pub fn has(&self, p: Person) -> bool {
        self.lead == p || self.others.iter().any(|e| e.person == p)
    }
    pub fn index(&self, p: Person) -> Option<usize> {
        if self.lead == p {
            Some(0)
        } else {
            self.others
                .iter()
                .position(|e| e.person == p)
                .map(|i| i + 1)
        }
    }
    pub fn valid(&self, c: &Campaign) -> bool {
        let legacy = &c.journey.story.legacy;
        let present = |p| self.has(p) || legacy.as_ref().is_some_and(|l| l.holds(p));
        self.has(Person::Christof)
            && legacy.as_ref().is_none_or(|l| l.valid(c))
            && self.has(Person::Samuel) == c.journey.story.ny.samuel
            && self.has(Person::Lily) == c.journey.story.temple.lily
            && self.has(Person::Pink)
                == (c.journey.story.london.pink && !c.journey.story.warehouse.exposed)
            && present(Person::Wilhem) == c.journey.story.joined
            && present(Person::Serena) == c.journey.story.serena()
            && self.has(Person::Erik)
                == (c.journey.story.chantry.erik && c.journey.story.hex.erik.is_none())
            && c.journey
                .story
                .hex
                .erik
                .as_ref()
                .is_none_or(|e| e.person == Person::Erik && e.at.is_none() && e.valid(c))
            && self.others.len() <= 3
            && (self.others.is_empty() || c.vitae().is_some_and(|v| v.instructed))
            && self.others.iter().enumerate().all(|(i, m)| {
                m.person != self.lead
                    && !self.others[..i].iter().any(|p| p.person == m.person)
                    && m.valid(c)
            })
    }
}

impl Campaign {
    pub(super) fn company_model(&self, p: Person) -> &'static [u8] {
        if p == Person::Wilhem && self.journey.story.warehouse.exposed {
            return b"wilhemMod.nod";
        }
        if p == Person::Christof && self.journey.story.legacy.is_some() {
            if self.journey.story.london.mugger {
                return b"christofMod.nod";
            }
            let armor = if self.party.lead == p {
                self.bag.get(Slot::Body)
            } else {
                self.party
                    .others
                    .iter()
                    .find(|m| m.person == p)
                    .and_then(|m| m.bag.get(Slot::Body))
            };
            if armor.is_none() {
                return b"christofrags.nod";
            }
        }
        p.model()
    }
    pub(super) fn recruit_samuel(&mut self) {
        if !self.party.has(Person::Samuel)
            && self.party.others.len() < 3
            && self.journey.story.docks_entry(93).is_some()
        {
            self.journey.story.ny.samuel = true;
            self.party.others.push(Partner::samuel());
            self.bring_heirlooms();
        }
    }
    pub(super) fn recruit_lily(&mut self) {
        if !self.party.has(Person::Lily)
            && self.party.others.len() < 3
            && self.party.has(Person::Pink)
        {
            self.journey.story.temple.lily = true;
            self.party.others.push(Partner::lily());
            self.bring_heirlooms();
        }
    }
    pub(super) fn recruit_pink(&mut self) {
        if !self.party.has(Person::Pink) && self.party.others.len() < 3 {
            self.journey.story.london.pink = true;
            self.party.others.push(Partner::pink());
            self.bring_heirlooms();
        }
    }
    pub(super) fn recruit_erik(&mut self) {
        if self.journey.story.chantry.erik
            && self.journey.story.hex.erik.is_none()
            && !self.party.has(Person::Erik)
            && self.party.others.len() < 3
        {
            self.party.others.push(Partner::erik());
            self.bring_heirlooms();
        }
    }
    pub(super) fn recruit_serena(&mut self) {
        if self.journey.story.serena()
            && !self.party.has(Person::Serena)
            && self.party.others.len() < 3
        {
            self.party.others.push(Partner::serena());
            self.bring_heirlooms();
        }
    }
    pub(super) fn recruit_wilhem(&mut self) {
        if !self.party.has(Person::Wilhem) {
            self.party.others.push(Partner::wilhem());
            self.bring_heirlooms();
            self.journey.story.joined = true;
        }
    }
    pub(super) fn swap_sheet(&mut self, i: usize) {
        if i == 0 {
            return;
        }
        let m = &mut self.party.others[i - 1];
        swap(&mut self.party.lead, &mut m.person);
        swap(&mut self.party.waiting, &mut m.waiting);
        swap(&mut self.at, &mut m.at);
        swap(&mut self.bag, &mut m.bag);
        swap(&mut self.belt, &mut m.belt);
        swap(&mut self.journey.vitae, &mut m.vitality);
        swap(&mut self.bashing, &mut m.bashing);
        swap(&mut self.wounds, &mut m.wounds);
        swap(&mut self.willpower, &mut m.willpower);
        swap(&mut self.training, &mut m.training);
        swap(&mut self.trained_gun, &mut m.trained_gun);
        swap(&mut self.study, &mut m.study);
    }
    pub(super) fn sheet(&self, i: usize) -> Self {
        let mut c = self.clone();
        c.swap_sheet(i);
        c
    }
    pub(super) fn reset_formation(&mut self) {
        if let Some(i) = self.party.index(Person::Christof) {
            self.swap_sheet(i)
        }
        for m in &mut self.party.others {
            m.at = None;
            if let Some(v) = &mut m.vitality {
                v.strength = 0;
                v.feral = false;
            }
        }
        self.at = None;
    }
    fn give(&mut self, p: Person, item: Item) -> Result<(), String> {
        let Some(m) = self.party.others.iter_mut().find(|m| m.person == p) else {
            return Err(format!("{} is not here.", p.name()));
        };
        if m.bag.count(item) == u16::MAX {
            return Err(format!("{} cannot carry more of these.", p.name()));
        }
        if !self.bag.move_one(item, &mut m.bag.pieces) {
            return Err(if self.bag.dual && item == Item::Dagger {
                "Put away the off-hand dagger first.".into()
            } else {
                "Unequip the item first.".into()
            });
        }
        m.bag.add(item, 1);
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PersonalTurn {
    pub guard: Defense,
    pub rules: Rules,
    pub target: Option<usize>,
    pub aim: Option<(usize, u8)>,
    pub armed: Option<Attack>,
    pub sprint: bool,
    #[serde(skip)]
    pub follow: std::collections::VecDeque<Pos>,
}
impl Default for PersonalTurn {
    fn default() -> Self {
        Self {
            guard: Defense::None,
            rules: Rules::default(),
            target: None,
            aim: None,
            armed: None,
            sprint: false,
            follow: Default::default(),
        }
    }
}
impl PersonalTurn {
    pub fn reset(&mut self) {
        let grip = self.rules.grip;
        let target = self.target;
        let aim = self.aim;
        let suppression = self.rules.suppression;
        *self = Self {
            target,
            aim,
            ..Self::default()
        };
        self.rules.grip = grip;
        self.rules.suppression = suppression;
    }
    pub fn exchange(&mut self, g: &mut Gate) {
        swap(&mut self.guard, &mut g.guard);
        swap(&mut self.target, &mut g.target);
        swap(&mut self.aim, &mut g.aim);
        swap(&mut self.armed, &mut g.armed);
        swap(&mut self.sprint, &mut g.sprint);
        let a = &mut self.rules;
        let b = &mut g.rules;
        swap(a, b);
        // Keep the shared scene, timing and simultaneous effects on the encounter.
        swap(&mut a.effects, &mut b.effects);
        swap(&mut a.surprise, &mut b.surprise);
        swap(&mut a.enemy_ambush, &mut b.enemy_ambush);
        swap(&mut a.steps, &mut b.steps);
        swap(&mut a.stepping, &mut b.stepping);
        swap(&mut a.sneaking, &mut b.sneaking);
        swap(&mut a.interrupt, &mut b.interrupt);
        swap(&mut a.ending_tie, &mut b.ending_tie);
        swap(&mut a.over, &mut b.over);
        self.follow.clear();
    }
}

impl Gate {
    pub(super) fn team(&self) -> usize {
        self.campaign.party.size()
    }
    /// Why nothing changes hands now.
    pub(super) fn give_block(&self) -> Option<&'static str> {
        if self.phase != Phase::Explore {
            Some("Wait until the fight is over.")
        } else if !self.ready() {
            Some("Finish the current action first.")
        } else {
            None
        }
    }
    pub(super) fn transfer(&mut self, h: &Handle, p: Person, i: Item) {
        let given = if let Some(why) = self.give_block() {
            Err(why.into())
        } else {
            self.campaign.give(p, i)
        };
        match given {
            Ok(()) => {
                self.refresh(h);
                if let Some(i) = self.campaign.party.index(p) {
                    self.refit(h, i);
                }
                self.message(format!("{}   /   {}", p.name(), i.name()));
                self.save(false);
            }
            Err(why) => self.note = why,
        }
    }
    fn can_order(&self) -> bool {
        self.phase == Phase::Explore
            && !self.rules.stepping
            && !self.cinematic()
            && self.reload.is_none()
            && self.timer == 0
            && self.rules.loading.is_none()
    }
    /// The leader goes into Anezka's empty room alone, and nobody draws the
    /// others there. The old screen still marks where they would stand.
    pub(super) fn left_outside(&self, i: usize) -> bool {
        self.new_screen()
            && (1..self.team()).contains(&i)
            && self.campaign.journey.room == crate::gate::prague::Room::Place(20)
    }
    /// Why the company takes no orders now: a new leader, a link, a regroup.
    pub(super) fn order_block(&self) -> Option<&'static str> {
        if self.left_outside(1) {
            Some("The others wait outside.")
        } else if self.can_order() {
            None
        } else if self.phase != Phase::Explore {
            Some("Not during a fight.")
        } else if self.rules.stepping {
            Some("Leave turn mode to change the leader.")
        } else {
            Some("Finish the current action first.")
        }
    }
    /// A key or a click on the figure. Only the old screen lets the camera jump.
    pub(super) fn lead(&mut self, h: &Handle, p: Person) {
        if self.new_screen() {
            self.lead_from_afar(h, p);
        } else {
            self.focus_person(h, p);
        }
    }
    /// Another leader, but the camera stays where the player looks. It comes
    /// back with the next step or when the leader is too far away.
    pub(super) fn lead_from_afar(&mut self, h: &Handle, p: Person) {
        let (old, at) = (self.campaign.party.lead, self.hero().at);
        self.focus_person(h, p);
        if self.campaign.party.lead != old {
            self.hud.anchor.get_or_insert(at);
        }
    }
    /// The camera to one fighter. On the leader it follows again.
    pub(super) fn centre_on(&mut self, i: usize) {
        let Some(u) = self.units.get(i).filter(|u| !u.unseen()) else {
            return;
        };
        if i == HERO {
            self.hud.anchor = None;
            self.hud.detached = false;
        } else {
            self.hud.anchor = Some(u.at);
        }
    }
    pub(super) fn halt_followers(&mut self, h: &Handle) {
        for (u, t) in self.units.iter().skip(1).zip(&mut self.turns) {
            if !t.follow.is_empty() {
                world::stand(h, u.id);
                t.follow.clear();
            }
        }
    }
    pub(super) fn order_company(&mut self, h: &Handle, person: Option<Person>) {
        if self.team() < 2 {
            self.note = "Nobody is with you.".into();
            return;
        }
        if let Some(why) = self.order_block() {
            self.note = why.into();
            return;
        }
        self.halt_followers(h);
        let party = &mut self.campaign.party;
        if let Some(p) = person {
            let Some(i) = party.index(p) else {
                return;
            };
            let wait = if i == 0 {
                &mut party.waiting
            } else {
                &mut party.others[i - 1].waiting
            };
            *wait = !*wait;
            if !*wait {
                self.formation_held = false;
            }
            let wait = *wait;
            self.note = self.order_words(p, i == 0, wait);
            // Whoever leads calls the others, and they answer.
            let line = match (wait, i) {
                (true, _) => acoustics::Line::Stays,
                (false, 0) => acoustics::Line::Gathers,
                (false, _) => acoustics::Line::Follows,
            };
            self.remark(p, line);
        } else {
            self.formation_held = false;
            party.waiting = false;
            for m in &mut party.others {
                m.waiting = false;
            }
            self.note = if self.new_screen() {
                "Everyone follows."
            } else {
                "Regroup"
            }
            .into();
            self.remark(self.campaign.party.lead, acoustics::Line::Gathers);
        }
        self.save(false);
    }
    /// What somebody was just told.
    fn order_words(&self, p: Person, leads: bool, wait: bool) -> String {
        let name = p.name();
        if !self.new_screen() {
            let state = match (wait, leads) {
                (true, true) => "Scout alone",
                (true, false) => "Hold position",
                (false, _) => "Linked",
            };
            return format!("{name}   /   {state}");
        }
        match (wait, leads) {
            (true, true) => format!("{name} goes on alone."),
            (true, false) => format!("{name} waits here."),
            (false, true) => format!("{name} leads the group."),
            (false, false) => format!("{name} follows."),
        }
    }
    pub(super) fn focus_person(&mut self, h: &Handle, p: Person) {
        if let Some(why) = self.order_block() {
            self.note = why.into();
            self.hear_no();
            return;
        }
        if let Some(i) = self.campaign.party.index(p)
            && i != 0
        {
            if self.stop_player(h) {
                return;
            }
            self.halt_followers(h);
            self.formation_held = true;
            self.take_control(i);
            self.sound.voices.led_by(&self.units[HERO]);
            // A reload must find the same spendable coins in the new
            // leader's bag as the live party, including after a haven.
            if self.new_screen() {
                self.campaign.one_purse();
            }
            // The lit card tells it on the new screen, and the goal has a place.
            self.note = if self.new_screen() {
                String::new()
            } else {
                format!("{}   /   {}", p.name(), self.campaign.objective())
            };
            self.save(false);
        }
    }
    pub(super) fn take_control(&mut self, i: usize) {
        if i == 0 || i >= self.team() {
            return;
        }
        self.hud.world.let_go();
        let mut local = std::mem::take(&mut self.turns[i - 1]);
        local.exchange(self);
        self.turns[i - 1] = local;
        self.campaign.swap_sheet(i);
        self.blood_bar();
        self.units.swap(0, i);
        let remap = |id: &mut usize| {
            if *id == 0 {
                *id = i
            } else if *id == i {
                *id = 0
            }
        };
        for n in &mut self.order {
            remap(n)
        }
        for e in &mut self.rules.effects {
            remap(&mut e.who);
            remap(&mut e.to);
        }
        // Only a relic can promise a strike at somebody of the party.
        let turns = self.turns.iter_mut().map(|t| &mut t.rules);
        for r in std::iter::once(&mut self.rules).chain(turns) {
            for a in r.extra.iter_mut().chain(&mut r.queue) {
                if a.relic.is_some() {
                    remap(&mut a.target);
                }
            }
        }
        self.draft = Default::default();
        for m in &mut self.turns {
            m.follow.clear()
        }
        if self.phase != Phase::Explore
            && self.target.is_none_or(|k| {
                !self.units[k].engaged || !self.units[k].alive() || self.units[k].unseen()
            })
        {
            self.target = (self.team()..self.units.len())
                .filter(|&n| {
                    self.units[n].alive() && self.units[n].engaged && !self.units[n].unseen()
                })
                .min_by_key(|&n| self.range(n) as i32);
        }
        self.load_cover();
    }
    pub(super) fn record_party(&self, c: &mut Campaign) {
        for (m, u) in c.party.others.iter_mut().zip(self.units.iter().skip(1)) {
            m.at = Some(u.at);
            m.wounds = u.f.wounds;
            m.bashing = u.f.bashing;
            if let Some(v) = &mut m.vitality {
                v.aggravated = u.f.aggravated;
            }
        }
    }
    // Spawn before the simulation assigns IDs. Keep original scene keys stable.
    pub(crate) fn stage_company(&self, install: &Install, w: &mut World) -> bool {
        let story = &self.campaign.journey.story;
        if self.campaign.journey.room == prague::Room::Place(114) && story.factory.easel {
            let Some(t) = w.things.get_mut(9).filter(|t| t.tmpl == "easel") else {
                return false;
            };
            t.model = Some(b"easelEmpty.nod".to_vec());
        }
        if self.campaign.journey.room == prague::Room::Place(106) && story.cathedral.help {
            let Some(template) = w.things.get(117).filter(|m| m.tmpl == "vukodlak") else {
                return false;
            };
            let sector = template.sector;
            let at = template.position;
            let rotation = template.rotation;
            let forms: &[(usize, &[u8])] = if story.cathedral.zulo {
                &[(117, b"zulo")]
            } else {
                &[(118, b"vukodlaktransform")]
            };
            for &(key, name) in forms {
                let Some(base) = w.things.get(key) else {
                    return false;
                };
                let Some((mut f, _)) =
                    install.template_thing(name, base.key.clone(), Origin::Spawned, &w.sectors)
                else {
                    return false;
                };
                f.position = at;
                f.sector = sector;
                f.rotation = rotation;
                f.birth_pose = Some((rotation, at));
                w.things[key] = f;
            }
            if !story.cathedral.zulo {
                let Some((mut f, _)) = install.template_thing(
                    b"zulotransform",
                    Key::Spawn {
                        template: "zulotransform".into(),
                        ordinal: 1,
                    },
                    Origin::Spawned,
                    &w.sectors,
                ) else {
                    return false;
                };
                f.position = at;
                f.sector = sector;
                f.rotation = rotation;
                f.birth_pose = Some((rotation, at));
                w.things.push(f);
            }
        }
        let spawn: &[(usize, &[u8])] = match self.campaign.journey.room {
            prague::Room::Place(114) if story.factory.met => {
                &[(14, b"ventrue_bat"), (15, b"ventrue_bat")]
            }
            prague::Room::Place(98) if story.factory.tossed => {
                &[(107, b"kazi"), (108, b"teta"), (109, b"zil")]
            }
            _ => &[],
        };
        for &(key, name) in spawn {
            let Some(mark) = w.things.get(key).filter(|m| m.tmpl == "ghost") else {
                return false;
            };
            let Some((mut actor, _)) =
                install.template_thing(name, mark.key.clone(), Origin::Spawned, &w.sectors)
            else {
                return false;
            };
            actor.sector = mark.sector;
            actor.position = mark.position;
            actor.rotation = mark.rotation;
            actor.birth_pose = Some((actor.rotation, actor.position));
            actor.actor_flags &= !(128 | 1);
            w.things[key] = actor;
        }
        let show: &[usize] = match self.campaign.journey.room {
            prague::Room::Place(94) if story.factory.answer != 0 => &[137],
            prague::Room::Place(107) => &[93, 96, 97],
            prague::Room::Place(108) => &[27, 33, 47, 48, 49, 50, 51, 52, 53],
            prague::Room::Place(114) => &[12],
            prague::Room::Place(113) if story.warehouse.exposed && !story.factory.penthouse => {
                &[43]
            }
            prague::Room::Place(94) if story.warehouse.exposed && story.factory.answer == 0 => {
                &[147, 149]
            }
            prague::Room::Place(98) => &[106],
            _ => &[],
        };
        for &key in show {
            let Some(actor) = w.things.get_mut(key) else {
                return false;
            };
            actor.actor_flags &= !(128 | 1);
        }
        if self.campaign.journey.room == prague::Room::Place(101)
            && self.campaign.journey.story.sewer.lake
        {
            let Some(t) = w.things.get(298).filter(|t| t.tmpl == "alligator_swim") else {
                return false;
            };
            let Some((mut animal, _)) =
                install.template_thing(b"alligator", t.key.clone(), Origin::Spawned, &w.sectors)
            else {
                return false;
            };
            animal.position = [-3130., 2177., -1266.];
            animal.rotation = t.rotation;
            animal.birth_pose = Some((animal.rotation, animal.position));
            w.things[298] = animal;
        }
        if let prague::Room::Place(n @ (103 | 105)) = self.campaign.journey.room {
            for &key in if n == 103 { &[252][..] } else { &[90, 91][..] } {
                let Some(t) = w.things.get_mut(key) else {
                    return false;
                };
                t.actor_flags &= !(128 | 1);
            }
        }
        if self.campaign.journey.room == prague::Room::Place(112) {
            let Some(t) = w.things.get_mut(33).filter(|t| t.tmpl == "devnull") else {
                return false;
            };
            t.actor_flags &= !(128 | 1);
        }
        if self.campaign.journey.room == prague::Room::Place(93) {
            let Some(actor) = w.things.get_mut(128).filter(|t| t.tmpl == "georgethorne") else {
                return false;
            };
            actor.actor_flags &= !(128 | 1);
            if !self.campaign.journey.story.ny.samuel {
                let Some(mark) = w.things.get(127).filter(|t| t.tmpl == "samuel") else {
                    return false;
                };
                let Some((mut sam, _)) = install.template_thing(
                    b"samuel",
                    mark.key.clone(),
                    Origin::Spawned,
                    &w.sectors,
                ) else {
                    return false;
                };
                sam.position = mark.position;
                sam.rotation = mark.rotation;
                sam.birth_pose = Some((sam.rotation, sam.position));
                w.things[127] = sam;
            }
        }
        // The downed Interpol mesh lies below the speaking camera. Use the
        // standing agent from the same scene for his last words at key 39.
        if self.campaign.journey.room == prague::Room::Place(92) {
            let Some(t) = w.things.get(39).filter(|t| t.tmpl == "interpolagent") else {
                return false;
            };
            let Some((mut agent, _)) = install.template_thing(
                b"interpolagent_okay",
                t.key.clone(),
                Origin::Spawned,
                &w.sectors,
            ) else {
                return false;
            };
            agent.tmpl = t.tmpl.clone();
            agent.position = t.position;
            agent.rotation = t.rotation;
            agent.birth_pose = Some((agent.rotation, agent.position));
            w.things[39] = agent;
        }
        // ARC3_Gargoyle spawns the guardian at the ghost marker.
        // Keep the marker key stable across reloads.
        // Preserve scene keys for the guards and the amulet carrier at the original spawn markers.
        if self.campaign.journey.room == prague::Room::Place(89)
            && self.campaign.journey.story.heart.barter
        {
            // The original servant leaves when Lucretia transforms. Reuse his slot,
            // which has no defeat key in SET4_29_2, at the script's cobra spawn.
            let Some(mark) = w.things.get(164).filter(|t| t.tmpl == "lucretia") else {
                return false;
            };
            if w.things[161].tmpl != "setite_md" {
                return false;
            }
            let Some((mut snake, _)) = install.template_thing(
                b"giantCobra",
                w.things[161].key.clone(),
                Origin::Spawned,
                &w.sectors,
            ) else {
                return false;
            };
            snake.position = mark.position;
            snake.rotation = mark.rotation;
            snake.birth_pose = Some((snake.rotation, snake.position));
            w.things[161] = snake;
        }
        let spawns: &[(usize, &[u8])] = match self.campaign.journey.room {
            prague::Room::Place(34) => &[(34, b"gargoyle2")],
            prague::Room::Place(51) => &[
                (279, b"tremereanc_amulet"),
                (202, b"hopper"),
                (277, b"hopper"),
                (212, b"darkteutonicknight_hammer"),
                (258, b"darkteutonicknight_hammer"),
                (259, b"rat"),
                (260, b"ratleader"),
            ],
            prague::Room::Place(59) if self.campaign.journey.story.hex.erik.is_some() => {
                &[(53, b"gargoyle_erik")]
            }
            prague::Room::Place(52) => &[
                (436, b"darkteutonicknight_hammer"),
                (380, b"darkteutonicknight_hammer"),
                (435, b"darkteutonicknight_mace"),
                (434, b"ratleader"),
                (379, b"ratleader"),
            ],
            _ => &[],
        };
        for &(key, name) in spawns {
            let Some(mark) = w.things.get(key).filter(|t| t.tmpl == "ghost") else {
                return false;
            };
            let Some((mut actor, _)) =
                install.template_thing(name, mark.key.clone(), Origin::Spawned, &w.sectors)
            else {
                return false;
            };
            actor.sector = mark.sector;
            actor.position = mark.position;
            actor.rotation = mark.rotation;
            actor.birth_pose = Some((actor.rotation, actor.position));
            w.things[key] = actor;
        }
        if self.team() == 1 {
            return true;
        }
        let Some(&p) = w.party.first() else {
            return false;
        };
        let spawn = w.things[p].position;
        // Assign the same world keys even if a different companion leads the turn on load.
        let mut order: Vec<_> = std::iter::once(self.campaign.party.lead)
            .chain(self.campaign.party.others.iter().map(|m| m.person))
            .enumerate()
            .collect();
        order.sort_unstable_by_key(|&(_, person)| person);
        let mut slots = vec![p; order.len()];
        for (index, person) in order {
            if person == Person::Christof {
                continue;
            }
            let name = person.name().to_ascii_lowercase();
            let Some((mut actor, _)) = install.template_thing(
                name.as_bytes(),
                Key::Player(name.clone()),
                Origin::Spawned,
                &w.sectors,
            ) else {
                return false;
            };
            actor.sector = w.things[p].sector;
            actor.position = spawn;
            actor.rotation = w.things[p].rotation;
            actor.birth_pose = Some((actor.rotation, spawn));
            slots[index] = w.things.len();
            w.things.push(actor);
        }
        w.party = slots;
        true
    }
    /// The floor where companion `i` stands when the leader arrives at `start`: the level's own place for it or a step
    /// to the side, always within reach of the leader.
    pub(super) fn free_beside(&self, start: Pos, i: usize, entry: Option<Pos>) -> (usize, Pos) {
        let step = 72. * i as f32;
        let dest = entry.unwrap_or([start[0] - step, start[1], start[2]]);
        let (mut cell, mut at) = self.map.locate(dest);
        if distance(at, start) < 44. {
            (cell, at) = self.map.locate([start[0], start[1] + step, start[2]]);
        }
        let tree = self.map.tree(start);
        if tree.cost[cell] == u32::MAX
            && let Some((j, face)) = self
                .map
                .faces
                .iter()
                .enumerate()
                .filter(|(j, _)| tree.cost[*j] != u32::MAX)
                .min_by_key(|(_, f)| distance(f.centre, dest) as u32)
        {
            cell = j;
            at = face.centre;
        }
        (cell, at)
    }
    pub(super) fn place_company(&mut self, r: &mut Running, install: &Install) {
        let start = self.hero().at;
        for i in 1..self.team() {
            let c = self.campaign.sheet(i);
            let p = r.world.party[i];
            let entry = r
                .world
                .entrance_places()
                .iter()
                .find(|e| e.key == c.journey.entry && e.order == i as u32)
                .map(|e| e.position);
            let (cell, at) = if let Some(at) = c.at {
                self.map.locate(at)
            } else {
                self.free_beside(start, i, entry.filter(|&x| distance(x, start) < 205.))
            };
            world::place(r, p, at);
            let mut u = Unit::new(r.guid(p), p, Kind::Christof, at, cell);
            u.person = Some(c.party.lead);
            u.f = Self::equipped_fighter(&c, c.wounds);
            u.f.bashing = c.bashing;
            let model = c.company_model(c.party.lead);
            if let Some(m) = r.assets.model(install, model)
                && let Some(a) = r.anims[p].as_mut()
            {
                a.model = m;
                r.world.things[p].model = Some(model.to_vec());
            }
            Self::dress(&c.bag, r, p);
            self.units.push(u);
        }
    }
}

/// How a target ranks for a foe, lowest first: not in a grapple with it, not
/// covering it with arrows, sheltered, slipped away, distance.
type Rank = (bool, bool, bool, bool, i32);

/// The first difference decides. Why the winner won and the other lost.
fn edge(won: Rank, lost: Rank) -> (Why, Why) {
    if won.0 != lost.0 {
        (Why::Held, Why::Loose)
    } else if won.1 != lost.1 {
        (Why::Covering, Why::Quiet)
    } else if won.2 != lost.2 {
        (Why::Open, Why::Sheltered)
    } else if won.3 != lost.3 {
        (Why::Open, Why::Slipped)
    } else if won.4 != lost.4 {
        (Why::Nearest, Why::Farther)
    } else {
        (Why::Nearest, Why::AsNear)
    }
}

impl Gate {
    pub(super) fn at_coffin(&self) -> bool {
        self.campaign.journey.story.coffin
            && self.sites.iter().any(|s| {
                s.kind == SiteKind::Prague(prague::Visit::Coffin)
                    && distance(self.hero().at, s.at) <= world::USE
            })
    }
    // The control slot changes hands inside a round. What a member owns is
    // looked up by their place in the company, never by who acts right now.
    pub(super) fn kit_bag(&self, i: usize) -> &inventory::Bag {
        match i {
            HERO => &self.campaign.bag,
            _ => &self.campaign.party.others[i - 1].bag,
        }
    }
    pub(super) fn kit_bag_mut(&mut self, i: usize) -> &mut inventory::Bag {
        match i {
            HERO => &mut self.campaign.bag,
            _ => &mut self.campaign.party.others[i - 1].bag,
        }
    }
    pub(super) fn resolve_left(&self, i: usize) -> u8 {
        match i {
            HERO => self.campaign.willpower,
            _ => self.campaign.party.others[i - 1].willpower,
        }
    }
    pub(super) fn resolve_mut(&mut self, i: usize) -> &mut u8 {
        match i {
            HERO => &mut self.campaign.willpower,
            _ => &mut self.campaign.party.others[i - 1].willpower,
        }
    }
    pub(super) fn vitae_of(&self, i: usize) -> Option<vitae::Vitae> {
        match i {
            HERO => self.campaign.vitae(),
            _ => self.campaign.party.others.get(i - 1)?.vitality,
        }
    }
    pub(super) fn vitae_mut(&mut self, i: usize) -> Option<&mut vitae::Vitae> {
        match i {
            HERO => self.campaign.journey.vitae.as_mut(),
            _ => self.campaign.party.others[i - 1].vitality.as_mut(),
        }
    }
    pub(super) fn rules_of(&self, i: usize) -> &Rules {
        match i {
            HERO => &self.rules,
            _ => &self.turns[i - 1].rules,
        }
    }
    pub(super) fn rules_mut(&mut self, i: usize) -> &mut Rules {
        match i {
            HERO => &mut self.rules,
            _ => &mut self.turns[i - 1].rules,
        }
    }
    /// Every member tracks one hold of their own.
    pub(super) fn grips(&self) -> impl Iterator<Item = tactics::Grip> + '_ {
        std::iter::once(&self.rules)
            .chain(self.turns.iter().map(|t| &t.rules))
            .filter_map(|r| r.grip)
    }
    /// A foe in anybody's hold or clinch has no free defense.
    pub(super) fn held(&self, foe: usize) -> bool {
        self.grips()
            .any(|g| g.foe == foe && (g.clinch || g.holder != foe))
    }
    /// Struggling in a hold gives two dice to every attacker.
    pub(super) fn helpless(&self, i: usize) -> bool {
        if i < self.team() {
            self.rules_of(i)
                .grip
                .is_some_and(|g| !g.clinch && g.holder != HERO)
        } else {
            self.grips()
                .any(|g| !g.clinch && g.foe == i && g.holder != i)
        }
    }
    pub(super) fn was_delayed(&self, i: usize) -> bool {
        if i == 0 {
            self.rules.delayed
        } else {
            self.turns.get(i - 1).is_some_and(|t| t.rules.delayed)
        }
    }
    pub(super) fn focus_next_actor(&mut self) {
        let n = self.current();
        if n < self.team() {
            if self.team() > 1 {
                self.take_control(n);
            }
            return;
        }
        // The hidden attacker rolled against the character who crossed its
        // position. Keep that defender for the first action only.
        if self.rules.enemy_ambush.is_some_and(|(foe, _)| foe == n) {
            let hero = Pick::Hero(self.hero().person.unwrap_or_default());
            self.chose(n, Ask::Target, vec![hero.why(Why::Ambush)]);
            return;
        }
        let tied = (0..self.team()).any(|i| {
            let r = if i == 0 {
                &self.rules
            } else {
                &self.turns[i - 1].rules
            };
            self.units[i].alive()
                && (r.grip.is_some_and(|g| g.foe == n) || r.suppression == Some(n))
        });
        // Who holds back watches the nearest hero.
        let press = self.units[n].condition.intent == Intent::Press;
        if !tied && press && self.team() > 1 {
            self.pick_quarry(n);
            return;
        }
        let enemy = self.units[n].at;
        // A held attacker must resolve that hold, and a declared suppressive
        // shot stays with its owner. A lone hero is the only choice.
        let mut heroes: Vec<_> = (0..self.team())
            .filter(|&i| self.units[i].alive())
            .map(|i| {
                let r = self.rules_of(i);
                let key: Rank = (
                    !r.grip.is_some_and(|g| g.foe == n),
                    r.suppression != Some(n),
                    self.units[i].wild().shelter.is_some() || self.units[i].thought().shelter(),
                    self.passes_over(n, i),
                    distance(self.units[i].at, enemy) as i32,
                );
                (key, i)
            })
            .collect();
        heroes.sort_by_key(|&(key, _)| key);
        let pick = heroes.first().map_or(0, |x| x.1);
        let options = heroes
            .iter()
            .enumerate()
            .map(|(place, &(key, i))| {
                let why = match heroes.get(1) {
                    None => Why::Only,
                    Some(next) if place == 0 => edge(key, next.0).0,
                    _ => edge(heroes[0].0, key).1,
                };
                Pick::Hero(self.units[i].person.unwrap_or_default()).why(why)
            })
            .collect();
        if self.team() > 1 {
            self.take_control(pick);
        }
        self.chose(n, Ask::Target, options);
    }
    pub(super) fn company_tick(&mut self, h: &Handle, dt: u32) {
        let player = self.hero().id;
        h.run(|r, _| r.current = player);
        if self.phase != Phase::Explore
            || self.rules.stepping
            || self.reload.is_some()
            || self.cinematic()
        {
            self.halt_followers(h);
            return;
        }
        let places = self.march_slots(h);
        let mut rank = 0;
        let mut ahead = HERO;
        for i in 1..self.team() {
            let member = &mut self.campaign.party.others[i - 1];
            if let Some(b) = &mut member.vitality {
                b.elapsed(dt)
            }
            // A detached scout never pulls the linked group away from cover.
            // A waiting member also leaves the follow chain when control changes.
            if self.formation_held
                || self.campaign.party.waiting
                || member.waiting
                || !self.units[i].alive()
            {
                self.stop_follower(h, i);
                continue;
            }
            let (leader, start_gap, stop_gap, repath) = match places {
                Some(slots) => (slots[rank], 0.35 * METRE, 0.08 * METRE, 0.5 * METRE),
                None => (self.units[ahead].at, FOLLOW_START, FOLLOW_GAP, 86.),
            };
            rank += 1;
            ahead = i;
            let from = self.units[i].at;
            let gap = distance(leader, from);
            let path = &mut self.turns[i - 1].follow;
            let start = path.is_empty();
            if gap < if start { start_gap } else { stop_gap + 1. } {
                self.stop_follower(h, i);
                continue;
            }
            if path
                .back()
                .is_none_or(|&pos| distance(pos, leader) > repath)
            {
                let tree = self.map.tree(from);
                let Some(route) = self.map.route(&tree, from, leader) else {
                    self.stop_follower(h, i);
                    continue;
                };
                *path = route.into();
            }
            if let Some(door) = self.map.imminent(from, path) {
                if door.access == doors::Access::Approach && door.moving == 0 {
                    self.open_handle(h, door.handle);
                }
                self.stop_follower(h, i);
                continue;
            }
            let pace = if self.rules.sneaking {
                0.405 * 0.64
            } else {
                0.405
            };
            let travel = (dt as f32 * pace).min(gap - stop_gap);
            let at = follow_step(path, from, travel);
            let u = &mut self.units[i];
            let id = u.id;
            u.condition.face(from, at);
            u.at = at;
            u.cell = self.map.locate(at).0;
            CombatWorld::face(h, id, at);
            h.on(id, |r, p, _| world::place(r, p, at));
            if distance(leader, at) <= stop_gap + 1. {
                path.clear();
            }
            if start != path.is_empty() {
                if start {
                    world::travel(h, u, self.rules.sneaking)
                } else {
                    world::stand(h, id)
                }
            }
        }
    }

    fn stop_follower(&mut self, h: &Handle, i: usize) {
        let t = &mut self.turns[i - 1];
        if !t.follow.is_empty() {
            world::stand(h, self.units[i].id);
            t.follow.clear();
        }
    }
}

const FOLLOW_GAP: f32 = 2.45 * METRE;
const FOLLOW_START: f32 = 3. * METRE;

fn follow_step(path: &mut VecDeque<Pos>, mut at: Pos, mut travel: f32) -> Pos {
    while let Some(&next) = path.front() {
        let d = distance(at, next);
        if d > travel && d > 0.1 {
            return std::array::from_fn(|k| at[k] + (next[k] - at[k]) * travel / d);
        }
        at = next;
        travel -= d;
        path.pop_front();
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn armoury_pass_a_rolled_spare_without_copying_the_worn_blade() {
        let mut c = pair();
        let mut expected = c.party.others[0].bag.pieces.0.clone();
        c.bag.add(Item::Sword, 1);
        let p = inventory::Piece::example(Item::Sword, 98, Item::Thorn);
        c.bag.pieces.0.push(p);
        assert!(c.give(Person::Wilhem, Item::Sword).is_ok());
        assert!(c.bag.pieces.is_empty());
        c.swap_sheet(1);
        expected.push(p);
        assert_eq!(c.bag.pieces.0, expected);
        c.swap_sheet(1);
        assert!(c.bag.valid() && c.unique_pieces());
    }
    fn pair() -> Campaign {
        let mut c = Campaign::default();
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        c.journey.story.fealty = 2;
        c.recruit_wilhem();
        c.recruit_wilhem();
        assert_eq!(c.party.size(), 2);
        c
    }
    #[test]
    fn waiting_and_torches_stay_with_the_person() {
        let mut c = pair();
        let mut old = serde_json::to_value(&c.party).unwrap();
        old.as_object_mut().unwrap().remove("waiting");
        old["others"][0].as_object_mut().unwrap().remove("waiting");
        assert_eq!(serde_json::from_value::<Party>(old).unwrap(), c.party);
        c.party.waiting = true;
        c.bag.add(Item::Torch, 1);
        c.bag.lit = true;
        let mut g = Gate::new(1, c, None);
        for (i, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
            let mut u = Unit::new(
                15 + i as i32,
                100 + i,
                Kind::Christof,
                [900. * i as f32, 0., 0.],
                0,
            );
            u.person = Some(p);
            g.units.push(u);
        }
        let lamp = g.carried_lights()[0].unwrap();
        g.take_control(1);
        assert!(g.carried_lights()[0].is_none());
        assert_eq!(g.carried_lights()[1].unwrap().at, lamp.at);
        assert!(g.campaign.party.others[0].waiting && !g.campaign.party.waiting);
        g.campaign.bag.add(Item::Torch, 1);
        g.campaign.bag.lit = true;
        assert_eq!(g.carried_lights().iter().flatten().count(), 2);
        let saved = serde_json::to_vec(&g.snapshot()).unwrap();
        let mut c: Campaign = serde_json::from_slice(&saved).unwrap();
        c.swap_sheet(1);
        assert!(c.party.waiting && c.bag.lit && !c.party.others[0].waiting);
    }

    #[test]
    fn loading_a_spread_out_party_does_not_move_a_scout_until_ordered() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = pair();
        let at = [211., 0., 0.];
        c.at = Some([0.; 3]);
        c.party.others[0].at = Some(at);
        let mut g = Gate::new(0, c, None);
        g.map = nav::Map::practice_floor();
        for (i, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
            let mut u = Unit::new(
                1 + i as i32,
                i,
                Kind::Christof,
                if i == 0 { [0.; 3] } else { at },
                0,
            );
            u.person = Some(p);
            g.units.push(u);
        }
        for dt in [16, 100, 1000] {
            g.company_tick(&h, dt);
            assert_eq!(g.units[1].at, at);
            assert!(g.turns[0].follow.is_empty());
        }
        assert!(!g.campaign.party.others[0].waiting);
        assert!(g.walk_to(&h, HERO, [-50., 0., 0.], Goal::Ground));
        g.company_tick(&h, 50);
        assert!(g.units[1].at[0] < at[0]);
        g.stop(&h);
        g.focus_person(&h, Person::Wilhem);
        assert_eq!(g.campaign.party.lead, Person::Wilhem);
        let saved = g.units[1].at;
        g.company_tick(&h, 120);
        assert_eq!(g.units[1].at, saved);
        g.order_company(&h, None);
        g.company_tick(&h, 120);
        assert_ne!(g.units[1].at, saved);
    }
    #[test]
    fn leaving_initiative_preserves_the_saved_formation_until_the_next_order() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(1, Campaign::with_wilhem(), None);
        g.map = nav::Map::practice_floor();
        let at = [-214.6, -67.3, 0.];
        for (i, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
            let mut u = Unit::new(
                15 + i as i32,
                100 + i,
                Kind::Christof,
                if i == 0 { [0.; 3] } else { at },
                0,
            );
            u.person = Some(p);
            u.engaged = true;
            g.units.push(u);
        }
        g.formation_held = false;
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert!(g.phase == Phase::Explore);
        for dt in [16, 100, 1000] {
            g.company_tick(&h, dt);
            assert_eq!(g.units[1].at, at);
            assert_eq!(g.checkpoint.party.others[0].at, Some(at));
        }
        assert!(g.walk_to(&h, HERO, [50., 0., 0.], Goal::Ground));
        g.company_tick(&h, 50);
        assert_ne!(g.units[1].at, at);
    }

    #[test]
    fn follow_steps_respect_corners_and_stop_outside_the_leader() {
        let mut route = VecDeque::from([[100., 0., 0.], [100., 400., 0.]]);
        let at = follow_step(&mut route, [0.; 3], 150.);
        assert_eq!(at, [100., 50., 0.]);
        let gap = distance(at, route[0]);
        let next = follow_step(&mut route, at, gap - FOLLOW_GAP);
        assert!((distance(next, route[0]) - FOLLOW_GAP).abs() < 0.1);
    }

    #[test]
    fn transferring_a_single_weapon_is_atomic() {
        let mut c = pair();
        c.swap_sheet(1);
        assert!(c.party.valid(&c));
        let f = Gate::equipped_fighter(&c, 0);
        let target = Fighter {
            weapon: Weapon::Unarmed,
            ..KNIGHT
        };
        assert_eq!(Attack::Strike.difficulty(f, KNIGHT), 8);
        assert_eq!(f.weapon, Weapon::Halberd);
        assert_eq!(Attack::Strike.difficulty(f, target), 7);
        assert_eq!(f.damage, 8);
        assert!(c.give(Person::Christof, Item::Halberd).is_err());
        c.bag.equip(Item::Halberd);
        assert!(c.give(Person::Christof, Item::Halberd).is_ok());
        assert!(c.give(Person::Christof, Item::Halberd).is_err());
        assert_eq!(c.bag.count(Item::Halberd), 0);
        c.swap_sheet(1);
        c.bag.add(Item::Shield, 1);
        c.bag.equip(Item::Shield);
        c.bag.equip(Item::Halberd);
        assert!(!c.bag.worn(Item::Shield));
        assert!(c.bag.valid());
        assert_eq!(c.bag.count(Item::Halberd), 1);
    }
    #[test]
    fn the_camera_note_names_the_hero_it_follows() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(1, pair(), None);
        for (i, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
            let mut u = Unit::new(1 + i as i32, i, Kind::Christof, [0.; 3], 0);
            u.person = Some(p);
            g.units.push(u);
        }
        for name in ["Christof", "Wilhem"] {
            g.act(&h, Action::Group);
            assert!(g.hud.detached);
            g.act(&h, Action::Group);
            assert!(!g.hud.detached);
            assert_eq!(g.note, format!("Camera following {name}."));
            g.take_control(1);
        }
    }
    #[test]
    fn focus_transfers_no_health_vitae_targets_or_guards() {
        let c = pair();
        let mut g = Gate::new(1, c, None);
        for i in 0..4 {
            let mut u = Unit::new(
                15 + i as i32,
                100 + i,
                if i < 2 { Kind::Christof } else { Kind::Knight },
                [0.; 3],
                0,
            );
            u.engaged = true;
            if i < 2 {
                let c = g.campaign.sheet(i);
                u.person = Some(c.party.lead);
                u.f = Gate::equipped_fighter(&c, i as u8);
            }
            g.units.push(u);
        }
        g.order = vec![0, 1, 2, 3];
        g.phase = Phase::Player;
        g.target = Some(3);
        assert!(g.campaign.journey.vitae.as_mut().unwrap().pay(2));
        g.rules.delayed = true;
        g.take_control(1);
        assert_eq!(g.order, [1, 0, 2, 3]);
        assert_eq!(g.hero().name(), "Wilhem");
        assert_eq!(g.hero().f.wounds, 1);
        assert_eq!(g.target, Some(2));
        assert!(g.campaign.journey.vitae.as_mut().unwrap().pay(1));
        assert!(!g.campaign.journey.vitae.as_mut().unwrap().pay(1));
        g.guard = Defense::Parry(0);
        g.units[0].acted = true;
        g.take_control(1);
        assert_eq!(g.hero().name(), "Christof");
        assert_eq!(g.hero().f.wounds, 0);
        assert!(!g.hero().acted);
        assert_eq!(g.target, Some(3));
        assert_eq!(g.guard, Defense::None);
        assert!(g.rules.delayed);
        assert_eq!(g.turns[0].guard, Defense::Parry(0));
        let c = g.snapshot();
        assert_eq!(c.vitae().unwrap().pool, 3);
        assert_eq!(c.party.others[0].vitality.unwrap().pool, 12);
        assert_eq!(c.party.others[0].wounds, 1);
    }

    /// The save check and the rules must agree on who is still on their feet:
    /// a mortal, a vampire in control and a companion.
    #[test]
    fn whoever_the_rules_leave_standing_can_be_saved() {
        let coterie = Campaign::with_wilhem;
        for double_health in [false, true] {
            for (mut base, i) in [(Campaign::default(), 0), (coterie(), 0), (coterie(), 1)] {
                base.double_health = double_health;
                assert!(base.valid());
                for wounds in 0..=base.health() {
                    for bashing in 0..=wounds {
                        let mut c = base.clone();
                        if i == 0 {
                            (c.wounds, c.bashing) = (wounds, bashing);
                        } else {
                            let m = &mut c.party.others[i - 1];
                            (m.wounds, m.bashing) = (wounds, bashing);
                        }
                        let mut f = Gate::equipped_fighter(&c.sheet(i), wounds);
                        f.bashing = bashing;
                        assert_eq!(c.valid(), f.conscious(), "{i}: {wounds} / {bashing}");
                    }
                }
            }
        }
    }
}
