//! The world rollover of the running game view: the effect icon under the cursor,
//! the thing under the cursor (one ray from the camera eye through the cursor, 2,000 units, things nearest first),
//! the qualifying rules, the interactions with their highlight colours and the rollover lines. The UI side (panes,
//! fades, the 1.5 s mode) is [`vtm_game::ui::rollover`].

use vtm_game::ai::perception::{detection, effective_hiding, is_friend};
use vtm_game::camera::CameraMode;
use vtm_game::services::actor::ActorAi;
use vtm_game::services::thing::ThingRegistry;
use vtm_game::sim::collide::{Body, query::ray_body};
use vtm_game::ui::world_input::{CursorTarget, GROUND_PICK_LENGTH, Ground, Interaction};
use vtm_game::ui::{WorldHover, WorldTarget};
use vtm_script::bridge::Guid;

use crate::live::Handle;
use render::world3d::projection::{Lens, View, ui_scale};

/// The length of the cursor ray.
const RAY_LENGTH: f64 = 2000.0;

/// Thing flags of §13.1 (`THING_FLAG_*`).
const NOHIGHLIGHT: u32 = 0x40;
const SECRET: u32 = 0x10000;
const TOPSECRET: u32 = 0x20000;
const BLOCKSELECT: u32 = 0x80000;
const REMOVE: u32 = 0x100_0000;

const WHITE: [u8; 3] = [255, 255, 255];

/// One thing met by the ray, with what the rules need of it.
struct Met {
    guid: Guid,
    ti: usize,
    distance: f64,
    category: String,
    flags: u32,
    actor_flags: u32,
    health: f32,
    max_health: f32,
}

/// The actor flag bits of §13.1.
#[derive(Default)]
struct ActorBits {
    dead: u32,
    talkto: u32,
    pickup: u32,
    neutral: u32,
    staked: u32,
    starthidden: u32,
}

/// The ray of a frame: the eye, the unit direction through the cursor, the things met (nearest first), the viewer.
struct Cast {
    eye: [f64; 3],
    dir: [f64; 3],
    /// The sector both casts start in ([`cast_start`]).
    start: Option<u32>,
    met: Vec<Met>,
    viewer: Guid,
    bits: ActorBits,
}

/// The line from the world camera's eye through the cursor's point on the image plane of the world
/// view `view` (its rectangle and φ, `world` §2, §3.1, §3.2): the eye and the unit direction.
fn cursor_ray(
    r: &crate::game::Running,
    cursor: (f32, f32),
    size: (u32, u32),
    view: View,
) -> Option<([f64; 3], [f64; 3])> {
    let eye = r.camera.eye().map(f64::from);
    let b = r.camera.basis();
    let (sx, sy) = ui_scale(size.0, size.1);
    let (px, py) = (
        f64::from(cursor.0) * f64::from(sx),
        f64::from(cursor.1) * f64::from(sy),
    );
    let rect = crate::scene3d::world_rect(size.0, size.1, view);
    let lens = Lens {
        fov_deg: crate::scene3d::view_fov(view, r.camera.fov()),
        near: 1.0,
        far: 2.0,
    };
    let f = f64::from(lens.focal(&rect));
    let (cx, cy) = rect.centre();
    let (a, c) = ((px - cx) / f, (cy - py) / f);
    let d: [f64; 3] = std::array::from_fn(|k| {
        f64::from(b.forward[k]) + a * f64::from(b.right[k]) + c * f64::from(b.up[k])
    });
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if n.is_nan() || n <= 0.0 {
        return None;
    }
    Some((eye, d.map(|v| v / n)))
}

/// The ground pick of a click: the line test of §5.3 (sector walk and hull clipping of
/// §5.1, the collision-tree candidate selection) along the cursor line of `hud` §13.1 point 2 (from the world
/// camera's eye, started in the sector the target search starts in), in effect unlimited ([`GROUND_PICK_LENGTH`]);
/// level surfaces of every group except groups with flag 0x4, things never met. The nearest surface S and the point P
/// on it, whatever S is; walkable when S's group has flag 0x1000. `None` when nothing is picked or the camera is not in
/// follow mode.
pub fn ground_under_cursor(
    h: &Handle,
    cursor: (f32, f32),
    size: (u32, u32),
    view: View,
) -> Option<Ground> {
    ground_face_under_cursor(h, cursor, size, view).map(|(g, _, _)| g)
}

/// [`ground_under_cursor`] with the picked surface's sector and its number within that sector (the face of
/// `nil` that a network game's move request names, `messages thing` §6.1).
pub fn ground_face_under_cursor(
    h: &Handle,
    cursor: (f32, f32),
    size: (u32, u32),
    view: View,
) -> Option<(Ground, u32, u32)> {
    use vtm_game::sim::collide::query::HitKind;
    h.run(|r, _| {
        if r.camera.mode() != CameraMode::Follow {
            return None;
        }
        let (eye, dir) = cursor_ray(r, cursor, size, view)?;
        let sight = crate::scene3d::tactical_sight(r);
        // A high lens can be outside every hull. Pick only against the
        // sectors actually drawn, even for an adjoining landing.
        let hit = if sight.actor[3] > 0. && !r.scene.visible_sectors.is_empty() {
            r.geo.line_test_in(
                r.scene.visible_sectors.iter().map(|&s| s as u32),
                eye,
                dir,
                GROUND_PICK_LENGTH,
                |t, n| {
                    !sight.cut(
                        std::array::from_fn(|k| (t * dir[k]) as f32),
                        n.map(|v| v as f32),
                    )
                },
            )
        } else {
            r.geo
                .line_test_from(cast_start(r, eye)?, eye, dir, GROUND_PICK_LENGTH)
        }?;
        let HitKind::Surface {
            sector, surface, ..
        } = hit.kind
        else {
            return None;
        };
        let f = r
            .geo
            .sectors
            .get(sector as usize)?
            .surfaces
            .get(surface as usize)?;
        Some((
            Ground {
                point: std::array::from_fn(|k| eye[k] + hit.distance * dir[k]),
                normal: f.poly.normal,
                walkable: f.poly.walkable,
            },
            sector,
            surface,
        ))
    })
    .flatten()
}

/// The sector the casts of §13.1 point 2 start in (rev 22, Q2101, V83), and the ground pick:
/// the world camera's sector as it stands at the UI update, taken as it is (no start-sector search; the eye need not
/// lie in its hull). A `Release` or `Codex.EndCutscene` from path or shot mode has set it to the followed thing's
/// sector inside the call. A camera without a sector (none before its first
/// location) falls back to the sector containing the eye.
fn cast_start(r: &crate::game::Running, eye: [f64; 3]) -> Option<u32> {
    match r.camera.sector() {
        Some(s) if s < r.geo.sectors.len() => Some(s as u32),
        _ => {
            let hint = r
                .controlled()
                .and_then(|p| r.world.things[p].sector)
                .map(|s| s as u32);
            r.geo.start_sector(hint, eye)
        }
    }
}

/// The ray through the cursor and the things it meets, `None` when the search does not apply (no
/// running world, camera not in follow mode).
fn cast(h: &Handle, cursor: (f32, f32), size: (u32, u32), view: View) -> Option<Cast> {
    h.run(|r, install| {
        if r.camera.mode() != CameraMode::Follow {
            return None;
        }
        let (eye, dir) = cursor_ray(r, cursor, size, view)?;
        let start = cast_start(r, eye);
        cast_line(r, install, eye, dir, start)
    })
    .flatten()
}

/// The things met by the line from `eye` along the unit direction `dir`, the walk started in `start`.
fn cast_line(
    r: &crate::game::Running,
    install: &vtm_game::world::Install,
    eye: [f64; 3],
    dir: [f64; 3],
    start: Option<u32>,
) -> Option<Cast> {
    {
        let viewer = r.guid(r.controlled()?);
        let codex = &install.codex;
        let bits = ActorBits {
            dead: codex.actor_flag("DEAD"),
            talkto: codex.actor_flag("TALKTO"),
            pickup: codex.actor_flag("PICKUP"),
            neutral: codex.actor_flag("NEUTRAL"),
            staked: codex.actor_flag("STAKED"),
            starthidden: codex.actor_flag("STARTHIDDEN"),
        };
        // Rev 4 point 2, what the line meets: the sectors walked from the world camera's sector by the portal rule
        // of `movement` §5.1, and in each every thing of any type except collision shape 0 and
        // `THING_FLAG_DISABLECOLLIDE`, each against its collision shape as a ray without thickness; regions
        // are not tested. Nearest first; on equal distances the thing found first (sectors in walk order, things in
        // the sector's order).
        use vtm_game::sim::walk::stub::{ShapeKind, ThingType};
        let sectors = start
            .map(|s| r.geo.walk(s, eye, dir, RAY_LENGTH))
            .unwrap_or_default();
        let mut met = Vec::new();
        for s in sectors {
            for (ti, m) in r.sim.things.iter().enumerate() {
                if r.gone[ti]
                    || m.sector != Some(s)
                    || m.shape == ShapeKind::None
                    || m.disable_collide
                    || m.ttype == ThingType::Region
                    // A thing out of the world (an item held in an inventory) is in no sector.
                    || r.world.things[ti].sector.is_none()
                {
                    continue;
                }
                let t = &r.world.things[ti];
                if let Some(dist) = ray_body(&Body::of(m, m.pos), eye, dir, RAY_LENGTH) {
                    met.push(Met {
                        guid: r.guid(ti),
                        ti,
                        distance: dist,
                        category: codex.category(t.thing_type).unwrap_or_default(),
                        flags: t.flags,
                        actor_flags: t.actor_flags,
                        health: t.health,
                        max_health: t.max_health,
                    });
                }
            }
        }
        // A stable sort keeps the walk order among equal distances.
        met.sort_by(|x, y| x.distance.total_cmp(&y.distance));
        Some(Cast {
            eye,
            dir,
            start,
            met,
            viewer,
            bits,
        })
    }
}

/// The interaction a thing offers the viewer (§13.1 point 3 table; its highlight colour is
/// [`Interaction::colour`]); `None` for the last row (no interaction: the thing qualifies only by a discipline).
fn interaction(h: &Handle, c: &Cast, m: &Met) -> Option<Interaction> {
    let af = |b: u32| b != 0 && m.actor_flags & b != 0;
    match m.category.as_str() {
        "actor" | "player" => {
            let dead = af(c.bits.dead);
            if !dead && (af(c.bits.talkto) || (m.category == "actor" && af(c.bits.pickup))) {
                return Some(Interaction::UseTalk);
            }
            if dead {
                return None;
            }
            let friend = is_friend(h, c.viewer, m.guid);
            if !friend && !af(c.bits.neutral) {
                return Some(Interaction::Attack);
            }
            (friend && af(c.bits.staked)).then_some(Interaction::Unstake)
        }
        "item" | "weapon" | "armor" | "armour" => Some(Interaction::PickUp),
        "prop" => Some(Interaction::UseProp),
        "container" => {
            let rpg = h.rpg()?;
            if rpg.items.is_broken(m.guid) {
                None
            } else if rpg.items.container_attackable(m.guid) {
                Some(Interaction::AttackContainer)
            } else {
                Some(Interaction::UseContainer)
            }
        }
        _ => None,
    }
}

/// Item type 11: a scroll.
const KIND_SCROLL: i32 = 11;

/// The discipline of a discipline scroll held by the viewer: the item in the viewer's hand (for
/// the controlled character the item carried on the cursor) is a scroll (item type 11) with a discipline (template id
/// 28). A scroll elsewhere in the inventory or on the belt does not count.
fn held_scroll_discipline(h: &Handle, viewer: Guid) -> Option<usize> {
    let rpg = h.rpg()?;
    let held = rpg.items.hand(viewer)?;
    let it = rpg.items.item(held)?;
    if it.template.item_type != Some(KIND_SCROLL) {
        return None;
    }
    let (name, _) = it.template.scroll.as_ref()?;
    rpg.disc.catalogue.find(&String::from_utf8_lossy(name))
}

/// Whether the viewer holds a discipline scroll whose discipline may target the thing, or the viewer's current
/// discipline may target it.
fn discipline_may_target(h: &Handle, c: &Cast, m: &Met) -> bool {
    let Some(rpg) = h.rpg() else { return false };
    held_scroll_discipline(h, c.viewer).is_some_and(|d| discipline_accepts(h, c, m, d))
        || rpg
            .disc
            .current_discipline(c.viewer)
            .is_some_and(|d| discipline_accepts(h, c, m, d))
}

/// Whether the target rules of discipline `d` accept the thing with the viewer as caster.
fn discipline_accepts(h: &Handle, c: &Cast, m: &Met, d: usize) -> bool {
    use vtm_game::rpg::disciplines::data::Aiming;
    use vtm_game::rpg::disciplines::rules::{TargetFacts, target_accepted};
    let Some(rpg) = h.rpg() else { return false };
    let def = rpg.disc.catalogue.get(d);
    if def.aiming() != Aiming::Thing {
        return false;
    }
    let af = |b: u32| b != 0 && m.actor_flags & b != 0;
    let actor = matches!(m.category.as_str(), "actor" | "player");
    let facts = TargetFacts {
        inventory_thing: matches!(m.category.as_str(), "item" | "weapon" | "armor" | "armour"),
        actor,
        talk_or_pickup: af(c.bits.talkto) || af(c.bits.pickup),
        dead: af(c.bits.dead),
        friend: actor && is_friend(h, c.viewer, m.guid),
        engaged: m.category == "player"
            || (actor && ActorAi::ai(h, m.guid).is_some_and(|a| a.target != 0)),
        neutral: af(c.bits.neutral),
    };
    target_accepted(def.flags, &facts)
}

/// Whether the thing qualifies; its interaction when it does.
fn qualifies(h: &Handle, c: &Cast, m: &Met) -> Option<Interaction> {
    if m.guid == c.viewer || m.flags & (NOHIGHLIGHT | REMOVE) != 0 {
        return None;
    }
    let actor = matches!(m.category.as_str(), "actor" | "player");
    let detect = detection(h, c.viewer);
    if m.flags & SECRET != 0 && detect < 1.0 {
        return None;
    }
    if m.flags & TOPSECRET != 0 && detect < 4.0 {
        return None;
    }
    if actor && c.bits.starthidden != 0 && m.actor_flags & c.bits.starthidden != 0 {
        return None;
    }
    if actor && detect < effective_hiding(h, m.guid) {
        return None;
    }
    match interaction(h, c, m) {
        Some(i) => Some(i),
        None => discipline_may_target(h, c, m).then_some(Interaction::None),
    }
}

/// The rollover lines of a target: an actor's or player's name shaded by its health, a container's
/// or prop's name in white, an item's, weapon's or armour's lines of §13.5 (rev 4); any other thing writes no line.
fn lines(h: &Handle, viewer: Guid, m: &Met) -> Vec<(Vec<u8>, [u8; 3])> {
    let colour = match m.category.as_str() {
        "actor" | "player" => {
            let v =
                (255.0 * f64::from(m.health) / (f64::from(m.max_health) + 1.0)).round_ties_even();
            let v = v.clamp(0.0, 255.0) as u8;
            [255, v, v]
        }
        "container" | "prop" => WHITE,
        "item" | "weapon" | "armor" | "armour" => {
            return item_lines(h, viewer, m.guid).unwrap_or_default();
        }
        _ => return Vec::new(),
    };
    vec![(thing_name(h, m.guid), colour)]
}

/// A thing's name as its rollover writes it: the text of its description key, else its template's name.
pub fn thing_name(h: &Handle, thing: Guid) -> Vec<u8> {
    match h.description_id(thing) {
        Some(id) => h.string_table(id.as_bytes()).unwrap_or(id.into_bytes()),
        None => h.template_name(thing).into_bytes(),
    }
}

/// The two lines of a portrait's rollover: the member's name, then the
/// text of `UI_STATUSIND_ROLLOVERHUMAN` (a human) or `UI_STATUSIND_ROLLOVERKINDRED` (a kindred) with `%h`, `%b`,
/// `%f` replaced by health, mana, faith or health, blood, frenzy, each truncated toward zero.
pub fn portrait_lines(h: &Handle, member: &vtm_game::ui::hud::Member) -> [Vec<u8>; 2] {
    let (key, b, f) = if member.human {
        ("UI_STATUSIND_ROLLOVERHUMAN", member.mana, member.faith)
    } else {
        ("UI_STATUSIND_ROLLOVERKINDRED", member.blood, member.frenzy)
    };
    let format = h
        .string_table(key.as_bytes())
        .unwrap_or_else(|| key.as_bytes().to_vec());
    [
        thing_name(h, member.key as Guid),
        substitute_values(&format, &[(b'h', member.health), (b'b', b), (b'f', f)]),
    ]
}

/// `format` with each `%c` of `values` replaced by its value truncated toward zero.
fn substitute_values(format: &[u8], values: &[(u8, f32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(format.len() + 8);
    let mut i = 0;
    while i < format.len() {
        if format[i] == b'%'
            && let Some(&(_, v)) = values.iter().find(|(c, _)| format.get(i + 1) == Some(c))
        {
            out.extend_from_slice((v.trunc() as i64).to_string().as_bytes());
            i += 2;
            continue;
        }
        out.push(format[i]);
        i += 1;
    }
    out
}

/// The item rollover lines of `hud` §13.5 (rev 4) of an item thing for the viewer: the same lines for an item in
/// the world, an inventory or belt icon and a trade-list line. `None` when the thing is no registered item.
pub fn item_lines(h: &Handle, viewer: Guid, item: Guid) -> Option<Vec<(Vec<u8>, [u8; 3])>> {
    use vtm_game::rpg::combat::CombatWorld;
    use vtm_game::rpg::items::ItemData;
    use vtm_game::rpg::items::rollover::{FirstMode, Form, Sources, lines};
    let rpg = h.rpg()?;
    let it = rpg.items.item(item)?;
    let can_use = rpg.items.can_use(viewer, item);
    let weapon = (it.template.thing_type == Some(vtm_game::rpg::items::data::thing_type::WEAPON))
        .then(|| CombatWorld::weapon_data(h, item))
        .flatten();
    let rounds = weapon
        .as_ref()
        .map_or(0, |_| rpg.combat.combat.rounds(h, item)[0]);
    let text = |k: &str| h.string_table(k.as_bytes());
    let effect = |n: &[u8]| rpg.items.data.effect(n).cloned();
    let src = Sources {
        text: &text,
        effect: &effect,
    };
    Some(lines(
        &it,
        can_use,
        weapon
            .as_ref()
            .map(|w| FirstMode::item(&w.modes[0], rounds)),
        &src,
        Form::Item,
    ))
}

/// The effect icon of the viewer under the cursor: the effect's display name, and
/// its id when its definition has flag 0x200 (dismissable, `hud` §13.6: a right press ends it).
fn effect_icon(
    h: &Handle,
    viewer: Guid,
    cursor: (f32, f32),
    bar_shown: bool,
) -> Option<(Vec<u8>, Option<i32>)> {
    use vtm_game::ui::hud::icon_place;
    let rpg = h.rpg()?;
    let effects = rpg.disc.effects(viewer);
    let rows: Vec<(u32, Vec<u8>, Option<i32>)> = h
        .run(|_, install| {
            effects
                .iter()
                .filter_map(|e| {
                    let def = rpg.disc.effect_table.get(e.def);
                    let rec = install
                        .tables
                        .effects
                        .effects
                        .iter()
                        .find(|r| r.name.eq_ignore_ascii_case(def.name.as_bytes()))?;
                    let dismiss = (def.flags & EFFECT_DISMISSABLE != 0).then_some(e.id);
                    (rec.icon.is_some() && rec.icon_found)
                        .then(|| (rec.row, rec.name.clone(), dismiss))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut count = [0usize; 2];
    for (row, name, dismiss) in rows {
        let r = usize::from(row != 0);
        let (x, y) = icon_place(r as u8, count[r], bar_shown);
        count[r] += 1;
        let (cx, cy) = cursor;
        if cx >= x as f32 && cx <= (x + 27) as f32 && cy >= y as f32 && cy <= (y + 32) as f32 {
            // `hud` §5.3 rev 4: the display name is the string-table text whose key is the effect's name,
            // folded; the folded name itself when no table defines the key.
            let folded = name.to_ascii_lowercase();
            return Some((h.string_table(&folded).unwrap_or(folded), dismiss));
        }
    }
    None
}

/// Effect definition flag 0x200: the effect can be dismissed by a right press on its icon.
const EFFECT_DISMISSABLE: u32 = 0x200;

/// What the world rollover of a frame leaves for the player's clicks and the cursor image (`hud` §13.1, §13.6,
/// §13.7).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Picked {
    /// The target and its interaction.
    pub target: Option<(Guid, Interaction)>,
    /// The search was ended by a thing with `THING_FLAG_BLOCKSELECT` that does not qualify (no target).
    pub blocked: bool,
    /// The target's kind for the cursor image.
    pub cursor: Option<CursorTarget>,
    /// The dismissable effect whose icon is under the cursor.
    pub effect_icon: Option<i32>,
}

/// The kind of a target for the cursor image: by its category and flags, not by its interaction.
fn cursor_target(h: &Handle, c: &Cast, m: &Met) -> CursorTarget {
    let af = |b: u32| b != 0 && m.actor_flags & b != 0;
    match m.category.as_str() {
        "actor" | "player" => {
            if af(c.bits.talkto) {
                CursorTarget::Talk
            } else if af(c.bits.pickup) {
                CursorTarget::ActorPickup
            } else if is_friend(h, c.viewer, m.guid) {
                CursorTarget::Friend
            } else {
                CursorTarget::Actor
            }
        }
        "item" | "weapon" | "armor" | "armour" => CursorTarget::Item,
        _ => CursorTarget::Other,
    }
}

/// The world rollover of this frame: what is under the cursor, and the highlight of the target drawn with its
/// interaction's colour (the tint pass of `world` §8.1 step 3). `picked` gets the target and its
/// interaction (the thing a click acts on), whether a blocking thing ended the search, the target's kind for the
/// cursor image and a dismissable effect icon under the cursor.
pub fn world_hover(
    h: &Handle,
    cursor: (f32, f32),
    size: (u32, u32),
    view: View,
    icons_shown: bool,
    highlighted: &mut Option<usize>,
    picked: &mut Picked,
) -> WorldHover {
    *picked = Picked::default();
    let hud_open = view != View::Full;
    let Some(c) = cast(h, cursor, size, view) else {
        set_highlight(h, highlighted, None);
        return WorldHover::Skip;
    };
    if icons_shown && let Some((name, dismiss)) = effect_icon(h, c.viewer, cursor, hud_open) {
        picked.effect_icon = dismiss;
        return WorldHover::EffectIcon(name);
    }
    let (target, blocked) = pick(h, &c);
    picked.blocked = blocked;
    match target {
        None => {
            if highlighted.is_some() {
                log::debug!(target: "vtm::rollover", "rollover t={} none", h.st().t);
            }
            set_highlight(h, highlighted, None);
            WorldHover::Nothing
        }
        Some((m, interaction)) => {
            picked.target = Some((m.guid, interaction));
            picked.cursor = Some(cursor_target(h, &c, m));
            let colour = interaction.colour();
            if *highlighted != Some(m.ti) {
                // Developer diagnostic (`VTM_LOG_DEBUG`): a new target of the world rollover.
                let t = h.st().t;
                let key = h
                    .run(|r, _| format!("{:?}", r.world.things[m.ti].key))
                    .unwrap_or_default();
                log::debug!(
                    target: "vtm::rollover",
                    "rollover t={t} target={key} {} {interaction:?} d={:.1} cursor={cursor:?}",
                    m.category,
                    m.distance
                );
            }
            set_highlight(h, highlighted, Some((m.ti, colour)));
            WorldHover::Target(WorldTarget {
                key: i64::from(m.guid),
                item: matches!(m.category.as_str(), "item" | "weapon" | "armor" | "armour"),
                lines: lines(h, c.viewer, m),
            })
        }
    }
}

/// The target of a cast: the nearest thing met that qualifies, when no level surface lies on the
/// line to 1 unit short of where it was met; and whether a non-qualifying thing with `THING_FLAG_BLOCKSELECT` ended
/// the search.
fn pick<'a>(h: &Handle, c: &'a Cast) -> (Option<(&'a Met, Interaction)>, bool) {
    let mut found: Option<(&Met, Interaction)> = None;
    let mut blocked = false;
    for m in &c.met {
        if let Some(i) = qualifies(h, c, m) {
            found = Some((m, i));
            break;
        }
        if m.flags & BLOCKSELECT != 0 {
            blocked = true;
            break;
        }
    }
    // The candidate is the target only when no level surface lies on the line to 1 unit short of where it was met.
    let target = found.filter(|(m, _)| {
        let l = m.distance - 1.0;
        l <= 0.0
            || c.start.is_some_and(|s| {
                h.run(|r, _| r.geo.line_test_from(s, c.eye, c.dir, l).is_none())
                    .unwrap_or(false)
            })
    });
    (target, blocked)
}

/// Draws the target with its highlight colour and takes it off the previous one. The colour is the one of the
/// interaction when the thing became the target; the tint pass scales it by
/// the model's highlight level.
fn set_highlight(h: &Handle, highlighted: &mut Option<usize>, now: Option<(usize, [u8; 3])>) {
    let _ = h.run(|r, _| {
        let looks = &mut r.scene.looks;
        if let (Some((ti, _)), Some(old)) = (now, *highlighted)
            && ti == old
            && looks.get(ti).is_some_and(|l| l.tint.is_some())
        {
            return;
        }
        if let Some(old) = highlighted.take()
            && let Some(l) = looks.get_mut(old)
        {
            l.tint = None;
        }
        if let Some((ti, colour)) = now {
            if looks.len() <= ti {
                looks.resize(ti + 1, Default::default());
            }
            looks[ti].tint = Some(colour);
            *highlighted = Some(ti);
        }
    });
}

/// Takes the highlight off the thing that had it.
pub fn clear_highlight(h: &Handle, highlighted: &mut Option<usize>) {
    set_highlight(h, highlighted, None);
}
