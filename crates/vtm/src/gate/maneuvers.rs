//! A live view of the declarations the rules engine will accept.
use super::turns::Maneuver;
use super::{canvas::*, *};

/// One page of the storage window: five rows of seven.
const SHELVES: usize = 35;

pub(super) type Entry = (Plan, &'static str, &'static str, Item);
pub(super) fn catalog() -> &'static [Entry] {
    use std::sync::OnceLock;
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| (0..5).flat_map(choices).collect())
}
pub(super) fn entry(plan: Plan) -> Option<Entry> {
    if let Plan::Single(k @ Attack::Called(mode, location, gap)) = plan {
        return (Attack::called(mode, location, gap) == k).then_some((
            plan,
            k.label(),
            "Aim at this location on the selected enemy.",
            match mode {
                Delivery::Melee => Item::Sword,
                Delivery::Throw => Item::Dagger,
                Delivery::Bow => Item::Bow,
                Delivery::Bullet(s) => s.gun.item(),
            },
        ));
    }
    if let Plan::Series(series) = plan {
        return series.valid_template().then_some((
            plan,
            "Custom sequence",
            "Declare these moves against the current target.",
            Item::Sword,
        ));
    }
    if let Plan::Reload(_) = plan {
        return Some((
            plan,
            "Reload",
            "Spend one action. Keep the round in the chamber.",
            Item::Nine,
        ));
    }
    catalog().iter().find(|e| e.0 == plan).copied()
}
pub(super) fn choices(page: usize) -> Vec<Entry> {
    use Attack::*;
    use Item::{
        Amulet, Arrow, Bow, Dagger, Elixir, Gloves, Helm, Mail, Ring, Shield, Spear, Sword,
    };
    use Plan::*;
    let (p, d, b) = (Defense::Parry(0), Defense::Dodge(0), Defense::Block(0));
    match page {
        0 => vec![
            (
                Single(Strike),
                "Strike",
                "Move into reach and strike",
                Sword,
            ),
            (
                Single(Great),
                "Great blow",
                "+2 damage dice, no defense",
                Spear,
            ),
            (Single(Punch), "Punch", "Strength in bashing damage", Gloves),
            (
                Single(Limb),
                "Leg strike",
                "Hinder movement and dodges",
                Dagger,
            ),
            (
                Single(Head),
                "Head strike",
                "+2 difficulty, +1 damage",
                Helm,
            ),
            (
                Single(Precise),
                "Eye strike",
                "+3 difficulty, +2 damage",
                Ring,
            ),
            (Single(Kick), "Kick", "Strength + 1 bashing", Gloves),
            (Single(Sweep), "Sweep", "Trip the target on a hit", Spear),
            (Single(Tackle), "Tackle", "Both test balance at 7", Mail),
            (
                Single(Stake),
                "Stake",
                "Ahzra only. Three wounds paralyse her",
                Item::Stake,
            ),
            (
                Single(Bypass),
                "Bypass armour",
                "Ignore worn armour at +2",
                Dagger,
            ),
            (Single(Disarm), "Disarm", "Knock a weapon away", Sword),
        ],
        1 => vec![
            (Guard(p), "Full parry", "Counter a brawling attacker", Sword),
            (Guard(d), "Full dodge", "Dexterity + Athletics", Gloves),
            (
                Guard(b),
                "Full block",
                "Armour permits lethal blocks",
                Shield,
            ),
            (
                Pair(p, Strike),
                "Parry + strike",
                "Guard once, then strike",
                Sword,
            ),
            (
                Pair(d, Strike),
                "Dodge + strike",
                "Dodge once, then strike",
                Gloves,
            ),
            (
                Pair(b, Strike),
                "Block + strike",
                "Block once, then strike",
                Shield,
            ),
            (
                Pair(p, Riposte),
                "Parry + riposte",
                "Only on a successful parry",
                Dagger,
            ),
            (
                Pair(d, Riposte),
                "Dodge + riposte",
                "Only on a successful dodge",
                Dagger,
            ),
            (
                Pair(b, Riposte),
                "Block + riposte",
                "Only on a successful block",
                Dagger,
            ),
            (Pair(p, Shot), "Parry + shoot", "Guard once, then fire", Bow),
            (
                Pair(d, Shot),
                "Dodge + shoot",
                "Dodge once, then fire",
                Arrow,
            ),
            (Pair(b, Shot), "Block + shoot", "Block once, then fire", Bow),
        ],
        2 => vec![
            (Single(Shot), "Shortbow", "60 m, piercing 2", Bow),
            (
                Aim,
                "Take aim",
                "Gain dice for the next single shot",
                Amulet,
            ),
            (Single(Throw), "Throw weapon", "Dagger or spear", Dagger),
            (Hail(2), "Two arrows", "Archery 2, two arrows", Arrow),
            (Hail(3), "Three arrows", "Archery 3, three arrows", Arrow),
            (
                Single(Suppress),
                "Suppress",
                "Three arrows cover advance",
                Bow,
            ),
            (
                Single(Impale),
                "Impale",
                "Ahzra only. Stake her with an arrow",
                Item::Stake,
            ),
            (
                Single(Water),
                "Holy water",
                "Ahzra only. She cannot soak it",
                Item::Holy,
            ),
            (Prone, "Drop prone", "Light cover against missiles", Mail),
            (Rise(false), "Stand", "Get up as a whole action", Gloves),
            (
                Rise(true),
                "Stand + strike",
                "Rise at 5, then attack",
                Sword,
            ),
            (Swap, "Switch weapon set", "Toggle melee and shortbow", Bow),
        ],
        3 => vec![
            (Single(Clinch), "Clinch", "Grapple and deal bashing", Gloves),
            (Single(Hold), "Hold", "Restrain until they escape", Mail),
            (
                Single(Crush),
                "Crush",
                "Strength damage in a clinch",
                Gloves,
            ),
            (Escape, "Break free", "Resisted Strength + Brawl", Helm),
            (Release, "Release hold", "Let your captive go", Amulet),
            (Feint, "Diversion", "Distract for the next round", Ring),
            (
                Ready(false),
                "Draw weapon",
                "Ready your melee weapon",
                Sword,
            ),
            (
                Ready(true),
                "Draw + strike",
                "Draw at 5, then strike",
                Dagger,
            ),
            (Dual, "Off-hand dagger", "Parry at 5 with a dagger", Dagger),
            (Delay, "Delay", "Act last in the roster", Amulet),
            (Run, "Full run", "Trade your action for speed", Gloves),
        ],
        _ => vec![
            (Will, "Force a success", "1 Willpower, next action", Amulet),
            (Pain, "Ignore wounds", "1 Willpower, this round", Ring),
            (Salve, "Quick heal", "Use a suitable elixir", Elixir),
            (Antidote, "Cure fever", "Consume an antidote", Item::Remedy),
            (Torch, "Toggle torch", "Light or extinguish", Item::Torch),
            (Hide, "Hide", "Attempt an ambush", Helm),
            (Sheathe, "Sheathe / draw", "Toggle armed stance", Sword),
            (Swap, "Switch weapon set", "Toggle melee and shortbow", Bow),
            (Dual, "Off-hand dagger", "No second free attack", Dagger),
        ],
    }
}

impl Gate {
    /// Quick heal is blood healing for a vampire.
    pub(super) fn plan_blurb(&self, p: Plan) -> Option<&'static str> {
        if p == Plan::Single(Attack::Kick) && self.burdened(HERO, Item::GiantsBlood) {
            return Some(if self.relic(HERO, Item::GiantsBlood) {
                "Drives back, no damage"
            } else {
                "No damage in this fight"
            });
        }
        if p == Plan::Salve && self.campaign.vitae().is_some() {
            return Some("Heal one bashing or lethal level");
        }
        let free = || self.plan_target().is_some_and(|to| self.free_feint(to));
        if p == Plan::Feint && self.can_plan(p) && free() {
            return Some("Distract this round, for free");
        }
        entry(p).map(|e| e.2)
    }
    /// The same line in the tooltip of an attack. With Giant's Blood the words
    /// of the relic say what a Kick does.
    pub(super) fn attack_blurb(&self, k: Attack) -> Option<&'static str> {
        let told = k == Attack::Kick && self.burdened(HERO, Item::GiantsBlood);
        entry(Plan::Single(k)).map(|e| e.2).filter(|_| !told)
    }

    pub(super) fn plan_odds(&self, p: Plan) -> String {
        let i = self.plan_target();
        let target = i.map_or(RAT, |i| self.profile(i));
        let profile = |kind| {
            i.map_or_else(
                || Self::untargeted(self.profile(HERO), kind),
                |idx| self.attack_profile(kind, idx),
            )
        };
        match p {
            Plan::Series(series) => self.series_odds(series),
            Plan::Single(Attack::Crush) => "Automatic   /   Strength".into(),
            Plan::Single(k) => {
                let f = profile(k);
                format!(
                    "{} dice   /   difficulty {}   /   {:.0} m",
                    f.attack_pool(k),
                    k.difficulty(f, target),
                    self.attack_range(HERO, k, f.weapon)
                )
            }
            Plan::Guard(d) => {
                let f = self.defending(i.unwrap_or(0), HERO, d);
                let incoming = if self.phase == Phase::React {
                    self.maneuver()
                } else {
                    Attack::Strike
                };
                format!(
                    "{} dice at {}    /    {}",
                    f.defense_pool(d),
                    f.defense_difficulty(d, incoming),
                    if self.firm(d) {
                        "-1 die from the fourth"
                    } else {
                        "then -1 die"
                    }
                )
            }
            Plan::Pair(..) | Plan::Hail(_) | Plan::Ready(true) | Plan::Rise(true) => {
                match self.checked_series(p) {
                    Ok((_, steps)) => steps
                        .into_iter()
                        .map(|(dice, diff)| format!("{dice}d at {diff}"))
                        .collect::<Vec<_>>()
                        .join("   /   "),
                    Err(_) => "Hover for requirements".into(),
                }
            }
            Plan::Will | Plan::Pain => format!("{} / 6 Willpower", self.campaign.willpower),
            Plan::Hide if self.campaign.party.lead == Person::Samuel => {
                "Silence of Death / No roll".into()
            }
            Plan::Hide => "Dexterity + Stealth".into(),
            Plan::Feint => "Charisma + Subterfuge".into(),
            Plan::Release | Plan::Torch => "Free".into(),
            Plan::Salve if self.campaign.vitae().is_some() => "1 blood".into(),
            _ if self.free_swap(p) => "Free".into(),
            _ if self.phase == Phase::Explore => "Exploration".into(),
            _ => "One action".into(),
        }
    }

    pub(super) fn maneuvers(&self, c: &mut Canvas, page: usize) {
        let dock = [95, 420, 1090, 292];
        c.zone(dock, Action::Block);
        c.panel(dock);
        c.txt(111, 449, "Moves", SILVER, TITLE);
        let info = if self.phase == Phase::React {
            self.response_title()
        } else if let Some(i) = self.plan_target() {
            format!(
                "{}   {}    /    {:.1} m",
                self.units[i].score,
                self.units[i].name(),
                self.range(i) / METRE
            )
        } else {
            self.campaign.title().to_string()
        };
        c.txt(
            201,
            448,
            &c.fit(&info, BODY, 451),
            if self.phase == Phase::React {
                RED
            } else {
                IVORY
            },
            BODY,
        );
        if page == 1 {
            let r = [669, 429, 228, 29];
            c.button(
                r,
                self.keys.reaction().label(),
                Action::ReactionMode,
                self.keys.reaction().defense().is_some(),
            );
            c.tooltip(
                r,
                "Automatic defense",
                vec![
                    "Cycle Ask, Parry, Dodge or Block for future attacks.".into(),
                    "Automatic defense spends your turn. If unavailable, you choose.".into(),
                ],
            );
        } else {
            c.right(
                884,
                447,
                &format!("Willpower   {} / 6", self.campaign.willpower),
                SILVER,
                BODY,
            );
            c.tooltip(
                [736, 427, 154, 32],
                "Willpower",
                vec![self.campaign.recovery_hint()],
            );
        }
        self.plan_button(c, [905, 429, 186, 29]);
        c.button([1099, 429, 70, 29], "Esc", Action::Close, false);
        for (i, s) in ["Melee", "Defense", "Ranged", "Tactics", "Resources"]
            .into_iter()
            .enumerate()
        {
            c.button(
                [111 + 212 * i as i32, 465, 209, 29],
                s,
                Action::Open(Panel::Maneuvers(i)),
                i == page,
            );
        }
        let mut footer = None;
        for (n, (p, name, blurb, item)) in choices(page).into_iter().enumerate() {
            let blurb = self.plan_blurb(p).unwrap_or(blurb);
            let (x, y) = (111 + 354 * (n as i32 % 3), 500 + 42 * (n as i32 / 3));
            let r = [x, y, 350, 39];
            let hot = c.zone(r, Action::Plan(p));
            let ok = self.can_plan(p);
            let assigning = self.hud.assigning == Some(p);
            c.rect(
                r,
                if hot || assigning {
                    0xff481622
                } else if ok {
                    0xff201e26
                } else {
                    0xff141418
                },
            );
            c.border(
                r,
                if assigning {
                    RED
                } else if hot {
                    IVORY
                } else if ok {
                    RIM
                } else {
                    EDGE
                },
            );
            c.icon(
                bar::plan_icon(p, item),
                [x + 5, y + 3, 33, 33],
                if ok { 1.22 } else { 0.56 },
            );
            let pin = [x + 317, y + 3, 31, 32];
            let over = bar::can_pin(p) && inside(pin, c.cursor);
            if bar::can_pin(p) {
                let pinned = self.settings.favourites().contains(&bar::Tile::Skill(p));
                c.zone(pin, Action::Favorite(p));
                let (cx, cy) = (x + 332, y + 19);
                c.diamond(
                    cx,
                    cy,
                    10,
                    if over {
                        IVORY
                    } else if pinned {
                        RED
                    } else {
                        RIM
                    },
                );
                c.diamond(cx, cy, 8, INK);
                if pinned {
                    c.diamond(cx, cy, 5, RUBY);
                } else {
                    c.line((cx - 3, cy), (cx + 3, cy), SILVER);
                    c.line((cx, cy - 3), (cx, cy + 3), SILVER);
                }
                c.tooltip(
                    pin,
                    if pinned {
                        "Unpin from the middle bar"
                    } else {
                        "Pin to the middle bar"
                    },
                    vec!["Change the bar without taking an action.".into()],
                );
            }
            c.txt(
                x + 45,
                y + 17,
                &c.fit(name, BODY, 200),
                if ok || hot { IVORY } else { DIM },
                BODY,
            );
            if self.hud.labels
                && let Some(b) = self.shortcut(p)
            {
                c.right(
                    x + 311,
                    y + 17,
                    &c.fit(&self.keys.name(b), SMALL, 63),
                    SILVER,
                    SMALL,
                );
            }
            let details = if ok {
                self.plan_odds(p)
            } else {
                blurb.to_string()
            };
            c.txt(
                x + 45,
                y + 32,
                &c.fit(&details, SMALL, 267),
                if ok { SILVER } else { DIM },
                SMALL,
            );
            if hot && !over {
                let reason = if ok { blurb } else { self.plan_reason(p) };
                footer = Some(reason);
                let mut lines = self.hint(Action::Plan(p));
                if !lines.iter().any(|v| v == reason) {
                    lines.insert(0, reason.into());
                }
                c.tooltip(r, name, lines);
            }
        }
        let guide = if let Some((_, name, _, _)) = self.hud.assigning.and_then(entry) {
            format!("{name}    /    Pick a slot")
        } else if !self.hud.bar_message.is_empty() {
            self.hud.bar_message.clone()
        } else if let Some(text) = footer {
            text.into()
        } else {
            "Diamond to pin   /   Shift-click for shortcuts".into()
        };
        c.txt(111, 692, &c.fit(&guide, BODY, 532), SILVER, BODY);
        if self.hud.assigning.is_none()
            && !self.hud.labels
            && !(0..12).any(|n| self.keys.override_plan(Bind::numbered(n)).is_some())
        {
            return;
        }
        for n in 0..12 {
            let b = Bind::numbered(n);
            let r = [655 + n as i32 * 43, 671, 40, 30];
            let custom = self.keys.override_plan(b).is_some();
            let key = self.keys.name(b);
            let ink = if c.width(BODY, &key) > 34 {
                SMALL
            } else {
                BODY
            };
            let hot = c.zone(r, Action::SetSlot(n));
            c.rect(
                r,
                if custom || hot {
                    0xff491b2a
                } else {
                    0xff1e1b25
                },
            );
            c.border(r, if hot || custom { IVORY } else { RIM });
            c.center(r[0] + 20, 691, &c.fit(&key, ink, 36), IVORY, ink);
            if custom {
                c.diamond(r[0] + 34, 673, 4, RED);
            }
            c.tooltip(
                r,
                self.keys.description(b),
                vec!["Right-click to restore this slot.".into()],
            );
        }
    }

    /// One side of the storage window: a stack of each thing with the number
    /// that can move, but every piece of gear on its own with its mark.
    fn storage_side(&self, deposit: bool) -> Vec<(Item, u16, Option<u64>)> {
        let b = &self.campaign.bag;
        let mut side = vec![];
        for &i in Item::ALL {
            let n = if deposit {
                b.spare(i)
            } else {
                self.campaign.stash[i as usize]
            };
            if n == 0 {
                continue;
            }
            if i.slot().is_none() {
                side.push((i, n, None));
                continue;
            }
            let marks = if deposit {
                // The piece in use leads the list and stays with its owner.
                let mut marks = b.cells(i);
                marks.drain(..usize::from(b.in_use(i)));
                marks
            } else {
                let stored = self.campaign.stored.0.iter().filter(|p| p.item == i);
                let mut marks: Vec<u64> = stored.map(|p| p.mark).collect();
                marks.resize(usize::from(n).max(marks.len()), 0);
                marks
            };
            side.extend(marks.into_iter().map(|m| (i, 1, Some(m))));
        }
        side
    }
    /// Page and number of pages. Both sides turn together, and the shorter one
    /// stays on its own last page.
    fn storage_page(&self, deposit: bool) -> (usize, usize) {
        let pages = self.storage_side(deposit).len().div_ceil(SHELVES).max(1);
        ((self.hud.scroll.max(0) as usize).min(pages - 1), pages)
    }
    /// The pages of the longer side.
    fn storage_pages(&self) -> (usize, usize) {
        self.storage_page(true).max(self.storage_page(false))
    }
    pub(super) fn turn_storage(&mut self, by: i32) {
        let (page, pages) = self.storage_pages();
        self.hud.scroll = (page as i32).saturating_add(by).clamp(0, pages as i32 - 1);
    }
    /// What one side shows: the item, the number, a piece's mark and its place.
    fn storage_rows(&self, deposit: bool) -> Vec<(Item, u16, Option<u64>, Box2)> {
        let left = if deposit { 123 } else { 659 };
        self.storage_side(deposit)
            .into_iter()
            .skip(self.storage_page(deposit).0 * SHELVES)
            .take(SHELVES)
            .zip(0..)
            .map(|((i, n, m), k)| (i, n, m, [left + k % 7 * 71, 204 + k / 7 * 73, 65, 68]))
            .collect()
    }

    pub(super) fn storage_panel(&self, c: &mut Canvas) {
        c.panel([92, 48, 1096, 620]);
        c.txt(125, 96, "Equipment storage", SILVER, DISPLAY);
        c.txt(
            125,
            126,
            "Click to transfer   /   Shift-click to split",
            DIM,
            BODY,
        );
        c.button([1120, 66, 40, 39], "x", Action::Close, false);
        c.button(
            [871, 69, 219, 36],
            "Return to inventory",
            Action::Open(Panel::Inventory),
            false,
        );
        for col in 0..2 {
            let left = 123 + col * 536;
            let deposit = col == 0;
            let b = &self.campaign.bag;
            let subtitle = if deposit {
                format!(
                    "Carried     /     {:.1} of {} kg",
                    b.weight(),
                    self.campaign.capacity() / 10
                )
            } else {
                "Stored gear".into()
            };
            c.txt(left, 174, &subtitle, IVORY, TITLE);
            c.line((left, 188), (left + 493, 188), EDGE);
            let (page, pages) = self.storage_page(deposit);
            if pages > 1 {
                let count = format!("{} / {pages}", page + 1);
                c.right(left + 493, 174, &count, SILVER, BODY);
            }
            let rows = self.storage_rows(deposit);
            if rows.is_empty() {
                let none = if deposit {
                    "Nothing to store"
                } else {
                    "No stored items"
                };
                c.center(left + 240, 352, none, DIM, TITLE);
            }
            for (i, n, mark, r) in rows {
                let [x, y, ..] = r;
                let cmd = match (deposit, mark) {
                    (true, Some(m)) => Action::StashCopy(i, m),
                    (false, Some(m)) => Action::RetrieveCopy(i, m),
                    (true, None) => Action::Stash(i, n),
                    (false, None) => Action::Retrieve(i, n),
                };
                let hot = c.zone(r, cmd);
                c.rect(r, if hot { 0xff423425 } else { 0xff201e24 });
                c.border(r, if hot { IVORY } else { i.tint() });
                c.icon(i.icon(), [x + 8, y + 5, 49, 51], 1.2);
                let piece = mark.and_then(|m| {
                    if deposit {
                        b.by_mark(m)
                    } else {
                        let stored = &self.campaign.stored.0;
                        stored.iter().copied().find(|p| p.mark == m)
                    }
                });
                if let Some(p) = piece {
                    if !hot {
                        c.border(r, p.quality.colour());
                    }
                    p.stamp(c, r);
                }
                if mark.is_none() {
                    c.right(x + 60, y + 62, &n.to_string(), SILVER, BODY);
                }
                c.tooltip(
                    r,
                    i.name(),
                    vec![
                        format!("{:.1} kg", f32::from(n) * i.weight() as f32 / 10.),
                        i.description(self.campaign.double_health).into(),
                    ],
                );
            }
        }
        let (page, pages) = self.storage_pages();
        if page > 0 {
            c.button([604, 570, 33, 30], "<", Action::Scroll(-1), false);
        }
        if page + 1 < pages {
            c.button([643, 570, 33, 30], ">", Action::Scroll(1), false);
        }
        c.txt(
            125,
            626,
            &c.fit(
                if self.phase == Phase::Explore {
                    &self.note
                } else {
                    "The storage opens between fights."
                },
                BODY,
                1028,
            ),
            SILVER,
            BODY,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camp() -> (Gate, Handle) {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Explore;
        g.campaign.bag = inventory::Bag::empty();
        g.campaign.stash.fill(0);
        g.panel = Panel::Camp;
        let h = Handle(crate::live::Live::new(Default::default()));
        (g, h)
    }

    /// Turn the pages with `next` until nothing changes and collect what was shown.
    fn browse(g: &mut Gate, deposit: bool, mut next: impl FnMut(&mut Gate)) -> Vec<Item> {
        let mut seen = vec![];
        for _ in Item::ALL {
            for (i, _, _, [_, y, _, h]) in g.storage_rows(deposit) {
                assert!(y + h < 600, "{} lies below the grid", i.name());
                if !seen.contains(&i) {
                    seen.push(i);
                }
            }
            let page = g.hud.scroll;
            next(g);
            if g.hud.scroll == page {
                break;
            }
        }
        seen
    }

    #[test]
    fn every_item_can_be_reached_on_both_sides_of_the_storage_window() {
        let (mut g, h) = camp();
        for &i in Item::ALL {
            g.campaign.bag.add(i, 1);
            g.campaign.stash[i as usize] = 1;
        }
        for deposit in [true, false] {
            g.hud.scroll = 0;
            let seen = browse(&mut g, deposit, |g| g.act(&h, Action::Scroll(1)));
            assert_eq!(seen, Item::ALL);
        }
    }

    #[test]
    fn the_mouse_wheel_turns_the_storage_pages() {
        let (mut g, h) = camp();
        for &i in Item::ALL {
            g.campaign.stash[i as usize] = 1;
        }
        let down = MouseEventKind::Wheel(-1);
        let seen = browse(&mut g, false, |g| g.pointer(&h, (700, 300), down));
        assert_eq!(seen, Item::ALL);
        for _ in Item::ALL {
            g.pointer(&h, (700, 300), MouseEventKind::Wheel(1));
        }
        assert_eq!(g.hud.scroll, 0);
    }

    #[test]
    fn the_storage_window_goes_back_when_its_last_page_empties() {
        let (mut g, h) = camp();
        for &i in &Item::ALL[..71] {
            g.campaign.stash[i as usize] = 1;
        }
        g.act(&h, Action::Scroll(1));
        g.act(&h, Action::Scroll(1));
        let shown = g.storage_rows(false);
        assert_eq!(shown.len(), 1);
        let (last, _, mark, _) = shown[0];
        let cmd = mark.map_or(Action::Retrieve(last, 1), |m| Action::RetrieveCopy(last, m));
        g.act(&h, cmd);
        assert_eq!(g.campaign.bag.count(shown[0].0), 1);
        assert_eq!((g.hud.scroll, g.storage_rows(false).len()), (1, 35));
        g.act(&h, Action::Scroll(-1));
        assert_eq!(g.storage_rows(false)[0].0, Item::ALL[0]);
    }

    #[test]
    fn the_shorter_side_of_the_storage_window_stays_usable_on_every_page() {
        let (mut g, h) = camp();
        g.campaign.bag.add(Item::Elixir, 3);
        for &i in Item::ALL {
            g.campaign.stash[i as usize] = 1;
        }
        for _ in 1..Item::ALL.len().div_ceil(SHELVES) {
            g.act(&h, Action::Scroll(1));
        }
        assert_eq!(
            g.storage_rows(false).last().unwrap().0,
            *Item::ALL.last().unwrap()
        );
        assert_eq!(g.storage_rows(true)[0].0, Item::Elixir);
    }

    #[test]
    fn gear_goes_to_storage_and_back_piece_by_piece() {
        let (mut g, h) = camp();
        g.campaign.bag.add(Item::Sword, 2);
        let rolled = inventory::Piece::example(Item::Sword, 41, Item::Rain);
        g.campaign.bag.pieces.0.push(rolled);
        let marks = |g: &Gate, deposit| {
            let rows = g.storage_rows(deposit);
            rows.iter().map(|r| r.2).collect::<Vec<_>>()
        };
        assert_eq!(marks(&g, true), [Some(41), Some(0)]);
        g.act(&h, Action::StashCopy(Item::Sword, 41));
        assert_eq!(marks(&g, true), [Some(0)]);
        assert_eq!(marks(&g, false), [Some(41)]);
        g.act(&h, Action::RetrieveCopy(Item::Sword, 41));
        assert_eq!(marks(&g, true), [Some(41), Some(0)]);
        assert!(marks(&g, false).is_empty());
    }

    #[test]
    fn a_refused_transfer_names_the_real_reason() {
        type Change = fn(&mut Gate);
        let cases: [(Change, &str); 3] = [
            (|g| g.phase = Phase::Player, "between fights"),
            (|g| g.timer = 300, "finish your move or action"),
            (
                |g| {
                    g.rules.stepping = true;
                    g.units[HERO].acted = true;
                },
                "end the turn",
            ),
        ];
        for (change, reason) in cases {
            let (mut g, h) = camp();
            g.campaign.stash[Item::Holy as usize] = 1;
            change(&mut g);
            g.act(&h, Action::Retrieve(Item::Holy, 1));
            assert_eq!(g.campaign.stash[Item::Holy as usize], 1);
            assert!(g.note.contains(reason), "{reason}: {}", g.note);
        }
    }
}
