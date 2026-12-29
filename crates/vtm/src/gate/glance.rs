//! Short, context-sensitive captions for the game surface. The actual
//! dice and modifiers still belong to the combat history.
use super::{canvas::*, *};
use vtm_game::rpg::dark_ages::Damage;

impl Gate {
    pub(super) fn hit_glance(
        &self,
        k: Attack,
        to: Option<usize>,
        f: Fighter,
        detail: bool,
    ) -> Vec<String> {
        self.step_glance(k, to, f, Default::default(), detail)
    }

    /// The same for a later step, once the plan has used up some effects.
    fn step_glance(
        &self,
        k: Attack,
        to: Option<usize>,
        f: Fighter,
        used: wonders::Used,
        detail: bool,
    ) -> Vec<String> {
        let target = to.filter(|&i| i > HERO && i < self.units.len());
        let v = target.map_or(RAT, |i| self.struck(i, k, used));
        let reach = self.attack_range(HERO, k, f.weapon);
        let away = |i| self.range_cost(HERO, k, f.weapon, self.range(i) / METRE);
        let beyond = target.is_some_and(|i| away(i).is_none());
        let automatic = (k == Attack::Crush || v.mods.immobile) && k.hit_chance(f, v) == 100;
        let mut lines = Vec::new();
        if self.phase == Phase::React && f.mods.step == 0 {
            lines.push("Defend or keep your turn first.".into());
        } else if beyond && k.ranged() {
            lines.push("Out of range".into());
        } else if automatic {
            lines.push("Automatic hit".into());
        } else if target.is_some() {
            lines.push(format!("{}% before defense", k.hit_chance(f, v)));
        } else {
            lines.push(format!("Reach   {reach:.1} m"));
        }
        if let Some(why) = target.and_then(|i| self.far_opening(k, i, reach)) {
            lines.push(why.into());
        }
        let effect = match k {
            Attack::Disarm => Some("Beat Strength. Their weapon is gone this fight."),
            Attack::Hold => Some("Restrain without damage."),
            Attack::Tackle => Some("Both risk falling."),
            Attack::Clinch => Some("Grapple on a hit."),
            Attack::Sweep => Some("Knock down on a hit."),
            Attack::Great => Some("+2 damage dice. No defense."),
            Attack::Stake | Attack::Impale => Some("Ahzra only. Three wounds paralyse her."),
            Attack::Water => Some("Ahzra only. She cannot soak it."),
            _ => None,
        };
        // The short tooltip shows two lines, so both share the second.
        let guard = target.and_then(|i| self.guard_note(HERO, i, k));
        let mut notes = Vec::from_iter(guard.map(String::from));
        notes.extend(self.relic_words(Plan::Single(k), target));
        if !notes.is_empty() {
            lines.push(notes.join(" "));
        }
        if detail {
            if !automatic {
                let roll = format!("{} dice at {}", f.attack_pool(k), k.difficulty(f, v));
                if target.is_some() {
                    lines[0].push_str(&format!("   /   {roll}"));
                } else {
                    lines[0] = roll;
                }
            }
            lines.push(match target {
                Some(i) => format!(
                    "Range   {reach:.1} m   /   {:.1} m away",
                    self.range(i) / METRE
                ),
                None => format!("Range   {reach:.1} m"),
            });
            let dmg = k.damage_pool(f, 1);
            if dmg > 0 && !matches!(k, Attack::Hold | Attack::Disarm) {
                let auto = k.automatic_damage(f, 1);
                let mut hit = if auto > 0 {
                    format!(
                        "{}d + {auto} guaranteed {}",
                        dmg - auto,
                        k.enchanted_damage(f, v, 1).label()
                    )
                } else {
                    format!("{dmg}d {} on one hit", k.enchanted_damage(f, v, 1).label())
                };
                if target.is_some() {
                    hit.push_str(&format!("   /   {}d soak", k.soak_pool(f, v)));
                    let sure = dice::sure_soak(k, v);
                    if sure > 0 {
                        hit.push_str(&format!(" + {sure} automatic"));
                    }
                }
                lines.push(hit);
            }
        }
        if f.mods.charm.daybreak
            && !f.mods.charm.ignite
            && k.inflicted_damage(f, v) == Damage::Lethal
        {
            lines.push("Daybreak   /   3+ net successes turn the hit aggravated".into());
        }
        if let Some(text) = effect {
            lines.push(text.into());
        } else if !detail
            && let Some(blurb) = self.attack_blurb(k)
            && !matches!(k, Attack::Called(..))
        {
            lines.push(blurb.into());
        }
        lines
    }

    pub(super) fn guard_glance(&self, d: Defense, detail: bool) -> Vec<String> {
        if !self.can_guard(d, 0) {
            return vec![self.plan_reason(Plan::Guard(d)).into()];
        }
        let (who, incoming) = self.guard_threat(true);
        let f = self.defending(who, HERO, d);
        let mut lines = vec![format!(
            "{}    /    {} dice at {}",
            if self.goes_on() {
                "Second action"
            } else {
                "Full turn"
            },
            f.defense_pool(d),
            f.defense_difficulty(d, incoming)
        )];
        if detail {
            if self.phase == Phase::React {
                lines.push(format!(
                    "{}    /    {}",
                    self.units[who].name(),
                    self.threat_roll()
                ));
            }
            lines.push(self.guard_lasts(d).into());
            if matches!(d, Defense::Dodge(_)) && self.under_fire() {
                lines.push(dice::BULLET_DODGE.into());
            }
            if matches!(d, Defense::Parry(_)) && incoming.unarmed(self.profile(who).weapon) {
                lines.push("A winning parry can counter.".into());
            }
        }
        lines.extend(self.relic_words(Plan::Guard(d), None));
        lines
    }

    fn plan_glance(&self, p: Plan, detail: bool) -> Vec<String> {
        if let Plan::Guard(d) = p {
            return self.guard_glance(d, detail);
        }
        if let Plan::Single(k) = p {
            return self.move_glance(k, self.plan_target(), detail);
        }
        if matches!(
            p,
            Plan::Pair(..) | Plan::Hail(_) | Plan::Rise(true) | Plan::Ready(true) | Plan::Series(_)
        ) {
            let mut lines: Vec<String> = match self.checked_series(p) {
                Err(why) => return vec![why.into()],
                Ok((s, rolls)) if detail => rolls
                    .into_iter()
                    .enumerate()
                    .map(|(i, (pool, diff))| {
                        let step = s.0[i].expect("validated series").label();
                        if pool == 0 {
                            format!("{}.  {step}", i + 1)
                        } else {
                            format!("{}.  {step}    /    {pool} dice at {diff}", i + 1)
                        }
                    })
                    .collect(),
                Ok((s, _)) => vec![match p {
                    Plan::Pair(..) => "Defend now. Attack later.".into(),
                    Plan::Hail(n) => format!("{n} arrows   /   Aim applies once"),
                    _ => s.name(),
                }],
            };
            lines.extend(self.relic_words(p, self.plan_target()));
            return lines;
        }
        if !self.can_plan(p) {
            return vec![self.plan_reason(p).into()];
        }
        let mut lines = match p {
            Plan::Will => vec!["+1 success   /   1 Willpower".into()],
            Plan::Pain => vec!["Ignore wound penalties   /   1 Willpower".into()],
            Plan::Run => vec!["Double movement   /   Full turn".into()],
            Plan::Delay => vec!["Act last this round.".into()],
            Plan::Aim => vec![if self.campaign.bag.gun().is_some() {
                format!("+{}d first turn   /   Single shot", self.aim_dice(HERO, 1))
            } else {
                "+1 bow die   /   Full turn".into()
            }],
            Plan::Hide if self.campaign.obfuscate() => vec![
                if self.silence() {
                    "End silence."
                } else {
                    "Silence of Death / 7 m. You remain visible."
                }
                .into(),
            ],
            Plan::Hide => vec![
                if self.rules.sneaking {
                    "Leave hiding."
                } else {
                    "Approach unseen for an ambush."
                }
                .into(),
            ],
            Plan::Salve if self.campaign.vitae().is_some() => self.blood_tip(vitae::Power::Mend),
            _ => self
                .plan_blurb(p)
                .map(|b| vec![b.into()])
                .unwrap_or_default(),
        };
        if self.free_swap(p) {
            lines.push("Quick Hands: free, your turn goes on.".into());
        }
        if detail {
            match p {
                Plan::Will | Plan::Pain => {
                    lines.push(format!("{} / 6 Willpower left", self.campaign.willpower))
                }
                Plan::Aim => {
                    lines.push(format!(
                        "Up to +{}. Moving or defending breaks aim.",
                        self.aim_dice(HERO, 3)
                    ));
                    lines.push(
                        "Not at a target that moved more than 7 m this round or last.".into(),
                    );
                }
                // The line above already names the price.
                Plan::Salve if self.campaign.vitae().is_some() => {}
                _ if self.free_swap(p) => {}
                _ => {
                    let odds = self.plan_odds(p);
                    if !lines.contains(&odds) && !odds.is_empty() {
                        lines.push(odds);
                    }
                }
            }
        }
        lines.extend(self.relic_words(p, self.plan_target()));
        lines
    }

    fn move_glance(&self, k: Attack, to: Option<usize>, detail: bool) -> Vec<String> {
        let f = match to {
            Some(i) => self.attack_profile(k, i),
            None => Self::untargeted(self.planned(k, None, series::Moment::default()), k),
        };
        self.hit_glance(k, to, f, detail)
    }

    /// Keep a typed, short version of each action. Never cut a rules
    /// calculation in half or infer gameplay information from its wording.
    pub(super) fn finish_tip(&self, action: Action, tip: &mut Tooltip, more: bool) {
        if tip.peek.is_some() {
            return;
        }
        let mut badge = None;
        let action = match action {
            Action::Slot(s) => self.campaign.bag.get(s).map_or(action, Action::Item),
            _ => action,
        };
        let mut colour = SILVER;
        let lines = match action {
            Action::AimPart(k) => {
                badge = Some(bar::plan_icon(Plan::Single(k), Item::Sword));
                colour = AMBER;
                self.location_hint(k, more)
            }
            Action::Select(k) | Action::Attack(k) | Action::Against(_, k) => {
                let target = match action {
                    Action::Against(i, _) => Some(i),
                    _ => self.plan_target(),
                };
                badge = Some(bar::plan_icon(
                    Plan::Single(k),
                    self.campaign.bag.get(Slot::Main).unwrap_or(Item::Gloves),
                ));
                colour = RED;
                self.move_glance(k, target, more)
            }
            Action::QuickAttack if self.rules.extra.is_some() => {
                let k = self
                    .rules
                    .extra
                    .map_or_else(|| self.primary(), |a| a.attack);
                badge = Some(bar::plan_icon(Plan::Single(k), Item::Sword));
                colour = AMBER;
                self.move_glance(k, self.plan_target(), more)
            }
            Action::Blood(p) => {
                let blocked = self.power_reason(p);
                badge = Some(p.icon());
                colour = if blocked.is_some() { AMBER } else { MINT };
                let mut lines = std::mem::take(&mut tip.lines);
                if !more {
                    if let Some(aimed) = self.aimed_glance(p, blocked) {
                        lines = aimed;
                    } else if let Some(why) = blocked
                        && lines.len() > 2
                        && lines.last().is_some_and(|line| line == why)
                        && !(p == vitae::Power::Celerity
                            && self.hero().condition.powers.pending > 0)
                    {
                        let last = lines.len() - 1;
                        lines.swap(1, last);
                    }
                }
                lines
            }
            Action::Defend(d) => {
                badge = Some(bar::plan_icon(Plan::Guard(d), Item::Shield));
                colour = MINT;
                self.guard_glance(d, more)
            }
            Action::Plan(p) => {
                badge = Some(bar::plan_icon(
                    p,
                    maneuvers::entry(p).map_or(Item::Sword, |e| e.3),
                ));
                colour = match p {
                    Plan::Guard(_) => MINT,
                    Plan::Pair(..) | Plan::Series(_) => AMBER,
                    Plan::Single(_) => RED,
                    _ => SILVER,
                };
                self.plan_glance(p, more)
            }
            Action::Compose(planner::Edit::Inspect(j)) => {
                let s = self.draft.steps();
                if let Some(Some(step)) = s.0.get(j) {
                    badge = Some(step.icon());
                    colour = AMBER;
                }
                let mut info = self.step_hint(s, j, false);
                if more && let Some(Some(Step::Attack(k, Some(i)))) = s.0.get(j) {
                    let now = self.moment(s, j);
                    let f = self.planned(*k, Some(*i), now);
                    info = self.step_glance(*k, Some(*i), f, now.used, true);
                }
                info
            }
            Action::Target(i) if i < self.units.len() => {
                let u = &self.units[i];
                let f = self.profile(i);
                let mut info = vec![format!(
                    "{} / {} HP   /   {:.1} m",
                    f.health().saturating_sub(f.wounds),
                    f.health(),
                    self.range(i) / METRE
                )];
                let effects = self.foe_effects(i);
                if let Some(b) = effects.first() {
                    badge = Some(b.icon);
                    info[0].push_str(&format!("   /   {}", b.title));
                }
                if self.phase == Phase::React && i == self.current() {
                    info.push(self.response_title());
                    colour = RED;
                } else if let Some(k) = self.armed
                    && i != HERO
                {
                    info.extend(self.move_glance(k, Some(i), more));
                } else if let Some(icon) = self.stance(i) {
                    colour = icon.colour();
                    info.push(icon.hint().into());
                    info.extend(self.plan_text(i));
                    if more {
                        info.push(format!("Initiative {}   /   {}", u.score, f.wound()));
                        let defense = f.soak(Damage::Lethal, 0, false);
                        let mut traits = format!("Lethal soak   {defense}d");
                        if f.potence > 0 {
                            traits.push_str(&format!("    /    Potence {}", f.potence));
                        }
                        if f.fortitude > 0 {
                            traits.push_str(&format!("    /    Fortitude {}", f.fortitude));
                        }
                        if f.celerity > 0 {
                            traits.push_str(&format!("    /    Celerity {}", f.celerity));
                        }
                        info.push(traits);
                    }
                } else if more {
                    let init = self.initiative_hint(i);
                    if u.engaged {
                        info.push(format!("Initiative {}   /   {}", u.score, f.wound()));
                    } else if let Some(first) = init.first() {
                        info.push(first.clone());
                    }
                    info.push(format!(
                        "Soak   {}d bashing    /    {}d lethal",
                        f.soak(Damage::Bashing, 0, false),
                        f.soak(Damage::Lethal, 0, false)
                    ));
                } else if let Some(line) = tip.lines.first()
                    && !line.is_empty()
                {
                    info.push(line.clone());
                }
                if more {
                    for b in effects {
                        info.push(format!("{}   /   {}", b.title, b.explain(u)));
                    }
                }
                info
            }
            Action::Item(i)
            | Action::Ordinary(i)
            | Action::Copy(i, _)
            | Action::StashCopy(i, _)
            | Action::RetrieveCopy(i, _)
            | Action::Take(Some(i))
            | Action::Stash(i, _)
            | Action::Retrieve(i, _) => {
                badge = Some(i.icon());
                colour = AMBER;
                let b = &self.campaign.bag;
                let mut info = vec![i.description(self.campaign.double_health).into()];
                let piece = match action {
                    Action::Ordinary(_) => None,
                    Action::Copy(_, mark) | Action::StashCopy(_, mark) => b.by_mark(mark),
                    Action::RetrieveCopy(_, mark) => {
                        let stored = &self.campaign.stored.0;
                        stored.iter().copied().find(|p| p.mark == mark)
                    }
                    Action::Take(_) => self.loot_copy(i),
                    Action::Stash(..) => b.next_spare(i),
                    Action::Retrieve(..) => {
                        self.campaign.stored.0.iter().copied().find(|p| p.item == i)
                    }
                    _ => b.displayed(i),
                };
                if let Some(p) = piece {
                    colour = p.quality.colour();
                    info.insert(0, p.summary());
                    // The short card of a relic keeps its room for the rule.
                    if !more
                        && !i.relic()
                        && let Some(line) = p.motto()
                    {
                        info.insert(1, line);
                    }
                    if more {
                        info.extend(p.lines());
                    } else if let Some(curse) = p.curse {
                        let (_, tag, cost) = curse.price();
                        info.insert(1, format!("+1 first stat  /  {cost} {}", tag.label()));
                    }
                }
                let using = matches!(
                    action,
                    Action::Item(_) | Action::Ordinary(_) | Action::Copy(..)
                );
                let cost = if !using {
                    None
                } else if b.count(i) == 0 {
                    Some("Empty")
                } else if i.healing() > 0 && self.hero().f.wounds == 0 {
                    Some("Full health")
                } else if i == Item::Remedy && !self.campaign.infected {
                    Some("No fever")
                } else if i.slot().is_none() && !bar::USABLE.contains(&i) {
                    // Gems and scrolls open the Armoury at any time. The rest,
                    // such as ammunition and coins, has no use of its own.
                    None
                } else if !self.usable(action) {
                    self.item_reason(i).or(Some("Action unavailable"))
                } else if self.spends_action(i) {
                    Some("1 action")
                } else {
                    None
                };
                if let Some(slot) = i.slot() {
                    let change = self.compare_copy(i, piece);
                    if let Some(why) = cost {
                        info.push(why.into());
                        if more {
                            info.push(change);
                        }
                    } else {
                        info.push(change);
                    }
                    if more && let Some(other) = b.get(slot).filter(|other| *other != i) {
                        info.push(format!("Equipped    {}", other.name()));
                    }
                } else if let Some(why) = cost {
                    info.push(why.into());
                }
                if more {
                    info.push(format!(
                        "Carried {}   /   {:.1} kg each   /   Stored {}",
                        b.count(i),
                        f32::from(i.weight()) / 10.,
                        self.campaign.stash[i as usize]
                    ));
                }
                info
            }
            _ => {
                let mut lines = std::mem::take(&mut tip.lines);
                if more
                    && let Some(detail) = self.dice_hint(action, true)
                    && !detail.is_empty()
                {
                    lines = detail;
                }
                lines
            }
        };
        tip.badge = badge;
        tip.accent = colour;
        tip.more = (!more
            && (badge.is_some() || lines.len() > 2 || matches!(action, Action::Target(_))))
        .then(|| self.keys.name(Bind::Labels))
        .filter(|key| !key.is_empty());
        tip.lines = lines
            .into_iter()
            .filter(|s| !s.is_empty())
            .take(if more { usize::MAX } else { 2 })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armoury_a_second_copy_in_the_shop_has_its_own_comparison_and_price_of_sale() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        let item = Item::Mail;
        let c = &mut g.campaign;
        c.bag = inventory::Bag::empty();
        let a = c.shop_piece(item).unwrap();
        c.bag.add(item, 1);
        c.bought(item);
        assert!(c.bag.wear_piece(a.mark));
        let b = c.shop_piece(item).unwrap();
        assert_ne!(a.mark, b.mark);
        let before = g.campaign.bag.clone();
        let note = g.compare_copy(item, Some(b));
        assert!(note.starts_with("On"));
        assert!(!note.starts_with("On removal"));
        assert_eq!(g.campaign.bag, before);
        let c = &mut g.campaign;
        c.bag.add(item, 1);
        c.bought(item);
        assert_eq!(c.bag.next_spare(item), Some(b));
        assert_eq!(c.bag.displayed(item).unwrap().mark, a.mark);
        c.bag.add(item, 1);
        assert_eq!(c.bag.next_spare(item), None);
        assert!(c.bag.take(item));
        assert_eq!(c.bag.next_spare(item), Some(b));
        assert!(c.bag.take(item));
        assert!(c.bag.by_mark(b.mark).is_none());
        assert_eq!(c.bag.displayed(item).unwrap().mark, a.mark);
    }

    #[test]
    fn the_item_comparison_counts_gear_that_helps_within_3_m_for_every_blow() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.campaign.bag.add(Item::Courier, 1);
        // The first number is the attack, or the attack before the change.
        let dice = |g: &Gate, i: Item| {
            let line = g.comparison(i);
            let mut words = line.split_whitespace();
            words
                .find_map(|w| w.trim_end_matches('d').parse::<u8>().ok())
                .unwrap()
        };
        let blade = dice(&g, Item::Helm);
        assert_eq!(dice(&g, Item::Courier), blade + 1);
        g.campaign.bag.ranged = true;
        assert_eq!(dice(&g, Item::Courier), dice(&g, Item::Helm));
        // A ring that trades one kind of attack for another compares blows too.
        let ring = dice(&g, Item::Boar);
        assert!(g.campaign.bag.equip(Item::Courier));
        assert_eq!(dice(&g, Item::Boar), ring + 1);
    }

    #[test]
    fn a_move_without_a_target_counts_gear_that_helps_within_3_m() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        // Both texts start with the number of dice.
        let dice = |g: &Gate, k: Attack| {
            [
                g.plan_odds(Plan::Single(k)),
                g.move_glance(k, None, true).remove(0),
            ]
            .map(|s| s.split(' ').next().unwrap().parse::<u8>().unwrap())
        };
        let [blow, shot] = [Attack::Strike, Attack::Shot].map(|k| dice(&g, k));
        g.campaign.bag.add(Item::Courier, 1);
        assert!(g.campaign.bag.equip(Item::Courier));
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        assert_eq!(dice(&g, Attack::Strike), blow.map(|n| n + 1));
        assert_eq!(dice(&g, Attack::Shot), shot, "a shot may go anywhere");
    }

    #[test]
    fn inventory_hover_keeps_the_comparison_and_uses_the_equipped_weapon() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.panel = Panel::Inventory;
        let mut t = Tooltip {
            source: [0; 4],
            title: String::new(),
            lines: vec![],
            badge: None,
            accent: SILVER,
            more: None,
            peek: None,
        };
        let weapon = g.campaign.bag.get(Slot::Main).unwrap();
        g.finish_tip(Action::Slot(Slot::Main), &mut t, g.hud.labels);
        assert_eq!(t.badge, Some(weapon.icon()));
        assert_eq!(t.lines.len(), 2);
        assert_eq!(t.lines[1], g.comparison(weapon));
        assert_eq!(t.more.as_deref(), Some("Alt"));
        g.hud.labels = true;
        g.finish_tip(Action::Item(Item::Dagger), &mut t, g.hud.labels);
        assert!(t.lines.contains(&g.comparison(Item::Dagger)));
        assert!(t.lines.iter().any(|v| v.ends_with(weapon.name())));
        assert!(t.lines.len() <= 4 && t.more.is_none());
        g.hud.labels = false;
        g.finish_tip(Action::Item(Item::Minor), &mut t, g.hud.labels);
        assert!(t.lines.iter().any(|v| v == "Full health"));
    }

    /// The long tooltip of an item in the pack.
    fn item_tip(g: &Gate, i: Item) -> Vec<String> {
        tip(g, i, true)
    }
    fn tip(g: &Gate, i: Item, more: bool) -> Vec<String> {
        let mut t = Tooltip {
            source: [0; 4],
            title: String::new(),
            lines: vec![],
            badge: None,
            accent: SILVER,
            more: None,
            peek: None,
        };
        g.finish_tip(Action::Item(i), &mut t, more);
        t.lines
    }

    #[test]
    fn the_short_card_names_both_lines_of_a_pair_and_a_bargain() {
        let found = |item, wanted: fn(&inventory::Piece) -> bool| {
            (1..=50_000)
                .map(|k| inventory::Piece::roll(item, inventory::District::Prague, k))
                .find(|p| p.curse.is_none() && wanted(p))
                .unwrap()
        };
        let gear = [
            found(Item::Mail, |p| p.paired()),
            found(Item::Boots, |p| p.bargain().is_some()),
        ];
        for p in gear {
            let mut g = Gate::new(1, Campaign::default(), None);
            g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
            g.campaign.bag = inventory::Bag::empty();
            g.campaign.bag.add(p.item, 1);
            g.campaign.bag.pieces.0.push(p);
            let short = tip(&g, p.item, false);
            assert_eq!(short, [p.summary(), p.motto().unwrap()]);
            for r in p.inscriptions() {
                assert!(short[1].contains(r.gift.name()), "{short:?}");
                assert!(short[1].contains(r.cue.label()), "{short:?}");
            }
            let long = tip(&g, p.item, true);
            for line in p.lines() {
                assert!(long.contains(&line), "{line}: {long:?}");
            }
        }
    }

    // A wounded hero with a fever and room for blood, in the own turn of a
    // fight or while exploring in turns.
    fn hero(vampire: bool, fight: bool, i: Item) -> Gate {
        let mut c = Campaign::default();
        c.bag.add(i, 1);
        c.infected = true;
        c.journey.vitae = vampire.then(|| vitae::Vitae {
            pool: 1,
            ..vitae::Vitae::christof(true)
        });
        let mut g = Gate::new(1, c, None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.units[HERO].f.wounds = 3;
        g.phase = if fight { Phase::Player } else { Phase::Explore };
        g.rules.stepping = !fight;
        assert!(g.action_free());
        g
    }

    #[test]
    fn a_tooltip_names_an_action_only_when_using_the_item_spends_it() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut wrong = Vec::new();
        for (vampire, fight) in [(false, true), (true, true), (false, false), (true, false)] {
            for &i in Item::ALL {
                // Holy water and the stake are attacks, which need a target.
                let attack = fight && matches!(i, Item::Holy | Item::Stake);
                let mut g = hero(vampire, fight, i);
                let said = item_tip(&g, i).iter().any(|l| l == "1 action");
                g.act(&h, Action::Item(i));
                if said != (attack || g.units[HERO].acted) {
                    wrong.push((i.name(), said));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// Quick heal is blood healing for a vampire. The elixir and the action
    /// belong to mortals.
    #[test]
    fn quick_heal_names_the_price_that_is_paid() {
        let h = Handle(crate::live::Live::new(Default::default()));
        for (vampire, fight) in [(true, true), (true, false), (false, true)] {
            let mut g = hero(vampire, fight, Item::Minor);
            if let Some(v) = g.vitae_mut(HERO) {
                v.instructed = true;
            }
            let mut t = Tooltip {
                source: [0; 4],
                title: String::new(),
                lines: vec![],
                badge: None,
                accent: SILVER,
                more: None,
                peek: None,
            };
            assert!(g.can_plan(Plan::Salve));
            g.finish_tip(Action::Plan(Plan::Salve), &mut t, true);
            let told = [
                t.lines.join(" / "),
                g.hint(Action::Plan(Plan::Salve)).join(" / "),
                g.hint(Action::Heal).join(" / "),
            ];
            for told in &told {
                assert_eq!(told.contains("1 blood"), vampire, "{told}");
                assert_eq!(told.contains("bashing or lethal"), vampire, "{told}");
                assert_eq!(told.contains("elixir"), !vampire, "{told}");
                assert!(!vampire || !told.contains("ction"), "{told}");
            }
            let pool = |g: &Gate| g.campaign.vitae().map_or(0, |v| v.pool);
            let before = (pool(&g), g.hero().f.wounds);
            g.act(&h, Action::Heal);
            assert!(g.hero().f.wounds < before.1);
            assert_eq!(before.0 - pool(&g), u8::from(vampire));
            assert_eq!(g.hero().acted, !vampire);
        }
    }

    #[test]
    fn a_gem_can_be_looked_at_when_there_is_no_action_left() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Player;
        g.units[HERO].acted = true;
        g.campaign.infected = true;
        for (i, refused) in [
            (Item::Rain, false),
            (Item::ScrollWild, false),
            (Item::Nine, false),
            (Item::Remedy, true),
        ] {
            g.campaign.bag.add(i, 1);
            let tip = item_tip(&g, i);
            assert!(!tip.iter().any(|l| l == "Action unavailable"), "{tip:?}");
            let said = tip.iter().any(|l| l == "Wait for a free action.");
            assert_eq!(said, refused, "{}", i.name());
        }
        let h = Handle(crate::live::Live::new(Default::default()));
        g.act(&h, Action::Item(Item::Rain));
        assert_eq!(g.panel, Panel::Jewels, "the click opens the Armoury");
    }

    #[test]
    fn a_refused_item_says_why_in_its_tooltip() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        let mut v = vitae::Vitae::christof(true);
        v.pool = v.limits().0;
        g.campaign.journey.vitae = Some(v);
        g.campaign.bag.add(Item::Flask, 1);
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 2);
        g.phase = Phase::Player;
        for (i, why) in [
            (Item::Elixir, "Use blood healing instead."),
            (Item::Flask, "Blood pool full."),
        ] {
            let tip = item_tip(&g, i);
            assert!(tip.iter().any(|l| l == why), "{tip:?}");
            assert!(!tip.iter().any(|l| l == "Action unavailable"), "{tip:?}");
        }
    }

    #[test]
    fn a_plan_without_a_target_counts_setbacks_as_the_button_does() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        let dice = |g: &Gate, k: Attack| {
            [
                g.plan_odds(Plan::Single(k)),
                g.move_glance(k, None, true).remove(0),
            ]
            .map(|s| s.split(' ').next().unwrap().parse::<u8>().unwrap())
        };
        let kinds = [Attack::Strike, Attack::Shot, Attack::Punch];
        let before = kinds.map(|k| dice(&g, k));
        g.units[HERO].condition.stumble = true;
        for (k, n) in kinds.into_iter().zip(before) {
            assert_eq!(dice(&g, k), n.map(|n| n - 1), "{k:?}");
        }
    }
}
