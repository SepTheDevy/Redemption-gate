//! Death is a presentation transition, independent of the combat ledger.
//! Keep the actual actor on the ground, including its material, rig and shadow.
//! No second target, loot container or real-time combat kill is created.
use super::*;
use crate::{game::facing_matrix, scene3d};
use serde::{Deserialize, Serialize};
use vtm_formats::ent::foley;
use vtm_game::anim::player::LayerId;
use vtm_game::rpg::combat::{
    data::NO_GIB_BIT,
    world::{ActorFlag, Spawn},
};

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum End {
    #[default]
    Slow,
    Quick,
    Drained,
    Staked,
    Sever,
    Burst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Fallen {
    pub key: usize,
    template: String,
    at: Pos,
    yaw: f32,
    end: End,
}

pub(super) fn end(attack: Attack, weapon: Weapon, wounds: u8, staked: bool) -> End {
    if staked {
        return End::Staked;
    }
    if matches!(attack, Attack::Bite | Attack::Feed(_)) {
        return End::Drained;
    }
    let cut = matches!(
        weapon,
        Weapon::Sword
            | Weapon::Halberd
            | Weapon::Battleaxe
            | Weapon::Greatsword
            | Weapon::Scythe
            | Weapon::Talons
    );
    if cut
        && (matches!(attack.aimed(), Some((Delivery::Melee, Location::Head, _)))
            || (attack == Attack::Great && wounds >= 4))
    {
        End::Sever
    } else if wounds >= 4 || attack == Attack::Grenade {
        End::Burst
    } else if wounds >= 2 {
        End::Quick
    } else {
        End::Slow
    }
}

fn words(end: End) -> &'static [&'static str] {
    match end {
        End::Drained => &["deathdrained", "deathslow", "deathquick"],
        End::Staked => &["deathstaked", "deathquick", "deathslow"],
        End::Slow => &["deathslow", "deathquick", "deathdrained"],
        _ => &["deathquick", "deathslow", "deathdrained"],
    }
}

/// Whether the layer shows one of these motions.
fn shows(h: &Handle, id: i32, layer: LayerId, words: &[&str]) -> bool {
    h.on(id, |r, k, _| {
        let a = r.anims.get(k)?.as_ref()?;
        let name = &a.player.layer(layer)?.clip.name;
        Some(a.set.as_ref()?.entries.iter().any(|e| {
            !e.head
                && e.clip_name().eq_ignore_ascii_case(name)
                && (words.iter()).any(|w| e.key.eq_ignore_ascii_case(w.as_bytes()))
        }))
    })
    .flatten()
        == Some(true)
}

pub(super) fn play(h: &Handle, id: i32, end: End, restore: bool) {
    // Don't restart a fall already in progress when resolving the attack
    // also ends the encounter. Some deaths have no conventional hit cue.
    if restore || !shows(h, id, LayerId::Action, words(end)) {
        turns::death(h, id, words(end), restore);
    }
}

/// Lucretia's serpent falls to no blade. It writhes on the ground until her heart is drained or crushed.
pub(super) fn writhes(u: &Unit) -> bool {
    u.kind == Kind::Resident(Resident::Cobra)
}

fn writhe(h: &Handle, id: i32) {
    if !shows(h, id, LayerId::Base, &["special1"]) {
        Gate::cast_motion(h, id, "special1", true);
    }
}

/// What the last blow does to a body.
pub(super) fn struck_down(h: &Handle, u: &Unit) {
    if writhes(u) {
        writhe(h, u.id);
    } else {
        play(h, u.id, u.fall, false);
    }
}

// These two defeats hand the same actor back to dialogue or a scripted exit.
pub(super) fn scripted_exit(c: &Campaign, key: usize) -> bool {
    use prague::Room::Place;
    matches!((c.journey.room, key), (Place(107), 96) | (Place(59), 63))
}

fn ground(r: &mut Running, install: &Install, body: &Fallen) {
    let i = body.key;
    r.gone[i] = false;
    r.sim.stop(i);
    world::place(r, i, body.at);
    let yaw = f64::from(body.yaw);
    r.sim.things[i].yaw = yaw;
    let t = &mut r.world.things[i];
    t.rotation = facing_matrix(yaw);
    t.euler = None;
    t.actor_flags &= !install.codex.actor_flag("STARTHIDDEN");
    scene3d::show_emerged(r, i);
    r.scene.action_gear.remove(&i);
    let shape = r.sim.things[i].shape;
    r.sim.set_collide_type(i, 0);
    r.scene.remains.entry(i).or_insert(scene3d::Remains {
        shape,
        headless: false,
        pool: None,
    });
}

pub(super) fn prepare(c: &Campaign, r: &mut Running, install: &Install, i: usize) -> bool {
    let Some(body) = c.level().fallen.iter().find(|f| f.key == i) else {
        return false;
    };
    if body.template != r.world.things[i].tmpl
        || !body.yaw.is_finite()
        || !body
            .at
            .iter()
            .all(|v| v.is_finite() && v.abs() < 1_000_000.)
    {
        return false;
    }
    ground(r, install, body);
    true
}

pub(super) fn revive(r: &mut Running, i: usize) {
    if let Some(d) = r.scene.remains.remove(&i) {
        r.sim.things[i].shape = d.shape;
        if let Some(pool) = d.pool {
            r.discard_thing(pool);
        }
    }
    if let Some(a) = r.anims[i].as_mut() {
        a.player.set_frozen(false);
    }
}

/// Somebody dies in a scene. He is no unit, so no record keeps him. The fight before the scene may have laid
/// the body down already, and yet it still moves.
pub(super) fn fell(h: &Handle, id: i32, restore: bool) {
    let end = End::Quick;
    let laid = h.on(id, |r, k, install| {
        if r.scene.remains.contains_key(&k) {
            let a = r.anims[k].as_ref();
            return a.is_some_and(|a| a.player.layer(LayerId::Action).is_none());
        }
        let body = Fallen {
            key: k,
            template: r.world.things[k].tmpl.clone(),
            at: r.sim.things[k].pos.map(|v| v as f32),
            yaw: r.sim.things[k].yaw as f32,
            end,
        };
        ground(r, install, &body);
        true
    });
    if laid == Some(true) {
        play(h, id, end, restore);
        if !restore {
            // The original's death is heard twice, as a cry and as the body itself.
            for cry in ["vox_death", "death"] {
                if let Some(event) = foley::event_of(cry.as_bytes()) {
                    h.play_foley_event(id, i32::from(event.index()));
                }
            }
        }
    }
}

pub(super) fn lay(h: &Handle, u: &Unit) -> Option<Fallen> {
    let body = h.on(u.id, |r, k, install| {
        if k != u.key || r.scene.remains.contains_key(&k) {
            return None;
        }
        let d = Fallen {
            key: k,
            template: r.world.things[k].tmpl.clone(),
            at: u.at,
            yaw: r.sim.things[k].yaw as f32,
            // Nothing is torn off a body that still writhes.
            end: if writhes(u) { End::Quick } else { u.fall },
        };
        ground(r, install, &d);
        Some(d)
    })??;
    struck_down(h, u);
    effects(h, u.id, &body, false);
    Some(body)
}

impl Gate {
    /// Called once after level-start poses and scene registration. A saved
    /// body goes straight to its last frame, with no voices or impact events.
    pub(crate) fn settle_bodies(&self, h: &Handle) {
        for &key in &self.campaign.level().defeated {
            if self.campaign.journey.remains(key).is_some_and(|d| d.raised)
                && let Some(id) = h
                    .run(|r, _| {
                        if key >= r.world.things.len() || r.gone[key] {
                            return None;
                        }
                        turns::restore_standing(r, key, 0);
                        Some(r.guid(key))
                    })
                    .flatten()
            {
                world::stand(h, id);
            }
        }
        for d in &self.campaign.level().fallen {
            if let Some(id) = h
                .run(|r, _| r.scene.remains.contains_key(&d.key).then(|| r.guid(d.key)))
                .flatten()
            {
                if self.writhing(d.key) {
                    writhe(h, id);
                    continue;
                }
                play(h, id, d.end, true);
                effects(h, id, d, true);
            }
        }
    }
}

// The archives have matching head meshes for these model families, but
// several lack a spawn template. Reuse the stock detached-part physics,
// never the damage, status effects or AI from a second combat resolver.
fn head_part(model: &[u8]) -> Option<&'static [u8]> {
    Some(match model.to_ascii_lowercase().as_slice() {
        b"nosferatu.nod" | b"nosferatu2.nod" | b"nosferatu3.nod" => b"nosferatu_head.nod",
        b"nosferatumod.nod" => b"nosferatumod_head.nod",
        b"tzimisce.nod" => b"tzimisce_head.nod",
        b"tzimiscemod.nod" => b"tzimiscemod_head.nod",
        b"setitemale.nod" => b"setitemale_head.nod",
        b"goon.nod" => b"goon_head.nod",
        b"corpseminion.nod" => b"corpseminion_head.nod",
        b"zombu.nod" => b"zombu_head.nod",
        _ => return None,
    })
}

fn detach(h: &Handle, id: i32, restore: bool) -> bool {
    let Some((head, sector)) = h
        .on(id, |r, k, i| {
            let t = &r.world.things[k];
            let head = head_part(t.model.as_deref()?)?;
            let a = r.anims[k].as_ref()?;
            if !a.model.mesh_names.iter().any(|n| scene3d::head_mesh(n)) {
                return None;
            }
            r.assets.model(i, head)?;
            Some((head, t.sector))
        })
        .flatten()
    else {
        return false;
    };
    if !restore {
        let p = CombatWorld::bone(h, id, "Head")
            .or_else(|| CombatWorld::bone(h, id, "Neck"))
            .map(|b| CombatWorld::bone_position(h, id, b))
            .unwrap_or_else(|| {
                let mut p = CombatWorld::position(h, id);
                p[2] += 45.;
                p
            });
        let rows = CombatWorld::rows(h, id);
        let part = h.create_thing_placed("corpseminion_head", p, rows, sector, |r, k, _| {
            r.world.things[k].model = Some(head.to_vec());
            let m = &mut r.sim.things[k];
            m.no_region_trigger = true;
            m.physics.velocity = [
                f64::from(rows[0][0]) * 28.,
                f64::from(rows[0][1]) * 28.,
                25.,
            ];
        });
        if part == 0 {
            return false;
        }
    }
    h.on(id, |r, k, _| {
        if let Some(d) = r.scene.remains.get_mut(&k) {
            d.headless = true;
        }
    });
    true
}

fn effects(h: &Handle, id: i32, d: &Fallen, restore: bool) {
    if CombatWorld::no_gore(h) {
        return;
    }
    let data = CombatWorld::actor_data(h, id);
    let gib = data.actor_flags & NO_GIB_BIT == 0;
    let severed = d.end == End::Sever
        && (gib || CombatWorld::actor_flag(h, id, ActorFlag::CanBehead))
        && detach(h, id, restore);
    let bleeds = !CombatWorld::actor_flag(h, id, ActorFlag::NoBleed);
    if bleeds
        && severed
        && !restore
        && let Some(n) = CombatWorld::bone(h, id, "Neck")
    {
        let mut s = Spawn::at(
            "blood0",
            CombatWorld::bone_position(h, id, n),
            CombatWorld::rows(h, id),
            id,
        );
        s.attach = Some((id, n));
        s.lifetime_ms = 480;
        CombatWorld::spawn(h, &s);
    }
    if !restore
        && gib
        && !severed
        && matches!(d.end, End::Burst | End::Sever)
        && let Some(v) = data.gib_variant
    {
        let n = CombatWorld::bone_count(h, id);
        // Use the actor's flesh/stone family. Keep the centre of the body
        // intact for its held pose and for possible Shambling Hordes.
        for j in 0..3 {
            let name = format!("gib_{v}_{j}");
            if n == 0 || !CombatWorld::template_exists(h, &name) {
                continue;
            }
            let b = (j + 1) * n / 4;
            let mut s = Spawn::at(
                &name,
                CombatWorld::bone_position(h, id, b),
                CombatWorld::bone_rows(h, id, b),
                id,
            );
            s.random_push = true;
            s.lifetime_ms = 4500;
            CombatWorld::spawn(h, &s);
        }
    }
    if bleeds && d.end != End::Drained && !restore {
        let mut pos = d.at;
        pos[2] += 0.4;
        let s = Spawn::at("bloodpool", pos, facing_matrix(f64::from(d.yaw)), id);
        if let Some(pool) = CombatWorld::spawn(h, &s) {
            h.on(pool, |r, k, _| {
                r.sim.set_collide_type(k, 0);
                if let Some(mark) = r.scene.remains.get_mut(&d.key) {
                    mark.pool = Some(k);
                }
            });
        }
    }
}

impl Gate {
    /// Rebuild only missing visual records. A previous Mortis order owns
    /// its own location. A save without transforms uses the authored spawn
    /// on the walkable floor instead of losing the corpse entirely.
    pub(super) fn recover_bodies(&mut self, r: &Running) {
        let floor = self.campaign.level();
        if floor.defeated.is_empty() {
            return;
        }
        let missing: Vec<_> = floor
            .defeated
            .iter()
            .copied()
            .filter(|&k| {
                !scripted_exit(&self.campaign, k)
                    && !floor.fallen.iter().any(|d| d.key == k)
                    && !floor.left.contains(&k)
                    && self.campaign.journey.remains(k).is_none_or(|d| !d.raised)
                    && r.world.things.get(k).is_some_and(|t| {
                        !r.world.party.contains(&k) && self.campaign.journey.enemy(k, &t.tmpl)
                    })
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let poses = self.previous_poses();
        let mut exact = 0;
        for key in missing {
            let t = &r.world.things[key];
            let default = r.sim.things[key].yaw as f32;
            let (at, yaw) = if let Some(d) = self.campaign.journey.remains(key) {
                exact += 1;
                (d.at, default)
            } else if let Some(&pose) = poses.get(&key) {
                exact += 1;
                pose
            } else {
                (self.map.locate(t.position).1, default)
            };
            let d = Fallen {
                key,
                template: t.tmpl.clone(),
                at,
                yaw,
                end: End::Slow,
            };
            if let prague::Room::Place(n) = self.campaign.journey.room
                && self
                    .campaign
                    .journey
                    .story
                    .resident(n, key)
                    .is_some_and(mortis::body)
            {
                self.campaign.journey.record_corpse(key, at);
            }
            self.campaign.level_mut().fallen.push(d);
        }
        log::info!(
            "Restored fallen actors in {}: {exact} saved positions, {} bodies on file",
            self.campaign.title(),
            self.campaign.level().fallen.len()
        );
    }
}

impl Gate {
    /// The load check may accept a recovered position for an old kill.
    /// No new defeats, moved bodies, extra servants, or other changes are allowed.
    pub(super) fn check_loaded_scene(&self, before: &mut Campaign) -> Result<(), String> {
        self.check_return_path(before)?;
        for d in &self.campaign.level().fallen {
            if before.level().fallen.iter().any(|x| x.key == d.key) {
                continue;
            }
            if !before.level().defeated.contains(&d.key)
                || d.end != End::Slow
                || d.template.is_empty()
                || scripted_exit(before, d.key)
                || !d.at.iter().all(|n| n.abs() < 100_000.)
                || self.units.iter().any(|u| u.key == d.key && u.alive())
                || before
                    .journey
                    .remains(d.key)
                    .is_some_and(|x| x.at != d.at || x.raised)
            {
                return Err(format!("Invalid restored corpse at scene slot {}", d.key));
            }
            if let prague::Room::Place(n) = before.journey.room
                && before
                    .journey
                    .story
                    .resident(n, d.key)
                    .is_some_and(mortis::body)
            {
                before.journey.record_corpse(d.key, d.at);
            }
            before.level_mut().fallen.push(d.clone());
        }
        Ok(())
    }
}

pub(super) struct Rise {
    id: i32,
    stamp: u64,
    frame: f32,
    elapsed: u32,
}

impl Gate {
    /// Prefer the actor's entry. Many rigs (including the Chantry Magus
    /// and Hoppers) have no rise. Traverse their own fall back to standing
    /// without running death tags, sounds or AI a second time.
    pub(super) fn rise_pose(&mut self, h: &Handle, id: i32) {
        world::stand(h, id);
        if turns::play_cue(h, id, "awaken").is_some() {
            return;
        }
        if let Some(p) = h
            .on(id, |r, k, _| {
                let a = r.anims[k].as_mut()?;
                let layer = a.player.layer(LayerId::Action)?;
                let frame = layer.frame;
                if frame <= 1.
                    || !a.set.as_ref()?.entries.iter().any(|e| {
                        !e.head
                            && e.key.to_ascii_lowercase().starts_with(b"death")
                            && e.clip_name().eq_ignore_ascii_case(&layer.clip.name)
                    })
                {
                    a.player.stop_action();
                    return None;
                }
                a.player.set_finished(LayerId::Action);
                Some(Rise {
                    id,
                    stamp: a.player.starts(),
                    frame,
                    elapsed: 0,
                })
            })
            .flatten()
        {
            self.rising.push(p);
        }
    }

    pub(super) fn rise_step(&mut self, h: &Handle, dt: u32) {
        if self.rising.is_empty() {
            return;
        }
        let finish = self.cinematic() || self.reload.is_some();
        self.rising.retain_mut(|p| {
            p.elapsed = p.elapsed.saturating_add(dt);
            h.on(p.id, |r, k, _| {
                let Some(a) = r.anims[k].as_mut() else {
                    return false;
                };
                if a.player.starts() != p.stamp {
                    return false;
                }
                let t = (p.elapsed as f32 / 950.).min(1.);
                if finish || t >= 1. {
                    a.player.stop_action();
                    return false;
                }
                let ease = t * t * (3. - 2. * t);
                a.player.set_frame(LayerId::Action, p.frame * (1. - ease));
                true
            })
            .unwrap_or(false)
        });
    }
}
