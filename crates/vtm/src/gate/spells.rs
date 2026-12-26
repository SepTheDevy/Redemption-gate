//! Battle presentation, keyed to the actor's permanent world ID. Nothing
//! here is serialised. Effects never decide a hit, a target or turn timing.
use super::{
    discipline::{Art, Gift},
    vitae::Power,
    *,
};
mod aura;
mod palette;
mod rehearsal;
mod stage;
use crate::scene3d::atmosphere::magic::{self, Manner};
use palette::Shape;
pub(super) use palette::Sign;
pub(super) use rehearsal::{Act, Rehearsal};
pub(crate) use stage::Stage;
use stage::blend;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    Quick,
    Gesture,
    Recipient,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Cue {
    sign: Sign,
    rank: u8,
    id: i32,
    target: Option<i32>,
    worked: bool,
    delivery: Delivery,
}

#[cfg(test)]
impl Cue {
    pub(super) fn worked(&self) -> bool {
        self.worked
    }
}

impl Gate {
    pub(super) fn power_cue(&mut self, p: Power, to: Option<usize>, worked: bool) {
        if let Some(sign) = Sign::power(p) {
            let pose = self.phase != Phase::React
                && matches!(
                    p,
                    Power::Art(_) | Power::Hordes | Power::Feral | Power::Soul
                );
            self.spell_cue(HERO, to, sign, worked, pose);
        }
    }
    pub(super) fn gift_cue(&mut self, i: usize, g: Gift, worked: bool, quick: bool) {
        let aim = (!quick && !matches!(g, Gift::Shape | Gift::Bone)).then_some(HERO);
        self.spell_cue(i, aim, Sign::gift(g), worked, !quick);
    }
    /// A body can be reloaded without an entry in the enemy list.
    /// Use the original world ID of each corpse and one caster gesture.
    pub(super) fn raising_cue(&mut self, corpse: i32, first: bool) {
        if self.casts.len() < 8 {
            self.casts.push(Cue {
                sign: Sign::Hordes,
                rank: 3,
                id: self.hero().id,
                target: Some(corpse),
                worked: true,
                delivery: if first {
                    Delivery::Gesture
                } else {
                    Delivery::Quick
                },
            });
        }
    }

    pub(super) fn spell_cue(
        &mut self,
        i: usize,
        to: Option<usize>,
        sign: Sign,
        worked: bool,
        pose: bool,
    ) {
        self.feel_awe(i);
        let Some(u) = self.units.get(i) else {
            return;
        };
        let cue = Cue {
            sign,
            rank: if sign != Sign::Flame {
                1
            } else if i == HERO {
                self.casting_level(Art::Flame)
            } else {
                u.flame_rank()
            },
            id: u.id,
            target: to.and_then(|k| self.units.get(k)).map(|u| u.id),
            worked,
            delivery: if pose {
                Delivery::Gesture
            } else {
                Delivery::Quick
            },
        };
        if self.casts.len() < 8 {
            self.casts.push(cue);
        }
    }

    /// One short mark per affected actor. Reserve a slot for the actual
    /// caster, who alone animates and makes a sound. Never follow a veil.
    pub(super) fn mark_recipient(&mut self, i: usize, art: Art) {
        let u = &self.units[i];
        if i == HERO || !u.alive() || u.unseen() || u.dormant() || self.casts.len() >= 7 {
            return;
        }
        let Some(sign) = Sign::power(Power::Art(art)) else {
            return;
        };
        self.casts.push(Cue {
            sign,
            rank: 1,
            id: u.id,
            target: None,
            worked: true,
            delivery: Delivery::Recipient,
        });
    }

    /// Own only transformations started here. A cutscene or scripted
    /// polymorph may already have the actor's original rig on loan.
    fn sync_forms(&mut self, h: &Handle) {
        use crate::live::actor::shapeshift::{NOFOLEY, NOHEAD, NOWEAPON};
        use vtm_game::services::actor::ActorDisciplines;
        let playing = !self.cinematic() && self.reload.is_none() && !self.startup;
        self.wolf_models.retain(|&id| {
            if !h.is_shape_shifted(id) {
                return false;
            }
            if playing
                && self
                    .units
                    .iter()
                    .any(|u| u.id == id && u.alive() && u.wolf_form())
            {
                return true;
            }
            h.end_shape_shift(id);
            false
        });
        if !playing {
            return;
        }
        for u in &self.units {
            // Keep the same gear, head and foley to restore on return.
            // Drawing suppresses humanoid attachments on the animal rig.
            if u.wolf_form()
                && u.alive()
                && !h.is_shape_shifted(u.id)
                && h.shape_shift(u.id, "wolf_Grey", NOWEAPON | NOHEAD | NOFOLEY)
            {
                self.wolf_models.push(u.id);
            }
        }
    }

    /// The update that accepted the action also runs when a replay skips a draw.
    /// Use GUIDs to survive a swap of leader in the middle of a cast.
    pub(crate) fn stage_casts(&mut self, h: &Handle) {
        self.sync_forms(h);
        self.rehearse(h);
        if self.casts.is_empty() {
            return;
        }
        let mut pending = std::mem::take(&mut self.casts);
        for cue in pending.drain(..) {
            if self.cinematic() || self.reload.is_some() {
                continue;
            }
            let Some(i) = self.units.iter().position(|u| u.id == cue.id) else {
                continue;
            };
            let u = &self.units[i];
            let ally = i < self.team();
            // The one visible trace of a disappearance is fixed at the
            // last seen point. Never follow the hidden actor or a scout.
            let fading = cue.sign == Sign::Vanish && (u.unseen() || ally && cue.worked);
            if !ally
                && !self.party_sees(h, u)
                && !(fading
                    && self.map.sight(h, self.hero().at, u.at)
                    && self.range(i) < self.sight_radius())
            {
                continue;
            }
            let at = u.at;
            let shape = cue.sign.style().shape;
            if cue.worked && cue.sign == Sign::Wolf && self.wolf_models.contains(&u.id) {
                turns::play_cue(h, u.id, "idle");
            } else if cue.delivery == Delivery::Gesture
                && !fading
                && !u.wolf_form()
                && !u.condition.prone
                && !matches!(self.phase, Phase::React)
            {
                let first = match shape {
                    Shape::Hands => "handsspell",
                    Shape::Fire | Shape::Drain => "throwspell",
                    _ if cue.target.is_some() => "throwspell",
                    _ => "spell",
                };
                turns::play_first(
                    h,
                    cue.id,
                    &[first, "spell", "throwspell", "handsspell", "spitspell"],
                );
            }
            let sound = h
                .on(cue.id, |r, who, db| {
                    let now = r.scene.game_ms;
                    let end = cue.target.and_then(|id| r.index_of(id));
                    let times =
                        r.scene
                            .casting
                            .start(now, who, end, fading.then_some(at), cue, &db.tables);
                    if !times {
                        return None;
                    }
                    let sound = db
                        .tables
                        .disciplines
                        .get(cue.sign.style().source)?
                        .sound
                        .as_ref()?;
                    let key = std::str::from_utf8(sound).ok()?.split('.').next()?;
                    Some(key.to_owned())
                })
                .flatten();
            if let Some(name) = sound {
                let base = if ally { 0.25 } else { 0.16 };
                let volume = base * if cue.worked { 1. } else { 0.64 };
                self.sound.casts.push((name, at, volume));
            }
        }
        self.casts = pending;
    }

    /// How magic shines in the place the party is in.
    fn magic_manner(&self) -> Manner {
        let look = self.own_look();
        Manner {
            dressed: look.is_some(),
            modern: matches!(self.campaign.journey.room, prague::Room::Place(75..=114)),
            full_show: self.lab.profiles.full_show,
            teal: look.map_or(0., |l| magic::teal(&l.mood)),
        }
    }

    pub(super) fn style_casts(&self, r: &mut Running) {
        use crate::scene3d::*;
        let manner = self.magic_manner();
        r.scene.casting.set_manner(manner);
        if self.cinematic() || self.startup || (self.lab.preview && self.lab.rehearsal.is_none()) {
            return;
        }
        if manner.dressed {
            self.keep_auras(r);
        }
        let now = r.scene.game_ms;
        for (i, u) in self.units.iter().enumerate() {
            if !u.alive() || u.unseen() || u.dormant() || r.scene.unseen.contains(&u.key) {
                continue;
            }
            let aura = &u.condition.powers;
            if self.wolf_models.contains(&u.id) {
                let t = r.scene.script_things.entry(u.key).or_default();
                t.body = crate::live::thing::BodyDraw::Own;
                t.head_variant = None;
                t.hide_weapon = true;
                t.shield = None;
            }
            let hidden = i < self.team()
                && (u.thought().hidden.is_some()
                    || if i == HERO {
                        self.in_shadow()
                    } else {
                        aura.hidden && self.turns.get(i - 1).is_some_and(|p| p.rules.sneaking)
                    });
            let veil = match u.wild().shelter {
                Some(Art::Mist) => 0.30,
                Some(Art::Meld) => 0.17,
                _ if hidden => 0.47,
                _ if aura.faded => 0.63,
                _ if u.hostile().active(Gift::Shadow) => 0.76,
                _ => 1.,
            };
            if veil < 1. {
                *r.scene.intensity.entry(u.key).or_insert(1.) *= veil;
            }
            let glow = r.scene.casting.glow(u.key, now);
            let Some((tone, power, shine)) = glow else {
                continue;
            };
            let t = r.scene.script_things.entry(u.key).or_default();
            if shine && t.shell.is_none() {
                let material: &[u8] = if u.hostile().active(Gift::Skin) {
                    b"snakeSkinShell".as_slice()
                } else if tone[0] > tone[2] {
                    b"redCloudShell"
                } else {
                    b"redCloudShell_b"
                };
                t.shell = Some(ShellLook {
                    material: material.to_vec(),
                    level: 0.34 * power,
                    shell_only: false,
                });
            }
            // Keep the carried torch's warmth and radius, even while casting. Where a place has
            // a look of its own the stage throws the light of a cast.
            if t.light.is_none() && self.lit_world() && !manner.dressed {
                t.light = Some(ScriptLight {
                    at_origin: false,
                    traced_elevation: 60.,
                    colour: tone,
                    intensity: 178. * power,
                    radius: 204.,
                    style: 0,
                    material: vec![],
                });
            }
        }
    }
}
