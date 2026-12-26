//! Combat clips are chosen by the resolved tactical weapon and delivered at
//! the action point. They never roll dice or change a turn.
use super::*;
use crate::{
    hooks::EventLog,
    sound::{SharedMixer, SoundSystem},
};

mod voices;
pub(super) use voices::{Line, Voices};

#[derive(Default)]
pub(super) struct Scene {
    pub(super) voices: Voices,
    pub(super) trace: bool,
    pub(super) recording: bool,
    pub(super) capture: Option<SharedMixer>,
    listener: Option<Pos>,
    last_step: Option<(usize, Pos, u64)>,
    riot_at: u64,
    score: Option<&'static str>,
    step: usize,
    cues: Vec<(&'static str, Pos, f32)>,
    pub(super) casts: Vec<(String, Pos, f32)>,
}
impl Gate {
    pub(crate) fn begin_sound(&mut self, system: &mut SoundSystem, events: &mut EventLog, t: u64) {
        self.menu.mixer = Some(system.mixer());
        self.apply_audio();
        if self.campaign.city()
            && !matches!(
                self.campaign.journey.room,
                prague::Room::Place(
                    28..=38
                    | 43..=45
                    | 49..=52
                    | 59..=62
                    | 75..=77
                    | 80..=83
                    | 86..=89
                    | 92
                    | 95..=108
                    | 110
                    | 113..=114,
                )
            )
        {
            system.begin_prague(events, t);
        } else {
            system.begin_mines(events, t);
        }
        Self::load_ui_sounds(system);
        if self.sound.recording {
            self.sound.capture = Some(system.mixer());
        }
    }

    pub(crate) fn stage_footsteps(&self, system: &mut SoundSystem) {
        if !self.units.is_empty() {
            system.party_footsteps(
                self.hero().at,
                METRE,
                self.silence() && !self.cinematic(),
                self.team(),
            );
        }
    }

    pub(crate) fn place_sound(
        &mut self,
        h: &Handle,
        system: &mut SoundSystem,
        events: &mut EventLog,
        t: u64,
    ) {
        self.play_ui(system, events, t);
        if self.units.is_empty() {
            return;
        }
        if matches!(self.campaign.journey.room, prague::Room::Place(106..=108))
            && self.story.film.is_none()
        {
            use prague::dialogue::Cue;
            let cathedral = &self.campaign.journey.story.cathedral;
            let track = if !self.story.credits.is_empty()
                || cathedral.help && self.campaign.journey.room == prague::Room::Place(106)
            {
                "redemptiontheme_modern"
            } else if self.campaign.journey.room == prague::Room::Place(107)
                && (cathedral.duel
                    || self.story.talk.as_ref().is_some_and(|t| {
                        matches!(t.cue, Cue::OfferVuk | Cue::DrainVuk | Cue::FightVuk)
                    }))
            {
                "md_boss_2"
            } else if self.campaign.journey.room == prague::Room::Place(108)
                && cathedral.wall
                && cathedral.memories != 255
            {
                "anezka_theme"
            } else {
                "nyc_cathedral"
            };
            if self.sound.score != Some(track) {
                self.sound.score = Some(track);
                if system.music() != Some(track) {
                    system.play_music(events, t, track);
                }
            }
        }
        if matches!(self.campaign.journey.room, prague::Room::Place(49..=52))
            && let Some(w) = &self.walk
        {
            let actor = &self.units[w.who];
            let at = actor.at;
            if self.sound.last_step.is_none_or(|(k, pos, ms)| {
                k != actor.key || (t.saturating_sub(ms) > 215 && distance(at, pos) > 45.)
            }) {
                let foot = [
                    "stone_walk_01",
                    "stone_walk_03",
                    "stone_walk_02",
                    "stone_walk_04",
                ][self.sound.step % 4];
                self.sound.step = self.sound.step.wrapping_add(1);
                self.sound.last_step = Some((actor.key, at, t));
                self.sound
                    .cues
                    .push((foot, at, if w.who == HERO { 0.12 } else { 0.28 }));
            }
        }
        if let prague::Room::Place(n @ 106..=108) = self.campaign.journey.room
            && !self.cinematic()
            && t > self.sound.riot_at
        {
            let at = match n {
                106 => [-400., -3152., -55.],
                107 => [-1024., -2752., -68.],
                _ => [2592., 674., 32.],
            };
            let gain = if self.map.sight(h, self.hero().at, at) {
                0.14
            } else {
                0.036
            };
            self.sound.cues.push(("bloodPump_lp", at, gain));
            self.sound.riot_at = t + 5800 + t % 1200;
        }
        // Machines on the other side of a slab should not sound adjacent.
        if let prague::Room::Place(n @ 95..=98) = self.campaign.journey.room
            && !self.cinematic()
            && t > self.sound.riot_at
        {
            let ear = self.hero().at;
            let at = match n {
                95 => [-120., -1888., 586.],
                96 => [1152., 224., 836.],
                97 => [2400., 256., 1356.],
                _ => [0., 768., ear[2].clamp(0., 1024.) + 58.],
            };
            let gain = if self.map.sight(h, ear, at) {
                0.115
            } else {
                0.029
            };
            self.sound.cues.push((
                if n % 2 == 0 {
                    "factory_ventilatorFan_lp"
                } else {
                    "factory_conveyor_lp"
                },
                at,
                gain,
            ));
            self.sound.riot_at = t + 8100 + t % 2900;
        }
        if let prague::Room::Place(n @ 99..=102) = self.campaign.journey.room
            && !self.cinematic()
            && t > self.sound.riot_at
        {
            let at = match n {
                99 => [785., -117., 155.],
                100 => [-588., 92., -260.],
                101 => [-1612., 1760., -1270.],
                _ => [-615., 322., -1210.],
            };
            let name = if n == 101 {
                "harbor_lappingWater_lp_01"
            } else if n == 100 && self.campaign.journey.story.sewer.rail != 7 {
                "electrical_arc_03"
            } else {
                "drip_wet_04"
            };
            let gain = if self.map.sight(h, self.hero().at, at) {
                0.13
            } else {
                0.036
            };
            self.sound.cues.push((name, at, gain));
            self.sound.riot_at = t + 5800 + t % 2900;
        }
        if matches!(self.campaign.journey.room, prague::Room::Place(92..=94))
            && !self.cinematic()
            && t > self.sound.riot_at
        {
            let (name, at) = if self.campaign.journey.room == prague::Room::Place(92) {
                match self.sound.step % 3 {
                    0 => ("wood_creak_big_01", [-660., -220., 24.]),
                    1 => ("wheelCrank_metal_lp", [-1560., 490., -80.]),
                    _ => ("harbor_lappingWater_lp_01", [-960., 370., -60.]),
                }
            } else if self.campaign.journey.room == prague::Room::Place(94) {
                (
                    "city_lightTraffic_amb",
                    if self.hero().at[0] < 1700. {
                        [920., 1910., 0.]
                    } else {
                        [3376., 1812., 0.]
                    },
                )
            } else if self.sound.step.is_multiple_of(3) {
                ("harbor_horn_01", [-1050., -2780., 80.])
            } else {
                ("harbor_lappingWater_lp_02", [-515., -2140., 0.])
            };
            self.sound.step = self.sound.step.wrapping_add(1);
            let clear = self.map.sight(h, self.hero().at, at);
            self.sound
                .cues
                .push((name, at, if clear { 0.14 } else { 0.045 }));
            self.sound.riot_at = t + 7900 + t % 2900;
        }
        if self.campaign.journey.room == prague::Room::Place(64)
            && !self.cinematic()
            && t > self.sound.riot_at
        {
            let (name, at) = match (t / 3700) % 3 {
                0 => ("sword_armor_03", [1740., 1660., 75.]),
                1 => ("sword_chain_02", [-1540., -1800., 96.]),
                _ => ("sword_armor_08", [160., 320., 128.]),
            };
            self.sound.cues.push((name, at, 0.12));
            self.sound.riot_at = t + 7900 + t % 4300;
        }
        self.stage_voices(h, system, events, t);
        let silence = self.silence().then(|| self.hero().at);
        for (name, at, gain) in self.sound.casts.drain(..) {
            if silence.is_none_or(|p| distance(p, at) > 7. * METRE) {
                system.request_3d(events, t, &name, gain, 1, at, None);
            }
        }
        for (name, at, vol) in self.sound.cues.drain(..) {
            if silence.is_some_and(|p| distance(p, at) <= 7. * METRE) {
                continue;
            }
            system.request_3d(events, t, name, vol, 1, at, None);
        }
        let ear = self.hero().at;
        if matches!(
            self.campaign.journey.room,
            prague::Room::Place(
                28..=38
                | 43..=45
                | 49..=52
                | 59..=62
                | 75..=77
                | 80..=83
                | 86..=89
                | 92
                | 95..=108
                | 110
                | 113..=114,
            )
        ) && self
            .sound
            .listener
            .is_none_or(|old| distance(old, ear) > METRE)
        {
            self.sound.listener = Some(ear);
            let rays = [
                [1., 0.],
                [-1., 0.],
                [0., 1.],
                [0., -1.],
                [0.707, 0.707],
                [-0.707, 0.707],
                [0.707, -0.707],
                [-0.707, -0.707],
            ];
            let open = rays
                .iter()
                .filter(|&&[x, y]| {
                    self.map.sight(
                        h,
                        ear,
                        [ear[0] + x * METRE * 6., ear[1] + y * METRE * 6., ear[2]],
                    )
                })
                .count();
            if let Ok(mut mixer) = system.mixer().lock() {
                let ms = match self.campaign.journey.room {
                    prague::Room::Place(75 | 76) => 280. + 54. * open as f32,
                    prague::Room::Place(77) => 420. + 82. * open as f32,
                    _ => 480. + 100. * open as f32,
                };
                mixer.chamber_decay(ms);
            }
        }
        let right = h.run(|r, _| r.camera.basis().right).unwrap_or([1., 0., 0.]);
        system.place_mines(
            self.hero().at,
            right,
            METRE,
            |a, b| self.map.sight(h, a, b),
            self.sound.trace,
        );
    }

    pub(super) fn opening_sound(&mut self, name: &'static str, at: Pos, gain: f32) {
        self.sound.cues.push((name, at, gain));
    }

    pub(super) fn windup_sound(&mut self, who: usize, kind: Attack) {
        let u = &self.units[who];
        let name = if let Some(s) = kind.fire() {
            match s.gun {
                Gun::Shotgun | Gun::AutoShotgun => "shotgun_01",
                Gun::Revolver | Gun::HeavyPistol | Gun::Magnum => "pistol_large_01",
                Gun::Pistol => "pistol_small_01",
                _ if s.mode != FireMode::Single => "machineGun_burstOf3",
                _ => "machineGun_single_01",
            }
        } else if kind.launcher() {
            "shotgun_01"
        } else if kind == Attack::Jet {
            "fireball_02"
        } else if u.kind == Kind::Resident(Resident::ShockAide) {
            "taser_fire"
        } else if kind.bow() {
            "bow_small_fire"
        } else if matches!(kind, Attack::Water | Attack::Vial) {
            "holywater_throw"
        } else if matches!(u.kind, Kind::Rat | Kind::Leader) {
            if self.round.is_multiple_of(2) {
                "ghoulrat_attack_01"
            } else {
                "ghoulrat_attack_02"
            }
        } else if kind.unarmed(u.attack_weapon()) {
            "swing_fist"
        } else if (self.round + who as u32).is_multiple_of(2) {
            "swing_sword_01"
        } else {
            "swing_sword_02"
        };
        self.sound
            .cues
            .push((name, u.at, if who == HERO { 0.64 } else { 0.36 }));
    }

    pub(super) fn contact_sound(
        &mut self,
        who: usize,
        to: usize,
        kind: Attack,
        defense: Defense,
        s: &Strike,
    ) {
        let parried = !s.connected
            && s.attack.successes > 0
            && matches!(defense, Defense::Block(_) | Defense::Parry(_));
        if !s.connected && !s.counter && !parried {
            return;
        }
        let (src, tgt, attack) = if s.counter {
            (to, who, Attack::Strike)
        } else {
            (who, to, kind)
        };
        if matches!(attack, Attack::Hold | Attack::Clinch | Attack::Water) {
            return;
        }
        let metal = parried || self.units[tgt].f.armor > 0 && !attack.bypass() && s.lost == 0;
        let weapon = self.units[src].attack_weapon();
        let blunt = matches!(weapon, Weapon::Hammer | Weapon::Club);
        let fx = match (
            attack.bow(),
            attack.unarmed(self.units[src].attack_weapon()),
            metal,
        ) {
            (true, _, true) => "arrow_armor_01",
            (true, _, false) => "arrow_flesh_01",
            _ if attack == Attack::Stake && metal => "stake_armor_01",
            _ if attack == Attack::Stake => "stake",
            (_, true, true) if matches!(weapon, Weapon::Talons | Weapon::Feral) => "claw_armor_01",
            (_, true, false) if matches!(weapon, Weapon::Talons | Weapon::Feral) => "claw_flesh_01",
            (_, true, false) if weapon == Weapon::Bite => "ghoulrat_bite_01",
            (_, _, true) if blunt => "blunt_armor_02",
            (_, _, false) if blunt => "blunt_flesh_01",
            (_, true, true) => "blunt_armor_02",
            (_, true, false) => "blunt_flesh_01",
            (_, _, true) => "sword_armor_02",
            _ if self.round.is_multiple_of(2) => "sword_flesh_01",
            _ => "sword_flesh_08",
        };
        self.sound.cues.push((
            fx,
            self.units[tgt].at,
            if src == HERO { 0.50 } else { 0.35 },
        ));
    }
}
