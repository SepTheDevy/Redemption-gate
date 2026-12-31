//! Short actor-specific lines from the local language pack. A higher
//! priority event can replace a pending effort, never story speech.
use super::*;
use vtm_formats::ent::foley;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::gate) enum Line {
    /// Small words beside the fight. Everything else goes before them, see `remarks`.
    Follows,
    Stays,
    Gathers,
    Leads,
    Misfit,
    Laden,
    Broke,
    Dry,
    Swing,
    Pain,
    /// What hurt has a cry of its own: a shock, fire, holy water.
    Shocked,
    Burnt,
    Scalded,
    Alert,
    Order,
    Fed,
    /// A drink that left no room for more.
    Sated,
    Fallen,
    Kill,
    /// Somebody was bitten or drunk to death.
    Drained,
    /// The Beast. The original has a line for every step of it.
    Hungers,
    Stirs,
    Burns,
    Calms,
    Rages,
    /// Humanity rose or fell. These lines are in the game and wait for it.
    Gained,
    Shamed,
    /// Somebody who only defended himself was drunk to death. It says more than the plain
    /// word about lost Humanity.
    Innocent,
    Waning,
    Damned,
}

impl Line {
    fn events(self) -> &'static [&'static str] {
        match self {
            Self::Follows => &["vox_startfollow"],
            Self::Stays => &["vox_stopfollow"],
            Self::Gathers => &["vox_regroup"],
            Self::Leads => &["vox_newplayer"],
            Self::Misfit => &["vox_cannotwear"],
            Self::Laden => &["vox_inventoryfull"],
            Self::Broke => &["vox_cannotafford"],
            Self::Dry => &["vox_notenoughblood"],
            Self::Alert => &["vox_alert", "vox_attackmodeok", "vox_attack"],
            Self::Order => &["vox_attackmodeok", "vox_alert", "vox_taunt", "vox_attack"],
            Self::Swing => &["vox_attack"],
            Self::Pain => &["vox_damage", "vox_damage_lethal"],
            Self::Shocked => &["vox_damage_electric", "vox_damage"],
            Self::Burnt => &["vox_damage_fire", "vox_damage"],
            Self::Scalded => &["vox_damage_holy", "vox_damage"],
            Self::Fallen => &["vox_death", "vox_death_lethal"],
            // There is no generic kill event in the seven player sets.
            Self::Kill => &["vox_taunt", "vox_attackmodeok", "vox_attack"],
            Self::Fed => &["vox_endfeed", "detach"],
            // Christof has no such line.
            Self::Sated => &["vox_sated", "vox_endfeed", "detach"],
            Self::Drained => &[
                "vox_endfeedkill",
                "vox_taunt",
                "vox_attackmodeok",
                "vox_attack",
            ],
            Self::Hungers => &["vox_lowblood", "vox_nearfrenzy"],
            Self::Stirs => &["vox_nearfrenzy", "vox_fear"],
            Self::Burns => &["vox_damage_fire", "vox_fear"],
            Self::Calms => &["vox_unfrenzy"],
            Self::Rages => &["vox_frenzy"],
            Self::Gained => &["vox_gainhumanity"],
            Self::Shamed => &["vox_losthumanity"],
            Self::Innocent => &["vox_endfeedkillinnocent", "vox_losthumanity"],
            Self::Waning => &["vox_lowhumanity", "vox_losthumanity"],
            Self::Damned => &["vox_lostallhumanity", "vox_lowhumanity"],
        }
    }
    /// Said about the Beast or about Humanity: rare enough to be heard.
    fn rare(self) -> bool {
        self >= Self::Hungers
    }
    /// The cry that goes with what hurt.
    pub(in crate::gate) fn cry(kind: Attack, by: Kind) -> Self {
        match kind {
            Attack::Jet => Self::Burnt,
            Attack::Water | Attack::Vial => Self::Scalded,
            _ if by == Kind::Resident(Resident::ShockAide) => Self::Shocked,
            _ => Self::Pain,
        }
    }
    /// A cry is heard at once. Its words wait their turn like all others.
    fn cries(self) -> bool {
        matches!(self, Self::Shocked | Self::Burnt | Self::Scalded)
    }
    /// How long the same answer to a refusal is spared the player, in milliseconds.
    fn apart(self) -> u64 {
        match self {
            Self::Misfit | Self::Laden | Self::Broke | Self::Dry => 30_000,
            _ => 0,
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
    /// When an answer may be heard again.
    again: std::collections::BTreeMap<Line, u64>,
    /// How often somebody else took the lead.
    led: u8,
}

impl Voices {
    #[cfg(test)]
    pub(in crate::gate) fn waits(&self) -> Option<Line> {
        self.pending.map(|(_, line, _)| line)
    }
    /// Who would speak now, and what. Nobody does after this.
    #[cfg(test)]
    pub(super) fn hush(&mut self) -> Option<(i32, Line)> {
        self.pending.take().map(|(id, line, _)| (id, line))
    }

    pub(in crate::gate) fn ask(&mut self, u: &Unit, line: Line) {
        if u.unseen() && u.person.is_none() || u.wolf_form() && u.person.is_some() {
            return;
        }
        if self.pending.is_none_or(|(_, old, _)| line > old) {
            self.pending = Some((u.id, line, 0));
        }
    }

    /// A new leader has a word for it one time in five, as in the original.
    pub(in crate::gate) fn led_by(&mut self, u: &Unit) {
        self.led = (self.led + 1) % 5;
        if self.led == 1 {
            self.ask(u, Line::Leads);
        }
    }

    #[cfg(test)]
    fn choose(
        &self,
        h: &Handle,
        sys: &mut SoundSystem,
        u: &Unit,
        line: Line,
        modern: bool,
        seed: u64,
    ) -> Option<(String, bool)> {
        self.pick(h, sys, u, line, modern, (seed, true))
    }
    /// The sample, and whether there are words in it.
    fn pick(
        &self,
        h: &Handle,
        sys: &mut SoundSystem,
        u: &Unit,
        line: Line,
        modern: bool,
        (seed, words): (u64, bool),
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
            let told = matches!(
                line,
                Line::Kill | Line::Drained | Line::Fed | Line::Sated | Line::Order
            );
            if (told || line.rare()) && list.iter().any(|n| n.contains("_0_")) {
                list.retain(|n| n.contains("_0_"));
            }
            if line.cries() && !words {
                list.retain(|n| !n.contains("_0_"));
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
    /// The kiss, the blood that is drunk, the lips that let go. There are no words in it, so a scene has these
    /// sounds as well. False while the same person is still heard.
    /// The first of the words this person has a sound for is the one that is heard.
    pub(in crate::gate) fn bite_heard(&self, h: &Handle, who: usize, words: &[&str]) -> bool {
        let u = &self.units[who];
        let modern = self.campaign.journey.story.legacy.is_some();
        let Some((set, bank)) =
            file(u, modern, h).and_then(|f| Some((f.clone(), h.foley_set(&f)?)))
        else {
            return true;
        };
        let mut events = (words.iter()).filter_map(|w| foley::event_of(w.as_bytes()));
        let Some(event) = events.find(|ev| bank.entries_of(*ev).next().is_some()) else {
            return true;
        };
        !h.spoken_line_refuses(u.id) && {
            h.play_foley_of(&set, i32::from(event.index()), u.id);
            true
        }
    }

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
        if v.again.get(&line).is_some_and(|&from| now < from) {
            return;
        }
        if let Some(inst) = v.current
            && !sys.instance_playing(inst)
        {
            v.current = None;
        }
        if now < v.next || v.current.is_some() {
            // Hold a finisher briefly for the strike sound. Let late barks go.
            let holds = matches!(
                line,
                Line::Kill | Line::Drained | Line::Fed | Line::Sated | Line::Fallen
            );
            if (holds || line.rare()) && (queued == 0 || now < queued + 1350) {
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
            || (!u.alive() && line != Line::Fallen && !aftermath::writhes(u))
            || h.spoken_line_refuses(id)
        {
            return;
        }
        let modern = self.campaign.journey.story.legacy.is_some();
        let choice = (self.campaign.loot_seed, now >= v.speech);
        let Some((name, spoken)) = v.pick(h, sys, u, line, modern, choice) else {
            return;
        };
        let urgent =
            matches!(line, Line::Drained | Line::Fed | Line::Sated | Line::Fallen) || line.rare();
        if spoken && now < v.speech && !urgent {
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
        if line.apart() > 0 {
            v.again.insert(line, now + line.apart());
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
    use Line::*;

    /// The sound system of the installed game, without a device.
    fn installed() -> std::rc::Rc<std::cell::RefCell<SoundSystem>> {
        let path = std::env::var_os("VTM_DATA").unwrap();
        let data = GameData::open(std::path::Path::new(&path), None);
        let sounds = SoundSystem::new(data, Default::default(), None, None);
        std::rc::Rc::new(std::cell::RefCell::new(sounds))
    }

    /// All of them, from the least to the most important.
    const ALL: [Line; 30] = [
        Follows, Stays, Gathers, Leads, Misfit, Laden, Broke, Dry, Swing, Pain, Shocked, Burnt,
        Scalded, Alert, Order, Fed, Sated, Fallen, Kill, Drained, Hungers, Stirs, Burns, Calms,
        Rages, Gained, Shamed, Innocent, Waning, Damned,
    ];

    /// A name the game does not know would be silence, and nobody would notice.
    #[test]
    fn every_line_is_asked_for_by_a_name_the_original_knows() {
        for (i, line) in ALL.into_iter().enumerate() {
            assert_eq!(line as usize, i, "{line:?}");
            assert!(!line.events().is_empty());
            for name in line.events() {
                assert!(foley::event_of(name.as_bytes()).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn what_hurts_decides_the_cry() {
        let (orderly, acolyte) = (Resident::ShockAide, Resident::HolyAide);
        let cry = |kind, by| Line::cry(kind, Kind::Resident(by));
        assert_eq!(cry(Attack::Jet, orderly), Burnt);
        assert_eq!(cry(Attack::Strike, orderly), Shocked);
        assert_eq!(cry(Attack::Vial, acolyte), Scalded);
        assert_eq!(cry(Attack::Strike, acolyte), Pain);
        assert_eq!(Line::cry(Attack::Water, Kind::Christof), Scalded);
        assert_eq!(Line::cry(Attack::Strike, Kind::Christof), Pain);
        // It goes before the plain cry, and behind everything with a meaning.
        for cry in [Shocked, Burnt, Scalded] {
            assert!(cry.cries() && cry > Pain && cry < Alert);
        }
    }

    /// Whoever is hit in a real fight cries out as it hurts.
    #[test]
    fn a_hit_is_followed_by_its_own_cry() {
        use crate::gate::choice::tests::{scene, step};
        for (foe, cry) in [
            (Resident::ShockAide, Shocked),
            (Resident::HolyAide, Scalded),
            (Resident::Incinerator, Burnt),
            (Resident::WatchBlade, Pain),
        ] {
            let mut heard = 0;
            // Holy water is thrown once in a fight, and does not always hit.
            for seed in 1..=60 {
                let (mut g, h) = scene(&[Kind::Resident(foe)]);
                g.rng = seed;
                for _ in 0..300 {
                    let f = &mut g.units[HERO].f;
                    (f.wounds, f.bashing, f.aggravated) = (0, 0, 0);
                    g.sound.voices = Default::default();
                    let own = g.phase == Phase::Player;
                    if own {
                        g.end_turn();
                    } else {
                        step(&mut g, &h);
                    }
                    let hurt = g.units[HERO].f.wounds + g.units[HERO].f.bashing > 0;
                    if hurt && g.units[HERO].alive() {
                        // A plain blow of the same foe hurts as any other does. Fire also
                        // stirs a vampire's fear, which cries out with the same recording.
                        let line = g.sound.voices.waits().expect("a cry");
                        let told = line == cry || cry == Burnt && line == Burns;
                        let blow = line == Pain && foe != Resident::ShockAide;
                        assert!(told || blow || line.rare(), "{foe:?} {line:?}");
                        heard += usize::from(told);
                    }
                }
                if heard >= 3 {
                    break;
                }
            }
            assert!(heard >= 3, "{foe:?} {heard}");
        }
    }

    /// The words for the small moments were recorded for every hero of both times.
    #[test]
    #[ignore = "uses the local game archives"]
    fn every_hero_has_words_for_the_small_moments() {
        let shared = installed();
        let mut sys = shared.borrow_mut();
        let mut seen = std::collections::BTreeSet::new();
        for modern in [false, true] {
            let (mut g, h) = company(modern);
            for i in 0..g.team() {
                g.units[i].f.vampire = true;
                let u = &g.units[i];
                let who = u.person.unwrap();
                seen.insert(who.name());
                for line in [
                    Follows, Stays, Gathers, Leads, Misfit, Laden, Broke, Dry, Innocent,
                ] {
                    let told = (g.sound.voices)
                        .choose(&h, &mut sys, u, line, modern, 0)
                        .is_some_and(|(_, words)| words);
                    // Pink alone has none for clothes that do not fit.
                    let lacks = line == Misfit && who == Person::Pink;
                    assert_eq!(told, !lacks, "{} {line:?}", who.name());
                }
                // Christof has the breath of any drink instead.
                for line in [Sated, Shocked, Burnt, Scalded] {
                    let any = g.sound.voices.choose(&h, &mut sys, u, line, modern, 0);
                    assert!(any.is_some(), "{} {line:?}", who.name());
                }
            }
        }
        assert_eq!(seen.len(), 7, "{seen:?}");
    }

    /// The same answer is not heard at every click. A cry is heard even when it is too early
    /// for words.
    #[test]
    #[ignore = "uses the local game archives"]
    fn an_answer_is_spared_for_a_while_and_a_cry_never() {
        let shared = installed();
        let (mut g, h) = company(false);
        *h.0.sound.borrow_mut() = Some(shared.clone());
        let mut sys = shared.borrow_mut();
        let mut log = EventLog::default();
        g.units[HERO].f.vampire = true;
        g.startup = false;
        let id = g.hero().id;
        let mut says = |g: &mut Gate, t: u64, line: Line| {
            // Silence before it, so that only the clock decides.
            g.startup = true;
            h.run(|r, _| r.scene.game_ms = t - 500);
            g.stage_voices(&h, &mut sys, &mut log, t - 500);
            g.startup = false;
            h.run(|r, _| r.scene.game_ms = t);
            h.st().game_ms = t as i64;
            let before = g.sound.voices.serial;
            g.sound.voices.ask(&g.units[HERO], line);
            g.stage_voices(&h, &mut sys, &mut log, t);
            let v = &g.sound.voices;
            (v.serial > before).then(|| v.previous[&id].contains("_0_"))
        };
        let t = 100_000;
        assert_eq!(says(&mut g, t, Broke), Some(true));
        // Words wait for a while after words, and the same ones for longer.
        assert_eq!(says(&mut g, t + 3_000, Laden), None);
        assert_eq!(says(&mut g, t + 4_000, Burnt), Some(false));
        assert_eq!(says(&mut g, t + 10_000, Broke), None);
        assert_eq!(says(&mut g, t + 11_000, Laden), Some(true));
        assert_eq!(says(&mut g, t + 29_000, Broke), None);
        assert_eq!(says(&mut g, t + 31_000, Broke), Some(true));
        // Orders may be answered every time.
        assert_eq!(says(&mut g, t + 40_000, Gathers), Some(true));
        assert_eq!(says(&mut g, t + 46_000, Gathers), Some(true));
    }
    #[test]
    #[ignore = "uses the local game archives"]
    fn combat_voice_banks_and_mix() {
        let shared = installed();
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
                    Line::Drained,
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
