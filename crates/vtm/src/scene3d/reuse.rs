//! The lists the scene build and the scene passes keep from frame to frame (performance phase 1c,
//! `rules` §4; engine internals, no original behaviour): a level frame allocates nothing once its lists
//! have grown to the frame's size.
//!
//! * [`MatName`]: a draw's material name, shared ([`mat_name`] makes each distinct name once per thread), so a frame's
//!   draws, lights and marks name their materials without a copy each.
//! * [`GroupPool`]: the previous frame's [`GroupDraw`]s, taken back in the same order, so a draw's lists (lightmap
//!   references, surface indices) and a shadow's image keep their capacity.
//! * [`BuildScratch`]: the build's working lists (sector walk, things in view, light places, receivers, silhouettes,
//!   placed model vertices, ...), cleared before each use.
//! * [`ShadowCache`] (performance phase 2a): the last silhouette image of each (thing, light), reused while the
//!   projected triangles do not change; each image carries an identity ([`ShadowImage::id`]) so that the scene pass
//!   uploads an image into its texture only when that texture does not hold it already. On the fast path (phase G4,
//!   `fast path` §7) an image is its triangle list, drawn by the GPU into its texture.
//!
//! Reusing a list changes no value and no order: every list is cleared and refilled by the same code in the same
//! order as the fresh list it replaces (R4).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use render::device::TextureId;
use render::world3d::arena::Polys;
use render::world3d::census::Class;
use render::world3d::scene::{SceneDraw, WorldVertex};
use render::world3d::sectors::{WalkPortal, WalkScratch};
use render::world3d::shadow::{ClipScratch, ShadowLight};
use vtm_game::anim::pose::{Affine, BonePose, BoneScratch};

use super::{GroupDraw, GroupPasses, LitLight, ThingLook};

/// A material name of a draw, shared between the draws of the frames that use it.
pub type MatName = Rc<[u8]>;

thread_local! {
    /// The material names made so far (each distinct name once).
    static NAMES: RefCell<HashSet<MatName>> = RefCell::new(HashSet::new());
}

/// The shared [`MatName`] of `name`.
pub fn mat_name(name: &[u8]) -> MatName {
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        if let Some(n) = names.get(name) {
            return Rc::clone(n);
        }
        let n: MatName = Rc::from(name);
        names.insert(Rc::clone(&n));
        n
    })
}

/// The groups of a previous frame, handed out again in their order ([`GroupPool::group`]).
#[derive(Default)]
pub struct GroupPool {
    /// The previous frame's groups, last first (so `pop` gives them in order).
    groups: Vec<GroupDraw>,
    /// Shadow images no draw holds any more.
    images: Vec<Rc<ShadowImage>>,
}

impl GroupPool {
    /// Takes back the groups of `used` (left empty, its capacity kept) for the next build.
    pub fn refill(&mut self, used: &mut Vec<GroupDraw>) {
        self.groups.clear();
        for mut g in used.drain(..).rev() {
            if let Some(img) = g.image.take()
                && Rc::strong_count(&img) == 1
                && Rc::weak_count(&img) == 0
            {
                self.images.push(img);
            }
            self.groups.push(g);
        }
    }

    /// A group of `class` with `material` and `polygons`, every other field as [`GroupDraw::new`] leaves it (its
    /// lists empty).
    pub fn group(&mut self, class: Class, material: Option<MatName>, polygons: Polys) -> GroupDraw {
        let Some(g) = self.groups.pop() else {
            return GroupDraw::new(class, material, polygons);
        };
        let (mut lightmaps, mut surfaces) = (g.lightmaps, g.surfaces);
        lightmaps.clear();
        surfaces.clear();
        GroupDraw {
            class,
            material,
            lightmaps,
            polygons,
            look: ThingLook::default(),
            thing: None,
            depth: 0.0,
            flags: 0,
            image: None,
            sector: None,
            shell: None,
            surfaces,
        }
    }

    /// A shadow image no draw holds (its old contents left in it), or a new empty one.
    pub fn image(&mut self) -> Rc<ShadowImage> {
        self.images.pop().unwrap_or_default()
    }

    /// Takes `image` back when no one else holds it.
    pub fn give_back(&mut self, image: Rc<ShadowImage>) {
        if Rc::strong_count(&image) == 1 && Rc::weak_count(&image) == 0 {
            self.images.push(image);
        }
    }
}

/// A silhouette image and its identity: two images with the same `id` have the
/// same texels. An id is never given twice in a process ([`ShadowImage::fresh_id`]), so a texture that holds the image
/// of an id holds these texels, across frames and locations.
///
/// On the fast path (`gpu`, performance phase G4) the image is not drawn on the CPU: it is the projected triangle list
/// `tris` it stands for (image coordinates), which the device draws into the texture
/// ([`render::device::RenderDevice::draw_silhouette`]); `texels` is then not read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShadowImage {
    pub texels: Vec<u8>,
    pub id: u64,
    pub gpu: bool,
    pub tris: Vec<[[f64; 2]; 3]>,
}

/// The next image identity (0 is never given: a pooled image's own id is not trusted).
static NEXT_IMAGE_ID: AtomicU64 = AtomicU64::new(1);

impl ShadowImage {
    /// A new identity, never given before in this process.
    pub fn fresh_id() -> u64 {
        NEXT_IMAGE_ID.fetch_add(1, Ordering::Relaxed)
    }
}

/// At most this many (thing, light) silhouettes are kept (Q1660 (m10-shadows)); a shadow beyond them is drawn
/// without being kept.
pub const SHADOW_CACHE_ENTRIES: usize = 256;

/// The key of a kept silhouette: the thing (world order) and its shadow's light point (bit patterns).
type ShadowKey = (usize, [u64; 3]);

/// A kept silhouette: the projected triangles it was drawn from, its image, the build that last used it.
struct CachedShadow {
    tris: Vec<[[f64; 2]; 3]>,
    image: Rc<ShadowImage>,
    used: u64,
}

/// The last silhouette image of each (thing, light) (performance phase 2a, `rules` §4 phase 2a). An image
/// is reused while the projected triangle list is equal bit for bit to the one it was drawn from (the image is a
/// function of that list alone, [`render::world3d::shadow::silhouette_into`]); a changed list is drawn again, and when
/// its texels are those of the kept image the image (and its identity) stays. Bounded: the entries not used by the
/// latest build are dropped at its end ([`ShadowCache::end`]), at most [`SHADOW_CACHE_ENTRIES`] are kept, and all are
/// dropped at a location change ([`ShadowCache::begin`]).
///
/// With GPU silhouettes nothing is drawn on the CPU: an image
/// holds its triangle list (the entry's own list stays empty) and a changed list is a new image with a new identity.
#[derive(Default)]
pub struct ShadowCache {
    location: Option<u64>,
    /// The images are triangle lists for the GPU (the fast path), not texels.
    gpu: bool,
    build: u64,
    entries: HashMap<ShadowKey, CachedShadow>,
    /// Triangle lists of dropped entries, kept for new ones.
    spare: Vec<Vec<[[f64; 2]; 3]>>,
    /// The texels being drawn.
    texels: Vec<u8>,
}

/// Whether two triangle lists are equal bit for bit.
fn same_bits(a: &[[[f64; 2]; 3]], b: &[[[f64; 2]; 3]]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(s, t)| {
            s.iter()
                .flatten()
                .zip(t.iter().flatten())
                .all(|(x, y)| x.to_bits() == y.to_bits())
        })
}

impl ShadowCache {
    /// Starts a build of `location`, its images drawn by the GPU when `gpu` (the fast path) and on the CPU
    /// otherwise: a new location, or the other form, drops every kept image.
    pub fn begin(&mut self, location: u64, gpu: bool) {
        if self.location != Some(location) || self.gpu != gpu {
            self.entries.clear();
            self.spare.clear();
            self.location = Some(location);
            self.gpu = gpu;
        }
        self.build += 1;
    }

    /// Ends a build: the entries it did not use are dropped (their lists kept for new entries, their images given
    /// to `pool` when no draw holds them).
    pub fn end(&mut self, pool: &mut GroupPool) {
        let build = self.build;
        for (_, e) in self.entries.extract_if(|_, e| e.used != build) {
            if self.spare.len() < SHADOW_CACHE_ENTRIES {
                self.spare.push(e.tris);
            }
            pool.give_back(e.image);
        }
    }

    /// The silhouette image of the shadow of `thing` from the light point `light` drawn from the projected
    /// triangles `tris`: the kept image when `tris` equals the list it was drawn from, else the image drawn now
    /// (kept for the next build). A list that is kept is swapped with `tris` (no copy): `tris` is left holding some
    /// other list, to be cleared by the caller.
    pub fn image(
        &mut self,
        thing: usize,
        light: [f64; 3],
        tris: &mut Vec<[[f64; 2]; 3]>,
        pool: &mut GroupPool,
    ) -> Rc<ShadowImage> {
        let key = (thing, light.map(f64::to_bits));
        if self.gpu {
            return self.gpu_image(key, tris, pool);
        }
        let build = self.build;
        if let Some(e) = self.entries.get_mut(&key) {
            e.used = build;
            if same_bits(&e.tris, tris) {
                return Rc::clone(&e.image);
            }
            std::mem::swap(&mut e.tris, tris);
            render::world3d::shadow::silhouette_into(&e.tris, &mut self.texels);
            if self.texels != e.image.texels {
                if Rc::get_mut(&mut e.image).is_none() {
                    e.image = pool.image();
                }
                let img = Rc::get_mut(&mut e.image).expect("an image no one else holds");
                std::mem::swap(&mut img.texels, &mut self.texels);
                img.id = ShadowImage::fresh_id();
                img.gpu = false;
            }
            return Rc::clone(&e.image);
        }
        render::world3d::shadow::silhouette_into(tris, &mut self.texels);
        let mut image = pool.image();
        let img = Rc::get_mut(&mut image).expect("a pooled image no one else holds");
        std::mem::swap(&mut img.texels, &mut self.texels);
        img.id = ShadowImage::fresh_id();
        img.gpu = false;
        if self.entries.len() < SHADOW_CACHE_ENTRIES {
            let mut kept = self.spare.pop().unwrap_or_default();
            std::mem::swap(&mut kept, tris);
            self.entries.insert(
                key,
                CachedShadow {
                    tris: kept,
                    image: Rc::clone(&image),
                    used: build,
                },
            );
        }
        image
    }

    /// [`ShadowCache::image`] with GPU silhouettes: the kept image when `tris` equals its list, else an image holding
    /// `tris` (swapped in, no copy) with a new identity.
    fn gpu_image(
        &mut self,
        key: ShadowKey,
        tris: &mut Vec<[[f64; 2]; 3]>,
        pool: &mut GroupPool,
    ) -> Rc<ShadowImage> {
        let build = self.build;
        let fill = |img: &mut ShadowImage, tris: &mut Vec<[[f64; 2]; 3]>| {
            std::mem::swap(&mut img.tris, tris);
            img.gpu = true;
            img.id = ShadowImage::fresh_id();
        };
        if let Some(e) = self.entries.get_mut(&key) {
            e.used = build;
            if same_bits(&e.image.tris, tris) {
                return Rc::clone(&e.image);
            }
            if Rc::get_mut(&mut e.image).is_none() {
                e.image = pool.image();
            }
            fill(
                Rc::get_mut(&mut e.image).expect("an image no one else holds"),
                tris,
            );
            return Rc::clone(&e.image);
        }
        let mut image = pool.image();
        fill(
            Rc::get_mut(&mut image).expect("a pooled image no one else holds"),
            tris,
        );
        if self.entries.len() < SHADOW_CACHE_ENTRIES {
            self.entries.insert(
                key,
                CachedShadow {
                    tris: Vec::new(),
                    image: Rc::clone(&image),
                    used: build,
                },
            );
        }
        image
    }
}

/// A receiving polygon of a shadow ([`super::thing_shadows`]): its corners in [`Receivers::corners`], its level plane
/// (unit normal, offset).
#[derive(Clone, Copy, Debug)]
pub struct Receiver {
    pub first: u32,
    pub end: u32,
    pub normal: [f64; 3],
    pub d: f64,
}

/// The working lists of a shadow's surface search ([`super::shadow_surfaces`]): the sectors it reached (item 1) and the
/// clip coordinates of a polygon's corners for the drawn test (item 2).
#[derive(Default)]
pub struct SurfaceSearch {
    pub reached: Vec<bool>,
    pub corners: Vec<[f64; 4]>,
}

/// The receiving polygons of a shadowing thing, their corners in one list.
#[derive(Default)]
pub struct Receivers {
    pub corners: Vec<[f64; 3]>,
    pub list: Vec<Receiver>,
}

impl Receivers {
    pub fn clear(&mut self) {
        self.corners.clear();
        self.list.clear();
    }

    /// The corners of `r`.
    pub fn corners_of(&self, r: &Receiver) -> &[[f64; 3]] {
        &self.corners[r.first as usize..r.end as usize]
    }
}

/// A placed model group: its material name and its triangles (a list of the frame's arena).
pub type ModelGroup = (Option<MatName>, Polys);

/// The working lists of a placed model ([`super::model_groups_indexed`]).
#[derive(Default)]
pub struct ModelScratch {
    /// The placed vertices of the group being made.
    pub placed: Vec<WorldVertex>,
    /// The triangles of the group at its level of detail.
    pub collapsed: Vec<[u16; 3]>,
    /// A hands part's skin transforms and their working list.
    pub part_skins: Vec<Affine>,
    pub part_world: Vec<Affine>,
}

/// The working lists of a thing's shadows ([`super::thing_shadows`]).
#[derive(Default)]
pub struct ShadowScratch {
    pub candidates: Vec<ShadowLight>,
    pub clip: ClipScratch,
    pub image_tris: Vec<[[f64; 2]; 3]>,
    pub cache: ShadowCache,
}

/// The working lists of the build ([`super::build_frame`]), kept in the scene state between frames.
#[derive(Default)]
pub struct BuildScratch {
    pub portals: Vec<Vec<WalkPortal>>,
    pub walk: WalkScratch,
    pub visible: Vec<usize>,
    pub in_view: Vec<usize>,
    pub light_places: HashMap<usize, [f64; 3]>,
    /// The facing polygons of a world group (performance phase 2b, [`super::location`]).
    pub facing: Vec<usize>,
    pub pose: Vec<BonePose>,
    pub bone_scratch: BoneScratch,
    pub bones: Vec<Affine>,
    pub skins: Vec<Affine>,
    pub variant_skins: Vec<Affine>,
    pub part_skins: Vec<Affine>,
    pub part_world: Vec<Affine>,
    pub lights: Vec<LitLight>,
    pub own_lights: Vec<LitLight>,
    pub scored: Vec<(f64, LitLight)>,
    pub groups: Vec<ModelGroup>,
    pub sub_groups: Vec<ModelGroup>,
    pub utility_groups: Vec<ModelGroup>,
    pub sil: Vec<ModelGroup>,
    pub model: ModelScratch,
    /// The working lists of a shadow's surface search.
    pub surface_search: SurfaceSearch,
    pub receivers: Receivers,
    pub model_tris: Vec<[[f64; 3]; 3]>,
    pub shadow: ShadowScratch,
    pub shadows: Vec<GroupDraw>,
    pub window: WindowScratch,
    pub seen: Vec<bool>,
    pub visit: Vec<usize>,
    pub visited: Vec<(usize, crate::particles::Owner)>,
    pub visited_things: Vec<usize>,
    pub flags_of: Vec<(usize, i32)>,
    pub attached: Vec<usize>,
    pub particle_draws: crate::particles::ParticleFrame,
    pub groups_pool: GroupPool,
}

/// The working lists of the sky-window bounds ([`super::sky_rect`]).
#[derive(Default)]
pub struct WindowScratch {
    pub eyes: Vec<[f64; 3]>,
    pub kept: Vec<[f64; 3]>,
}

/// The working lists of a world group's passes ([`super::World3d::world_passes`]).
#[derive(Default)]
pub struct WorldPassScratch {
    pub refs: Vec<(TextureId, u16, u8)>,
    pub lit: Vec<(TextureId, u16, u8)>,
    pub lit_u: Vec<(TextureId, u16, u8)>,
    pub touched_at: Vec<usize>,
    pub splats: Vec<(usize, Polys)>,
}

/// The working lists of the passes ([`super::World3d`]), kept between frames.
#[derive(Default)]
pub struct PassScratch {
    pub order: Vec<usize>,
    pub by_sector: HashMap<usize, Vec<usize>>,
    pub window: WindowScratch,
    pub wp: WorldPassScratch,
    pub passes: GroupPasses,
    pub world: Vec<SceneDraw>,
    pub sky: Vec<SceneDraw>,
    pub things: Vec<SceneDraw>,
    pub particles: Vec<SceneDraw>,
    pub sorted: Vec<(f64, usize, Range<usize>)>,
    pub sorted_draws: Vec<SceneDraw>,
    pub transparent: Vec<(f64, Range<usize>)>,
    pub transparent_draws: Vec<SceneDraw>,
    pub draws: Vec<SceneDraw>,
    pub heads: Vec<SceneDraw>,
    pub counted: Vec<(bool, usize)>,
}
