//! The lines of the menu under the right button. Every line does something
//! that exists, and a line that cannot be done says why.
use super::*;
use crate::gate::{
    turns::Maneuver,
    ui::{
        flow::Order,
        menu::{Does, Line},
        spot::{Id, Point},
        view::{
            bits::{fighter, foe_menu},
            party::member_menu,
        },
    },
};
use vtm_game::rpg::dark_ages::Location;

/// A title and its lines, ready for `ui::menu::Menu::new`.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    /// Whom or what they are about.
    pub on: Target,
    pub title: String,
    pub lines: Vec<Line>,
}

impl Choices {
    /// Every line below another as the old menu shows them. A submenu gives
    /// only a window that holds the rest.
    fn rows(&self) -> Vec<(String, Action)> {
        self.lines
            .iter()
            .filter_map(|l| match (l.does, l.sub.first()) {
                (Some(Does::Act(a)), _) if l.note.is_empty() => Some((l.text.clone(), a)),
                (Some(Does::Act(a)), _) => Some((format!("{}   {}", l.text, l.note), a)),
                (_, Some(first)) => match first.does {
                    Some(Does::Act(a @ Action::Body(..))) => Some((l.text.clone(), a)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
    /// Every text in it with the reasons, for the scripts and the tests.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title.as_str()).chain(self.lines.iter().flat_map(|l| {
            std::iter::once(l)
                .chain(&l.sub)
                .flat_map(|l| std::iter::once(l.text.as_str()).chain(l.off.as_deref()))
        }))
    }
}

fn line(text: impl Into<String>, does: Action, off: Option<String>) -> Line {
    Line {
        text: text.into(),
        does: Some(Does::Act(does)),
        off,
        ..Line::default()
    }
}

impl Gate {
    /// Everything that can be done with the thing under the pointer. The
    /// first line is what the left button does.
    pub(in crate::gate) fn menu_for(&mut self, h: &Handle, on: Target) -> Choices {
        let title = match on {
            Target::Foe(i) | Target::Friend(i) => self.units[i].name().to_owned(),
            Target::Thing(i) => self.sites[i].name.to_owned(),
            Target::Ground(_) | Target::Nothing => "Here".into(),
        };
        let mut lines = Vec::new();
        let ours = self.new_screen() && matches!(on, Target::Friend(_));
        if !ours {
            self.first_line(h, on, &mut lines);
        }
        match on {
            Target::Foe(i) => self.foe_lines(h, i, &mut lines),
            Target::Friend(i) if ours => self.member_lines(i, &mut lines),
            Target::Friend(i) => self.friend_lines(h, i, &mut lines),
            Target::Thing(i) => self.thing_lines(h, i, &mut lines),
            Target::Ground(p) => self.ground_lines(h, p, &mut lines),
            Target::Nothing => {}
        }
        if self.armed.is_some() || self.hud.world.power.is_some() {
            lines.push(line("Stop aiming", Action::Cancel, None));
        }
        for l in &mut lines {
            l.off = l.off.as_deref().map(|why| self.brief(why));
            for l in &mut l.sub {
                l.off = l.off.as_deref().map(|why| self.brief(why));
            }
        }
        Choices { on, title, lines }
    }
    fn whom(&self, i: usize) -> Target {
        if i < self.team() {
            Target::Friend(i)
        } else {
            Target::Foe(i)
        }
    }

    /// Gets the lines ready before the right button is released at a place.
    /// The menu itself only reads, but to know what is possible the attacks
    /// have to be tried.
    pub(in crate::gate) fn ready_menu(&mut self, h: &Handle, at: Point) {
        let id = self.ui.hit(at).id;
        let on = match id {
            Id::Act(a @ (Action::Target(_) | Action::Focus(_) | Action::Site(_))) => {
                self.menu_at(a)
            }
            id => fighter(self, id)
                .filter(|&i| i < self.units.len())
                .map(|i| self.whom(i)),
        };
        if let Some(on) = on {
            self.hud.world.menu = Some(self.menu_for(h, on));
        }
    }
    /// Whom or what in the world the right button offers a menu for. Nothing
    /// else may be going on, and with Alt it marks the place instead. While
    /// others act a foe can still be looked at, as on its portrait.
    pub(in crate::gate) fn menu_at(&self, a: Action) -> Option<Target> {
        let others = matches!(self.phase, Phase::Enemy | Phase::Ally | Phase::Resolve);
        let still = match self.phase {
            Phase::Explore => true,
            Phase::Player => self.walk.is_none(),
            _ => others && matches!(a, Action::Target(i) if i >= self.team()),
        };
        let calm = self.new_screen()
            && self.panel == Panel::World
            && still
            && self.armed.is_none()
            && self.hud.world.power.is_none()
            && !self.queue.waiting();
        let on = match a {
            Action::Target(i) if i > 0 && i < self.units.len() => self.whom(i),
            Action::Focus(p) => Target::Friend(self.campaign.party.index(p)?),
            Action::Site(i) if i < self.sites.len() => Target::Thing(i),
            _ => return None,
        };
        (calm && !self.keys.alt()).then_some(on)
    }
    /// The title and the lines that were made ready for it.
    pub(in crate::gate) fn world_menu(&self, on: Target) -> Option<(String, Vec<Line>)> {
        match on {
            Target::Foe(i) if self.units[i].alive() => {
                Some((self.units[i].name().into(), foe_menu(self, i)))
            }
            _ => {
                let menu = self.hud.world.menu.as_ref().filter(|c| c.on == on)?;
                (!menu.lines.is_empty()).then(|| (menu.title.clone(), menu.lines.clone()))
            }
        }
    }
    /// The lines that were made ready for this one.
    pub(in crate::gate) fn menu_of(&self, i: usize) -> &[Line] {
        let menu = self.hud.world.menu.as_ref();
        menu.filter(|c| c.on == self.whom(i))
            .map_or(&[], |c| c.lines.as_slice())
    }

    /// Opens the menu of somebody at the pointer.
    pub(in crate::gate) fn open_context(&mut self, h: &Handle, i: usize, at: (i32, i32)) {
        let choices = self.menu_for(h, self.whom(i));
        self.hud.world.menu = Some(choices);
        self.panel = Panel::Context(i, at.0, at.1);
    }

    pub(in crate::gate) fn context_rows(&self) -> Vec<(String, Action)> {
        self.hud
            .world
            .menu
            .as_ref()
            .map_or_else(Vec::new, Choices::rows)
    }

    /// The words for what a press would do.
    pub(in crate::gate) fn deed_name(&self, aim: &Aim) -> String {
        match (aim.deed, aim.on) {
            (Deed::Strike(k), _) => k.label().into(),
            (Deed::Power(p), _) => p.label().into(),
            (Deed::Use | Deed::Talk | Deed::Take, Target::Thing(i)) => self.site_verb(i).1,
            (Deed::Climb, _) => "Climb".into(),
            (Deed::Lead, Target::Friend(i)) => format!("Lead as {}", self.units[i].name()),
            (Deed::Walk, _) => aim
                .walk
                .as_ref()
                .map_or_else(|| "Walk there".into(), |w| w.text()),
            _ => String::new(),
        }
    }

    fn first_line(&mut self, h: &Handle, on: Target, out: &mut Vec<Line>) {
        let at = match on {
            Target::Foe(i) | Target::Friend(i) => Action::Target(i),
            Target::Thing(i) => Action::Site(i),
            // Open ground offers only to take back an armed move.
            Target::Ground(_) | Target::Nothing => return,
        };
        if on == Target::Friend(HERO) {
            return;
        }
        let aim = self.aim(h, Pointed::at(at), Held::default());
        let text = match self.deed_name(&aim) {
            t if t.is_empty() => match on {
                Target::Foe(_) => "Attack".into(),
                _ => "Nothing to do".into(),
            },
            t => t,
        };
        let does = self.command(&aim).unwrap_or(at);
        let mut first = line(text, does, aim.reason().map(Into::into));
        self.add_chance(&mut first, &aim);
        first.strong = true;
        out.push(first);
    }

    fn add_chance(&self, line: &mut Line, aim: &Aim) {
        if let Some(chance) = aim.chance {
            line.note = crate::gate::figures::percent(chance);
        }
    }

    fn strike_line(&mut self, h: &Handle, i: usize, k: Attack, text: &str) -> Line {
        let aim = self.aim(h, Pointed::at(Action::Against(i, k)), Held::default());
        let mut why = aim.reason().map(Into::into);
        if aim.deed == Deed::Walk && aim.toward.is_none() {
            why = Some("Not in sight. Walk up first.".into());
        }
        let mut out = line(text, Action::Against(i, k), why);
        self.add_chance(&mut out, &aim);
        out
    }

    fn foe_lines(&mut self, h: &Handle, i: usize, out: &mut Vec<Line>) {
        if self.units[i].alive() && !self.units[i].unseen() {
            // What the left button does stands above already.
            let first = out.first().and_then(|l| l.does);
            let told = |a: Action| first == Some(Does::Act(a));
            for k in self.simple_attacks(i) {
                if !told(Action::Against(i, k)) {
                    let line = self.strike_line(h, i, k, k.label());
                    out.push(line);
                }
            }
            let sub = self.called_shots(h, i);
            if !sub.is_empty() {
                out.push(Line::more("Called shot", sub));
            }
            let sub: Vec<_> = [
                Attack::Clinch,
                Attack::Hold,
                Attack::Tackle,
                Attack::Sweep,
                Attack::Disarm,
            ]
            .into_iter()
            .map(|k| self.strike_line(h, i, k, k.label()))
            .collect();
            out.push(Line::more("Grapple and trip", sub));
            // The bar can pick a victim automatically. A right-click must never
            // drink from somebody else (including an ally's shared hold).
            if let Some(v) = self.campaign.vitae() {
                let ready = self.prey() == Some(i);
                // A damaging bite is still legal against a dry target or
                // with a full pool. Say so before the player spends a turn.
                let bite_only = if self.units[i].available_blood() == 0 {
                    Some("No blood to take")
                } else if v.pool >= v.limits().0 {
                    Some("Blood pool full")
                } else {
                    None
                };
                let why = if ready {
                    self.blood_reason(vitae::Power::Feed)
                } else if self.bite_ready(i) {
                    Some("Finish your own hold or mark this foe first.")
                } else if self.hero().condition.bite_foe == Some(i)
                    && self.hero().condition.bite > self.round
                {
                    Some(if bite_only.is_some() {
                        "Next round, stay within 1 m to bite."
                    } else {
                        crate::gate::feeding::NEXT_ROUND
                    })
                } else if self.bite_won(i) || self.communes(HERO) {
                    Some("Move within 1 m and use an action.")
                } else if bite_only.is_some() {
                    Some("Hold first to bite.")
                } else {
                    Some("Grapple and trip: land Hold, Clinch or Tackle first.")
                };
                let mut feed = line(
                    "Feed",
                    Action::Blood(vitae::Power::Feed),
                    why.map(|reason| match bite_only {
                        Some(info) if !ready => format!("{info}. {reason}"),
                        _ => reason.into(),
                    }),
                );
                if why.is_some() {
                    // This also keeps disabled actions out of the legacy list.
                    feed.does = None;
                } else {
                    feed.note = if let Some(info) = bite_only {
                        format!("Bite only · {info}")
                    } else {
                        let blood = self.drink_limit(crate::gate::feeding::Source::Opponent(i));
                        format!("Up to {blood} blood")
                    };
                }
                out.push(feed);
            }
            for p in self.foe_powers() {
                let why = self.power_at(h, p, i).map(Into::into);
                out.push(line(p.label(), Action::Cast(p, i), why));
            }
            if !told(Action::Approach(i)) {
                let walk = Held {
                    walk: true,
                    ..Held::default()
                };
                let aim = self.aim(h, Pointed::at(Action::Target(i)), walk);
                let why = aim.reason().map(Into::into);
                out.push(line("Walk up", Action::Approach(i), why));
            }
            if self.phase == Phase::Player {
                let why = (self.target == Some(i)).then(|| "Already marked.".into());
                out.push(line("Mark", Action::Choose(i), why));
                self.wait_line(i, out);
            }
        }
        let mut last = line("Examine", Action::Open(Panel::Examine(i)), None);
        last.gap = true;
        out.push(last);
        out.push(line("Show the place", Action::Mark(i), None));
    }

    /// Letting somebody go first is only possible while they still have to act.
    fn wait_line(&self, i: usize, out: &mut Vec<Line>) {
        let later = self.order.iter().skip(self.turn + 1).any(|&a| a == i);
        let why = if !later {
            Some("They had their turn this round.".into())
        } else {
            (!self.usable(Action::Delay)).then(|| self.reason(Action::Delay))
        };
        out.push(line("Wait for their turn", Action::WaitFor(i), why));
    }

    /// Attacks without a chosen part of the body that fit the equipment.
    pub(in crate::gate) fn simple_attacks(&self, i: usize) -> Vec<Attack> {
        let b = &self.campaign.bag;
        let f = self.profile(HERO);
        let undead = self.units[i].kind == Kind::Ahzra;
        let mut all = vec![self.primary()];
        if let Some(g) = b.gun().filter(|_| b.ranged) {
            use vtm_game::rpg::firearms::Mode::{Auto, Burst, Single, Strafe};
            all.push(g.shot(Single));
            if g.profile().automatic {
                all.extend([Burst, Auto, Strafe].map(|m| g.shot(m)));
            }
        }
        all.extend([Attack::Strike, Attack::Great]);
        if b.bow().is_some() {
            all.extend([Attack::Shot, Attack::Suppress]);
        }
        if matches!(f.weapon, Weapon::Dagger | Weapon::Spear) {
            all.push(Attack::Throw);
        }
        if undead {
            all.extend([Attack::Water, Attack::Stake]);
        }
        let mut seen = Vec::new();
        all.retain(|k| {
            let new = !seen.contains(k);
            seen.push(*k);
            new
        });
        all
    }

    fn called_shots(&mut self, h: &Handle, i: usize) -> Vec<Line> {
        let k = self.weapon_for(None);
        let Some((mode, ..)) = k.aimed().or_else(|| self.primary().aimed()) else {
            return Vec::new();
        };
        let mut out = vec![line(
            "Choose on the body",
            Action::Body(i, Attack::called(mode, Location::Body, false)),
            self.strike_reason(Attack::called(mode, Location::Body, false), i),
        )];
        for part in Location::ALL {
            if part != Location::Body {
                let line = self.strike_line(h, i, Attack::called(mode, part, false), part.label());
                out.push(line);
            }
        }
        out
    }

    /// Learned powers that ask for a foe.
    pub(in crate::gate) fn foe_powers(&self) -> Vec<vitae::Power> {
        if self.campaign.vitae().is_none() {
            return Vec::new();
        }
        let soul = self.campaign.insight(self.campaign.party.lead) >= 2;
        let arts = discipline::Art::ALL
            .iter()
            .filter(|a| a.aimed() && a.learned(&self.campaign))
            .map(|&a| vitae::Power::Art(a));
        soul.then_some(vitae::Power::Soul)
            .into_iter()
            .chain(arts)
            .collect()
    }

    /// The lines of the card. Whoever was pressed needs no showing, and what is
    /// selected in a bag is given on the card.
    fn member_lines(&mut self, i: usize, out: &mut Vec<Line>) {
        out.extend(member_menu(self, i));
        out.retain(|l| {
            let give = matches!(l.does, Some(Does::Order(Order::Items(_))));
            !give && l.does != Some(Does::Act(Action::Centre(i)))
        });
        if self.phase != Phase::Player {
            return;
        }
        let from = out.len();
        if i == HERO {
            let why = (!self.usable(Action::Delay)).then(|| self.reason(Action::Delay));
            out.push(line("Delay", Action::Delay, why));
        } else {
            self.wait_line(i, out);
        }
        if let Some(l) = out.get_mut(from) {
            l.gap = true;
        }
    }
    /// The same for the old screen, which has no cards.
    fn friend_lines(&mut self, _: &Handle, i: usize, out: &mut Vec<Line>) {
        let Some(p) = self.units[i].person else {
            return;
        };
        let order = self.order_block().map(String::from);
        if i != HERO {
            let party = &self.campaign.party;
            let waits = match party.index(p) {
                Some(0) => party.waiting,
                Some(n) => party.others[n - 1].waiting,
                None => false,
            };
            let text = if waits { "Follow" } else { "Wait here" };
            out.push(line(text, Action::Link(p), order.clone()));
        }
        if self.team() > 1 {
            out.push(line("Gather the group", Action::Regroup, order.clone()));
        }
        // The bag and the sheet belong to whoever leads.
        if i == HERO {
            out.push(line("Open the bag", Action::Open(Panel::Inventory), None));
            out.push(line("Open the character", Action::Open(Panel::Sheet), None));
        }
        if i != HERO && self.phase == Phase::Player {
            self.wait_line(i, out);
        }
        if i == HERO && self.phase == Phase::Player {
            let why = (!self.usable(Action::Delay)).then(|| self.reason(Action::Delay));
            out.push(line("Delay", Action::Delay, why));
        }
        if i != HERO {
            out.push(line("Examine", Action::Open(Panel::Examine(i)), None));
            out.push(line("Show the place", Action::Mark(i), None));
        }
    }

    /// A slope can be climbed instead of walked over. It is slower and rolled.
    fn ground_lines(&mut self, h: &Handle, p: Pos, out: &mut Vec<Line>) {
        if !self.slope(p) {
            return;
        }
        let climb = Held {
            climb: true,
            ..Held::default()
        };
        let aim = self.aim(h, Pointed::at(Action::Move(p)), climb);
        let why = aim.reason().map(Into::into);
        out.push(line("Climb", Action::Climb(p), why));
    }

    fn thing_lines(&mut self, h: &Handle, i: usize, out: &mut Vec<Line>) {
        let walk = Held {
            walk: true,
            ..Held::default()
        };
        let aim = self.aim(h, Pointed::at(Action::Site(i)), walk);
        if let Some(does) = self.command(&aim) {
            out.push(line("Walk there", does, aim.reason().map(Into::into)));
        }
    }
}
