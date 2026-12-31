//! A single interaction layer for speech and trade. Keep the tactical HUD
//! on screen during exploration, including the walk to a person or exit.
use super::super::canvas::*;
use super::*;
use crate::gate::ui::sounds::Sound as Heard;
use inventory::{Stall, shelves::Keeper};

fn lines(c: &Canvas, text: &str, max: i32) -> Vec<String> {
    let mut result = vec![];
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && c.width(BODY, &next) > max {
            result.push(line);
            line = word.to_owned();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        result.push(line);
    }
    result
}

/// The name a player reads for the one the scene calls `name`.
pub(in crate::gate) fn speaker(name: &str) -> &str {
    match name {
        "StJohn" | "StJohn3" | "StJohn4" => "Knight of St. John",
        "Geza" => "Archbishop Geza",
        "Ecat" => "Ecaterina",
        "Rev1" | "Rev2" | "Rev3" | "Rev4" => "Revenant",
        "DABart1" | "DABart2" => "Innkeeper",
        "MDBart1" => "Bartender",
        "CappadocianFemaleConv1" | "CappadocianFemaleConv2" => "Cappadocian",
        "DATrem2" => "Tremere",
        "Prague2" => "Freed prisoner",
        "Prague3" => "Young woman",
        "Prague4" => "Milkmaid",

        "PragueReb" => "Rebel",
        "Ped" => "Passerby",
        "Teutonic" => "Teutonic Knight",
        "Society1" | "Society2" | "Society3" => "Society member",
        "Prost1" => "Woman",
        "Setite2" => "Setite guard",
        "Interpol1" => "Interpol agent",
        "MDNos1" => "Nosferatu",
        "DevNull" => "Dev Null",
        "MDVict1" => "The Wall of Memory",
        _ => name,
    }
}

impl Gate {
    /// The black out of which a scene opens.
    pub(in crate::gate) fn matte(&self, c: &mut Canvas) {
        if let Some(veil) = self.story.lens.veil() {
            c.rect(c.whole(), veil);
        }
    }
    /// The way past a scene. In a film it leaves with the resting hand.
    fn skip_button(&self, c: &mut Canvas) {
        let [_, _, w, h] = c.whole();
        let r = [w - 176, h - 57, 152, 34];
        if self.subtitled() && self.ui.screen.windows.talk.awake() == 0. {
            c.zone(r, Action::Skip);
        } else {
            c.button(r, "Skip    /    Esc", Action::Skip, false);
        }
    }

    pub(in crate::gate) fn show_scene(&mut self, c: &mut Canvas) {
        let [_, _, w, h] = c.whole();
        c.zone(c.whole(), Action::Block);
        if !self.story.credits.is_empty() {
            c.rect([0, 0, w, h], 0xff09070a);
            let row = (h / 18).max(1);
            let step = self.story.elapsed / 480;
            let offset = (self.story.elapsed % 480) as i32 * row / 480;
            for (i, (title, text)) in self
                .story
                .credits
                .iter()
                .enumerate()
                .skip(step.saturating_sub(18) as usize)
                .take(20)
            {
                let y = h + (i as i32 - step as i32) * row - offset;
                if y >= row && y < h - row {
                    let (ink, size) = if *title {
                        (AMBER, TITLE)
                    } else {
                        (IVORY, BODY)
                    };
                    c.center(w / 2, y, &c.fit(text, size, w - 80), ink, size);
                }
            }
            self.skip_button(c);
            return;
        }
        if let Some((fade, ink)) = self.story.shot_fade(self.gentle_flashes()) {
            if fade > 0 {
                c.rect([0, 0, w, h], (fade << 24) | ink);
            }
            self.skip_button(c);
            return;
        }
        if self.story.window_ms > 0 {
            let t = self.story.window_ms;
            let fade = stage::dream_darkness(t);
            let flash = 1500u32.saturating_sub(t.abs_diff(21_500));
            let peak = if self.gentle_flashes() { 96 } else { 255 };
            if fade > 0 {
                c.rect([0, 0, w, h], fade << 24);
            } else if flash > 0 {
                c.rect([0, 0, w, h], ((flash * peak / 1500) << 24) | 0xffffff);
            }
            self.skip_button(c);
            return;
        }
        if let Some(fade) = self.midnight_fade()
            && fade > 0
        {
            c.rect([0, 0, w, h], fade << 24);
        }

        if let Some((t, _)) = &self.story.road {
            let whole = self.road_ms();
            c.rect([0, 0, w, h], ((255 * t / whole) << 24) | 0x100d17);
            return;
        }
        if let Some(intro) = &mut self.story.film {
            if let Err(e) = intro.draw(c, self.story.elapsed) {
                log::warn!("Could not read the introduction. {e}");
                self.story.elapsed = intro.duration();
            }
            self.skip_button(c);
            return;
        }
        // The new windows are drawn over the scene.
        if self.backdrop().is_some() {
            return;
        }
        if let Some(v) = self.story.shop {
            c.anchor((w - 1280) / 2, (h - 720) / 2);
            self.shop_panel(c, v);
            c.anchor(0, 0);
            return;
        }
        let Some(talk) = &self.story.talk else {
            if self.subtitled() {
                self.skip_button(c);
                return;
            }
            c.rect([0, 0, w, 43], INK);
            c.rect([0, h - 51, w, 51], INK);
            c.button(
                [w - 174, h - 43, 150, 34],
                "Skip    /    Esc",
                Action::Skip,
                false,
            );
            return;
        };
        c.rect([0, 0, w, 40], INK);
        c.center(w / 2, 26, self.campaign.title(), SILVER, CAPS);
        if talk.delay || talk.text.is_empty() && !talk.waiting {
            if talk.cue == dialogue::Cue::Collapse {
                c.rect([0, 40, w, h - 40], 0xe106040a);
            }
            c.rect([0, h - 50, w, 50], INK);
            c.button(
                [w - 174, h - 43, 150, 34],
                "Skip    /    Esc",
                Action::Skip,
                false,
            );
            return;
        }
        let width = (w - 96).min(1000);
        let x = (w - width) / 2;
        let speech = lines(c, &talk.text, width - 60);
        let answers: Vec<_> = talk
            .choices
            .iter()
            .map(|s| lines(c, s, width - 104))
            .collect();
        let bottom = if talk.waiting { 24 } else { 60 };
        let height = 65
            + 24 * speech.len() as i32
            + bottom
            + answers
                .iter()
                .map(|a| 24 + 23 * a.len() as i32)
                .sum::<i32>();
        let top = h - height;
        c.rect([0, top, w, height], 0xec0c0a10);
        c.line((x, top), (x + width, top), RIM);
        c.diamond(w / 2, top, 7, SILVER);
        c.diamond(w / 2, top, 5, RUBY);
        let title = match talk.cue {
            dialogue::Cue::HeartChoice if talk.waiting => "Lucretia’s heart",
            _ if talk.speaker.is_empty() => "Choose a reply",
            _ => speaker(&talk.speaker),
        };
        c.center(w / 2, top + 36, title, AMBER, TITLE);
        let mut y = top + 66;
        for line in speech {
            c.center(w / 2, y, &line, IVORY, BODY);
            y += 24;
        }
        if !talk.waiting {
            c.button(
                [w / 2 - 195, h - 52, 188, 36],
                "Next    /    Space",
                Action::Advance,
                true,
            );
            c.button(
                [w / 2 + 7, h - 52, 188, 36],
                "Skip    /    Esc",
                Action::Skip,
                false,
            );
        } else {
            for (i, answer) in answers.iter().enumerate() {
                let height = 16 + 23 * answer.len() as i32;
                let r = [x, y, width, height];
                let hot = c.zone(r, Action::Answer(i));
                c.rect(r, if hot { 0xff532034 } else { 0xff201c26 });
                c.border(r, if hot { IVORY } else { EDGE });
                c.center(
                    x + 25,
                    y + height / 2 + 6,
                    &(i + 1).to_string(),
                    AMBER,
                    CAPS,
                );
                c.line((x + 49, y + 7), (x + 49, y + height - 7), RIM);
                for (n, s) in answer.iter().enumerate() {
                    c.txt(x + 66, y + 25 + n as i32 * 23, s, IVORY, BODY);
                }
                y += height + 8;
            }
        }
    }

    fn shop_panel(&self, c: &mut Canvas, v: Visit) {
        let b = &self.campaign.bag;
        c.rect(c.whole(), 0x72060508);
        c.panel([242, 57, 796, 606]);
        c.txt(283, 108, self.merchant(v).title(), SILVER, TITLE);
        let currency = self.campaign.currency();
        c.right(
            996,
            108,
            &format!("{} {currency}", b.wealth()),
            AMBER,
            TITLE,
        );
        if matches!(v, Visit::Event(65 | 55)) {
            c.button(
                [579, 74, 182, 40],
                if self.story.market_ammo {
                    "Weapons"
                } else {
                    "Ammunition"
                },
                Action::MarketPage,
                false,
            );
        }
        c.line((281, 126), (998, 126), RIM);
        c.txt(343, 153, "Goods", DIM, CAPS);
        c.center(688, 153, "Pack", DIM, CAPS);
        c.center(795, 153, "Buy", DIM, CAPS);
        c.center(927, 153, "Sell", DIM, CAPS);
        let offers = self.stock(v).len();
        for (i, &(item, amount, price)) in self.rows(v).iter().enumerate() {
            let y = 166 + i as i32 * 54;
            c.rect([279, y, 722, 52], 0xb7211e27);
            c.icon(item.icon(), [286, y + 2, 48, 48], 1.);
            let offered = self
                .deal(v, i, false)
                .then(|| self.campaign.shop_piece(item))
                .flatten();
            let title = offered.map_or(IVORY, |p| p.quality.colour());
            let note = match offered {
                Some(p) => p.summary(),
                None if i >= offers => "No use to you now.".into(),
                None => item.note().into(),
            };
            c.txt(346, y + 24, &c.fit(item.name(), BODY, 298), title, BODY);
            c.txt(
                346,
                y + 45,
                &c.fit(&note, SMALL, 295),
                if offered.is_some_and(|p| p.curse.is_some()) {
                    RED
                } else {
                    DIM
                },
                SMALL,
            );
            let offer = [279, y, 445, 52];
            if let Some(p) = offered
                && inside(offer, c.cursor)
            {
                let mut lines = p.lines();
                lines.insert(0, self.compare_copy(item, Some(p)));
                lines.push(item.note().into());
                c.tooltip(offer, item.name(), lines);
            }
            c.center(688, y + 36, &b.count(item).to_string(), SILVER, BODY);
            let qty = if amount > 1 {
                format!("{amount} for ")
            } else {
                String::new()
            };
            for (x, selling, value, can) in [
                (739, false, price, b.wealth() >= u32::from(price)),
                (871, true, price / 2, b.spare(item) >= amount),
            ] {
                // Nobody buys a named relic, so there is no price for it.
                if !selling && i >= offers || selling && item.relic() {
                    continue;
                }
                let can = can && self.deal(v, i, selling);
                let r = [x, y + 9, 112, 39];
                let label = if !selling && !self.in_stock(v, item) {
                    "Sold".into()
                } else {
                    format!("{qty}{value}")
                };
                if can {
                    c.button(r, &label, Action::Trade(i, selling), false);
                } else {
                    c.border(r, EDGE);
                    c.center(x + 56, y + 35, &label, DIM, BODY);
                }
                if inside(r, c.cursor)
                    && let Some(p) = if selling { b.next_spare(item) } else { offered }
                {
                    let mut lines = p.lines();
                    if selling {
                        lines.insert(0, "Gems return to your pack.".into());
                    } else {
                        lines.insert(0, self.compare_copy(item, Some(p)));
                    }
                    c.tooltip(
                        r,
                        format!(
                            "{}  /  {}",
                            if selling { "Sell" } else { "Buy" },
                            item.name()
                        ),
                        lines,
                    );
                }
            }
        }
        c.line((281, 552), (998, 552), EDGE);
        c.txt(283, 581, "Equipped items stay with you.", DIM, BODY);
        c.txt(283, 622, &c.fit(&self.note, BODY, 515), MINT, BODY);
        c.button(
            [819, 592, 180, 42],
            "Leave    /    Esc",
            Action::Close,
            false,
        );
    }

    pub(in crate::gate) fn stock(&self, v: Visit) -> Vec<(Item, u16, u16)> {
        self.page(v, self.story.market_ammo)
    }
    /// The modern dealers have a second page with ammunition. The old window
    /// turns it, the new one shows both.
    pub(in crate::gate) fn page(&self, v: Visit, ammo: bool) -> Vec<(Item, u16, u16)> {
        use Item::*;
        // ClubTen.nbs and CurioShop.nbs both draw vitae. OttoVan.nbs lists the
        // five weapons directly. The firearms module supplies their ammunition.
        if v == Visit::Event(33) {
            return vec![
                (Flask, 1, 24),
                (Bracelet, 1, 55),
                (
                    inventory::merchant(self.campaign.loot_seed, Stall::Unorna),
                    1,
                    80,
                ),
            ];
        }
        if v == Visit::Event(55) {
            let mut list = self.page(Visit::Event(65), ammo);
            list.push(if ammo {
                (HeavyRounds, 7, 21)
            } else {
                (Smg, 1, 315)
            });
            return list;
        }
        if matches!(v, Visit::Event(45 | 53)) {
            return vec![(Flask, 1, 24)];
        }
        if matches!(v, Visit::Event(65 | 55)) {
            return if ammo {
                vec![
                    (Nine, 15, 20),
                    (Cartridges, 6, 12),
                    (RifleAmmo, 22, 44),
                    (Shells, 20, 48),
                ]
            } else {
                vec![
                    (Pistol, 1, 135),
                    (Revolver, 1, 105),
                    (Rifle, 1, 285),
                    (Shotgun, 1, 190),
                    (Assault, 1, 380),
                ]
            };
        }
        let mut stock = wares(v).to_vec();
        if self.campaign.journey.room == Place(56) {
            stock[4] = (Item::Sword, 1, 18);
            return stock;
        }
        if self.campaign.vitae().is_some() && v == Visit::Unorna {
            stock[0] = (Item::Flask, 1, 6);
        }
        stock.retain(|w| self.useful(w.0));
        stock.extend(self.unique(v).map(|item| (item, 1, 40)));
        stock.extend(self.campaign.relic_for_sale(v));
        stock
    }
    /// No vampire drinks an elixir or catches a fever. Holy water and stakes
    /// only work on Ahzra.
    fn useful(&self, item: Item) -> bool {
        match item {
            Item::Holy | Item::Stake => !self.campaign.done(),
            _ if item.healing() > 0 || item == Item::Remedy => self.campaign.vitae().is_none(),
            _ => true,
        }
    }
    /// The rows of the window. Below the stock come goods which have lost
    /// their use. The apothecary doesn't sell them, but still pays for them.
    pub(in crate::gate) fn rows(&self, v: Visit) -> Vec<(Item, u16, u16)> {
        let mut rows = self.stock(v);
        if v == Visit::Unorna {
            let held = |i| self.campaign.bag.count(i) > 0;
            rows.extend(wares(v).iter().filter(|w| !self.useful(w.0) && held(w.0)));
            // The window ends here. The next stack moves up when one is gone.
            rows.truncate(7);
        }
        rows
    }
    fn stall(&self, v: Visit) -> Option<Stall> {
        let room = self.campaign.journey.room;
        if self.campaign.vitae().is_none() || room == Place(56) {
            return None;
        }
        match v {
            Visit::Smith => Some(Stall::Smith),
            Visit::Unorna if room == Place(47) => Some(Stall::Orvus),
            // Emelia sells Unorna's piece, unless it changed hands long ago.
            Visit::Unorna | Visit::Event(33) => Some(Stall::Unorna),
            _ => None,
        }
    }
    /// The accessory which this shop has only once.
    pub(in crate::gate) fn unique(&self, v: Visit) -> Option<Item> {
        let seed = self.campaign.loot_seed;
        self.stall(v).map(|shop| inventory::merchant(seed, shop))
    }
    pub(in crate::gate) fn in_stock(&self, v: Visit, item: Item) -> bool {
        self.left(&self.campaign, v, item) > 0
    }
    fn merchant(&self, v: Visit) -> Keeper {
        Keeper::at(self.campaign.journey.room, v)
    }
    /// How many lots this merchant still has, as this copy of the campaign
    /// knows it. An accessory and a named relic are there once and for all.
    pub(in crate::gate) fn left(&self, c: &Campaign, v: Visit, item: Item) -> u8 {
        let gone = match self.rare(v, item) {
            Some(shop) => c.journey.story.city.sold(shop),
            None if item.relic() => c.owns_relic(item),
            None => return c.left(self.merchant(v), item),
        };
        u8::from(!gone)
    }
    /// Goods which the merchant gets again.
    pub(in crate::gate) fn restocks(&self, v: Visit, item: Item) -> bool {
        !item.relic() && self.rare(v, item).is_none()
    }
    /// One lot leaves the shelf.
    pub(in crate::gate) fn take_lot(&self, c: &mut Campaign, v: Visit, item: Item) {
        if let Some(shop) = self.rare(v, item) {
            c.journey.story.city.trade(shop);
        } else if self.restocks(v, item) {
            c.take_lot(self.merchant(v), item);
        }
    }
    /// The stall whose only piece this is.
    pub(in crate::gate) fn rare(&self, v: Visit, item: Item) -> Option<Stall> {
        self.stall(v).filter(|_| self.unique(v) == Some(item))
    }
    /// Note that the one accessory of this shop changed hands.
    pub(in crate::gate) fn unique_traded(&mut self, v: Visit, item: Item) -> bool {
        let shop = self.rare(v, item);
        if let Some(shop) = shop {
            self.campaign.journey.story.city.trade(shop);
        }
        shop.is_some()
    }
    /// The accessory changes hands once each way, and goods below the stock
    /// are only taken back. Nobody buys a named relic. `exchange` checks the
    /// money and the pack.
    fn deal(&self, v: Visit, i: usize, selling: bool) -> bool {
        let Some(&(item, ..)) = self.rows(v).get(i) else {
            return false;
        };
        let fresh = self.in_stock(v, item);
        if selling {
            !item.relic() && (!fresh || self.unique(v) != Some(item))
        } else {
            fresh && i < self.stock(v).len()
        }
    }

    /// "Name / place" of the merchant who is here.
    pub(in crate::gate) fn shop_name(&self) -> &'static str {
        self.story.shop.map_or("", |v| self.merchant(v).title())
    }

    pub(in crate::gate) fn trade(&mut self, h: &Handle, v: Visit, cmd: Action) {
        match cmd {
            Action::Skip | Action::Close => {
                self.story.shop = None;
                self.shelf.close_shop();
                if v == Visit::Event(33) && !self.campaign.journey.story.ny.goodbye {
                    self.story.queued = Some(dialogue::Cue::EmeliaGoodbye);
                }
                self.story.market_ammo = false;
                self.hud.zones.clear();
                self.note = self.campaign.objective().into();
                self.save(false);
            }
            Action::MarketPage if matches!(v, Visit::Event(65 | 55)) => {
                self.story.market_ammo = !self.story.market_ammo;
                self.hud.zones.clear();
            }
            Action::Trade(i, selling) => {
                let Some(&(item, n, price)) = self.rows(v).get(i) else {
                    return;
                };
                if !self.deal(v, i, selling)
                    || !exchange(&mut self.campaign.bag, item, n, price, selling)
                {
                    return;
                }
                if selling {
                    self.unique_traded(v, item);
                } else {
                    let mut next = self.campaign.clone();
                    next.bought(item);
                    self.take_lot(&mut next, v, item);
                    self.campaign = next;
                }
                self.hear(Heard::Trade);
                self.refresh(h);
                self.message(format!(
                    "{}    {} x{n}",
                    if selling { "Sold" } else { "Bought" },
                    item.name()
                ));
                self.save(false);
            }
            _ => (),
        }
    }
}

fn wares(v: Visit) -> &'static [(Item, u16, u16)] {
    use Item::*;
    match v {
        Visit::Smith => &[
            (Shield, 1, 16),
            (Helm, 1, 12),
            (Mail, 1, 34),
            (Spear, 1, 16),
            (Dagger, 1, 8),
            (Arrow, 8, 4),
        ],
        Visit::Unorna => &[
            (Minor, 1, 4),
            (Elixir, 1, 8),
            (Major, 1, 14),
            (Remedy, 1, 4),
            (Holy, 1, 16),
            (Stake, 1, 8),
        ],
        _ => &[],
    }
}

fn exchange(b: &mut inventory::Bag, item: Item, n: u16, price: u16, selling: bool) -> bool {
    use Item::Silver;
    if selling {
        if b.spare(item) < n || b.count(Silver).checked_add(price / 2).is_none() {
            return false;
        }
        for _ in 0..n {
            b.take(item);
        }
        b.add(Silver, price / 2);
    } else {
        if b.count(item).checked_add(n).is_none() || !transfer::pay(b, price) {
            return false;
        }
        b.add(item, n);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trade_returns_change_protects_gear_and_cannot_create_money() {
        let mut b = inventory::Bag::default();
        assert!(!exchange(&mut b, Item::Helm, 1, 12, false));
        b.add(Item::Gold, 1);
        assert!(exchange(&mut b, Item::Helm, 1, 12, false));
        assert_eq!(b.wealth(), 8);
        b.equip(Item::Helm);
        assert!(!exchange(&mut b, Item::Helm, 1, 12, true));
        b.equip(Item::Helm);
        assert!(exchange(&mut b, Item::Helm, 1, 12, true));
        assert_eq!(b.wealth(), 14);
        assert!(b.valid());
    }

    /// A customer with 200 silver, before or after the Embrace and the fight with Ahzra.
    fn customer(room: Room, vampire: bool, victory: bool) -> Gate {
        let mut c = Campaign::default().with_finds(1234);
        c.journey.room = room;
        c.journey.story.hex.met = vampire;
        c.bag.add(Item::Gold, 10);
        if vampire {
            c.journey.vitae = Some(crate::gate::vitae::Vitae::christof(true));
        }
        if victory {
            c.floors[2].defeated.push(43);
        }
        let mut g = Gate::new(1, c, None);
        g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
        g
    }
    fn row(g: &Gate, v: Visit, item: Item) -> usize {
        g.rows(v).iter().position(|w| w.0 == item).unwrap()
    }

    #[test]
    fn the_apothecary_only_offers_what_the_customer_can_still_use() {
        use Item::*;
        let goods = |vampire, victory| {
            let room = if vampire { Place(16) } else { Room::Shop };
            let g = customer(room, vampire, victory);
            g.stock(Visit::Unorna)
                .into_iter()
                .map(|w| w.0)
                .collect::<Vec<_>>()
        };
        let rare = inventory::merchant(1234, Stall::Unorna);
        assert_eq!(
            goods(false, false),
            [Minor, Elixir, Major, Remedy, Holy, Stake]
        );
        assert_eq!(goods(false, true), [Minor, Elixir, Major, Remedy]);
        assert_eq!(goods(true, false), [Flask, Holy, Stake, rare, GiantsBlood]);
        assert_eq!(goods(true, true), [Flask, rare, GiantsBlood]);
        // The smith's goods stay useful.
        for (vampire, len) in [(false, 6), (true, 7)] {
            let g = customer(Place(13), vampire, true);
            assert_eq!(g.stock(Visit::Smith).len(), len);
        }
    }

    #[test]
    fn useless_goods_can_be_sold_but_not_bought() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let v = Visit::Unorna;
        let mut g = customer(Place(16), true, true);
        g.campaign.bag.add(Item::Stake, 1);
        let before = g.campaign.bag.clone();
        for item in [Item::Elixir, Item::Remedy, Item::Stake] {
            let i = row(&g, v, item);
            g.trade(&h, v, Action::Trade(i, false));
            assert_eq!(g.campaign.bag, before, "{item:?}");
        }
        for (item, price) in [(Item::Elixir, 4), (Item::Remedy, 2), (Item::Stake, 4)] {
            let (held, wealth) = (g.campaign.bag.count(item), g.campaign.bag.wealth());
            let i = row(&g, v, item);
            g.trade(&h, v, Action::Trade(i, true));
            assert_eq!(g.campaign.bag.count(item), held - 1);
            assert_eq!(g.campaign.bag.wealth(), wealth + price);
        }
        // Nothing to sell, nothing to show.
        assert!(g.rows(v).iter().all(|w| w.0 != Item::Stake));
        // The window has room for seven rows.
        for item in [Item::Major, Item::Holy, Item::Stake] {
            g.campaign.bag.add(item, 1);
        }
        assert_eq!(g.rows(v).len(), 7);
    }

    #[test]
    fn every_shop_sells_its_own_rare_piece_once() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let shops = [
            (Place(13), Visit::Smith, 1, false),
            (Place(16), Visit::Unorna, 2, false),
            (Place(47), Visit::Unorna, 0, true),
        ];
        let rare = shops.map(|(room, v, ..)| customer(room, true, true).unique(v).unwrap());
        assert_eq!(rare[0], inventory::merchant(1234, Stall::Smith));
        assert_eq!(rare[1], inventory::merchant(1234, Stall::Unorna));
        assert!(!rare[..2].contains(&rare[2]));
        for (n, (room, v, old, orvus)) in shops.into_iter().enumerate() {
            let mut g = customer(room, true, true);
            let i = row(&g, v, rare[n]);
            for _ in 0..2 {
                g.trade(&h, v, Action::Trade(i, false));
                assert_eq!(g.campaign.bag.count(rare[n]), 1);
                assert_eq!(g.campaign.bag.wealth(), 160);
            }
            let city = &g.campaign.journey.story.city;
            assert_eq!((city.stock, city.orvus), (old, orvus));
            assert!(g.campaign.journey.story.return_valid(13));
            for (k, (room, v, ..)) in shops.into_iter().enumerate() {
                g.campaign.journey.room = room;
                assert_eq!(g.in_stock(v, rare[k]), k != n);
            }
            g.campaign.journey.room = room;
            for _ in 0..2 {
                g.trade(&h, v, Action::Trade(i, true));
                assert_eq!(g.campaign.bag.count(rare[n]), 0);
                assert_eq!(g.campaign.bag.wealth(), 180);
            }
            assert!(g.in_stock(v, rare[n]));
        }
    }

    /// Not even with a shop's own rare piece among them, and not by mistake.
    /// Unorna's vial is the one relic for money, and she doesn't take it back.
    #[test]
    fn no_shop_lists_or_buys_a_named_relic() {
        let h = Handle(crate::live::Live::new(Default::default()));
        for (room, v) in [
            (Place(13), Visit::Smith),
            (Place(16), Visit::Unorna),
            (Place(47), Visit::Unorna),
            (Place(56), Visit::Smith),
            (Place(79), Visit::Event(53)),
            (Place(90), Visit::Event(45)),
            (Place(91), Visit::Event(65)),
            (Place(109), Visit::Event(55)),
            (Place(111), Visit::Event(33)),
        ] {
            for vampire in [false, true] {
                let mut g = customer(room, vampire, true);
                for &i in Item::RELICS {
                    g.campaign.bag.add(i, 1);
                    let p = inventory::Piece::roll(i, inventory::District::Prague, 1);
                    g.campaign.bag.pieces.0.push(p);
                }
                let before = g.campaign.bag.pieces.clone();
                let listed: Vec<_> = g.rows(v).into_iter().filter(|w| w.0.relic()).collect();
                let vial = (Item::GiantsBlood, 1, 60);
                assert_eq!(listed, [vial][usize::from(room != Place(16))..], "{room:?}");
                for i in 0..12 {
                    g.trade(&h, v, Action::Trade(i, true));
                }
                assert_eq!(g.campaign.bag.pieces, before, "{room:?}");
                for &i in Item::RELICS {
                    assert_eq!(g.campaign.bag.count(i), 1, "{room:?} {i:?}");
                }
                assert!(g.campaign.bag.valid());
            }
        }
    }

    /// One vial for sixty silver, whatever becomes of it.
    #[test]
    fn unorna_sells_one_vial_of_giants_blood() {
        use Item::*;
        let h = Handle(crate::live::Live::new(Default::default()));
        let v = Visit::Unorna;
        let copies = |g: &Gate| {
            let c = &g.campaign;
            let all = c.live_pieces().chain(c.away_pieces());
            all.filter(|p| p.item == GiantsBlood).count()
        };
        let mut g = customer(Place(16), true, true);
        // Goods a vampire has no use for fill the window, but the vial stays.
        for w in wares(v) {
            g.campaign.bag.add(w.0, 1);
        }
        let i = row(&g, v, GiantsBlood);
        assert_eq!((g.rows(v).len(), g.rows(v)[i]), (7, (GiantsBlood, 1, 60)));

        let mut poor = customer(Place(16), true, true);
        poor.campaign.bag = inventory::Bag::empty();
        poor.campaign.bag.add(Silver, 59);
        let k = row(&poor, v, GiantsBlood);
        poor.trade(&h, v, Action::Trade(k, false));
        assert_eq!((poor.campaign.bag.wealth(), copies(&poor)), (59, 0));
        assert!(poor.in_stock(v, GiantsBlood));

        for _ in 0..2 {
            g.trade(&h, v, Action::Trade(i, false));
            assert_eq!((g.campaign.bag.wealth(), copies(&g)), (140, 1));
            assert_eq!(g.campaign.bag.count(GiantsBlood), 1);
            assert!(!g.in_stock(v, GiantsBlood));
        }
        assert_eq!(g.note, format!("Bought    {} x1", GiantsBlood.name()));
        assert!(g.campaign.bag.valid() && g.campaign.unique_pieces());

        // She has no second one when the first lies on her floor, nor when
        // Erik has it and the Tremere have turned him to stone.
        let mut pieces = inventory::Stock::default();
        let mut gone = g.campaign.clone();
        assert!(gone.bag.move_one(GiantsBlood, &mut pieces));
        let mut erik = party::Partner::cast(false).pop().unwrap();
        erik.bag.add(GiantsBlood, 1);
        erik.bag.pieces.0.extend(pieces.0);
        gone.journey.story.hex.erik = Some(Box::new(erik));
        g.panel = Panel::Inventory;
        g.drop_stack(&h, GiantsBlood, 1);
        for mut g in [g, Gate::new(1, gone, None)] {
            assert_eq!((g.campaign.bag.count(GiantsBlood), copies(&g)), (0, 1));
            g.trade(&h, v, Action::Trade(i, false));
            assert_eq!((g.campaign.bag.wealth(), copies(&g)), (140, 1));
        }
    }

    #[test]
    fn a_save_from_before_orvus_kept_his_own_count_still_loads() {
        let mut c = customer(Place(47), true, true).campaign;
        c.journey.story.city.stock = 3;
        let mut json = serde_json::to_value(&c).unwrap();
        json["journey"]["story"]["city"]
            .as_object_mut()
            .unwrap()
            .remove("orvus");
        let old: Campaign = serde_json::from_value(json).unwrap();
        let g = Gate::new(1, old, None);
        assert!(g.in_stock(Visit::Unorna, g.unique(Visit::Unorna).unwrap()));
        assert_eq!(g.campaign.journey.story.city.stock, 3);
    }

    #[test]
    fn orvus_has_his_own_shop_title() {
        assert_eq!(
            Keeper::at(Place(47), Visit::Unorna).title(),
            "Orvus    /    Order of Hermes"
        );
        assert_eq!(
            Keeper::at(Place(16), Visit::Unorna).title(),
            "Unorna    /    Apothecary"
        );
    }

    #[test]
    fn a_new_shop_roll_costs_half_the_price_and_previews_are_free() {
        let mut c = Campaign::default();
        c.bag = inventory::Bag::empty();
        c.bag.add(Item::Silver, 100);
        let first = c.shop_piece(Item::Helm).unwrap();
        assert_eq!(c.shop_piece(Item::Helm).unwrap().mark, first.mark);
        assert!(exchange(&mut c.bag, Item::Helm, 1, 12, false));
        c.bought(Item::Helm);
        assert!(exchange(&mut c.bag, Item::Helm, 1, 12, true));
        assert_eq!(c.bag.wealth(), 94);
        assert_ne!(c.shop_piece(Item::Helm).unwrap().mark, first.mark);
        assert!(c.valid());
    }

    #[test]
    fn emelia_and_unorna_share_one_rare_piece() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let shops = [(Place(16), Visit::Unorna), (Place(111), Visit::Event(33))];
        for (n, &(room, v)) in shops.iter().enumerate() {
            let mut g = customer(room, true, true);
            let rare = g.unique(v).unwrap();
            assert_eq!(rare, inventory::merchant(1234, Stall::Unorna));
            let i = row(&g, v, rare);
            for _ in 0..2 {
                g.trade(&h, v, Action::Trade(i, false));
                assert_eq!(g.campaign.bag.count(rare), 1);
            }
            // Nor does the other counter have a second one.
            let (room, v) = shops[1 - n];
            g.campaign.journey.room = room;
            assert!(!g.in_stock(v, rare));
        }
    }
}
