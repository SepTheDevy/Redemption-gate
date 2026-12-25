//! The numbered throw identities are an attacker/victim pair. Numbered
//! specials, in contrast, include conversations, entrances and cutscenes.
use super::*;

/// A shuffled offset per campaign/actor. A four-beat interval keeps
/// the larger animation from replacing the monster's normal repertoire.
pub(super) fn opening(h: &Handle, u: &Unit, k: Attack, seed: u32) -> Option<&'static str> {
    if k.ranged() || matches!(k, Attack::Stake | Attack::Feed(_)) {
        return None;
    }
    let turn = u.repertoire.turn().wrapping_add(seed);
    let at = turn % 4;
    let alternate = !turn.is_multiple_of(2);
    let rare = at == 0;
    let key = match u.kind {
        Kind::Ahzra => match k {
            Attack::Bite => "claw",
            Attack::Clinch => "punch",
            _ if rare => "throwspell",
            _ if alternate => "claw",
            _ => "punch",
        },
        Kind::WarGhoul => {
            if rare {
                "throw2"
            } else if alternate {
                "claw"
            } else {
                "punch"
            }
        }
        Kind::Szlachta => {
            if alternate {
                "claw"
            } else {
                "punch"
            }
        }
        Kind::Resident(Resident::Vozhd) => match at {
            0 => "throw2",
            2 => "throw1",
            _ => "claw",
        },
        Kind::Resident(Resident::Vukodlak) => match at {
            0 => "clawspecial",
            2 if turn % 8 == 2 => "handsspell",
            2 => "throwspell",
            _ => "claw",
        },
        Kind::Resident(Resident::Zulo) => match at {
            0 => "throw4",
            2 => "spell",
            _ => "claw",
        },
        Kind::Resident(Resident::Alligator) if rare => "throw3",
        Kind::Resident(Resident::Virstania) if rare => "throwspell",
        Kind::Resident(Resident::Virstania) => "polethrust",
        Kind::Resident(
            Resident::Ardan
            | Resident::Magus
            | Resident::Underprince
            | Resident::Regent
            | Resident::Etrius
            | Resident::Lucretia
            | Resident::ModernOrsi,
        ) if rare => "throwspell",
        _ => {
            // These rigs occur under more than one encounter role. Detect
            // them by the active set, never by a slot or the current map.
            return h.on(u.id, |r, i, _| {
                let name = r.world.things[i].motion_set.as_deref()?;
                let is = |key: &[u8]| name.eq_ignore_ascii_case(key);
                if is(b"golem.nms") {
                    return Some(if rare { "throw2" } else { "punch" });
                }
                if rare
                    && (is(b"wraith.nms")
                        || is(b"wraith_arise.nms")
                        || is(b"wraith_entombed.nms")
                        || is(b"darkhunter.nms")
                        || is(b"vaclav.nms")
                        || is(b"fatherleopold.nms"))
                {
                    return Some("spell");
                }
                if is(b"gio_chainsaw.nms") {
                    return Some("chainsaw");
                }
                if is(b"gio_chaingun.nms") && k != Attack::Punch {
                    return Some("chaingun");
                }
                if is(b"leoworker.nms") && alternate {
                    return Some("toss");
                }
                if rare && (is(b"cappadocianfemale.nms") || is(b"setitemale.nms")) {
                    return Some("claw");
                }
                if rare && (is(b"cappadocian2.nms") || is(b"cappadocian2_buried.nms")) {
                    return Some("spitspell");
                }
                None
            })?;
        }
    };
    Some(key)
}

/// Join an authored throw only when the normal attack connected. Use the
/// same normalized frame and remaining time even for different skeletons.
/// This writes no map position, damage, status, action or movement points.
pub(in crate::gate) fn caught(h: &Handle, source: &Unit, victim: &Unit) -> bool {
    if !source.alive() || !victim.alive() {
        return false;
    }
    let Some((reaction, fraction, seconds)) = h
        .on(source.id, |r, i, _| {
            let a = r.anims[i].as_ref()?;
            let layer = a.player.layer(LayerId::Action)?;
            let set = a.set.as_ref()?;
            let (_, react) = [
                ("throw1", "thrown1"),
                ("throw2", "thrown2"),
                ("throw3", "thrown3"),
                ("throw4", "thrown4"),
            ]
            .into_iter()
            .find(|(key, _)| {
                body_key(key).is_some_and(|id| {
                    set.run(id, false)
                        .iter()
                        .any(|e| e.clip_name().eq_ignore_ascii_case(&layer.clip.name))
                })
            })?;
            Some((
                react,
                layer.frame / layer.clip.duration(),
                layer.clip.duration() / layer.speed,
            ))
        })
        .flatten()
    else {
        return false;
    };
    if cue(h, victim.id, &[reaction]).is_none() {
        return false;
    }
    h.on(victim.id, |r, i, _| {
        if let Some(l) = r.anims[i]
            .as_mut()
            .and_then(|a| a.player.layer_mut(LayerId::Action))
        {
            l.frame = fraction.clamp(0., 1.) * l.clip.duration();
            l.speed = l.clip.duration() / seconds.clamp(0.35, 2.4);
            r.scene.action_gear.insert(i, (l.clip.name.clone(), None));
        }
    });
    true
}
