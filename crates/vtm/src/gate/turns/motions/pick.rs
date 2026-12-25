//! Tactical clips use the actor's current set, including transformations.
//! Select by authored motion identity. Never play arbitrary numbered script poses.
use super::*;
use vtm_formats::nms::{MotionEntry, MotionSet};
use vtm_game::anim::{clip::Clip, player::ClipOptions};

/// Presentation history belongs to an actor and follows it through a focus swap.
/// Kept out of both the save format and the action random stream.
#[derive(Default)]
pub(in crate::gate) struct Repertoire {
    count: std::cell::Cell<u32>,
    last: std::cell::RefCell<Vec<u8>>,
}

impl Repertoire {
    pub(super) fn turn(&self) -> u32 {
        self.count.get()
    }
    fn remember(&self, file: &[u8]) {
        self.count.set(self.count.get().wrapping_add(1));
        self.last.replace(file.to_vec());
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Style {
    Once,
    Strike,
    Emphasis,
    Hold,
    Remains,
}

fn entries<'a>(set: &'a MotionSet, words: &[&str], style: Style) -> Vec<&'a MotionEntry> {
    let mut list = Vec::<&MotionEntry>::new();
    for &w in words {
        let Some(key) = body_key(w) else { continue };
        let first = list.len();
        for entry in set.entries.iter().filter(|e| !e.head && e.id == key) {
            if list
                .iter()
                .any(|e| e.animation.eq_ignore_ascii_case(&entry.animation))
            {
                continue;
            }
            // A special punch is a kick. Do not silently substitute one for
            // an explicit punch. Other attack families may rotate their finishers.
            // A duplicate throw under claw would otherwise double the toss rate.
            if w == "claw" && entry.animation.eq_ignore_ascii_case(b"vozhd_toss.nad") {
                continue;
            }
            if w == "punch"
                && !entry.animation.eq_ignore_ascii_case(b"golemsmash.nad")
                && entry.flags.has("special")
                && style != Style::Emphasis
                && list.len() > first
            {
                continue;
            }
            list.push(entry);
        }
        if first != list.len() && style == Style::Emphasis {
            list[first..].sort_by_key(|e| !e.flags.has("special"));
        }
    }
    list
}

fn start(
    h: &Handle,
    id: i32,
    words: &[&str],
    style: Style,
    history: Option<&Repertoire>,
    offset: u32,
) -> Option<u32> {
    if words.is_empty() {
        return None;
    }
    let mut st = h.st();
    let st = &mut *st;
    let r = st.running.as_mut()?;
    let clips = st.clips.as_mut()?;
    let mut rng = st.rand.clone()?;
    let i = r.index_of(id)?;
    let an = r.anims.get_mut(i)?.as_mut()?;
    let set = an.set.clone()?;
    let mut list = entries(&set, words, style);
    if let Some(first) = list.first()
        && let Some(seq) = history
        && style == Style::Strike
    {
        let key = first.id;
        let n = list.iter().take_while(|e| e.id == key).count();
        let k = offset.wrapping_add(seq.turn()) as usize % n;
        list[..n].rotate_left(k);
        if n > 1 && list[0].clip_name().eq_ignore_ascii_case(&seq.last.borrow()) {
            list[..n].rotate_left(1);
        }
    }
    for entry in list {
        let Ok(clip) = clips.get(&entry.clip_name()) else {
            continue;
        };
        if !clip.duration().is_finite() || clip.duration() <= 0. {
            continue;
        }
        let mut opts = ClipOptions::from_motion_flags(entry.flags) | ClipOptions::NOLOOP;
        // A looped grapple or an end-paused script would otherwise pin the
        // character in place after the turn. Only corpses hold indefinitely.
        opts.0 &= !(ClipOptions::ENDPAUSE.0 | ClipOptions::FIDGET.0 | ClipOptions::VARIABLE.0);
        if matches!(style, Style::Hold | Style::Remains) {
            opts = opts | ClipOptions::ENDPAUSE;
        }
        if style == Style::Remains {
            opts = opts | ClipOptions::START_ON_LAST | ClipOptions::NOFADEIN;
        }
        let fps = if matches!(style, Style::Strike | Style::Emphasis) {
            // Keep the tagged contact within the existing resolution window.
            (contact(&clip) / 0.55).max(30.)
        } else {
            30.
        };
        an.player.set_frozen(false);
        an.player
            .start(LayerId::Action, clip.clone(), fps, opts, &mut rng);
        if let Some(seq) = history {
            seq.remember(&clip.name);
        }
        crate::game::head_follow_body(r, clips, i, entry.id, &mut rng);
        return Some((1000. * clip.duration() / fps) as u32);
    }
    None
}

fn contact(clip: &Clip) -> f32 {
    clip.tags()
        .iter()
        .find(|t| matches!(t.kind, 4 | 5) && t.frame > 0. && t.frame <= clip.duration())
        .map_or(clip.duration() * 0.5, |t| t.frame)
}

pub(in crate::gate) fn impact(h: &Handle, id: i32) -> Option<u32> {
    h.on(id, |r, i, _| {
        let l = r.anims[i].as_ref()?.player.layer(LayerId::Action)?;
        Some(
            ((contact(&l.clip) * 1000. / l.speed) as u32)
                .clamp(*pace::CONTACT.start(), *pace::CONTACT.end()),
        )
    })?
}

pub(in crate::gate) fn cue(h: &Handle, id: i32, words: &[&str]) -> Option<u32> {
    start(h, id, words, Style::Once, None, 0)
}

pub(super) fn strike(
    h: &Handle,
    u: &Unit,
    words: &[&str],
    emphasis: bool,
    offset: u32,
) -> Option<u32> {
    let style = if emphasis {
        Style::Emphasis
    } else {
        Style::Strike
    };
    start(h, u.id, words, style, Some(&u.repertoire), offset)
}

pub(in crate::gate) fn death(h: &Handle, id: i32, words: &[&str], restore: bool) -> Option<u32> {
    start(
        h,
        id,
        words,
        if restore { Style::Remains } else { Style::Hold },
        None,
        0,
    )
}
