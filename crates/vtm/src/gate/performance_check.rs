//! Exercise the real campaign rigs without requiring archive data in CI.
use super::*;
use crate::game::{self, InstallClips, SharedRand};
use std::collections::BTreeSet;
use vtm_game::anim::{
    clip::{ClipLibrary, load_model, load_motion_set},
    pose::clip_pose,
};

fn installed() -> (Install, ClipLibrary<InstallClips>) {
    let path = std::env::var_os("VTM_DATA").unwrap();
    let data = std::path::Path::new(&path);
    let source = Install::open(data).unwrap();
    (
        Install::open(data).unwrap(),
        ClipLibrary::new(InstallClips::new(source.fs, source.res)),
    )
}

#[test]
#[ignore = "uses the local game archives"]
fn campaign_motion_inventory() {
    let (mut install, mut clips) = installed();
    let mut rigs = BTreeSet::new();
    let mut entries = 0;
    let (mut lab, h) = rehearsal(Campaign::default());
    let dice = lab.rng;
    let mut failed = BTreeSet::new();
    let mut paired = BTreeSet::new();
    let mut valid = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let mut count = 0;
    for i in (0..115).filter(|&i| chronicle::population(i) > 0) {
        let (level, src) = chronicle::scene(i);
        let mut world = install
            .chronicle_location(
                level.as_bytes(),
                (!src.is_empty()).then_some(src.as_bytes()),
                0,
                b"christof",
            )
            .unwrap();
        let mut c = Campaign::default();
        c.journey.room = prague::Room::Place(i);
        if i == 59 {
            c.journey.story.chantry.erik = true;
            c.recruit_erik();
            c.journey.story.hex.erik = c.party.others.pop().map(Box::new);
        }
        c.journey.story.factory.met = i == 114;
        c.journey.story.cathedral.help = i == 106;
        c.journey.story.cathedral.zulo = i == 106;
        c.journey.story.sewer.lake = i == 101;
        c.journey.story.cathedral.duel = i == 107;
        let g = Gate::new(1, c, None);
        assert!(g.stage_company(&install, &mut world), "staging {i}");
        for (k, t) in world.things.iter().enumerate() {
            if chronicle::occupant(i, k).is_none() {
                continue;
            }
            count += 1;
            let (Some(file), Some(motions)) = (&t.model, &t.motion_set) else {
                panic!("Missing staged actor {i}:{k} {}", t.tmpl);
            };
            if !rigs.insert((file.clone(), motions.clone())) {
                continue;
            }
            let model = load_model(&install.fs, &install.res, file).unwrap();
            let set = load_motion_set(&install.fs, &install.res, motions).unwrap();
            let mut keys = BTreeSet::new();
            for entry in &set.entries {
                if entry.head {
                    continue;
                }
                entries += 1;
                let name = entry.clip_name().to_ascii_lowercase();
                let Ok(clip) = clips.get(&name) else {
                    missing.insert(String::from_utf8_lossy(&name).to_string());
                    continue;
                };
                valid.insert(name);
                keys.insert(String::from_utf8_lossy(&entry.key).to_ascii_lowercase());
                let end = clip.duration();
                assert!(end.is_finite() && end >= 0.);
                for f in [0., end * 0.5, end] {
                    let _ = clip_pose(&clip.nad, f, model.bones.len());
                }
            }
            assert!(
                keys.iter().any(|k| k.starts_with("death")),
                "{} lacks a death clip",
                t.tmpl
            );
            let kind = chronicle::occupant(i, k).unwrap();
            let actor = &mut lab.units[1];
            let actor_id = actor.id;
            let name = String::from_utf8_lossy(motions).to_ascii_lowercase();
            actor.kind = kind;
            actor.role = Role::from_scene(kind, 0, &t.tmpl, t.class.as_deref().unwrap_or_default());
            actor.f = actor.role.fighter();
            // The real game swaps this swimmer for its land rig at the edge.
            if name == "alligator_swim.nms" {
                continue;
            }
            h.on(actor_id, |r, n, _| {
                let a = r.anims[n].as_mut().unwrap();
                a.model = std::rc::Rc::new(model);
                a.set = Some(std::rc::Rc::new(set));
                a.player.stop_action();
                r.world.things[n].motion_set = t.motion_set.clone();
                r.world.things[n].wielded = t.wielded.clone();
                r.world.things[n].start_weapon = t.start_weapon.clone();
            });
            let attack = match kind {
                Kind::Resident(r) if r.gunner().is_some() => {
                    r.gunner().unwrap().0.shot(FireMode::Single)
                }
                _ if matches!(actor.attack_weapon(), Weapon::Longbow | Weapon::Crossbow) => {
                    Attack::Shot
                }
                _ => Attack::Strike,
            };
            let mut shown = BTreeSet::new();
            for _ in 0..12 {
                if lab.strike_motion(&h, 1, attack).is_none() {
                    println!("RigFail {name} {kind:?} {attack:?}");
                    failed.insert(name.clone());
                    break;
                }
                shown.insert(current(&h, actor_id, LayerId::Action));
                let at = lab.hero().at;
                if turns::caught(&h, &lab.units[1], lab.hero()) {
                    let response = current(&h, lab.hero().id, LayerId::Action);
                    paired.insert(response.clone());
                    println!(
                        "Reaction {name} {} {response}",
                        current(&h, actor_id, LayerId::Action)
                    );
                    assert_eq!(at, lab.hero().at);
                }
            }
            let want = match name.as_str() {
                "vukodlak.nms" => 4,
                "warghoul.nms" | "vozhd.nms" | "zulo.nms" | "golem.nms" | "virstania.nms" => 3,
                "lucretia.nms"
                | "alligator.nms"
                | "underprince.nms"
                | "szlachtaboss.nms"
                | "tremere_red.nms"
                | "cappadocian2.nms"
                | "cappadocian2_buried.nms" => 2,
                _ => 1,
            };
            assert!(shown.len() >= want, "{name} {shown:?}");
            if name == "gio_chaingun.nms" {
                assert!(shown.contains("gioattackminigun.nad"));
            }
            println!(
                "Clips {name} {kind:?} {}",
                shown.into_iter().collect::<Vec<_>>().join(" ")
            );
            let _ = turns::play_first(
                &h,
                actor_id,
                &["spell", "throwspell", "handsspell", "spitspell"],
            );
            if name == "underprince.nms" {
                assert!(current(&h, actor_id, LayerId::Action).contains("discattack"));
            }
            println!(
                "Rig {} {} {}",
                String::from_utf8_lossy(file),
                String::from_utf8_lossy(motions),
                keys.into_iter().collect::<Vec<_>>().join(" ")
            );
        }
    }
    println!(
        "Coverage {count} actors, {} rigs, {entries} rows, {} distinct files, missing {missing:?}",
        rigs.len(),
        valid.len()
    );
    println!("Test paired {paired:?}");
    assert!(paired.len() >= 4);
    assert_eq!(lab.rng, dice);
    assert!(failed.is_empty(), "{failed:?}");
    assert!(rigs.len() >= 90 && valid.len() > 650 && count >= 1400);
    assert!(missing.iter().all(|n| matches!(
        n.as_str(),
        "underprincediscself.nad" | "underprincediscspew.nad"
    )));
}

pub(super) fn rehearsal(c: Campaign) -> (Gate, Handle) {
    session(Gate::new(1, c, None))
}
fn session(mut g: Gate) -> (Gate, Handle) {
    let (mut install, mut clips) = installed();
    let (level, src) = g.campaign.scene();
    let mut w = install
        .chronicle_location(
            level.as_bytes(),
            (!src.is_empty()).then_some(src.as_bytes()),
            0,
            b"christof",
        )
        .unwrap();
    assert!(g.stage_company(&install, &mut w));
    let mut r = game::rehearsal(&install, w);
    // Weapons in hand have ids of their own, so the count of things is no free id.
    let next_guid = r.world.start_ids(1).next;
    let mut rand = SharedRand::new(66);
    g.prepare(&mut r, &install);
    game::level_start_motions(&install, &mut r, &mut clips, &mut rand, false);
    let h = Handle(crate::live::Live::new(Default::default()));
    {
        let mut s = h.st();
        s.next_guid = next_guid;
        s.install = Some(install);
        s.running = Some(r);
        s.clips = Some(clips);
        s.rand = Some(rand);
    }
    g.settle_bodies(&h);
    (g, h)
}

use vtm_game::anim::player::LayerId;
pub(super) fn current(h: &Handle, id: i32, layer: LayerId) -> String {
    h.on(id, |r, i, _| {
        r.anims[i]
            .as_ref()
            .unwrap()
            .player
            .layer(layer)
            .map(|l| String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase())
            .unwrap_or_default()
    })
    .unwrap()
}

pub(super) fn company(modern: bool) -> (Gate, Handle) {
    let mut c = Campaign::default();
    c.journey.room = prague::Room::Place(if modern { 85 } else { 29 });
    c.party.others = party::Partner::cast(modern);
    rehearsal(c)
}

#[test]
#[ignore = "uses the local game archives"]
fn party_paces_and_equipped_poses() {
    for modern in [false, true] {
        let (mut g, h) = company(modern);
        let dice = g.rng;
        for i in 0..g.team() {
            let wanted = g.units[i].person.unwrap();
            g.focus_person(&h, wanted);
            assert_eq!(g.campaign.party.lead, wanted);
            let others: Vec<_> = g.units[1..g.team()]
                .iter()
                .map(|u| (u.id, current(&h, u.id, LayerId::Base)))
                .collect();
            let id = g.hero().id;
            let name = g.hero().name();
            let base = || current(&h, id, LayerId::Base);
            let r = if modern { Item::Pistol } else { Item::Bow };
            let b = &mut g.campaign.bag;
            for x in [r, Item::Sword] {
                b.add(x, 1);
                if !b.worn(x) {
                    assert!(b.equip(x))
                }
            }
            b.ranged = false;
            b.sheathed = false;
            g.refresh(&h);
            let armed = base();
            world::travel(&h, g.hero(), true);
            let quiet = base();
            world::travel(&h, g.hero(), false);
            let running = base();
            world::stand(&h, id);
            let prop = || {
                h.on(id, |r, i, _| {
                    crate::scene3d::action_weapon(r, i)
                        .unwrap_or(r.world.things[i].wielded.as_deref())
                        .map(str::to_owned)
                })
                .unwrap()
            };
            let attack = if modern {
                Gun::Pistol.shot(FireMode::Single)
            } else {
                Attack::Shot
            };
            assert!(g.strike_motion(&h, 0, attack).is_some());
            assert_eq!(prop().as_deref(), r.template());
            h.on(id, |r, i, _| {
                r.anims[i].as_mut().unwrap().player.stop_action()
            });
            assert_eq!(prop().as_deref(), Item::Sword.template());
            assert!(g.usable(Action::Plan(Plan::Swap)));
            g.act(&h, Action::Plan(Plan::Swap));
            assert_eq!(prop().as_deref(), r.template());
            let shot = base();
            g.act(&h, Action::Plan(Plan::Sheathe));
            for (other, clip) in others {
                assert_eq!(clip, current(&h, other, LayerId::Base));
            }
            let bare = base();
            println!("Gait {name} {armed} {quiet} {running} {shot} {bare}");
            assert!(
                quiet.contains("walk") && running.contains("run"),
                "{name} {quiet} {running}"
            );
            assert_ne!(armed, shot, "{name}");
            assert_ne!(armed, bare, "{name}");
            assert!(
                h.on(id, |r, k, _| r.world.things[k].wielded.is_none())
                    .unwrap()
            );
        }
        assert_eq!(g.rng, dice);
    }
}

#[test]
#[ignore = "uses the local game archives"]
fn mine_hide_uses_the_slow_gait() {
    let (mut g, h) = rehearsal(Campaign::default());
    let id = g.hero().id;
    let base = || current(&h, id, LayerId::Base);
    assert!(g.usable(Action::Plan(Plan::Hide)));
    g.act(&h, Action::Plan(Plan::Hide));
    assert!(g.rules.sneaking);
    world::travel(&h, g.hero(), g.rules.sneaking);
    assert!(base().contains("walk"), "{}", base());
    let f = &mut g.units[0].f;
    f.wounds = f.boxes(4);
    world::travel(&h, g.hero(), false);
    assert!(base().contains("limp"), "{}", base());
    world::stand(&h, id);
    assert!(base().contains("stand"), "{}", base());
}

#[test]
#[ignore = "uses the local game archives"]
fn swings_guards_and_feeding() {
    let (mut g, h) = company(false);
    let dice = g.rng;
    let a = g.hero().id;
    let b = g.units[1].id;
    let bag = &mut g.campaign.bag;
    bag.add(Item::Sword, 1);
    if !bag.worn(Item::Sword) {
        bag.equip(Item::Sword);
    }
    bag.ranged = false;
    bag.sheathed = false;
    g.refresh(&h);
    let pose = |id| current(&h, id, LayerId::Action);
    let mut previous = String::new();
    let mut attacks = BTreeSet::new();
    for _ in 0..12 {
        assert!(g.strike_motion(&h, 0, Attack::Strike).is_some());
        let this = pose(a);
        assert_ne!(previous, this);
        attacks.insert(this.clone());
        previous = this;
    }
    println!("Action swings {attacks:?}");
    assert_eq!(attacks.len(), 3);
    assert!(g.defense_motion(&h, 0, Defense::Parry(0)).is_some());
    let guard = pose(a);
    g.strike_motion(&h, 0, Attack::Kick).unwrap();
    assert!(pose(a).contains("kick"));
    for k in [Attack::Bite, Attack::Feed(1)] {
        g.strike_motion(&h, 0, k).unwrap();
        g.feeding_pose(&h, 0, 1, k, Some(1));
        println!("Action {guard} {k:?} {} {}", pose(a), pose(b));
        assert!(pose(b).contains("victim"));
    }
    // A counter or wound must own the layer, even on the last release frame.
    g.strike_motion(&h, 1, Attack::Strike).unwrap();
    let other = pose(b);
    g.bite_tick(&h, 40);
    assert_eq!(pose(b), other);
    assert!(pose(a).contains("release"));
    assert_eq!(g.rng, dice);
}

/// Two people in a bite: their clips, where they look and when the biter speaks.
/// The fight itself must not know of any of it.
#[test]
#[ignore = "uses the local game archives"]
fn a_bite_seizes_drinks_and_lets_go() {
    use acoustics::Line;
    use vtm_game::ai::AiWorld;
    let (mut g, h) = company(false);
    let (a, b) = (g.hero().id, g.units[1].id);
    let yaw = |id| h.on(id, |r, i, _| r.sim.things[i].yaw).unwrap();
    let same = |one: f64, other: f64| {
        let off = (one - other + 180.).rem_euclid(360.) - 180.;
        assert!(off.abs() < 0.2, "{one} {other}")
    };
    let pose = |id| current(&h, id, LayerId::Action);
    let shows = |id, name: &str| assert!(pose(id).contains(name), "{} {name}", pose(id));
    // The biter's clip is at its last picture, or it is over.
    let last = || {
        h.on(a, |r, i, _| {
            let player = &mut r.anims[i].as_mut().unwrap().player;
            let l = player.layer_mut(LayerId::Action).unwrap();
            l.frame = l.clip.duration() - 1.;
        })
        .unwrap()
    };
    let over = |id| {
        h.on(id, |r, i, _| {
            r.anims[i].as_mut().unwrap().player.stop_action()
        })
        .unwrap()
    };
    let fight = |g: &Gate| {
        let units = (g.units.iter()).map(|u| (u.at, u.f.wounds, &u.condition));
        serde_json::to_string(&units.collect::<Vec<_>>()).unwrap()
    };
    let (before, dice) = (fight(&g), g.rng);
    let set = || {
        h.set_yaw(a, 20.);
        h.set_yaw(b, 200.);
    };
    let run = |g: &mut Gate, n: usize| (0..n).for_each(|_| g.bite_tick(&h, 40));

    set();
    g.strike_motion(&h, 0, Attack::Feed(2)).unwrap();
    assert!(g.bites_aloud(&h, 0, Attack::Feed(2)));
    g.feeding_pose(&h, 0, 1, Attack::Feed(2), Some(2));
    shows(a, "feederembrace");
    shows(b, "victimembrace");
    same(yaw(b), 200.);
    run(&mut g, 1);
    let begun = yaw(b);
    assert!((begun - 200.).abs() > 1. && (begun - 20.).abs() > 1.);
    run(&mut g, 9);
    same(yaw(b), yaw(a));
    last();
    run(&mut g, 1);
    shows(a, "feedersuck");
    shows(b, "victimsuck");
    assert_eq!(g.sound.voices.waits(), None);
    last();
    run(&mut g, 1);
    shows(a, "feederrelease");
    shows(b, "victimrelease");
    same(yaw(b), yaw(a));
    assert_eq!(g.sound.voices.waits(), Some(Line::Fed));
    // The bitten strikes back while the biter still lets go.
    g.strike_motion(&h, 1, Attack::Strike).unwrap();
    assert!(!g.bites_aloud(&h, 1, Attack::Bite));
    let own = pose(b);
    run(&mut g, 10);
    assert_eq!(pose(b), own);
    shows(a, "feederrelease");
    same(yaw(b), 200.);
    over(a);
    run(&mut g, 1);
    assert!(g.bites.is_empty());

    // A bite to wound has no drink in it. Both let go by themselves.
    g.sound.voices = Default::default();
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Bite, Some(0));
    run(&mut g, 10);
    last();
    run(&mut g, 1);
    shows(a, "feederrelease");
    shows(b, "victimrelease");
    over(a);
    over(b);
    run(&mut g, 10);
    same(yaw(b), 200.);
    assert!(g.bites.is_empty() && g.sound.voices.waits().is_none());

    // Whoever walks off takes the bite apart, and nobody walks in its pose.
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Bite, Some(0));
    run(&mut g, 10);
    let place = g.units[0].at;
    g.units[0].at[0] += 30.;
    run(&mut g, 1);
    assert_eq!(pose(a), "");
    shows(b, "victimrelease");
    g.units[0].at = place;
    over(b);
    run(&mut g, 10);
    same(yaw(b), 200.);

    // The teeth meet nothing. The other one goes on with what they do.
    let own = pose(b);
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Bite, None);
    run(&mut g, 5);
    shows(a, "feedfail");
    assert_eq!(pose(b), own);
    same(yaw(b), 200.);

    // A scene begins in the middle of it.
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Bite, Some(0));
    run(&mut g, 2);
    g.reload = Some(Default::default());
    run(&mut g, 1);
    assert!(pose(a).is_empty() && pose(b).is_empty() && g.bites.is_empty());
    same(yaw(b), 200.);
    g.reload = None;
    assert_eq!((fight(&g), g.rng), (before, dice));

    // The bitten dies of it, falls out of the arms of the biter and lies that way.
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.units[1].f.wounds = g.units[1].f.health();
    assert!(!g.units[1].alive());
    aftermath::play(&h, b, aftermath::End::Drained, false);
    g.feeding_pose(&h, 0, 1, Attack::Bite, Some(0));
    shows(a, "feedervd");
    shows(b, "victimvd");
    g.settle_bites(&h);
    same(yaw(b), yaw(a));
    run(&mut g, 1);
    assert_eq!(g.sound.voices.waits(), Some(Line::Drained));

    // Somebody who only did their duty is another word.
    g.sound.voices = Default::default();
    g.units[1].kind = Kind::Resident(Resident::WatchBlade);
    g.strike_motion(&h, 0, Attack::Bite).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Bite, Some(0));
    g.settle_bites(&h);
    run(&mut g, 1);
    assert_eq!(g.sound.voices.waits(), Some(Line::Innocent));

    // So is the drink that leaves no room for more.
    g.sound.voices = Default::default();
    g.units[1].f.wounds = 0;
    let mut blood = vitae::Vitae::christof(true);
    blood.pool = blood.limits().0;
    g.campaign.journey.vitae = Some(blood);
    g.strike_motion(&h, 0, Attack::Feed(2)).unwrap();
    g.feeding_pose(&h, 0, 1, Attack::Feed(2), Some(2));
    for _ in 0..3 {
        run(&mut g, 10);
        last();
        run(&mut g, 1);
    }
    assert_eq!(g.sound.voices.waits(), Some(Line::Sated));
}

#[test]
#[ignore = "uses the local game archives"]
fn mine_boss_specials_keep_the_same_fight() {
    let mut c = Campaign::default();
    c.floor = 3;
    let (g, h) = rehearsal(c);
    let dice = g.rng;
    let who = g.units.iter().position(|u| u.kind == Kind::Ahzra).unwrap();
    let mut seen = BTreeSet::new();
    for _ in 0..8 {
        assert!(g.strike_motion(&h, who, Attack::Strike).is_some());
        seen.insert(current(&h, g.units[who].id, LayerId::Action));
    }
    println!("Test Ahzra {seen:?}");
    assert_eq!(seen.len(), 3);
    assert!(!seen.iter().any(|name| name.contains("intro")));
    assert_eq!(g.rng, dice);
}

#[test]
#[ignore = "uses a separate, local legacy party save"]
fn previous_bodies_and_bone_path() {
    use vitae::Power;
    let Some(dir) = std::env::var_os("VTM_FALLEN_FIXTURE").map(PathBuf::from) else {
        return;
    };
    for slot in ["manual-4.json", "autosave.json"] {
        let (c, q) = resume::read_slot(&dir.join(slot)).unwrap();
        let killed = c.level().defeated.clone();
        let mut game = Gate::new(1, c, None);
        game.saves = Some(dir.clone());
        game.resume = q;
        let (mut g, h) = session(game);
        h.open_rpg();
        h.refresh_sight();
        g.saves = None;
        assert!(g.campaign.valid());
        assert_eq!(g.campaign.level().defeated, killed);
        for &key in &killed {
            let at = g.campaign.journey.remains(key).unwrap().at;
            h.run(|r, _| {
                let a = r.anims[key].as_ref().unwrap();
                let l = a.player.layer(LayerId::Action).unwrap();
                println!(
                    "Fallen {slot} {key} {at:?} {:?} frame {}/{}",
                    String::from_utf8_lossy(&l.clip.name),
                    l.frame,
                    l.clip.duration()
                );
                assert!(l.frame >= l.clip.duration() - 1.);
                assert!(!r.gone[key]);
                assert!(r.scene.remains.contains_key(&key));
                assert_eq!(
                    r.sim.things[key].shape,
                    vtm_game::sim::walk::stub::ShapeKind::None
                );
            })
            .unwrap();
            assert!(!g.units.iter().any(|u| u.key == key && u.alive()));
        }
        let dice = g.rng;
        g.focus_person(&h, Person::Serena);
        assert_eq!(g.rng, dice);
        let at = g.campaign.journey.remains(402).unwrap().at;
        assert!(!g.map.sight(&h, g.hero().at, at));
        assert!(g.map.sight_of_body(&h, g.hero().at, at));
        let reason = g.blood_reason(Power::Hordes);
        println!(
            "Raise {slot} {:?} within {:?} visible {} reason {reason:?} blood {:?}",
            g.hero().at,
            g.nearby_dead(),
            g.visible_remains(&h),
            g.campaign.vitae().map(|v| v.pool)
        );
        assert!(reason.is_none());
        assert!(g.visible_remains(&h));
        let initial = g.campaign.vitae().unwrap().pool;
        for _ in 0..16 {
            g.blood_power(&h, Power::Hordes);
            if g.servants(Person::Serena) > 0 {
                break;
            }
        }
        println!("Raised {slot} {} {}", g.servants(Person::Serena), g.note);
        assert_eq!(g.campaign.vitae().unwrap().pool, initial - 1);
        assert!(g.servants(Person::Serena) > 0);
        let raised = *killed
            .iter()
            .find(|&&k| g.campaign.journey.remains(k).unwrap().raised)
            .unwrap();
        assert_eq!(g.campaign.level().defeated, killed);
        assert!(
            h.run(|r, _| !r.gone[raised] && !r.scene.remains.contains_key(&raised))
                .unwrap()
        );
        let rising_frame = || {
            h.run(|r, _| {
                r.anims[raised]
                    .as_ref()
                    .unwrap()
                    .player
                    .layer(LayerId::Action)
                    .map(|l| l.frame)
            })
            .unwrap()
        };
        if !g.rising.is_empty() {
            let from = rising_frame().unwrap();
            g.rise_step(&h, 475);
            assert!((rising_frame().unwrap() - from / 2.).abs() < 0.1);
            g.rise_step(&h, 475);
            assert!(g.rising.is_empty() && rising_frame().is_none());
        }
        let again = Campaign::decode(&serde_json::to_vec(&g.snapshot()).unwrap()).unwrap();
        let (saved, hh) = rehearsal(again);
        assert_eq!(saved.servants(Person::Serena), g.servants(Person::Serena));
        assert!(
            hh.run(|r, _| !r.gone[raised] && !r.scene.remains.contains_key(&raised))
                .unwrap()
        );
    }
}

#[test]
#[ignore = "uses the local game archives"]
fn mine_fallen_hold_and_return() {
    use vtm_game::anim::player::Ignore;
    let (mut g, h) = rehearsal(Campaign::default());
    let keys = g.units[1..].iter().map(|u| u.key).collect::<Vec<_>>();
    for u in &mut g.units[1..] {
        u.engaged = true;
        u.f.wounds = u.f.health();
        u.fall = aftermath::end(Attack::Head, Weapon::Sword, 3, false);
    }
    g.finish(&h);
    assert_eq!(g.campaign.level().defeated, keys);
    assert_eq!(g.campaign.level().fallen.len(), keys.len());
    let original = h
        .run(|r, _| {
            let mut clips = vec![];
            for &k in &keys {
                assert!(!r.gone[k]);
                assert_eq!(
                    r.sim.things[k].shape,
                    vtm_game::sim::walk::stub::ShapeKind::None
                );
                let d = &r.scene.remains[&k];
                assert!(!d.headless);
                let player = &mut r.anims[k].as_mut().unwrap().player;
                for _ in 0..300 {
                    player.update(1. / 30., &mut Ignore);
                }
                let l = player.layer(LayerId::Action).unwrap();
                assert!(l.finished && l.frame >= l.clip.duration() - 1.);
                clips.push((k, l.clip.name.clone(), r.world.things[k].position));
            }
            println!(
                "Aftermath {} on floor, {} pools",
                clips.len(),
                r.scene
                    .remains
                    .values()
                    .filter(|v| v.pool.is_some())
                    .count()
            );
            clips
        })
        .unwrap();
    let saved = Campaign::decode(&serde_json::to_vec(&g.snapshot()).unwrap()).unwrap();
    let (again, handle) = rehearsal(saved);
    assert_eq!(again.units.len(), 1);
    assert_eq!(again.campaign.level().defeated, keys);
    handle
        .run(|r, _| {
            for (k, name, at) in original {
                assert_eq!(r.world.things[k].position, at);
                assert!(!r.gone[k]);
                let p = &r.anims[k].as_ref().unwrap().player;
                let l = p.layer(LayerId::Action).unwrap();
                assert_eq!(l.clip.name, name);
                assert!(l.frame >= l.clip.duration() - 1.);
            }
        })
        .unwrap();
}

#[test]
#[ignore = "uses the local game archives"]
fn finishing_blow_and_buried_enemy() {
    for (n, key, end, cut) in [
        (38, 196, aftermath::End::Sever, true),
        (31, 183, aftermath::End::Staked, false),
        (21, 132, aftermath::End::Burst, false),
    ] {
        let mut c = Campaign::default();
        c.journey.room = prague::Room::Place(n);
        let (mut g, h) = rehearsal(c);
        let u = g
            .units
            .iter_mut()
            .find(|u| u.key == key)
            .expect("missing combatant");
        u.fall = end;
        u.f.wounds = u.f.health();
        let before = h.run(|r, _| r.world.things.len()).unwrap();
        let body = aftermath::lay(&h, u).unwrap();
        assert!(aftermath::lay(&h, u).is_none());
        let id = u.id;
        h.on(id, |r, i, install| {
            let parts = r.world.things[before..]
                .iter()
                .map(|t| t.tmpl.as_str())
                .collect::<Vec<_>>();
            println!(
                "Finish {n} {} {parts:?} {:?}",
                r.world.things[i].tmpl, r.scene.remains[&i].headless
            );
            assert_eq!(r.scene.remains[&i].headless, cut);
            assert_eq!(
                r.world.things[i].actor_flags & install.codex.actor_flag("STARTHIDDEN"),
                0
            );
            if cut {
                assert!(r.world.things[before..].iter().any(|t| {
                    t.model
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(b"nosferatu_head.nod"))
                }));
            } else if n == 21 {
                assert!(parts.iter().any(|t| t.starts_with("gib_4_")));
            }
        })
        .unwrap();
        g.campaign.level_mut().defeated.push(key);
        g.campaign.level_mut().fallen.push(body);
        let (_, hh) = rehearsal(g.campaign);
        hh.run(|r, _| {
            assert!(!r.gone[key]);
            assert_eq!(r.scene.remains[&key].headless, cut);
            assert!(
                r.anims[key]
                    .as_ref()
                    .unwrap()
                    .player
                    .layer(LayerId::Action)
                    .unwrap()
                    .frame
                    > 0.
            );
        })
        .unwrap();
    }
}

/// Lucretia's serpent falls to no blade. From the last blow on it writhes, and a saved game keeps it so.
#[test]
#[ignore = "uses the local game archives"]
fn the_beaten_serpent_writhes_while_the_heart_is_whole() {
    const SERPENT: usize = 161;
    let mut c = turns::before(prague::dialogue::Cue::HeartChoice).unwrap();
    c.level_mut().defeated.retain(|&k| k != SERPENT);
    c.level_mut().fallen.retain(|f| f.key != SERPENT);
    let (mut g, h) = rehearsal(c);
    let serpent = |h: &Handle| {
        let id = h.run(|r, _| r.guid(SERPENT)).unwrap();
        [LayerId::Action, LayerId::Base].map(|l| current(h, id, l))
    };
    let writhes = ["", "giantcobra_idlehurt.nad"].map(str::to_owned);
    let i = (g.units.iter()).position(|u| u.key == SERPENT).unwrap();
    Gate::cast_motion(&h, g.units[i].id, "stand", true);
    assert_eq!(serpent(&h), ["", "giantcobra_stand.nad"]);
    let u = &mut g.units[i];
    u.engaged = true;
    u.f.wounds = u.f.health();
    u.fall = aftermath::End::Burst;
    let before = h.run(|r, _| r.world.things.len()).unwrap();
    Gate::wound_cue(&h, &g.units[i], PopKind::Wound, &mut g.sound.voices);
    assert_eq!(serpent(&h), writhes);
    g.finish(&h);
    assert_eq!(serpent(&h), writhes);
    // It bleeds, but nothing is torn off.
    let new = h.run(|r, _| {
        let new = r.world.things[before..].iter();
        new.map(|t| t.tmpl.to_ascii_lowercase()).collect::<Vec<_>>()
    });
    assert_eq!(new.unwrap(), ["bloodpool"]);
    let floor = g.campaign.level();
    assert!(floor.defeated.contains(&SERPENT));
    assert!(floor.fallen.iter().any(|f| f.key == SERPENT));
    let saved = Campaign::decode(&serde_json::to_vec(&g.snapshot()).unwrap()).unwrap();
    assert_eq!(serpent(&rehearsal(saved).1), writhes);
    // One look at her before anybody asks for her heart.
    g.story.queued = g.campaign.journey.story.heart_entry(89);
    let mut waits = |ms: u32| {
        (0..ms / 50).for_each(|_| g.scene_tick(&h, 50, None));
        g.story.talk.is_none()
    };
    assert!(waits(2_500));
    assert_eq!(serpent(&h), writhes);
    assert!(!waits(500));
}

#[test]
fn finishing_blow_requires_a_valid_source() {
    use aftermath::{End::*, end};
    assert_eq!(end(Attack::Head, Weapon::Sword, 1, false), Sever);
    assert_eq!(end(Attack::Head, Weapon::Hammer, 1, false), Slow);
    assert_eq!(
        end(
            Attack::Called(Delivery::Bow, Location::Head, false),
            Weapon::Sword,
            3,
            false
        ),
        Quick
    );
    assert_eq!(end(Attack::Bite, Weapon::Bite, 4, false), Drained);
    assert_eq!(end(Attack::Stake, Weapon::Dagger, 2, true), Staked);
    assert_eq!(end(Attack::Grenade, Weapon::Sword, 4, false), Burst);
    for kind in [
        Resident::Hopper,
        Resident::Magus,
        Resident::Stalker,
        Resident::GioAuto,
    ] {
        assert!(mortis::body(Kind::Resident(kind)));
    }
    let mut c = Campaign::default();
    for (n, key) in [(59, 63), (107, 96)] {
        c.journey.room = prague::Room::Place(n);
        assert!(aftermath::scripted_exit(&c, key));
        assert!(!aftermath::scripted_exit(&c, key + 1));
    }
}
