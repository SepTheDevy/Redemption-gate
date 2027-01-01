use super::*;
use super::{canvas::*, turns::Maneuver};
mod tips;
#[derive(Default)]
pub(super) struct Hud {
    /// The new main screen instead of the old one, for a test.
    pub new_screen: bool,
    pub bench: bench::Bench,
    pub loot_page: usize,
    pub views: portrait::Views,
    pub labels: bool,
    pub study_powers: bool,
    /// Zero follows mastery. Lower settings are a choice on the tray,
    /// never a learned dot and never written over a character sheet.
    pub flame_level: u8,
    pub cones: bool,
    pub high: bool,
    pub hidden: bool,
    pub detached: bool,
    pub assigning: Option<Plan>,
    pub bar_message: String,
    pub last_tip: Option<(Action, Tooltip)>,
    pub pinned: Option<Tooltip>,
    pub pinned_frame: TipFrame,
    pub hover: Option<tips::Hover>,
    pub split: Option<(Item, Transfer, u16, u16)>,
    pub tactical: bool,
    pub held: bool,
    pub anchor: Option<Pos>,
    pub ping: Option<(Pos, u64)>,
    pub searching: bool,
    pub query: String,
    pub filter: usize,
    pub sort: usize,
    pub scroll: i32,
    pub page: usize,
    pub pages: usize,
    pub moving: Option<(bar::Cell, Point, &'static str)>,
    /// In pixels, as they were drawn. See [`Hud::cells`].
    pub places: Vec<(Area, bar::Cell, &'static str)>,
    pub log_scroll: usize,
    pub resize: Option<(usize, Point, [i32; 2])>,
    pub yaw: f32,
    pub spinning: bool,
    pub pointer: ui::pointer::Pointer,
    pub world: ui::world::World,
    pub details: Option<Item>,
    /// The mark of the further copy the window is about. `None` for the shown
    /// one.
    pub copy: Option<u64>,
    pub slots: Vec<resume::SlotInfo>,
    pub playtest: Option<std::path::PathBuf>,
    pub browsing_playtest: bool,
    pub confirm_slot: Option<Action>,
    pub slot_message: String,
    pub drag: Option<(Action, (i32, i32))>,
    /// In pixels, as they were drawn. See [`Hud::regions`].
    pub zones: Vec<(Area, Action)>,
    /// Mouse events that wait for the picture of a window that just opened or closed.
    pub late: Vec<vtm_platform::input::MouseEvent>,
    /// The mouse in pixels, and the pixels of a unit in the last frame.
    pub mouse: [f32; 2],
    pub unit: f32,
    /// The unit the input names for the pointer. The screen need not have a
    /// whole number of units, so on its right side this can be another one
    /// than the pixels say.
    pub named: Point,
}
impl Hud {
    /// Takes the place of the pointer, 0 to 1 of the picture.
    pub fn point(&mut self, layout: interface::Layout, share: (f32, f32)) {
        self.mouse = layout.pointer(share);
        self.unit = layout.scale;
        self.named = (
            (share.0 * layout.size.0 as f32) as i32,
            (share.1 * layout.size.1 as f32) as i32,
        );
    }
    /// What lies under a unit of the interface. Where the pointer is in this
    /// unit, its exact place counts.
    pub fn hit(&self, at: Point) -> Option<Action> {
        if self.over_card(at) {
            return Some(Action::Block);
        }
        let pixel = self.pixel(at);
        // What was drawn later lies on top.
        let zone = self.zones.iter().rev().find(|z| under(z.0, pixel));
        zone.map(|z| z.1)
    }
    /// The pixels of a unit. Before the first picture it is one.
    fn scale(&self) -> f32 {
        if self.unit > 0. { self.unit } else { 1. }
    }
    /// The unit of the old interface a pixel lies in.
    pub fn old_units(&self, at: [f32; 2]) -> Point {
        let [x, y] = at.map(|v| (v / self.scale()).floor() as i32);
        (x, y)
    }
    pub fn pixel(&self, (x, y): Point) -> [f32; 2] {
        let unit = self.scale();
        let middle = [x, y].map(|v| (v as f32 + 0.5) * unit);
        let near = |k: usize| (self.mouse[k] - middle[k]).abs() <= unit * 0.52;
        if (x, y) == self.named || near(0) && near(1) {
            self.mouse
        } else {
            middle
        }
    }
    /// A place in pixels as a box of units.
    pub fn units(&self, [x, y, w, h]: Area) -> Box2 {
        let unit = |v: f32| (v / self.scale()).round() as i32;
        [
            unit(x),
            unit(y),
            unit(x + w) - unit(x),
            unit(y + h) - unit(y),
        ]
    }
    /// The click zones in units.
    pub fn regions(&self) -> impl DoubleEndedIterator<Item = (Box2, Action)> + '_ {
        self.zones.iter().map(|z| (self.units(z.0), z.1))
    }
    /// Zones in units, for a test without a picture.
    #[cfg(test)]
    pub fn lay(&mut self, zones: &[(Box2, Action)]) {
        if self.unit <= 0. {
            self.unit = 1.;
        }
        let pixels = |r: Box2| r.map(|v| v as f32 * self.unit);
        self.zones = zones.iter().map(|z| (pixels(z.0), z.1)).collect();
    }
    /// The places on the bar in units.
    pub fn cells(&self) -> impl DoubleEndedIterator<Item = (Box2, bar::Cell, &'static str)> + '_ {
        self.places.iter().map(|c| (self.units(c.0), c.1, c.2))
    }
}

impl Gate {
    /// Draws the interface into the kit of `assets`. `pointer`: its place in
    /// the picture, 0 to 1. False when there is nothing to show.
    pub(crate) fn draw(
        &mut self,
        assets: &mut crate::present::UiImages,
        pointer: (f32, f32),
    ) -> bool {
        super::launch::script::painted(assets, |assets| self.paint(assets, pointer))
    }
    fn paint(&mut self, assets: &mut crate::present::UiImages, pointer: (f32, f32)) -> bool {
        if self.units.is_empty() {
            return false;
        }
        let _count = launch::screens::Count::start();
        let layout = self.layout();
        let (mx, my) = layout.center();
        let view = self.screen(pointer);
        self.hud.point(layout, pointer);
        let mut spots = self.begin_picture(layout.pixels);
        let mut c = Canvas::new(assets, view);
        let cursor = c.cursor;
        if self.departs() {
            c.rect(c.whole(), 0xff00_0000);
            self.hud.clear_hover();
            self.hud.pointer.kind = None;
            c.finish(&mut self.hud.zones, &mut self.hud.places);
            self.take_spots(spots);
            return true;
        }
        // The editor pauses the arrival fade. Never grade a room through
        // a frozen, translucent loading curtain. Resume it on return to play.
        if self.story.threshold_ms > 0 && self.panel == Panel::World && !self.lab.preview {
            let alpha = 155 * self.story.threshold_ms / 900;
            c.rect(c.whole(), (alpha << 24) | 0x100d17);
        } else if let Some(veil) = self.story.veil()
            && !self.lab.preview
            && !self.cinematic()
            && self.panel == Panel::World
        {
            // The world after a scene comes back as the scene came.
            c.rect(c.whole(), veil);
        }
        self.script_veil(&mut c);
        if self.lab.preview || self.cinematic() {
            if self.lab.preview {
                self.light_panel(&mut c);
                c.anchor(0, 0);
            } else {
                self.matte(&mut c);
                if let Some(dark) = self.story.dark() {
                    c.rect(c.whole(), dark);
                }
                self.show_scene(&mut c);
            }
            c.anchor(0, 0);
            if self.story.shop.is_some() && !self.lab.preview {
                self.paint_tooltips(&mut c);
            } else {
                self.hud.clear_hover();
            }
            c.cells.clear();
            self.adopt(&mut spots, &c.regions, ui::Surface::Screen);
            self.paint_over(&mut c, &mut spots);
            c.finish(&mut self.hud.zones, &mut self.hud.places);
            self.take_spots(spots);
            // In a film the pointer rests with the hand.
            let still = !self.lab.preview
                && self.subtitled()
                && self.story.shop.is_none()
                && self.panel == Panel::World
                && !self.story.talk.as_ref().is_some_and(|t| t.waiting)
                && self.ui.screen.windows.talk.awake() == 0.;
            let shown = !still && (!self.lab.preview || !self.lab.hidden);
            let kind = if self.backdrop().is_some() {
                self.pointer_kind()
            } else {
                ui::pointer::Kind::Point
            };
            self.hud.pointer.kind = shown.then_some(kind);
            self.paint_pointer(&mut c);
            return true;
        }
        if self.panel == Panel::World && self.hud.hidden {
            self.hud.clear_hover();
            self.hud.pointer.kind = None;
            c.finish(&mut self.hud.zones, &mut self.hud.places);
            self.take_spots(spots);
            return true;
        }
        // Zones up to here stand in the world, the later ones on the screen.
        let mut world = 0;
        // So many are in the list already.
        let mut listed = 0;
        if self.editing() {
            self.world_marks(&mut c);
            c.anchor(mx, 0);
            if !self.new_screen() {
                self.initiative(&mut c);
            }
            // Keep the battlefield visible without leaving hidden controls
            // live behind the contextual bar. Only direct strikes use actors.
            if matches!(self.panel,Panel::Targeting(_,_,origin) if origin!=targeting::Origin::Planner)
            {
                c.regions
                    .retain(|(_, action)| matches!(action,Action::Target(j) if self.target_choice(*j).is_some()));
            } else {
                c.regions.clear();
                c.tip = None;
                c.overflow = None;
            }
            // The chosen tray stays visible. Editing a combination should
            // never accidentally fire the move behind the editor.
            c.anchor(0, 0);
            let first = c.regions.len();
            world = first;
            if self.paint_screen(&mut c, &mut spots) {
                listed = c.regions.len();
            } else {
                self.hotbar(&mut c);
            }
            for (r, cmd) in &mut c.regions[first..] {
                let switching =
                    matches!(self.panel, Panel::Targeting(_, _, targeting::Origin::World))
                        && matches!(
                            cmd,
                            Action::Select(Attack::Strike | Attack::Shot | Attack::Throw)
                        );
                if !switching && !matches!(cmd, Action::Tab(_) | Action::Adjust(_) | Action::Close)
                {
                    if under(*r, view.pointer) {
                        c.tip = None;
                        c.overflow = None;
                    }
                    *cmd = Action::Block;
                }
            }
            let (x, y) = self.dock_origin();
            c.anchor(x, y);
            match self.panel {
                Panel::Targeting(..) if self.new_screen() => {}
                Panel::Targeting(i, k, origin) => self.targeting_panel(&mut c, i, k, origin),
                Panel::Maneuvers(page) => self.maneuvers(&mut c, page),
                Panel::Planner => self.planner(&mut c),
                Panel::Feeding(_) if self.new_screen() => {}
                Panel::Feeding(src) => self.feeding_panel(&mut c, src),
                _ => unreachable!(),
            }
        } else if matches!(self.panel, Panel::World | Panel::Context(..)) {
            self.world_marks(&mut c);
            world = c.regions.len();
            if self.paint_screen(&mut c, &mut spots) {
                listed = c.regions.len();
            } else {
                c.anchor(mx, 0);
                self.initiative(&mut c);
                c.anchor(layout.dx, 0);
                self.minimap(&mut c);
                c.anchor(0, 0);
                self.hotbar(&mut c);
            }
            c.anchor(0, 0);
            if let Panel::Context(i, x, y) = self.panel {
                (world, listed) = (0, 0);
                self.context(&mut c, i, x, y);
            }
            if self.phase == Phase::Defeat && !ui::windows::parts::menus::ends(self) {
                c.anchor(mx, my);
                self.result(&mut c);
            }
        } else {
            if self.panel == Panel::HudSize && !self.startup {
                // Draw the live layout behind the editor but never forward
                // input (including drag targets) to the underlying actions.
                if !self.paint_screen(&mut c, &mut spots) {
                    c.anchor(mx, 0);
                    self.initiative(&mut c);
                    c.anchor(0, 0);
                    self.hotbar(&mut c);
                }
                c.regions.clear();
                c.cells.clear();
                c.tip = None;
                c.overflow = None;
            }
            c.anchor(mx, my);
            self.overlay(&mut c);
        }
        if let Some((item, deposit, n, total)) = self.hud.split {
            // This and the menu of a foe take all other zones away.
            (world, listed) = (0, 0);
            c.anchor(mx, my);
            self.count_dialog(&mut c, item, deposit, n, total);
        }
        c.anchor(0, 0);
        self.paint_tooltips(&mut c);
        if let Some((_, (x, y), icon)) = self.hud.moving {
            if (cursor.0 - x).abs() + (cursor.1 - y).abs() >= 6 {
                // It follows the pointer, not the units.
                let [x, y] = c.pointer();
                let r = [x - 23., y - 23., 46., 46.];
                c.rect(r, 0xed151219);
                c.border(r, MINT);
                c.icon(icon, [x - 20., y - 20., 40., 40.], 1.2);
            }
        } else if let Some((a, (x, y))) = self.hud.drag
            && (cursor.0 - x).abs() + (cursor.1 - y).abs() > 6
        {
            let i = match a {
                Action::Slot(s) => self.campaign.bag.get(s),
                Action::Item(i) | Action::Copy(i, _) => Some(i),
                _ => None,
            };
            if let Some(i) = i {
                let [x, y] = c.pointer();
                c.icon(i.icon(), [x - 20., y - 20., 40., 40.], 1.);
            }
        }
        let marks = c.regions.get(listed..world).unwrap_or_default();
        self.adopt(&mut spots, marks, ui::Surface::World);
        let rest = &c.regions[listed.max(world)..];
        self.adopt(&mut spots, rest, ui::Surface::Screen);
        self.paint_over(&mut c, &mut spots);
        c.finish(&mut self.hud.zones, &mut self.hud.places);
        self.take_spots(spots);
        self.hud.pages = c.pages;
        self.hud.page = self.hud.page.min(c.pages.saturating_sub(1));
        self.hud.pointer.kind = Some(match self.hud.hit(cursor) {
            _ if self.new_screen() => self.pointer_kind(),
            Some(Action::Target(i)) if i > 0 => ui::pointer::Kind::Attack,
            Some(Action::Site(_)) => ui::pointer::Kind::Use,
            _ => ui::pointer::Kind::Point,
        });
        // The last frame stays on screen while the next level streams in.
        // Confirm the door click without covering the party or hotbar.
        if let Some(next) = self.reload.as_ref()
            && self.panel == Panel::World
            && next.title() != self.campaign.title()
        {
            let x = layout.size.0 as i32 / 2;
            let name = next.title();
            let half = (c.width(TITLE, name) / 2 + 42).max(116);
            let band = [x - half, 28, 2 * half, 66];
            c.panel(band);
            c.gem(x - half + 16, 61, 6);
            c.gem(x + half - 16, 61, 6);
            c.center(x, 53, "LOADING", AMBER, SMALL);
            c.center(x, 77, name, IVORY, TITLE);
        } else {
            self.paint_pointer(&mut c);
        }
        c.prepare();
        true
    }
    /// Who has a tile in the turn order, and how many tiles stand before the
    /// torch bearer if she acts too.
    pub(super) fn turn_tiles(&self) -> (Vec<usize>, Option<usize>) {
        // A free ambush adds an action, not a second portrait. Once
        // spent, show that combatant in the normal initiative position.
        let opening = self.rules.ambusher().is_some_and(|(_, free)| free);
        let visible = |(n, i): (usize, &usize)| {
            self.units[*i].alive()
                && if opening {
                    n == 0 || self.order.first() != Some(i)
                } else {
                    n != 0 || !self.order[1..].contains(i)
                }
        };
        let live: Vec<usize> = self
            .order
            .iter()
            .enumerate()
            .filter_map(|(n, i)| visible((n, i)).then_some(*i))
            .collect();
        let ally = self.torch_slot().map(|slot| {
            self.order[..slot]
                .iter()
                .enumerate()
                .filter(|&pair| visible(pair))
                .count()
        });
        (live, ally)
    }
    /// What happens at this moment of the fight, in a word or a name.
    pub(super) fn turn_status(&self) -> &'static str {
        match self.phase {
            _ if !self.waking.1.is_empty() => "Rising",
            Phase::Player if self.rules.surprise.is_some() => "Ambush",
            Phase::Enemy if self.rules.enemy_ambush.is_some() => "Ambush",
            Phase::Enemy if self.units[self.current()].unseen() => "Unseen",
            Phase::Player if self.beast_rides() => self.beast_title(HERO),
            Phase::Player if self.late_action() => "Celerity",
            Phase::Player if self.rules.extra.is_some() => "Follow-up",
            Phase::React => "Defense",
            Phase::Player => "Your turn",
            Phase::Ally => "Anezka   /   Torch",
            Phase::Defeat => "Defeat",
            _ => self.units[self.current()].name(),
        }
    }
    fn initiative(&self, c: &mut Canvas) {
        if self.phase == Phase::Explore {
            return;
        }
        let (live, ally) = self.turn_tiles();
        let side = self.settings.initiative_px;
        let step = side + 10;
        let start = 640 - (live.len() as i32 + i32::from(ally.is_some())) * step / 2;
        if let (Some(a), Some(k)) = (&self.ally, ally) {
            let on = self.phase == Phase::Ally;
            let x = start + step * k as i32;
            let y = if on { 14 } else { 8 };
            let r = [x, y, side + 2, side + 10];
            c.rect([x - 3, y - 3, side + 8, side + 16], 0xb5070508);
            c.bust(portrait::Face::Anezka, [x + 1, y + 1, side, side], a.acted);
            c.rect(
                [x + 1, y + side + 1, side, 8],
                if a.acted { EDGE } else { MINT },
            );
            c.border(r, if on { SILVER } else { MINT });
            if on {
                c.border([x - 2, y - 2, side + 6, side + 14], AMBER);
            }
            c.initiative_coin((x + 5, y + 7), a.score, if on { SILVER } else { RIM });
            c.disc(x + side - 9, y + side - 7, 12, INK);
            c.icon(
                Item::Torch.icon(),
                [x + side - 20, y + side - 18, 22, 22],
                1.,
            );
            c.tooltip(
                r,
                "Anezka   /   Ally",
                vec![
                    "Torch   /   1 aggravated level on hit".into(),
                    "Acts on her own   /   Dexterity 2 + Melee 1".into(),
                ],
            );
        }
        for (k, i) in live.iter().copied().enumerate() {
            let u = &self.units[i];
            let on = self.phase != Phase::Ally && i == self.current();
            let x = start + step * (k as i32 + i32::from(ally.is_some_and(|s| k >= s)));
            let y = if on { 14 } else { 8 };
            let colour = if i < self.team() { MINT } else { RED };
            let r = [x, y, side + 2, side + 10];
            if u.unseen() {
                c.rect(r, INK);
                c.border(r, if on { SILVER } else { EDGE });
                c.emblem(
                    vitae::Power::Unseen.icon(),
                    [x + 4, y + 4, side - 6, side - 6],
                    0.7,
                    DIM,
                );
                c.center(x + side / 2, y + side / 2 + 10, "?", IVORY, DISPLAY);
                c.initiative_coin((x + 5, y + 7), u.score, DIM);
                c.tooltip(
                    r,
                    "Obfuscate",
                    vec!["Reveals on attack. Active Auspex may pierce it.".into()],
                );
                c.zone(r, Action::Block);
                continue;
            }
            let hot = c.zone(r, Action::Target(i));
            c.rect([x - 3, y - 3, side + 8, side + 16], 0xb5070508);
            c.bust(u.portrait(), [x + 1, y + 1, side, side], u.acted && !on);
            c.health_strip([x + 1, y + side + 1, side, 8], u.f, RUBY);
            c.border(r, if on || hot { SILVER } else { colour });
            if on || hot {
                c.border([x - 2, y - 2, side + 6, side + 14], RIM);
            }
            if self.marked_foe() == Some(i) {
                c.gem(x + side / 2 + 1, y + side + 9, 6);
            }
            c.initiative_coin((x + 5, y + 7), u.score, if on { SILVER } else { RIM });
            if let Some(icon) = self.stance(i) {
                icon.draw(c, (x + side - 7, y + side - 10));
            }
            c.tooltip(
                r,
                u.name(),
                vec![
                    if matches!(self.panel, Panel::Targeting(..)) {
                        match self.target_choice(i) {
                            Some((_, true)) => "Click to aim at this foe".into(),
                            Some((_, false)) => "Click to attack".into(),
                            None if i < self.team() => "Initiative order".into(),
                            None => "Out of reach or unavailable".into(),
                        }
                    } else if self.phase == Phase::React && i == self.current() {
                        self.response_title()
                    } else if let Some(marks::Stance::Power(art)) = self.stance(i) {
                        format!("Ready   /   {}", art.label())
                    } else if i == 0 {
                        "Click for inventory".into()
                    } else if i < self.team() && self.turns[i - 1].guard != Defense::None {
                        "Defending".into()
                    } else if let Some(text) = self.plan_text(i) {
                        text
                    } else if self.usable(Action::Delay) && self.can_wait_for(i) {
                        "Right-click to wait for this turn.".into()
                    } else {
                        "Right-click for actions".into()
                    },
                    if (u.f.ghoul || u.f.vampire) && u.f.aggravated > 0 {
                        format!("{}   /   {} aggravated", u.f.wound(), u.f.aggravated)
                    } else {
                        format!("Initiative {}    /    {}", u.score, u.f.wound())
                    },
                    format!(
                        "{} health left    /    {:.1} m",
                        u.f.health().saturating_sub(u.f.wounds),
                        self.range(i) / METRE
                    ),
                ],
            );
            let icon = self.settings.badge_px.min((step - 3) / 3);
            self.buff_row(c, i, [x + (side + 2 - 3 * icon) / 2, y + step, 3, 1], icon);
        }
        let s = format!("Round {}    /    {}", self.round, self.turn_status());
        let w = c.width(BODY, &s) + 38;
        c.rect([640 - w / 2, side + 49, w, 23], 0xc20a090a);
        c.center(
            640,
            side + 66,
            &s,
            if self.phase == Phase::React {
                RED
            } else {
                SILVER
            },
            BODY,
        );
    }
    fn ward_mark(c: &mut Canvas, x: i32, y: i32, bit: u8, filled: bool, flash: bool) {
        let tint = if flash {
            0xffff9671
        } else if !filled {
            0xff938a82
        } else {
            match bit {
                1 => 0xffff7863,
                2 => 0xff76ebb0,
                _ => 0xff8fcaff,
            }
        };
        c.diamond(x, y, 11, INK);
        match bit {
            1 => {
                c.diamond(x, y, 7, tint);
                c.diamond(x, y, 4, INK);
            }
            2 => {
                let (x, y) = (x as f32 + 0.5, y as f32 - 0.5);
                for (top, bottom, half, ink) in [(-6., 5.5, 5.8, tint), (-2.2, 3.5, 2.8, INK)] {
                    let base = y + bottom;
                    c.shape(&[(x, y + top), (x + half, base), (x - half, base)], ink);
                }
            }
            _ => {
                c.rect([x - 5, y - 5, 11, 11], tint);
                c.rect([x - 3, y - 3, 7, 7], INK);
            }
        }
        if filled {
            c.diamond(x, y + 1, 1, tint);
        }
    }
    /// The marks of the seals over the things that belong to them. `w`: how wide
    /// the name between them is.
    pub(super) fn wards(&self, c: &mut Canvas, key: usize, (x, y): Point, w: i32) {
        if let prague::Room::Place(n @ 58..=62) = self.campaign.journey.room {
            let a = &self.campaign.journey.story.hex;
            let flash = self.story.seal_ms > 0;
            let bit = match (n, key) {
                (59, 513) | (60, 156) => 1,
                (59, 514) | (62, 296) => 2,
                (59, 515) | (61, 311) => 4,
                _ => 0,
            };
            if bit != 0 {
                Self::ward_mark(c, x - w / 2 - 9, y - 5, bit, true, false);
            }
            if n == 59 && matches!(key, 58 | 54) {
                for (off, bit) in [(-23, 1), (0, 2), (23, 4)] {
                    Self::ward_mark(
                        c,
                        x + off,
                        y - 28,
                        bit,
                        a.found & bit != 0,
                        flash && a.found & bit == 0,
                    );
                    if a.inlaid & bit != 0 {
                        c.rect([x + off - 4, y - 19, 9, 2], MINT);
                    }
                }
            }
            if flash && n == 58 && key == 513 {
                c.ring(x, y - 5, 16 + (880 - self.story.seal_ms as i32) / 36, RED);
            }
        }
    }
    fn world_marks(&self, c: &mut Canvas) {
        let v = &self.hud.views;
        if let Some((at, end)) = self.hud.ping
            && v.elapsed < end
            && let Some((x, y)) = v.screen(at)
        {
            c.line((x, y), (x, y - 64), SILVER);
            c.diamond(x, y - 64, 11, INK);
            c.diamond(x, y - 64, 8, MINT);
            c.ring(x, y, 18, SILVER);
            c.ring(x, y, 9 + ((end - v.elapsed) / 34 % 23) as i32, MINT);
        }
        // In a fight the things stay quiet: only their place answers the pointer.
        let quiet = self.phase == Phase::Player;
        let new = self.new_screen();
        if new && (quiet || self.phase == Phase::Explore) && self.reload.is_none() {
            self.site_zones(c);
        } else if (quiet || self.phase == Phase::Explore) && self.reload.is_none() {
            for (i, s) in self.sites.iter().enumerate() {
                if s.kind == SiteKind::Dropped || !v.near.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let pickup = self
                    .map
                    .pickups
                    .get(&s.key)
                    .filter(|_| s.kind == SiteKind::Loot || s.container);
                let mut at = pickup.map_or(s.at, |p| p.target);
                at[2] += match s.kind {
                    _ if pickup.is_some() => {
                        if s.container {
                            44.
                        } else {
                            14.
                        }
                    }
                    SiteKind::Prague(prague::Visit::Door(_)) => 148.,
                    SiteKind::Prague(prague::Visit::Sword) => 95.,
                    SiteKind::Prague(_) => 140.,
                    _ => 45.,
                };
                let Some((x, y)) = v.screen(at) else { continue };
                let near = !quiet && self.nearby() == Some(i);
                let full = near
                    || self.hud.labels
                    || inside([x - 30, y - 30, 60, 60], c.cursor)
                    || !quiet && s.kind != SiteKind::Loot && !s.container;
                let label = if matches!(s.kind, SiteKind::Prague(_)) {
                    s.name.to_owned()
                } else if near {
                    format!("[{}]  {}", self.keys.hint(Bind::Slot12), s.name)
                } else {
                    s.name.into()
                };
                let w = if full { c.width(BODY, &label) + 20 } else { 24 };
                // A top-down camera projects a gate label right onto the
                // character standing in its threshold. Move the label only.
                let origin_y = y;
                let mut head = self.hero().at;
                head[2] += 72.;
                let y = if full
                    && let Some((hx, hy)) = v.screen(head)
                    && (x - hx).abs() < w / 2 + 21
                    && (y - hy).abs() < 40
                    && hy > 65
                {
                    hy - 44
                } else {
                    y
                };
                let r = [x - w / 2, y - 16, w, 22];
                if pickup.is_none()
                    && matches!(s.kind,SiteKind::Prague(v) if !matches!(v,prague::Visit::Door(_)|prague::Visit::Sword))
                {
                    c.zone([x - 21, origin_y, 42, 93], Action::Site(i));
                } else if let Some(p) = pickup
                    && let Some((tx, ty)) = v.screen(p.target)
                {
                    let r = if s.container { 28 } else { 17 };
                    c.zone([tx - r, ty - r, 2 * r, 2 * r], Action::Site(i));
                }
                c.zone(r, Action::Site(i));
                if full {
                    c.rect(r, 0xdc0d0a09);
                    c.center(x, y, &label, SILVER, BODY);
                    self.wards(c, s.key, (x, y), w);
                } else if !quiet {
                    c.diamond(x, y - 6, 7, INK);
                    c.diamond(x, y - 6, 5, SILVER);
                    c.diamond(x, y - 6, 3, EDGE);
                }
            }
        }
        if self.hud.labels
            || matches!(
                self.hud.hit(c.cursor),
                Some(Action::Blood(
                    vitae::Power::Hordes
                        | vitae::Power::Art(discipline::Art::Seal | discipline::Art::Familiar)
                ))
            )
        {
            for &p in &v.bones {
                if let Some((x, y)) = v.screen(p) {
                    c.ring(x, y, 13, INK);
                    c.ring(x, y, 12, MINT);
                    c.diamond(x, y - 25, 16, INK);
                    c.diamond(x, y - 25, 14, SEA);
                    c.icon(vitae::Power::Hordes.icon(), [x - 10, y - 35, 20, 20], 1.2);
                }
            }
        }
        self.unit_marks(c);
        self.boss_marks(c);
        // The new screen has marks on the floor and names of its own.
        if !new {
            self.travel_marks(c);
            self.kept_mark(c);
            self.ground_marks(c);
        }
    }
}
impl Gate {
    pub(super) fn marked_foe(&self) -> Option<usize> {
        if self.phase == Phase::Ally {
            return self.ally.as_ref()?.target();
        }
        match self.panel {
            Panel::Targeting(i, _, _) if self.phase != Phase::React => Some(i),
            _ => self.plan_target(),
        }
    }

    pub(super) fn hint(&self, a: Action) -> Vec<String> {
        if let Some(roll) = self.dice_hint(a, false) {
            return roll;
        }
        match a {
            Action::Plan(p) => {
                let mut lines = vec![self.plan_odds(p)];
                if let Some(blurb) = self.plan_blurb(p) {
                    lines.push(blurb.into());
                }
                lines.extend(self.relic_words(p, self.plan_target()));
                if !self.can_plan(p) {
                    lines.push(self.plan_reason(p).into());
                }
                lines
            }
            Action::ToggleTurns => vec![
                "Walk freely or in turns.".into(),
                "Combat follows initiative automatically.".into(),
            ],
            Action::Aim => vec![
                "Spend your turn aiming at one target.".into(),
                if self.campaign.bag.gun().is_some() {
                    "Single shot only. Up to three turns.".into()
                } else {
                    "Gain one archery die each turn, up to three.".into()
                },
                "Moving or defending breaks your aim.".into(),
            ],
            Action::Delay => {
                let mut lines = vec!["Move to the end of initiative this round.".into()];
                lines.extend(self.relic_words(Plan::Delay, None));
                lines.push("Available before you move or act.".into());
                lines
            }
            Action::Sprint => vec![
                "Spend your action to double your movement.".into(),
                "Unavailable when badly wounded.".into(),
            ],
            Action::Examine => vec!["Inspect the target. Right-click a portrait or a foe.".into()],
            Action::Supplies => vec![
                "Find reachable equipment, then supplies.".into(),
                "Walking stops if foes spot you.".into(),
            ],
            Action::Guide if self.campaign.city() && self.phase == Phase::Explore => vec![
                self.campaign.objective().into(),
                "Right-click to stop walking.".into(),
            ],
            Action::Guide => vec![
                "Approach your target or scout the next fight.".into(),
                "Right-click to stop walking.".into(),
            ],
            Action::Interact => vec!["Open a cache, pull a lever or enter a passage.".into()],
            Action::Item(i) => vec![
                i.description(self.campaign.double_health).into(),
                format!("Owned    {}", self.campaign.bag.count(i)),
            ],
            Action::Blood(p) => self.blood_tip(p),
            Action::Heal if self.campaign.vitae().is_some() => self.blood_tip(vitae::Power::Mend),
            Action::Heal => vec!["Drink the smallest elixir that covers your wounds.".into()],
            Action::Next => vec!["Select the next foe in initiative order.".into()],
            Action::End if self.phase == Phase::React => {
                if let Some(prompt) = self.trade_prompt() {
                    return vec![
                        prompt.into(),
                        "Use your turn to trade blows without a defense on either side.".into(),
                    ];
                }
                let mut lines = vec!["Accept the incoming attack. Keep your action.".into()];
                lines.extend(self.kept_words());
                lines
            }
            Action::End => {
                let mut lines = vec!["Pass initiative to the next combatant.".into()];
                lines.extend(self.parting_words());
                lines
            }
            Action::Restart => vec!["Reload the save from before the fight.".into()],

            _ => vec![],
        }
    }
    /// Match the blood meter and Willpower jewels. Keep costs in the
    /// upper corner so the favourite pin, active gem and ranks can coexist.
    fn spell_marks(&self, c: &mut Canvas, r: Box2, p: vitae::Power, lit: bool) {
        use vitae::Power;
        let [x, y, w, h] = r;
        let rank = i32::from(self.power_dots(p));
        let (cx, cy) = (x + w - 7, y + 7);
        let dismiss = p == Power::Art(discipline::Art::WolfForm) && self.hero().wild().in_form();
        if p.costs_blood() && !dismiss {
            let ink = if lit { 0xffff7972 } else { 0xff98525d };
            c.disc(cx, cy + 1, 4, INK);
            c.diamond(cx, cy - 1, 4, INK);
            c.disc(cx, cy + 1, 3, ink);
            c.drop(cx, cy - 4, cy + 1, 3, ink);
            if lit {
                c.rect([cx - 1, cy, 1, 1], IVORY);
            }
        } else if matches!(p,Power::Art(a) if a.spends_will()) {
            c.disc(cx, cy, 5, INK);
            c.gem(cx, cy, 4);
        }
        let spent = if p == Power::Celerity {
            i32::from(self.hero().condition.powers.speed)
        } else {
            0
        };
        let step = if w >= 34 { 5 } else { 4 };
        for n in 0..rank {
            let dx = x + w / 2 + (2 * n - rank + 1) * step / 2;
            let dy = y + h - 6;
            c.disc(dx, dy, 2, INK);
            c.disc(
                dx,
                dy,
                1,
                if n < spent {
                    MINT
                } else if lit {
                    0xffffdaa2
                } else {
                    0xff988982
                },
            );
        }
    }

    pub(super) fn square(
        &self,
        c: &mut Canvas,
        r: Box2,
        key: &str,
        name: &str,
        icon: &'static str,
        a: Action,
    ) {
        let [x, y, w, h] = r;
        let active = self.usable(a);
        let hot = c.zone(r, a);
        let armed = matches!(a, Action::Select(k) if self.armed == Some(k))
            || matches!(a, Action::Blood(p) if self.power_lit(p));
        let (accent, rim) = match a {
            Action::Item(_) | Action::Heal | Action::Select(Attack::Water | Attack::Stake) => {
                (0x67472a, AMBER)
            }
            Action::Blood(_) => (0x7d192d, 0xffffb894),
            Action::Defend(_) => (0x236269, MINT),
            Action::Plan(Plan::Pair(..) | Plan::Series(_)) => (0x60432f, AMBER),
            Action::Select(_) => (0x7d192d, 0xffe6d9cd),
            _ => (0x613656, 0xffe1cce3),
        };
        c.rect(r, if hot { 0xff492230 } else { 0xff100f18 });
        let lit = active || hot || armed;
        // A low coloured centre and a narrow brass or silver bevel leave
        // room for the original silhouettes at all three icon sizes.
        c.rise(
            [x + 1, y + 1, w - 2, h - 2],
            accent,
            if lit { 186. } else { 85. },
        );
        let bright = if hot {
            1.38
        } else if active {
            1.18
        } else {
            0.86
        };
        c.emblem(
            icon,
            [x + 1, y + 1, w - 2, h - 2],
            bright,
            if lit { rim } else { RIM },
        );
        let edge = if lit { shade(rim, 0.82) } else { EDGE };
        for (u, v, du, dv) in [(x + 1, y + 1, 1, 1), (x + w - 2, y + h - 2, -1, -1)] {
            c.line((u, v), (u + du * 5, v), edge);
            c.line((u, v), (u, v + dv * 5), edge);
        }
        c.border(
            r,
            if hot {
                IVORY
            } else if active {
                RIM
            } else {
                EDGE
            },
        );
        let lit = a == Action::Item(Item::Torch) && self.campaign.bag.lit;
        if armed || lit {
            c.border(
                [x - 1, y - 1, w + 2, h + 2],
                if armed { RUBY } else { AMBER },
            );
            c.border(r, if armed { IVORY } else { AMBER });
            c.gem(x + w / 2, y + h - 1, 4);
        }
        if let Action::Blood(power) = a {
            self.spell_marks(c, r, power, active || hot || armed);
        }
        self.kept_slot(c, a, r);
        if self.phase == Phase::React {
            if active {
                let color = match a {
                    Action::Defend(_) => MINT,
                    Action::Plan(Plan::Pair(..) | Plan::Series(_)) => AMBER,
                    _ => IVORY,
                };
                c.border(r, color);
                c.border(
                    [x + 1, y + 1, w - 2, h - 2],
                    (color & 0x00ffffff) | 0x88000000,
                );
                c.diamond(x + w / 2, y + 2, 4, INK);
                c.diamond(x + w / 2, y + 2, 3, color);
            } else {
                c.rect([x + 1, y + 1, w - 2, h - 2], 0x62070712);
            }
        }
        let qty = match a {
            Action::Select(Attack::Shot) => Some(Item::Arrow),
            Action::Select(Attack::Water) => Some(Item::Holy),
            Action::Select(Attack::Stake) => Some(Item::Stake),
            Action::Heal => self.best_heal(),
            Action::Item(i) if i != Item::Torch || self.campaign.bag.count(i) > 1 => Some(i),
            _ => None,
        };
        if let Some(i) = qty {
            let n = self.campaign.bag.count(i);
            let amount = c.width(SMALL, &n.to_string()) + 6;
            c.rect([x + w - amount - 1, y + h - 14, amount, 13], 0xee0e0b0a);
            c.rect(
                [x + w - amount - 1, y + h - 14, amount, 1],
                shade(rim, 0.68),
            );
            c.right(
                x + w - 3,
                y + h - 3,
                &n.to_string(),
                if n > 0 { IVORY } else { RED },
                SMALL,
            );
        }
        if hot {
            let responding = self.phase == Phase::React && !active;
            let mut lines = if responding {
                vec![
                    match a {
                        Action::Plan(p) => self.plan_reason(p),
                        Action::Defend(d) => self.plan_reason(Plan::Guard(d)),
                        _ => "Defend or keep your turn first.",
                    }
                    .to_owned(),
                ]
            } else {
                self.hint(a)
            };
            if !active && !responding {
                match a {
                    Action::Item(i) => {
                        if let Some(reason) = self.item_reason(i) {
                            lines.insert(0, reason.into());
                        }
                    }
                    Action::Select(k @ (Attack::Water | Attack::Stake)) => {
                        lines.insert(0, self.attack_item_reason(k).into());
                    }
                    Action::Plan(_) | Action::Blood(_) => {}
                    _ => lines.push("Unavailable for this action or target.".into()),
                }
            }
            c.tooltip(
                r,
                if self.hud.labels && !key.is_empty() {
                    format!("{name}    [{key}]")
                } else {
                    name.into()
                },
                lines,
            );
        }
    }
    fn party_link(&self, c: &mut Canvas, top: i32, who: Person, waiting: bool) {
        if self.team() < 2 || self.phase != Phase::Explore || self.rules.stepping {
            return;
        }
        let r = [74, top + 8, 32, 29];
        let hot = c.zone(r, Action::Link(who));
        let ink = if waiting { AMBER } else { MINT };
        c.rect(r, if hot { 0xee39271c } else { 0xeb101018 });
        c.border(r, if hot { IVORY } else { RIM });
        let (x, y) = (90, top + 22);
        if waiting {
            for dx in [-5, 2] {
                c.rect([x + dx, y - 6, 3, 13], ink);
            }
        } else {
            for dx in [-4, 4] {
                c.ring(x + dx, y, 6, ink);
                c.ring(x + dx, y, 5, ink);
            }
        }
        let lead = self.campaign.party.lead == who;
        let (state, click) = match (waiting, lead) {
            (false, true) => ("Linked", "Click to scout alone."),
            (true, true) => ("Scouting", "Click to lead the group."),
            (false, false) => ("Following", "Click to hold position."),
            (true, false) => ("Waiting", "Click to follow."),
        };
        c.tooltip(
            r,
            format!("{}   /   {state}", who.name()),
            vec![click.into()],
        );
    }
    fn blood_meter(&self, c: &mut Canvas, y: i32, v: vitae::Vitae) {
        let cap = v.limits().0;
        c.rect([16, y, 56, 14], 0xff200e1b);
        c.rect(
            [16, y, 56 * i32::from(v.pool) / i32::from(cap.max(1)), 14],
            0xff781933,
        );
        let ink = if v.pool <= v.limits().1 { AMBER } else { IVORY };
        c.drop(22, y + 2, y + 8, 3, ink);
        c.center(49, y + 11, &format!("{}/{}", v.pool, cap), ink, SMALL);
    }
    fn hotbar(&self, c: &mut Canvas) {
        let b = &self.campaign.bag;
        let hero = self.hero();
        let hp = hero.f.health().saturating_sub(hero.f.wounds);
        let focus = self.phase == Phase::React;
        let explore = self.phase == Phase::Explore && !self.rules.stepping;
        let pc = self.phase == Phase::Player || self.rules.stepping;
        let cta = if focus {
            "Keep turn"
        } else if explore && self.campaign.city() {
            "Route"
        } else if explore {
            "Scout"
        } else {
            "End Turn"
        };
        let a = if explore { Action::Guide } else { Action::End };
        let active = self.usable(a);
        // Full silhouettes identify the party at a glance. The selected
        // character and initiative use the installation's head model.
        let h = self.settings.figure_px;
        let icon = self.settings.badge_px;
        let rail = [14, 126, 60, h + 18];
        let hot = c.zone(rail, Action::Open(Panel::Inventory));
        c.rect(rail, 0xef121217);
        c.bust(
            portrait::Face::Figure(self.campaign.party.lead),
            [16, 128, 56, h],
            false,
        );
        c.rect([16, 129 + h, 56, 13], 0xff40161e);
        c.rect(
            [
                16,
                129 + h,
                56 * i32::from(hp) / i32::from(hero.f.health()),
                13,
            ],
            RUBY,
        );
        c.center(
            44,
            139 + h,
            &format!("{hp} / {}", hero.f.health()),
            IVORY,
            SMALL,
        );
        c.border(rail, if hot { IVORY } else { RIM });
        c.diamond(44, 126, 5, SILVER);
        c.diamond(44, 126, 3, MINT);
        let party = &self.campaign.party;
        self.party_link(c, 126, party.lead, party.waiting);
        self.buff_row(c, 0, [76, 165, 3, 2], icon);
        if explore && self.team() > 1 && (party.waiting || party.others.iter().any(|m| m.waiting)) {
            let regroup = [109, 136, 78, 25];
            c.button(regroup, "Regroup", Action::Regroup, false);
            c.tooltip(regroup, "Regroup", vec!["Everyone follows.".into()]);
        }
        for (index, member) in self.campaign.party.others.iter().enumerate() {
            let u = &self.units[index + 1];
            let y = 126 + h + 72 + index as i32 * (h + 49);
            let height = h + if member.vitality.is_some() { 45 } else { 30 };
            let r = [14, y, 60, height];
            let hot = c.zone(r, Action::Focus(member.person));
            self.party_link(c, y, member.person, member.waiting);
            self.buff_row(c, index + 1, [76, y + 39, 3, 2], icon);
            c.rect(r, 0xed121217);
            c.bust(
                portrait::Face::Figure(member.person),
                [16, y + 2, 56, h],
                !u.alive(),
            );
            let life = u.f.health().saturating_sub(u.f.wounds);
            c.rect(
                [
                    16,
                    y + h + 2,
                    56 * i32::from(life) / i32::from(u.f.health()),
                    12,
                ],
                RUBY,
            );
            c.center(
                44,
                y + h + 12,
                &format!("{} / {}", life, u.f.health()),
                IVORY,
                SMALL,
            );
            if let Some(v) = member.vitality {
                self.blood_meter(c, y + h + 15, v);
            }
            c.center(44, y + height - 5, member.person.name(), SILVER, SMALL);
            c.border(r, if hot { IVORY } else { RIM });
            let mut line = vec![if self.phase == Phase::Explore {
                "Select character".into()
            } else if self.turns[index].guard != Defense::None {
                "Defending".into()
            } else if self.turns[index].rules.delayed {
                "Delayed".into()
            } else {
                "Acts on initiative".into()
            }];
            if let Some(v) = member.vitality {
                line.push(format!("Blood   {} / {}", v.pool, v.limits().0))
            }
            c.tooltip(r, member.person.name(), line);
        }
        c.tooltip(
            rail,
            self.hero().name(),
            vec![format!(
                "Open inventory    [{}]",
                self.keys.name(Bind::Inventory)
            )],
        );
        let follow = [
            if self.campaign.vitae().is_none() && hero.f.armor == 0 {
                124
            } else {
                76
            },
            214,
            64,
            25,
        ];
        c.button(
            follow,
            if self.hud.detached { "Free" } else { "Follow" },
            Action::Group,
            !self.hud.detached,
        );
        c.tooltip(
            follow,
            format!("Camera    [{}]", self.keys.name(Bind::Party)),
            vec!["Link or detach the camera.".into()],
        );
        let meter = 126 + h + 28;
        for n in 0..6 {
            if n < i32::from(self.campaign.willpower) {
                c.gem(19 + 10 * n, meter, 4);
            } else {
                c.disc(19 + 10 * n, meter, 4, INK);
                c.ring(19 + 10 * n, meter, 4, RIM);
            }
        }
        let wp = [12, meter - 8, 64, 18];
        if let Some(v) = self.campaign.vitae() {
            let r = [14, meter + 11, 60, 21];
            let hot = c.zone(r, Action::Tab(bar::POWERS));
            c.rect(r, 0xed140b10);
            c.rect(
                [
                    15,
                    meter + 12,
                    58 * i32::from(v.pool) / i32::from(v.limits().0),
                    19,
                ],
                RUBY,
            );
            c.border(r, if hot { IVORY } else { RIM });
            c.center(
                44,
                meter + 26,
                &format!("{} / {}", v.pool, v.limits().0),
                IVORY,
                SMALL,
            );
            for k in 0..i32::from(v.limits().1) {
                c.diamond(
                    38 + 12 * k,
                    meter + 37,
                    4,
                    if k < i32::from(v.allowance()) {
                        MINT
                    } else {
                        DIM
                    },
                );
            }
            c.tooltip(
                r,
                format!("Blood    {} / {}", v.pool, v.limits().0),
                vec![
                    format!("{} blood available this turn", v.allowance()),
                    "Open powers".into(),
                ],
            );
        } else if hero.f.armor == 0 {
            let r = [14, meter + 11, 108, 27];
            c.button(r, "No armour", Action::Open(Panel::Inventory), false);
            c.rect([15, meter + 36, 106, 2], RUBY);
            c.tooltip(
                r,
                "Unarmoured",
                vec![
                    if let Some(i) = b.spare_armor() {
                        format!("Equip {} in inventory.", i.name())
                    } else {
                        "Search a supply chest or check storage.".into()
                    },
                    "A mortal has no natural soak against lethal damage.".into(),
                ],
            );
        }
        let affliction = hero.hostile().spell;
        let ridden = self.beast_rides();
        let release = (ridden || affliction.is_some()) && self.can_plan(Plan::Will);
        c.zone(
            wp,
            if release {
                Action::Plan(Plan::Will)
            } else {
                Action::Open(Panel::Maneuvers(4))
            },
        );
        c.tooltip(
            wp,
            format!("Willpower    {} / 6", self.campaign.willpower),
            vec![
                self.campaign.recovery_hint(),
                if release && ridden {
                    self.rein_story().into()
                } else if release {
                    self.binding_hint()
                } else {
                    "Choose how to spend Willpower.".into()
                },
            ],
        );
        let top = self.settings.bar_top();
        let strip = [204, 592, 818, 120];
        self.field_strip(c);
        c.zone(strip, Action::Block);
        c.panel(strip);
        let tray = [331, top - 7, 633, 719 - top];
        c.zone(tray, Action::Block);
        c.panel(tray);
        if !focus && !self.following() && !self.editing() {
            let base = if explore {
                0.
            } else if pc && !hero.hostile().bound() {
                (self.remaining
                    / (self.walk_metres(HERO) * METRE).max(1.)
                    / if self.sprint { 2. } else { 1. })
                .min(1.)
            } else {
                0.
            };
            let mut lead = if let Some(k) = self.armed {
                if let Some(a) = self.rules.extra
                    && let Some(to) = self.target
                {
                    let f = self.attack_profile(k, to);
                    format!(
                        "Action {}    /    {}    /    {}d at {}",
                        a.step,
                        k.label(),
                        f.attack_pool(k),
                        k.difficulty(f, self.profile(to)),
                    )
                } else {
                    format!("{}     /     Choose a target", k.label())
                }
            } else if let Some((i, d)) = self.aim
                && pc
                && self.target == Some(i)
            {
                if let Some(g) = b.gun() {
                    format!(
                        "Aiming +{}d10 / {}",
                        g.aim(hero.f.mods.firearms, 3, d),
                        self.units[i].name()
                    )
                } else {
                    format!(
                        "Aiming +{d}d10 / {} Loose arrow",
                        self.keys.hint(Bind::Slot4)
                    )
                }
            } else if self.rules.stepping {
                format!(
                    "Turn {}   /   {} action   /   {:.1} m",
                    self.rules.steps,
                    u8::from(self.action_free()),
                    self.remaining / METRE
                )
            } else if self.in_shadow() {
                "Unseen Presence   /   Attack or interact to reveal".into()
            } else if self.silence() {
                "Silence of Death / 7 m".into()
            } else if self.rules.sneaking {
                "Hiding    /    Approach to ambush".into()
            } else if pc {
                format!(
                    "{} action     /     {:.1} m     /     {}d10 melee",
                    u8::from(self.action_free()),
                    self.remaining / METRE,
                    Self::untargeted(self.profile(HERO), Attack::Strike)
                        .attack_pool(Attack::Strike)
                )
            } else if explore && self.campaign.city() {
                format!(
                    "{}     /     {} XP     /     {} {}",
                    self.campaign.title(),
                    self.campaign.xp(),
                    b.wealth(),
                    self.campaign.currency()
                )
            } else if explore {
                format!(
                    "Explore     /     {}     /     {} slain",
                    self.campaign.title(),
                    self.campaign.total()
                )
            } else {
                self.units[self.current()].name().to_owned()
            };
            let crowd = self.outnumbered(None);
            if crowd > 0 && (focus || pc) {
                lead.push_str(&format!("    /    Outnumbered +{crowd}"));
            }
            if pc
                && let Some(s) = affliction
                && (release || s.root())
            {
                lead = self.binding_hint();
            }
            // Keep the entire declaration clear of even the widest roll log.
            let right = if self.settings.log {
                self.log_rect()[0] + self.layout().dx / 2 - 6
            } else {
                1270
            };
            let center = |width: i32| 640.min(right - (width + 1) / 2);
            let sy = top - 34;
            if pc || explore {
                self.gun_tray(c, top, right);
            }
            if explore || pc {
                let planner =
                    pc && self.action_free() && self.phase == Phase::Player && !self.late_action();
                let lead = c.fit(
                    &lead,
                    BODY,
                    if planner {
                        380
                    } else if self.settings.log {
                        485
                    } else {
                        688
                    },
                );
                let width = (c.width(BODY, &lead) + 65).max(276);
                let cx = if planner || explore {
                    let extra = if planner { 284 } else { 116 };
                    let mid = center(width + extra) - extra / 2;
                    let x = mid + width / 2 + 5;
                    let key = self.keys.hint(Bind::Skills);
                    let moves = format!("More {key}");
                    let r = [x, sy, 110, 25];
                    c.button(
                        r,
                        if c.width(BODY, &moves) <= 100 {
                            moves.as_str()
                        } else {
                            "More"
                        },
                        Action::Open(Panel::Maneuvers(0)),
                        false,
                    );
                    c.tooltip(
                        r,
                        format!("All moves    {key}"),
                        vec!["Melee, defense, ranged attacks, tactics and resources.".into()],
                    );
                    if planner {
                        self.plan_button(c, [x + 116, sy, 161, 25]);
                    }
                    mid
                } else {
                    center(width)
                };
                let x = cx - width / 2;
                let r = [x, sy, width, 25];
                if release && pc {
                    self.release_button(c, r);
                } else {
                    c.zone(r, Action::Block);
                    c.rect(r, 0xe0161519);
                    c.border(r, RIM);
                    c.diamond(
                        x + 14,
                        sy + 12,
                        6,
                        if self.action_free() { IVORY } else { EDGE },
                    );
                    c.center(cx, sy + 17, &lead, SILVER, BODY);
                }
                if pc {
                    c.rect(
                        [x + 1, sy + 22, ((width - 2) as f32 * base) as i32, 2],
                        RUBY,
                    );
                }
            }
            let note = self
                .nearby()
                .filter(|_| explore && self.walk.is_none())
                .map(|i| self.site_words(i))
                .or_else(|| {
                    let (who, (to, k)) = std::iter::once(&self.rules)
                        .chain(self.turns.iter().map(|t| &t.rules))
                        .enumerate()
                        .find_map(|(i, r)| r.opening.map(|x| (i, x)))?;
                    let target = self.units.get(to).filter(|u| u.alive())?;
                    Some(format!(
                        "{}    /    {}  →  {}",
                        self.units[who].name(),
                        k.label(),
                        target.name()
                    ))
                })
                .unwrap_or_else(|| self.note.clone());
            let note = c.fit(&note, BODY, if self.settings.log { 500 } else { 650 });
            let w = c.width(BODY, &note) + 24;
            let cx = center(w);
            if !focus
                && self.reload.is_none()
                && !note.is_empty()
                && !(self.settings.objective && note.starts_with(self.campaign.objective()))
            {
                let y = if explore || pc { sy - 25 } else { sy };
                let r = [cx - w / 2, y, w, 22];
                if explore
                    && self.walk.is_none()
                    && let Some(i) = self.nearby()
                {
                    let hot = c.zone(r, Action::Site(i));
                    c.rect(r, if hot { 0xff532034 } else { 0xeb131018 });
                    c.border(r, if hot { IVORY } else { RIM });
                } else {
                    c.rect(r, 0xda0e0c0c);
                }
                c.center(cx, y + 16, &note, IVORY, BODY);
            }
        }
        let (x, y) = (1031, 645);
        let d = self.settings.portrait_px;
        let radius = d / 2;
        let face = [x - radius, y - radius, d, d];
        let hover = c.zone(face, Action::Open(Panel::Inventory));
        c.disc(x, y, radius + 3, INK);
        c.round_clip(x, y, radius - 3);
        c.bust(hero.portrait(), face, false);
        c.rect(
            [
                x - radius,
                y + radius - 2 - (d - 5) * i32::from(hero.f.wounds) / i32::from(hero.f.health()),
                d,
                d,
            ],
            0x8cad131b,
        );
        c.end_clip();
        c.bezel(x, y, radius, hover);
        let wound = if self.campaign.infected {
            "Fever"
        } else {
            hero.f.wound()
        };
        c.rect([x - 39, y + radius - 22, 78, 19], 0xee260f13);
        c.border([x - 39, y + radius - 22, 78, 19], RIM);
        c.center(
            x,
            y + radius - 8,
            &format!("{hp} / {}", hero.f.health()),
            IVORY,
            BODY,
        );
        c.tooltip(
            face,
            self.hero().name(),
            vec![
                format!("{wound}   /   {}", self.campaign.identity()),
                format!("Inventory   [{}]", self.keys.hint(Bind::Inventory)),
            ],
        );
        self.buff_row(c, 0, [x + radius + 2, y - 2 * icon, 2, 5], icon);
        // The character portrait opens the full equipment sheet. Keep only
        // the current weapon and the set switch next to the moves.
        let active_weapon = if b.ranged {
            b.get(Slot::Ranged)
        } else if b.sheathed {
            None
        } else {
            b.get(Slot::Main)
        };
        let weapon = [251, 603, 73, 66];
        let main = Action::Select(self.primary());
        let hot = c.zone(weapon, if focus { Action::Block } else { main });
        c.disc(287, 636, 31, INK);
        c.bezel(287, 636, 29, hot);
        c.emblem(
            active_weapon.map_or("PotenceIcon", Item::icon),
            [262, 611, 50, 50],
            if focus {
                0.50
            } else if hot {
                1.5
            } else {
                1.18
            },
            SILVER,
        );
        if hot {
            let mut lines = self.hint(main);
            if self.usable(main) && matches!(self.primary(), Attack::Strike | Attack::Shot) {
                lines.insert(0, "Choose a foe.".into());
            }
            c.tooltip(weapon, active_weapon.map_or("Unarmed", Item::name), lines);
        }
        let swap = [250, 673, 75, 29];
        let key = self.keys.name(Bind::Swap);
        let tag = if key.is_empty() {
            "Swap".into()
        } else {
            format!("Swap  {key}")
        };
        c.button(
            swap,
            if c.width(BODY, &tag) <= 69 {
                tag.as_str()
            } else {
                "Swap"
            },
            if focus {
                Action::Block
            } else {
                Action::Plan(Plan::Swap)
            },
            false,
        );
        c.tooltip(
            swap,
            "Switch weapons",
            vec![
                format!("Switch melee / ranged    [{}]", self.keys.name(Bind::Swap)),
                format!("Sheathe or draw    [{}]", self.keys.name(Bind::Sheathe)),
                b.gun().map_or_else(
                    || format!("Arrows {}", b.count(Item::Arrow)),
                    |g| b.gun_line(g),
                ),
            ],
        );
        self.action_tray(c);
        if let Some(label) = self.bond_label() {
            let rect = [435, self.settings.bar_top() - 46, 410, 39];
            if self.can_resist_bond() {
                c.button(rect, label, Action::ResistBond, true);
            } else {
                c.panel(rect);
                c.center(rect[0] + 205, rect[1] + 24, label, AMBER, BODY);
            }
        }
        let (x, y) = (181, 651);
        let r = [x - 56, y - 56, 112, 112];
        let hover = c.zone(r, a);
        c.medallion(x, y, active, hover);
        c.center(x, y + 23, cta, if active { IVORY } else { DIM }, BODY);
        c.center(
            x,
            y + 37,
            &self
                .keys
                .hint(if explore { Bind::Slot9 } else { Bind::End }),
            SILVER,
            SMALL,
        );
        c.tooltip(r, cta, self.hint(a));
        if self.editing() {
            return;
        }
        if focus {
            self.defense_bar(c);
        } else if self.following() {
            self.follow_bar(c);
        }
        // The defense and follow-up panels cover the usual action strip.
        if (focus || self.following())
            && let Some(s) = affliction
        {
            let y = self.dock_top() - 34;
            let name = s.art.label();
            let x = if focus { 95 } else { 207 };
            let w = c.width(BODY, name) + 50;
            let r = [x, y, w, 30];
            c.zone(r, Action::Block);
            c.rect(r, 0xf0161519);
            c.border(r, RIM);
            c.icon(s.art.icon(), [x + 4, y + 3, 24, 24], 1.2);
            c.txt(x + 34, y + 20, name, AMBER, BODY);
            c.tooltip(r, name, vec![s.effect().into()]);
            if release {
                self.release_button(c, [x + w + 4, y, 307, 30]);
            }
        }
        let layout = self.layout();
        c.anchor(layout.dx, layout.dy);
        self.log_button(c);
    }
    fn release_button(&self, c: &mut Canvas, r: [i32; 4]) {
        let Some(s) = self.hero().hostile().spell else {
            return;
        };
        let label = self.binding_hint();
        c.button(
            r,
            &c.fit(&label, BODY, r[2] - 14),
            Action::Plan(Plan::Will),
            true,
        );
        c.tooltip(
            r,
            s.art.label(),
            vec![
                s.effect().into(),
                "End the effect and add a success to your next action roll.".into(),
            ],
        );
    }

    /// What a click on the place in reach would do.
    pub(super) fn site_words(&self, i: usize) -> String {
        match self.sites[i].kind {
            SiteKind::Prague(prague::Visit::Door(_)) => self.barrier(i).map_or_else(
                || format!("Travel to {}", self.sites[i].name),
                str::to_owned,
            ),
            SiteKind::Prague(prague::Visit::Sword) => "Take broadsword".to_string(),
            SiteKind::Prague(prague::Visit::Event(_)) => {
                let name = self.sites[i].name;
                match name {
                    "Reliquary" | "Shem" | "Fragment of Nod" | "Vitae" | "Skull of Lamia"
                    | "Bone key" => format!("Take {name}"),
                    "Garinol’s journal" | "Mercurio’s journal" => {
                        format!("Read {name}")
                    }
                    "Garinol’s study" | "Mercurio’s chamber" => format!("Open {name}"),
                    "Ilig" | "Prince Brandl" | "Mendel" | "Garinol" | "Josef" => {
                        format!("Talk to {name}")
                    }
                    _ => name.into(),
                }
            }
            SiteKind::Prague(prague::Visit::Passage(_) | prague::Visit::Coffin) => {
                self.sites[i].name.into()
            }
            SiteKind::Prague(prague::Visit::Hunt(_)) => format!("Feed on {}", self.sites[i].name),
            SiteKind::Prague(_) => format!("Talk to {}", self.sites[i].name),
            _ => format!("{}    {}", self.keys.hint(Bind::Slot12), self.sites[i].name),
        }
    }

    pub(super) fn following(&self) -> bool {
        self.phase == Phase::Player && self.rules.extra.is_some() && !self.hero().acted
    }

    fn follow_bar(&self, c: &mut Canvas) {
        let Some(a) = self.rules.extra else { return };
        let Some(to) = self.plan_target() else { return };
        let y = self.dock_top();
        let dock = [207, y, 866, 68];
        c.zone(dock, Action::Block);
        c.panel(dock);
        let foe = &self.units[to];
        let k = a.attack;
        let f = self.attack_profile(k, to);
        let victim = self.profile(to);
        let live = (f.attack_pool(k), k.difficulty(f, victim));
        let portrait = [220, y + 10, 48, 48];
        c.bust(foe.portrait(), portrait, false);
        c.border(portrait, AMBER);
        c.txt(
            282,
            y + 28,
            &format!("{}   /   {}", a.step, k.label()),
            IVORY,
            TITLE,
        );
        c.txt(
            282,
            y + 49,
            &format!("{}    {:.1} m", foe.name(), self.range(to) / METRE),
            SILVER,
            BODY,
        );
        let changed = a.forecast.filter(|&old| old != live);
        c.txt(
            532,
            y + 28,
            &format!("{}% hit", k.hit_chance(f, victim)),
            if changed.is_some() { AMBER } else { MINT },
            TITLE,
        );
        let info = if let Some((pool, diff)) = changed {
            format!("{pool}d at {diff}   >   {}d at {}", live.0, live.1)
        } else if !self.loose(a) && (a.fixed || k == Attack::Riposte) {
            "Target locked".into()
        } else {
            "Follow-up".into()
        };
        c.txt(532, y + 49, &info, SILVER, BODY);
        let hit = [732, y + 13, 187, 42];
        let pass = [926, y + 13, 133, 42];
        if self.possible(k, to) {
            c.button(hit, k.label(), Action::QuickAttack, true);
            if inside(hit, c.cursor) {
                c.tooltip(hit, k.label(), self.attack_hint(k, Some(to), a.step, false));
            }
        } else {
            c.zone(hit, Action::Block);
            c.border(hit, EDGE);
            c.center(826, y + 39, "Out of reach", DIM, BODY);
        }
        c.button(pass, "Pass", Action::End, false);
    }

    // Work in the same 1280x720 virtual space as the tray. Its top changes
    // with the number of rows and icon scale. The picker, projected model,
    // tooltips and pointer hit boxes all use the same inset.
    pub(super) fn dock_origin(&self) -> (i32, i32) {
        let layout = self.layout();
        (layout.dx / 2, layout.dy - self.panel_lift())
    }

    fn panel_lift(&self) -> i32 {
        712 - (self.settings.bar_top() - 14)
    }
    fn editing(&self) -> bool {
        matches!(
            self.panel,
            Panel::Targeting(..) | Panel::Planner | Panel::Maneuvers(_) | Panel::Feeding(_)
        )
    }
    pub(super) fn dock_top(&self) -> i32 {
        let bottom = self.settings.bar_top() - 14;
        match self.panel {
            Panel::Planner | Panel::Maneuvers(_) => 420 - self.panel_lift(),
            Panel::Feeding(_) => 581 - self.panel_lift(),
            Panel::Targeting(..) => targeting::AREA[1] - 9 - self.panel_lift(),
            _ if self.phase == Phase::React => bottom - planner::RESPONSE_H,
            _ if self.following() => bottom - 68,
            _ => self.settings.bar_top(),
        }
    }

    pub(super) fn log_rect(&self) -> Box2 {
        self.settings.log_rect(self.dock_top())
    }
    pub(super) fn log_lines(&self) -> usize {
        ((self.log_rect()[3] - 42) / combat_log::ROW).max(1) as usize
    }
    fn log_button(&self, c: &mut Canvas) {
        let open = self.settings.log || self.panel == Panel::HudSize;
        let more = [1188, 655, 30, 28];
        c.button(more, if open { ">" } else { "<" }, Action::ToggleLog, open);
        c.tooltip(
            more,
            format!("Recent rolls   [{}]", self.keys.name(Bind::Recent)),
            vec!["Expand or collapse the recent actions.".into()],
        );
        if open {
            let r = self.log_rect();
            let [x, y, w, _] = r;
            c.zone(r, Action::Block);
            c.panel(r);
            let title = [x + 26, y + 4, w - 122, 29];
            let hot = c.zone(title, Action::Open(Panel::Log));
            c.txt(
                x + 30,
                y + 25,
                "Combat log",
                if hot { IVORY } else { SILVER },
                TITLE,
            );
            c.tooltip(
                title,
                "Full combat log",
                vec![format!(
                    "See all dice and damage.   [{}]",
                    self.keys.name(Bind::History)
                )],
            );
            c.button([x + w - 36, y + 7, 24, 23], "x", Action::ToggleLog, false);
            c.line((x + 12, y + 35), (x + w - 12, y + 35), EDGE);
            self.recent_actions(c, r);
        }
        let r = [1225, 648, 43, 43];
        let hot = c.zone(r, Action::Open(Panel::Log));
        c.disc(1246, 669, 20, INK);
        c.icon("BookIcon", [1234, 657, 24, 24], 1.2);
        c.bezel(1246, 669, 20, hot);
        c.tooltip(
            r,
            format!("Combat log    [{}]", self.keys.name(Bind::History)),
            vec!["Inspect the rolls, damage and soak.".into()],
        );
    }
    fn field_strip(&self, c: &mut Canvas) {
        let p = &self.settings;
        if self.phase == Phase::Explore {
            let r = [14, 16, 30, 30];
            let hot = c.zone(r, Action::Adjust(Adjust::Objective));
            c.disc(29, 31, 15, INK);
            c.bezel(29, 31, 14, hot);
            c.center(29, 36, if p.objective { "-" } else { "+" }, SILVER, BODY);
            c.tooltip(
                r,
                "Objective",
                vec!["Show or hide the current objective.".into()],
            );
            if p.objective {
                let s = &self.campaign;
                let title = s.objective();
                let w = (c.width(BODY, title) + 36).max(306);
                let r = [50, 11, w, 58];
                let hot = c.zone(r, Action::Open(Panel::Journal));
                c.rect(r, 0xc4121016);
                c.rect([50, 11, 2, 58], RIM);
                c.txt(
                    64,
                    34,
                    if s.mine_results() {
                        "Expedition complete"
                    } else {
                        "Current objective"
                    },
                    if hot { IVORY } else { SILVER },
                    CAPS,
                );
                c.txt(64, 57, title, IVORY, BODY);
                c.tooltip(
                    r,
                    "Journal",
                    vec![
                        format!("{}   /   {}", s.title(), s.progress_label()),
                        "Click to view the route and controls.".into(),
                    ],
                );
                let target = self.objective_target();
                let destination = target.map_or(
                    if s.mine_results() {
                        "View results"
                    } else {
                        "Route"
                    },
                    |(_, _, label)| label,
                );
                let label = if target.is_none() && s.mine_results() {
                    "Results"
                } else if destination == "Crypt chest" {
                    "Crypt chest"
                } else {
                    "Route"
                };
                let a = [50, 71, 150, 29];
                let b = [203, 71, 153, 29];

                let text = format!("{label}   {}", self.keys.name(Bind::Route));
                c.button(
                    a,
                    if c.width(BODY, &text) < 144 {
                        text.as_str()
                    } else {
                        label
                    },
                    Action::Route,
                    false,
                );
                c.tooltip(
                    a,
                    format!("{destination}    [{}]", self.keys.name(Bind::Route)),
                    if destination == "Crypt chest" {
                        vec![
                            "The chest holds a blessed sword.".into(),
                            "Take it, then equip it in Inventory.".into(),
                        ]
                    } else if target.is_some() {
                        vec![
                            "Walk toward the gold ring on the map.".into(),
                            "Foes can interrupt you. Right-click to stop.".into(),
                        ]
                    } else if s.mine_results() {
                        vec!["Review the expedition.".into()]
                    } else {
                        vec!["Check the map for another passage.".into()]
                    },
                );
                if s.city() {
                    let caption = format!("Map   {}", self.keys.name(Bind::Map));
                    c.button(b, &caption, Action::Open(Panel::Map), false);
                    c.tooltip(
                        b,
                        s.region(),
                        vec!["Choose a person or a destination.".into()],
                    );
                } else {
                    let text = format!("Supplies   {}", self.keys.name(Bind::Supplies));
                    c.button(
                        b,
                        if c.width(BODY, &text) < 146 {
                            text.as_str()
                        } else {
                            "Supplies"
                        },
                        Action::Supplies,
                        false,
                    );
                    c.tooltip(
                        b,
                        format!("Find supplies    [{}]", self.keys.name(Bind::Supplies)),
                        vec!["Seek equipment first, then other supplies.".into()],
                    );
                }
            }
        }
        let layout = self.layout();
        c.anchor(layout.dx / 2, layout.dy);
        // Direct controls for exploration and turn management, independent of the selected tab.
        for (x, y, icon, title, key, action, on) in [
            (
                80,
                644,
                "CloakOfShadowsIcon",
                "Hide",
                Bind::Sneak,
                Action::Plan(Plan::Hide),
                self.rules.sneaking,
            ),
            (
                1164,
                611,
                "pocketWatchIcon",
                if self.rules.stepping {
                    "Leave turns"
                } else {
                    "Enter turns"
                },
                Bind::Step,
                Action::ToggleTurns,
                self.rules.stepping,
            ),
            (
                1164,
                if self.phase == Phase::Explore {
                    670
                } else {
                    641
                },
                "ShieldCrossIcon",
                "Defensive maneuvers",
                Bind::Reactions,
                Action::Open(Panel::Maneuvers(1)),
                self.phase == Phase::React,
            ),
        ] {
            if self.phase != Phase::Explore && key != Bind::Reactions {
                continue;
            }
            let r = [x - 21, y - 21, 43, 43];
            let hot = c.zone(r, action);
            c.disc(x, y, 21, if on { SEA } else { INK });
            c.icon(
                icon,
                [x - 14, y - 14, 28, 28],
                if self.usable(action) { 1.25 } else { 0.65 },
            );
            c.bezel(x, y, 20, on || hot);
            c.tooltip(
                r,
                format!("{title}   [{}]", self.keys.name(key)),
                if key == Bind::Reactions {
                    vec![
                        format!("Preference   /   {}", self.keys.reaction().label()),
                        "Choose a defense or combine moves.".into(),
                    ]
                } else {
                    self.hint(action)
                },
            );
        }
    }
}
