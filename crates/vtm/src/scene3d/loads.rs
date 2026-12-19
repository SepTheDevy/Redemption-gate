//! The files a location start loads for drawing: the models of the built things and of
//! their default weapons, the wielded weapon models, the player's head model, head motion set and head bitmap, the
//! inventory icons, and the material names the renderer resolves when it first draws the location (the level's
//! material table, the materials of the loaded models and of the scene things' inline meshes, the particle materials
//! of emitter things and the shell material).
//!
//! The models and motion sets go into the location's asset cache (they are drawn from it); the bitmaps are opened
//! once (their records are the load); the materials are resolved by [`super::World3d`] at the first frame it draws
//! of the location (in the 30 frames after the start that `load` §3.2 counts as the start's loads).

use vtm_formats::archive::Resource;
use vtm_formats::archive::ext::strip;
use vtm_game::world::Install;
use vtm_game::world::modifiers::{Mod, collect_template, find, id};

use crate::game::Running;

/// The shell material, loaded at every location start.
pub const SHELL_MATERIAL: &[u8] = b"shellSprite_white";

/// Opens a resource for reading (the load is the record); whether it was found.
fn open(install: &Install, r: &Resource<'_>) -> bool {
    install.res.open_resource(&install.fs, r).is_some()
}

/// A bitmap name with `.tga` appended when its file-name part has no extension.
fn with_tga(name: &[u8]) -> Vec<u8> {
    let file = name
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or(name);
    let mut n = name.to_vec();
    if !file.contains(&b'.') {
        n.extend_from_slice(b".tga");
    }
    n
}

/// The inventory icon of modifier id 19 as a UI bitmap, and the same name with `_r` appended when that file exists.
fn load_icon(install: &Install, mods: &[Mod]) {
    if let Some(icon) = find(mods, id::ICON) {
        load_icon_named(install, icon.name());
    }
}

/// An inventory icon by its id-19 name: the bitmap and its `_r` variant when that file exists (`load` §3.2; also
/// for the offers of a shop, which are built items, `items` §9.2).
pub fn load_icon_named(install: &Install, icon: &[u8]) {
    if icon.is_empty() {
        return;
    }
    open(install, &Resource::UiBitmap(&with_tga(icon)));
    let mut r = strip(icon);
    r.extend_from_slice(b"_r");
    open(install, &Resource::UiBitmap(&with_tga(&r)));
}

/// Keeps a material name once (compared without regard to case).
fn push_name(out: &mut Vec<Vec<u8>>, name: &[u8]) {
    if !name.is_empty() && !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        out.push(name.to_vec());
    }
}

/// The loads of one built thing: its icon, the default weapon it wields (model, icon, wielded model), the
/// materials of its inline mesh and its particle material; its model names go to `models`, the material names to
/// `materials`.
fn thing_loads(
    install: &Install,
    run: &Running,
    ti: usize,
    models: &mut Vec<Vec<u8>>,
    materials: &mut Vec<Vec<u8>>,
) {
    let t = &run.world.things[ti];
    if let Some(m) = &t.model {
        models.push(m.clone());
    }
    load_icon(install, &t.modifiers);
    // The default weapon an actor wields: its model (id 4), its icon and the wielded model, the weapon's
    // id-51 name + `_` + the actor's skeleton number (id 118).
    if let Some(w) = t.wielded.clone()
        && let Ok(wmods) = collect_template(w.as_bytes(), &install.tables.templates)
    {
        if let Some(m) = find(&wmods, id::MODEL).map(|m| m.name().to_vec())
            && !m.is_empty()
        {
            models.push(m);
        }
        load_icon(install, &wmods);
        let skeleton = find(&t.modifiers, id::SKELETON).map(Mod::int);
        if let (Some(base), Some(k)) = (find(&wmods, id::WIELD_MODEL), skeleton)
            && !base.name().is_empty()
        {
            let mut name = strip(base.name());
            name.extend_from_slice(format!("_{k}").as_bytes());
            models.push(name);
        }
    }
    // The materials of the scene thing's inline mesh.
    if let Some(mesh) = crate::game::scene_record(&run.world, t).and_then(|r| r.mesh.as_ref()) {
        for tex in &mesh.textures {
            push_name(materials, tex);
        }
    }
    // The thing's halo material (template modifier 96): a material the thing holds from its building on,
    // so it is loaded with the world, also for a
    // location made resident and never entered (O: the C1 goldens' `halo1_white.nam` at the change to London or New
    // York, t 95).
    if let Some(h) = find(&t.modifiers, super::queued::HALO_IMAGE_ID).map(|m| m.name().to_vec())
        && !h.is_empty()
    {
        push_name(materials, &h);
    }
    // The particle material of an emitter thing.
    if let Some(p) =
        find(&t.modifiers, id::PARTICLES).and_then(|m| install.tables.particles.get(m.name()))
    {
        let def = render::world3d::particles::Definition::of(p);
        push_name(materials, &def.material);
    }
    // `combat` §13 rev 22: the decal material of a projectile or explosion template (id 244) and its
    // picture are loaded when the thing is built, whether or not it ever makes a decal (O `ranged` t 373:
    // `exp_holywater` loads `ExplosionMark1` and makes none).
    if let Some(d) = find(&t.modifiers, id::DECAL).map(|m| m.name().to_vec())
        && !d.is_empty()
    {
        open_materials(install, std::slice::from_ref(&d));
        push_name(materials, &d);
    }
}

/// Loads `models` into the location's asset cache and adds their material names.
fn load_models(
    install: &Install,
    run: &mut Running,
    models: Vec<Vec<u8>>,
    materials: &mut Vec<Vec<u8>>,
) {
    for m in models {
        if let Some(nod) = run.assets.model(install, &m) {
            for mat in &nod.materials {
                push_name(materials, mat);
            }
        }
    }
}

/// Loads the start files of §3.2 that the location build does not load itself and returns the material names the
/// renderer resolves at the location's first frame, in load order.
pub fn start_loads(install: &Install, run: &mut Running) -> Vec<Vec<u8>> {
    let mut materials: Vec<Vec<u8>> = Vec::new();
    // The level's material table.
    for m in &run.world.level.materials {
        push_name(&mut materials, m);
    }
    let mut models: Vec<Vec<u8>> = Vec::new();
    for ti in 0..run.world.things.len() {
        thing_loads(install, run, ti, &mut models, &mut materials);
    }
    // The player's head model and head motion set (ids 57, 58) and its head bitmap: the id-57 name without its
    // extension, requested as a bitmap. This includes every player-category thing of the start, the scene players outside the party too, whose head
    // starts with its `head_idle` (its clip is loaded with it).
    let party = run.world.party.clone();
    for &p in &party {
        head_loads(install, run, p, &mut models);
    }
    if let Some(player) = install.codex.type_value("PLAYER") {
        for ti in 0..run.world.things.len() {
            if party.contains(&ti) || run.world.things[ti].thing_type != player {
                continue;
            }
            head_loads(install, run, ti, &mut models);
            head_idle_loads(install, run, ti);
        }
    }
    // The sky model and its animation of the scene drawn, then (rev 15) the other scene file's: each
    // scene file read loads its own sky model and animation, only one of them is drawn.
    if let Some(sky) = super::ensure_sky(install, run) {
        for mat in &sky.materials {
            push_name(&mut materials, mat);
        }
    }
    for (model, anim) in scene_skies(&run.world) {
        if let Some(sky) = run.assets.model(install, &model) {
            for mat in &sky.materials {
                push_name(&mut materials, mat);
            }
        }
        if !anim.is_empty() {
            open(install, &Resource::KeyframeAnim(&anim));
        }
    }
    load_models(install, run, models, &mut materials);
    push_name(&mut materials, SHELL_MATERIAL);
    // Rev 15: every material of the list is loaded when the world is built, also for a location made resident and
    // never entered or drawn (O `m5/newgame` t 33: the haven's level materials and model bitmaps). The renderer
    // resolves the list again for its textures at the first frame it draws of the location.
    open_materials(install, &materials);
    materials
}

/// The sky fields (model, animation) of both scene files of a world, the level scene first,
/// each once and only with a model name.
fn scene_skies(world: &vtm_game::world::World) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for sc in world.scenes.iter().flatten() {
        let (m, a) = (&sc.trailer.sky_model, &sc.trailer.sky_anim);
        if !m.is_empty()
            && !out
                .iter()
                .any(|(x, y)| x.eq_ignore_ascii_case(m) && y.eq_ignore_ascii_case(a))
        {
            out.push((m.clone(), a.clone()));
        }
    }
    out
}

/// Loads the files of the named materials (`load` §3.2: a material's script and the bitmaps it names, or the
/// bitmap of a name without a material script), without making textures.
fn open_materials(install: &Install, names: &[Vec<u8>]) {
    let (fs, res) = (&install.fs, &install.res);
    let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
        let mut o = res.open_resource(fs, &Resource::Material(script))?;
        Some(vtm_formats::text::read_lines(&mut o.stream))
    };
    let mut images =
        vtm_formats::nam::LookupImages::new(fs, res, vtm_formats::tga::TextureMode::Bits16);
    let mut cache = vtm_formats::nam::MaterialCache::default();
    for n in names {
        cache.get_or_resolve(n, &mut scripts, &mut images);
    }
}

/// `PreloadModel`: the model's materials with the bitmaps their scripts name are loaded in
/// the call's tick, as the materials of a model a start loads (§3.2; O `m5/natives_codex_probe` t 108: `vozhd` and
/// `vozhdcombo_a` / `_b` with their `.tga` bitmaps).
pub fn preload_model_materials(install: &Install, materials: &[Vec<u8>]) {
    let mut names = Vec::new();
    for m in materials {
        push_name(&mut names, m);
    }
    open_materials(install, &names);
}

/// A player's head model and head motion set (ids 57, 58) and its head bitmap: the id-57 name without its extension,
/// requested as a bitmap; the head model's name goes to `models`.
fn head_loads(install: &Install, run: &mut Running, ti: usize, models: &mut Vec<Vec<u8>>) {
    let mods = run.world.things[ti].modifiers.clone();
    if let Some(head) = find(&mods, id::HEAD_MODEL).map(|m| m.name().to_vec())
        && !head.is_empty()
    {
        models.push(head.clone());
        open(install, &Resource::Texture(&strip(&head)));
    }
    if let Some(set) = find(&mods, id::HEAD_MOTION_SET).map(|m| m.name().to_vec())
        && !set.is_empty()
    {
        run.assets.motion_set(install, &set);
    }
}

/// The clip of a scene player's `head_idle` (its head motion set's first entry for it; `nad` §1), loaded when its
/// head starts (H4).
fn head_idle_loads(install: &Install, run: &mut Running, ti: usize) {
    let Some(set) = find(&run.world.things[ti].modifiers, id::HEAD_MOTION_SET)
        .map(|m| m.name().to_vec())
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let Some((idle, true)) = vtm_formats::nms::motion_id(b"head_idle") else {
        return;
    };
    let Some(set) = run.assets.motion_set(install, &set) else {
        return;
    };
    if let Some(e) = set.run(idle, false).first() {
        open(install, &Resource::KeyframeAnim(&e.clip_name()));
    }
}

/// The same loads for a thing created while the location runs (its model, icon, default weapon and wielded model,
/// particle material, and for a player template its head model, head motion set and head bitmap; O: `party`,
/// `m6/party_advance2`, `wilhemh.tga` with the other files of a spawned `player:wilhem` at its creation); the
/// materials are added to the location's list, which the renderer resolves at its next frame.
pub fn created_thing_loads(install: &Install, run: &mut Running, ti: usize) {
    let mut models = Vec::new();
    let mut materials = Vec::new();
    thing_loads(install, run, ti, &mut models, &mut materials);
    head_loads(install, run, ti, &mut models);
    load_models(install, run, models, &mut materials);
    add_materials(run, &materials);
}

/// The files a character of the multiplayer screens loads (`mp screens` rev 4 §4.4: the character is made as a
/// thing made during play from its template, `load` §4.4): its template's application (the motion set,
/// the character file and the default weapon it wields, a thing of its own), its brain's AI class, the loads of a thing created
/// while a location runs ([`created_thing_loads`]: its model, icon, default weapon's model, icon and wielded model,
/// its head model, head motion set and head bitmap) with the materials of those models, the clip of its head's
/// `head_idle` (its head starts) and, through `foley`, the foley sets of the thing and of the weapon it wields with
/// every sound they name. Nothing is kept: the loads are the records.
pub fn menu_character_loads(install: &Install, template: &[u8], foley: &mut dyn FnMut(&[u8])) {
    use vtm_game::world::{Key, Origin};
    let Some((t, _)) =
        install.template_thing(template, Key::Player(String::new()), Origin::Spawned, &[])
    else {
        return;
    };
    // The brain of the thing brought alive reads its AI class.
    if let Some(ai) = &t.ai {
        let assets = vtm_formats::ent::InstallAssets::new(&install.fs, &install.res);
        let mut ld =
            vtm_formats::ent::Loader::new(&install.fs, &install.res, &assets, &install.tables);
        let _ = ld.ai(ai);
    }
    let mut models = Vec::new();
    let mut materials = Vec::new();
    if let Some(m) = &t.model {
        models.push(m.clone());
    }
    load_icon(install, &t.modifiers);
    let mut weapon_foley = None;
    if let Some(w) = t.wielded.clone()
        && let Ok(wmods) = collect_template(w.as_bytes(), &install.tables.templates)
    {
        if let Some(m) = find(&wmods, id::MODEL).map(|m| m.name().to_vec())
            && !m.is_empty()
        {
            models.push(m);
        }
        load_icon(install, &wmods);
        let skeleton = find(&t.modifiers, id::SKELETON).map(Mod::int);
        if let (Some(base), Some(k)) = (find(&wmods, id::WIELD_MODEL), skeleton)
            && !base.name().is_empty()
        {
            let mut name = strip(base.name());
            name.extend_from_slice(format!("_{k}").as_bytes());
            models.push(name);
        }
        weapon_foley = find(&wmods, id::FOLEY).map(|m| m.name().to_vec());
    }
    let mut assets = crate::game::Assets::default();
    if let Some(head) = find(&t.modifiers, id::HEAD_MODEL).map(|m| m.name().to_vec())
        && !head.is_empty()
    {
        models.push(head.clone());
        open(install, &Resource::Texture(&strip(&head)));
    }
    if let Some(set) = find(&t.modifiers, id::HEAD_MOTION_SET).map(|m| m.name().to_vec())
        && !set.is_empty()
        && let Some(set) = assets.motion_set(install, &set)
        && let Some((idle, true)) = vtm_formats::nms::motion_id(b"head_idle")
        && let Some(e) = set.run(idle, false).first()
    {
        open(install, &Resource::KeyframeAnim(&e.clip_name()));
    }
    for m in models {
        if let Some(nod) = assets.model(install, &m) {
            for mat in &nod.materials {
                push_name(&mut materials, mat);
            }
        }
    }
    open_materials(install, &materials);
    if let Some(n) = find(&t.modifiers, id::FOLEY).map(|m| m.name().to_vec())
        && !n.is_empty()
    {
        foley(&n);
    }
    if let Some(n) = weapon_foley.filter(|n| !n.is_empty()) {
        foley(&n);
    }
}

/// Adds material names to the location's list for the renderer (a shell material at `SetShell`, `natives thing`
/// §9.1: the material is looked up at the call).
pub fn add_materials(run: &mut Running, names: &[Vec<u8>]) {
    let list = std::rc::Rc::make_mut(&mut run.scene.preload);
    for n in names {
        push_name(list, n);
    }
}
