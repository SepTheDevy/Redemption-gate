use super::*;
use Edit as E;
mod compare;
mod triggers;
const WINE: u32 = 0xff371d2a;
const SUB: u32 = 0xff15131c;
const ACTIVE: u32 = 0xff40303b;
const MUTED: u32 = 0xff302935;
const GOLD: u32 = 0xffebc891;
fn paint_slot(c: &mut Canvas, r: Box2, cmd: Edit, chosen: bool, colour: u32) -> bool {
    let [x, y, _, h] = r;
    let hot = c.zone(r, Action::Bench(cmd));
    c.rect(
        r,
        if hot {
            ACTIVE
        } else if chosen {
            WINE
        } else {
            SUB
        },
    );
    c.border(
        r,
        if hot {
            IVORY
        } else if chosen {
            colour
        } else {
            MUTED
        },
    );
    c.rect([x + 1, y + 1, 3, h - 2], colour);
    hot
}
fn action(c: &mut Canvas, r: Box2, name: &str, e: E, ready: bool, highlight: bool) {
    if ready {
        c.button(r, name, Action::Bench(e), highlight);
    } else {
        let [x, y, w, h] = r;
        c.rect(r, 0xff141219);
        c.border(r, EDGE);
        c.center(
            x + w / 2,
            y + h / 2 + 6,
            &c.fit(name, BODY, w - 8),
            RIM,
            BODY,
        );
    }
}
pub(super) fn pip(c: &mut Canvas, x: i32, y: i32, r: i32, colour: u32, on: bool) {
    c.diamond(x, y, r + 1, INK);
    c.diamond(x, y, r, colour);
    if on {
        c.diamond(x - 1, y - 1, (r - 3).max(1), IVORY);
    } else {
        c.diamond(x, y, r - 2, INK);
    }
}
/// At most `max` lines of a text. A longer one shows all of itself on hover.
pub(in crate::gate) fn words(
    c: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    s: &str,
    colour: u32,
    max: usize,
) {
    let lines = c.wrap(s, BODY, width);
    for (n, line) in lines.iter().take(max).enumerate() {
        c.txt(x, y + n as i32 * 20, line, colour, BODY);
    }
    if lines.len() > max {
        c.tooltip([x, y - 16, width, max as i32 * 20], "Details", lines);
    }
}
/// One line in the larger font if it fits, otherwise in the smaller one.
fn line(c: &mut Canvas, x: i32, y: i32, s: &str, w: i32, colour: u32) {
    let font = if c.width(BODY, s) <= w { BODY } else { SMALL };
    c.txt(x, y, &c.fit(s, font, w), colour, font);
}
/// The links of a piece, each with its place between the sockets and the
/// buttons. A cursed link comes first. There is room for two lines, so two
/// pairs below a cursed link share one.
pub(super) fn link_rows(p: Piece) -> Vec<(Box2, String, u32)> {
    let bond = p.bond().map(|r| {
        let (gift, cue) = (r.gift.name(), r.cue.label());
        (format!("Cursed link   /   {gift}   /   {cue}"), RED)
    });
    let pairs = Family::ALL.into_iter().filter(|&f| p.linked(f)).map(|f| {
        let text = format!("{} pair    +1 {}", f.name(), f.link().label());
        (text, f.colour())
    });
    let rows = bond.into_iter().chain(pairs).collect::<Vec<_>>();
    let shared = rows.len() > 2;
    let place = |k: usize| match k {
        0 => [418, 522, 430, 23],
        _ if shared => [201 + 217 * k as i32, 541, 213, 23],
        _ => [418, 541, 430, 23],
    };
    rows.into_iter()
        .enumerate()
        .map(|(k, (text, colour))| (place(k), text, colour))
        .collect()
}
/// What one stat of a piece does, for its tooltip.
pub(super) fn stat_tip(rank: u8, timeline: &str, boosted: bool) -> Vec<String> {
    let mut lines = vec![
        format!("With this piece    {timeline}"),
        format!("Active {} in every five.", plural(rank.into(), "round")),
        "Five points across equipped pieces guarantee one bonus.".into(),
        "Stats and gems add at most 2 dice to a roll. Damage and soak gain at most 1.".into(),
    ];
    if boosted {
        lines.push("The curse adds one whole bonus to this stat, active every round.".into());
    }
    lines
}
fn roman(t: u8) -> &'static str {
    ["", "I", "II", "III", "IV", "V"][t.min(5) as usize]
}
fn badge(c: &mut Canvas, i: Item, r: Box2) {
    let [x, y, w, h] = r;
    if let Some(cut) = i.cut() {
        let col = cut.family.colour();
        let size = h - 9;
        let cx = x + w / 2;
        c.emblem(i.icon(), [cx - size / 2 - 2, y - 2, size, size], 1.22, col);
        c.rect([x - 3, y + h - 12, w + 6, 15], 0xee0b0910);
        c.center(cx, y + h, &c.fit(cut.tag, SMALL, w + 6), col, SMALL);
        let text = roman(cut.tier);
        let width = c.width(SMALL, text) + 7;
        c.rect([x + w - width + 3, y + h - 26, width, 14], INK);
        c.right(x + w, y + h - 15, text, col, SMALL);
        if cut.cursed() {
            pip(c, x + 2, y + 5, 5, RED, true);
        }
    } else {
        c.emblem(i.icon(), r, 1.22, i.tint());
    }
}
fn page(c: &mut Canvas, centre: i32, y: i32, right: bool, current: usize, total: usize) {
    if total <= 1 {
        return;
    }
    let d = if right { 49 } else { 69 };
    action(
        c,
        [centre - d - 16, y, 32, 28],
        "<",
        E::Page(right, -1),
        current > 0,
        false,
    );
    action(
        c,
        [centre + d - 16, y, 32, 28],
        ">",
        E::Page(right, 1),
        current + 1 < total,
        false,
    );
    c.center(
        centre,
        y + 20,
        &format!("{} / {total}", current + 1),
        SILVER,
        BODY,
    );
}
fn header(c: &mut Canvas, x: i32, y: i32, w: i32, s: &str) {
    c.txt(x, y, &c.fit(s, TITLE, w), GOLD, TITLE);
    c.line((x, y + 10), (x + w, y + 10), EDGE);
}
/// Where a carried copy is: worn, in the off hand or in the pack.
fn place(p: Piece, bag: &inventory::Bag) -> &'static str {
    if p.worn {
        "Worn"
    } else if p.in_use(bag) {
        "Off hand"
    } else {
        p.item.slot().unwrap().name()
    }
}
fn scroll_count(b: &inventory::Bag) -> u32 {
    Item::SCROLLS
        .into_iter()
        .map(|i| u32::from(b.count(i)))
        .sum()
}
impl Gate {
    pub(in crate::gate) fn armoury_panel(&self, c: &mut Canvas) {
        let b = &self.hud.bench;
        let bag = &self.campaign.bag;
        let lock = self.bench_lock();
        let open = lock.is_none();
        c.button(
            [102, 116, 139, 36],
            "Equipment",
            Action::Bench(E::Tab(false)),
            !b.scrolls,
        );
        c.button(
            [246, 116, 148, 36],
            &format!("Scrolls   {}", scroll_count(bag)),
            Action::Bench(E::Tab(true)),
            b.scrolls,
        );
        if b.scrolls {
            c.center(636, 141, self.campaign.party.lead.name(), IVORY, TITLE);
            for x in [516, 756] {
                c.diamond(x, 134, 4, RUBY);
                c.diamond(x, 134, 2, GOLD);
            }
        } else {
            c.center(463, 141, self.campaign.party.lead.name(), IVORY, TITLE);
            let search = [524, 117, 239, 34];
            c.rect(search, INK);
            c.zone(search, Action::Search);
            c.border(search, if self.hud.searching { SILVER } else { EDGE });
            let prompt = if self.hud.searching {
                format!("{}|", b.query)
            } else if b.query.is_empty() {
                "Search gear or stat".into()
            } else {
                b.query.clone()
            };
            c.txt(
                534,
                140,
                &c.fit(&prompt, BODY, 196),
                if b.query.is_empty() { DIM } else { IVORY },
                BODY,
            );
            if !self.hud.searching {
                c.tooltip(
                    search,
                    "Search equipment",
                    vec![
                        "Name, location, slot, stat or gem.".into(),
                        "Try rare parry, cursed, open or linked.".into(),
                    ],
                );
            }
            if !b.query.is_empty() {
                c.button([733, 120, 28, 28], "x", Action::Bench(E::Clear), false);
            }
            c.button(
                [770, 117, 112, 34],
                b.sort_label(),
                Action::Bench(E::Sort),
                false,
            );
        }
        let status = if let Some((why, _)) = lock {
            format!("Inspect only  /  {why}")
        } else if b.scrolls {
            self.campaign.vitae().map_or_else(
                || "Mortal".into(),
                |v| format!("{} blood   /   {} XP", v.pool, self.campaign.available_xp()),
            )
        } else {
            format!(
                "{:.1} / {} kg   /   {} in storage",
                bag.weight(),
                self.campaign.capacity() / 10,
                self.campaign.stored.0.len()
            )
        };
        c.right(1175, 141, &status, if open { SILVER } else { RED }, BODY);
        c.line((100, 160), (1178, 160), EDGE);
        c.line((405, 171), (405, 602), EDGE);
        c.line((863, 171), (863, 602), EDGE);
        if b.scrolls {
            self.scroll_panel(c, open);
        } else {
            let items = self.campaign.by_shelf(b);
            let chosen = items.iter().find(|p| b.mark == Some(p.mark)).copied();
            self.shelf(c, &items);
            if let Some(p) = chosen {
                self.middle(c, p, open);
            } else if !b.query.is_empty() {
                c.center(632, 365, "No matching gear", IVORY, TITLE);
                c.button(
                    [535, 395, 195, 36],
                    "Clear search",
                    Action::Bench(E::Clear),
                    false,
                );
            } else {
                c.emblem(Item::Mail.icon(), [577, 255, 110, 110], 1.2, RIM);
                c.center(632, 400, "No rolled gear here", IVORY, TITLE);
                for (n, line) in [
                    "Check chests, merchants and fallen enemies.",
                    "Earlier equipment keeps its original properties.",
                ]
                .into_iter()
                .enumerate()
                {
                    c.center(632, 431 + n as i32 * 22, line, DIM, BODY);
                }
            }
            self.stone_case(c, chosen, open);
        }
        c.line((103, 612), (1174, 612), EDGE);
        let show_compare = !b.scrolls && b.mark.is_some() && !b.giving && b.recutting.is_none();
        if show_compare {
            c.button(
                [678, 620, 139, 36],
                if b.triggers { "Properties" } else { "Triggers" },
                Action::Bench(E::Triggers),
                b.triggers,
            );
            c.button(
                [825, 620, 148, 36],
                if b.compare { "Properties" } else { "Compare" },
                Action::Bench(E::Compare),
                b.compare,
            );
        }
        let hint = if b.triggers && show_compare {
            "One trigger per round, plus gem groups. Each once per fight."
        } else if b.compare && show_compare {
            "Green gains, red losses. Hover a row for the current numbers."
        } else if let Some((_, when)) = lock {
            when
        } else if !b.message.is_empty() {
            &b.message
        } else if b.scrolls {
            "One new Discipline per character each chapter. Future dots cost XP."
        } else {
            "Mix two colours with a cursed gem to unlock a link."
        };
        c.txt(
            106,
            644,
            &c.fit(hint, BODY, if show_compare { 559 } else { 843 }),
            if b.message.is_empty() { DIM } else { MINT },
            BODY,
        );
        c.button(
            [985, 620, 190, 36],
            "Back to pack",
            Action::Open(Panel::Inventory),
            false,
        );
    }
    fn shelf(&self, c: &mut Canvas, items: &[Piece]) {
        let b = &self.hud.bench;
        for (j, (s, title)) in [
            (Shelf::Pack, "Pack"),
            (Shelf::Worn, "Worn"),
            (Shelf::Store, "Stored"),
        ]
        .into_iter()
        .enumerate()
        {
            c.button(
                [102 + j as i32 * 99, 171, 94, 32],
                title,
                Action::Bench(E::Shelf(s)),
                s == b.shelf,
            );
        }
        for (k, &p) in items.iter().skip(ROWS * b.left).take(ROWS).enumerate() {
            let y = 211 + k as i32 * 45;
            let col = p.quality.colour();
            let rect = [102, y, 292, 42];
            let hot = paint_slot(c, rect, E::Select(p.mark), Some(p.mark) == b.mark, col);
            c.emblem(p.item.icon(), [109, y + 3, 36, 36], 1.12, col);
            c.txt(
                151,
                y + 19,
                &c.fit(p.item.name(), BODY, 205),
                if hot { IVORY } else { col },
                BODY,
            );
            if let Some(r) = p.heading() {
                pip(c, 363, y + 14, 6, r.colour, r.rare);
            }
            if p.curse.is_some() {
                pip(c, 379, y + 14, 6, RED, true);
            }
            let bag = &self.campaign.bag;
            c.txt(
                151,
                y + 35,
                &format!("{}  /  {}", place(p, bag), p.quality.name()),
                if p.in_use(bag) { MINT } else { DIM },
                SMALL,
            );
            for j in 0..p.slots as usize {
                let stone = p.stones[j];
                pip(
                    c,
                    379 - 13 * j as i32,
                    y + 30,
                    5,
                    stone.map_or(RIM, Item::tint),
                    stone.is_some(),
                );
            }
            if hot && self.hud.labels {
                c.tooltip(rect, p.item.name(), p.lines());
            }
        }
        let pages = items.len().div_ceil(ROWS);
        if pages <= 1 {
            c.center(246, 595, &plural(items.len(), "piece"), DIM, BODY);
        } else {
            page(c, 247, 574, false, b.left, pages);
        }
    }
    fn middle(&self, c: &mut Canvas, p: Piece, open: bool) {
        let b = &self.hud.bench;
        let stored = b.shelf == Shelf::Store;
        let bag = &self.campaign.bag;
        let base = p.item;
        let quality = p.quality.colour();
        let active = p.active(bag, self.hero().wild().in_form());
        let worn = p.in_use(bag);
        c.rect([417, 172, 433, 87], SUB);
        c.border([417, 172, 433, 87], MUTED);
        c.emblem(base.icon(), [424, 178, 71, 73], 1.38, quality);
        c.txt(505, 198, &c.fit(base.name(), TITLE, 332), quality, TITLE);
        c.txt(
            505,
            223,
            &format!(
                "{}   /   {}   /   {:.1} kg",
                p.grade(),
                p.district.label(),
                base.weight() as f32 / 10.
            ),
            SILVER,
            BODY,
        );
        let state = if stored {
            "In storage"
        } else if active {
            "Active"
        } else if worn {
            "Worn, inactive"
        } else {
            "In pack"
        };
        c.txt(505, 245, state, if active { MINT } else { DIM }, BODY);
        let link = || p.bond().map(triggers::Heading::rule);
        if let Some(r) = p.heading().or_else(link) {
            // A pair has a long name. It starts right behind the state.
            let x = 505 + c.width(BODY, state) + 16;
            let end = if base.class() > 0 { 739 } else { 836 };
            line(c, x, 245, &r.name, end - x, r.colour);
            c.tooltip([x, 226, 837 - x, 27], r.name, r.detail);
        }
        if base.class() > 0 {
            c.right(
                840,
                245,
                &format!("Class {}", roman(base.class())),
                AMBER,
                BODY,
            );
        }
        if b.triggers {
            self.trigger_list(c, p);
            self.gear_actions(c, p, open);
            return;
        }
        if b.compare {
            self.preview_gear(c, p);
            self.gear_actions(c, p, open);
            return;
        }
        // The entire rule is on hover. Give the narrow strip a complete
        // summary as well, even with the wider installed typefaces.
        let note = match base {
            Item::Sword => "Strength +2 lethal (+3 in two hands). Harder to hit in melee.",
            Item::Dagger => "Strength +1 lethal. Piercing 2 in melee. Parry at 5.",
            Item::Spear => "Strength +2 lethal (+3 in two hands). Piercing 2. Can delay.",
            Item::Shield => "+1 difficulty to hit you except with guns. No sword bonus.",
            Item::Gauntlets => "Block shots and throws. −2 dice on weapon attacks.",
            _ => base.note(),
        };
        line(c, 421, 282, note, 423, DIM);
        c.tooltip([418, 262, 431, 26], base.name(), vec![base.note().into()]);
        let next = self.phase == Phase::Explore;
        let round = self.campaign.rounds.wrapping_add(u32::from(next));
        // Compare the entire kit. Partial ranks from several pieces can
        // combine, and a curse still costs its full price at the cap.
        let transformed = self.hero().wild().in_form();
        let actual = bag.kit(round, transformed);
        let mut swap = bag.clone();
        if stored {
            swap.add(base, 1);
            swap.pieces.0.push(p);
        }
        swap.wear_piece(p.mark);
        let changed = swap.kit(round, transformed);
        let (before, after) = if worn {
            (changed, actual)
        } else {
            (actual, changed)
        };
        if let Some(card) = base.card() {
            // One rule and its price in place of the bonuses.
            let n = c.wrap(card.rule, BODY, 423).len().min(5) as i32;
            words(c, 421, 307, 423, card.rule, IVORY, 5);
            words(c, 421, 315 + 20 * n, 423, card.price, AMBER, 2);
        } else {
            c.txt(421, 307, "Property", GOLD, CAPS);
            c.center(687, 307, "Strength", GOLD, CAPS);
            c.right(
                843,
                307,
                if next { "Next round" } else { "This round" },
                GOLD,
                CAPS,
            );
            c.tooltip(
                [735, 288, 113, 26],
                "Equipment total",
                vec![
                    "Current set to selected set. Includes other pieces, gems and curses.".into(),
                    "A conditional bonus only applies on its listed roll.".into(),
                ],
            );
            c.line((420, 314), (844, 314), EDGE);
        }
        for (n, l) in p.stats.into_iter().flatten().enumerate() {
            let y = 334 + n as i32 * 22;
            let boosted = n == 0 && p.curse.is_some();
            let stat = l.stat;
            let cap = match stat {
                vtm_game::rpg::dark_ages::Edge::Light
                | vtm_game::rpg::dark_ages::Edge::Heavy
                | vtm_game::rpg::dark_ages::Edge::Shear => 1,
                _ => 2,
            };
            let value = |k: Kit| k.value(stat).clamp(-cap, cap);
            let now = value(after);
            let prior = value(before);
            c.txt(
                422,
                y,
                &c.fit(l.stat.label(), BODY, 211),
                if boosted { AMBER } else { IVORY },
                BODY,
            );
            for j in 0..5 {
                pip(
                    c,
                    653 + 17 * j,
                    y - 6,
                    6,
                    if j < l.rank as i32 { quality } else { EDGE },
                    j < l.rank as i32,
                );
            }
            let msg = if worn && !active {
                "Off".into()
            } else if now == 0 && (worn || prior == 0) {
                "-".to_owned()
            } else if worn || prior == now {
                format!("{now:+}")
            } else {
                format!("{prior:+} to {now:+}")
            };
            c.right(
                841,
                y,
                &msg,
                if now < 0 || (!worn && prior > now) {
                    RED
                } else if now > 0 {
                    MINT
                } else {
                    DIM
                },
                BODY,
            );
            let timeline = (0..5)
                .map(|d| {
                    let mut k = after;
                    k.beat = (k.beat + d) % 5;
                    format!("{:+}", value(k))
                })
                .collect::<Vec<_>>()
                .join("   ");
            let tip = stat_tip(l.rank, &timeline, boosted);
            c.tooltip([419, y - 17, 429, 22], l.stat.label(), tip);
        }
        if let Some(curse) = p.curse {
            let (why, _, _) = curse.price();
            let terms = p.curse_terms().unwrap_or_default();
            c.rect([418, 429, 431, 26], WINE);
            c.txt(
                425,
                448,
                &c.fit(&format!("{why}    {terms}"), BODY, 416),
                RED,
                BODY,
            );
        }
        let y = 469;
        c.txt(422, y + 25, "Sockets", SILVER, CAPS);
        if p.slots == 0 {
            c.txt(513, y + 24, "None on this piece", DIM, BODY);
        }
        for j in 0..p.slots as usize {
            let x = 514 + j as i32 * 73;
            let slot = [x, y - 6, 62, 54];
            if let Some(g) = p.stones[j] {
                let col = g.tint();
                let hot = paint_slot(c, slot, E::Lift(p.mark, j), false, col);
                badge(c, g, [x + 10, y, 42, 42]);
                if hot {
                    let mut lines = vec![g.note().into()];
                    if let Some(r) = p.setting(g) {
                        lines.push(r.text());
                    }
                    if let Some(link) = p.bond() {
                        lines.push(link.text());
                    }
                    lines.push(self.socket_hint().into());
                    c.tooltip(slot, g.name(), lines);
                }
            } else {
                c.rect(slot, SUB);
                c.border(slot, EDGE);
                pip(c, x + 31, y + 20, 12, RIM, false);
            }
        }
        let links = link_rows(p);
        for ([x, y, w, _], text, colour) in &links {
            line(c, x + 3, y + 18, text, w - 7, *colour);
        }
        if let Some(r) = p.bond() {
            c.tooltip(links[0].0, r.gift.name(), r.explain());
        }
        if links.is_empty()
            && let Some((note, worn)) = self.socket_note(p)
        {
            c.txt(421, 547, &c.fit(&note, BODY, 425), DIM, BODY);
            if let Some(q) = worn {
                c.tooltip([417, 523, 433, 37], q.item.name(), q.lines());
            }
        }
        self.gear_actions(c, p, open);
    }

    /// The line below the sockets of a piece without links: what is worn in
    /// its place now, or how to get its gems back.
    pub(super) fn socket_note(&self, p: Piece) -> Option<(String, Option<Piece>)> {
        let bag = &self.campaign.bag;
        let place = p.item.slot().filter(|_| !p.in_use(bag));
        let Some(old) = place.and_then(|s| bag.get(s)) else {
            let fitted = p.stones.iter().any(Option::is_some);
            let within_reach = self.bench_ready() && self.hud.bench.shelf != Shelf::Store;
            return (fitted && within_reach)
                .then(|| ("Click a fitted gem to recover it.".into(), None));
        };
        let worn = bag.pieces.0.iter().find(|q| q.worn && q.item == old);
        let note = match worn {
            Some(q) => format!(
                "Worn   /   {} {}    /    {}",
                q.quality.name(),
                old.name(),
                plural(q.slots.into(), "socket")
            ),
            None => format!("Worn   /   {}", old.name()),
        };
        Some((note, worn.copied()))
    }
    /// What a click on a fitted gem does at the moment.
    pub(super) fn socket_hint(&self) -> &'static str {
        if let Some((_, when)) = self.bench_lock() {
            when
        } else if self.hud.bench.shelf == Shelf::Store {
            RETRIEVE
        } else {
            "Click to return this gem to your pack."
        }
    }
    fn gear_actions(&self, c: &mut Canvas, p: Piece, open: bool) {
        let b = &self.hud.bench;
        if b.shelf == Shelf::Store {
            action(
                c,
                [424, 567, 416, 36],
                "Retrieve",
                E::Store(p.mark),
                open,
                true,
            );
        } else if b.giving {
            let party = &self.campaign.party.others;
            let w = 418 / (party.len() + 1) as i32;
            for (j, m) in party.iter().enumerate() {
                action(
                    c,
                    [423 + j as i32 * w, 567, w - 3, 36],
                    m.person.name(),
                    E::Hand(p.mark, m.person),
                    open,
                    false,
                );
            }
            action(
                c,
                [423 + party.len() as i32 * w, 567, w - 3, 36],
                "Cancel",
                E::Give(p.mark),
                true,
                false,
            );
        } else {
            action(
                c,
                [422, 567, 139, 36],
                if p.worn { "Unequip" } else { "Equip" },
                E::Wear(p.mark),
                open,
                true,
            );
            action(
                c,
                [566, 567, 132, 36],
                "Store",
                E::Store(p.mark),
                open && !p.worn,
                false,
            );
            action(
                c,
                [704, 567, 139, 36],
                "Give",
                E::Give(p.mark),
                open && !p.worn && self.team() > 1,
                false,
            );
        }
    }
    fn stone_case(&self, c: &mut Canvas, chosen: Option<Piece>, open: bool) {
        let gems = self.campaign.loose();
        let b = &self.hud.bench;
        header(c, 878, 194, 294, "Loose gems");
        page(c, 1108, 171, true, b.right, gems.len().div_ceil(GEMS));
        if gems.is_empty() {
            c.emblem(Item::Thorn.icon(), [974, 274, 92, 92], 1.22, MINT);
            c.center(1025, 402, "No loose gems", SILVER, TITLE);
            words(
                c,
                889,
                444,
                264,
                "Check chests, loose gems and fallen foes. Click a fitted gem to use it again.",
                DIM,
                5,
            );
            return;
        }
        for (k, &i) in gems.iter().skip(b.right * GEMS).take(GEMS).enumerate() {
            let x = 879 + (k % 5) as i32 * 59;
            let y = 216 + (k / 5) as i32 * 54;
            let cut = i.cut().unwrap();
            let q = self.campaign.bag.count(i);
            let r = [x, y, 55, 50];
            let hot = paint_slot(c, r, E::Choose(i), b.gem == Some(i), i.tint());
            badge(c, i, [x + 7, y + 3, 44, 43]);
            if q > 1 {
                c.rect([x + 31, y + 2, 22, 14], INK);
                c.right(x + 52, y + 13, &q.to_string(), IVORY, SMALL);
            }
            if hot {
                let mut lines = vec![
                    format!("{}  /  Tier {}", cut.family.name(), roman(cut.tier)),
                    i.note().into(),
                ];
                if cut.echo.budget() != 0 {
                    lines.push(format!("{}   /   Once per fight", cut.echo.limit()));
                }
                if let Some(p) = chosen
                    && p.accepts(i)
                {
                    lines.extend(self.pair_note(p, i));
                    lines.extend(p.fit_details(i));
                }
                c.tooltip(r, i.name(), lines);
            }
        }
        let Some(i) = b.gem else {
            return;
        };
        let proposed = b.recutting.filter(|(src, _)| *src == i).map(|(_, dst)| dst);
        let shown = proposed.unwrap_or(i);
        let cut = shown.cut().unwrap();
        c.line((878, 439), (1172, 439), EDGE);
        c.txt(
            878,
            463,
            &c.fit(shown.name(), TITLE, 294),
            shown.tint(),
            TITLE,
        );
        let tag = if cut.cursed() { "Cursed  /  " } else { "" };
        c.txt(
            878,
            485,
            &format!(
                "{tag}{}    /    Tier {}",
                cut.family.name(),
                roman(cut.tier)
            ),
            if cut.cursed() { RED } else { DIM },
            BODY,
        );
        if let Some(p) = chosen.filter(|p| p.accepts(shown) || p.stones.contains(&Some(shown))) {
            Self::show_cut_rule(c, p, shown);
        } else {
            words(c, 878, 508, 294, shown.note(), IVORY, 3);
        }
        if let Some(result) = proposed {
            action(c, [878, 567, 100, 36], "Cancel", E::Choose(i), true, false);
            action(
                c,
                [985, 567, 187, 36],
                "Confirm 5 for 1",
                E::Recut(i, result),
                open,
                true,
            );
            return;
        }
        let why = match chosen {
            None => Some("Select a piece"),
            Some(_) if !open => Some("Inspect only"),
            Some(_) if b.shelf == Shelf::Store => Some("Retrieve first"),
            Some(p) if p.slots == 0 => Some("No sockets"),
            Some(p) if !cut.fits(p.item) => Some("Incompatible"),
            Some(p) if p.stones.contains(&Some(i)) => Some("Already fitted"),
            Some(p) if p.free() == 0 => Some("Remove a gem first"),
            _ => None,
        };
        let label = why.unwrap_or_else(|| chosen.map_or("Fit gem", |p| self.fit_label(p, i)));
        let can_cut = self.campaign.bag.count(i) >= 5;
        if can_cut {
            let r = [1064, 567, 108, 36];
            action(c, r, "Recut 5", E::Review(i), open, false);
            if inside(r, c.cursor) {
                let detail = match self.campaign.recipe(i) {
                    Ok(result) => format!(
                        "Five loose copies for one {}. Preview before spending.",
                        result.name()
                    ),
                    Err(why) => why.into(),
                };
                c.tooltip(r, "Recut", vec![detail]);
            }
        }
        let width = if can_cut { 180 } else { 294 };
        action(
            c,
            [878, 567, width, 36],
            &c.fit(label, BODY, width - 10),
            E::Set(b.mark.unwrap_or_default(), i),
            why.is_none(),
            true,
        );
    }
    /// The rest of the gear once this piece is worn and drawn. Whatever it
    /// replaces has come off, and the piece itself is left out.
    fn bag_beside(&self, p: Piece) -> inventory::Bag {
        let bag = &self.campaign.bag;
        let mut rest = if p.in_use(bag) {
            bag.clone()
        } else {
            compare::wearing(bag, p, None).unwrap_or_else(|| bag.clone())
        };
        if !p.worn && p.in_use(bag) {
            // Without this, another dagger would take its place in the off hand.
            rest.dual = false;
        }
        if let Some(s @ (Slot::Main | Slot::Off | Slot::Ranged)) = p.item.slot() {
            rest.sheathed = false;
            rest.ranged = s == Slot::Ranged;
        }
        rest.pieces.0.retain(|q| q.mark != p.mark);
        rest
    }
    /// A family link counts once, however many worn pieces hold a pair.
    fn linked_elsewhere(&self, p: Piece, family: Family) -> bool {
        self.bag_beside(p)
            .has_link(family, self.hero().wild().in_form())
    }
    pub(super) fn pair_note(&self, p: Piece, gem: Item) -> Option<String> {
        let family = gem.cut().filter(|_| p.pairs_with(gem))?.family;
        Some(if self.linked_elsewhere(p, family) {
            "Pair    Other gear already gives this link".into()
        } else {
            format!("Pair    +1 {}", family.link().label())
        })
    }
    pub(super) fn fit_label(&self, p: Piece, gem: Item) -> &'static str {
        if p.next_bond(gem).is_some() {
            "Fit cursed link"
        } else if let Some(cut) = gem.cut().filter(|_| p.pairs_with(gem)) {
            if self.linked_elsewhere(p, cut.family) {
                "Fit  /  Link counts once"
            } else {
                "Fit and link pair"
            }
        } else if self
            .bag_beside(p)
            .has_stone(gem, self.hero().wild().in_form())
        {
            "Fit  /  No stacking"
        } else {
            "Fit gem"
        }
    }
    fn scroll_panel(&self, c: &mut Canvas, open: bool) {
        let b = &self.hud.bench;
        header(c, 104, 197, 286, "Manuscripts");
        header(c, 424, 197, 419, "Choose a Discipline");
        header(c, 881, 197, 289, "Known Disciplines");
        for (n, item) in Item::SCROLLS.into_iter().enumerate() {
            let q = self.campaign.bag.count(item);
            let y = 220 + n as i32 * 72;
            let rect = [104, y, 288, 65];
            let col = if q > 0 { AMBER } else { RIM };
            let hot = paint_slot(c, rect, E::Book(item), b.school == Some(item), col);
            c.emblem(item.icon(), [110, y + 6, 53, 53], 1.1, col);
            c.txt(
                168,
                y + 27,
                &c.fit(item.name(), BODY, 216),
                if hot { IVORY } else { col },
                BODY,
            );
            c.txt(168, y + 50, &format!("{q} in pack"), DIM, BODY);
            c.tooltip(rect, item.name(), vec![item.note().into()]);
        }
        let known = self.campaign.discipline_list();
        for (j, (path, title, icon, n)) in known.iter().copied().enumerate() {
            let y = 218 + j as i32 * 33;
            c.emblem(icon, [882, y, 29, 29], 1.15, SILVER);
            c.txt(919, y + 21, &c.fit(title, BODY, 171), IVORY, BODY);
            for k in 0..5 {
                pip(
                    c,
                    1101 + k as i32 * 15,
                    y + 15,
                    5,
                    if k < n { RUBY } else { EDGE },
                    k < n,
                );
            }
            c.tooltip([880, y, 291, 32], title, training::known(path, n));
        }
        if known.is_empty() {
            c.txt(881, 247, "None learned", DIM, BODY);
        }
        let Some(book) = b.school else {
            c.emblem(Item::ScrollVeil.icon(), [575, 279, 110, 110], 1.2, DIM);
            c.center(635, 430, "Search the world for scrolls", SILVER, TITLE);
            return;
        };
        for (j, &i) in book.schools().iter().enumerate() {
            let y = 221 + j as i32 * 86;
            let r = [422, y, 419, 78];
            let picked = b.path == Some(i);
            let q = self.campaign.has_dots(i);
            let available = self.campaign.check_scroll(book, i).is_ok();
            let col = if available { MINT } else { DIM };
            let hot = paint_slot(c, r, E::Path(i), picked, col);
            let (title, icon) = training::lesson(i);
            c.emblem(icon, [434, y + 10, 55, 56], 1.18, col);
            c.txt(
                500,
                y + 27,
                &c.fit(title, TITLE, 245),
                if hot { IVORY } else { col },
                TITLE,
            );
            if q > 0 {
                c.right(830, y + 27, "Known", DIM, BODY);
            }
            let text = training::scrolls::first_lesson(i);
            words(c, 500, y + 49, 330, text, SILVER, 2);
            if hot {
                c.tooltip(r, title, training::known(i, 5));
            }
        }
        let Some(i) = b.path else {
            return;
        };
        let permit = self.campaign.check_scroll(book, i);
        words(
            c,
            426,
            507,
            410,
            match permit {
                Ok(()) => "Spend 1 blood and consume this scroll. The first dot is permanent.",
                Err(why) => why,
            },
            if permit.is_ok() { SILVER } else { AMBER },
            3,
        );
        action(
            c,
            [424, 567, 417, 36],
            &format!("Learn {}", training::lesson_name(i)),
            E::Learn(book, i),
            open && permit.is_ok(),
            true,
        );
    }
}
