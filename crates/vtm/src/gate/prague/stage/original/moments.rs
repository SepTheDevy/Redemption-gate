//! What the original scripts show outside of a conversation.
//!
//! Somebody smells the bodies in the mine, a stranger walks up before the first word, a shopkeeper
//! greets a customer. The scripts tell all of it. This file only knows when to ask them.
use super::*;
use prague::theatre;
use vtm_game::services as sv;
use vtm_script::natives::misc::{MiscPort, level_of_percent};

/// A place where something happens to whoever comes by.
pub(super) struct Watch {
    script: usize,
    /// The thing that marks the place, and the number the script gave it.
    region: usize,
    value: i32,
    inside: bool,
}

/// Something said without a conversation.
pub(super) struct Bark {
    who: String,
    text: String,
    left: i32,
    told: bool,
}

/// The script of the shop that is open.
#[derive(Default)]
pub(super) struct Counter {
    /// The shopkeeper's script, once it has heard of the customer.
    keeper: Option<Option<usize>>,
    /// The script has laid out the goods.
    pub(super) opened: bool,
    /// The shop waits until the greeting has been seen.
    shelf: Option<Visit>,
}

/// Regions that speak for themselves. All others start conversations, and those belong to the
/// Gate's own story.
const PLACES: [(&str, &str); 11] = [
    ("NQTR_11_1", "_GolemRegion"),
    ("CNVT_3_1", "_OtherRoomRegion"),
    ("CTDY_6_1", "_BishopRegion"),
    ("EGAT_Main", "_OutsideRegion"),
    ("SIM1_Main", "_StenchRegion"),
    ("SIM1_Main", "_BodyRegion"),
    ("SIM1_Main", "_RatAttackRegion"),
    ("MON1_Main", "_FinalDeathRegion"),
    ("ARC1_Main", "_Tree2Region"),
    ("ARC1_Main", "_Tree3Region"),
    ("SOUT_20_1_HausLook", "_LookRegion"),
];

/// The event that leads up to a conversation.
struct Lead {
    cue: Cue,
    class: &'static str,
    event: (&'static str, &'static str),
    /// The script's own name for what the event happens to. Empty for the script's thing itself.
    thing: &'static str,
    /// Marks of the story that must stand before it.
    marks: &'static [i32],
}

const LEADS: [Lead; 8] = [
    Lead {
        cue: Cue::MendelShem,
        class: "NQTR_11_1",
        event: ("entered", "(III)V"),
        thing: "_MendelRegion",
        marks: &[700, 702],
    },
    Lead {
        cue: Cue::Thorne,
        class: "WAR1_Thorne",
        event: ("entered", "(III)V"),
        thing: "_ThorneGunFireRegion",
        marks: &[],
    },
    Lead {
        cue: Cue::ErikFreed,
        class: "ARC3_Erik",
        event: ("entered", "(III)V"),
        thing: "",
        marks: &[821],
    },
    Lead {
        cue: Cue::MeetOrsi,
        class: "ORSI_20_5_MeetOrsi",
        event: ("entered", "(III)V"),
        thing: "_OrsiRegion",
        marks: &[],
    },
    Lead {
        cue: Cue::EtriusFirst,
        class: "HHX1_Etrius",
        event: ("pickup", "(III)Z"),
        thing: "_EtriusJournal",
        marks: &[],
    },
    Lead {
        cue: Cue::EtriusNext,
        class: "HHX1_Etrius",
        event: ("killed", "(III)V"),
        thing: "_erikGargoyle",
        marks: &[],
    },
    Lead {
        cue: Cue::EtriusEnd,
        class: "HHX1_Etrius",
        event: ("killed", "(III)V"),
        thing: "_Etrius",
        marks: &[],
    },
    Lead {
        cue: Cue::Spill,
        class: "SOC1_Father",
        event: ("clicked", "(III)V"),
        thing: "_BloodVats",
        marks: &[],
    },
];

/// No scene without a conversation is longer than this.
const LONGEST_BEAT: u32 = 50_000;

impl Originals {
    /// What is being said without a conversation.
    pub(in crate::gate) fn bark(&self) -> Option<(&str, &str)> {
        self.said.as_ref().map(|b| (&*b.who, &*b.text))
    }

    #[cfg(test)]
    pub(in crate::gate) fn test_hush(&mut self) {
        self.said = None;
    }
    #[cfg(test)]
    pub(in crate::gate) fn test_say(&mut self, who: &str, text: &str) {
        self.said = Some(Bark {
            who: who.to_owned(),
            text: text.to_owned(),
            left: 2000,
            told: false,
        });
    }

    pub(in crate::gate) fn script_of(&self, class: &str) -> Option<usize> {
        self.cast
            .iter()
            .position(|s| s.class.eq_ignore_ascii_case(class))
    }

    /// Tells a script what it would have noted down itself had it been clicked.
    pub(in crate::gate) fn remember(&mut self, class: &str, field: &str, value: i32) {
        if let Some(i) = self.script_of(class) {
            self.cast[i].object.set(field, Value::Int(value));
        }
    }

    /// The thing a script keeps under a name.
    pub(super) fn thing_of(&self, script: usize, field: &str) -> i32 {
        match self.cast[script].object.field(field) {
            Some(Value::Object(thing)) => thing.guid(),
            _ => 0,
        }
    }

    pub(super) fn value_of(&self, script: usize, thing: i32) -> i32 {
        let at = (SCRIPT + script as i32, thing);
        self.captures.get(&at).copied().unwrap_or(0)
    }
}

impl Gate {
    /// Notes the places of the room where something happens to whoever comes by.
    pub(super) fn find_moments(&mut self, h: &Handle) {
        let own = &self.story.originals;
        let mut watch = Vec::new();
        for (class, field) in PLACES {
            let Some(script) = own.script_of(class) else {
                continue;
            };
            let thing = own.thing_of(script, field);
            let Some(region) = h.run(|r, _| r.index_of(thing)).flatten() else {
                log::debug!("original: {class} has no {field}");
                continue;
            };
            log::debug!(
                "original: {class} watches {field}, thing {region} at {:?}",
                h.run(|r, _| (
                    r.world.things[region].position,
                    r.world
                        .sectors
                        .iter()
                        .filter(|s| s.regions.contains(&region))
                        .count()
                ))
            );
            watch.push(Watch {
                script,
                region,
                value: own.value_of(script, thing),
                inside: false,
            });
        }
        self.story.originals.watch = watch;
    }

    /// Lets the room answer to where the company walks.
    pub(in crate::gate) fn watch_moments(&mut self, h: &Handle) {
        // People come by on foot, so a walk is no reason to look away.
        if self.wolf_comes(h)
            || self.story.originals.watch.is_empty()
            || self.cinematic()
            || self.fighting()
            || self.startup
            || self.reload.is_some()
            || self.rules.loading.is_some()
        {
            return;
        }
        if self.campaign.journey.room == Place(21) && !self.golem_waits() {
            return;
        }
        let team: Vec<_> = self.units[..self.team()]
            .iter()
            .filter(|u| u.alive())
            .map(|u| (u.key, u.id))
            .collect();
        for i in 0..self.story.originals.watch.len() {
            let w = &self.story.originals.watch[i];
            let (script, region, value, was) = (w.script, w.region, w.value, w.inside);
            if !self.is_due(script) {
                continue;
            }
            let who = h
                .run(|r, _| {
                    let (_, id) = team.iter().find(|(key, _)| r.stands_in(region, *key))?;
                    Some((*id, r.guid(region)))
                })
                .flatten();
            self.story.originals.watch[i].inside = who.is_some();
            let Some((who, region)) = who.filter(|_| !was) else {
                continue;
            };
            log::debug!("original: {who} entered {region}");
            self.show_moment(h, script, ("entered", "(III)V"), [region, who, value]);
            if self.cinematic() {
                return;
            }
        }
    }

    /// Whoever a scene has let out attacks at once, as in the original, and
    /// doesn't wait to be found.
    pub(in crate::gate) fn foes_come(&mut self, h: &Handle) {
        if self.story.originals.coming.is_empty()
            || self.cinematic()
            || self.story.queued.is_some()
            || self.phase != Phase::Explore
            || self.startup
            || self.reload.is_some()
        {
            return;
        }
        let coming = &self.story.originals.coming;
        let at = self.hero().at;
        let nearest = (self.team()..self.units.len())
            .filter(|&i| self.units[i].alive() && coming.contains(&self.units[i].key))
            .filter(|&i| self.map.sight(h, at, self.units[i].at))
            .min_by(|&a, &b| self.range(a).total_cmp(&self.range(b)));
        // Who still has a corner between them attacks when they have come round it.
        if nearest.is_some() {
            self.alert(h, nearest);
            self.story.originals.coming.clear();
        }
    }

    /// Whether the story has come to what a script would tell. Most scripts know that themselves.
    fn is_due(&self, script: usize) -> bool {
        let watch = &self.campaign.journey.watch;
        match &*self.story.originals.cast[script].class {
            "CTDY_6_1" => watch.reunion && !watch.sworn,
            _ => true,
        }
    }

    /// Tells a script what has happened, and stops the game when it answers with a scene.
    pub(in crate::gate) fn show_moment(
        &mut self,
        h: &Handle,
        script: usize,
        event: (&str, &str),
        args: [i32; 3],
    ) {
        let own = &mut self.story.originals;
        (own.asked, own.held) = (None, false);
        self.tell_script(h, script, Mode::Scene, event, &args.map(Value::Int));
        self.join_foes(h, false);
        let own = &self.story.originals;
        if own.path_ms > 0 || own.held {
            self.stop(h);
            self.story.originals.beat = Some(0);
        }
        self.follow_script_path(h);
        if self.story.originals.beat.is_none() {
            self.call_for_talk();
            if self.story.queued.is_some() {
                self.stop(h);
            }
        }
    }

    /// Queues the conversation that a script has called for.
    fn call_for_talk(&mut self) {
        let Some(file) = self.story.originals.asked.take() else {
            return;
        };
        let cue = Cue::ALL.iter().find(|c| hand::same_file(&file, c.file()));
        match cue {
            Some(cue) => {
                self.story.queued.get_or_insert(*cue);
            }
            None => log::debug!("original: nobody knows {file}"),
        }
    }

    /// Runs a scene without a conversation. True while it lasts.
    pub(in crate::gate) fn script_beats(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        if self.prowl_tick(h, dt, skip) {
            return true;
        }
        self.dream_pulse(dt);
        self.toss_tick(h, dt);
        self.later_tick(dt, skip);
        let own = &mut self.story.originals;
        let Some(ms) = &mut own.beat else {
            return false;
        };
        *ms += dt;
        let over = skip || *ms > LONGEST_BEAT;
        if !over && (own.lingers() || own.walking()) {
            return true;
        }
        own.beat = None;
        if over {
            self.hasten(h);
        } else {
            self.settle_script(h);
        }
        self.release_shot(h);
        if self.story.originals.mark.take().is_some() {
            self.pose_company(h, None);
        }
        self.after_beat(h);
        if let Some(shop) = self.story.originals.counter.shelf.take() {
            self.story.shop = Some(shop);
        }
        self.call_for_talk();
        self.do_then(h);
        true
    }

    /// Shows what leads up to a conversation, once.
    pub(in crate::gate) fn script_leads(&mut self, h: &Handle, cue: Cue) {
        if self.story.originals.led == Some(cue) {
            return;
        }
        self.story.originals.led = Some(cue);
        self.story.originals.waited = 0;
        let Some(lead) = LEADS.iter().find(|l| l.cue == cue) else {
            self.script_opens(h, cue);
            return;
        };
        self.open_originals(h);
        let Some(script) = self.story.originals.script_of(lead.class) else {
            return;
        };
        self.cast_doubles(h, cue, script);
        let own = &self.story.originals;
        let thing = if lead.thing.is_empty() {
            let key = own.cast[script].key;
            h.run(|r, _| r.guid(key)).unwrap_or(0)
        } else {
            own.thing_of(script, lead.thing)
        };
        let value = own.value_of(script, thing);
        let marks = lead.marks.iter().map(|m| self.campaign.flag(*m));
        let marks: Vec<_> = marks.collect();
        self.campaign.journey.story.marks.extend(marks);
        let args = [thing, self.player_id(), value];
        self.stop(h);
        self.story.originals.asked = None;
        log::debug!("original: {}.{} leads to {cue:?}", lead.class, lead.event.0);
        self.tell_script(h, script, Mode::Scene, lead.event, &args.map(Value::Int));
        self.follow_script_path(h);
        self.film_doubles(h, cue, script);
    }

    /// Lets the shopkeeper greet the customer. True while the shop has to wait for it.
    pub(in crate::gate) fn script_greets(&mut self, h: &Handle) -> bool {
        if self.story.shop.is_none() || self.story.originals.counter.keeper.is_some() {
            return false;
        }
        let keeper = self.keeper();
        self.story.originals.counter = Counter {
            keeper: Some(keeper),
            ..Counter::default()
        };
        let Some(keeper) = keeper else {
            return false;
        };
        let own = &self.story.originals;
        let thing = h.run(|r, _| r.guid(own.cast[keeper].key)).unwrap_or(0);
        let args = [thing, self.player_id(), own.value_of(keeper, thing)].map(Value::Int);
        // A script first goes through the conversations it still has. The Gate has had those.
        for _ in 0..4 {
            self.story.originals.asked = None;
            let event = ("clicked", "(III)V");
            self.tell_script(h, keeper, Mode::Scene, event, &args);
            let own = &self.story.originals;
            let busy = own.path_ms > 0 || own.timers.iter().any(|t| t.mode == Mode::Scene);
            if own.asked.is_none() || own.counter.opened || busy {
                break;
            }
            own.cast[keeper].object.set("bActive", Value::Int(0));
        }
        let own = &mut self.story.originals;
        own.asked = None;
        if own.path_ms == 0 {
            return false;
        }
        own.counter.shelf = self.story.shop.take();
        own.beat = Some(0);
        self.follow_script_path(h);
        true
    }

    /// The script that keeps the shop of this room.
    fn keeper(&mut self) -> Option<usize> {
        let own = &mut self.story.originals;
        let machine = own.machine.as_mut()?;
        own.cast
            .iter()
            .position(|s| machine.answers(&s.class, "buysellended"))
    }

    /// Lets the shopkeeper say goodbye.
    pub(super) fn close_counter(&mut self, h: &Handle) {
        let own = &mut self.story.originals;
        if self.story.shop.is_some() || own.counter.shelf.is_some() {
            return;
        }
        if let Some(Some(keeper)) = own.counter.keeper.take()
            && self.story.talk.is_none()
        {
            let event = ("buysellended", "(Z)V");
            own.asked = None;
            self.tell_script(h, keeper, Mode::Scene, event, &[Value::Int(1)]);
            self.story.originals.asked = None;
        }
    }

    /// Somebody says a recorded line without a conversation.
    pub(in crate::gate) fn say_line(&mut self, h: &Handle, id: i32, line: &str) {
        let ms = self.play_line(h, id, line, level_of_percent(40));
        self.bark(h, id, line, ms.unwrap_or(0));
    }

    /// Plays a recorded line. The live world knows none of them until the Gate hands them over.
    pub(super) fn play_line(&mut self, h: &Handle, id: i32, line: &str, level: f32) -> Option<i32> {
        if self.story.voices.is_none() {
            self.story.voices = h.run(|_, i| dialogue::voices(i));
        }
        let voice = self.story.voices.as_ref()?.lookup(line.as_bytes());
        if voice.resolved {
            let row = vtm_formats::voice::Row {
                key: line.as_bytes().to_vec(),
                sound: voice.sound,
                text: voice.text,
            };
            h.st().voices.add(&[row]);
        }
        sv::misc::ServicesPort(Rc::new(h.clone())).play_voice_line(id, line, level)
    }

    /// Notes what somebody says without a conversation.
    pub(super) fn bark(&mut self, h: &Handle, id: i32, line: &str, ms: i32) {
        if self.story.voices.is_none() {
            self.story.voices = h.run(|_, i| dialogue::voices(i));
        }
        let Some(voices) = &self.story.voices else {
            return;
        };
        let voice = voices.lookup(line.as_bytes());
        if !voice.resolved || voice.text.is_empty() {
            return;
        }
        let text = dialogue::caption(&voice.text);
        let who = match self.units.iter().find(|u| u.id == id) {
            Some(u) => u.name().to_owned(),
            None => theatre::speaker(teller(line)).to_owned(),
        };
        self.story.originals.said = Some(Bark {
            who,
            text,
            left: ms.max(1500) + 400,
            told: false,
        });
        // Long words turn their pages with the voice here, too.
        if self.story.talk.as_ref().is_none_or(Talk::silent) {
            self.story.lens.speak(ms.max(0) as u32);
        }
    }

    pub(super) fn tick_bark(&mut self, step: i32) {
        let film = self.cinematic();
        let Some(bark) = &mut self.story.originals.said else {
            return;
        };
        bark.left -= step;
        let line = (!film && !bark.told).then(|| format!("{}: {}", bark.who, bark.text));
        bark.told = true;
        if bark.left <= 0 {
            self.story.originals.said = None;
        }
        if let Some(line) = line {
            self.message(line);
        }
    }
}

/// Who speaks a recorded line: "Christof_5_1_114" is Christof's.
fn teller(line: &str) -> &str {
    let end = line
        .match_indices('_')
        .find(|(i, _)| line[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
        .map_or(line.len(), |(i, _)| i);
    &line[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_its_speaker() {
        assert_eq!(teller("Christof_5_1_114"), "Christof");
        assert_eq!(teller("erik_transform"), "erik_transform");
        assert_eq!(teller("DABart2_20_3_706"), "DABart2");
    }

    #[test]
    fn every_conversation_can_be_called_by_its_file() {
        for lead in &LEADS {
            let found = Cue::ALL
                .iter()
                .find(|c| hand::same_file(lead.cue.file(), c.file()));
            assert_eq!(found, Some(&lead.cue));
        }
    }
}
