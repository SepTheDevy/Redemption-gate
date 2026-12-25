//! Display what the current attacker is actually about to do. The normal
//! tray below this strip keeps its exact page and slot positions.
use super::*;

pub(in crate::gate) const RESPONSE_H: i32 = 86;

impl Gate {
    pub(in crate::gate) fn incoming_name(&self) -> &'static str {
        let k = self.maneuver();
        dice::attack_name(k, self.units[self.current()].attack_weapon())
    }
    pub(in crate::gate) fn response_title(&self) -> String {
        let u = &self.units[self.current()];
        format!(
            "{}  /  {}  /  {}",
            u.name(),
            self.incoming_name(),
            self.hero().name()
        )
    }

    pub(in crate::gate) fn threat_roll(&self) -> String {
        let k = self.maneuver();
        let f = self.offense(self.current(), k, HERO);
        format!(
            "{} dice   /   {}+ to hit",
            f.attack_pool(k),
            k.difficulty(f, self.profile(HERO))
        )
    }

    /// The part of the answer strip that names the incoming attack and shows its roll.
    pub(in crate::gate) fn incoming_area(&self) -> Box2 {
        [107, self.dock_top() + 9, 258, 68]
    }

    pub(in crate::gate) fn defense_bar(&self, c: &mut Canvas) {
        let y = self.dock_top();
        let dock = [95, y, 1090, RESPONSE_H];
        c.zone(dock, Action::Block);
        c.panel(dock);
        let who = self.current();
        let foe = &self.units[who];
        let k = self.maneuver();
        let attacker = self.offense(who, k, HERO);
        let mut hero = self.profile(HERO);
        self.charm_protection(HERO, k.ranged(), &mut hero);
        let soak = k.soak_pool(attacker, hero);
        let damage = k.enchanted_damage(attacker, hero, 1).label();
        let move_name = self.incoming_name();
        let risk = match k {
            Attack::Tackle => "Knockdown",
            Attack::Great => "Heavy hit",
            Attack::Head => "Head wound",
            Attack::Clinch => "Grapple",
            Attack::Bite => "Bite while held",
            _ => damage,
        };
        let portrait = [113, y + 15, 56, 56];
        c.rect(self.incoming_area(), 0x7d470e21);
        c.bust(foe.portrait(), portrait, false);
        c.border(portrait, RUBY);
        c.disc(116, y + 18, 11, INK);
        c.ring(116, y + 18, 11, RED);
        c.center(116, y + 22, &foe.score.to_string(), IVORY, SMALL);
        c.txt(180, y + 29, &c.fit(foe.name(), TITLE, 179), IVORY, TITLE);
        let firing = k.fire().is_some();
        let desc = if let Some(s) = k.fire() {
            format!(
                "{} / {:.1} m",
                if s.mode == FireMode::Burst {
                    "Burst"
                } else {
                    "Shot"
                },
                self.range(who) / METRE
            )
        } else {
            format!("{move_name}   /   {risk}")
        };
        c.txt(180, y + 48, &c.fit(&desc, BODY, 179), RED, BODY);
        for dy in [-1, 1] {
            c.line((181, y + 62 + dy * 4), (186, y + 62), SILVER);
        }
        let victim = if firing {
            format!("{} / {damage}", self.hero().name())
        } else {
            self.hero().name().into()
        };
        c.txt(193, y + 67, &c.fit(&victim, BODY, 166), SILVER, BODY);
        let attack_box = self.incoming_area();
        if inside(attack_box, c.cursor) {
            let mut lines = vec![self.threat_roll()];
            lines.extend(dice::ward_note(hero));
            if self.hud.labels {
                if k.damage_pool(attacker, 1) > 0 {
                    lines.push(format!(
                        "On one hit   {}   /   {soak}d soak",
                        dice::one_hit(k, attacker, hero)
                    ));
                }
                lines.push(
                    match k {
                        Attack::Tackle => "Both test balance or fall.",
                        Attack::Great => "No defense for the attacker this round.",
                        Attack::Head => "Only a helmet protects this location.",
                        Attack::Clinch => "A hit can trap you in a grapple.",
                        Attack::Bite => "You can be bitten while held.",
                        _ => "Each defense success cancels one hit.",
                    }
                    .into(),
                );
            }
            c.tooltip(attack_box, self.response_title(), lines);
        }

        let parry = Defense::Parry(0);
        let dodge = Defense::Dodge(0);
        let block = Defense::Block(0);
        let alt = if self.can_guard(parry, 0) {
            parry
        } else {
            dodge
        };
        let strike = self.primary();
        let pair = Plan::Pair(alt, strike);
        let other = if alt == parry && self.can_plan(Plan::Pair(parry, Attack::Riposte)) {
            Plan::Pair(parry, Attack::Riposte)
        } else if alt == dodge {
            Plan::Pair(block, strike)
        } else {
            Plan::Pair(dodge, strike)
        };
        // Full defenses and split actions use the same commands as their tray icons.
        let replace = self
            .rules
            .opening
            .map(|(_, k)| format!("Defend instead of {}", k.label()));
        let full = replace.as_deref().unwrap_or("Full turn");
        let split = if replace.is_some() {
            "Replace with split turn"
        } else {
            "Split turn"
        };
        for (x, w, label, colour) in [
            (375, 287, full, MINT),
            (671, 287, split, AMBER),
            (967, 104, "Soak only", SILVER),
            (1077, 95, "Custom", SILVER),
        ] {
            let gap = c.width(BODY, label) / 2 + 8;
            let mid = x + w / 2;
            c.line((x, y + 20), (mid - gap, y + 20), EDGE);
            c.line((mid + gap, y + 20), (x + w - 1, y + 20), EDGE);
            c.center(mid, y + 25, label, colour, BODY);
        }
        let choices = [
            (375, 93, Plan::Guard(parry)),
            (472, 93, Plan::Guard(dodge)),
            (569, 93, Plan::Guard(block)),
            (671, 136, pair),
            (811, 147, other),
        ];
        let firearm = [(375, 287, Plan::Guard(dodge)), (671, 287, pair)];
        for &(x, w, p) in if firing { &firearm[..] } else { &choices[..] } {
            let (action, label, colour) = match p {
                Plan::Guard(g) => (
                    Action::Defend(g),
                    if firing {
                        "Dodge / cover or prone".into()
                    } else {
                        Step::Guard(g).label().into()
                    },
                    MINT,
                ),
                Plan::Pair(g, a) => (
                    Action::Plan(p),
                    if a == Attack::Riposte && g == parry {
                        "Riposte".to_owned()
                    } else {
                        format!("{} + {}", Step::Guard(g).label(), a.label().to_lowercase())
                    },
                    AMBER,
                ),
                _ => unreachable!(),
            };
            let ok = self.usable(action);
            let r = [x, y + 32, w, 41];
            let hot = c.zone(r, if ok { action } else { Action::Block });
            c.rect(
                r,
                if !ok {
                    0xff15151d
                } else if hot {
                    0xff4a3441
                } else if colour == MINT {
                    0xff192935
                } else {
                    0xff30242a
                },
            );
            c.border(
                r,
                if !ok {
                    EDGE
                } else if hot {
                    IVORY
                } else {
                    colour
                },
            );
            c.emblem(
                bar::plan_icon(p, Item::Sword),
                [x + 1, y + 35, 33, 35],
                if ok { 1.20 } else { 0.52 },
                colour,
            );
            let size = if c.width(BODY, &label) <= w - 39 {
                BODY
            } else {
                SMALL
            };
            c.txt(
                x + 35,
                y + 57,
                &c.fit(&label, size, w - 38),
                if ok { IVORY } else { DIM },
                size,
            );
            if hot {
                let lines = if ok {
                    self.hint(action)
                } else {
                    vec![self.plan_reason(p).into()]
                };
                c.tooltip(r, label, lines);
            }
        }
        let keep = [967, y + 32, 104, 41];
        let caption = if replace.is_some() {
            "Keep attack"
        } else {
            "Keep turn"
        };
        c.button(keep, caption, Action::End, false);
        let mut lines = vec![format!("No defense   /   {soak}d soak")];
        if let Some((to, k)) = self.rules.opening {
            lines.push(format!("{} → {}", k.label(), self.units[to].name()));
        }
        c.tooltip(keep, caption, lines);
        self.plan_button(c, [1077, y + 32, 95, 41]);
    }
}
