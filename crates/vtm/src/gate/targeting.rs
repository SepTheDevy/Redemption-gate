//! An attack is a choice of delivery, location and optional armour gap.
//! Opening or editing the preview is free. Only confirmation spends an action.
use super::{canvas::*, *};
mod model;
pub(super) use model::{AREA, BodyMap, bust, risen, speaker};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    World,
    Planner,
    Maneuvers(usize),
}
impl Origin {
    pub(super) fn panel(self) -> Panel {
        match self {
            Self::World => Panel::World,
            Self::Planner => Panel::Planner,
            Self::Maneuvers(page) => Panel::Maneuvers(page),
        }
    }
}

impl Gate {
    pub(super) fn aim_at(&mut self, to: usize, k: Attack, origin: Origin) -> bool {
        if self.rules.extra.is_some()
            || (!matches!(k, Attack::Strike | Attack::Shot | Attack::Throw) && k.fire().is_none())
            || !self
                .units
                .get(to)
                .is_some_and(|foe| to != HERO && foe.alive())
            || origin != Origin::Planner && !self.possible(k, to)
        {
            return false;
        }
        self.hud.pinned = None;
        if origin == Origin::World {
            self.armed = None;
        }
        self.hud.views.body_map.yaw = match self.units[to].kind {
            Kind::Rat
            | Kind::Leader
            | Kind::Resident(
                Resident::Hellhound
                | Resident::Wolf
                | Resident::Alligator
                | Resident::Viper
                | Resident::Cobra,
            ) => -55.,
            Kind::WarGhoul
            | Kind::Resident(Resident::WarBeast | Resident::Vozhd | Resident::Zulo) => 26.,
            _ => -16.,
        };
        self.panel = Panel::Targeting(to, k, origin);
        true
    }

    pub(super) fn target_choice(&self, i: usize) -> Option<(Attack, bool)> {
        let Panel::Targeting(to, k, origin) = self.panel else {
            return None;
        };
        if origin == Origin::Planner || i < self.team() || i >= self.units.len() {
            return None;
        }
        let (mode, part, gap) = k.aimed()?;
        // On the new screen a click on somebody else only turns the aim there.
        let plain = part == Location::Body && !gap && !k.spray();
        let switching = to != i && (self.new_screen() || !plain);
        // Keep a called shot when switching foes, but recheck their protection.
        // Show the changed location and odds before the second click commits.
        let aimed = Attack::called(mode, part, gap && part.armor_rating(self.profile(i)) > 0);
        self.possible(aimed, i).then_some((aimed, switching))
    }

    pub(super) fn attack_at(&mut self, h: &Handle, i: usize) {
        let Panel::Targeting(to, k, origin) = self.panel else {
            return;
        };
        let own = self.new_screen() && origin == Origin::World;
        let Some((aimed, switching)) = self.target_choice(i) else {
            // Nothing happens in silence.
            if own {
                let why = if to == i {
                    self.strike_reason(k, i)
                } else {
                    None
                };
                let usual = || self.plan_reason(Plan::Single(k)).into();
                self.note = why.unwrap_or_else(usual);
                self.hear_no();
            }
            return;
        };
        if switching {
            let mode = aimed.aimed().unwrap().0;
            if self.aim_at(i, Attack::called(mode, Location::Body, false), origin) {
                self.adjust_target(h, Action::AimPart(aimed));
            }
        } else if own {
            self.strike_at(h, i, aimed);
        } else {
            self.panel = Panel::Targeting(i, aimed, origin);
            self.adjust_target(h, Action::ConfirmAttack);
        }
    }

    pub(super) fn cycle_aim(&mut self, forward: bool) {
        let Panel::Targeting(i, k, origin) = self.panel else {
            return;
        };
        if origin == Origin::Planner {
            return;
        }
        let Some((mode, _, _)) = k.aimed() else {
            return;
        };
        let n = self.units.len();
        if let Some((j, aimed)) = (1..n).find_map(|delta| {
            let j = if forward {
                (i + delta) % n
            } else {
                (i + n - delta) % n
            };
            self.target_choice(j).map(|(attack, _)| (j, attack))
        }) && self.aim_at(j, Attack::called(mode, Location::Body, false), origin)
        {
            self.panel = Panel::Targeting(j, aimed, origin);
        }
    }

    pub(super) fn location_hint(&self, k: Attack, detail: bool) -> Vec<String> {
        let Panel::Targeting(i, _, origin) = self.panel else {
            return vec![];
        };
        self.hit_glance(k, Some(i), self.aiming_profile(k, i, origin), detail)
    }

    pub(super) fn adjust_target(&mut self, h: &Handle, cmd: Action) {
        let Panel::Targeting(i, current, origin) = self.panel else {
            return;
        };
        let Some((mode, zone, by)) = current.aimed() else {
            return;
        };
        self.hud.pinned = None;
        if current.spray() && cmd != Action::ConfirmAttack {
            return;
        }
        match cmd {
            Action::AimPart(k) if k.aimed().is_some_and(|(v, _, _)| v == mode) => {
                self.panel = Panel::Targeting(i, k, origin);
            }
            Action::AimGap if current.protected(self.profile(i)) => {
                self.panel = Panel::Targeting(i, Attack::called(mode, zone, !by), origin);
            }
            Action::ConfirmAttack => {
                if origin == Origin::Planner {
                    self.panel = Panel::Planner;
                    self.draft.add_attack(current, i);
                } else if self.ready() && self.possible(current, i) {
                    self.panel = Panel::World;
                    self.armed = None;
                    if self.phase == Phase::Explore {
                        self.open_attack(h, i, current);
                    } else {
                        self.target = Some(i);
                        self.attack(h, current);
                    }
                } else {
                    self.note = self.plan_reason(Plan::Single(current)).into();
                }
            }
            _ => {}
        }
    }

    pub(super) fn turn_preview(&mut self, angle: f32) {
        let yaw = if matches!(self.panel, Panel::Targeting(..)) {
            &mut self.hud.views.body_map.yaw
        } else {
            &mut self.hud.yaw
        };
        *yaw = (*yaw + angle).rem_euclid(360.);
    }

    pub(super) fn targeting_key(&mut self, h: &Handle, key: Dik) -> bool {
        let Panel::Targeting(i, k, _) = self.panel else {
            return false;
        };
        let Some((mode, part, by)) = k.aimed() else {
            return false;
        };
        let idx = Location::ALL
            .iter()
            .position(|&loc| loc == part)
            .unwrap_or_default();
        let loc = match key {
            Dik::UP => (idx + 6) % 7,
            Dik::DOWN => (idx + 1) % 7,
            Dik::RIGHT | Dik::LEFT => {
                self.turn_preview(if key == Dik::LEFT { -20. } else { 20. });
                return true;
            }
            Dik::G => {
                self.adjust_target(h, Action::AimGap);
                return true;
            }
            _ if (Dik::KEY1.0..=Dik::KEY7.0).contains(&key.0) => (key.0 - Dik::KEY1.0) as usize,
            _ => return false,
        };
        let spot = Location::ALL[loc];
        let k = Attack::called(mode, spot, by && spot.armor_rating(self.profile(i)) > 0);
        self.adjust_target(h, Action::AimPart(k));
        true
    }

    fn aiming_profile(&self, k: Attack, i: usize, origin: Origin) -> Fighter {
        if origin == Origin::Planner
            && let Some((s, j)) = self.draft.with_attack(k, i)
        {
            return self.planned(k, Some(i), self.moment(s, j));
        }
        self.attack_profile(k, i)
    }

    fn aim_warning(&self, k: Attack, i: usize, origin: Origin) -> Option<&'static str> {
        if origin == Origin::Planner {
            let Some((s, _)) = self.draft.with_attack(k, i) else {
                return Some("All four steps are full.");
            };
            return self.series_preview(s).err();
        }
        if !self.possible(k, i) {
            return Some(self.plan_reason(Plan::Single(k)));
        }
        None
    }

    pub(super) fn targeting_panel(&self, c: &mut Canvas, i: usize, k: Attack, origin: Origin) {
        let Some((mode, sel, by)) = k.aimed() else {
            return;
        };
        if k.spray() {
            self.volley_panel(c, i, k);
            return;
        }
        let foe = &self.units[i];
        let victim = self.profile(i);
        let move_name = match mode {
            Delivery::Bow => "Shoot",
            Delivery::Bullet(s) => {
                if s.mode == FireMode::Burst {
                    "Burst"
                } else {
                    "Shoot"
                }
            }
            Delivery::Melee => "Strike",
            Delivery::Throw => "Throw",
        };
        let planner = origin == Origin::Planner;
        let label = |p: Location| match (foe.kind, p) {
            (Kind::Rat | Kind::Leader | Kind::Resident(Resident::Hellhound), Location::Arm) => {
                "Foreleg"
            }
            (Kind::Rat | Kind::Leader | Kind::Resident(Resident::Hellhound), Location::Hand) => {
                "Paw"
            }
            (Kind::Rat | Kind::Leader | Kind::Resident(Resident::Hellhound), Location::Leg) => {
                "Hind leg"
            }
            _ => p.label(),
        };
        let dock = [95, AREA[1] - 9, 1090, 712 - (AREA[1] - 9)];
        c.zone(dock, Action::Block);
        c.panel(dock);
        let show_armor = Location::ALL
            .into_iter()
            .any(|part| part.armor_rating(victim) > 0);
        let row = |j: usize| [343 + 118 * j as i32, 546, 114, 64];
        let row_at = Location::ALL
            .into_iter()
            .enumerate()
            .find(|&(j, _)| inside(row(j), c.cursor))
            .map(|(_, v)| v);
        let hover = self
            .hud
            .views
            .body_map
            .draw(c, mode, sel, by, victim, row_at);
        let lit = hover.unwrap_or(sel);
        let at = |part: Location| Attack::called(mode, part, by && part.armor_rating(victim) > 0);
        let preview = at(lit);
        let f = self.aiming_profile(preview, i, origin);
        let warning = self.aim_warning(k, i, origin);
        let told = self.relic_words(Plan::Single(k), Some(i));
        let turned = self
            .guard_note(HERO, i, k)
            .or(told.first().map(String::as_str));
        let hp = victim.health().saturating_sub(victim.wounds);
        c.txt(344, 532, move_name, SILVER, TITLE);
        c.gem(423, 525, 5);
        c.txt(440, 532, foe.name(), IVORY, TITLE);
        let target = format!(
            "{hp} / {} HP     {:.1} m",
            victim.health(),
            self.range(i) / METRE
        );
        c.txt(643, 531, &target, DIM, BODY);
        let hint = if planner {
            "Add to combination"
        } else if self.phase == Phase::Explore {
            if self.rules.sneaking {
                "Ambush"
            } else {
                "Starts combat"
            }
        } else if mode == Delivery::Melee && self.range(i) > self.reach(HERO) + 0.01 {
            "Move + strike"
        } else {
            "Choose target"
        };
        if let Some(s) = k.fire() {
            let b = &self.campaign.bag;
            let l = b.load(s.gun);
            c.right(
                1162,
                531,
                &format!("{} loaded / {} spare", l.total(), b.count(s.gun.ammo())),
                IVORY,
                BODY,
            );
        } else {
            c.right(1162, 531, hint, IVORY, BODY);
        }
        for (j, part) in Location::ALL.into_iter().enumerate() {
            let aim = at(part);
            let fighter = self.aiming_profile(aim, i, origin);
            let armor = part.armor_rating(victim);
            let r = row(j);
            let [x, y, w, h] = r;
            let selected = part == sel;
            let hot = hover == Some(part);
            let blocked = fighter.mods.step > 0 && aim.difficulty(fighter, victim) >= 10;
            c.zone(r, Action::AimPart(aim));
            c.rect(
                r,
                if selected {
                    0xff481422
                } else if hot {
                    0xff31303b
                } else {
                    0xff14131b
                },
            );
            c.border(
                r,
                if selected || hot {
                    IVORY
                } else if armor > 0 {
                    AMBER
                } else {
                    EDGE
                },
            );
            if selected {
                c.rect([x + 1, y + h - 4, w - 2, 3], RUBY);
            }
            c.txt(x + 8, y + 18, &(j + 1).to_string(), DIM, SMALL);
            c.center(
                x + w / 2 + 4,
                y + if show_armor { 17 } else { 23 },
                label(part),
                IVORY,
                BODY,
            );
            let chance = if blocked {
                "Blocked".into()
            } else {
                format!("{}%", aim.hit_chance(fighter, victim))
            };
            c.center(
                x + w / 2,
                y + if show_armor { 37 } else { 47 },
                &chance,
                if blocked || aim.hit_chance(fighter, victim) < 40 {
                    RED
                } else if aim.hit_chance(fighter, victim) >= 75 {
                    MINT
                } else {
                    IVORY
                },
                DISPLAY,
            );
            if !show_armor {
                continue;
            }
            let coverage = if aim.bypass() {
                "Gap".into()
            } else if armor > 0 && victim.bone_plates {
                format!("Plates {armor}")
            } else if armor > 0 {
                format!("Armour {armor}")
            } else {
                "Exposed".into()
            };
            c.center(
                x + w / 2,
                y + 53,
                &coverage,
                if armor > 0 { AMBER } else { DIM },
                SMALL,
            );
        }
        let rating = preview.armor_rating(victim);
        let bypass = preview.bypass() || f.mods.charm.bypass;
        let exposed = if bypass {
            0
        } else {
            rating.saturating_sub(preview.piercing(f))
        };
        let braced = self.struck(i, preview, Default::default());
        let mut soak = format!("Soak {}d", preview.soak_pool(f, braced));
        let sure = dice::sure_soak(preview, braced);
        if sure > 0 {
            soak.push_str(&format!(" + {sure}"));
        }
        // Use the same colours as the armour tint on the live model.
        let (protection, tone) = if victim.innate_soak > 0 {
            (format!("Innate   {}d", victim.innate_soak), SILVER)
        } else if bypass {
            ("Armour bypassed".into(), MINT)
        } else if rating > 0 && exposed == 0 {
            ("Armour pierced".into(), MINT)
        } else if exposed > 0 {
            (format!("Armour   {exposed}d"), AMBER)
        } else if victim.vampire {
            ("Vampire".into(), RED)
        } else if victim.ghoul {
            ("Ghoul".into(), AMBER)
        } else {
            ("Exposed".into(), MINT)
        };
        let effect = match lit {
            Location::Arm | Location::Hand => "Hinders weapon use",
            Location::Leg => "Hinders dodging",
            Location::Eye => "Can blind",
            Location::Heart if victim.vampire => "A heart hit alone cannot stake",
            Location::Head | Location::Heart => "Extra damage",
            Location::Body => "Standard hit",
        };
        c.icon(
            bar::plan_icon(Plan::Single(preview), Item::Sword),
            [346, 620, 28, 30],
            1.28,
        );
        let kind = preview.enchanted_damage(f, victim, 1).label();
        let dmg = match dice::hit_dice(preview, f, victim) {
            (0, sure) => format!("{sure} {kind}"),
            (n, 0) => format!("{n}d {kind}"),
            (n, sure) => format!("{n}d+{sure} {kind}"),
        };
        c.txt(382, 640, &dmg, IVORY, BODY);
        c.icon("ShieldCrossIcon", [502, 621, 24, 28], 1.12);
        c.txt(534, 640, &format!("{protection}   /   {soak}"), tone, BODY);
        c.right(
            1163,
            640,
            &c.fit(warning.or(turned).unwrap_or(effect), BODY, 357),
            if warning.or(turned).is_some() {
                RED
            } else {
                SILVER
            },
            BODY,
        );
        let [x, y, w, h] = AREA;
        for (u, angle, mark) in [(x + 4, -20, "<"), (x + w - 34, 20, ">")] {
            let r = [u, y + h - 31, 30, 26];
            c.button(r, mark, Action::Rotate(angle), false);
            c.tooltip(
                r,
                "Rotate",
                vec!["Turn the model with the wheel or arrow keys.".into()],
            );
        }
        let gap = [343, 665, 218, 35];
        if k.protected(victim) {
            c.button(
                gap,
                if by {
                    "Bypass on   +2   [G]"
                } else {
                    "Bypass armour   +2   [G]"
                },
                Action::AimGap,
                by,
            );
            c.tooltip(
                gap,
                "Aim at a gap",
                vec![
                    if k.piercing(self.aiming_profile(k, i, origin)) >= k.armor_rating(victim) {
                        "This weapon already pierces the armour here.".into()
                    } else {
                        "Add two difficulty to bypass protection here.".into()
                    },
                ],
            );
        } else {
            c.txt(346, 687, "1-7   Aim", SILVER, BODY);
        }
        c.center(
            689,
            687,
            if lit != sel {
                "Preview"
            } else if k.protected(victim) {
                "1-7   Aim"
            } else {
                "Wheel   Rotate"
            },
            DIM,
            BODY,
        );
        c.button([805, 665, 116, 35], "Back   Esc", Action::Close, false);
        let confirm = format!(
            "{} {}   {}",
            if planner { "Add" } else { move_name },
            label(sel),
            self.keys.hint(Bind::Proceed)
        );
        let button = [928, 665, 237, 35];
        if warning.is_none() {
            c.button(
                button,
                &c.fit(&confirm, BODY, 223),
                Action::ConfirmAttack,
                true,
            );
        } else {
            c.border(button, EDGE);
            c.center(1046, 687, "Unavailable", DIM, BODY);
        }
        if self.hud.labels && hover.is_some() {
            let [x, y, _, _] = c.absolute([694, 509, 0, 0]);
            c.tip = Some(Tooltip {
                source: [x, y, 0, 0],
                title: format!("{}   /   {}", move_name, label(lit)),
                lines: self.location_hint(preview, true),
                badge: Some(bar::plan_icon(Plan::Single(preview), Item::Sword)),
                accent: tone,
                more: None,
                peek: None,
            });
        }
    }
}
