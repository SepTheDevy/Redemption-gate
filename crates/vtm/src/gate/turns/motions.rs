//! Select from the actor's own motion set. A missing clip can change the
//! presentation, never the chosen maneuver, dice or number of actions.
use super::*;
use vtm_game::{anim::player::LayerId, rpg::combat::world::body_key};

mod paired;
mod pick;
mod signature;
pub(in crate::gate) use paired::Release;
pub(in crate::gate) use pick::Repertoire;
pub(in crate::gate) use pick::cue;
pub(in crate::gate) use pick::death;
pub(super) use pick::impact;
pub(in crate::gate) use signature::caught;

pub(super) fn attack_cues(weapon: Weapon, k: Attack) -> (&'static [&'static str], bool) {
    use Weapon::*;
    let special = matches!(k, Attack::Great | Attack::Sweep | Attack::Kick);
    let list: &[&str] = match k {
        _ if k.bow() && weapon == Crossbow => &["crossbow", "bow", "throw"],
        _ if k.bow() => &["bow", "crossbow", "throw"],
        Attack::Jet => &["flamethrower", "shotgun", "rifleaimed", "spell"],
        Attack::Grenade => &["rocket", "throw", "toss", "shotgun"],
        Attack::StakeBolt => &["shotgun", "rifleaimed", "pistol", "throw", "spell"],
        Attack::Stake => &["stake", "util_stake", "swordslash", "punch"],
        _ if k.ranged() => &["throw", "toss", "util_throw", "spell", "punch"],
        Attack::Bite | Attack::Feed(_) => &["feed", "punch", "claw"],
        Attack::Punch | Attack::Kick => &["punch", "claw", "swordslash"],
        Attack::Sweep if !matches!(weapon, Staff | Halberd | Spear | Scythe) => {
            &["punch", "claw", "swordslash"]
        }
        Attack::Clinch | Attack::Hold | Attack::Tackle | Attack::Crush => {
            &["punch", "claw", "swordslash"]
        }
        _ => match weapon {
            Greatsword => &["swordslash2", "swordslash", "bluntbash2", "swing", "punch"],
            // The monastery scythes have swordslash, not polethrust.
            Scythe => &["swordslash", "poleslash", "polethrust", "swing", "punch"],
            Spear | Halberd | Staff => &[
                "polethrust",
                "poleslash",
                "swordslash",
                "bluntbash2",
                "swing",
                "punch",
            ],
            Battleaxe | Hammer | Morningstar | Club => &[
                "bluntbash2",
                "bluntbash",
                "swing",
                "swordslash2",
                "swordslash",
                "punch",
            ],
            Dagger => &["daggerstab", "daggercut", "swordslash", "punch"],
            Sword => &["swordslash", "swordslash2", "claw", "punch"],
            Talons | Feral => &["claw", "punch", "swordslash"],
            Bite | Unarmed | Crossbow | Longbow => &["punch", "claw", "swordslash", "spell"],
        },
    };
    (list, special)
}

impl Gate {
    pub(in crate::gate) fn strike_motion(&self, h: &Handle, who: usize, k: Attack) -> Option<u32> {
        let u = &self.units[who];
        let id = u.id;
        let weapon = u.attack_weapon();
        let offset = (self.campaign.loot_seed as u32).wrapping_add(u.key as u32);
        let mut words = Vec::new();
        let mut emphasis = false;
        if let Some(s) = k.fire() {
            words.extend([
                s.gun.motion(),
                "chaingun",
                "machinegun",
                "uzi",
                "pistol",
                "rifleaimed",
                "shotgun",
                "rocket",
            ]);
        } else {
            let (list, special) = attack_cues(weapon, k);
            emphasis = special;
            if matches!(k, Attack::Feed(_)) {
                words.push("feeding");
            }
            if who == HERO && self.campaign.bag.lit && !special {
                match (k, weapon) {
                    (Attack::Punch, _) => words.push("util_punch"),
                    (Attack::Stake, _) => words.push("util_stake"),
                    (Attack::Strike | Attack::Riposte, Weapon::Sword | Weapon::Dagger) => {
                        words.push("util_swordslash")
                    }
                    (Attack::Water | Attack::Vial, _) => words.push("util_toss"),
                    _ => {}
                }
            }
            words.extend_from_slice(list);
        }
        // A number of opponents have only one attack, under an unrelated
        // key (e.g. Leopold's swing, a worker's stake or a skeleton's bow).
        if who >= self.team() {
            words.retain(|&word| word != "spell");
            if let Some(action) = signature::opening(h, u, k, offset) {
                words.insert(0, action);
            }
            words.extend([
                "attack",
                "swordslash",
                "swordslash2",
                "polethrust",
                "bluntbash2",
                "swing",
                "punch",
                "claw",
                "stake",
                "crossbow",
                "bow",
                "shotgun",
                "machinegun",
                "rifleaimed",
                "pistol",
                "uzi",
                "chainsaw",
                "flamethrower",
                "rocket",
                "chaingun",
                "throw",
                "toss",
                "throwspell",
                "spell",
            ]);
        }
        let ms = pick::strike(h, u, &words, emphasis, offset)?;
        h.on(id, |r, i, _| {
            r.scene.action_gear.remove(&i);
            let weapon = if who < self.team() && k.unarmed(weapon) {
                None
            } else if who < self.team() && k.bow() {
                Item::Bow.template()
            } else if who < self.team()
                && let Some(s) = k.fire()
            {
                s.gun.item().template()
            } else {
                return;
            };
            if let Some(layer) = r.anims[i]
                .as_ref()
                .and_then(|a| a.player.layer(LayerId::Action))
            {
                r.scene
                    .action_gear
                    .insert(i, (layer.clip.name.clone(), weapon));
            }
        });
        if self.trails && !k.ranged() && !k.unarmed(weapon) && !weapon.natural() {
            h.on(id, |r, p, _| r.scene.sweep.begin(p, r.scene.game_ms, ms));
        }
        Some(ms)
    }
    pub(in crate::gate) fn defense_motion(&self, h: &Handle, to: usize, d: Defense) -> Option<u32> {
        let u = &self.units[to];
        let two = matches!(
            u.attack_weapon(),
            Weapon::Staff
                | Weapon::Spear
                | Weapon::Halberd
                | Weapon::Greatsword
                | Weapon::Hammer
                | Weapon::Battleaxe
        );
        // Several original actors have a guard animation but no parry
        // identity. Use their own guard, then armed evade, in that order.
        let keys: &[&str] = match d {
            Defense::Parry(_) if two => &[
                "parry2h",
                "block2h",
                "parry1h",
                "shield",
                "dodge_onehand",
                "dodge",
            ],
            Defense::Parry(_) => &["parry1h", "block1h", "shield", "dodge_onehand", "dodge"],
            Defense::Block(_) => &["shield", "block1h", "block2h", "dodge", "dodge_onehand"],
            Defense::Dodge(_) if !u.attack_weapon().natural() => {
                &["dodge_onehand", "dodge", "duck", "shield"]
            }
            Defense::Dodge(_) => &["dodge", "duck", "dodge_onehand", "shield"],
            Defense::None => return None,
        };
        pick::cue(h, u.id, keys).or_else(|| hurt(h, u))
    }

    /// The original hidden pose is an end-paused *action*. Changing
    /// the walking layer underneath it leaves the body lying in midair.
    pub(super) fn wake_actor(&mut self, h: &Handle, i: usize) {
        let u = &self.units[i];
        let id = u.id;
        if u.engaged || !(u.dormant() || h.on(id, |r, k, _| hidden_pose(r, k)).unwrap_or(false)) {
            return;
        }
        let name = u.name();
        let key = u.key;
        h.on(id, |r, k, _| restore_standing(r, k, u.start_hidden));
        world::stand(h, id);
        if let Some(ms) = play_cue(h, id, "awaken") {
            self.waking.0 = self.waking.0.max(ms.min(pace::RISE));
            self.rise_on(h, id, ms);
            self.waking.1.push(id);
            log::debug!("Wake {key} {name} in {ms} ms");
        }
    }

    pub(super) fn advance_entry(&mut self, h: &Handle, dt: u32) -> bool {
        if self.waking.1.is_empty() {
            return false;
        }
        self.waking.0 = self.waking.0.saturating_sub(dt);
        if self.waking.0 > 0 {
            return true;
        }
        for id in std::mem::take(&mut self.waking.1) {
            if self.rising(id) == 0 {
                paired::stand_up(h, id);
            }
        }
        true
    }
}

fn hidden_pose(r: &Running, k: usize) -> bool {
    let Some(a) = r.anims[k].as_ref() else {
        return false;
    };
    let Some(layer) = a.player.layer(LayerId::Action) else {
        return false;
    };
    let Some(set) = &a.set else { return false };
    body_key("hidden").is_some_and(|id| {
        set.run(id, false)
            .iter()
            .any(|e| e.clip_name().eq_ignore_ascii_case(&layer.clip.name))
    })
}
fn stop_pose(r: &mut Running, k: usize) {
    if let Some(a) = &mut r.anims[k] {
        a.player.set_frozen(false);
        a.player.stop_action();
    }
}

pub(in crate::gate) fn restore_standing(r: &mut Running, k: usize, start_hidden: u32) {
    if start_hidden != 0 {
        r.world.things[k].actor_flags &= !start_hidden;
        crate::scene3d::show_emerged(r, k);
    }
    if start_hidden != 0 || hidden_pose(r, k) {
        stop_pose(r, k);
    }
}

pub(super) fn hurt(h: &Handle, u: &Unit) -> Option<u32> {
    let id = u.id;
    let key = h.on(id, |r, i, db| {
        let inputs = crate::game::standard_inputs(db, r, i, true);
        let offset = inputs.weapon_type.unwrap_or(0).clamp(0, 12) as usize;
        let first = body_key("hurt").unwrap() as usize - 1;
        vtm_formats::nms::BODY_KEYS[first + offset]
    })?;
    pick::cue(h, id, &[key, "hurt", "hurt_onehand", "dodge", "shield"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{self, InstallClips, SharedRand};
    use vtm_game::anim::clip::ClipLibrary;
    fn current(h: &Handle, id: i32, layer: LayerId) -> String {
        h.on(id, |r, k, _| {
            r.anims[k]
                .as_ref()
                .and_then(|a| a.player.layer(layer))
                .map(|l| String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase())
                .unwrap_or_default()
        })
        .unwrap()
    }
    fn verify_wolf_and_return(g: &mut Gate, h: &Handle) {
        use vtm_game::services::actor::ActorDisciplines;
        let identity = |id| {
            h.on(id, |r, i, _| {
                let b = &r.world.things[i];
                (
                    b.model.clone(),
                    b.wielded.clone(),
                    r.anims[i].as_ref().unwrap().model.bones.len(),
                )
            })
            .unwrap()
        };
        let startup = g.startup;
        g.startup = false;
        for i in [HERO, g.team()] {
            let id = g.units[i].id;
            let old = identity(id);
            let held = g.campaign.bag.clone();
            if i == HERO {
                g.units[i].wild_mut().wolf = true
            } else {
                g.units[i].hostile_mut().used.push(discipline::Gift::Shape);
            }
            g.stage_casts(h);
            assert!(h.is_shape_shifted(id), "Wolf model did not start for {id}");
            let form = identity(id);
            assert!(
                form.0
                    .as_ref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(b"Wolf.nod")),
                "{form:?}"
            );
            assert!(g.strike_motion(h, i, Attack::Strike).is_some());
            let file = current(h, id, LayerId::Action);
            assert!(file.contains("wolf"), "Wrong wolf attack {file}");
            g.stage_casts(h);
            assert_eq!(identity(id), form);
            if i == HERO {
                g.units[i].wild_mut().wolf = false
            } else {
                g.units[i].hostile_mut().used.pop();
            }
            g.stage_casts(h);
            assert!(!h.is_shape_shifted(id));
            assert_eq!(identity(id), old);
            assert_eq!(g.campaign.bag, held);
        }
        g.startup = startup;
    }

    #[test]
    #[ignore = "Load actual monastery motion sets from the VTM_DATA test copy"]
    fn installed_monastery_actions_and_all_hidden_starts() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut entries = 0;
        let mut suppressed = 0;
        for n in [29, 30, 31, 80, 81, 82, 83, 99, 100, 101] {
            let (_, level, scene) = chronicle::location(n);
            let mut install = Install::open(std::path::Path::new(&root)).unwrap();
            let world = install
                .chronicle_location(
                    format!("{level}.nil").as_bytes(),
                    Some(format!("{scene}.nsd").as_bytes()),
                    0,
                    b"christof",
                )
                .unwrap();
            let mut r = game::rehearsal(&install, world);
            let media = Install::open(std::path::Path::new(&root)).unwrap();
            let mut clips = ClipLibrary::new(InstallClips::new(media.fs, media.res));
            let mut rand = SharedRand::new(67);
            game::level_start_motions(&install, &mut r, &mut clips, &mut rand, false);
            let mut c = Campaign::default();
            c.journey.room = prague::Room::Place(n);
            // The vault's vipers only spawn after taking the heart.
            c.journey.story.heart.found = n == 83;
            let mut g = Gate::new(1, c, None);
            g.prepare(&mut r, &install);
            println!("{n} residents {}", g.units.len());
            assert!(g.units.len() > 1, "{scene}");
            let h = Handle(crate::live::Live::new(Default::default()));
            {
                let mut s = h.st();
                s.install = Some(install);
                s.running = Some(r);
                s.clips = Some(clips);
                s.rand = Some(rand);
            }
            let dice = g.rng;
            let who = g.hero().id;
            if n == 29 {
                verify_wolf_and_return(&mut g, &h);
            }
            for d in [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)] {
                assert!(g.defense_motion(&h, 0, d).is_some());
                println!("{d:?} {}", current(&h, who, LayerId::Action));
            }
            for k in [Attack::Kick, Attack::Sweep, Attack::Strike] {
                assert!(g.strike_motion(&h, 0, k).is_some());
                println!("{k:?} {}", current(&h, who, LayerId::Action));
            }
            for i in g.team()..g.units.len() {
                let u = &g.units[i];
                let key = u.key;
                let id = u.id;
                let at = u.at;
                let name = u.name();
                let (t, hidden) = h
                    .on(id, |r, k, _| {
                        (r.world.things[k].tmpl.clone(), hidden_pose(r, k))
                    })
                    .unwrap();
                if u.dormant() {
                    let mask = u.start_hidden;
                    let invisible = h
                        .on(id, |r, k, _| {
                            assert_ne!(r.world.things[k].actor_flags & mask, 0);
                            crate::scene3d::model_suppressed(r, k)
                        })
                        .unwrap();
                    suppressed += usize::from(invisible);
                    assert_eq!(invisible, t == "cappadocian_buried");
                    println!(
                        "{scene} {key} {t} starts {} hidden={hidden}",
                        current(&h, id, LayerId::Action)
                    );
                    assert!(hidden);
                    // A lost pose must not lose the wake trigger.
                    if key == 219 && n == 30 {
                        h.on(id, |r, k, _| stop_pose(r, k));
                    }
                    g.engage_group(&h, g.hero().at, &[i], true);
                    assert!(!g.units[i].dormant());
                    h.on(id, |r, k, _| {
                        assert_eq!(r.world.things[k].actor_flags & mask, 0);
                        assert!(!crate::scene3d::model_suppressed(r, k));
                        // Simulate the script table being rebuilt on the next frame.
                        r.scene.script_things.clear();
                        g.style(r, g.hero().key);
                        assert!(!crate::scene3d::model_suppressed(r, k));
                    });
                    let entry = current(&h, id, LayerId::Action);
                    println!("  {entry} {}ms", g.waking.0);
                    assert!(
                        !entry.is_empty() && !h.on(id, |r, k, _| hidden_pose(r, k)).unwrap(),
                        "{scene} {key} {entry}"
                    );
                    if n < 32 {
                        assert!(entry.contains("getup") || entry.contains("climb"));
                    }
                    let ms = g.waking.0;
                    assert!((101..=pace::RISE).contains(&ms) && !g.ready());
                    g.advance(&h, ms - 1);
                    assert_eq!(g.units[i].at, at);
                    assert!(!g.ready());
                    g.advance(&h, 1);
                    assert!(g.ready());
                    g.release_poses(&h, 60_000);
                    assert!(current(&h, id, LayerId::Action).is_empty());
                    assert!(!current(&h, id, LayerId::Base).is_empty());
                    g.wake_actor(&h, i);
                    assert!(g.waking.1.is_empty());
                    entries += 1;
                }
                if n > 31 {
                    continue;
                }
                let k = if matches!(g.units[i].kind, Kind::Resident(Resident::BoneBow)) {
                    Attack::Shot
                } else {
                    Attack::Strike
                };
                let played = g.strike_motion(&h, i, k);
                let file = current(&h, id, LayerId::Action);
                println!("{key} {t} {name} {k:?} {file} {played:?}");
                assert!(played.is_some_and(|ms| ms > 0), "{name} {key}");
            }
            assert_eq!(g.rng, dice);
        }
        assert_eq!(entries, 106);
        assert_eq!(suppressed, 9);
    }
}
