//! Who holds a material and when it is released.
//!
//! A material counts its holders and is released when the last one lets go; a released material stays loaded with its
//! state among the 32 most recently released materials and is discarded by the 32nd later release while still unused
//! (a use before that takes it back as it is). Rev 22 (audit m8-audit8-2 note 4): the list is 32 places used in turn;
//! every release puts the released entry into the next place (discarding the unused entry that place still holds) and
//! moves on, a take-back only empties its place, so the entry released as number k is discarded by release k + 32
//! whatever was taken back in between. The holders, one hold each:
//! - a loaded model file (one object per file name, shared by every model made from it), one hold per material name it
//!   lists. When the last model made from it goes the file stays among the 32 most recently released model files; it
//!   lets go of its materials (in the order of its list) only when the 32nd later model-file release discards it. An
//!   inline model of a scene file is a model file of its own, held by its one thing;
//! - a location's level: one hold per name of its material table and one per light map (a material of its own,
//!   unnamed), released when the location is freed, after its things: the location scene's things, the level scene's
//!   things (each scene's things in order, then its sky model), the world's other things, the material table in table
//!   order, the light maps in file order;
//! - a thing's halo material, its dynamic light's splat material, each particle emitter's material;
//! - the engine's own effect materials and the world camera's `fade` / `whiteFlash`, for the whole session.
//!
//! The engine keeps one [`Ledger`] per thread (the scene pass's). Each world frame the holders of the running world are
//! read from its state ([`holding_of`]) and compared with the previous frame's ([`Holding`], kept in the world's scene
//! state): new holders take their holds, holders gone let go. A world that is freed (dropped) lets go of everything in
//! the order above. The materials a release discards are handed to the renderer with the next frame
//! ([`take_discarded`]): it forgets their device state, so a later use loads them again, their animations starting
//! anew (the slide offsets at 0, `nam` §6). Script material calls take no hold.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::reuse::{MatName, mat_name};
use crate::game::Running;
use vtm_game::world::Origin;
use vtm_game::world::modifiers::find;

/// The released materials (and model files) kept loaded: the 32 most recently released.
pub const KEPT: usize = 32;

/// The engine's own effect materials (light splat, drop shadow, walk target, twinkle, `dflt`) and the world camera's
/// `fade` and `whiteFlash`, held for the whole session.
const ENGINE_MATERIALS: [&[u8]; 7] = [
    super::SPLAT_MATERIAL,
    super::DROP_SHADOW_MATERIAL,
    super::queued::WALK_MARKER_MATERIAL,
    super::queued::TWINKLE_MATERIAL,
    b"dflt",
    b"fade",
    b"whiteflash",
];

/// Named entries with hold counts and the list of the most recently released ones: [`KEPT`] places
/// used in turn, each empty or holding an unused released entry.
#[derive(Debug, Default)]
struct Counted {
    holds: HashMap<Vec<u8>, u32>,
    places: Vec<Option<Vec<u8>>>,
    /// The place the next release goes to.
    next: usize,
}

impl Counted {
    /// One more hold; true when the entry was not loaded (neither held nor kept among the released ones).
    fn hold(&mut self, k: &[u8]) -> bool {
        let n = self.holds.entry(k.to_vec()).or_insert(0);
        *n += 1;
        if *n > 1 {
            return false;
        }
        // A take-back empties the entry's place and moves nothing.
        match self.places.iter_mut().find(|p| p.as_deref() == Some(k)) {
            Some(p) => {
                *p = None;
                false
            }
            None => true,
        }
    }

    /// One hold less; the last one puts the entry into the next place of the released list and moves on. Returns the
    /// entry this release discards: the unused one that place still held (none when it was empty).
    fn release(&mut self, k: &[u8]) -> Option<Vec<u8>> {
        let n = self.holds.get_mut(k)?;
        *n -= 1;
        if *n > 0 {
            return None;
        }
        self.holds.remove(k);
        if self.places.len() < KEPT {
            self.places.resize(KEPT, None);
        }
        let old = self.places[self.next].replace(k.to_vec());
        self.next = (self.next + 1) % KEPT;
        old
    }

    /// Whether the entry is kept among the released ones.
    fn kept(&self, k: &[u8]) -> bool {
        self.places.iter().any(|p| p.as_deref() == Some(k))
    }
}

/// The materials and model files of the session with their holders.
#[derive(Debug, Default)]
pub struct Ledger {
    materials: Counted,
    files: Counted,
    /// The material list of each loaded model file (held while the file is loaded).
    file_materials: HashMap<Vec<u8>, Vec<Vec<u8>>>,
    /// Materials discarded since the renderer last took them.
    discarded: Vec<Vec<u8>>,
    engine_held: bool,
}

impl Ledger {
    /// The engine's own materials, held once for the session.
    fn engine(&mut self) {
        if !self.engine_held {
            self.engine_held = true;
            for m in ENGINE_MATERIALS {
                self.hold(m);
            }
        }
    }

    /// One hold of a material.
    pub fn hold(&mut self, m: &[u8]) {
        if !m.is_empty() {
            self.materials.hold(&m.to_ascii_lowercase());
        }
    }

    /// One hold of a material less.
    pub fn release(&mut self, m: &[u8]) {
        if m.is_empty() {
            return;
        }
        if let Some(d) = self.materials.release(&m.to_ascii_lowercase()) {
            self.discarded.push(d);
        }
    }

    /// A model made from file `name` (whose material list is `materials`): a file not loaded holds its materials.
    pub fn use_file(&mut self, name: &[u8], materials: &[Vec<u8>]) {
        let k = name.to_ascii_lowercase();
        if self.files.hold(&k) {
            for m in materials {
                self.hold(m);
            }
            self.file_materials.insert(k, materials.to_vec());
        }
    }

    /// A model made from file `name` goes; the file a release discards lets go of its materials in list order.
    pub fn drop_file(&mut self, name: &[u8]) {
        if let Some(gone) = self.files.release(&name.to_ascii_lowercase())
            && let Some(list) = self.file_materials.remove(&gone)
        {
            for m in &list {
                self.release(m);
            }
        }
    }

    /// Whether a material is loaded: held, or kept among the released ones.
    pub fn loaded(&self, m: &[u8]) -> bool {
        let k = m.to_ascii_lowercase();
        self.materials.holds.contains_key(&k) || self.materials.kept(&k)
    }

    fn acquire(&mut self, e: &Entry, lists: &FileLists) {
        match e {
            Entry::File(f) => {
                let list = lists.get(f).map_or(&[][..], |nod| nod.materials.as_slice());
                self.use_file(f, list);
            }
            Entry::Material(m) => self.hold(m),
        }
    }

    fn let_go(&mut self, e: &Entry) {
        match e {
            Entry::File(f) => self.drop_file(f),
            Entry::Material(m) => self.release(m),
        }
    }
}

thread_local! {
    static LEDGER: RefCell<Ledger> = RefCell::new(Ledger::default());
}

/// Runs `f` on this thread's ledger (the engine's own materials held first).
pub fn with_ledger<R>(f: impl FnOnce(&mut Ledger) -> R) -> R {
    LEDGER.with(|l| {
        let mut l = l.borrow_mut();
        l.engine();
        f(&mut l)
    })
}

/// The materials discarded since the last call (the renderer forgets their state).
pub fn take_discarded() -> Vec<Vec<u8>> {
    with_ledger(|l| std::mem::take(&mut l.discarded))
}

/// The loaded model file (whose material list counts) of each model file named by a world's holds.
pub type FileLists = HashMap<MatName, Rc<vtm_formats::nod::Nod>>;

/// One hold of a world: a model file use or a material hold (the names in lower case).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    File(MatName),
    Material(MatName),
}

/// The holds of a world as last taken, in the order a freeing of the world lets go of them.
#[derive(Debug, Default)]
pub struct Holding {
    /// The holds of its things, its sky model and its draining emitters, as the latest frame took them.
    entries: Vec<Entry>,
    /// The level's holds, taken at the world's first frame: its material table in table order, then its light maps.
    level: Vec<Entry>,
    /// A key for the world's unnamed holds (light maps, inline models), unique in the session; 0 until first taken.
    id: u64,
    /// The working lists of [`update`], kept between frames (performance phase 1c).
    scratch: HoldScratch,
}

/// The working lists of [`holding_of`] and [`update`].
#[derive(Debug, Default)]
pub struct HoldScratch {
    now: Vec<Entry>,
    lists: FileLists,
    per_thing: Vec<Vec<Entry>>,
    draining: Vec<Entry>,
    keys: Vec<usize>,
    name: Vec<u8>,
    left: HashMap<Entry, usize>,
}

/// The shared lower-case name of `name` (`buf` a working list).
fn lower(buf: &mut Vec<u8>, name: &[u8]) -> MatName {
    buf.clear();
    buf.extend(name.iter().map(u8::to_ascii_lowercase));
    mat_name(buf)
}

impl Drop for Holding {
    /// The world is freed: every hold goes, its things' first, then its level's.
    fn drop(&mut self) {
        let mut entries = std::mem::take(&mut self.entries);
        entries.append(&mut self.level);
        if entries.is_empty() {
            return;
        }
        // A thread being torn down has no ledger any more: nothing to release then.
        let _ = LEDGER.try_with(|l| {
            if let Ok(mut l) = l.try_borrow_mut() {
                for e in &entries {
                    l.let_go(e);
                }
            }
        });
    }
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// [`holding_of`] into `s.now` and `s.lists` (their old contents replaced).
fn holding_into(run: &Running, id: u64, s: &mut HoldScratch) {
    let HoldScratch {
        now: entries,
        lists,
        per_thing,
        draining,
        keys,
        name: buf,
        ..
    } = s;
    lists.clear();
    entries.clear();
    let world = &run.world;
    let n = world.things.len();
    per_thing.truncate(n);
    per_thing.resize_with(n, Vec::new);
    for v in per_thing.iter_mut() {
        v.clear();
    }
    let mut file = |out: &mut Vec<Entry>,
                    buf: &mut Vec<u8>,
                    name: &[u8],
                    nod: Option<std::rc::Rc<vtm_formats::nod::Nod>>| {
        if let Some(nod) = nod {
            let k = lower(buf, name);
            lists.entry(Rc::clone(&k)).or_insert(nod);
            out.push(Entry::File(k));
        }
    };
    for (ti, t) in world.things.iter().enumerate() {
        if run.gone.get(ti).copied().unwrap_or(true) {
            continue;
        }
        let out = &mut per_thing[ti];
        // Its model: of a file, or its scene record's inline model (a file of its own).
        match &t.model {
            Some(name) => file(out, buf, name, run.assets.loaded_model(name)),
            None => {
                if let Some(Some(nod)) = run.scene.meshes.get(&ti) {
                    use std::io::Write;
                    let mut key = std::mem::take(buf);
                    key.clear();
                    let _ = write!(key, "\0inline:{id}:{ti}");
                    file(out, buf, &key, Some(nod.clone()));
                    *buf = key;
                }
            }
        }
        // Its sub-models: the wielded weapon's, the worn shield's, the body variant, the head variant, a hands part.
        if let Some(w) = &t.wielded
            && let Some(skeleton) = find(&t.modifiers, vtm_game::world::modifiers::id::SKELETON)
                .map(vtm_game::world::modifiers::Mod::int)
            && let Some(Some(name)) =
                crate::scene3d::known_wield_model(&run.scene.wield_models, w, skeleton)
        {
            file(out, buf, name, run.assets.loaded_model(name));
        }
        if let Some(s) = run.scene.script_things.get(&ti) {
            if let Some(name) = &s.shield {
                file(out, buf, name, run.assets.loaded_model(name));
            }
            if let crate::live::thing::BodyDraw::Variant(name) = &s.body {
                file(out, buf, name, run.assets.loaded_model(name));
            }
            if let Some(name) = &s.head_variant {
                file(out, buf, name, run.assets.loaded_model(name));
            }
            // Its dynamic light's splat material.
            if let Some(l) = &s.light {
                out.push(Entry::Material(lower(buf, &l.material)));
            }
        }
        if let Some(name) = run.hands.get(&ti) {
            file(out, buf, name, run.assets.loaded_model(name));
        }
        // Its halo material.
        if let Some(m) = find(&t.modifiers, super::queued::HALO_IMAGE_ID) {
            out.push(Entry::Material(lower(buf, m.name())));
        }
    }
    // Each particle emitter's material, with its thing; the draining ones with the world's other holds.
    draining.clear();
    run.scene.particles.for_each_material(keys, |owner, m| {
        let e = Entry::Material(lower(buf, m));
        match owner.filter(|&t| t < n) {
            Some(t) => per_thing[t].push(e),
            None => draining.push(e),
        }
    });
    // The sky drawn.
    let (sky_name, _) = super::sky_of(world);
    let sky = (!sky_name.is_empty())
        .then(|| {
            run.assets
                .loaded_model(sky_name)
                .map(|nod| (lower(buf, sky_name), nod))
        })
        .flatten();
    let mut sky_entry = None;
    if let Some((k, nod)) = sky {
        lists.entry(Rc::clone(&k)).or_insert(nod);
        sky_entry = Some(Entry::File(k));
    }
    // Release order: the location scene's things (then its sky model when the settings are its), the level scene's
    // things (then its sky model otherwise), the other things, the draining emitters, the material table, the light
    // maps.
    let location_scene = world.scenes[1].is_some();
    let things_of = |o: Origin, entries: &mut Vec<Entry>| {
        for (ti, t) in world.things.iter().enumerate() {
            if t.origin == o {
                entries.extend(per_thing[ti].iter().cloned());
            }
        }
    };
    things_of(Origin::LocationScene, entries);
    if location_scene {
        entries.extend(sky_entry.take());
    }
    things_of(Origin::LevelScene, entries);
    entries.extend(sky_entry.take());
    for (ti, t) in world.things.iter().enumerate() {
        if !matches!(t.origin, Origin::LocationScene | Origin::LevelScene) {
            entries.extend(per_thing[ti].iter().cloned());
        }
    }
    entries.append(draining);
}

/// The holds of the world's level: one per name of its material table, in table order, then one per light map
/// (each a material of its own, unnamed), in file order.
fn level_holding(run: &Running, id: u64) -> Vec<Entry> {
    run.world
        .level
        .materials
        .iter()
        .map(|m| Entry::Material(mat_name(&m.to_ascii_lowercase())))
        .chain(
            (0..run.lightmaps.len())
                .map(|i| Entry::Material(mat_name(format!("\0lightmap:{id}:{i}").as_bytes()))),
        )
        .collect()
}

/// The halo materials of a world's things in thing order (template modifier 96; `world` rev 30 §14.2).
fn halo_entries(run: &Running) -> Vec<Entry> {
    run.world
        .things
        .iter()
        .enumerate()
        .filter(|&(ti, _)| !run.gone.get(ti).copied().unwrap_or(true))
        .filter_map(|(_, t)| find(&t.modifiers, super::queued::HALO_IMAGE_ID))
        .map(|m| Entry::Material(mat_name(&m.name().to_ascii_lowercase())))
        .filter(|e| !matches!(e, Entry::Material(n) if n.is_empty()))
        .collect()
}

/// `world` rev 30 §14.2 "Users and release": a thing's halo material is
/// found and held when the template modifier 96 is applied at the thing's build, whether or not the thing has render
/// flag 1, so a world that is built holds its things' halo materials from its build, also a resident location that is
/// never entered; the freeing of the world lets go of them with its things' holds. The world's first frame
/// ([`update`]) finds them already held.
pub fn hold_halos(run: &mut Running) {
    let halos = halo_entries(run);
    if halos.is_empty() {
        return;
    }
    with_ledger(|l| {
        for e in &halos {
            l.acquire(e, &HashMap::new());
        }
    });
    run.scene.holding.entries.extend(halos);
}

/// The world frame's update of the running world's holds: holders new since the previous frame take their
/// holds (in release order), holders gone let go (in the previous frame's release order).
pub fn update(run: &mut Running) {
    let mut holding = std::mem::take(&mut run.scene.holding);
    if holding.id == 0 {
        // The world's first frame: its level's holds (taken when the level was loaded).
        holding.id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        holding.level = level_holding(run, holding.id);
        with_ledger(|l| {
            for e in &holding.level {
                l.acquire(e, &HashMap::new());
            }
        });
    }
    let mut s = std::mem::take(&mut holding.scratch);
    holding_into(run, holding.id, &mut s);
    let old = std::mem::take(&mut holding.entries);
    let left = &mut s.left;
    left.clear();
    with_ledger(|l| {
        for e in &old {
            if let Some(c) = left.get_mut(e) {
                *c += 1;
            } else {
                left.insert(e.clone(), 1);
            }
        }
        for e in &s.now {
            match left.get_mut(e) {
                Some(c) if *c > 0 => *c -= 1,
                _ => l.acquire(e, &s.lists),
            }
        }
        for e in &old {
            if let Some(c) = left.get_mut(e)
                && *c > 0
            {
                *c -= 1;
                l.let_go(e);
            }
        }
    });
    // The new holds are kept; the old list is the next frame's working list.
    holding.entries = std::mem::replace(&mut s.now, old);
    left.clear();
    holding.scratch = s;
    run.scene.holding = holding;
}
