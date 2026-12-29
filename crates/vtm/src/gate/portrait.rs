//! Render the actual NOD models with the game's own material pipeline. The
//! portraits sample the standing animation and are cached per floor and texture set.
//! Only the equipment model is rendered on every frame of the inventory.
use super::{
    ui::{
        kit::Kit,
        memo::{Memo, bits, sum_all},
        shots::Order,
    },
    *,
};
use crate::scene3d::{self, MenuView, SceneFrame, World3d};
use render::{
    device::RenderDevice,
    world3d::projection::{CameraFrame, CameraRect, Lens, project},
};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};
use vtm_game::anim::{clip::ClipLibrary, motion, pose::clip_pose};
use vtm_game::world::orient::matrix_of_euler;

pub(super) const PREVIEW: [i32; 4] = [338, 153, 246, 352];
/// A model as it sat for its portrait. Every size is drawn from it.
pub(super) struct Bust {
    view: MenuView,
    sitting: u64,
}
impl Bust {
    fn new(view: MenuView) -> Self {
        static SITTINGS: AtomicU64 = AtomicU64::new(1);
        Self {
            view,
            sitting: SITTINGS.fetch_add(1, Ordering::Relaxed),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Face {
    Fighter(Kind),
    Revenant,
    Companion(Person),
    Figure(Person),
    Anezka,
}
impl Unit {
    pub(super) fn portrait(&self) -> Face {
        if let Some(person) = self.person
            && person != Person::Christof
        {
            return Face::Companion(person);
        }
        match self.role {
            Role::Revenant => Face::Revenant,
            _ => self.kind.into(),
        }
    }
}
impl From<Kind> for Face {
    fn from(kind: Kind) -> Self {
        Self::Fighter(kind)
    }
}
impl From<Person> for Face {
    /// The same face as `Unit::portrait`: Christof sits for his as a fighter.
    fn from(who: Person) -> Self {
        match who {
            Person::Christof => Self::Fighter(Kind::Christof),
            _ => Self::Companion(who),
        }
    }
}
#[derive(Default)]
pub(super) struct Views {
    size: (u32, u32),
    pub body_map: targeting::BodyMap,
    busts: HashMap<Face, Bust>,
    appearance: HashMap<Person, &'static [u8]>,
    live: Option<MenuView>,
    camera: Option<(CameraFrame, Lens)>,
    pub forward: Pos,
    pub path: Vec<Pos>,
    pub walkable: bool,
    pub aim: Option<Pos>,
    pub elapsed: u64,
    pub capture: bool,
    pub visible: Vec<bool>,
    pub bones: Vec<Pos>,
    pub near: Vec<bool>,
    /// The way under the pointer and the chests in sight, kept while they hold.
    memo: Memo,
    /// Whether a dodge against the shot now incoming finds cover.
    pub refuge: Option<bool>,
    /// Where a Kick with Giant's Blood would drive each foe.
    pub flights: relics::Flights,
}
fn viewport(layout: interface::Layout, [x, y, w, h]: [i32; 4]) -> [f32; 4] {
    let (a, b) = layout.virtual_point((x, y));
    let (c, d) = layout.virtual_point((x + w, y + h));
    [a, b, c, d]
}
impl Views {
    /// A fixed camera, so that checks without a graphics card see the field.
    #[cfg(test)]
    pub fn look_from(&mut self, pos: [f64; 3], at: [f64; 3], size: (u32, u32)) {
        let unit = |v: [f64; 3]| v.map(|x| x / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
        let forward = unit(std::array::from_fn(|i| at[i] - pos[i]));
        let right = unit([forward[1], -forward[0], 0.]);
        let cross = |a: [f64; 3], b: [f64; 3]| {
            std::array::from_fn(|i| {
                a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3]
            })
        };
        self.size = size;
        self.camera = Some((
            CameraFrame {
                pos,
                right,
                up: cross(right, forward),
                forward,
            },
            Lens {
                fov_deg: 60.,
                near: 1.,
                far: 9000.,
            },
        ));
    }
    /// World units for one unit of the old layout, at the distance one.
    pub fn per_unit(&self) -> Option<f32> {
        let (_, lens) = self.camera.as_ref()?;
        let rect = CameraRect::from_size(0, 0, self.size.0, self.size.1);
        Some(1. / lens.focal(&rect).max(1.))
    }
    pub fn screen(&self, p: Pos) -> Option<(i32, i32)> {
        self.spot(p).map(|(x, y)| (x as i32, y as i32))
    }
    /// The same between the units, for lines and rings.
    pub fn spot(&self, p: Pos) -> Option<(f32, f32)> {
        let (camera, lens) = self.camera.as_ref()?;
        let eye = camera.eye(p.map(f64::from));
        if eye[2] < 4. {
            return None;
        }
        let v = project(
            eye,
            &CameraRect::from_size(0, 0, self.size.0, self.size.1),
            lens,
        )?;
        Some((
            v.x.clamp(-2000., 3200.) as f32,
            v.y.clamp(-1600., 2400.) as f32,
        ))
    }
}
impl Gate {
    fn head_model(&self, person: Person) -> &'static [u8] {
        if self.team() == 1 && person == Person::Christof {
            let body = self.body();
            if body == b"christof_wounded.nod" {
                return b"christof_human.nod";
            }
            return body;
        }
        self.campaign.company_model(person)
    }

    fn original_head(
        &self,
        r: &mut Running,
        install: &Install,
        clips: &mut ClipLibrary<crate::game::InstallClips>,
        p: Person,
    ) -> Option<MenuView> {
        let body = self.head_model(p);
        let name = [body.strip_suffix(b".nod")?, b"H.nod"].concat();
        let model = r.assets.model(install, &name)?;
        let idle: &[u8] = match p {
            Person::Christof => b"ChristofHead_idle.nad",
            Person::Serena => b"Serena_Head_idle.nad",
            Person::Wilhem => b"WilhemHead_idle.nad",
            Person::Erik => b"Erik_Head_idle.nad",
            Person::Pink => b"PinkHead_idle.nad",
            // No separate Lily head motion set in the retail archive.
            Person::Lily => return Some(scene3d::party_head(&model, None, self.hud.views.elapsed)),
            Person::Samuel => b"samuelHead_idle.nad",
        };
        let pose = clips
            .get(idle)
            .ok()
            .map(|clip| clip_pose(&clip.nad, 0., model.bones.len()));
        let v = scene3d::party_head(&model, pose.as_deref(), self.hud.views.elapsed);
        (!v.groups.is_empty()).then_some(v)
    }
    fn torch_portrait(
        &self,
        r: &Running,
        clips: &mut ClipLibrary<crate::game::InstallClips>,
    ) -> Option<MenuView> {
        let anim = r.anims.get(self.ally.as_ref()?.key)?.as_ref()?;
        let set = anim.set.as_ref()?;
        let clip = ["special3", "stand"]
            .into_iter()
            .find_map(|name| {
                let key = vtm_game::rpg::combat::world::body_key(name)?;
                clips.get(&set.run(key, false).first()?.clip_name()).ok()
            })
            .or_else(|| {
                let stand = motion::standard_motion(set, &motion::StandardInputs::default())?;
                clips.get(&set.run(stand, false).first()?.clip_name()).ok()
            })?;
        let pose = clip_pose(&clip.nad, 0., anim.player.bone_count());
        let mut v = scene3d::equipped_view(
            &anim.model,
            Some(&pose),
            &matrix_of_euler([0., 0., 18.]),
            self.hud.views.elapsed,
            None,
            &[],
            false,
        );
        v.clear = render::device::Argb::new(255, 24, 37, 39);
        v.camera.pos = [6., 102., 118.];
        Some(v)
    }

    pub(super) fn view(
        &self,
        r: &mut Running,
        install: &Install,
        u: &Unit,
        portrait: Option<&mut ClipLibrary<crate::game::InstallClips>>,
        map: Option<&mut targeting::BodyMap>,
    ) -> Option<MenuView> {
        let full = portrait.is_none() || map.is_some();
        let ti = r.index_of(u.id)?;
        let hero = u.kind == Kind::Christof;
        let mut parts = vec![];
        if full && map.is_none() {
            if let Some(name) = r.world.things[ti].wielded.clone()
                && let Some(n) = scene3d::wield_model_name(install, r, ti, &name)
                && let Some(m) = r.assets.model(install, &n)
            {
                parts.push(m);
            }
            let bag = self
                .campaign
                .party
                .others
                .iter()
                .find(|m| Some(m.person) == u.person)
                .map_or(&self.campaign.bag, |m| &m.bag);
            if hero
                && u.f.shield
                && let Some(n) = Self::shield_model(bag, r, u.id)
                && let Some(m) = r.assets.model(install, &n)
            {
                parts.push(m);
            }
        }
        let variant = if hero {
            r.assets.model(
                install,
                if self.team() > 1 {
                    self.campaign.company_model(u.person.unwrap())
                } else {
                    self.body()
                },
            )
        } else {
            None
        };
        let anim = r.anims[ti].as_mut()?;
        // A hit or crouch at the moment of a load must not displace
        // the cached portrait. Sample a separate, unarmed stand without
        // changing this actor's playback, weapon, combat state or RNG.
        let standing = portrait.and_then(|clips| {
            let set = anim.set.as_ref()?;
            let m = motion::standard_motion(set, &motion::StandardInputs::default())?;
            let file = set.run(m, false).first()?.clip_name();
            let clip = clips.get(&file).ok()?;
            Some(clip_pose(&clip.nad, 0., anim.player.bone_count()))
        });
        let pose = standing
            .as_deref()
            .unwrap_or_else(|| anim.player.ensure_pose(r.frame_no));
        let yaw = if let Some(map) = &map {
            map.yaw
        } else if full {
            self.hud.yaw + 18.
        } else if hero {
            20.
        } else {
            -18.
        };
        let turn = matrix_of_euler([0., 0., yaw]);
        let mut v = scene3d::equipped_view(
            &anim.model,
            Some(pose),
            &turn,
            self.hud.views.elapsed,
            variant.as_deref(),
            &parts,
            map.is_some() || u.kind == Kind::WarGhoul,
        );
        v.clear = if hero {
            render::device::Argb::new(255, 24, 33, 38)
        } else {
            render::device::Argb::new(255, 42, 23, 26)
        };
        if full {
            let layout = self.layout();
            let (dx, dy) = if map.is_some() {
                self.dock_origin()
            } else {
                layout.center()
            };
            let [x, y, w, h] = if map.is_some() {
                targeting::AREA
            } else {
                PREVIEW
            };
            v.rect = viewport(layout, [x + dx, y + dy, w, h]);
            let (y, z) = match u.kind {
                Kind::Christof | Kind::Knight | Kind::Resident(_) => (226., 91.),
                Kind::Rat | Kind::Leader => (181., 38.),
                Kind::WarGhoul => (336., 117.),
                Kind::Szlachta | Kind::Captain => (246., 75.),
                Kind::Ahzra => (286., 101.),
            };
            v.camera.pos = [5., y, z];
            if let Some(map) = map {
                v.clear = render::device::Argb::new(255, 29, 23, 26);
                map.project(u.kind, &anim.model, pose, &turn, standing.is_some(), &mut v);
            }
        } else if (matches!(u.kind, Kind::Resident(_) | Kind::Knight)
            || u.person == Some(Person::Samuel))
            && let Some(p) = targeting::bust(u.kind, &anim.model, pose, &turn)
        {
            v.camera.pos = p;
        } else {
            let (y, z) = match u.kind {
                Kind::Christof if u.person == Some(Person::Erik) => (84., 113.),
                Kind::Christof if u.person == Some(Person::Serena) => (77., 106.),
                Kind::Christof if u.person == Some(Person::Lily) => (76., 105.),
                Kind::Christof if u.person == Some(Person::Samuel) => (99., 127.),
                Kind::Resident(Resident::WarBeast) => (250., 115.),
                Kind::Resident(Resident::BoneWarden | Resident::Sculpted) => (142., 72.),
                Kind::Resident(Resident::Vozhd) => (451., 205.),
                Kind::Resident(Resident::Vukodlak) => (97., 166.),
                Kind::Resident(Resident::Zulo) => (335., 153.),
                Kind::Resident(Resident::Hellhound) => (148., 61.),
                Kind::Christof | Kind::Knight | Kind::Resident(_) => (91., 122.),
                Kind::Rat | Kind::Leader => (123., 43.),
                Kind::Szlachta | Kind::Captain => (129., 61.),
                Kind::WarGhoul => (250., 115.),
                Kind::Ahzra => (106., 144.),
            };
            v.camera.pos = [
                match u.kind {
                    Kind::Christof => 1.,
                    Kind::Rat | Kind::Leader => -15.,
                    Kind::Szlachta | Kind::Captain => -14.,
                    _ => 0.,
                },
                y,
                z,
            ];
        }
        Some(v)
    }
    /// A frame of a check run that nobody looks at.
    pub(crate) fn draws_nothing(&self) -> bool {
        self.verify_fast && !self.hud.views.capture
    }
    pub(super) fn update_view(&mut self, h: &Handle, cursor: (i32, i32)) {
        if self.draws_nothing() {
            return;
        }
        self.hud.views.live = None;
        let absent = ui::windows::parts::saves::faces(self);
        for u in self.units.iter().take(self.team()) {
            if let Some(p) = u.person {
                let model = self.head_model(p);
                let views = &mut self.hud.views;
                if views.appearance.insert(p, model) != Some(model) {
                    let drop = [u.portrait(), Face::Figure(p)];
                    views.busts.retain(|k, _| !drop.contains(k));
                }
            }
        }
        {
            let mut state = h.st();
            let state = &mut *state;
            let (Some(r), Some(install), Some(clips)) = (
                state.running.as_mut(),
                state.install.as_ref(),
                state.clips.as_mut(),
            ) else {
                return;
            };
            if matches!(self.panel, Panel::Inventory | Panel::Sheet) {
                self.hud.views.live = self.view(r, install, self.hero(), None, None);
            } else if let Panel::Examine(i) = self.panel {
                self.hud.views.live = self.view(r, install, &self.units[i], None, None);
            } else if let Some((i, view)) = ui::windows::parts::character::bag::live(self) {
                // The figure in the character window, in the shape of its niche.
                self.hud.views.live = self.view(r, install, &self.units[i], None, None);
                if let Some(v) = self.hud.views.live.as_mut() {
                    (v.rect, v.clear) = view;
                }
            } else if let Panel::Targeting(i, ..) = self.panel
                && !self.new_screen()
            {
                let mut map = std::mem::take(&mut self.hud.views.body_map);
                self.hud.views.live =
                    self.view(r, install, &self.units[i], Some(clips), Some(&mut map));
                if self.hud.views.live.is_some() {
                    self.hud.views.body_map = map;
                }
            }
            if self.ally.is_some()
                && !self.hud.views.ready(Face::Anezka)
                && let Some(v) = self.torch_portrait(r, clips)
            {
                self.hud.views.sit(Face::Anezka, v);
            }
            for u in &self.units {
                let face = u.portrait();
                if let Some(p) = u.person {
                    let figure = Face::Figure(p);
                    if !self.hud.views.ready(figure)
                        && let Some(mut view) = self.view(r, install, u, Some(clips), None)
                    {
                        view.camera.pos = [0., 279., 94.];
                        self.hud.views.sit(figure, view);
                    }
                    if !self.hud.views.ready(face)
                        && let Some(head) = self.original_head(r, install, clips, p)
                    {
                        self.hud.views.sit(face, head);
                    }
                }
                if self.hud.views.ready(face) || !u.alive() {
                    continue;
                }
                if let Some(v) = self.view(r, install, u, Some(clips), None) {
                    self.hud.views.sit(face, v);
                }
            }
            // A save may show companions who are not here now. One a frame.
            if let Some(p) = absent
                && let Some(head) = self.original_head(r, install, clips, p)
            {
                self.hud.views.sit(p.into(), head);
            }
        }
        let at = self.hero().at;
        let vision = if self.auspex() { 2. } else { 1. };
        let seen = |(i, u)| self.party_sees(h, u) && !self.left_outside(i);
        self.hud.views.visible = self.units.iter().enumerate().map(seen).collect();
        // Drawing a paused frame must not uncover another batch of map
        // faces, discover a landmark or change the turn being inspected.
        if self.world_runs() {
            self.learn_floor(h);
            self.scout_refuge(h);
            self.scout_flights(h);
        }
        self.hud.views.bones.clear();
        if self.panel == Panel::World
            && !self.cinematic()
            && self.campaign.has_dots(training::BONE) > 0
            && self.nearby_remains()
        {
            let summon = !matches!(
                self.hud.hit(cursor),
                Some(Action::Blood(vitae::Power::Art(
                    discipline::Art::Seal | discipline::Art::Familiar
                )))
            );
            self.hud.views.bones = self.bone_targets(h, summon);
        }
        let reach = self.pointer_reach() * vision;
        let views = &mut self.hud.views;
        views.path.clear();
        views.aim = None;
        views.walkable = false;
        if !matches!(
            self.panel,
            Panel::World
                | Panel::Context(..)
                | Panel::Targeting(..)
                | Panel::Planner
                | Panel::Maneuvers(_)
        ) {
            return;
        }

        // Something in the room may move without a door: look again four times
        // a second.
        let sites = sum_all(self.sites.iter().map(|s| (s.used, s.key, bits(s.at))));
        let ways = self.map.ways();
        let key = (bits([vision]), bits(at), ways, sites, views.elapsed / 250);
        let near = views.memo.get("near", key, || -> Vec<bool> {
            let near = |s: &Site| {
                !s.used
                    && distance(at, s.at) < reach
                    && (s.kind == SiteKind::Dropped && distance(at, s.at) < 35.
                        || self.map.site_clear(h, at, s)
                        || s.kind == SiteKind::Prague(prague::Visit::Sword)
                            && distance(at, s.at) < 145.)
            };
            self.sites.iter().map(near).collect()
        });
        views.near.clone_from(&near);
        let at = self.pointed(h, cursor);
        self.look_at(h, at);
        self.look_for_things(h);
    }
    pub(crate) fn portraits(
        &mut self,
        w: &mut World3d,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        kit: &mut Kit,
    ) {
        let layout = self.layout();
        let views = &mut self.hud.views;
        views.size = layout.size;
        views.camera = Some((
            frame.camera,
            Lens {
                fov_deg: frame.fov,
                near: 1.,
                far: frame.far,
            },
        ));
        views.forward = frame.camera.forward.map(|v| v as f32);
        let people = views.busts.iter().map(|(&face, bust)| {
            let figure = matches!(face, Face::Figure(_));
            (face, figure, bust.sitting)
        });
        let lost = |t| !dev.ui_target_ready(t);
        let orders = kit.shots.orders(people, &mut kit.textures, lost);
        for Order { face, texture } in orders {
            if let Some(bust) = views.busts.get_mut(&face)
                && dev.begin_ui_target(texture, &kit.textures, 0xff181b22)
            {
                // The whole of the texture.
                bust.view.rect = [0., 0., 640., 480.];
                w.render_menu_view(dev, &mut bust.view);
                dev.end_ui_target();
            }
        }
    }
    /// Draws the live figure of a window into its own texture, twice as large
    /// as it is shown, so that its edges are smooth.
    pub(crate) fn preview(&mut self, w: &mut World3d, dev: &mut dyn RenderDevice, kit: &mut Kit) {
        let Some(v) = self.hud.views.live.as_mut() else {
            if let Some(old) = kit.figure.take() {
                kit.textures.remove(old);
            }
            return;
        };
        let (width, height) = dev.size();
        let [l, t, r, b] = v.rect;
        let long = |v: f32, screen: u32, of: f32| {
            let pixels = (v * screen as f32 / of).round().max(1.) as u32 * 2;
            pixels.min(render::ui2d::MAX_SIDE)
        };
        let size = (long(r - l, width, 640.), long(b - t, height, 480.));
        if kit.figure.is_none_or(|f| f.size() != size) {
            if let Some(old) = kit.figure.take() {
                kit.textures.remove(old);
            }
            kit.figure = kit.textures.target(size.0, size.1).ok();
        }
        let Some(figure) = kit.figure else { return };
        if dev.begin_ui_target(figure, &kit.textures, 0xff182126) {
            v.rect = [0., 0., 640., 480.];
            w.render_menu_view(dev, v);
            dev.end_ui_target();
        }
    }
}
impl Views {
    pub fn ready(&self, face: Face) -> bool {
        self.busts.contains_key(&face)
    }
    fn sit(&mut self, face: Face, view: MenuView) {
        self.busts.insert(face, Bust::new(view));
    }
    pub(super) fn refresh_portraits(&mut self) {
        self.appearance.clear();
        self.busts.clear();
    }
}
