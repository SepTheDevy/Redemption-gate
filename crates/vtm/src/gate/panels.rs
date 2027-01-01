//! Inventory, journal, roll history, pause and outcomes.
use super::{canvas::*, turns::Maneuver, *};
use vtm_game::rpg::dark_ages::Technique;

mod details;

pub(super) const DEAD_CRUMBLE: &str = "The risen dead crumble with their last master.";

const SLOTS: [[i32; 2]; 9] = [
    [270, 171],
    [270, 248],
    [270, 325],
    [270, 402],
    [597, 171],
    [597, 248],
    [597, 325],
    [597, 402],
    [270, 479],
];
// Compare with the player's actual wounds and training. Examples assume the
// melee weapon is drawn, so looking at a ring with the bow out can't quietly
// substitute an unarmed strike for a sword or disable parry in the comparison.
fn example(t: Technique, mut f: Fighter) -> (&'static str, u8) {
    use Technique::*;
    let (label, attack) = match t {
        Weapon | Body => ("Strike", Attack::Strike),
        Bow => ("Bow", Attack::Shot),
        Called => ("Leg", Attack::Limb),
        Head => ("Head", Attack::Head),
        Gap => ("Gap", Attack::Bypass),
        Throw => ("Holy water", Attack::Water),
        Grapple => ("Hold", Attack::Hold),
        Control => ("Disarm", Attack::Disarm),
        Great => ("Great blow", Attack::Great),
        Counter => ("Riposte", Attack::Riposte),
        Brawl => ("Punch", Attack::Punch),
        Follow => {
            f.mods.step = 2;
            ("2nd strike", Attack::Strike)
        }
        Dodge => return ("Dodge", f.defense_pool(Defense::Dodge(0))),
        Block => return ("Block", f.defense_pool(Defense::Block(0))),
        Parry => return ("Parry", f.defense_pool(Defense::Parry(0))),
    };
    (label, Gate::untargeted(f, attack).attack_pool(attack))
}

impl Gate {
    pub(super) fn comparison(&self, item: Item) -> String {
        self.compare_copy(item, self.campaign.bag.displayed(item))
    }

    pub(super) fn compare_copy(&self, item: Item, piece: Option<inventory::Piece>) -> String {
        let c = &self.campaign;
        let mut b = c.bag.clone();
        let other = item.slot().and_then(|slot| b.get(slot));
        let rule = item.trade().or_else(|| other.and_then(Item::trade));
        if rule.is_some() {
            b.ranged = false;
            b.sheathed = false;
        }
        let profile = |bag: &inventory::Bag| {
            let mut f = Self::fighter_with_gear(c, bag, self.hero().f.wounds);
            self.set_gear_round(&mut f);
            f
        };
        let before = profile(&b);
        let mark = piece.map_or(0, |p| p.mark);
        let removing = b.worn(item) && b.displayed(item).map_or(0, |p| p.mark) == mark;
        if removing {
            b.equip(item);
        } else if !b.put_on(item, mark) {
            // Not in the pack yet, for example in a shop, a chest or storage.
            b.add(item, 1);
            b.pieces.0.extend(piece);
            b.put_on(item, mark);
        }
        let after = profile(&b);
        if let Some(t) = rule {
            let delta = |role| {
                let (name, n) = example(role, before);
                let (_, m) = example(role, after);
                format!("{name}  {n} to {m}")
            };
            return format!(
                "{}    /    {}    /    {}",
                if removing { "On removal" } else { "On equip" },
                delta(t.gain),
                delta(t.cost)
            );
        }
        let (kind, attack) = if b.ranged {
            b.gun().map_or(("Bow", Attack::Shot), |gun| {
                ("Shot", gun.shot(FireMode::Single))
            })
        } else {
            ("Strike", Attack::Strike)
        };
        let mode = if removing {
            "If removed"
        } else {
            "If equipped"
        };
        let dice = Self::untargeted(after, attack).attack_pool(attack);
        let damage = attack.base_damage(after);
        let soak = after.soak(vtm_game::rpg::dark_ages::Damage::Lethal, 0, false);
        format!("{mode}   /   {kind} {dice}d   /   Damage {damage}d   /   Lethal soak {soak}d")
    }
    pub(super) fn overlay(&self, c: &mut Canvas) {
        c.zone(c.whole(), Action::Block);
        if self.startup {
            self.paint_title(c);
        } else if self.panel != Panel::HudSize {
            c.rect(c.whole(), 0x83040508);
        }
        if matches!(
            self.panel,
            Panel::Inventory | Panel::Jewels | Panel::Journal | Panel::Map | Panel::Log
        ) {
            c.panel([79, 43, 1122, 627]);
            c.rect([87, 51, 1105, 55], 0xff18171b);
            c.line((89, 105), (1190, 105), RIM);
            for (i, (p, name)) in [
                (Panel::Inventory, "Character"),
                (Panel::Jewels, "Armoury"),
                (Panel::Map, "Map"),
                (Panel::Journal, "Journal"),
                (Panel::Log, "Combat log"),
                (Panel::Maneuvers(0), "Maneuvers"),
                (Panel::Camp, "Storage"),
            ]
            .iter()
            .enumerate()
            {
                let x = 319 + 126 * i as i32;
                let r = [x - 61, 53, 122, 48];
                let hot = c.zone(r, Action::Open(*p));
                if self.panel == *p {
                    c.rect(r, 0xff40232a);
                    c.line((x - 61, 103), (x + 61, 103), SILVER);
                    c.diamond(x, 104, 5, SILVER);
                    c.diamond(x, 104, 3, RUBY);
                }
                c.center(
                    x,
                    84,
                    name,
                    if hot || self.panel == *p {
                        IVORY
                    } else {
                        SILVER
                    },
                    if c.width(TITLE, name) > 118 {
                        BODY
                    } else {
                        TITLE
                    },
                );
            }
            c.txt(
                102,
                83,
                &c.fit(self.campaign.region(), TITLE, 149),
                SILVER,
                TITLE,
            );
            let close = [1148, 58, 33, 33];
            let hot = c.zone(close, Action::Close);
            c.disc(1164, 75, 15, INK);
            c.bezel(1164, 75, 14, hot);
            c.center(1164, 80, "x", if hot { IVORY } else { SILVER }, BODY);
        }
        match self.panel {
            Panel::Start
            | Panel::Options
            | Panel::Menu
            | Panel::Departure
            | Panel::Confirm
            | Panel::ReturnToTitle
            | Panel::Quit => self.draw_menu(c),
            Panel::Audio => self.sound_panel(c),
            Panel::Display => self.display_panel(c),
            Panel::HudSize => self.hud_size_panel(c),
            Panel::Maneuvers(_) | Panel::Planner | Panel::Targeting(..) | Panel::Feeding(_) => {
                unreachable!("combat dock")
            }
            Panel::Training => self.training_panel(c),
            Panel::Customize(page, slot) => self.customize(c, page, slot),
            Panel::Camp => self.storage_panel(c),
            Panel::Keys => self.key_panel(c),
            Panel::Sheet => self.sheet(c),
            Panel::Examine(i) => self.examine(c, i),
            Panel::Loot(i) => self.loot(c, i),
            Panel::Jewels => self.armoury_panel(c),
            Panel::Inventory => {
                self.inventory(c);
                if let Some(i) = self.hud.details {
                    self.details(c, i);
                }
            }
            Panel::Map => self.large_map(c),
            Panel::Journal => self.journal(c),
            Panel::Log => self.rolls(c),
            Panel::Saves => self.saved_games(c),
            Panel::Victory => self.result(c),
            Panel::World | Panel::Context(..) => {}
        }
    }
    pub(super) fn can_select(&self, i: usize) -> bool {
        i >= self.team() && self.units[i].engaged
    }
    pub(super) fn context(&self, c: &mut Canvas, i: usize, x: i32, y: i32) {
        let u = &self.units[i];
        c.tip = None;
        c.overflow = None;
        c.regions.clear();
        c.cells.clear();
        c.zone(c.whole(), Action::Close);
        let rows = self.context_rows();
        let h = 92 + 35 * rows.len() as i32;
        let x = (x + 10).clamp(10, 988 + self.layout().dx);
        let y = (y - 16).clamp(10, 710 + self.layout().dy - h);
        c.panel([x, y, 280, h]);
        c.zone([x, y, 280, h], Action::Block);
        c.bust(u.portrait(), [x + 14, y + 14, 51, 51], false);
        c.border([x + 14, y + 14, 51, 51], RIM);
        c.txt(x + 76, y + 33, u.name(), SILVER, TITLE);
        c.txt(
            x + 76,
            y + 56,
            &format!(
                "{}/{} health    /    {:.1} m",
                u.f.health().saturating_sub(u.f.wounds),
                u.f.health(),
                self.range(i) / METRE
            ),
            DIM,
            BODY,
        );
        for (j, (label, a)) in rows.into_iter().enumerate() {
            let r = [x + 12, y + 76 + j as i32 * 35, 256, 32];
            c.button(r, &label, a, false);
            if let Action::Against(_, k) = a {
                let (f, v) = (self.attack_profile(k, i), self.profile(i));
                let still = v.mods.immobile;
                c.tooltip(
                    r,
                    k.label(),
                    vec![
                        if still {
                            "Automatic hit".into()
                        } else {
                            let (n, at) = (f.attack_pool(k), k.difficulty(f, v));
                            format!("{n} dice at {at} before defense")
                        },
                        if still {
                            format!("Damage   {}", dice::one_hit(k, f, v))
                        } else {
                            format!(
                                "{} {} damage dice{}",
                                k.base_damage(f),
                                k.enchanted_damage(f, v, 1).label(),
                                dice::damage_extras(k, f)
                            )
                        },
                        if k.ranged() {
                            format!("{} cover penalty", self.profile(i).mods.cover)
                        } else {
                            "Approach if needed, then strike.".into()
                        },
                    ],
                );
            }
        }
    }
    fn loot(&self, c: &mut Canvas, idx: usize) {
        let s = &self.sites[idx];
        if s.loot.len() > 5 {
            self.loot_grid(c, s);
            return;
        }
        let wide = s.loot.len() > 4;
        c.panel(if wide {
            [358, 196, 564, 328]
        } else {
            [400, 196, 480, 328]
        });
        c.center(640, 241, s.name, SILVER, TITLE);
        c.line((425, 258), (854, 258), RIM);
        c.diamond(640, 258, 5, SILVER);
        let n = s.loot.len() as i32;
        for (k, &(item, qty)) in s.loot.iter().enumerate() {
            let x = 640 - n * 49 + 49 + k as i32 * 98;
            let r = [x - 40, 286, 80, 80];
            let hot = c.zone(r, Action::Take(Some(item)));
            c.rect(r, if hot { 0xff493929 } else { 0xff201c20 });
            let rolled = self.loot_copy(item);
            let tint = rolled.map_or_else(|| item.tint(), |p| p.quality.colour());
            c.border(r, if hot { IVORY } else { tint });
            c.emblem(item.icon(), [x - 31, 293, 62, 64], 1.28, SILVER);
            if qty > 1 {
                let text = qty.to_string();
                let w = c.width(BODY, &text) + 8;
                c.rect([x + 40 - w, 345, w, 20], INK);
                c.right(x + 36, 361, &text, IVORY, BODY);
            }
            c.center(
                x,
                386,
                &c.fit(item.name(), SMALL, 95),
                if hot {
                    IVORY
                } else if rolled.is_some() || item.trade().is_some() {
                    tint
                } else {
                    SILVER
                },
                SMALL,
            );
            if let Some(p) = rolled {
                p.stamp(c, r);
            }
            self.item_tip(c, r, item);
        }
        c.center(640, 426, &self.loot_hint(&s.loot), DIM, BODY);
        c.button([435, 452, 169, 39], "Leave    [Esc]", Action::Close, false);
        c.button(
            [619, 452, 226, 39],
            &format!("Take all    [{}]", self.keys.name(Bind::End)),
            Action::Take(None),
            true,
        );
    }
    pub(super) fn loot_hint(&self, loot: &[(Item, u16)]) -> String {
        if !loot.iter().any(|(i, _)| i.trade().is_some()) {
            return "Click a stack to take it. Other items stay here.".into();
        }
        match self.keys.details() {
            Some(key) => format!("Hover to compare. Hold {key} for stats."),
            None => "Hover to compare.".into(),
        }
    }
    fn loot_grid(&self, c: &mut Canvas, site: &Site) {
        // A ground pile can contain every item type. Keep all stacks and
        // both actions within the 720-line canvas at the smallest scale.
        let pages = site.loot.len().div_ceil(54);
        let page = self.hud.loot_page.min(pages - 1);
        let shown = &site.loot[page * 54..site.loot.len().min(page * 54 + 54)];
        let cols = shown.len().min(9);
        let rows = shown.len().div_ceil(cols) as i32;
        let width = (cols as i32 * 96 + 48).max(500);
        let height = 154 + rows * 82;
        let top = (720 - height) / 2;
        c.panel([640 - width / 2, top, width, height]);
        c.center(640, top + 38, site.name, SILVER, TITLE);
        if page > 0 {
            c.button(
                [656 - width / 2, top + 14, 60, 30],
                "<",
                Action::Scroll(-1),
                false,
            );
        }
        if page + 1 < pages {
            c.button(
                [width / 2 + 564, top + 14, 60, 30],
                ">",
                Action::Scroll(1),
                false,
            );
        }
        for (k, &(item, n)) in shown.iter().enumerate() {
            let x = 640 - cols as i32 * 48 + 48 + (k % cols) as i32 * 96;
            let y = top + 54 + (k / cols) as i32 * 82;
            let r = [x - 45, y, 90, 78];
            let hot = c.zone(r, Action::Take(Some(item)));
            c.rect(r, if hot { 0xff493929 } else { 0xff201c20 });
            let rolled = self.loot_copy(item);
            let tint = rolled.map_or_else(|| item.tint(), |p| p.quality.colour());
            c.border(r, if hot { IVORY } else { tint });
            c.emblem(item.icon(), [x - 26, y + 3, 52, 52], 1.28, SILVER);
            if n > 1 {
                let text = n.to_string();
                let w = c.width(BODY, &text) + 8;
                c.rect([x + 44 - w, y + 37, w, 20], INK);
                c.right(x + 40, y + 53, &text, IVORY, BODY);
            }
            c.center(
                x,
                y + 71,
                &c.fit(item.name(), SMALL, 84),
                rolled.map_or(SILVER, |_| tint),
                SMALL,
            );
            if let Some(p) = rolled {
                p.stamp(c, r);
            }
            self.item_tip(c, r, item);
        }
        let y = top + height - 60;
        c.center(
            640,
            y - 13,
            &format!(
                "Page {} of {pages}   /   Click a stack to take it.",
                page + 1
            ),
            DIM,
            BODY,
        );
        c.button([435, y, 169, 39], "Leave    [Esc]", Action::Close, false);
        c.button(
            [619, y, 226, 39],
            &format!("Take all    [{}]", self.keys.name(Bind::End)),
            Action::Take(None),
            true,
        );
    }
    fn item_tip(&self, c: &mut Canvas, r: Box2, i: Item) {
        // The hovered slot is resolved in finish_tip, including its action cost.
        if inside(r, c.cursor) {
            c.tooltip(r, i.name(), vec![]);
        }
    }
    pub(super) fn model_panel(&self, c: &mut Canvas) {
        let [x, y, w, h] = portrait::PREVIEW;
        c.zone(portrait::PREVIEW, Action::TurnModel);
        c.figure(portrait::PREVIEW);
        c.vignette(portrait::PREVIEW, 38, 0x72050307);
        c.border(portrait::PREVIEW, RIM);
        for (u, v, dx, dy) in [
            (x, y, 1, 1),
            (x + w - 1, y, -1, 1),
            (x, y + h - 1, 1, -1),
            (x + w - 1, y + h - 1, -1, -1),
        ] {
            c.line((u + dx * 24, v), (u, v + dy * 24), RIM);
            c.line((u + dx * 14, v), (u, v + dy * 14), EDGE);
            c.diamond(u + dx * 6, v + dy * 6, 3, SILVER);
            c.diamond(u + dx * 6, v + dy * 6, 2, INK);
        }
        c.button([367, 516, 34, 27], "<", Action::Rotate(-30), false);
        c.button([521, 516, 34, 27], ">", Action::Rotate(30), false);
        c.center(461, 535, "Drag to turn", DIM, BODY);
    }
    /// What marks its kind, and one piece of advice. None for a companion.
    pub(super) fn role_tip(role: Role, armoured: bool) -> Option<(&'static str, &'static str)> {
        Some(match role {
            Role::Resident(r) => r.tip(),
            Role::Knight => ("Halberd", "Two hands. Parry or dodge the heavy blade."),
            Role::FeverRat | Role::FeverLeader | Role::Carrier | Role::FeverCaptain => {
                ("Fever risk", "Dexterity -1. Use an antidote.")
            }
            Role::Rat => ("Bite", "Stamina soaks bashing damage."),
            Role::Leader => ("Pack leader", "Stronger bite. Stamina still protects you."),
            Role::Revenant => ("Scimitar", "Parry the blade or keep your distance."),
            Role::Convent => ("Talons", "Parry to turn its claws against it."),
            Role::Feeder => ("Feeding", "Easier to surprise while feeding."),
            Role::Scout | Role::Hunter => ("Lookout", "Sharp senses. Approach from behind."),
            Role::Guard => ("Talons", "Parry to turn its claws against it."),
            Role::Sentry => ("Sentry", "High Stamina. Try a head strike."),
            Role::Captain if armoured => ("Armoured coat", "Aim above the coat or target a gap."),
            Role::Captain => ("Broken coat", "The torso is exposed."),
            Role::WarGhoul if armoured => {
                ("Bone plates", "Aim for the head or a gap in the plates.")
            }
            Role::WarGhoul => ("Broken plates", "Fortitude still protects the body."),
            Role::Ahzra => (
                "Tzimisce   /   7th generation",
                "Holy water bypasses her soak.",
            ),
            Role::Hero => return None,
        })
    }
    pub(super) fn nature(u: &Unit, f: Fighter) -> &'static str {
        if f.vampire {
            "Cainite"
        } else if f.ghoul {
            "Ghoul"
        } else if u.beast() {
            "Animal"
        } else if !u.has_mind() || u.kind == Kind::Resident(Resident::DarkHunter) {
            "Construct or spirit"
        } else {
            "Mortal"
        }
    }
    fn examine(&self, c: &mut Canvas, i: usize) {
        if i == HERO {
            return;
        }
        let u = &self.units[i];
        let f = self.profile(i);
        c.panel([303, 117, 675, 464]);
        self.model_panel(c);
        c.txt(614, 170, u.name(), SILVER, TITLE);
        c.right(
            941,
            170,
            &format!("{} / {}", u.f.health() - f.wounds, u.f.health()),
            IVORY,
            DISPLAY,
        );
        c.rect([614, 186, 327, 6], 0xff37191c);
        c.rect(
            [
                614,
                186,
                327 * i32::from(u.f.health() - f.wounds) / i32::from(u.f.health()),
                6,
            ],
            RUBY,
        );
        let blow = self.offense(i, Attack::Strike, HERO);
        let hit = Attack::Strike;
        let mut protected = self.profile(HERO);
        self.charm_protection(HERO, false, &mut protected);
        let (per, alert) = u.role.ambush_traits();
        let stats = [
            (
                "Str   /   Dex   /   Sta",
                format!("{}   /   {}   /   {}", f.strength, f.dex, f.stamina),
            ),
            ("Wits   /   Brawl", format!("{}   /   {}", f.wits, f.brawl)),
            (
                "Basic hit   /   Damage",
                format!(
                    "{}d   /   {}d {}",
                    blow.attack_pool(hit),
                    hit.damage_pool(blow, 0),
                    hit.enchanted_damage(blow, protected, 1).label()
                ),
            ),
            (
                "Body soak",
                format!(
                    "{}d lethal",
                    f.soak(vtm_game::rpg::dark_ages::Damage::Lethal, 0, false)
                ),
            ),
            (
                "Spot an ambush",
                format!("{}d", f.pool_for(per + alert, false)),
            ),
            (
                "Move   /   Distance",
                format!(
                    "{:.1} m   /   {:.1} m",
                    self.walk_metres(i),
                    self.range(i) / METRE
                ),
            ),
        ];
        for (j, (s, v)) in stats.iter().enumerate() {
            let y = 222 + j as i32 * 29;
            c.txt(614, y, s, DIM, BODY);
            c.right(941, y, v, IVORY, BODY);
            c.line((614, y + 8), (941, y + 8), EDGE);
        }
        // A companion needs no tip, only the way back.
        let Some((trait_name, tip)) = Self::role_tip(u.role, f.armor > 0) else {
            c.button([614, 508, 150, 37], "Back    [Esc]", Action::Close, false);
            return;
        };
        c.txt(
            614,
            414,
            trait_name,
            if u.role.infectious() { AMBER } else { SILVER },
            TITLE,
        );
        c.txt(614, 440, &c.fit(tip, BODY, 327), IVORY, BODY);
        let mut tips = vec![tip.to_owned()];
        if let Some(boss) = u.boss() {
            tips.push(boss.rule.to_owned());
            tips.extend(Self::lives_text(u));
            if self.binds(i) > 0 {
                tips.push(DEAD_CRUMBLE.into());
            }
        } else if let Some(faction) = u.faction() {
            tips.push(format!("{}: {}", faction.name(), self.advice(faction)));
        }
        c.tooltip([614, 417, 327, 26], trait_name, tips);
        let powers = u.discipline_ranks();
        if powers.is_empty() {
            c.txt(614, 470, Self::nature(u, f), DIM, BODY);
        } else {
            for (j, &(title, icon, dots, detail)) in powers.iter().enumerate() {
                let x = 614 + j as i32 * 46;
                let b = [x, 451, 31, 31];
                c.icon(icon, b, 1.22);
                c.txt(x + 30, 474, &dots.to_string(), AMBER, SMALL);
                c.tooltip(
                    [x, 451, 46, 33],
                    format!("{title} {dots}"),
                    vec![detail.into()],
                );
            }
        }
        let will = format!(
            "Willpower {}   /   Courage {}",
            u.resolve_dots(),
            u.courage()
        );
        c.txt(614, 499, &will, DIM, SMALL);
        if u.role.reserve() > 0 {
            c.right(941, 499, &format!("Blood {}", u.blood), RED, SMALL);
        }
        c.button([614, 508, 150, 37], "Back    [Esc]", Action::Close, false);
        if self.can_select(i) {
            c.button(
                [773, 508, 168, 37],
                "Select target",
                Action::Choose(i),
                true,
            );
        }
    }
    pub(super) fn count_dialog(
        &self,
        c: &mut Canvas,
        item: Item,
        dest: Transfer,
        n: u16,
        total: u16,
    ) {
        c.tip = None;
        c.overflow = None;
        c.regions.clear();
        c.zone(c.whole(), Action::Close);
        c.rect(c.whole(), 0x98070508);
        c.panel([376, 226, 528, 270]);
        c.zone([376, 226, 528, 270], Action::Block);
        c.emblem(item.icon(), [409, 242, 58, 66], 1.3, SILVER);
        c.txt(487, 267, &c.fit(item.name(), TITLE, 385), SILVER, TITLE);
        c.txt(
            487,
            292,
            match dest {
                Transfer::Store => "From inventory to storage",
                Transfer::Retrieve => "From storage to inventory",
                Transfer::Drop if self.phase == Phase::Player || self.rules.stepping => {
                    "Drop at your feet    /    1 action"
                }
                Transfer::Drop => "Drop at your feet. Click the pile to pick it up.",
            },
            DIM,
            BODY,
        );
        for (x, label, delta) in [
            (407, "1", -65535),
            (474, "-", -1),
            (744, "+", 1),
            (811, "All", 65535),
        ] {
            c.button([x, 320, 61, 44], label, Action::ChangeCount(delta), false);
        }
        c.center(640, 350, &format!("{n}   /   {total}"), IVORY, DISPLAY);
        c.rect([409, 380, 462, 4], EDGE);
        let w = 462 * i32::from(n) / i32::from(total);
        c.rect([409, 380, w, 4], SEA);
        c.diamond(409 + w, 382, 5, MINT);
        c.center(
            640,
            411,
            &format!(
                "{}    {}      /      {}    {:.1} kg",
                if dest == Transfer::Drop {
                    "Keep"
                } else {
                    "Left behind"
                },
                total - n,
                if dest == Transfer::Drop {
                    "Drop"
                } else {
                    "Moving"
                },
                f32::from(item.weight()) * f32::from(n) / 10.
            ),
            DIM,
            BODY,
        );
        c.button([408, 430, 210, 41], "Cancel", Action::Close, false);
        let label = match dest {
            Transfer::Drop if n > self.campaign.bag.spare(item) => "Unequip and drop",
            Transfer::Drop => "Drop on ground",
            _ => "Transfer",
        };
        c.button([628, 430, 244, 41], label, Action::ConfirmSplit, true);
    }
    fn details(&self, c: &mut Canvas, i: Item) {
        let b = &self.campaign.bag;
        let w = self.detail_window(i, |s| c.width(BODY, s));
        let down = w.down;
        c.tip = None;
        c.overflow = None;
        c.zone(c.whole(), Action::Close);
        c.rect(c.whole(), 0x83050709);
        c.panel(w.frame);
        // For gear the window is about one piece and acts on that one only.
        let gear = i.slot().is_some();
        let further = self.hud.copy.filter(|_| gear);
        let mark = further.unwrap_or_else(|| b.displayed(i).map_or(0, |p| p.mark));
        if self.shareable(i) {
            for (k, m) in self.campaign.party.others.iter().enumerate() {
                let r = [397 + k as i32 * 164, 598 + down, 158, 34];
                c.button(
                    r,
                    &format!("Give to {}", m.person.name()),
                    if gear {
                        Action::GiveCopy(m.person, i, mark)
                    } else {
                        Action::Give(m.person, i)
                    },
                    true,
                );
                if i == Item::Flask
                    && let Some(v) = m.vitality
                {
                    let held = m.bag.count(i);
                    if held == 0 && v.pool == 0 {
                        c.diamond(r[0] + 12, r[1] + 17, 4, IVORY);
                    }
                    c.tooltip(
                        r,
                        m.person.name(),
                        vec![format!(
                            "Blood {}/{}   /   {} carried",
                            v.pool,
                            v.limits().0,
                            held
                        )],
                    );
                }
            }
        }
        if self.shareable(i) {
            c.button(
                [397, 551 + down, 230, 38],
                "Send one to storage",
                if gear {
                    Action::StashCopy(i, mark)
                } else {
                    Action::Stash(i, 1)
                },
                false,
            );
            if !gear {
                c.button(
                    [641, 551 + down, 239, 38],
                    "Split stack with storage",
                    Action::Split(i, true),
                    false,
                );
            }
        }
        let up = if w.piece.is_some() { 22 } else { 0 };
        if let Some(p) = w.piece {
            c.txt(491, 290, &p.summary(), p.quality.colour(), BODY);
        }
        c.emblem(i.icon(), [402, 229 - up, 68, 70], 1.28, SILVER);
        c.txt(
            491,
            259 - up,
            i.name(),
            if i.tint() == RIM { SILVER } else { i.tint() },
            TITLE,
        );
        c.txt(
            491,
            288 - up,
            &format!(
                "{} owned    /    {:.1} kg each",
                b.count(i),
                i.weight() as f32 / 10.
            ),
            DIM,
            BODY,
        );
        if further.is_none() && b.ordinary_beside(i) {
            let r = [683, 190, 198, 32];
            c.button(r, "Wear the ordinary one", Action::Ordinary(i), false);
            c.tooltip(r, i.name(), vec![]);
        }
        c.line((396, 312), (879, 312), RIM);
        for row in &w.rows {
            if row.font == BODY {
                bench::words(
                    c,
                    397,
                    row.y,
                    details::WIDTH,
                    &row.text,
                    row.colour,
                    row.lines,
                );
            } else {
                c.txt(397, row.y, &row.text, row.colour, row.font);
            }
        }
        if self.campaign.bag.pieces.0.iter().any(|p| p.item == i) {
            c.button(
                [397, 505 + down, 139, 40],
                "Armoury",
                Action::Bench(bench::Edit::Find(i)),
                false,
            );
        } else {
            let close = [397, 505 + down, 139, 40];
            c.button(close, "Close    [Esc]", Action::Close, false);
        }
        let drop = [544, 505 + down, 131, 40];
        if self.can_drop() {
            let cmd = if gear {
                Action::DropCopy(i, mark)
            } else {
                Action::Drop(i)
            };
            c.button(drop, "Drop", cmd, false);
            c.tooltip(
                drop,
                "Drop",
                vec![
                    if !gear && b.count(i) > 1 {
                        "Choose a quantity."
                    } else {
                        "Leave at your feet."
                    }
                    .into(),
                ],
            );
        } else {
            c.zone(drop, Action::Block);
            c.border(drop, EDGE);
            c.center(609, 530 + down, "Drop", DIM, BODY);
            c.tooltip(drop, "Drop", vec!["Wait for an available action.".into()]);
        }
        if !matches!(i, Item::Arrow | Item::Silver | Item::Gold) {
            c.txt(397, 465 + down, "Assign to hotbar", SILVER, BODY);
            for (k, &assigned) in self.campaign.belt.iter().enumerate() {
                let x = 571 + 104 * k as i32;
                let r = [x, 434 + down, 96, 46];
                let hot = c.zone(r, Action::Pin(k));
                c.rect(
                    r,
                    if assigned == i {
                        0xff263c3c
                    } else {
                        0xff252126
                    },
                );
                c.border(
                    r,
                    if hot {
                        IVORY
                    } else if assigned == i {
                        MINT
                    } else {
                        RIM
                    },
                );
                let key = self.keys.name([Bind::Belt1, Bind::Belt2, Bind::Belt3][k]);
                let font = if c.width(BODY, &key) <= 56 {
                    BODY
                } else {
                    SMALL
                };
                if c.width(font, &key) <= 56 {
                    c.emblem(assigned.icon(), [x + 4, 442 + down, 30, 30], 1.2, SILVER);
                    c.center(x + 64, 462 + down, &key, IVORY, font);
                } else {
                    c.emblem(assigned.icon(), [x + 37, 437 + down, 22, 22], 1.2, SILVER);
                    c.center(x + 48, 474 + down, &c.fit(&key, SMALL, 86), IVORY, SMALL);
                }
                c.tooltip(
                    r,
                    assigned.name(),
                    vec![format!("Assign {} here", i.name()), key],
                );
            }
            let act = if i.is_stone() || i.is_scroll() {
                "Armoury"
            } else if further.is_none() && b.worn(i) {
                "Unequip"
            } else if i.slot().is_some() {
                "Equip"
            } else {
                "Use"
            };
            let cmd = further.map_or(Action::Item(i), |m| Action::Copy(i, m));
            c.button([683, 505 + down, 198, 40], act, cmd, true);
        }
    }
    /// The values under the health bar, for whoever is in control.
    fn inventory_rows(&self) -> [(&'static str, u8); 8] {
        let f = self.hero().f;
        let modern = self.campaign.journey.story.legacy.is_some();
        [
            ("Strength", f.strength),
            ("Dexterity", f.dex),
            ("Wits", f.wits),
            ("Melee", f.skill),
            ("Athletics", f.athletics),
            if modern && self.campaign.bag.bow().is_none() {
                ("Firearms", f.mods.firearms)
            } else {
                ("Archery", f.archery)
            },
            (
                "Body soak",
                f.soak(vtm_game::rpg::dark_ages::Damage::Lethal, 0, false),
            ),
            ("Wound penalty", f.penalty()),
        ]
    }
    fn inventory(&self, c: &mut Canvas) {
        let b = &self.campaign.bag;
        let h = &self.hud;
        let f = self.profile(HERO);
        c.line((252, 125), (252, 594), EDGE);
        c.line((671, 125), (671, 594), EDGE);
        c.center(170, 155, self.campaign.party.lead.name(), SILVER, TITLE);
        for (k, line) in self.campaign.lineage().enumerate() {
            c.center(170, 178 + 17 * k as i32, line, DIM, BODY);
        }
        c.center(
            170,
            222,
            &format!("{} / {}", f.health().saturating_sub(f.wounds), f.health()),
            IVORY,
            DISPLAY,
        );
        for k in 0..f.health() {
            let col = if k < f.health().saturating_sub(f.wounds) {
                RUBY
            } else {
                0xff3d2429
            };
            let width = 133 / i32::from(f.health());
            c.rect([104 + k as i32 * width, 233, width - 2, 8], col);
        }
        c.center(
            170,
            264,
            f.wound(),
            if f.wounds > 0 { RED } else { MINT },
            BODY,
        );
        for (k, (label, value)) in self.inventory_rows().into_iter().enumerate() {
            let y = 302 + k as i32 * 30;
            c.txt(105, y, label, DIM, BODY);
            c.right(234, y, &value.to_string(), IVORY, BODY);
            c.line((105, y + 8), (234, y + 8), 0xff38312b);
        }
        c.center(
            170,
            555,
            if self.campaign.vitae().is_some() {
                "Vampire"
            } else if self.campaign.infected {
                "Fever"
            } else {
                "No infection"
            },
            if self.campaign.infected { RED } else { DIM },
            BODY,
        );
        c.center(
            170,
            581,
            &format!("{:.1} m move", self.walk_metres(HERO)),
            MINT,
            BODY,
        );
        c.center(461, 136, "Equipment", SILVER, TITLE);
        self.model_panel(c);
        for (k, s) in Slot::ALL.iter().copied().enumerate() {
            let [x, y] = SLOTS[k];
            let r = [x, y, 54, 54];
            let hot = c.zone(r, Action::Slot(s));
            let valid = matches!(h.drag,Some((Action::Item(i),_))if i.slot()==Some(s));
            c.rect(r, if valid { 0xff2b4543 } else { 0xff100f14 });
            c.border(r, if hot || valid { SILVER } else { RIM });
            c.border([x + 3, y + 3, 48, 48], EDGE);
            if let Some(i) = b.get(s) {
                c.emblem(i.icon(), [x + 6, y + 5, 42, 44], 1.22, SILVER);
                if let Some(p) = b.displayed(i) {
                    if !hot && !valid {
                        c.border(r, p.quality.colour());
                    }
                    p.stamp(c, r);
                }
                self.item_tip(c, r, i);
            } else {
                let ghost = [
                    Item::Helm,
                    Item::Amulet,
                    Item::Mail,
                    Item::Gloves,
                    Item::Sword,
                    Item::Shield,
                    Item::Bow,
                    Item::Ring,
                    Item::Boots,
                ][k];
                c.icon(ghost.icon(), [x + 9, y + 8, 36, 38], 0.42);
                c.tooltip(r, s.name(), vec!["Empty slot".into()]);
            }
            c.center(
                x + 27,
                y + 68,
                s.name(),
                if valid { MINT } else { DIM },
                SMALL,
            );
        }
        let weapon = if b.ranged {
            b.get(Slot::Ranged).map_or("Unarmed", Item::name)
        } else if b.sheathed {
            "Unarmed"
        } else {
            b.get(Slot::Main).map_or("Unarmed", Item::name)
        };
        let strike = if b.ranged {
            b.gun().map_or(Attack::Shot, |g| g.shot(FireMode::Single))
        } else {
            Attack::Strike
        };
        c.center(
            461,
            574,
            &format!(
                "{weapon}    /    {}d10    /    {} {}",
                Self::untargeted(f, strike).attack_pool(strike),
                strike.base_damage(f),
                strike.damage_type(f).label()
            ),
            IVORY,
            BODY,
        );
        c.txt(691, 138, "Inventory", SILVER, TITLE);
        if let Some((icon, name, tip)) = self.campaign.journey.story.quest_object() {
            c.icon(icon, [825, 111, 30, 31], 1.2);
            c.txt(858, 136, name, AMBER, BODY);
            c.tooltip([820, 110, 232, 34], "Quest item", vec![tip.into()]);
        }
        c.icon(Item::Gold.icon(), [1060, 116, 29, 25], 1.1);
        c.right(1166, 136, &b.wealth().to_string(), SILVER, DISPLAY);
        let search = [692, 154, 276, 33];
        c.rect(search, INK);
        c.zone(search, Action::Search);
        c.border(search, if h.searching { SILVER } else { EDGE });
        let query = if h.searching {
            format!("{}|", h.query)
        } else if h.query.is_empty() {
            "Search items".into()
        } else {
            h.query.clone()
        };
        c.txt(
            705,
            176,
            &c.fit(&query, BODY, 251),
            if h.query.is_empty() && !h.searching {
                DIM
            } else {
                IVORY
            },
            BODY,
        );
        c.button(
            [978, 154, 190, 33],
            ["Acquired", "Name", "Weight", "Quantity"][h.sort],
            Action::Sort,
            false,
        );
        for (k, label) in ["All", "Gear", "Consumables", "Supplies"]
            .iter()
            .enumerate()
        {
            c.button(
                [692 + k as i32 * 120, 197, 116, 29],
                label,
                Action::Filter(k),
                h.filter == k,
            );
        }
        let items = self.pack_items();
        let cells = self.pack_cells();
        let (page, pages) = self.pack_page(cells.len());
        for j in 0..Self::PACK {
            let x = 693 + (j % 7) as i32 * 68;
            let y = 241 + (j / 7) as i32 * 62;
            let r = [x, y, 65, 59];
            let Some(&(i, copy)) = cells.get(page * Self::PACK + j) else {
                c.rect(r, 0xff131318);
                c.border(r, 0xff433931);
                c.diamond(x + 32, y + 29, 2, 0xff252327);
                continue;
            };
            let hot = c.zone(r, copy.map_or(Action::Item(i), |m| Action::Copy(i, m)));
            let worn = copy.is_none() && b.in_use(i);
            c.rect(
                r,
                if hot {
                    0xff57412e
                } else if worn {
                    0xff213332
                } else {
                    0xff201c20
                },
            );
            c.border(
                r,
                if hot {
                    IVORY
                } else if worn {
                    MINT
                } else {
                    i.tint()
                },
            );
            c.emblem(i.icon(), [x + 8, y + 5, 49, 47], 1.22, SILVER);
            if let Some(p) = copy.map_or_else(|| b.displayed(i), |m| b.by_mark(m)) {
                if !hot {
                    c.border(r, p.quality.colour());
                }
                p.stamp(c, r);
            }
            if i.slot().is_none() && b.count(i) > 1 {
                let n = b.count(i).to_string();
                let w = c.width(BODY, &n) + 6;
                c.rect([x + 64 - w, y + 40, w, 18], 0xbf070608);
                c.right(x + 61, y + 54, &n, IVORY, BODY);
            }
            if worn {
                c.diamond(x + 8, y + 8, 5, INK);
                c.diamond(x + 8, y + 8, 4, MINT);
            }
            self.item_tip(c, r, i);
        }
        if items.is_empty() {
            c.center(930, 395, "No matching items", DIM, BODY);
        }
        if pages > 1 {
            if page > 0 {
                c.button([692, 558, 33, 34], "<", Action::Scroll(-1), false);
            }
            c.center(755, 581, &format!("{} / {pages}", page + 1), IVORY, BODY);
            if page + 1 < pages {
                c.button([784, 558, 33, 34], ">", Action::Scroll(1), false);
            }
        } else {
            let count = bench::plural(items.len(), "item type");
            c.txt(693, 581, &count, DIM, BODY);
        }
        if f.armor == 0
            && let Some(i) = b.spare_armor()
        {
            let r = [827, 558, 177, 34];
            c.button(r, "Equip armour", Action::Item(i), true);
            c.tooltip(
                r,
                i.name(),
                vec![i.description(self.campaign.double_health).into()],
            );
        }
        c.right(
            1166,
            581,
            &format!("{:.1} / {} kg", b.weight(), self.campaign.capacity() / 10),
            if b.weight_tenths() > self.campaign.capacity() {
                RED
            } else {
                IVORY
            },
            BODY,
        );
        c.line((102, 603), (1176, 603), RIM);
        if let Some((a, _)) = h.drag
            && self.can_drop()
        {
            let item = match a {
                Action::Slot(s) => b.get(s),
                Action::Item(i) | Action::Copy(i, _) => Some(i),
                _ => None,
            };
            if let Some(i) = item {
                let r = [691, 555, 478, 42];
                c.button(r, "Drop on ground", Action::Drop(i), inside(r, c.cursor));
            }
        }
        let hint = if self.phase == Phase::Explore {
            "Armoury for gems and scrolls. Right-click to inspect."
        } else if self.action_free() {
            "Right-click to inspect or drop. Item actions cost one action."
        } else {
            "No action available."
        };
        c.txt(103, 639, hint, SILVER, BODY);
        let msg = c.fit(&self.note, BODY, 510);
        c.right(1175, 639, &msg, DIM, BODY);
    }
    fn story_journal(&self, c: &mut Canvas) {
        let s = &self.campaign;
        let j = &s.journey;
        if let Some(v) = s.vitae() {
            c.txt(119, 158, j.story.quest_name(), SILVER, TITLE);
            c.txt(119, 194, &c.fit(s.objective(), BODY, 469), IVORY, BODY);
            c.txt(119, 255, self.hero().name(), MINT, TITLE);
            c.txt(119, 292, s.identity(), IVORY, BODY);
            c.txt(
                119,
                332,
                &format!(
                    "Humanity {}   /   Conscience {}   /   Self-Control {}",
                    v.humanity, v.conscience, v.control
                ),
                IVORY,
                BODY,
            );
            c.txt(
                119,
                367,
                &format!("Courage {}   /   Willpower {} of 6", v.courage, s.willpower),
                IVORY,
                BODY,
            );
            for (n, (path, name, icon, dots)) in s.discipline_list().into_iter().enumerate() {
                let x = 119 + 239 * (n as i32 % 2);
                let y = 388 + 33 * (n as i32 / 2);
                let r = [x, y, 231, 31];
                c.icon(icon, [x, y, 29, 29], 1.2);
                let font = if c.width(BODY, name) > 171 {
                    SMALL
                } else {
                    BODY
                };
                c.txt(x + 36, y + 22, name, IVORY, font);
                c.right(x + 222, y + 22, &dots.to_string(), AMBER, BODY);
                c.tooltip(r, format!("{name} {dots}"), training::known(path, dots));
            }
            c.txt(119, 615, self.journal_note(), DIM, BODY);
            c.line((612, 130), (612, 622), EDGE);
            c.txt(649, 158, "Blood", SILVER, TITLE);
            c.txt(
                649,
                210,
                &format!(
                    "{} of {}   /   {} per turn",
                    v.pool,
                    v.limits().0,
                    v.limits().1
                ),
                IVORY,
                BODY,
            );
            c.txt(
                649,
                265,
                "Spend one to mend a wound or raise Strength.",
                IVORY,
                BODY,
            );
            c.txt(649, 303, "Only blood can heal you now.", DIM, BODY);
            if j.story.joined {
                c.txt(649, 366, "Coterie", MINT, CAPS);
                c.txt(
                    649,
                    404,
                    "Choose a portrait to change character.",
                    IVORY,
                    BODY,
                );
                c.txt(
                    649,
                    438,
                    "Learn at the sarcophagus in the haven.",
                    DIM,
                    BODY,
                );
                if j.story.departure.ready {
                    c.line((649, 480), (1149, 480), EDGE);
                    c.txt(649, 515, "Prague", SILVER, CAPS);
                    c.txt(
                        649,
                        548,
                        if j.story.departure.abandoned {
                            "Obeyed Ecaterina"
                        } else {
                            "Stood by Anezka"
                        },
                        IVORY,
                        BODY,
                    );
                    c.txt(
                        649,
                        580,
                        if j.story.chantry.prisoners {
                            "Chantry prisoners freed"
                        } else {
                            "Prisoners in the chantry"
                        },
                        DIM,
                        BODY,
                    );
                }
                return;
            }
            c.txt(649, 366, "Ecaterina", MINT, CAPS);
            c.txt(
                649,
                404,
                if v.accepted {
                    "You took one draught from your sire."
                } else {
                    "Her offer is yours to refuse."
                },
                IVORY,
                BODY,
            );
            return;
        }
        c.txt(119, 158, "Prague", SILVER, TITLE);
        c.txt(119, 194, s.objective(), IVORY, BODY);
        let stages = [
            (
                "The night attack",
                "Take up the sword and save Anezka.",
                j.night.defeated.len() == 2,
            ),
            (
                "At the convent",
                match j.oath {
                    Some(true) => "Humanity +1    /    5 XP",
                    Some(false) => "Humanity -1    /    5 XP",
                    None => "Speak to Anezka.",
                },
                j.oath.is_some(),
            ),
            ("Cross Prague", "Old Town    /    East Gate", j.guards),
            (
                "The Silver Mines",
                if j.saint_jude {
                    "Recovered the Amulet of Saint Jude."
                } else {
                    "Descend through the three levels."
                },
                s.done(),
            ),
        ];
        for (i, (name, note, done)) in stages.iter().enumerate() {
            let y = 255 + i as i32 * 83;
            let col = if *done { MINT } else { SILVER };
            c.diamond(128, y - 6, 7, col);
            if !done {
                c.diamond(128, y - 6, 4, INK);
            }
            c.txt(147, y, name, col, TITLE);
            c.txt(147, y + 26, note, DIM, BODY);
        }
        c.line((612, 130), (612, 622), EDGE);
        if s.returning() {
            c.txt(649, 158, "The return to Prague", SILVER, TITLE);
            c.txt(
                649,
                217,
                "Archbishop Geza",
                if j.reported { MINT } else { SILVER },
                CAPS,
            );
            c.txt(
                649,
                245,
                if j.reported {
                    "Report delivered.   +10 XP"
                } else {
                    "Take the road to St. Thomas from Old Town."
                },
                IVORY,
                BODY,
            );
            c.txt(
                649,
                307,
                "The convent",
                if j.watch.reunion { MINT } else { SILVER },
                CAPS,
            );
            c.txt(
                649,
                335,
                if j.watch.reunion {
                    "Reunited with Anezka.   +15 XP"
                } else {
                    "Visit Anezka after speaking with Geza."
                },
                IVORY,
                BODY,
            );
            if j.watch.sworn {
                c.txt(
                    649,
                    397,
                    "The night watch",
                    if j.watch.heard { MINT } else { SILVER },
                    CAPS,
                );
                c.txt(
                    649,
                    425,
                    &format!(
                        "Old Town    /    {} of 5 threats defeated",
                        j.watch.street.defeated.len()
                    ),
                    IVORY,
                    BODY,
                );
                if j.watch.heard {
                    c.txt(
                        649,
                        487,
                        "The sisters",
                        if j.watch.rescued() { MINT } else { SILVER },
                        CAPS,
                    );
                    c.txt(
                        649,
                        515,
                        &if j.watch.rescued() {
                            "The sisters are safe.   +30 XP".to_owned()
                        } else {
                            format!(
                                "Convent    /    {} of 3 attackers defeated",
                                j.watch.convent.defeated.len()
                            )
                        },
                        IVORY,
                        BODY,
                    );
                    if j.watch.locket {
                        c.txt(649, 555, "Anezka’s locket    /    +5 XP", MINT, BODY);
                    }
                }
            }
        } else {
            c.txt(649, 158, "Before the descent", SILVER, TITLE);
            for (i, (name, note)) in [
                ("Old Town", "Find Jiri at the smithy and trade for armor."),
                (
                    "Four Stags Inn",
                    if j.inn {
                        "The innkeeper gave you an elixir."
                    } else {
                        "Speak to the innkeeper."
                    },
                ),
                (
                    "Golden Lane",
                    if j.unorna {
                        "Return to Unorna for remedies."
                    } else if j.golden {
                        "Jiri mentioned Unorna. Cross Judith Bridge."
                    } else {
                        "Cross Judith Bridge to reach the apothecary."
                    },
                ),
                ("Convent", "Come back to Anezka if you are hurt."),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 224 + i as i32 * 83;
                c.txt(649, y, name, SILVER, CAPS);
                c.txt(649, y + 27, note, IVORY, BODY);
            }
        }
        c.button(
            [119, 573, 205, 40],
            "Open map",
            Action::Open(Panel::Map),
            false,
        );
        if self.phase == Phase::Explore {
            c.button([341, 573, 216, 40], "Follow objective", Action::Route, true);
        }
        c.button(
            [649, 573, 280, 40],
            &format!("Training    /    {} XP", s.available_xp()),
            Action::Open(Panel::Training),
            false,
        );
    }
    fn journal(&self, c: &mut Canvas) {
        if self.campaign.city() {
            self.story_journal(c);
            return;
        }
        c.txt(119, 158, "The Silver Mines", SILVER, TITLE);
        c.button(
            [360, 132, 226, 35],
            &format!("Training   /   {} XP", self.campaign.available_xp()),
            Action::Open(Panel::Training),
            false,
        );
        c.txt(119, 193, self.campaign.objective(), IVORY, BODY);
        if self.campaign.loot_seed != 0 {
            c.txt(
                119,
                466,
                &format!(
                    "{} / 12 teal finds    /    Hands, neck and ring",
                    self.campaign.finds()
                ),
                MINT,
                BODY,
            );
        }
        let names = ["I    Upper galleries", "II   Waterwheel", "III  The crypt"];
        for (k, f) in self.campaign.floors.iter().enumerate() {
            let y = 236 + k as i32 * 92;
            c.diamond(
                126,
                y - 5,
                6,
                if f.defeated.len() == campaign::ROSTER[k] {
                    MINT
                } else {
                    SILVER
                },
            );
            c.txt(146, y, names[k], SILVER, TITLE);
            c.txt(
                146,
                y + 29,
                &format!(
                    "{} / {} defeated     {} fights     {} caches and finds",
                    f.defeated.len(),
                    campaign::ROSTER[k],
                    f.fights,
                    f.opened.len()
                ),
                DIM,
                BODY,
            );
        }
        c.txt(
            119,
            504,
            if self.campaign.lever {
                "The wheel is turning. The west crossing is open."
            } else {
                "Find the lever near the waterwheel on level II."
            },
            IVORY,
            BODY,
        );
        c.txt(
            119,
            544,
            match self.campaign.journey.oath {
                Some(true) => "Prague    /    Humanity +1",
                Some(false) => "Prague    /    Humanity -1",
                None => "Silver Mines III",
            },
            SILVER,
            TITLE,
        );
        c.txt(
            119,
            573,
            "Search the chest by the crypt entrance for a blessed blade.",
            DIM,
            BODY,
        );
        c.txt(
            119,
            599,
            "Use holy water or stake Ahzra through the heart.",
            DIM,
            BODY,
        );
        c.line((612, 130), (612, 622), EDGE);
        c.txt(649, 158, "Dark Ages    /    Combat", SILVER, TITLE);
        for (k, s) in [
            "Roll Dexterity + Wits + Celerity + 1d10 each round.",
            "Use Combine before acting. Follow-ups resolve last.",
            "Roll d10s against the difficulty. Each 1 cancels a hit.",
            "Net attack successes add dice to the damage roll.",
            "Lethal damage is reduced by armour. Heavy blows can break it.",
            "Each further defense in a round rolls one less die.",
            "A superior parry can wound an unarmed attacker.",
            if self.campaign.double_health {
                "At fourteen wounds Christof falls. Then try again."
            } else {
                "At seven wounds Christof falls. Then try again."
            },
        ]
        .iter()
        .enumerate()
        {
            c.txt(649, 196 + k as i32 * 26, s, IVORY, BODY);
        }
        c.txt(649, 424, "Controls", SILVER, TITLE);
        let key = |a| self.keys.hint(a);
        for (k, s) in [
            format!(
                "{}   Scout     {}   Supplies     {}   Interact     {}   Examine",
                key(Bind::Slot9),
                key(Bind::Supplies),
                key(Bind::Slot12),
                key(Bind::Examine)
            ),
            format!(
                "{}   Strike     {}   Bow     {}   Parry     {}   Dodge     {}   Heal",
                key(Bind::Slot1),
                key(Bind::Slot4),
                key(Bind::Slot7),
                key(Bind::Slot8),
                key(Bind::Slot11)
            ),
            format!(
                "{}   Maneuvers     {}   Defense      {}   End turn",
                key(Bind::Skills),
                key(Bind::Reactions),
                key(Bind::End)
            ),
            format!(
                "{}   Explore in turns      {}   Hide      {}   Full run",
                key(Bind::Step),
                key(Bind::Sneak),
                key(Bind::Run)
            ),
            format!(
                "{}   Inventory      {}   Map     {}   Willpower     {}   Camera",
                key(Bind::Inventory),
                key(Bind::Map),
                key(Bind::Resolve),
                key(Bind::Camera)
            ),
        ]
        .into_iter()
        .enumerate()
        {
            c.txt(649, 456 + k as i32 * 26, &c.fit(&s, BODY, 515), DIM, BODY);
        }
        c.button(
            [648, 584, 513, 43],
            "View and change all keybindings",
            Action::Open(Panel::Keys),
            false,
        );
    }
    /// Item types on one page of the pack.
    const PACK: usize = 35;
    /// The pack as it is searched, filtered and sorted.
    fn pack_items(&self) -> Vec<Item> {
        let (b, h) = (&self.campaign.bag, &self.hud);
        let query = h.query.to_ascii_lowercase();
        let mut items: Vec<_> = b
            .order
            .iter()
            .copied()
            .filter(|i| {
                (h.filter == 0 || i.category() == h.filter)
                    && (i.name().to_ascii_lowercase().contains(&query)
                        || i.trade().is_some()
                            && (i.note().to_ascii_lowercase().contains(&query)
                                || i.slot().is_some_and(|s| {
                                    s.name().to_ascii_lowercase().contains(&query)
                                })
                                || query == "teal"))
            })
            .collect();
        match h.sort {
            1 => items.sort_by_key(|i| i.name()),
            2 => items.sort_by_key(|i| std::cmp::Reverse(i.weight() as u32 * b.count(*i) as u32)),
            3 => items.sort_by_key(|&i| std::cmp::Reverse(b.count(i))),
            _ => {}
        }
        items
    }
    /// The cells of the pack: one for each stack, but one for every piece of
    /// gear. The first piece of a kind has no mark and is the one shown.
    fn pack_cells(&self) -> Vec<(Item, Option<u64>)> {
        let mut cells = vec![];
        for i in self.pack_items() {
            let copies = self.campaign.bag.cells(i);
            if copies.is_empty() {
                cells.push((i, None));
            }
            for (n, mark) in copies.into_iter().enumerate() {
                cells.push((i, (n > 0).then_some(mark)));
            }
        }
        cells
    }
    /// The page shown and the number of pages.
    fn pack_page(&self, items: usize) -> (usize, usize) {
        let pages = items.div_ceil(Self::PACK);
        (
            (self.hud.scroll.max(0) as usize).min(pages.saturating_sub(1)),
            pages,
        )
    }
    pub(super) fn turn_pack(&mut self, by: i32) {
        let (page, pages) = self.pack_page(self.pack_cells().len());
        self.hud.scroll = (page as i32)
            .saturating_add(by)
            .clamp(0, pages.max(1) as i32 - 1);
    }
    /// Any fallen member of the party ends the fight. Say whose fall it was.
    pub(super) fn defeat(&self) -> String {
        if let Some(i) = self.lost_soul() {
            return format!("{} is lost to the Beast", self.units[i].name());
        }
        let fallen = self.units[..self.team()]
            .iter()
            .find(|u| !u.alive())
            .unwrap_or(self.hero());
        format!("{} has fallen", fallen.name())
    }
    /// The line below the Disciplines in the journal.
    pub(super) fn journal_note(&self) -> &'static str {
        let s = &self.campaign;
        match s.party.lead {
            Person::Serena => "Companion   /   Cappadocian",
            Person::Erik => "Companion   /   Gangrel",
            Person::Wilhem | Person::Pink => "Companion   /   Brujah",
            Person::Lily if s.obfuscate() => "Auspex   /   Silence of Death",
            Person::Lily => "Companion   /   Toreador",
            Person::Samuel => "Obfuscate   /   Silence of Death",
            _ if s.necromancer() => "Necromancy   /   Shambling Hordes",
            _ if s.journey.oath == Some(true) => "Anezka’s oath   /   Humanity +1",
            _ => "Anezka’s oath   /   Humanity -1",
        }
    }
    pub(super) fn result(&self, c: &mut Canvas) {
        let win = self.panel == Panel::Victory;
        c.zone(c.whole(), Action::Block);
        c.panel([353, 178, 574, 363]);
        let name = if win {
            "The mines are free".to_owned()
        } else {
            self.defeat()
        };
        c.center(640, 239, &name, if win { SILVER } else { RED }, TITLE);
        let s = if win {
            if self.campaign.staked {
                "Ahzra lies paralysed by your stake."
            } else {
                "You defeated Ahzra in the crypt."
            }
        } else if self.campaign.vitae().is_some() {
            "Retry from your last checkpoint."
        } else {
            "The crusader has no health remaining."
        };
        c.center(640, 284, s, IVORY, BODY);
        c.center(
            640,
            329,
            &if self.campaign.city() {
                let s = &self.campaign;
                format!(
                    "{}     /     {} XP     /     {} {}",
                    s.region(),
                    s.xp(),
                    s.bag.wealth(),
                    s.currency()
                )
            } else {
                format!(
                    "{} / 59 defeated     /     {} rounds     /     {} silver",
                    self.campaign.total(),
                    self.campaign.rounds,
                    self.campaign.bag.wealth()
                )
            },
            DIM,
            BODY,
        );
        if win {
            c.center(
                640,
                359,
                &format!(
                    "{} XP earned     /     {} XP available",
                    self.campaign.xp(),
                    self.campaign.available_xp()
                ),
                MINT,
                BODY,
            );
        } else {
            let gear = &self.checkpoint.bag;
            let line = if gear.get(Slot::Body).is_some() {
                "Check your armour and shield before trying again.".into()
            } else if let Some(i) = gear.spare_armor() {
                format!("No armour equipped. {} in your pack.", i.name())
            } else {
                "No body armour. Look for protection or supplies before fighting.".into()
            };
            c.center(640, 359, &c.fit(&line, BODY, 532), SILVER, BODY);
        }
        let retry = format!("Retry encounter    [{}]", self.keys.name(Bind::Proceed));
        c.button(
            [444, 379, 392, 44],
            if win && self.campaign.returning() {
                "Return to Prague"
            } else if win {
                "Keep exploring"
            } else {
                &retry
            },
            if win && self.campaign.returning() {
                Action::Route
            } else if win {
                Action::Close
            } else {
                Action::Restart
            },
            true,
        );
        if !win {
            c.button(
                [444, 436, 392, 40],
                "Retry and open equipment",
                Action::Prepare,
                false,
            );
        }
        c.button(
            [444, if win { 436 } else { 483 }, 392, 38],
            "Menu",
            Action::Open(Panel::Menu),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use party::Partner;

    /// Christof in control, his companions beside him.
    fn company(others: Vec<Partner>) -> Gate {
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.party.others = others;
        let mut g = Gate::new(1, c, None);
        for i in 0..=g.campaign.party.others.len() {
            let own = g.campaign.sheet(i);
            let mut u = Unit::new(i as i32 + 1, i, Kind::Christof, [0.; 3], 0);
            u.person = Some(own.party.lead);
            u.f = Gate::equipped_fighter(&own, 0);
            g.units.push(u);
        }
        g
    }
    fn shown(g: &Gate, label: &str) -> Option<u8> {
        let rows = g.inventory_rows();
        rows.iter().find(|r| r.0 == label).map(|r| r.1)
    }

    #[test]
    fn the_inventory_shows_the_strength_of_whoever_is_in_control() {
        let mut g = company(Partner::cast(false));
        let mut seen = vec![];
        for p in [Person::Wilhem, Person::Serena, Person::Erik] {
            seen.push((g.campaign.party.lead, shown(&g, "Strength")));
            let i = g.campaign.party.index(p).unwrap();
            g.take_control(i);
        }
        seen.push((g.campaign.party.lead, shown(&g, "Strength")));
        assert_eq!(
            seen,
            [
                (Person::Christof, Some(3)),
                (Person::Wilhem, Some(4)),
                (Person::Serena, Some(2)),
                (Person::Erik, Some(4)),
            ]
        );
    }

    #[test]
    fn the_inventory_counts_trained_strength_and_blood_strength() {
        let mut g = company(vec![]);
        let c = &mut g.campaign;
        let lesson = serde_json::json!({ "slot": 5, "from": 3, "chapter": 0 });
        c.study.push(serde_json::from_value(lesson).unwrap());
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        assert_eq!(shown(&g, "Strength"), Some(4));
        g.campaign.journey.vitae.as_mut().unwrap().strength = 2;
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        assert_eq!(shown(&g, "Strength"), Some(6));
    }

    #[test]
    fn the_inventory_names_the_clan_and_generation_of_whoever_is_in_control() {
        let mut g = company(Partner::cast(true));
        let lines = |g: &Gate| g.campaign.lineage().collect::<Vec<_>>();
        assert_eq!(lines(&g), ["Brujah", "9th generation"]);
        for (p, clan, generation) in [
            (Person::Pink, "Brujah", "8th generation"),
            (Person::Lily, "Toreador", "9th generation"),
            (Person::Samuel, "Nosferatu", "10th generation"),
        ] {
            let i = g.campaign.party.index(p).unwrap();
            g.take_control(i);
            assert_eq!(lines(&g), [clan, generation]);
        }
        assert_eq!(
            Campaign::default().lineage().collect::<Vec<_>>(),
            ["Human crusader"]
        );
    }

    #[test]
    fn the_inventory_shows_firearms_in_the_modern_part() {
        let mut g = company(Partner::cast(true));
        let i = g.campaign.party.index(Person::Pink).unwrap();
        g.take_control(i);
        let f = &mut g.units[HERO].f;
        (f.archery, f.mods.firearms) = (1, 4);
        assert_eq!(shown(&g, "Archery"), Some(1));
        assert_eq!(shown(&g, "Firearms"), None);

        // The sealed medieval belongings mark the modern part.
        let sealed = serde_json::json!({
            "version": 1,
            "companions": [],
            "pack": inventory::Bag::empty(),
            "stash": vec![0; Item::ALL.len()],
            "first": true,
        });
        g.campaign.journey.story.legacy = serde_json::from_value(sealed).unwrap();
        assert_eq!(shown(&g, "Firearms"), Some(4));
        assert_eq!(shown(&g, "Archery"), None);

        // A bow in the hand is still a bow.
        g.campaign.bag.clear_slot(Slot::Ranged);
        g.campaign.bag.add(Item::Bow, 1);
        assert!(g.campaign.bag.equip(Item::Bow));
        assert_eq!(shown(&g, "Archery"), Some(1));
        assert_eq!(shown(&g, "Firearms"), None);
    }

    #[test]
    fn the_defeat_names_whoever_fell() {
        for p in [
            Person::Christof,
            Person::Wilhem,
            Person::Serena,
            Person::Erik,
        ] {
            let mut g = company(Partner::cast(false));
            let i = g.campaign.party.index(p).unwrap();
            let u = &mut g.units[i];
            u.f.wounds = u.f.health();
            assert_eq!(g.defeat(), format!("{} has fallen", p.name()));
        }
    }

    #[test]
    fn the_journal_names_the_clan_or_gift_of_every_companion() {
        for (modern, p, note) in [
            (false, Person::Wilhem, "Companion   /   Brujah"),
            (false, Person::Serena, "Companion   /   Cappadocian"),
            (false, Person::Erik, "Companion   /   Gangrel"),
            (true, Person::Pink, "Companion   /   Brujah"),
            (true, Person::Lily, "Companion   /   Toreador"),
            (true, Person::Samuel, "Obfuscate   /   Silence of Death"),
        ] {
            let mut g = company(Partner::cast(modern));
            let i = g.campaign.party.index(p).unwrap();
            g.take_control(i);
            assert_eq!(g.journal_note(), note, "{p:?}");
        }
    }

    #[test]
    fn a_single_click_turns_back_from_the_last_page_of_the_pack() {
        let mut g = company(vec![]);
        let h = Handle(crate::live::Live::new(Default::default()));
        g.panel = Panel::Inventory;
        g.campaign.bag = inventory::Bag::empty();
        for &i in &Item::ALL[..66] {
            g.campaign.bag.add(i, 1);
        }
        for _ in 0..5 {
            g.act(&h, Action::Scroll(1));
        }
        assert_eq!(g.hud.scroll, 1, "there are two pages");
        g.act(&h, Action::Scroll(-1));
        assert_eq!(g.hud.scroll, 0);
    }
}
