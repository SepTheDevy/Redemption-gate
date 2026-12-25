//! Short actor-specific lines from the local language pack. A higher
//! priority event can replace a pending effort, never story speech.
use super::*;
use vtm_formats::ent::foley;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::gate) enum Line {
    Swing,
    Pain,
    Alert,
    Order,
    Fed,
    Fallen,
    Kill,
}

impl Line {
    fn events(self) -> &'static [&'static str] {
        match self {
            Self::Alert => &["vox_alert", "vox_attackmodeok", "vox_attack"],
            Self::Order => &["vox_attackmodeok", "vox_alert", "vox_taunt", "vox_attack"],
            Self::Swing => &["vox_attack"],
            Self::Pain => &["vox_damage", "vox_damage_lethal"],
            Self::Fallen => &["vox_death", "vox_death_lethal"],
            // There is no generic kill event in the seven player sets.
            Self::Kill => &["vox_taunt", "vox_attackmodeok", "vox_attack"],
            Self::Fed => &["vox_endfeed", "detach"],
        }
    }
}

fn file(u: &Unit, modern: bool, h: &Handle) -> Option<Vec<u8>> {
    let name = match u.person {
        Some(Person::Christof) if !u.f.vampire => "playerchristofhuman",
        Some(Person::Christof) => "playerchristof",
        Some(Person::Wilhem) if modern => "playerwilhemmd",
        Some(Person::Wilhem) => "playerwilhem",
        Some(Person::Serena) => "playerserena",
        Some(Person::Erik) => "playererik",
        Some(Person::Lily) => "playerlily",
        Some(Person::Pink) => "playerpink",
        Some(Person::Samuel) => "playersamuel",
        None => return h.thing_foley_file(u.id),
    };
    Some(format!("{name}.nag").into_bytes())
}

#[derive(Default)]
pub(in crate::gate) struct Voices {
    pending: Option<(i32, Line, u64)>,
    current: Option<u64>,
    next: u64,
    speech: u64,
    serial: u32,
    previous: std::collections::BTreeMap<i32, String>,
}

impl Voices {
    pub(in crate::gate) fn ask(&mut self, u: &Unit, line: Line) {
        if u.unseen() && u.person.is_none() || u.wolf_form() && u.person.is_some() {
            return;
        }
        if self.pending.is_none_or(|(_, old, _)| line > old) {
            self.pending = Some((u.id, line, 0));
        }
    }

    fn choose(
        &self,
        h: &Handle,
        sys: &mut SoundSystem,
        u: &Unit,
        line: Line,
        modern: bool,
        seed: u64,
    ) -> Option<(String, bool)> {
        let name = file(u, modern, h)?;
        let bank = h.foley_set(&name)?;
        for word in line.events() {
            let Some(ev) = foley::event_of(word.as_bytes()) else {
                continue;
            };
            let mut list = bank
                .entries_of(ev)
                .filter_map(|e| {
                    let s = std::str::from_utf8(&e.sound).ok()?;
                    (!s.is_empty() && sys.has_sound(s)).then_some(s)
                })
                .collect::<Vec<_>>();
            if list.is_empty() {
                continue;
            }
            // Most taunt banks also have hisses. Prefer the actual lines.
            if matches!(line, Line::Kill | Line::Fed | Line::Order)
                && list.iter().any(|n| n.contains("_0_"))
            {
                list.retain(|n| n.contains("_0_"));
            }
            if let Some(old) = self.previous.get(&u.id) {
                list.retain(|n| !n.eq_ignore_ascii_case(old));
            }
            if list.is_empty() {
                continue;
            }
            let i = seed
                .wrapping_add(self.serial as u64)
                .wrapping_add(u.key as u64) as usize
                % list.len();
            let pick = list[i];
            return Some((pick.to_owned(), pick.contains("_0_")));
        }
        None
    }
}

impl Gate {
    pub(super) fn stage_voices(
        &mut self,
        h: &Handle,
        sys: &mut SoundSystem,
        events: &mut EventLog,
        t: u64,
    ) {
        let now = h.run(|r, _| r.scene.game_ms).unwrap_or_default();
        let quiet = self.cinematic() || self.startup || self.reload.is_some() || self.exit;
        let silence = self.silence();
        let v = &mut self.sound.voices;
        if quiet {
            if let Some(id) = v.current.take() {
                sys.stop_instance(events, t, id);
            }
            v.pending = None;
            v.next = now + 400;
            return;
        }
        let Some((id, line, queued)) = v.pending.take() else {
            return;
        };
        if let Some(inst) = v.current
            && !sys.instance_playing(inst)
        {
            v.current = None;
        }
        if now < v.next || v.current.is_some() {
            // Hold a finisher briefly for the strike sound. Let late barks go.
            if matches!(line, Line::Kill | Line::Fed | Line::Fallen)
                && (queued == 0 || now < queued + 1350)
            {
                v.pending = Some((id, line, if queued == 0 { now.max(1) } else { queued }));
            }
            return;
        }
        let Some(u) = self.units.iter().find(|u| u.id == id) else {
            return;
        };
        let d = distance(self.units[HERO].at, u.at);
        if d > 20. * METRE
            || (silence && d <= 7. * METRE)
            || (!u.alive() && line != Line::Fallen)
            || h.spoken_line_refuses(id)
        {
            return;
        }
        let modern = self.campaign.journey.story.legacy.is_some();
        let Some((name, spoken)) = v.choose(h, sys, u, line, modern, self.campaign.loot_seed)
        else {
            return;
        };
        if spoken && now < v.speech && !matches!(line, Line::Fed | Line::Fallen) {
            return;
        }
        let gain = match (spoken, u.person.is_some()) {
            (true, true) => 0.78,
            (true, false) => 0.58,
            (false, true) => 0.37,
            (false, false) => 0.25,
        };
        let Some(inst) = sys.combat_voice(events, t, &name, gain, u.at) else {
            return;
        };
        let duration = sys.sample_duration_ms(&name).unwrap_or(750);
        v.current = Some(inst);
        v.next = now + duration + if spoken { 950 } else { 620 };
        if spoken {
            v.speech = now + 5400;
        }
        v.serial = v.serial.wrapping_add(1);
        h.start_spoken_line(id, duration);
        h.start_lips(
            id,
            // The frame already holds the shared sound manager. Reuse it for
            // the lip track instead of borrowing the same RefCell twice.
            sys.lip_track(&name, false),
            crate::live::conv::SAMPLE_VOICE,
            Some(inst),
            duration,
        );
        if self.sound.trace {
            println!(
                "Combat voice {} {line:?} {name} {duration}ms at {now}",
                u.name()
            );
        }
        v.previous.insert(id, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::GameData,
        gate::performance_check::{company, rehearsal},
        sound::BUS_RATE,
    };
    #[test]
    #[ignore = "uses the local game archives"]
    fn combat_voice_banks_and_mix() {
        let path = std::env::var_os("VTM_DATA").unwrap();
        let data = GameData::open(std::path::Path::new(&path), None);
        let shared = std::rc::Rc::new(std::cell::RefCell::new(SoundSystem::new(
            data,
            Default::default(),
            None,
            None,
        )));
        let mut sys = shared.borrow_mut();
        let mut log = EventLog::default();
        let mut t = 10000;
        for modern in [false, true] {
            let (mut g, h) = company(modern);
            *h.0.sound.borrow_mut() = Some(shared.clone());
            g.startup = false;
            let at = g.hero().at;
            for i in 0..g.team() {
                g.units[i].at = at;
                let id = g.units[i].id;
                for line in [
                    Line::Alert,
                    Line::Pain,
                    Line::Swing,
                    Line::Fallen,
                    Line::Kill,
                ] {
                    let Some((name, _)) =
                        g.sound
                            .voices
                            .choose(&h, &mut sys, &g.units[i], line, modern, 0)
                    else {
                        panic!("no {line:?} for {} {modern}", g.units[i].name())
                    };
                    assert!(sys.sample_duration_ms(&name).is_some_and(|d| d > 0));
                }
                h.run(|r, _| r.scene.game_ms = t);
                h.st().game_ms = t as i64;
                g.sound.voices.ask(&g.units[i], Line::Swing);
                g.sound.voices.ask(&g.units[i], Line::Kill);
                g.stage_voices(&h, &mut sys, &mut log, t);
                let v = &mut g.sound.voices;
                let inst = v.current.expect("positioned sample");
                assert!(sys.instance_playing(inst));
                let line = &v.previous[&id];
                let pcm = sys.mixer().lock().unwrap().render(BUS_RATE as usize * 3);
                let peak = pcm.iter().map(|x| x.unsigned_abs()).max().unwrap();
                println!("Line {} {line} peak {peak}", g.units[i].name());
                assert!(line.contains("_0_") && (20..32767).contains(&peak));
                if i != 0 {
                    let other = v
                        .choose(&h, &mut sys, &g.units[i], Line::Kill, modern, 0)
                        .unwrap();
                    assert_ne!(&other.0, line);
                }
                v.ask(&g.units[i], Line::Pain);
                g.stage_voices(&h, &mut sys, &mut log, t);
                assert_eq!(g.sound.voices.serial, i as u32 + 1);
                g.startup = true;
                g.stage_voices(&h, &mut sys, &mut log, t);
                assert!(g.sound.voices.current.is_none());
                g.startup = false;
                t += 10000;
            }
            g.units[0].f.vampire = true;
            let (sample, spoken) = g
                .sound
                .voices
                .choose(&h, &mut sys, g.hero(), Line::Kill, modern, 0)
                .unwrap();
            assert!(spoken && sample.to_lowercase().contains("christof"));
        }
        let mut c = Campaign::default();
        c.floor = 3;
        let (g, h) = rehearsal(c);
        let boss = g.units.iter().find(|u| u.kind == Kind::Ahzra).unwrap();
        let f = file(boss, false, &h);
        let line = g
            .sound
            .voices
            .choose(&h, &mut sys, boss, Line::Alert, false, 0);
        println!(
            "Line Ahzra {:?} {line:?}",
            f.map(|b| String::from_utf8_lossy(&b).to_string())
        );
        assert!(line.is_some());
        assert!(h.foley_set(b"missing_voices.nag").is_none());
    }
}
