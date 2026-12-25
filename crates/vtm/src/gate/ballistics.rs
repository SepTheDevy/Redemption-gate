//! Firearms are a delivery for the existing targeted attacks. All ammunition
//! follows the owning bag through the same save and party transfers as gear.
use super::canvas::*;
use super::*;

pub(super) trait Equipment {
    fn item(self) -> Item;
    fn ammo(self) -> Item;
    fn motion(self) -> &'static str;
}
impl Equipment for Gun {
    fn item(self) -> Item {
        match self {
            Self::Revolver => Item::Revolver,
            Self::Magnum => Item::Magnum,
            Self::Pistol => Item::Pistol,
            Self::HeavyPistol => Item::HeavyPistol,
            Self::Rifle => Item::Rifle,
            Self::Compact => Item::Compact,
            Self::Smg => Item::Smg,
            Self::Assault => Item::Assault,
            Self::Shotgun => Item::Shotgun,
            Self::AutoShotgun => Item::AutoShotgun,
        }
    }
    fn ammo(self) -> Item {
        match self {
            Self::Revolver => Item::Cartridges,
            Self::Magnum => Item::Cartridges,
            Self::Pistol => Item::Nine,
            Self::HeavyPistol => Item::HeavyRounds,
            Self::Rifle => Item::RifleAmmo,
            Self::Compact => Item::Nine,
            Self::Smg => Item::Nine,
            Self::Assault => Item::RifleAmmo,
            Self::Shotgun => Item::Shells,
            Self::AutoShotgun => Item::Shells,
        }
    }
    fn motion(self) -> &'static str {
        match self {
            Gun::Shotgun | Gun::AutoShotgun => "shotgun",
            Gun::Rifle => "rifleaimed",
            Gun::Assault | Gun::Smg => "machinegun",
            Gun::Compact => "uzi",
            _ => "pistol",
        }
    }
}
impl Item {
    pub(super) fn gun(self) -> Option<Gun> {
        Some(match self {
            Self::Revolver => Gun::Revolver,
            Self::Magnum => Gun::Magnum,
            Self::Pistol => Gun::Pistol,
            Self::HeavyPistol => Gun::HeavyPistol,
            Self::Rifle => Gun::Rifle,
            Self::Compact => Gun::Compact,
            Self::Smg => Gun::Smg,
            Self::Assault => Gun::Assault,
            Self::Shotgun => Gun::Shotgun,
            Self::AutoShotgun => Gun::AutoShotgun,
            _ => return None,
        })
    }
    pub(super) fn rounds(self) -> bool {
        matches!(
            self,
            Item::Nine | Item::Cartridges | Item::HeavyRounds | Item::RifleAmmo | Item::Shells
        )
    }
}
impl inventory::Bag {
    pub(super) fn gun(&self) -> Option<Gun> {
        self.get(Slot::Ranged)?.gun()
    }
    pub(super) fn second(&self) -> Option<Gun> {
        let held = self.gun()?;
        if !held.one_hand() || self.get(Slot::Off).is_some() {
            return None;
        }
        self.order
            .iter()
            .rev()
            .filter_map(|i| i.gun())
            .find(|&g| g.one_hand() && g != held)
    }
    pub(super) fn reload(&mut self, gun: Gun) -> u8 {
        if self.count(gun.item()) == 0 {
            return 0;
        }
        let available = self.count(gun.ammo());
        let n = self.magazines[gun as usize].reload(gun, available);
        for _ in 0..n {
            self.take(gun.ammo());
        }
        n
    }
    pub(super) fn can_reload(&self, g: Gun) -> bool {
        let mut sample = self.load(g);
        self.count(g.item()) > 0 && sample.reload(g, self.count(g.ammo())) > 0
    }
    pub(super) fn load(&self, g: Gun) -> Load {
        self.magazines[g as usize]
    }
    pub(super) fn carries(&self, shot: Fire) -> bool {
        (if shot.off { self.second() } else { self.gun() }) == Some(shot.gun)
    }
    pub(super) fn can_fire(&self, shot: Fire) -> bool {
        self.carries(shot) && self.load(shot.gun).cost(shot).is_some()
    }
    pub(super) fn fire(&mut self, shot: Fire) -> bool {
        self.carries(shot) && self.magazines[shot.gun as usize].discharge(shot).is_some()
    }
    pub(super) fn gun_line(&self, gun: Gun) -> String {
        let l = self.load(gun);
        format!(
            "{} / {}{} / {}",
            gun.item().name(),
            l.magazine,
            if l.chambered { "+1" } else { "" },
            self.count(gun.ammo())
        )
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Reload {
    pub gun: Gun,
    pub ms: u32,
}
impl Reload {
    pub(super) fn valid(self, c: &Campaign) -> bool {
        let b = &c.bag;
        (1..=pace::RELOAD_SAVED).contains(&self.ms)
            && (b.gun() == Some(self.gun) || b.second() == Some(self.gun))
            && b.can_reload(self.gun)
    }
}
/// Everybody this near the target of a strafe may be hit as well.
pub(super) const SWEEP: f32 = METRE * 1.5;

impl Gate {
    pub(super) fn aim_tip(&self, g: Gun) -> String {
        self.unsteady().map_or_else(
            || {
                let most = g.aim(self.hero().f.mods.firearms.max(1), 3, 3);
                format!("Firearms 1 / Hold still for a turn / Up to {most} dice")
            },
            Into::into,
        )
    }
    pub(super) fn reload_gun(&self, off: bool) -> Option<Gun> {
        let b = &self.campaign.bag;
        let g = if off { b.second()? } else { b.gun()? };
        b.can_reload(g).then_some(g)
    }
    pub(super) fn begin_reload(&mut self, off: bool) {
        if let Some(gun) = self.reload_gun(off) {
            self.aim = None;
            self.armed = None;
            let ms = pace::RELOAD;
            self.rules.loading = Some(Reload { gun, ms });
            self.note = format!("Reloading {}", gun.item().name());
            self.opening_sound("pistol_large_cock", self.hero().at, 0.28);
        }
    }
    pub(super) fn progress_reload(&mut self, _h: &Handle, dt: u32) -> bool {
        let Some(loading) = self.rules.loading.as_mut() else {
            return false;
        };
        self.tempo.spare = dt.saturating_sub(loading.ms);
        loading.ms = loading.ms.saturating_sub(dt);
        if loading.ms == 0 {
            let gun = loading.gun;
            self.rules.loading = None;
            let n = self.campaign.bag.reload(gun);
            self.message(format!("Loaded {n} / {}", self.campaign.bag.gun_line(gun)));
            if self.phase == Phase::Player {
                // The action is the price. When the turn ends stays the choice of the player.
                self.units[HERO].acted = true;
            } else {
                self.units[HERO].acted = self.rules.stepping;
                self.save(false);
            }
        }
        true
    }
}

impl Gate {
    pub(super) fn gun_tray(&self, c: &mut Canvas, top: i32, right: i32) {
        let b = &self.campaign.bag;
        let Some(g) = b.gun().filter(|_| b.ranged) else {
            return;
        };
        let mut actions = vec![
            ("Shot", Action::Select(g.shot(FireMode::Single))),
            ("Aim", Action::Aim),
            ("Reload", Action::Plan(Plan::Reload(false))),
        ];
        if g.profile().automatic {
            actions.extend([
                ("Burst", Action::Select(g.shot(FireMode::Burst))),
                ("Auto", Action::Select(g.shot(FireMode::Auto))),
                ("Strafe", Action::Select(g.shot(FireMode::Strafe))),
            ]);
        }
        if let Some(other) = b.second()
            && b.can_reload(other)
        {
            actions.push(("Reload II", Action::Plan(Plan::Reload(true))));
        }
        let w = 180 + actions.len() as i32 * 77;
        let x = (640 - w / 2).min(right - w);
        let y = top - 89;
        let row = [x, y, w, 28];
        c.zone(row, Action::Block);
        c.rect(row, 0xee110f14);
        c.border(row, RIM);
        let load = b.load(g);
        let line = format!(
            "{}{} / {} spare",
            load.magazine,
            if load.chambered { "+1" } else { "" },
            b.count(g.ammo())
        );
        c.txt(
            x + 9,
            y + 19,
            &c.fit(&line, BODY, 162),
            if b.load(g).total() > 0 { IVORY } else { AMBER },
            BODY,
        );
        c.tooltip(
            [x, y, 178, 28],
            g.item().name(),
            vec![
                format!(
                    "Magazine {} / Chamber {} / Reserve {}",
                    b.load(g).magazine,
                    u8::from(b.load(g).chambered),
                    b.count(g.ammo())
                ),
                format!(
                    "{} m / {} damage dice / Rate {}",
                    g.profile().range,
                    g.profile().damage,
                    g.profile().rate
                ),
            ],
        );
        for (n, (label, command)) in actions.into_iter().enumerate() {
            let r = [x + 179 + 77 * n as i32, y + 1, 76, 26];
            let ok = self.usable(command);
            let hot = c.zone(r, if ok { command } else { Action::Block });
            c.rect(
                r,
                if ok && hot {
                    0xff54182a
                } else if ok {
                    0xff28232b
                } else {
                    0xff171419
                },
            );
            c.center(
                r[0] + 38,
                y + 19,
                label,
                if ok { SILVER } else { DIM },
                BODY,
            );
            if hot {
                let aim = self.aim_tip(g);
                let tip = match command {
                    Action::Select(k) if k.strafing() => {
                        "Empty magazine / 3 m sweep / Check allies"
                    }
                    Action::Select(k) if k.spray() => {
                        "Half magazine required / +10 dice / +2 difficulty"
                    }
                    Action::Select(k) if k.fire().unwrap().mode == FireMode::Burst => {
                        "3 rounds / +2 dice / +1 difficulty"
                    }
                    Action::Select(_) => "One round / Choose a body part",
                    Action::Aim => &aim,
                    Action::Plan(Plan::Reload(true)) => "Reload the off-hand weapon",
                    _ => "Spend one action / Keep the chambered round",
                };
                c.tooltip(r, label, vec![tip.into()]);
            }
        }
    }

    /// A three-metre sweep centred on the chosen body. Include companions in
    /// both previews and resolution. A solid surface always stops a shot.
    pub(super) fn sweep_targets(&self, to: usize, k: Attack) -> Vec<usize> {
        let mut group = vec![to];
        if !k.strafing() {
            return group;
        }
        let centre = self.units[to].at;
        for (i, u) in self.units.iter().enumerate().skip(1) {
            if i == to
                || !u.alive()
                || (i >= self.team() && !u.engaged && self.phase != Phase::Explore)
            {
                continue;
            }
            if distance(centre, u.at) <= SWEEP
                && k.range_penalty(self.hero().f.weapon, self.range(i) / METRE)
                    .is_some()
            {
                group.push(i);
            }
        }
        group[1..].sort_by(|&a, &b| {
            distance(centre, self.units[a].at).total_cmp(&distance(centre, self.units[b].at))
        });
        group
    }
    pub(super) fn volley_panel(&self, c: &mut Canvas, to: usize, k: Attack) {
        let Some(s) = k.fire() else { return };
        let group = self.sweep_targets(to, k);
        let danger = group.iter().any(|&i| i < self.team());
        let pool = self.attack_profile(k, to);
        let rect = [263, 526, 754, 158];
        c.zone(rect, Action::Block);
        c.panel(rect);
        let loaded = self.campaign.bag.load(s.gun).total();
        c.txt(290, 566, s.label(), SILVER, TITLE);
        c.right(
            985,
            566,
            &format!(
                "{}d at {}  /  {:.1} m  /  All {} rounds",
                pool.attack_pool(k),
                k.difficulty(pool, self.profile(to)),
                self.range(to) / METRE,
                loaded
            ),
            IVORY,
            BODY,
        );
        let bodies = group
            .iter()
            .map(|&i| self.units[i].name())
            .collect::<Vec<_>>()
            .join(" / ");
        c.txt(
            290,
            596,
            &c.fit(&bodies, BODY, 690),
            if danger { AMBER } else { IVORY },
            BODY,
        );
        let hint = if danger {
            "Ally in sweep"
        } else if k.strafing() && group.len() == 1 {
            "Lone target / Half successes"
        } else if k.strafing() {
            "3 m / Share successes"
        } else {
            "No called shots"
        };
        c.txt(290, 640, hint, if danger { AMBER } else { DIM }, BODY);
        c.button([696, 615, 114, 39], "Cancel", Action::Cancel, false);
        c.button(
            [818, 615, 167, 39],
            if danger { "Fire anyway" } else { "Fire" },
            Action::ConfirmAttack,
            true,
        );
    }
    /// Whether a dodge against this attack ends behind cover or prone.
    pub(super) fn dives(kind: Attack) -> bool {
        kind.fire().is_some() || kind.launcher()
    }
    /// Look for cover once while a shot at the hero waits for the answer.
    pub(super) fn scout_refuge(&mut self, h: &Handle) {
        let known = self.hud.views.refuge;
        self.hud.views.refuge = (self.phase == Phase::React && Self::dives(self.maneuver()))
            .then(|| known.unwrap_or_else(|| self.refuge(h, self.current(), HERO).is_some()));
    }
    /// Whether a dodge against the incoming shot puts the hero on the ground.
    pub(super) fn dodge_drops(&self) -> bool {
        self.phase == Phase::React
            && (self.hud.views.refuge == Some(false) || self.hero().f.movement() < 1.0)
            && Self::dives(self.maneuver())
    }
    /// Whether a foe in this fight carries a gun.
    pub(super) fn under_fire(&self) -> bool {
        (self.team()..self.units.len()).any(|i| {
            let u = &self.units[i];
            u.alive() && u.engaged && self.ammo(i).is_some()
        })
    }
    /// The nearest place a metre away that hides `to` from `who`.
    /// Neither side of a hold leaves the spot.
    fn refuge(&self, h: &Handle, who: usize, to: usize) -> Option<(usize, Pos)> {
        if self.held(to) || to < self.team() && self.rules_of(to).grip.is_some() {
            return None;
        }
        let origin = self.units[to].at;
        let mut start = self.units[who].at;
        start[2] += self.units[who].kind.height() * 0.72;
        let height = self.units[to].kind.height();
        let tree = self.map.tree(origin);
        (0..12).find_map(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 12.).sin_cos();
            let (cell, at) = self.map.locate([
                origin[0] + s * METRE * 1.1,
                origin[1] + c * METRE * 1.1,
                origin[2],
            ]);
            if distance(origin, at) < METRE
                || self
                    .units
                    .iter()
                    .any(|u| u.alive() && distance(u.at, at) < 30.)
            {
                return None;
            }
            let mut low = at;
            low[2] += height * 0.18;
            if self.map.ray(h, start, low) {
                return None;
            }
            let route = self.map.route(&tree, origin, at)?;
            (nav::length(origin, &route) <= 1.35 * METRE && self.map.sight(h, origin, at))
                .then_some((cell, at))
        })
    }
    /// V20 p. 275. A bullet dodge seeks reachable cover a metre away.
    /// No path means the dodger drops prone. It never grants another action.
    pub(super) fn dive(&mut self, h: &Handle, who: usize, to: usize) {
        if !self.units[to].alive() {
            return;
        }
        let origin = self.units[to].at;
        let next = self.refuge(h, who, to);
        let unit = &mut self.units[to];
        let name = unit.name();
        if let Some((cell, at)) = next.filter(|_| unit.f.movement() >= 1.0) {
            unit.condition.moved += distance(origin, at);
            unit.cell = cell;
            unit.at = at;
            h.run(|r, _| world::place(r, unit.key, at));
            self.log(format!("{name} dives for cover."));
            self.sample_cover(h);
        } else {
            unit.condition.prone = true;
            self.log(format!("{name} drops prone."));
        }
    }
}
impl Gate {
    pub(super) fn muzzle(&self, h: &Handle, who: usize, to: usize, k: Attack) {
        let Some(s) = k.fire() else { return };
        let u = &self.units[who];
        let mut at = u.at;
        let dest = self.units[to].at;
        let len = (dest[0] - at[0]).hypot(dest[1] - at[1]).max(1.);
        let reach = if s.gun.one_hand() { 29. } else { 40. };
        for i in 0..2 {
            at[i] += (dest[i] - at[i]) / len * reach;
        }
        at[2] += u.kind.height() * 0.72;
        let count = match s.mode {
            FireMode::Single => 1,
            FireMode::Burst => 3,
            _ => 5,
        };
        h.run(|r, _| {
            r.scene
                .sweep
                .flash(r.scene.game_ms, at.map(f64::from), count)
        });
    }
}

impl Resident {
    pub(in crate::gate) fn gunner(self) -> Option<(Gun, u8)> {
        match self {
            Self::SerpentGun => Some((Gun::Assault, 2)),
            Self::SewerGun => Some((Gun::Smg, 1)),
            Self::VenShot => Some((Gun::Shotgun, 2)),
            Self::VenPistol => Some((Gun::Pistol, 2)),
            Self::ModernOrsi => Some((Gun::Pistol, 3)),
            Self::GioRevolver => Some((Gun::Revolver, 2)),
            Self::GioAuto => Some((Gun::Assault, 2)),
            Self::GioRifle => Some((Gun::Assault, 1)),
            Self::LeopoldAide => Some((Gun::Pistol, 1)),
            Self::LeopoldGuard => Some((Gun::Shotgun, 2)),
            _ => None,
        }
    }
}
/// An actor has one equipped weapon. Only changed magazines occupy save space.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Ammo {
    pub key: usize,
    pub gun: Gun,
    pub loaded: Load,
    pub spare: u8,
}
impl Ammo {
    pub(in crate::gate) fn fresh(key: usize, gun: Gun) -> Self {
        let mut loaded = Load::default();
        loaded.reload(gun, gun.profile().capacity.into());
        Self {
            key,
            gun,
            loaded,
            spare: gun.profile().capacity / 2,
        }
    }
    pub(in crate::gate) fn valid(self) -> bool {
        self.loaded.valid(self.gun) && self.spare <= self.gun.profile().capacity
    }
    pub(in crate::gate) fn next(self, round: u32) -> Option<Attack> {
        let mode = if self.gun.profile().automatic && self.loaded.total() >= 3 && round % 2 == 1 {
            FireMode::Burst
        } else {
            FireMode::Single
        };
        (self.loaded.total() > 0).then(|| self.gun.shot(mode))
    }
}
impl Gate {
    /// Take the first example of a firearm and only the rounds left in
    /// this shooter's loadout. Defeat is recorded before the transfer.
    pub(super) fn loot_gun(&mut self, i: usize) {
        let Some(a) = self.ammo(i) else { return };
        let rounds = u16::from(a.loaded.total()) + u16::from(a.spare);
        let added = self.campaign.bag.count(a.gun.item()) == 0;
        if added {
            let site = self.campaign.loot_site("gun", self.units[i].key);
            self.campaign.receive(&site, a.gun.item(), 1);
        }
        self.campaign.bag.add(a.gun.ammo(), rounds);
        if rounds > 0 || added {
            self.log(format!(
                "{} / +{} {}",
                a.gun.item().name(),
                rounds,
                a.gun.ammo().name()
            ));
        }
    }
    pub(in crate::gate) fn ammo(&self, i: usize) -> Option<Ammo> {
        let u = &self.units[i];
        let Kind::Resident(r) = u.kind else {
            return None;
        };
        let (g, _) = r.gunner()?;
        Some(
            self.campaign
                .level()
                .ammo
                .iter()
                .find(|a| a.key == u.key)
                .copied()
                .unwrap_or_else(|| Ammo::fresh(u.key, g)),
        )
    }
    pub(in crate::gate) fn store_ammo(&mut self, ammo: Ammo) {
        let map = &mut self.campaign.level_mut().ammo;
        if let Some(state) = map.iter_mut().find(|a| a.key == ammo.key) {
            *state = ammo;
        } else {
            map.push(ammo);
        }
    }
    pub(in crate::gate) fn enemy_reload(&mut self, who: usize) -> bool {
        if self.units[who].condition.disarmed || self.rules.grip.is_some_and(|p| p.foe == who) {
            return false;
        }
        if let Some(mut a) = self.ammo(who)
            && a.loaded.total() == 0
            && a.spare > 0
        {
            let n = a.loaded.reload(a.gun, u16::from(a.spare));
            a.spare -= n;
            self.store_ammo(a);
            self.opening_sound("pistol_large_cock", self.units[who].at, 0.22);
            self.log(format!(
                "{} reloads / {}",
                self.units[who].name(),
                bench::plural(n.into(), "round")
            ));
            self.pass_enemy();
            return true;
        }
        false
    }
}
