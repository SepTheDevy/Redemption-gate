//! Disposable, renderer-backed checks of real item actions and hit regions.
//! Use --verify --armoury-test --check-save <chapter> --chapter-test <n>.
use super::*;
use Item::*;
use bench::{Edit as E, Shelf};
use inventory::{District, Piece, forge::Quality};

#[derive(Default)]
pub(super) struct Probe {
    step: usize,
    mark: u64,
    before: u8,
    owner: Option<Person>,
    received: Option<Piece>,
    recut: Option<(Item, u16, u16)>,
}
impl Probe {
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        shot: &mut Option<String>,
    ) -> Result<bool, String> {
        let mut click = |e| click_action(g, input, Action::Bench(e), t);
        let id = self.mark;
        let found = || g.campaign.bag.by_mark(id).ok_or("Lost the selected copy");
        let shot_name = match self.step {
            0 => {
                if g.panel != Panel::World
                    || g.phase != Phase::Explore
                    || g.cinematic()
                    || !g.ready()
                {
                    if t > 150 {
                        return Err(format!(
                            "Unready armory scene {:?} {:?} {}",
                            g.panel, g.phase, g.note
                        ));
                    }
                    if g.cinematic() {
                        press(input, Dik::ESCAPE, t);
                    }
                    return Ok(false);
                }
                // Place no synthetic markers. Take an accessible stack from the loaded
                // scene using the same click and ledger as a normal chest.
                let gear = |s: &Site| s.loot.iter().map(|&(i, _)| i).find(|i| i.slot().is_some());
                let (j, i) = g
                    .sites
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.kind == SiteKind::Loot && !s.used)
                    .find_map(|(j, s)| Some((j, gear(s)?)))
                    .ok_or("No unopened chest with gear in this chapter. Try another one.")?;
                g.panel = Panel::Loot(j);
                self.received = Some(g.loot_copy(i).ok_or("Missing chest preview")?);
                None
            }
            1 => {
                let p = self.received.ok_or("Lost the chest preview")?;
                click_action(g, input, Action::Take(Some(p.item)), t)?;
                Some("armoury-loot")
            }
            2 => {
                let p = self.received.ok_or("Lost the chest preview")?;
                if g.campaign.bag.by_mark(p.mark) != Some(p) && !g.campaign.stored.0.contains(&p) {
                    return Err("Acquired a different item from the preview".into());
                }
                g.panel = Panel::World;
                let c = &mut g.campaign;
                self.before = c.vitae().ok_or("Use a Cainite chapter")?.pool;
                self.owner = c.party.others.first().map(|m| m.person);
                // Cover extreme states that would be impractical to find in a single
                // session. Draw a real cursed Relic through the production generator.
                let p = (1..=1_000_000)
                    .map(|n| Piece::roll(Mail, District::Prague, n))
                    .find(|p| {
                        p.quality == Quality::Relic
                            && p.curse.is_some()
                            && p.slots == 4
                            && p.stats[4].is_some()
                            && p.inscription().is_some()
                    })
                    .ok_or("No full cursed sample")?;
                self.mark = p.mark;
                // Storage gets a second page whatever the save holds. In the
                // pack this much would be too heavy and move there by itself.
                for (j, i) in [
                    Spear, Staff, Scythe, Kettle, Buskins, Shield, Halberd, Quilted, Mail,
                ]
                .into_iter()
                .enumerate()
                {
                    let site = format!("p1_mon1@sample/{j}");
                    let p = inventory::rewards::preview(c.loot_seed, &site, i)
                        .ok_or("No sample for storage")?;
                    c.stash[i as usize] += 1;
                    c.stored.0.push(p);
                }
                c.bag.add(Mail, 1);
                c.bag.pieces.0.push(p);
                for i in Item::STONES.iter().copied().chain(Item::SCROLLS) {
                    c.bag.add(i, 1);
                }
                c.bag.add(Vine, 5);
                press(input, Dik::I, t);
                None
            }
            3 => {
                click_action(g, input, Action::Open(Panel::Jewels), t)?;
                Some("armoury-pack")
            }
            4 => {
                click_action(g, input, Action::Search, t)?;
                None
            }
            5 => {
                input.inject(Injection::Text("cursed relic open".into()), t);
                None
            }
            6 => {
                if g.hud.bench.query != "cursed relic open"
                    || position(g, Action::Bench(E::Select(id))).is_err()
                {
                    return Err(format!("Search failed: {}", g.hud.bench.query));
                }
                press(input, Dik::RETURN, t);
                None
            }
            7 => {
                click(E::Clear)?;
                Some("armoury-search")
            }
            8 => {
                click(E::Sort)?;
                None
            }
            9 => {
                click(E::Select(id))?;
                None
            }
            10 => {
                click(E::Choose(Thorn))?;
                None
            }
            11 => {
                click(E::Compare)?;
                self.step = 49;
                None
            }
            50 => {
                click(E::Trial)?;
                None
            }
            51 => {
                if !g.hud.bench.previewing()
                    || found()?.worn
                    || found()?.stones.iter().any(Option::is_some)
                    || g.campaign.bag.count(Thorn) != 1
                {
                    return Err("Comparison consumed or changed an item".into());
                }
                park(g, input, (10, 12), t);
                None
            }
            52 => Some("armoury-compare"),
            53 => {
                click(E::Set(id, Thorn))?;
                self.step = 11;
                None
            }
            12 => {
                click(E::Choose(Vine))?;
                None
            }
            13 => {
                click(E::Set(id, Vine))?;
                None
            }
            14 => {
                click(E::Wear(id))?;
                None
            }
            15 => {
                let p = found()?;
                if !p.worn || !p.linked(inventory::gems::Family::Emerald) {
                    return Err("Failed to wear linked copy".into());
                }
                let c = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if c.bag.by_mark(id) != Some(p) {
                    return Err("Socket or wearer lost at save".into());
                }
                park(g, input, (6, 6), t);
                None
            }
            16 => Some("armoury-gems"),
            17 => {
                click(E::Page(true, 1))?;
                None
            }
            18 => {
                click(E::Choose(Rain))?;
                None
            }
            19 => {
                click(E::Set(id, Rain))?;
                None
            }
            20 => {
                click(E::Lift(id, 1))?;
                self.step = 59;
                Some("armoury-three")
            }
            60 => {
                if position(g, Action::Bench(E::Choose(Bold))).is_err() {
                    click(E::Page(true, -1))?;
                }
                None
            }
            61 => {
                click(E::Choose(Bold))?;
                None
            }
            62 => {
                click(E::Triggers)?;
                None
            }
            63 => {
                if found()?
                    .next_bond(Bold)
                    .is_none_or(|r| r.gift != wonders::Gift::Feast)
                    || g.campaign.bag.count(Bold) != 1
                {
                    return Err("Missing preview for Carrion Bloom".into());
                }
                park(g, input, (9, 11), t);
                None
            }
            64 => Some("armoury-preview-link"),
            65 => {
                click(E::Set(id, Bold))?;
                None
            }
            66 => {
                let p = found()?;
                let read = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if read.bag.by_mark(id) != Some(p)
                    || p.bond().is_none_or(|r| r.gift != wonders::Gift::Feast)
                    || g.campaign.bag.count(Bold) != 0
                {
                    return Err("Equipped link differed from preview".into());
                }
                click(E::Triggers)?;
                None
            }
            67 => {
                park(g, input, (9, 11), t);
                None
            }
            68 => Some("armoury-link"),
            69 => {
                click(E::Triggers)?;
                None
            }
            70 => {
                click(E::Lift(id, 1))?;
                self.step = 20;
                None
            }
            21 => {
                if found()?.bond().is_some()
                    || g.campaign.bag.count(Bold) != 1
                    || found()?.stones != [Some(Thorn), None, Some(Rain), None]
                    || g.campaign.bag.count(Vine) == 0
                {
                    return Err("Reclaimed wrong stone".into());
                }
                click(E::Wear(id))?;
                None
            }
            22 => {
                click(E::Store(id))?;
                None
            }
            23 => {
                click(E::Shelf(Shelf::Store))?;
                None
            }
            24 => {
                click(E::Page(false, 1))?;
                None
            }
            25 => {
                click(E::Page(false, -1))?;
                None
            }
            26 => {
                click(E::Select(id))?;
                None
            }
            27 => {
                click(E::Store(id))?;
                Some("armoury-storage")
            }
            28 => {
                click(E::Select(id))?;
                None
            }
            29 => {
                click(E::Give(id))?;
                None
            }
            30 => {
                click(E::Hand(id, self.owner.ok_or("Need a companion")?))?;
                Some("armoury-give")
            }
            31 => {
                let p = g.campaign.party.others[0]
                    .bag
                    .by_mark(id)
                    .ok_or("Missing transferred piece")?;
                if p.stones[0] != Some(Thorn) || p.stones[2] != Some(Rain) || found().is_ok() {
                    return Err("Transferred the wrong copy".into());
                }
                click(E::Choose(Vine))?;
                None
            }
            32 => {
                let out = g.campaign.recipe(Vine)?;
                self.recut = Some((out, g.campaign.bag.count(Vine), g.campaign.bag.count(out)));
                click(E::Review(Vine))?;
                None
            }
            33 => {
                if g.campaign.bag.count(Vine) != self.recut.unwrap().1 {
                    return Err("Preview spent a gem".into());
                }
                park(g, input, (6, 6), t);
                None
            }
            34 => Some("armoury-recut"),
            35 => {
                click(E::Recut(Vine, self.recut.unwrap().0))?;
                None
            }
            36 => {
                let (out, was, count) = self.recut.unwrap();
                if g.campaign.bag.count(Vine) + 5 != was || g.campaign.bag.count(out) != count + 1 {
                    return Err("Wrong recut".into());
                }
                let axe = (1..100_000)
                    .map(|j| Piece::roll(Axe, District::Vienna, j))
                    .find(|p| {
                        p.inscription()
                            .is_some_and(|r| r.gift == wonders::Gift::Sun)
                    })
                    .ok_or("Missing Daybreak axe")?;
                g.campaign.bag.add(Axe, 1);
                g.campaign.bag.pieces.0.push(axe);
                self.step = 79;
                None
            }
            80 => {
                click_action(g, input, Action::Search, t)?;
                None
            }
            81 => {
                input.inject(Injection::Text("wonder daybreak".into()), t);
                None
            }
            82 => {
                if g.hud.bench.query != "wonder daybreak" {
                    return Err("Missing enchanted search".into());
                }
                press(input, Dik::RETURN, t);
                None
            }
            83 => {
                click(E::Triggers)?;
                None
            }
            84 => {
                park(g, input, (6, 6), t);
                None
            }
            85 => Some("armoury-daybreak"),
            86 => {
                click(E::Tab(true))?;
                self.step = 36;
                None
            }
            37 => {
                click(E::Book(ScrollVeil))?;
                None
            }
            38 => {
                click(E::Path(training::OBFUSCATE))?;
                None
            }
            39 => {
                g.hud.clear_hover();
                park(g, input, (8, 8), t);
                None
            }
            40 => Some("armoury-scrolls"),
            41 => {
                click(E::Learn(ScrollVeil, training::OBFUSCATE))?;
                None
            }
            42 => {
                if g.campaign.secrecy() != 1
                    || g.campaign.vitae().unwrap().pool + 1 != self.before
                    || !g.settings.slots[bar::POWERS - 1]
                        .contains(&bar::Tile::Blood(vitae::Power::Silence))
                {
                    return Err(format!("Scroll or power tray failed ({})", g.note));
                }
                let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if saved.secrecy() != 1 || saved.party.others[0].bag.by_mark(id).is_none() {
                    return Err("Lost the lesson or the ally's armour".into());
                }
                press(input, Dik::ESCAPE, t);
                Some("armoury-learned")
            }
            43 => {
                if g.panel != Panel::Inventory {
                    return Err("Escape did not return to inventory".into());
                }
                press(input, Dik::ESCAPE, t);
                None
            }
            _ => {
                if g.panel != Panel::World {
                    return Err("Could not resume after the bench".into());
                }
                println!(
                    "Armoury verified in {}. Chest preview, search, sort, two pages, preview, pair, cursed link, Daybreak, reclaim, recut, exact copy storage and transfer, permanent scroll, power tray and saved reload.",
                    g.campaign.title()
                );
                return Ok(true);
            }
        };
        *shot = shot_name.map(str::to_string);
        self.step += 1;
        Ok(false)
    }
}

/// A second path through the bench, without any injected inventory.
/// --story-test --socket-test visits a real cache on the normal supply route.
#[derive(Default)]
pub(super) struct FirstCache {
    step: u8,
    pair: Option<(u64, Item)>,
    pub(super) fought: bool,
}

impl FirstCache {
    pub(super) fn acting(&self, g: &Gate) -> bool {
        (self.step > 0 && self.step < 9)
            || (self.step == 0
                && g.campaign.floor == 1
                && g.panel == Panel::World
                && g.bench_ready()
                && g.campaign.level().opened.contains(&126))
    }

    pub(super) fn step(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        if self.step == 0 {
            let mut rewards = vec![];
            inventory::rewards::mines(c.loot_seed, 1, 126, "container_barrel1", &mut rewards);
            let host = inventory::rewards::preview(c.loot_seed, "p1_sim1#126", rewards[0].0)
                .ok_or("Missing starter gear preview")?;
            let gem = rewards[1].0;
            if c.bag.by_mark(host.mark) != Some(host) || c.bag.count(gem) == 0 {
                return Err(format!(
                    "Missing first matching pair, expected {:?} and {gem:?}",
                    host.item
                ));
            }
            self.pair = Some((host.mark, gem));
        }
        let (id, gem) = self.pair.ok_or("Lost first pair")?;
        let mut click = |e| click_action(g, input, Action::Bench(e), t);
        let mut shot = None;
        match self.step {
            0 => press(input, Dik::I, t),
            1 => click_action(g, input, Action::Open(Panel::Jewels), t)?,
            2 => click(E::Select(id))?,
            3 => click(E::Choose(gem))?,
            4 => click(E::Set(id, gem))?,
            5 => click(E::Wear(id))?,
            6 => {
                let read = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                let p = read.bag.by_mark(id).ok_or("No starter gear on reload")?;
                if !p.worn || !p.stones.contains(&Some(gem)) || c.bag.by_mark(id) != Some(p) {
                    return Err("Fitted starter pair did not survive reload".into());
                }
                println!(
                    "Acquired, fitted, equipped and reloaded {} with {} via the bench.",
                    p.item.name(),
                    gem.name()
                );
                for (stone, rule) in p.rules() {
                    println!(
                        "First cache {} / {} / {}",
                        stone.unwrap_or(p.item).name(),
                        rule.cue.label(),
                        rule.gift.name()
                    );
                }
                shot = Some("armoury-first".into());
                park(g, input, (25, 12), t);
            }
            7 | 8 => press(input, Dik::ESCAPE, t),
            _ => unreachable!(),
        }
        self.step += 1;
        Ok(shot)
    }

    pub(super) fn witness(&mut self, g: &Gate) -> Result<(), String> {
        if self.fought || self.step != 9 || !matches!(g.phase, Phase::Player | Phase::React) {
            return Ok(());
        }
        let (id, gem) = self.pair.ok_or("Missing cache")?;
        let c = &g.campaign;
        let mut bare = c.bag.clone();
        let actual = g.hero().f.mods.kit;
        // The round opener is a situational flag set after the bag is read.
        let for_round = |b: &inventory::Bag| {
            let mut k = b.kit(c.rounds, false);
            k.first = g.round == 1;
            k
        };
        if !c.bag.has_stone(gem, false)
            || !bare.reclaim(id, 0)
            || actual != for_round(&c.bag)
            || actual == for_round(&bare)
        {
            return Err(format!(
                "The earned stone {gem:?} did not reach the active fighter"
            ));
        }
        println!(
            "Confirmed {} on the active fighter at campaign round {}.",
            gem.name(),
            c.rounds
        );
        self.fought = true;
        Ok(())
    }
}
