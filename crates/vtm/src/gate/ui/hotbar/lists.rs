//! What a person can do, the generated tabs, what things cost, and the hooks
//! of the game into the bar.
use super::*;
use bar::{CUSTOM, POWERS as LEARNED, REACTIONS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Cost {
    Action,
    Movement,
    Blood,
    Willpower,
    Arrows,
}
impl Cost {
    pub const ALL: [Self; 5] = [
        Self::Action,
        Self::Movement,
        Self::Blood,
        Self::Willpower,
        Self::Arrows,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Action => "Action",
            Self::Movement => "Movement",
            Self::Blood => "Blood",
            Self::Willpower => "Willpower",
            Self::Arrows => "Shots",
        }
    }
}
pub(in crate::gate) const LISTS: &str = "Choose All to change the bar.";
/// The lists of the old bar. They never change, and every picture asks them.
fn lane(tab: usize) -> &'static [Tile] {
    static LANES: std::sync::LazyLock<[Vec<Tile>; 5]> = std::sync::LazyLock::new(bar::defaults);
    &LANES[tab - 1]
}
/// The deck a thing goes to when nobody chose one.
pub(super) fn deck(tile: Tile) -> usize {
    match tile {
        Tile::Use(_) => ITEMS,
        Tile::Blood(_) => POWERS,
        _ if lane(LEARNED).contains(&tile) => POWERS,
        Tile::Skill(Plan::Single(_) | Plan::Guard(_)) => MOVES,
        _ if lane(bar::MOVES).contains(&tile) => MOVES,
        _ => POWERS,
    }
}
/// The moves among the powers, the most common first.
fn special() -> Vec<Tile> {
    let mut all = lane(CUSTOM).to_vec();
    for &t in lane(LEARNED) {
        if !all.contains(&t) {
            all.push(t);
        }
    }
    all
}
/// Everything the leading person can do today, by deck, in the order a new
/// bar shows it.
pub(in crate::gate) struct Offers(pub(super) [Vec<Tile>; DECKS]);
impl Offers {
    pub fn decks(&self) -> &[Vec<Tile>; DECKS] {
        &self.0
    }
    pub fn contains(&self, tile: Tile) -> bool {
        self.0.iter().any(|d| d.contains(&tile))
    }
    pub fn of(campaign: &Campaign) -> Self {
        // The old bar knows which powers a person has. Ask it instead of
        // keeping a second list.
        let mut settings = Settings {
            slots: bar::defaults(),
            ..Settings::default()
        };
        Gate::apply_powers(&mut settings, campaign);
        let f = Gate::equipped_fighter(campaign, 0);
        let trained =
            |t: &Tile| !matches!(t, Tile::Skill(p) if tactics::archery_for(*p) > f.archery);
        let mut moves = settings.slots[bar::MOVES - 1].clone();
        // The first eight stand under the keys they had before.
        for (n, d) in [Defense::Block(0), Defense::Parry(0), Defense::Dodge(0)]
            .into_iter()
            .enumerate()
        {
            let tile = Tile::Skill(Plan::Guard(d));
            moves.retain(|&t| t != tile);
            moves.insert((5 + n).min(moves.len()), tile);
        }
        let mut powers = settings.slots[CUSTOM - 1].clone();
        for &t in &settings.slots[LEARNED - 1] {
            if !powers.contains(&t) {
                powers.push(t);
            }
        }
        let mut items = settings.slots[bar::ITEMS - 1].clone();
        moves.retain(trained);
        powers.retain(trained);
        items.retain(|t| matches!(t, Tile::Use(i) if bar::offered(campaign, *i) > 0));
        Self([moves, powers, items])
    }
}

impl Gate {
    /// The bar of the person under control.
    pub(in crate::gate) fn own_bar(&self) -> &Bar {
        static EMPTY: std::sync::LazyLock<Bar> = std::sync::LazyLock::new(Bar::default);
        self.campaign
            .bars
            .of(self.campaign.party.lead)
            .unwrap_or(&EMPTY)
    }
    pub(super) fn own_bar_mut(&mut self) -> Option<&mut Bar> {
        self.campaign.bars.of_mut(self.campaign.party.lead)
    }
    /// The rows in sight and the lock. `Adjust::Rows` and `Adjust::Lock` change
    /// them, for everybody at once.
    pub(in crate::gate) fn bar_sight(&self) -> Sight {
        Sight {
            rows: (self.settings.rows.max(0) as usize).clamp(ROWS[0], ROWS[1]),
            locked: self.settings.locked,
        }
    }
    /// Makes the bar of a person who has none and offers what is new. Cheap
    /// and without effect when nothing changed.
    pub(in crate::gate) fn sync_bar(&mut self) {
        let offers = Offers::of(&self.campaign);
        let rows = self.bar_sight().rows;
        if let Some(bar) = self.own_bar_mut() {
            bar.offer(&offers, rows);
            return;
        }
        let bar = if self.campaign.bars.begun() {
            Bar::starter(&offers, rows)
        } else {
            Bar::taken_over(&self.settings.slots, self.keys.old_slots(), &offers, rows)
        };
        self.campaign.bars.insert(self.campaign.party.lead, bar);
    }
    /// What the places show under the chosen tab. Those of a row that is not in
    /// sight are empty. The keys press this, so a list only ever grows at its
    /// end. What is used up stays in it.
    pub(in crate::gate) fn bar_picture(&self) -> Picture {
        let mut picture = self.tab_picture();
        picture[self.bar_sight().places()..].fill(Tile::Gap);
        picture
    }
    /// True when the places show the player's own order. Everything else is a
    /// list that nobody can rearrange.
    pub(in crate::gate) fn bar_arranged(&self) -> bool {
        self.settings.tab == 0 && self.campaign.bars.filter.is_none()
    }
    /// How many things stand in rows that are not in sight.
    pub(in crate::gate) fn bar_waiting(&self) -> usize {
        let sight = self.bar_sight();
        if self.bar_arranged() {
            return self.own_bar().layout().waiting(sight.rows);
        }
        let hidden = &self.tab_picture()[sight.places()..];
        hidden.iter().filter(|&&t| t != Tile::Gap).count()
    }
    fn tab_picture(&self) -> Picture {
        if let Some(cost) = self.campaign.bars.filter {
            let all = self.own_bar().seen.iter().copied();
            let mut taking = all.filter(|&t| self.costs(t).contains(&cost));
            return std::array::from_fn(|_| taking.next().unwrap_or(Tile::Gap));
        }
        let list = match self.settings.tab {
            0 => return self.own_bar().layout().picture(),
            bar::ITEMS => self.own_bar().known(ITEMS),
            LEARNED => return self.powers(),
            REACTIONS => lane(REACTIONS).to_vec(),
            CUSTOM => self.combined(),
            _ => lane(bar::MOVES).to_vec(),
        };
        std::array::from_fn(|n| list.get(n).copied().unwrap_or(Tile::Gap))
    }
    /// Blood powers fill the top row and the special moves begin in the next
    /// one. Each list goes on from the far end of the other's rows, so a new
    /// power never pushes anything to another key, and if it gets tight the
    /// rarest move gives way. With more than two rows the powers may take
    /// another whole row before that.
    fn powers(&self) -> Picture {
        let blood: Vec<_> = (self.own_bar().known(POWERS).into_iter())
            .filter(|t| matches!(t, Tile::Blood(_)))
            .collect();
        let sight = self.bar_sight();
        let head = blood.len().div_ceil(COLUMNS).min(sight.rows - 1) * COLUMNS;
        let mut picture = [Tile::Gap; CELLS];
        let below = (head..sight.places()).chain((0..head).rev());
        for (place, tile) in below.zip(special()) {
            picture[place] = tile;
        }
        let above = (0..head).chain((head..sight.places()).rev());
        for (place, tile) in above.zip(blood) {
            picture[place] = tile;
        }
        picture
    }
    /// The player's own combinations, then the ones everybody knows.
    pub(in crate::gate) fn combined(&self) -> Vec<Tile> {
        let own = |t: &Tile| matches!(t, Tile::Skill(Plan::Series(_)));
        let mut all: Vec<Tile> = vec![];
        let bar = self.own_bar();
        let placed = (bar.known(POWERS).into_iter()).filter(|&t| bar.layout.find(t).is_some());
        let saved = self.settings.slots[CUSTOM - 1].iter().copied();
        let keys = self.keys.old_slots().into_iter().flatten().map(Tile::Skill);
        let known = special()
            .into_iter()
            .chain(lane(REACTIONS).iter().copied())
            .filter(|t| {
                matches!(
                    t,
                    Tile::Skill(
                        Plan::Pair(..) | Plan::Hail(_) | Plan::Rise(true) | Plan::Ready(true)
                    )
                )
            });
        for t in placed.chain(saved).chain(keys).filter(own).chain(known) {
            if !all.contains(&t) {
                all.push(t);
            }
        }
        all
    }
    /// Why a thing cannot be used now, in the words of the rule that refuses it.
    /// The bar does not go dark for the moment a step or a blow takes.
    pub(in crate::gate) fn tile_reason(&self, tile: Tile) -> Option<&'static str> {
        self.at_rest(|g| g.reason_at_rest(tile))
    }
    fn reason_at_rest(&self, tile: Tile) -> Option<&'static str> {
        if tile == Tile::Gap {
            return Some("Nothing here.");
        }
        let action = self.face(tile).3;
        if self.beast_bars(action) {
            return Some(frenzy::RIDDEN);
        }
        match action {
            Action::Blood(p) => self.power_reason(p),
            // Stones and scrolls open the Armoury at any time. What has no use,
            // such as coins and arrows, only says what it is for.
            Action::Item(i)
                if self.campaign.bag.count(i) > 0
                    && i.slot().is_none()
                    && !bar::USABLE.contains(&i) =>
            {
                (!i.is_stone() && !i.is_scroll()).then(|| i.note())
            }
            Action::Item(i) => self.item_reason(i),
            _ if self.usable(action) => None,
            Action::Select(k @ (Attack::Water | Attack::Stake)) if !self.can_arm(k) => {
                Some(self.attack_item_reason(k))
            }
            // Without a chosen foe the next click names one.
            Action::Select(k) => self.strike_block(k),
            Action::Defend(d) => Some(self.plan_reason(Plan::Guard(d))),
            Action::Plan(p) => Some(self.plan_reason(p)),
            _ => Some("Unavailable now."),
        }
    }
    /// None when the place can be used, otherwise the reason.
    pub(in crate::gate) fn place_reason(&self, place: usize) -> Option<&'static str> {
        self.tile_reason(self.bar_picture().get(place).copied().unwrap_or(Tile::Gap))
    }
    pub(in crate::gate) fn costs(&self, tile: Tile) -> Vec<Cost> {
        use Cost::*;
        match tile {
            Tile::Gap => vec![],
            // The question of `spends_action`, as it stands in a fight.
            Tile::Use(i) if i.slot().is_some() || i.consumable() => vec![Action],
            Tile::Use(_) => vec![],
            Tile::Blood(p) => {
                let (act, will) = match p {
                    vitae::Power::Art(a) => (a.takes_action(), a.spends_will()),
                    p => (
                        matches!(p, vitae::Power::Feed | vitae::Power::Hordes),
                        false,
                    ),
                };
                // Leaving the form is free of blood.
                let leaves = p == vitae::Power::Art(discipline::Art::WolfForm)
                    && self.units.first().is_some_and(|u| u.wild().in_form());
                let blood = p.costs_blood() && !leaves;
                [(act && !leaves, Action), (blood, Blood), (will, Willpower)]
                    .into_iter()
                    .filter_map(|(on, c)| on.then_some(c))
                    .collect()
            }
            Tile::Skill(Plan::Will | Plan::Pain) => vec![Willpower],
            Tile::Skill(Plan::Delay | Plan::Release | Plan::Torch) => vec![],
            // A vampire heals with blood and keeps the action.
            Tile::Skill(Plan::Salve) if self.campaign.vitae().is_some() => vec![Blood],
            Tile::Skill(Plan::Feint) if self.focus_foe().is_some_and(|k| self.free_feint(k)) => {
                vec![]
            }
            Tile::Skill(p) => {
                // Every shot leaves a bow, a crossbow or a magazine.
                let shoots = |k: Attack| k.bow() || k.fire().is_some();
                let (rise, arrows) = match p {
                    Plan::Rise(_) => (true, false),
                    Plan::Single(k) | Plan::Pair(_, k) => (false, shoots(k)),
                    Plan::Hail(_) => (false, true),
                    Plan::Series(s) => (
                        s.0.contains(&Some(series::Step::Rise)),
                        s.0.iter()
                            .flatten()
                            .any(|s| matches!(s, series::Step::Attack(k, _) if shoots(*k))),
                    ),
                    _ => (false, false),
                };
                [(true, Action), (rise, Movement), (arrows, Arrows)]
                    .into_iter()
                    .filter_map(|(on, c)| on.then_some(c))
                    .collect()
            }
        }
    }
    /// What the places would show after a drop, or why it is refused.
    pub(in crate::gate) fn bar_preview(
        &self,
        source: Source,
        place: usize,
    ) -> Result<Option<Picture>, &'static str> {
        if !self.bar_arranged() {
            return Err(LISTS);
        }
        self.own_bar().preview(source, place, self.bar_sight())
    }
    pub(in crate::gate) fn edit_bar(&mut self, h: &Handle, edit: Edit) {
        // Only the player's own arrangement has cells. The other tabs are lists.
        let arranged = self.bar_arranged();
        let sight = self.bar_sight();
        let done = match edit {
            Edit::Press(n) => {
                self.press_place(h, n);
                return;
            }
            Edit::Filter(c) => {
                let now = &mut self.campaign.bars.filter;
                *now = if *now == c { None } else { c };
                return;
            }
            // Nothing may change where the player cannot see it.
            Edit::Scroll(..) if !arranged => return,
            Edit::Put(..) | Edit::Clear(_) | Edit::Divide(..) | Edit::Undo if !arranged => {
                Err(LISTS)
            }
            _ => {
                let Some(bar) = self.own_bar_mut() else {
                    return;
                };
                bar.edit(edit, sight)
            }
        };
        match done {
            Ok(()) => self.keep_bars(),
            Err(why) => {
                self.note = why.into();
                self.hear_no();
            }
        }
    }
    fn press_place(&mut self, h: &Handle, place: usize) {
        let tile = self.bar_picture().get(place).copied().unwrap_or(Tile::Gap);
        if tile == Tile::Gap {
            return;
        }
        let action = self.face(tile).3;
        // During a step or a swing the queue keeps the press for a moment.
        if let Some(why) = self.tile_reason(tile).filter(|_| !self.may_wait(action)) {
            self.note = why.into();
            self.hear_no();
            return;
        }
        if let Some(bar) = self.own_bar_mut() {
            bar.notice(tile);
        }
        self.act(h, action);
    }
    /// An arrangement is not part of the fight. It survives a retry.
    fn keep_bars(&mut self) {
        self.checkpoint.bars = self.campaign.bars.clone();
        self.save(false);
    }
}
impl Bar {
    fn edit(&mut self, edit: Edit, sight: Sight) -> Result<(), &'static str> {
        match edit {
            Edit::Put(from, place) => return self.put(from, place, sight),
            Edit::Add(tile) => return self.add(tile, sight),
            Edit::Clear(place) => return self.clear(place, sight),
            Edit::Undo => return self.undo(sight),
            Edit::Divide(divider, column) => return self.divide(divider, column, sight),
            Edit::Scroll(deck, by) => self.scroll(deck, by, sight),
            Edit::Press(_) | Edit::Filter(_) => {}
        }
        Ok(())
    }
}
