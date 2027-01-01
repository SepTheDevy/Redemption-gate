//! Keyboard, pointer, overlays, and the same commands used by the hotbar.
use super::transfer::{Holder, Pick};
use super::ui::sounds::Sound as Heard;
use super::*;
use render::world3d::projection::View;
mod steering;
impl Item {
    /// Is gone after it was used. The torch only goes on and off, gems and
    /// scrolls open the Armoury and the rest has no use of its own.
    pub(super) fn consumable(self) -> bool {
        self != Self::Torch && bar::USABLE.contains(&self)
    }
}
impl Campaign {
    /// What this person, who has to be in front, cannot use for a reason of
    /// the body.
    pub(super) fn cannot_use(&self, i: Item, wounds: u8) -> Option<&'static str> {
        match i {
            Item::Flask => match self.vitae() {
                None => Some("Only vampires can drink Vitae."),
                Some(v) if v.pool >= v.limits().0 => Some("Blood pool full."),
                _ => None,
            },
            Item::Remedy if !self.infected => Some("No fever to cure."),
            _ if i.healing() > 0 && self.vitae().is_some() => Some("Use blood healing instead."),
            _ if i.healing() > 0 && wounds == 0 => Some("Already at full health."),
            _ => None,
        }
    }
}

impl Gate {
    /// Why the hero cannot aim or delay in this turn. Extra or halved metres
    /// change how far they may walk, not whether they have walked.
    pub(super) fn unsteady(&self) -> Option<&'static str> {
        let c = &self.hero().condition;
        if self.phase != Phase::Player {
            None
        } else if c.prone {
            Some("Stand first.")
        } else if c.moved > self.rules.start.moved {
            Some("You have already moved this turn.")
        } else {
            None
        }
    }
    /// A bow with arrows, or a loaded gun that is out and that the hero can use.
    pub(super) fn takes_aim(&self) -> bool {
        let b = &self.campaign.bag;
        b.bow().is_some() && b.count(Item::Arrow) > 0
            || b.ranged
                && b.gun()
                    .is_some_and(|g| self.hero().f.mods.firearms > 0 && b.load(g).total() > 0)
    }
    /// Nobody aims at a target that walked more than 7 m in this or the last
    /// round.
    pub(super) fn outran(&self, to: usize) -> bool {
        let c = &self.units[to].condition;
        c.moved.max(c.last_moved) > METRE * 7.
    }
    pub(super) fn usable(&self, cmd: Action) -> bool {
        if !self.ready() || self.beast_bars(cmd) {
            return false;
        }
        let active = self.phase == Phase::Player
            && self.action_free()
            && self.rules.grip.is_none()
            && self.rules.surprise.is_none();
        let stationary = active && self.unsteady().is_none();
        match cmd {
            Action::Blood(p) => self.power_reason(p).is_none(),
            Action::ResistBond => self.can_resist_bond(),
            Action::Plan(p) => self.can_plan(p),
            Action::ToggleTurns => self.phase == Phase::Explore && self.world_runs(),
            Action::Examine => self.target.is_some(),
            Action::Supplies => {
                self.phase == Phase::Explore
                    && self.action_free()
                    && self
                        .sites
                        .iter()
                        .any(|s| !s.used && s.kind == SiteKind::Loot)
            }
            Action::Sprint => {
                active
                    && !self.hero().hostile().bound()
                    && self.hero().f.wound_level() <= 3
                    && self.relic_refusal(Plan::Run, None).is_none()
            }
            Action::Aim => {
                stationary
                    && !self.hero().wolf_form()
                    && self.takes_aim()
                    && self.target.is_some_and(|to| {
                        !self.outran(to) && self.aim.is_none_or(|(i, d)| to != i || d < 3)
                    })
            }
            Action::Delay => {
                !self.late_action()
                    && self.relic_refusal(Plan::Delay, None).is_none()
                    && stationary
                    && self.rules.effects.is_empty()
                    && self
                        .order
                        .iter()
                        .skip(self.turn + 1)
                        .any(|&i| self.units[i].alive() && !self.units[i].acted)
            }
            Action::Guide => self.phase == Phase::Explore || self.movable() && self.remaining > 0.5,
            Action::Route => self.phase == Phase::Explore && self.action_free(),
            Action::Select(kind) | Action::Attack(kind) => {
                self.can_open(kind) || self.target.is_some_and(|to| self.possible(kind, to))
            }
            Action::Defend(d) => self.can_guard(d, 0),
            Action::End => {
                matches!(self.phase, Phase::Player | Phase::React) || self.rules.stepping
            }
            Action::Heal if self.campaign.vitae().is_some() => {
                self.blood_reason(vitae::Power::Mend).is_none()
            }
            Action::Heal => self
                .best_heal()
                .is_some_and(|i| self.item_reason(i).is_none()),
            Action::Interact => self.phase == Phase::Explore,
            Action::Next => !self.order.is_empty(),
            Action::Item(i) | Action::Ordinary(i) | Action::Copy(i, _) => {
                self.item_reason(i).is_none()
            }
            _ => true,
        }
    }
    pub(super) fn best_heal(&self) -> Option<Item> {
        if self.campaign.vitae().is_some() {
            return None;
        }
        let wounds = self.hero().f.wounds;
        [Item::Minor, Item::Elixir, Item::Major]
            .into_iter()
            .filter(|&i| self.campaign.bag.count(i) > 0)
            .min_by_key(|i| {
                let amount = self.hero().f.boxes(i.healing());
                (amount < wounds, amount.abs_diff(wounds))
            })
    }
    pub(super) fn item_reason(&self, i: Item) -> Option<&'static str> {
        let c = &self.campaign;
        if c.bag.count(i) == 0 {
            return Some("None left in this pack.");
        }
        if !self.ready() || !self.action_free() {
            return Some("Wait for a free action.");
        }
        if self.rules.grip.is_some_and(|g| g.clinch) {
            return Some("Break free first.");
        }
        if self.rules.surprise.is_some() {
            return Some("Finish the ambush first.");
        }
        c.cannot_use(i, self.hero().f.wounds)
    }

    pub(super) fn attack_item_reason(&self, k: Attack) -> &'static str {
        if self.rules.grip.is_some_and(|g| g.clinch) {
            return "Break free first.";
        }
        if !self.ready() || !self.action_free() {
            return "Wait for a free action.";
        }
        if !self
            .target
            .is_some_and(|i| self.units[i].kind == Kind::Ahzra)
        {
            return "Choose Ahzra as the target.";
        }
        if k == Attack::Water
            && self
                .target
                .is_some_and(|i| self.range(i) > k.range(self.hero().attack_weapon()) * METRE)
        {
            return "Move within throwing range.";
        }
        "Check your position and attack dice."
    }

    /// Does using this item spend the action of the turn? The tooltips ask the
    /// same question.
    pub(super) fn spends_action(&self, i: Item) -> bool {
        let fight = self.phase == Phase::Player;
        match i {
            // These two are attacks. Without a fight nothing happens.
            Item::Holy | Item::Stake => fight,
            _ => (fight || self.rules.stepping) && (i.slot().is_some() || i.consumable()),
        }
    }

    pub(super) fn use_item(&mut self, h: &Handle, i: Item) {
        if i.is_stone() || i.is_scroll() {
            self.open_bench(Some(i));
            return;
        }
        if let Some(reason) = self.item_reason(i) {
            self.note = reason.into();
            self.hear_no();
            return;
        }
        let b = &mut self.campaign.bag;
        if i.slot().is_some() {
            b.equip(i);
            self.note = format!(
                "{} {}",
                if b.worn(i) { "Equipped" } else { "Removed" },
                i.name()
            );
        } else if i.healing() > 0 {
            let u = &mut self.units[0];

            let n = u.f.boxes(i.healing()).min(u.f.wounds);
            u.f.heal(n);
            u.condition.mend(n);
            self.pop = Some(Pop {
                remaining: 1150,
                kind: PopKind::Heal,
            });
            b.take(i);
            self.note = format!("{} restored {n} health.", i.name());
        } else {
            match i {
                Item::Flask => {
                    if let Some(v) = &mut self.campaign.journey.vitae
                        && v.receive(&mut 1, 1) > 0
                    {
                        b.take(i);
                        self.note = "Vitae   /   +1 blood".into();
                    } else {
                        self.note = "Cannot drink now.".into();
                        return;
                    }
                }
                Item::Remedy if self.campaign.infected => {
                    self.campaign.infected = false;
                    b.take(i);
                    self.note = "Fever cured.".into();
                }
                Item::Torch => {
                    b.lit = !b.lit;
                    self.note = if b.lit {
                        "Torch lit."
                    } else {
                        "Torch extinguished."
                    }
                    .into();
                }
                Item::Holy | Item::Stake if self.phase == Phase::Player => {
                    self.panel = Panel::World;
                    self.attack(
                        h,
                        if i == Item::Holy {
                            Attack::Water
                        } else {
                            Attack::Stake
                        },
                    );
                    return;
                }
                _ => {
                    self.note = i.note().into();
                    return;
                }
            }
        }
        self.item_used(h, i);
    }
    /// One exact copy goes on by the same rules as any other gear.
    fn wear_copy(&mut self, h: &Handle, i: Item, mark: u64) {
        if let Some(reason) = self.item_reason(i) {
            self.note = reason.into();
        } else if self.campaign.bag.put_on(i, mark) {
            self.note = format!("Equipped {}", i.name());
            self.item_used(h, i);
        }
    }
    /// Hand over or drop exactly the clicked piece of gear.
    fn move_copy(&mut self, h: &Handle, i: Item, mark: u64, to: Holder) {
        let from = Holder::Person(self.campaign.party.lead);
        let pick = if mark == 0 {
            Pick::Kind(i, 1)
        } else {
            Pick::Exact(mark)
        };
        // The window or the drag already named the one piece.
        let _ = self.transfer_batch(h, &[pick], from, to, true);
    }
    /// The piece of gear a cell or a worn slot stands for.
    fn copy_of(&self, a: Action) -> Option<(Item, u64)> {
        let shown = |i: Item| (i, self.campaign.bag.displayed(i).map_or(0, |p| p.mark));
        match a {
            Action::Copy(i, mark) => Some((i, mark)),
            Action::Item(i) if i.slot().is_some() => Some(shown(i)),
            Action::Slot(s) => self.campaign.bag.get(s).map(shown),
            _ => None,
        }
    }
    /// Open the window for what lies under the pointer.
    fn inspect(&mut self, a: Option<Action>) -> bool {
        let (item, copy) = match a {
            Some(Action::Item(i)) => (Some(i), None),
            Some(Action::Copy(i, mark)) => (Some(i), Some(mark)),
            Some(Action::Slot(s)) => (self.campaign.bag.get(s), None),
            _ => return false,
        };
        self.hud.details = item;
        self.hud.copy = copy;
        true
    }
    fn item_used(&mut self, h: &Handle, i: Item) {
        self.ui.sounds.used(i, self.campaign.bag.worn(i));
        self.log(self.note.clone());
        self.armed = None;
        if i != Item::Torch {
            self.aim = None;
        }
        self.refresh(h);
        if self.spends_action(i) {
            self.units[0].acted = true;
        }
        if self.phase == Phase::Explore && !self.shelf.lent {
            self.save(false);
        }
    }
    pub(super) fn close(&mut self, h: &Handle, cancel: bool) {
        self.menu.warned = false;
        if self.hud.moving.take().is_some() || self.hud.drag.take().is_some() {
            return;
        }
        if let Some((id, _, before)) = self.hud.resize.take() {
            if id < 2 {
                self.settings.cuts = before;
            }
            return;
        }
        if self.panel == Panel::Saves && self.hud.confirm_slot.take().is_some() {
            self.hud.slot_message.clear();
            return;
        }
        if self.hud.split.take().is_some() {
            return;
        }
        // The right button also stops the walk the command was waiting for.
        if self.cancel_order() && !(cancel && self.walk.is_some()) {
            return;
        }
        if self.hud.pinned.take().is_some() || self.hud.assigning.take().is_some() {
            return;
        }
        self.hud.spinning = false;
        self.keys.listen = None;
        self.keys.editing = false;
        if self.hud.hidden {
            self.hud.hidden = false;
            return;
        }
        if self.hud.details.take().is_some() {
            return;
        }
        self.hud.world.follow = None;
        if self.panel == Panel::World && self.unchain() {
            return;
        }
        if self.panel == Panel::World && self.disarm() {
            self.note = "Targeting cancelled.".into();
            return;
        }
        if self.hud.searching {
            self.hud.searching = false;
            return;
        }
        self.hud.drag = None;
        self.release_volume();
        if let Some(previous) = self.menu.pop() {
            self.panel = previous;
            return;
        }
        self.menu.selection = 0;
        self.panel = match self.panel {
            _ if self.startup => Panel::Start,
            Panel::World if self.walk.as_ref().is_some_and(|w| w.who == 0) => {
                if !self.stop_player(h) {
                    self.note = "Movement stopped.".into();
                }
                Panel::World
            }
            Panel::World if cancel => Panel::World,
            Panel::Jewels => Panel::Inventory,
            Panel::Planner => self.draft.close(),
            Panel::Targeting(_, _, origin) => origin.panel(),
            Panel::World | Panel::Confirm | Panel::Saves | Panel::Display => Panel::Menu,
            _ => Panel::World,
        };
    }
    /// Nobody should lose progress without a word. When the last autosave did
    /// not reach the disk, the first try to leave only says so.
    pub(super) fn may_leave(&mut self, h: &Handle, ask: Panel) -> bool {
        self.save(false);
        self.settle_saves();
        // No window opens over a scene.
        if !self.unsaved || self.menu.warned || self.cinematic() {
            return true;
        }
        if self.panel != ask {
            self.act(h, Action::Open(ask));
        }
        self.menu.warned = true;
        self.menu.selection = 0;
        false
    }
    pub(super) fn act(&mut self, h: &Handle, cmd: Action) {
        use Action::*;
        // The empty part of a window is not a command and cancels nothing.
        if cmd == Block || self.beast_refuses(cmd) {
            return;
        }
        if self.hold_back(h, cmd) {
            return;
        }
        // Its hint on the screen has nothing left to teach.
        self.hint_done(cmd);
        if self.chained(h, cmd) {
            return;
        }
        // The new window with the same things, once it has come over.
        if let Open(panel) = cmd
            && self.pass_on(panel, true)
        {
            return;
        }
        match cmd {
            Bench(e) => {
                self.edit_bench(h, e);
                return;
            }
            Ui(order) => {
                self.order(h, order);
                return;
            }
            ResistBond => {
                self.resist_bond();
                return;
            }
            Light(lighting::Edit::Open) => {
                self.open_lighting();
                return;
            }
            Audio(edit) => {
                self.edit_audio(edit);
                return;
            }
            Title => {
                if !self.may_leave(h, Panel::ReturnToTitle) {
                    return;
                }
                self.unsaved = false;
                self.menu.clear();
                self.startup = true;
                self.has_save = true;
                self.panel = Panel::Start;
                return;
            }
            Continue => {
                self.menu.clear();
                self.startup = false;
                self.panel = Panel::World;
                self.save(false);
                return;
            }
            Adjust(a) => {
                self.adjust(a);
                return;
            }
            Screen(m) => {
                self.display.request = Some(m);
                return;
            }
            WindowSize(i) => {
                self.settings.window = i;
                if self.settings.mode == Mode::Windowed {
                    self.display.request = Some(Mode::Windowed);
                } else {
                    self.display.message = "Window size saved for windowed mode.".into();
                    self.save_interface();
                }
                return;
            }
            Divider(_) => return,
            WalkKeys => {
                if !self.settings.taste.walking && !self.keys.walk_bound() {
                    self.note =
                        "Choose New or Classic keys, or assign non-arrow directions.".into();
                    return;
                }
                self.step_setting("walk_keys", 1);
                self.note = if self.settings.taste.walking {
                    "Direction keys move the leader. Arrow keys pan the camera."
                } else {
                    "Direction keys pan the camera."
                }
                .into();
                return;
            }
            Formation(shape) => {
                self.set_setting("formation", shape as i32);
                if self.team() > 1 && self.order_block().is_none() {
                    self.halt_followers(h);
                    self.formation_held = false;
                }
                self.note = format!("{} formation.", shape.name());
                return;
            }
            Tactical => {
                self.hud.tactical = !self.hud.tactical;
                h.run(|r, _| r.camera.set_mines_overhead(self.hud.tactical));
                self.note = if self.hud.tactical {
                    "Tactical camera."
                } else {
                    "Follow camera."
                }
                .into();
                return;
            }
            Recenter => {
                self.hud.anchor = None;
                self.hud.detached = false;
                return;
            }
            Lead(p) => {
                self.lead_from_afar(h, p);
                return;
            }
            Centre(i) => {
                self.centre_on(i);
                return;
            }
            Highlight => {
                self.hud.high = !self.hud.high;
                return;
            }
            HideUi => {
                self.hud.hidden = !self.hud.hidden;
                return;
            }
            Group => {
                self.hud.detached = !self.hud.detached;
                self.note = if self.hud.detached {
                    self.hud.anchor = Some(self.hud.anchor.unwrap_or(self.hero().at));
                    "Camera detached. Pan to scout ahead.".into()
                } else {
                    self.hud.anchor = None;
                    format!("Camera following {}.", self.hero().name())
                };
                return;
            }
            ReactionMode => {
                self.cycle_reaction();
                return;
            }
            Habit(habit) => {
                self.choose_habit(habit);
                if self.phase == Phase::React && self.ready() {
                    match habit {
                        keys::Habit::Ask => {}
                        keys::Habit::Never => self.enemy_swing(h),
                        keys::Habit::Auto(r) => {
                            if let Some(d) = r.defense().filter(|&d| self.can_guard(d, 0)) {
                                self.defend(h, d);
                            }
                        }
                    }
                }
                return;
            }
            BrowsePlaytest => {
                if self.startup && self.panel == Panel::Saves && self.hud.playtest.is_some() {
                    self.hud.browsing_playtest = !self.hud.browsing_playtest;
                    self.menu.selection = 0;
                    self.hud.slot_message.clear();
                    self.list_slots();
                }
                return;
            }
            ReadSlot(n) | WriteSlot(n) => {
                self.use_slot(n, cmd);
                return;
            }
            Rebind(b, col) => {
                self.listen(b, col);
                return;
            }
            Preset(c) => {
                self.preset(c);
                return;
            }
            Bar(edit) => {
                self.edit_bar(h, edit);
                return;
            }
            ClearKeys | Gestures => {
                if matches!(cmd, Gestures) {
                    self.keys.mouse = !self.keys.mouse;
                    self.keys.msg.clear();
                }
                self.keys.query.clear();
                self.keys.offset = 0;
                self.keys.editing = false;
                self.keys.listen = None;
                return;
            }
            ToggleTurns => {
                self.toggle_turns();
                return;
            }
            SetSlot(n) => {
                if let Some(p) = self.hud.assigning {
                    self.set_slot(n, Some(p));
                } else {
                    self.hud.bar_message =
                        "Shift-click a maneuver first. Right-click a slot to restore its default."
                            .into();
                }
                return;
            }
            PinPower(p) => {
                if let Panel::Customize(_, slot) = self.panel {
                    self.edit_tile(bar::Tile::Blood(p), slot);
                    self.hud.bar_message = self.note.clone();
                    if slot.is_some() {
                        self.hud.pinned = None;
                        self.panel = Panel::World;
                    }
                }
                return;
            }
            Favorite(p) => {
                if let Panel::Customize(_, Some(slot)) = self.panel {
                    self.edit_pin(p, Some(slot));
                    self.hud.pinned = None;
                    self.panel = Panel::World;
                } else if matches!(self.panel, Panel::Customize(_, None) | Panel::Maneuvers(_)) {
                    self.edit_pin(p, None);
                    self.hud.bar_message = self.note.clone();
                }
                return;
            }
            Plan(p)
                if self.hud.assigning.is_some() && matches!(self.panel, Panel::Maneuvers(_)) =>
            {
                self.hud.assigning = Some(p);
                return;
            }
            Plan(p) => {
                self.hud.pinned = None;
                if let super::Plan::Single(k) = p
                    && self.phase == Phase::Player
                    && self.ready()
                    && let Some(i) = self.plan_target()
                {
                    let origin = if let Panel::Maneuvers(page) = self.panel {
                        targeting::Origin::Maneuvers(page)
                    } else {
                        targeting::Origin::World
                    };
                    if self.aim_at(i, k, origin) {
                        return;
                    }
                }
                self.declare(h, p);
                return;
            }
            Compose(edit) => {
                if self.panel == Panel::Planner {
                    self.hud.pinned = None;
                    self.edit_draft(h, edit);
                }
                return;
            }
            AimPart(_) | AimGap | ConfirmAttack => {
                self.adjust_target(h, cmd);
                return;
            }
            Stash(i, n) => {
                self.storage(h, i, n, true);
                return;
            }
            Retrieve(i, n) => {
                self.storage(h, i, n, false);
                return;
            }
            Drop(i) => {
                self.request_drop(i);
                return;
            }
            Split(i, deposit) => {
                let n = if deposit {
                    self.campaign.bag.spare(i)
                } else {
                    self.campaign.stash[i as usize]
                };
                if self.phase == Phase::Explore && self.action_free() && self.ready() && n > 0 {
                    self.hud.pinned = None;
                    let dest = if deposit {
                        Transfer::Store
                    } else {
                        Transfer::Retrieve
                    };
                    self.hud.split = Some((i, dest, n.div_ceil(2), n));
                } else {
                    self.note = "Transfer spare items between fights.".into();
                }
                return;
            }
            ChangeCount(d) => {
                if let Some((_, _, n, total)) = &mut self.hud.split {
                    *n = (i32::from(*n) + d).clamp(1, i32::from(*total)) as u16;
                }
                return;
            }
            ConfirmSplit => {
                if let Some((i, d, n, _)) = self.hud.split.take() {
                    match d {
                        Transfer::Drop => self.drop_stack(h, i, n),
                        Transfer::Store | Transfer::Retrieve => {
                            self.storage(h, i, n, d == Transfer::Store)
                        }
                    }
                }
                return;
            }
            Pin(k) => {
                if let Some(item) = self.hud.details.take() {
                    let belt = &mut self.campaign.belt;
                    if let Some(other) = belt.iter().position(|&i| i == item) {
                        belt.swap(other, k);
                    } else {
                        belt[k] = item;
                    }
                    self.note = format!(
                        "{} assigned to {}.",
                        item.name(),
                        self.keys.name([Bind::Belt1, Bind::Belt2, Bind::Belt3][k])
                    );
                    self.save(false);
                }
                return;
            }
            ToggleLog => {
                self.settings.log = !self.settings.log;
                self.hud.log_scroll = 0;
                self.save_interface();
                return;
            }
            TurnModel => {
                self.hud.spinning = true;
                return;
            }
            Examine => {
                if let Some(i) = self.target {
                    self.panel = Panel::Examine(i);
                } else {
                    self.note = "Right-click a foe to examine it.".into();
                }
                return;
            }
            Against(i, k) => {
                self.panel = Panel::World;
                self.strike_at(h, i, k);
                return;
            }
            Body(i, k) => {
                self.panel = Panel::World;
                if !self.ready() || !self.aim_at(i, k, targeting::Origin::World) {
                    self.note = self
                        .strike_reason(k, i)
                        .unwrap_or_else(|| self.reason(Against(i, k)));
                    self.hear_no();
                }
                return;
            }
            Approach(i) => {
                self.walk_up(h, i);
                return;
            }
            Climb(p) => {
                self.panel = Panel::World;
                self.hold_climb(h, p);
                return;
            }
            Cast(p, i) => {
                self.cast_at(h, p, i);
                return;
            }
            WaitFor(i) => {
                self.panel = Panel::World;
                match self.delay_block(i) {
                    None => self.delay_after(i),
                    Some(why) => self.note = why,
                }
                return;
            }
            Mark(i) => {
                self.hud.ping = Some((self.units[i].at, self.hud.views.elapsed + 4500));
                self.panel = Panel::World;
                return;
            }
            Choose(i) => {
                if self
                    .units
                    .get(i)
                    .is_some_and(|u| u.alive() && u.engaged && !u.unseen())
                    && i >= self.team()
                {
                    self.target = Some(i);
                    self.panel = Panel::World;
                    self.note = format!("{} is marked.", self.units[i].name());
                } else {
                    self.note = "Only a foe in this fight can be marked.".into();
                }
                return;
            }
            Take(choice) => {
                self.take_loot(h, choice);
                return;
            }
            Exit => {
                self.exit = self.may_leave(h, Panel::Quit);
                return;
            }
            Prepare | Restart => {
                self.retry_in_pack = cmd == Prepare;
                let mut next = self.checkpoint.clone();
                next.remember_deeds(&self.campaign);
                self.reload = Some(next);
                return;
            }
            Save => {
                self.save(true);
                self.panel = Panel::World;
                return;
            }
            Load => {
                self.quickload();
                return;
            }
            Depart => {
                self.depart();
                return;
            }
            Story | New => {
                let story = cmd == Story;
                self.story.new_story = story;
                let campaign = Campaign::starting(
                    self.settings.exploding,
                    self.settings.double_health,
                    self.settings.level,
                );
                let empty = self.startup && !self.has_save && !self.unreadable;
                if empty && !story {
                    self.campaign.exploding = campaign.exploding;
                    self.campaign.double_health = campaign.double_health;
                    self.campaign.level = campaign.level;
                    for u in &mut self.units {
                        u.f = Self::tune_fighter(&self.campaign, u.f);
                    }
                    self.act(h, Continue);
                } else if empty || self.panel == Panel::Confirm {
                    if !empty && let Err(e) = self.preserve_expedition() {
                        self.hud.slot_message = format!("Could not back up the expedition. {e}");
                        return;
                    }
                    self.fresh = true;
                    self.history.clear();
                    self.feed.clear();
                    let seed = if empty {
                        self.campaign.loot_seed
                    } else {
                        inventory::new_seed(self.campaign.loot_seed, self.rng)
                    };
                    let next = campaign.with_finds(seed);
                    self.reload = Some(if story { next.opening() } else { next });
                } else {
                    self.hud.slot_message.clear();
                    self.menu.push(self.panel);
                    self.panel = Panel::Confirm;
                }
                return;
            }
            ToggleHealth | ToggleTens if self.startup && self.panel == Panel::Options => {
                if cmd == ToggleHealth {
                    self.settings.double_health = !self.settings.double_health;
                } else {
                    self.settings.exploding = !self.settings.exploding;
                }
                self.save_interface();
                return;
            }
            ToggleLevel if self.panel == Panel::Options => {
                self.toggle_level();
                return;
            }
            AdvanceStory
                if self.panel == Panel::Training
                    && self.at_coffin()
                    && self.campaign.journey.story.ready_to_advance() =>
            {
                self.panel = Panel::World;
                self.advance_story();
            }
            Recover(levels) if self.panel == Panel::Training => {
                self.recover_at_haven(h, levels);
                return;
            }
            StudyPage(powers) if self.panel == Panel::Training => {
                self.hud.study_powers = powers;
                self.hud.pinned = None;
                return;
            }
            Train(i) if self.panel == Panel::Training => {
                self.train(h, i);
                return;
            }
            Close | Cancel => {
                self.close(h, cmd == Cancel);
                return;
            }
            Open(p) => {
                self.menu.warned = false;
                if p == self.panel && !self.menu.back.is_empty() {
                    self.close(h, false);
                    return;
                }
                if (matches!(self.panel, Panel::Start | Panel::Options | Panel::Menu)
                    || (self.panel == Panel::Display && p == Panel::HudSize))
                    && self.panel != p
                {
                    self.menu.push(self.panel);
                }
                if p == Panel::Audio {
                    self.menu.audio_row = 0;
                }
                if p == Panel::Planner && self.panel != p {
                    self.start_draft();
                }
                if p == Panel::Saves {
                    self.open_slots();
                }
                self.hud.pinned = None;
                self.hud.assigning = None;
                self.hud.bar_message.clear();
                self.keys.listen = None;
                self.keys.editing = false;
                self.hud.hidden = false;
                self.hud.details = None;
                self.hud.spinning = false;
                self.hud.searching = false;
                self.hud.drag = None;
                self.hud.scroll = 0;
                self.hud.moving = None;
                self.hud.resize = None;
                if p == Panel::Jewels && p != self.panel {
                    self.open_bench(None);
                    return;
                }
                self.panel = if p != self.panel {
                    p
                } else if self.startup {
                    Panel::Start
                } else {
                    Panel::World
                };
                return;
            }
            Search if self.panel == Panel::Keys => {
                self.keys.editing = true;
                self.keys.listen = None;
                return;
            }
            Search => {
                self.hud.scroll = 0;
                self.hud.searching = true;
                return;
            }
            Filter(i) => {
                self.hud.scroll = 0;
                self.hud.filter = i;
                return;
            }
            Sort => {
                self.hud.scroll = 0;
                self.hud.sort = (self.hud.sort + 1) % 4;
                return;
            }
            Rotate(by) => {
                self.turn_preview(by as f32);
                return;
            }
            LogTo(n) => {
                self.hud.log_scroll = n.min(self.feed.len().saturating_sub(1));
                return;
            }
            LogRow(i) => {
                self.act(h, Open(Panel::Log));
                self.hud.scroll = self
                    .feed
                    .len()
                    .saturating_sub(i + combat_log::PAGE / 2)
                    .min(self.feed.len().saturating_sub(combat_log::PAGE))
                    as i32;
                return;
            }
            Scroll(by) if self.panel == Panel::Map => {
                self.turn_street_page(by);
                return;
            }
            Scroll(by) if matches!(self.panel, Panel::Loot(_)) => {
                if let Panel::Loot(i) = self.panel {
                    self.hud.loot_page = self
                        .hud
                        .loot_page
                        .saturating_add_signed(by as isize)
                        .min(self.sites[i].loot.len().saturating_sub(1) / 54);
                }
                return;
            }
            Scroll(by) if self.panel == Panel::Inventory => {
                self.turn_pack(by);
                return;
            }
            Scroll(by) if self.panel == Panel::Camp => {
                self.turn_storage(by);
                return;
            }
            Scroll(by) if self.panel == Panel::Keys => {
                self.keys.scroll(by);
                return;
            }
            Scroll(by) => {
                self.hud.scroll = (self.hud.scroll + by)
                    .clamp(0, self.feed.len().saturating_sub(combat_log::PAGE) as i32);
                return;
            }
            FlameRank(n) => {
                // The highest one is kept as "the highest", so it grows with
                // the next lesson.
                let cap = self.campaign.has_dots(training::FLAMES);
                self.hud.flame_level = if n >= cap { 0 } else { n };
                return;
            }
            Tab(i) => {
                self.settings.tab = if self.settings.tab == i { 0 } else { i };
                self.hud.page = 0;
                self.save_interface();
                return;
            }
            Give(to, it) => {
                self.hud.details = None;
                self.transfer(h, to, it);
                return;
            }
            Link(p) => {
                self.order_company(h, Some(p));
                return;
            }
            Regroup => {
                self.order_company(h, None);
                return;
            }
            Focus(p) => {
                self.lead(h, p);
                return;
            }
            Target(i) if self.units.get(i).is_some_and(Unit::unseen) => {
                self.note = "You cannot see that foe.".into();
                self.hear_no();
                return;
            }
            Target(i) if i > 0 && i < self.team() => {
                if let Some(p) = self.units[i].person {
                    self.lead(h, p)
                }
                return;
            }
            Drink(n) => {
                self.choose_bite(h, Some(n));
                return;
            }
            WoundBite => {
                self.choose_bite(h, None);
                return;
            }
            Blood(p) if p.reach() == vitae::Reach::Foe => {
                self.arm_power(h, p);
                return;
            }
            Blood(p) => {
                self.blood_power(h, p);
                return;
            }
            Heal if self.campaign.vitae().is_some() => {
                self.blood_power(h, vitae::Power::Mend);
                return;
            }
            Item(i) => {
                self.hud.details = None;
                self.use_item(h, i);
                return;
            }
            Ordinary(i) => {
                self.hud.details = None;
                self.wear_copy(h, i, 0);
                return;
            }
            Copy(i, mark) => {
                self.hud.details = None;
                self.wear_copy(h, i, mark);
                return;
            }
            GiveCopy(to, i, mark) => {
                self.hud.details = None;
                self.move_copy(h, i, mark, Holder::Person(to));
                return;
            }
            DropCopy(i, mark) => {
                self.hud.details = None;
                let here = Holder::Ground(self.hero().at);
                self.move_copy(h, i, mark, here);
                return;
            }
            StashCopy(i, mark) => {
                self.store_copy(h, i, mark, true);
                return;
            }
            RetrieveCopy(i, mark) => {
                self.store_copy(h, i, mark, false);
                return;
            }
            Slot(s) => {
                if let Some(i) = self.campaign.bag.get(s) {
                    self.use_item(h, i);
                }
                return;
            }
            Target(i) if matches!(self.panel, Panel::Targeting(..)) => {
                self.attack_at(h, i);
                return;
            }
            Target(i)
                if self.attack_click(i)
                    || self.phase == Phase::Explore && self.armed.is_some() && i >= self.team() =>
            {
                self.strike_at(h, i, self.weapon_for(None));
                return;
            }
            Target(0) => {
                self.panel = Panel::Inventory;
                return;
            }
            Target(i) if self.units.get(i).is_some_and(|u| u.alive()) => {
                self.panel = Panel::World;
                if self.phase == Phase::Explore {
                    self.walk_up(h, i);
                } else if self.units[i].engaged {
                    self.target = Some(i);
                    self.note = format!("Targeting {}.", self.units[i].name());
                } else {
                    self.note = "They take no part in this fight.".into();
                }
                return;
            }
            Next | Previous if matches!(self.panel, Panel::Targeting(..)) => {
                self.cycle_aim(cmd == Next);
                return;
            }
            Next | Previous => {
                let mut actors = self
                    .order
                    .iter()
                    .copied()
                    .filter(|&i| {
                        i >= self.team() && self.units[i].alive() && !self.units[i].unseen()
                    })
                    .collect::<Vec<_>>();
                if cmd == Previous {
                    actors.reverse();
                }
                if !actors.is_empty() {
                    let n = actors
                        .iter()
                        .position(|&i| Some(i) == self.target)
                        .map_or(0, |n| (n + 1) % actors.len());
                    self.target = Some(actors[n]);
                    self.hud.world.by_key = Some(self.hud.mouse);
                    if !self.hud.detached {
                        self.hud.anchor = None;
                    }
                } else {
                    self.note = "No foe to mark here.".into();
                }
                return;
            }
            Site(i) => {
                self.panel = Panel::World;
                if self.stop_player(h) {
                    return;
                }
                self.use_site(h, i);
                return;
            }
            Route if self.phase == Phase::Explore => {
                if self.stop_player(h) {
                    return;
                }
                self.follow_objective(h);
                return;
            }
            Move(_) => {
                if !self.hud.detached {
                    self.hud.anchor = None;
                }
                self.panel = Panel::World;
                if self.stop_player(h) {
                    return;
                }
            }
            _ => {}
        }
        if !self.ready() {
            self.explain(cmd);
            return;
        }
        match cmd {
            Aim if self.usable(cmd) => self.hold(),
            Delay if self.usable(cmd) => self.delay(),
            Sprint if self.usable(cmd) => {
                self.disarm();
                self.sprint = true;
                self.remaining += self.walk_metres(HERO) * METRE;
                self.aim = None;
                self.note = "Run   /   Choose a destination".into();
            }
            Attack(a) | Select(a) if self.phase == Phase::Explore => {
                if self.can_open(a) {
                    self.hud.world.power = None;
                    self.armed = Some(a);
                    self.note = if self.rules.sneaking {
                        "Ambush   /   Choose a foe"
                    } else {
                        "Initiative   /   Choose a foe"
                    }
                    .into();
                } else {
                    self.note = self.reason(cmd);
                }
            }
            Select(a) if self.usable(cmd) || self.can_arm(a) => {
                self.hud.world.power = None;
                let sure = |to| self.possible(a, to);
                if self.armed == Some(a) && self.target.is_some_and(sure) {
                    self.attack(h, a);
                } else {
                    self.armed = Some(a);
                    self.note = "Choose a foe or portrait".into();
                }
            }
            End if self.rules.stepping && self.phase == Phase::Explore => self.explore_turn(),
            End if self.phase == Phase::React => {
                self.hear(Heard::EndTurn);
                self.enemy_swing(h)
            }
            // The strike that a relic forces falls first, then the turn ends.
            End if self.phase == Phase::Player && !self.compelled() => {
                self.panel = Panel::World;
                self.relic_pass();
                self.hear(Heard::EndTurn);
                self.end_turn();
            }
            Defend(d) if self.usable(cmd) => self.defend(h, d),
            QuickAttack if self.phase == Phase::Player && !self.hero().acted => {
                if let Some(grip) = self.rules.grip.filter(|p| p.clinch) {
                    self.target = Some(grip.foe);
                    self.armed = None;
                } else if self.rules.extra.is_some() && !self.compelled() {
                    self.target = self.plan_target();
                }
                let k = self.next_attack();
                self.attack(h, k);
            }
            Attack(a) if self.phase == Phase::Player && !self.hero().acted => {
                if let Some(i) = self.plan_target() {
                    self.strike_at(h, i, a);
                } else {
                    self.attack(h, a);
                }
            }
            Guide | Move(_) | Sprint if self.hero().hostile().bound() => {
                self.note = self.binding_hint();
            }
            Guide if self.movable() => {
                self.armed = None;
                self.guide(h)
            }
            Supplies if self.phase == Phase::Explore => {
                if let Some(i) = self.supply_route(false) {
                    self.use_site(h, i);
                } else {
                    self.note = "No reachable supplies. Check the passages on the map.".into();
                }
            }
            Interact if self.phase == Phase::Explore => {
                if let Some(i) = self.nearby() {
                    self.use_site(h, i);
                } else {
                    self.note = self.nothing_near().into();
                }
            }
            Move(at) if self.movable() => {
                if !self.walk_to(h, 0, at, Goal::Ground) {
                    self.note = self.walk_reason();
                }
            }
            Heal if self.action_free() => {
                if let Some(i) = self.best_heal() {
                    self.use_item(h, i)
                } else {
                    self.note = "Out of elixirs.".into();
                    self.hear_no();
                }
            }
            _ => self.explain(cmd),
        }
    }
    // A click can interrupt a stride before its next scheduled alarm.
    // Repeated clicks must not let the player walk through an encounter.
    pub(super) fn stop_player(&mut self, h: &Handle) -> bool {
        // Nobody calls the Beast back.
        if self.beast_rides() {
            return true;
        }
        let Some(begun) = self
            .walk
            .as_ref()
            .filter(|w| w.who == HERO)
            .map(|w| w.begun)
        else {
            return false;
        };
        self.stop(h);
        self.relic_walked(h, HERO, begun);
        let seen = self.detect(h);
        if seen {
            self.note = "Somebody noticed you. Choose again.".into();
        }
        seen
    }
    pub(super) fn floor_at(&self, h: &Handle, cursor: (i32, i32)) -> Option<(Pos, bool)> {
        if let Some(ward) = self.ward_at(cursor) {
            return Some((ward, true));
        }
        let layout = self.layout();
        crate::menus::rollover::ground_under_cursor(
            h,
            layout.virtual_point(cursor),
            layout.size,
            View::Full,
        )
        .map(|g| (g.point.map(|v| v as f32), g.walkable))
    }

    fn click(&self, h: &Handle, (x, y): (i32, i32)) -> Option<Action> {
        if let Some(a) = self.hud.hit((x, y)) {
            if self.panel == Panel::Map && a == Action::Block {
                return self
                    .map_destination(self.layout().middle((x, y)))
                    .map(Action::Move);
            }
            return Some(a);
        }
        if self.panel != Panel::World {
            return None;
        }
        self.floor_at(h, (x, y))
            .filter(|&(_, walkable)| walkable)
            .map(|(at, _)| Action::Move(at))
    }
    /// A click after a window opened or closed waits until the player can see what it hits.
    fn pointer_event(&mut self, h: &Handle, event: vtm_platform::input::MouseEvent, shown: Panel) {
        if self.panel != shown || !self.hud.late.is_empty() {
            self.hud.late.push(event);
        } else {
            self.mouse(h, event);
        }
    }
    pub(super) fn pointer(&mut self, h: &Handle, cursor: (i32, i32), kind: MouseEventKind) {
        if self.hud.card_input(cursor, kind) {
            return;
        }
        if self.panel == Panel::Audio
            && let MouseEventKind::Wheel(v) = kind
        {
            if let Some(Action::Audio(menu::Edit::Slider(i))) = self.hud.hit(cursor) {
                self.nudge_volume(i, v.signum() * 5);
            }
            return;
        }
        if self.panel == Panel::HudSize
            && let MouseEventKind::Wheel(v) = kind
        {
            if let Some(Action::Adjust(Adjust::Pixels(i, _))) = self.hud.hit(cursor) {
                self.adjust(Adjust::Pixels(i, v.signum() * sizing::step(i)));
            }
            return;
        }
        if self.bar_input(h, cursor, kind) {
            return;
        }
        if self.hud.split.is_some() {
            let a = match kind {
                MouseEventKind::Button(MouseButton::Left, true) => self.hud.hit(cursor),
                MouseEventKind::Button(MouseButton::Right, true) => Some(Action::Close),
                MouseEventKind::Wheel(v) => Some(Action::ChangeCount(v.signum())),
                _ => None,
            };
            if let Some(a @ (Action::ChangeCount(_) | Action::ConfirmSplit | Action::Close)) = a {
                self.act(h, a);
            }
            return;
        }
        match kind {
            MouseEventKind::Button(MouseButton::Right, true)
                if self.keys.alt() && matches!(self.panel, Panel::World | Panel::Map) =>
            {
                let at = match self.click(h, cursor) {
                    Some(Action::Target(i)) => Some(self.units[i].at),
                    Some(Action::Site(i)) => Some(self.sites[i].at),
                    Some(Action::Move(p)) => Some(p),
                    _ => None,
                };
                if let Some(at) = at {
                    self.hud.ping = Some((at, self.hud.views.elapsed + 4500));
                }
            }
            MouseEventKind::Button(MouseButton::Right, true) => {
                match (self.panel, self.hud.hit(cursor)) {
                    (Panel::Maneuvers(_), Some(Action::SetSlot(n))) => self.set_slot(n, None),
                    (Panel::Inventory, Some(a)) if self.inspect(Some(a)) => {}
                    // The new screen has its own menu, or none at this moment.
                    (Panel::World, Some(Action::Target(i)))
                        if !self.new_screen()
                            && self.armed.is_none()
                            && self.hud.world.power.is_none()
                            && self.walk.as_ref().is_none_or(|w| w.who != HERO)
                            && !self.queue.waiting()
                            && (i > 0 || self.phase == Phase::Player)
                            && self.units[i].alive() =>
                    {
                        self.hud.pinned = None;
                        self.open_context(h, i, cursor);
                    }
                    (Panel::Map, Some(Action::Target(i))) if i > 0 && self.units[i].alive() => {
                        self.panel = Panel::Examine(i);
                    }
                    _ => self.act(h, Action::Cancel),
                }
            }
            MouseEventKind::Button(MouseButton::Left, true) => {
                self.hud.searching = false;
                self.keys.editing = false;
                if self.keys.ctrl() && self.panel == Panel::Inventory {
                    self.pointer(h, cursor, MouseEventKind::Button(MouseButton::Right, true));
                    return;
                }
                if self.press_at(h, cursor) {
                    return;
                }
                if let Some(a) = self.click(h, cursor) {
                    if a == Action::End && self.end_pressed() {
                        return;
                    }
                    if self.keys.shifted() {
                        if let Action::Plan(p) = a
                            && matches!(self.panel, Panel::Maneuvers(_))
                        {
                            self.hud.assigning = Some(p);
                            self.hud.pinned = None;
                            return;
                        }
                        // Gear has no stack to split: that one piece goes to storage.
                        if self.panel == Panel::Inventory
                            && let Some((i, mark)) = self.copy_of(a)
                            && !matches!(a, Action::Slot(_))
                        {
                            if matches!(a, Action::Item(_)) && self.campaign.bag.in_use(i) {
                                self.note = "Unequip it first.".into();
                            } else {
                                self.act(h, Action::StashCopy(i, mark));
                            }
                            return;
                        }
                        let split = match a {
                            Action::Item(i) if self.panel == Panel::Inventory => Some((i, true)),
                            Action::Stash(i, _) => Some((i, true)),
                            Action::Retrieve(i, _) => Some((i, false)),
                            _ => None,
                        };
                        if let Some((i, d)) = split {
                            self.act(h, Action::Split(i, d));
                            return;
                        }
                    }
                    if self.panel == Panel::Inventory
                        && self.hud.details.is_none()
                        && matches!(a, Action::Item(_) | Action::Copy(..) | Action::Slot(_))
                    {
                        self.hud.drag = Some((a, cursor));
                    } else {
                        self.act(h, a);
                    }
                } else if self.panel == Panel::World {
                    self.note = "Nobody can walk there.".into();
                }
            }
            MouseEventKind::Button(MouseButton::Left, false) => {
                self.hud.spinning = false;
                if let Some((a, (x, y))) = self.hud.drag.take() {
                    if (cursor.0 - x).abs() + (cursor.1 - y).abs() < 6 {
                        self.act(h, a);
                        return;
                    }
                    let drop = self.hud.hit(cursor);
                    match (a, drop) {
                        (_, Some(Action::Drop(i))) => match self.copy_of(a) {
                            Some((i, mark)) => self.act(h, Action::DropCopy(i, mark)),
                            None => self.request_drop(i),
                        },
                        (Action::Copy(i, mark), Some(Action::Slot(s))) if i.slot() == Some(s) => {
                            self.wear_copy(h, i, mark)
                        }
                        (Action::Item(i), Some(Action::Slot(s)))
                            if i.slot() == Some(s) && !self.campaign.bag.worn(i) =>
                        {
                            self.use_item(h, i)
                        }
                        (
                            Action::Slot(_),
                            Some(Action::Block | Action::Item(_) | Action::Copy(..)),
                        ) => self.act(h, a),
                        (
                            Action::Item(i) | Action::Copy(i, _),
                            Some(Action::Item(j) | Action::Copy(j, _)),
                        ) => {
                            let order = &mut self.campaign.bag.order;
                            if let (Some(a), Some(b)) = (
                                order.iter().position(|k| *k == i),
                                order.iter().position(|k| *k == j),
                            ) {
                                order.swap(a, b);
                                self.hud.sort = 0;
                                self.save(false);
                            }
                        }
                        (Action::Item(i) | Action::Copy(i, _), Some(Action::Slot(_))) => {
                            self.note = if self.campaign.bag.worn(i) {
                                "Already equipped.".into()
                            } else {
                                format!("{} does not fit there.", i.name())
                            };
                        }
                        _ => {}
                    }
                }
            }
            MouseEventKind::Wheel(v)
                if matches!(
                    self.panel,
                    Panel::Inventory | Panel::Examine(_) | Panel::Targeting(..)
                ) =>
            {
                self.turn_preview(15. * v.signum() as f32);
            }
            MouseEventKind::Wheel(v) if self.panel == Panel::Jewels => {
                let gems = self.layout().middle(cursor).0 >= 850;
                self.edit_bench(h, bench::Edit::Page(gems, -v.signum()));
            }
            MouseEventKind::Wheel(v) if matches!(self.panel, Panel::Loot(_) | Panel::Camp) => {
                self.act(h, Action::Scroll(-v.signum()));
            }
            MouseEventKind::Wheel(v) if self.panel == Panel::Map && self.campaign.city() => {
                self.turn_street_page(-v.signum())
            }
            MouseEventKind::Wheel(v) if self.panel == Panel::Keys => {
                self.keys.scroll(-v.signum() * 3)
            }
            MouseEventKind::Wheel(v) if self.panel == Panel::Log => {
                self.act(h, Action::Scroll(v.signum() * 3))
            }
            _ => {}
        }
    }

    fn key_event(&mut self, h: &Handle, k: Dik, down: bool, cursor: (i32, i32)) {
        self.keys.update_modifier(k, down);
        if self.settings_key(k, down) {
            return;
        }
        if self.keys.listen.is_some() {
            self.capture_key(k, down);
            return;
        }
        if !down {
            return;
        }
        if let Some(Action::Screen(m)) = self.bound_key(k) {
            self.act(h, Action::Screen(m));
            return;
        }
        if self.stroke(h, k) || self.held_still(k) {
            return;
        }
        if self.hud.split.is_some() {
            let a = match k {
                Dik::ESCAPE => Action::Close,
                Dik::LEFT | Dik::DOWN | Dik::MINUS => Action::ChangeCount(-1),
                Dik::RIGHT | Dik::UP | Dik::EQUALS => Action::ChangeCount(1),
                Dik::HOME => Action::ChangeCount(-65535),
                Dik::END => Action::ChangeCount(65535),
                _ if matches!(self.keys.lookup(k), Some(Bind::Proceed | Bind::End)) => {
                    Action::ConfirmSplit
                }
                _ => return,
            };
            self.act(h, a);
            return;
        }
        if self.keys.editing || self.hud.searching {
            if matches!(k, Dik::ESCAPE | Dik::RETURN | Dik::NUMPADENTER) {
                self.hud.searching = false;
                self.keys.editing = false;
            }
            return;
        }
        if self.menu_key(h, k) {
            return;
        }
        if self.panel == Panel::HudSize && k != Dik::ESCAPE {
            self.hud_size_key(k);
            return;
        }
        if matches!(self.panel, Panel::Display | Panel::Saves) && k != Dik::ESCAPE {
            return;
        }
        if self.panel == Panel::Keys && matches!(k, Dik::PRIOR | Dik::NEXT | Dik::UP | Dik::DOWN) {
            self.keys.scroll(match k {
                Dik::PRIOR => -10,
                Dik::NEXT => 10,
                Dik::UP => -1,
                _ => 1,
            });
            return;
        }
        if let Panel::Maneuvers(_) = self.panel
            && let Some(n) = self.keys.lookup(k).and_then(Bind::slot)
            && let Some(p) = self.hud.assigning.or_else(|| match self.hud.hit(cursor) {
                Some(Action::Plan(p)) => Some(p),
                _ => None,
            })
        {
            self.set_slot(n, Some(p));
            return;
        }
        if matches!(self.panel, Panel::Targeting(..)) && self.targeting_key(h, k) {
            return;
        }
        if self.panel == Panel::Planner && self.planner_key(h, k) {
            return;
        }
        if self.panel == Panel::Planner
            && let Some(n) = self.keys.lookup(k).and_then(Bind::slot)
        {
            self.act(h, Action::Compose(planner::Edit::Bind(n)));
            return;
        }
        if let Some(a) = self.bound_key(k) {
            if self.startup
                && !matches!(
                    a,
                    Action::Close | Action::Load | Action::Open(Panel::Keys) | Action::Screen(_)
                )
            {
                return;
            }
            if a == Action::End && self.end_pressed() {
                return;
            }
            if a == Action::WalkKeys {
                // Releasing Ctrl before W must not start a walk.
                self.keys.taken.push(k);
            }
            if a == Action::Examine {
                if self.hud.pinned.take().is_some() {
                    return;
                }
                match (self.panel, self.hud.hit(cursor)) {
                    (Panel::Context(i, ..), _) => self.panel = Panel::Examine(i),
                    (Panel::Inventory, Some(a)) if self.inspect(Some(a)) => {}
                    (Panel::World | Panel::Map, Some(Action::Target(i))) if i > 0 => {
                        self.panel = Panel::Examine(i)
                    }
                    (Panel::Examine(_), _) => self.panel = Panel::World,
                    (_, Some(a)) if self.hud.last_tip.as_ref().is_some_and(|(b, _)| a == *b) => {
                        self.hud.pinned = self.hud.last_tip.as_ref().map(|(_, t)| t.clone());
                        self.hud.pinned_frame = Default::default();
                        self.hud.clear_hover();
                    }
                    (Panel::Planner | Panel::Targeting(..), _) => {}
                    _ => self.act(h, a),
                }
            } else {
                self.act(h, a);
            }
        }
    }

    /// The original frames its talks, camera tracks and films for a 4:3 picture, and wide screens see more at the
    /// sides. The picture of play keeps its width and makes room for the rows of actions.
    fn shape_picture(&self, h: &Handle) {
        let size = self.target_size();
        let playing = !self.filmed();
        let covered = if playing { self.covered() } else { 0. };
        h.run(|r, _| {
            let camera = &r.camera;
            let filmed = camera.take().is_some() || camera.path().is_some();
            let told = self.story.talk.is_some() || self.story.in_shot();
            if !playing && (filmed || told || self.story.shop.is_some()) {
                r.camera.set_dialogue_viewport(size);
            } else {
                r.camera.set_mines_viewport(size, covered);
            }
        });
    }

    pub(crate) fn update(&mut self, h: &Handle, input: &mut Input, dt: u32) {
        if self.units.is_empty() {
            return;
        }
        self.proceed(h, input, dt);
        // A scene has begun just now, by hand or after the silence of a fight, and its first picture is on the
        // screen in this frame.
        if self.filmed() && !self.story.lens.open() && !self.lab.preview {
            self.roll_camera(h, 0);
            self.shape_picture(h);
            self.seat_speaker(h);
            self.tell_poses(h);
        }
    }

    // The test arena repeats these steps in `turns/arena/rooms.rs`.
    fn proceed(&mut self, h: &Handle, input: &mut Input, dt: u32) {
        if let Some(hover) = &mut self.hud.hover {
            hover.elapse(dt);
        }
        self.tick_ui(dt);
        if input.take_focus_lost() {
            self.unfocus(h);
        }
        if self.lab.preview {
            self.light_input(h, input, dt);
            return;
        }
        self.set_clip_rates(h);
        self.release_poses(h, dt);
        self.bite_tick(h, dt);
        self.rise_step(h, dt);
        self.factory_alarm(h, dt);
        self.ready_torch(h);
        self.ready_cast(h);
        self.open_originals(h);
        self.script_timers(h, dt);
        self.watch_moments(h);
        self.tend_magic(h);
        if !self.cinematic() {
            self.join_foes(h, true);
            self.foes_come(h);
            self.small_moments();
        }
        self.tower_tick(h, dt);
        self.story.enter_daylight(h, dt);
        if !self.cinematic() {
            self.roll_camera(h, dt);
        }
        self.watch_queue();
        self.tell_humanity(h);
        let keys = input.take_key_events().events;
        self.ui.sounds.key(keys.iter().any(|k| k.down));
        let chars = input.take_chars().events;
        let late = std::mem::take(&mut self.hud.late).into_iter();
        let mut mouse = late.chain(input.take_mouse_events().events).peekable();
        let motion = input.take_mouse_delta();
        let cursor = input.cursor();
        self.hud.point(self.layout(), input.cursor_share());
        self.offer_trophy();
        self.watch_windows(h);
        if self.cinematic() {
            let mut command = None;
            self.typed(h, &chars);
            for k in keys {
                self.keys.update_modifier(k.dik, k.down);
                if !k.down {
                    continue;
                }
                if let Some(Action::Screen(m)) = self.bound_key(k.dik) {
                    self.act(h, Action::Screen(m));
                    continue;
                }
                if self.stroke(h, k.dik) {
                    continue;
                }
                let a = match k.dik {
                    Dik::RETURN | Dik::NUMPADENTER | Dik::SPACE => Action::Advance,
                    Dik::ESCAPE => Action::Skip,
                    Dik(n @ 2..=10) => Action::Answer(usize::from(n - 2)),
                    _ => continue,
                };
                command.get_or_insert(a);
            }
            for e in mouse {
                if let Some(
                    a @ (Action::Advance
                    | Action::Skip
                    | Action::Answer(_)
                    | Action::Trade(..)
                    | Action::MarketPage
                    | Action::Close),
                ) = self.scene_mouse(h, e)
                {
                    command.get_or_insert(a);
                }
            }
            self.mouse_rests(h, input);
            self.held_keys(h, input);
            self.shape_picture(h);
            let command = command.or_else(|| self.ui.wire.scene.take());
            self.roll_camera(h, dt);
            self.scene_tick(h, dt, command);
            if !self.mid_scene() {
                self.view_returns(h);
            }
            // A film has begun or ended just now, and its first picture is on the screen in this frame.
            self.shape_picture(h);
            self.seat_speaker(h);
            self.tell_poses(h);
            if !self.cinematic() {
                self.roll_camera(h, dt);
                self.update_view(h, cursor);
            }
            return;
        }
        if self.hud.searching || self.keys.editing {
            let query = if self.keys.editing {
                self.keys.offset = 0;
                &mut self.keys.query
            } else if self.panel == Panel::Jewels {
                &mut self.hud.bench.query
            } else {
                &mut self.hud.query
            };
            let mut changed = false;
            for &c in &chars {
                changed = true;
                match c {
                    8 => {
                        query.pop();
                    }
                    32..=126 if query.len() < 24 => query.push(c as char),
                    _ => {}
                }
            }
            if changed && self.panel == Panel::Jewels {
                self.search_bench();
            }
        }
        self.typed(h, &chars);
        self.menu_hover(cursor);
        let shown = self.panel;
        // Keep mouse presses between modifier transitions even on a short tap.
        for k in keys {
            while mouse.peek().is_some_and(|e| e.seq < k.seq) {
                let event = mouse.next().unwrap();
                if !self.lab.preview {
                    self.pointer_event(h, event, shown);
                }
            }
            if self.lab.preview {
                self.keys.update_modifier(k.dik, k.down);
            } else {
                self.key_event(h, k.dik, k.down, cursor);
            }
        }
        for e in mouse {
            if !self.lab.preview {
                self.pointer_event(h, e, shown);
            }
        }
        if !self.lab.preview {
            self.mouse_rests(h, input);
        }
        if self.panel == Panel::Audio {
            self.drag_volume(cursor, input.button_down(MouseButton::Left));
        }
        if self.lab.preview || self.cinematic() {
            return;
        }
        self.shape_picture(h);
        self.keys.modifiers = 0;
        for k in [
            Dik::LSHIFT,
            Dik::RSHIFT,
            Dik::LCONTROL,
            Dik::RCONTROL,
            Dik::LMENU,
            Dik::RMENU,
        ] {
            if input.key_down(k) {
                self.keys.update_modifier(k, true);
            }
        }
        self.held_keys(h, input);
        self.hud.labels = self.keys.down(input, Bind::Labels);
        self.hud.cones = self.keys.down(input, Bind::Cones);
        self.hud.held = self.keys.down(input, Bind::Prepare);
        self.watch_end_key(self.keys.down(input, Bind::End), dt);
        if self.hud.resize.is_some() {
            if input.button_down(MouseButton::Left) {
                self.resize_panel(cursor, false);
            } else {
                self.hud.resize = None;
            }
        }
        if !input.button_down(MouseButton::Left) {
            // The release went to another window after Alt+Tab.
            self.hud.moving = None;
            self.hud.drag = None;
        }
        if self.hud.spinning && input.button_down(MouseButton::Left) {
            self.turn_preview(motion.dx as f32 * 0.9);
        }
        let wheel = self.wheel_in_world();
        let runs = self.world_runs();
        if self.reload.is_none() && !self.exit {
            self.steer(h, input, runs);
        }
        if self.panel == Panel::World && self.reload.is_none() && !self.exit {
            if runs {
                self.hold_to_walk(h, cursor, input.button_down(MouseButton::Left), dt);
            } else {
                self.hud.world.follow = None;
            }
            let exploring = self.phase == Phase::Explore && !self.rules.stepping;
            if runs
                && exploring
                && let Some(v) = &mut self.campaign.journey.vitae
            {
                v.elapsed(dt);
            }
            if runs {
                self.play(h, dt);
            }
            // Do not advance companion blood clocks by a combat frame
            // that the lead never received when initiative just ended.
            if runs && self.team() > 1 {
                self.company_tick(h, if exploring { dt } else { 0 });
            }
            if runs {
                self.settle_queue(h, dt);
            }
            if self.phase == Phase::Explore
                && self.campaign.journey.room == prague::Room::LastWalk
                && self.reload.is_none()
                && !self.cinematic()
                && let Some(i) = self.sites.iter().position(|s| {
                    s.kind == SiteKind::Prague(prague::Visit::Threshold)
                        && distance(self.hero().at, s.at) < 100.
                        && self.map.sight(h, self.hero().at, s.at)
                })
            {
                self.visit(h, i, prague::Visit::Threshold);
                return;
            }
            if self.cinematic() {
                return;
            }
            let mut offset = [0.; 3];
            let mut opponent = None;
            let focus = if self.phase == Phase::React {
                Some(self.current())
            } else {
                self.target
            };
            let pos = self.hero().at;
            if let Some(i) = focus
                && self.units[i].alive()
                && !self.units[i].unseen()
                && self.map.sight(h, pos, self.units[i].at)
            {
                let w = (260. / self.range(i).max(1.)).min(0.53);
                offset = std::array::from_fn(|k| (self.units[i].at[k] - pos[k]) * w);
                offset[2] += (self.units[i].kind.height() - 128.) * 0.18;
                if self.range(i) < 270. {
                    let mut chest = self.units[i].at;
                    chest[2] += self.units[i].kind.height() * 0.6;
                    opponent = Some(chest);
                }
            }
            let axis =
                |a, b| f32::from(self.keys.down(input, a)) - f32::from(self.keys.down(input, b));
            let [fwd, side] = self
                .keys
                .directions(input, self.settings.taste.walking, false);
            let dt_s = dt.min(100) as f32 / 1000.;
            if fwd != 0. || side != 0. {
                let old = self.hud.anchor.unwrap_or(pos);
                let mut anchor = old;
                let mut axes = ([0.; 3], [0.; 3]);
                h.run(|r, _| {
                    let basis = r.camera.basis();
                    axes = (basis.forward, basis.right);
                });
                let speed = 450. * dt_s / fwd.hypot(side).max(1.);
                let (forward, right) = axes;
                for k in 0..2 {
                    anchor[k] += speed
                        * (forward[k] / forward[0].hypot(forward[1]).max(0.01) * fwd
                            + right[k] * side);
                }
                let d = distance(pos, anchor);
                let limit = if self.open_room() || self.calm() {
                    900.
                } else {
                    h.run(|r, _| {
                        if let Some((eye, ring)) = &r.scene.horizon
                            && (eye[0] - pos[0]).hypot(eye[1] - pos[1]) < 2.
                        {
                            anchor = nav::Map::pan_visible(pos, anchor, ring);
                        }
                    });
                    self.sight_radius().min(900.)
                };
                if d > limit {
                    anchor = nav::mix(pos, anchor, limit / d);
                }
                let anchor = self.map.pan_floor(old, anchor);
                let p = h
                    .camera(|camera, world| camera.pan_anchor(world, old, anchor))
                    .unwrap_or(old);
                self.hud.anchor = Some(self.map.pan_floor(old, self.map.pan_stop(old, p)));
            }
            if let Some(anchor) = self.hud.anchor {
                if distance(pos, anchor) > 1150. {
                    self.hud.anchor = None;
                    self.hud.detached = false;
                } else {
                    offset = std::array::from_fn(|k| anchor[k] - pos[k]);
                }
            }
            let mut orbit = if input.button_down(MouseButton::Middle) {
                [-0.26 * motion.dx as f32, 0.18 * motion.dy as f32]
            } else {
                [0.; 2]
            };
            orbit[0] += axis(Bind::RotateLeft, Bind::RotateRight) * 115. * dt_s;
            orbit[1] += axis(Bind::TiltUp, Bind::TiltDown) * 54. * dt_s;
            let zoom = wheel + axis(Bind::ZoomIn, Bind::ZoomOut) * 7. * dt_s;
            let outdoors = self.lab.place.prague_day();
            use vtm_game::camera::Framing;
            let framing = if self.hud.anchor.is_some() {
                Framing::Pan
            } else {
                Framing::Follow
            };
            h.run(|r, install| {
                // Party order is independent of the follow camera's target.
                let subject = vtm_game::camera::ThingId(self.hero().key as u32);
                if self.team() > 1
                    && r.camera.mode() == vtm_game::camera::CameraMode::Follow
                    && r.camera.follow().target != Some(subject)
                {
                    let mut cam = std::mem::take(&mut r.camera);
                    cam.set_followed(&crate::game::View::of(r, install), subject);
                    r.camera = cam;
                }
                if !self.hud.tactical && r.camera.mode() == vtm_game::camera::CameraMode::Follow {
                    orbit[1] += steering::tilt(
                        &mut self.hud.world.applied_tilt,
                        self.map.serial,
                        self.settings.taste.tilt,
                        r.camera.follow().pitch,
                    );
                }
                r.camera.frame_opponent(opponent);
                r.camera
                    .tactical_view(offset, orbit, zoom, dt, outdoors, framing)
            });
        }
        self.hud.views.elapsed += u64::from(dt);
        self.update_view(h, cursor);
    }
}

#[cfg(test)]
mod tests;
