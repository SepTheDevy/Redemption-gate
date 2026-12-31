//! Replay an expedition by looting containers normally and clicking equipment.
//! No items, XP or attacks are injected into the simulation.
use super::{turns::Maneuver, *};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Build {
    #[default]
    Standard,
    Blade,
    Bow,
}
impl Build {
    pub(super) fn from_args(args: &[String]) -> Self {
        if args.iter().any(|a| a == "--blade-test") {
            Self::Blade
        } else if args.iter().any(|a| a == "--bow-test") {
            Self::Bow
        } else {
            Self::Standard
        }
    }
    pub(super) fn seed(self, fallback: u64) -> u64 {
        match self {
            Self::Blade => 149,
            Self::Bow => 9,
            Self::Standard => fallback,
        }
    }
    fn choice(self) -> [Item; 3] {
        use Item::*;
        match self {
            Self::Blade => [Hewer, Vow, Sentinel],
            Self::Bow => [Kestrel, Hunter, Star],
            Self::Standard => [Gloves, Amulet, Ring],
        }
    }
    pub(super) fn upgrade(self, b: &inventory::Bag) -> Option<Item> {
        use Item::*;
        let [hands, neck, ring] = self.choice();
        let best = |new, old| if b.count(new) > 0 { new } else { old };
        [
            Helm,
            Shield,
            best(hands, Gloves),
            best(neck, Amulet),
            Spear,
            Mail,
            best(ring, Ring),
        ]
        .into_iter()
        .find(|&i| b.count(i) > 0 && !b.worn(i))
    }
    fn example(self) -> Attack {
        match self {
            Self::Blade => Attack::Great,
            Self::Bow => Attack::called(Delivery::Bow, Location::Head, false),
            Self::Standard => Attack::Strike,
        }
    }
}

impl Check {
    pub(super) fn verify_finds(&self, g: &Gate) -> Result<(), String> {
        let c = &g.campaign;
        if c.loot_seed != self.loot_seed || c.finds() != 12 || !self.shots.contains("find") {
            return Err(format!(
                "Loot seed {}. Collected {} of 12 finds.",
                c.loot_seed,
                c.finds()
            ));
        }
        let equipped = self.build.choice();
        let k = self.build.example();
        let dice = g.hero().f.attack_gear(k);
        if self.build != Build::Standard {
            if equipped.iter().any(|&i| !c.bag.worn(i))
                || dice != 2
                || !self.saw_bonus
                || !self.shots.contains("compare-find")
            {
                return Err(format!(
                    "Missing {:?} gear or roll. Expected {equipped:?}, {dice} dice, logged={}",
                    self.build, self.saw_bonus
                ));
            }
            if self.build == Build::Bow
                && (g.hero().f.attack_gear(Attack::Shot) != 1 || !self.shots.contains("bow-head"))
            {
                return Err("North Star must cost a die on ordinary body shots.".into());
            }
        } else if g.hero().f.gear != [None; 3] {
            return Err("Baseline equipped a random drop".into());
        }
        println!(
            "Verified seed {}. All 12 finds. {:?} build, {:?} {dice:+} dice, equipped {equipped:?}.",
            c.loot_seed, self.build, k
        );
        Ok(())
    }
    pub(super) fn gear_log(&mut self, g: &Gate) {
        if self.build != Build::Standard && !self.saw_bonus && g.phase != Phase::Explore {
            let prefix = format!("Christof   {}   ", self.build.example().label());
            if let Some(line) = g
                .history
                .iter()
                .take(6)
                .find(|line| line.starts_with(&prefix) && line.contains("+2 gear"))
            {
                self.saw_bonus = true;
                println!("Verified equipment on a played roll. {line}");
            }
        }
    }
    pub(super) fn show_find(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        let (action, label) = match g.shown_panel() {
            Panel::Loot(i) if !self.shots.contains("find") => {
                let Some(&(item, _)) = g.sites[i].loot.iter().find(|(i, _)| i.trade().is_some())
                else {
                    return Ok(None);
                };
                (Action::Take(Some(item)), "find")
            }
            Panel::Inventory
                if self.build != Build::Standard
                    && !self.shots.contains("compare-find")
                    && self.prepared
                    && g.phase == Phase::Explore =>
            {
                let b = &g.campaign.bag;
                let Some(item) = self
                    .build
                    .upgrade(b)
                    .filter(|i| i.trade().is_some() && i.slot().and_then(|s| b.get(s)).is_some())
                else {
                    return Ok(None);
                };
                if !g.new_screen() && zone(g, Action::Item(item)).is_none() {
                    return Ok(None);
                }
                (Action::Item(item), "compare-find")
            }
            _ => return Ok(None),
        };
        let (x, y) = match action {
            // The windows show the pieces in cells. Wait until this one is drawn.
            Action::Take(Some(item)) | Action::Item(item) if g.new_screen() => {
                let Ok(p) =
                    visible_item(g, item, label == "find").and_then(|cell| script::place(g, &cell))
                else {
                    return Ok(None);
                };
                let (x, y) = g.layout().virtual_point(p);
                (x.round() as i32, y.round() as i32)
            }
            _ => position(g, action)?,
        };
        input.inject(Injection::MouseMove { x, y }, t);
        self.shots.insert(label.into());
        Ok(Some(label.into()))
    }
}
