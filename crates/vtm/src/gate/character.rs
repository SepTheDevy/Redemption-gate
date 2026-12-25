//! Solo character and preparation screens.
use super::{canvas::*, *};
use vtm_game::rpg::dark_ages::Damage;

impl Gate {
    pub(super) fn sheet(&self, c: &mut Canvas) {
        let f = self.profile(HERO);
        let b = &self.campaign.bag;
        c.panel([101, 54, 1078, 610]);
        c.txt(
            138,
            106,
            if self.campaign.party.lead == Person::Christof {
                "Christof Romuald"
            } else {
                self.hero().name()
            },
            SILVER,
            DISPLAY,
        );
        c.txt(140, 132, self.campaign.identity(), DIM, SMALL);
        c.right(1077, 103, self.campaign.region(), SILVER, TITLE);
        c.button([1104, 77, 43, 39], "x", Action::Close, false);
        self.model_panel(c);
        for (i, (name, n)) in [
            ("Strength", f.strength),
            ("Dexterity", f.dex),
            ("Stamina", f.stamina),
            ("Wits", f.wits),
            ("Perception", 3),
            ("Melee", f.skill),
            ("Brawl", f.brawl),
            ("Athletics", f.athletics),
            if self.campaign.journey.story.legacy.is_some() && !b.worn(Item::Bow) {
                ("Firearms", f.mods.firearms)
            } else {
                ("Archery", f.archery)
            },
            ("Stealth", 2),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 182 + i as i32 * 34;
            c.txt(140, y, name, IVORY, BODY);
            for k in 0..5 {
                c.diamond(
                    244 + k * 15,
                    y - 5,
                    5,
                    if k < i32::from(n) { SILVER } else { EDGE },
                );
            }
        }
        c.txt(625, 176, "Health", SILVER, TITLE);
        c.right(
            883,
            176,
            f.wound(),
            if f.wounds == 0 { MINT } else { RED },
            BODY,
        );
        let pitch = if f.double_health { 19 } else { 38 };
        for i in 0..i32::from(f.health()) {
            let x = 626 + i * pitch;
            let width = pitch - if f.double_health && i % 2 == 0 { 1 } else { 5 };
            c.rect([x, 193, width, 25], 0xff28191d);
            c.border([x, 193, width, 25], EDGE);
            if i < i32::from(f.wounds) {
                let lethal = i < i32::from(f.wounds.saturating_sub(f.bashing));
                c.center(
                    x + width / 2,
                    211,
                    if lethal { "X" } else { "/" },
                    RED,
                    BODY,
                );
            }
        }
        c.txt(916, 176, "Willpower", SILVER, TITLE);
        c.tooltip(
            [913, 151, 226, 70],
            "Willpower",
            vec![self.campaign.recovery_hint()],
        );
        for i in 0..6 {
            c.diamond(
                929 + 34 * i,
                205,
                10,
                if i < i32::from(self.campaign.willpower) {
                    MINT
                } else {
                    EDGE
                },
            );
        }
        for (k, (label, val)) in [
            ("Initiative", format!("1d10 + {}", f.initiative(0).0)),
            (
                "Movement with an action",
                format!("{:.1} m", self.walk_metres(HERO)),
            ),
            (
                "Bashing / lethal soak",
                format!(
                    "{} / {} dice",
                    f.soak(Damage::Bashing, 0, false),
                    f.soak(Damage::Lethal, 0, false)
                ),
            ),
            (
                "Attack and base damage",
                format!(
                    "{}d10    /    {} dice",
                    Self::untargeted(f, self.primary()).attack_pool(self.primary()),
                    self.primary().damage_pool(f, 0)
                ),
            ),
            (
                "Armour / wound penalties",
                format!("-{}  /  -{}", f.armor_penalty(), f.penalty()),
            ),
            (
                "Action rolls",
                if f.mods.exploding {
                    "Tens roll again    /    Ones cancel"
                } else if f.dex >= 4 {
                    "Footwork    /    Dodge tens count twice"
                } else {
                    "Footwork suppressed by fever"
                }
                .into(),
            ),
            (
                "Condition",
                if self.campaign.infected {
                    "Fever"
                } else if b.weight_tenths() > self.campaign.capacity() {
                    "Overburdened"
                } else {
                    "No afflictions"
                }
                .into(),
            ),
            (
                "Carried weight",
                format!("{:.1} / {} kg", b.weight(), self.campaign.capacity() / 10),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 257 + k as i32 * 35;
            c.txt(625, y, label, DIM, BODY);
            c.right(1134, y, &val, IVORY, BODY);
            c.line((625, y + 10), (1135, y + 10), EDGE);
        }
        c.button(
            [625, 524, 509, 32],
            &format!(
                "Training      /      {} XP available      /      {} XP earned",
                self.campaign.available_xp(),
                self.campaign.xp()
            ),
            Action::Open(Panel::Training),
            false,
        );
        c.line((144, 566), (1136, 566), RIM);
        for (k, (name, p)) in [
            ("Equipment", Panel::Inventory),
            ("Maneuvers", Panel::Maneuvers(0)),
            ("Defense", Panel::Maneuvers(1)),
            ("Storage", Panel::Camp),
        ]
        .into_iter()
        .enumerate()
        {
            c.button(
                [144 + 250 * k as i32, 583, 240, 45],
                name,
                Action::Open(p),
                false,
            );
        }
    }
}
