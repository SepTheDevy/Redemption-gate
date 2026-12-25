//! Finish --ui-only with a real drop, save, reload, and recovery of two stacks.
use super::*;

#[derive(Default)]
pub(super) struct Probe {
    step: usize,
    arrows: u16,
    elixirs: u16,
    pub(super) complete: bool,
}

fn point(g: &Gate, input: &mut Input, p: (i32, i32), t: u32) {
    let (a, b) = g.layout().virtual_point(p);
    input.inject(
        Injection::MouseMove {
            x: a.round() as i32,
            y: b.round() as i32,
        },
        t,
    );
}

impl Probe {
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use Item::{Arrow, Minor};
        // The first entry into Old Town starts the street conversation.
        // Leave it through the same key the player uses before opening I.
        if self.step == 28 && g.cinematic() {
            if t > 180 {
                return Err("Street conversation did not finish".into());
            }
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        let mut shot = None;
        let button = |input: &mut Input, button, down| {
            input.inject(Injection::MouseButton { button, down }, t)
        };
        let move_to = |input: &mut Input, action| -> Result<(), String> {
            let (x, y) = position(g, action)?;
            input.inject(Injection::MouseMove { x, y }, t);
            Ok(())
        };
        let pile = || {
            g.sites
                .iter()
                .position(|s| s.kind == SiteKind::Dropped && !s.used)
                .ok_or_else(|| "No ground pile".to_string())
        };
        match self.step {
            0 => {
                self.arrows = g.campaign.bag.count(Arrow);
                self.elixirs = g.campaign.bag.count(Minor);
                press(input, Dik::I, t);
            }
            1 => {
                move_to(input, Action::Item(Arrow))?;
                for down in [true, false] {
                    button(input, MouseButton::Right, down);
                }
                shot = Some("drop-item");
            }
            2 => click_action(g, input, Action::Drop(Arrow), t)?,
            3 => click_action(g, input, Action::ChangeCount(65535), t)?,
            4 => {
                if g.hud.split != Some((Arrow, Transfer::Drop, self.arrows, self.arrows)) {
                    return Err("Drop All failed".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            5 => {
                if g.campaign.bag.count(Arrow) != self.arrows || !g.campaign.ground.is_empty() {
                    return Err("Cancelled drop changed inventory".into());
                }
                click_action(g, input, Action::Drop(Arrow), t)?;
            }
            6 => {
                click_action(g, input, Action::ChangeCount(1), t)?;
                shot = Some("drop-count");
            }
            7 => click_action(g, input, Action::ConfirmSplit, t)?,
            8 => {
                if g.campaign.bag.count(Arrow) + 2 != self.arrows
                    || g.sites[pile()?].loot != [(Arrow, 2)]
                {
                    return Err("Wrong split on ground".into());
                }
                move_to(input, Action::Item(Minor))?;
                button(input, MouseButton::Left, true);
            }
            9 => {
                move_to(input, Action::Drop(Minor))?;
                shot = Some("drop-drag");
            }
            10 => button(input, MouseButton::Left, false),
            11 => click_action(g, input, Action::ConfirmSplit, t)?,
            12 => {
                if g.sites[pile()?].loot != [(Arrow, 2), (Minor, 1)] {
                    return Err("Adjacent stacks did not merge".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            13 => press(input, Dik::F5, t),
            14 => press(input, Dik::F8, t),
            15 => {
                shot = Some("drop-reload");
            }
            16 => {
                if g.sites[pile()?].loot != [(Arrow, 2), (Minor, 1)] || g.campaign.ground.len() != 1
                {
                    return Err("Lost the contents on reload".into());
                }
                click_action(g, input, Action::Site(pile()?), t)?;
                shot = Some("drop-pickup");
            }
            17 => click_action(g, input, Action::Take(Some(Arrow)), t)?,
            18 => {
                if g.sites[pile()?].loot != [(Minor, 1)]
                    || g.campaign.bag.count(Arrow) != self.arrows
                {
                    return Err("Partial recovery failed".into());
                }
                click_action(g, input, Action::Take(None), t)?;
            }
            19 => {
                if g.panel != Panel::World
                    || !g.campaign.ground.is_empty()
                    || pile().is_ok()
                    || g.campaign.bag.count(Minor) != self.elixirs
                {
                    return Err("A recovered stack remained on the ground".into());
                }
                press(input, Dik::I, t);
            }
            20 => {
                g.note = "Inventory details ".repeat(360) + "Last line.";
                let (dx, dy) = g.layout().center();
                point(g, input, (dx + 936, dy + 636), t);
                shot = Some("long-inventory");
            }
            21 => {
                let card = &g
                    .hud
                    .hover
                    .as_ref()
                    .ok_or("Clipped label missing its full text")?
                    .frame;
                if card.max == 0 {
                    return Err("Oversize card lost rows".into());
                }
                let [x, y, w, h] = card.rect;
                point(g, input, (x + w / 2, y + h / 2), t);
            }
            22 => {
                if !g
                    .hud
                    .last_tip
                    .as_ref()
                    .is_some_and(|(_, t)| t.lines.iter().any(|s| s.ends_with("Last line.")))
                {
                    return Err("Missing last words of clipped inventory label".into());
                }
                input.inject(Injection::Wheel { notches: -1 }, t);
            }
            23 => {
                let card = &mut g.hud.hover.as_mut().ok_or("Wheel dismissed card")?.frame;
                if card.offset == 0 {
                    return Err("Wheel did not scroll the card".into());
                }
                card.offset = card.max;
                shot = Some("long-inventory-end");
            }
            24 => {
                press(input, Dik::ESCAPE, t);
            }
            25 => {
                if g.hud.hover.is_some() || g.panel != Panel::World {
                    return Err("A card survived a menu change".into());
                }
                press(input, Dik::M, t);
            }
            26 => {
                let marker = g
                    .sites
                    .iter()
                    .position(|s| s.kind == SiteKind::Loot && !s.used)
                    .ok_or("Missing map marker")?;
                move_to(input, Action::Site(marker))?;
                shot = Some("map-hover");
            }
            27 => {
                let (dx, _) = g.layout().center();
                if g.hud
                    .hover
                    .as_ref()
                    .is_none_or(|h| h.frame.rect[0] < dx + 800)
                {
                    return Err("Map tooltip can obscure destinations".into());
                }
                let mut c =
                    lighting::visit(lighting::Place::OldTown).enter(prague::Room::OldTown, 4);
                c.journey.night.defeated = vec![62, 63];
                c.willpower = 4;
                c.willpower_progress = 2;
                if !c.valid() {
                    return Err("Invalid Old Town test setup".into());
                }
                g.reload = Some(c);
            }
            28 => press(input, Dik::I, t),
            29 => {
                move_to(input, Action::Item(Arrow))?;
                for down in [true, false] {
                    button(input, MouseButton::Right, down);
                }
            }
            30 => click_action(g, input, Action::Drop(Arrow), t)?,
            31 => click_action(g, input, Action::ConfirmSplit, t)?,
            32 => press(input, Dik::ESCAPE, t),
            33 => press(input, Dik::F5, t),
            34 => press(input, Dik::F8, t),
            35 => {
                shot = Some("drop-town");
            }
            36 => {
                if g.campaign.journey.room != prague::Room::OldTown
                    || g.sites[pile()?].loot != [(Arrow, 1)]
                    || g.campaign.willpower_progress != 2
                    || g.campaign.willpower != 4
                {
                    return Err("City pile or Willpower progress lost on reload".into());
                }
                g.recover_party_willpower();
                g.settings.log = true;
                if g.campaign.willpower != 5 || g.campaign.willpower_progress != 0 {
                    return Err("Third defeat did not pay out".into());
                }
            }
            37 => {
                let i = g
                    .feed
                    .len()
                    .checked_sub(1)
                    .ok_or("Missing recovery event")?;
                move_to(input, Action::LogRow(i))?;
                shot = Some("willpower-recovery");
            }
            38 => {
                // Exercise pack overflow only in this throwaway verifier.
                for &item in &Item::ALL[..66] {
                    g.campaign.bag.add(item, 1);
                }
                press(input, Dik::I, t);
            }
            39 => click_action(g, input, Action::Scroll(1), t)?,
            40 => {
                let item = *g
                    .campaign
                    .bag
                    .order
                    .last()
                    .ok_or("Missing last pack item")?;
                if g.hud.scroll != 1 {
                    return Err("Inventory did not reach page two".into());
                }
                move_to(input, Action::Item(item))?;
                shot = Some("pack-page");
            }
            41 => {
                let card = &g.hud.hover.as_ref().ok_or("No item card")?.frame;
                let [x, y, w, h] = card.rect;
                point(g, input, (x + w / 2, y + h / 2), t);
                shot = Some("pack-detail");
            }
            42 => {
                if !g
                    .hud
                    .last_tip
                    .as_ref()
                    .is_some_and(|(a, t)| *a == Action::Block && t.more.is_none())
                {
                    return Err("Moving onto inventory card lost its detail".into());
                }
                self.complete = true;
                println!(
                    "Verified drop cancel, quantity, drag, save and reload, marker, partial pickup, take all, long label and wheel, clear map, Old Town drops, Willpower progress and paged inventory."
                );
            }
            _ => unreachable!(),
        }
        self.step += 1;
        Ok(shot.map(String::from))
    }
}
