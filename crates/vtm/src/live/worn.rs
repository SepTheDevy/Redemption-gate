//! What an actor wears, drawn (`animation` rev 10 §6.2, Q95; `natives actor` rev 10 §10,
//! Q82; `conversation` rev 6 §2.4): the file names and attachment points of the worn shield, body armour and
//! utility item, from the item's template (item type: modifier 20; model name: modifier 79; attachment point: modifier
//! 25) and the wearer's skeleton number (modifier 118) and model.
//!
//! * A **shield** (item type 3) is the sub-model `<model name>_<skeleton number>.nod`, skinned to the wearer's bones
//!   like the wielded weapon; it is loaded at the wear and dropped at the taking off; a missing file or one with fewer
//!   bones than the wearer's model draws nothing.
//! * **Body armour** (item type 8) is no sub-model: the wearer shows the body variant `<base model>_<model name>.nod` in
//!   place of the body's own meshes, and a player's separate head model the head variant `<base model>_<model
//!   name>H.nod` in place of the head, as `SetActorNoItemArmor` does for a name.
//! * A **utility item** (item type 10) is no sub-model: the item itself, with its own model, is attached to the wearer
//!   at the attachment point its template names (modifier 25).

use vtm_game::world::modifiers::{Mod, collect_template, find, id};
use vtm_script::bridge::Guid;

/// Template modifier ids of §6.2.
pub const ITEM_TYPE: u32 = 20;
pub const MODEL_NAME: u32 = 79;
pub const ATTACH_POINT: u32 = 25;

/// The item types of §6.2.
pub const SHIELD: i32 = 3;
pub const BODY_ARMOUR: i32 = 8;
pub const UTILITY: i32 = 10;

/// How a worn item is drawn, by its template's modifiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WornDraw {
    /// A shield with its model name (empty: none).
    Shield { model: Vec<u8> },
    /// Body armour with its model name (empty: none, no variant).
    BodyArmour { model: Vec<u8> },
    /// A utility item with its attachment point, if its template names one.
    Utility { attach: Option<i32> },
    /// Any other item type: nothing of §6.2.
    Other,
}

/// The drawing rule of an item template's collected modifiers.
pub fn worn_draw(mods: &[Mod]) -> WornDraw {
    let model = || {
        find(mods, MODEL_NAME)
            .map(|m| m.name().to_vec())
            .unwrap_or_default()
    };
    match find(mods, ITEM_TYPE).map(Mod::int) {
        Some(SHIELD) => WornDraw::Shield { model: model() },
        Some(BODY_ARMOUR) => WornDraw::BodyArmour { model: model() },
        Some(UTILITY) => WornDraw::Utility {
            attach: find(mods, ATTACH_POINT).map(Mod::int),
        },
        _ => WornDraw::Other,
    }
}

/// The shield sub-model of model name `model` on skeleton number `skeleton`: `<model>_<skeleton>.nod` (the weapon rule
/// of `load` §3.2), `shieldcross_0.nod` for `shieldcross` on Christof.
pub fn shield_file(model: &[u8], skeleton: i32) -> Vec<u8> {
    let mut n = vtm_formats::archive::ext::strip(model);
    n.extend_from_slice(format!("_{skeleton}.nod").as_bytes());
    n
}

/// The wearer's skeleton number (actor template modifier 118).
pub fn skeleton(wearer: &[Mod]) -> Option<i32> {
    find(wearer, id::SKELETON).map(Mod::int)
}

/// The body variant of base model `base` for armour model name `name`: `<base>_<name>.nod` (`christof_chain.nod`).
pub fn body_variant(base: &[u8], name: &[u8]) -> Vec<u8> {
    let mut file = vtm_formats::archive::ext::strip(base);
    file.push(b'_');
    file.extend_from_slice(name);
    file.extend_from_slice(b".nod");
    file
}

/// The head variant of base (body) model `base` for armour model name `name`: `<base>_<name>H.nod`
/// (`christof_ChainH.nod`).
pub fn head_variant(base: &[u8], name: &[u8]) -> Vec<u8> {
    let mut file = vtm_formats::archive::ext::strip(base);
    file.push(b'_');
    file.extend_from_slice(name);
    file.extend_from_slice(b"H.nod");
    file
}

/// Whether a shield sub-model with `sub_bones` bones may be drawn on a wearer whose model has `wearer_bones`.
/// Rev 18: a file
/// with more bones is attached and drawn, its extra bones posed by the wearer's root bone
/// (`vtm_game::anim::pose::part_skin_transforms`). The shipped shield sub-models have exactly the wearer's 40 bones
/// (`worn_parts.tsv`).
pub fn sub_model_fits(sub_bones: usize, wearer_bones: usize) -> bool {
    sub_bones >= wearer_bones
}

impl super::Handle {
    /// An item was put on or taken off in the left weapon slot or the body slot:
    /// the actor's drawn parts follow. A shield's sub-model is requested at the wear (the file read, O
    /// `m6/cutscene_weapon_probe18` t 96) and kept when it loads; body armour sets the body variant and, for a player,
    /// the head variant when their files load; a utility item is drawn with its own model at its attachment point.
    /// Taking the item off removes what it set.
    pub(crate) fn worn_part_changed(&self, actor: Guid, item: Guid, worn: bool) {
        let tmpl = self
            .on_record(item, |r, ti, _| r.world.things[ti].tmpl.clone())
            .unwrap_or_default();
        let plan = self
            .run(|r, i| {
                let mods = collect_template(tmpl.as_bytes(), &i.tables.templates).ok()?;
                let ti = r.index_of(actor)?;
                let t = &r.world.things[ti];
                let base = t.model.clone()?;
                let skel = skeleton(&t.modifiers);
                let player = Some(t.thing_type) == i.codex.type_value("PLAYER");
                let item_model = find(&mods, id::MODEL).map(|m| m.name().to_vec());
                Some((worn_draw(&mods), base, skel, player, item_model))
            })
            .flatten();
        let Some((draw, base, skel, player, item_model)) = plan else {
            return;
        };
        match draw {
            WornDraw::Shield { model } => {
                let file = if worn && !model.is_empty() {
                    skel.map(|k| shield_file(&model, k))
                        .filter(|f| self.run(|r, i| r.assets.model(i, f)).flatten().is_some())
                } else {
                    None
                };
                self.ext(actor, |e| {
                    e.parts.shield = file.map(|f| (item, f));
                });
            }
            WornDraw::BodyArmour { model } => {
                // `natives actor` rev 11 §10: worn body armour and the no-item armour fill one variant
                // place; the last setter shows. Putting on the armour already worn changes nothing; taking it off
                // empties the place (an earlier no-item armour does not come back).
                let again = self
                    .st()
                    .sys
                    .thing
                    .ext
                    .get(&actor)
                    .and_then(|e| e.parts.worn_armour.as_ref())
                    .is_some_and(|w| w.0 == item);
                if worn && again {
                    return;
                }
                let loads = |f: &[u8]| self.run(|r, i| r.assets.model(i, f)).flatten().is_some();
                let (body, head) = if worn && !model.is_empty() {
                    let body = Some(body_variant(&base, &model)).filter(|f| loads(f));
                    let head = player
                        .then(|| head_variant(&base, &model))
                        .filter(|f| loads(f));
                    (body, head)
                } else {
                    (None, None)
                };
                self.ext(actor, |e| {
                    e.parts.worn_armour = worn.then_some((item, model.clone()));
                    e.parts.fill_place(body, head);
                });
            }
            WornDraw::Utility { attach } => {
                let shown = match (worn, attach, item_model) {
                    (true, Some(a), Some(m)) if !m.is_empty() => Some((item, m, a)),
                    _ => None,
                };
                self.ext(actor, |e| e.parts.utility = shown);
            }
            WornDraw::Other => {}
        }
    }

    /// The model name (modifier 79) of the body armour `actor` wears, if any (`conversation` rev 6 §2.4: the
    /// middle part of the hands variant's name).
    pub(crate) fn worn_armour_model(&self, actor: Guid) -> Option<Vec<u8>> {
        self.st()
            .sys
            .thing
            .ext
            .get(&actor)
            .and_then(|e| e.parts.worn_armour.as_ref())
            .map(|w| w.1.clone())
            .filter(|m| !m.is_empty())
    }
}
