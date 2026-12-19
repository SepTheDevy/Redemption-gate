//! The world file `location_<i>.nsw`: sectors, places, volumes, the two scene records, things, script
//! timers and script captures.

use super::SaveError;
use super::io::{Matrix, Name32, Reader, Writer};
use super::script::ScriptDataLen;
use super::thing::{Ctx, ThingRecord};

pub const MARK_WORLD: u32 = 18;
pub const MARK_VOLUMES: u32 = 19;
pub const MARK_PLACES: u32 = 20;
pub const MARK_SECTORS: u32 = 21;
pub const MARK_SECTOR: u32 = 22;
pub const MARK_SCENE: u32 = 23;
pub const MARK_THINGS: u32 = 24;
pub const MARK_TIMERS: u32 = 25;
pub const MARK_CAPTURES: u32 = 26;
pub const MARK_SCENE_RECORD: u32 = 27;

/// Upper bound of list counts (a guard against damaged files).
const MAX_LIST: u32 = 1 << 20;

/// One sector record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SectorRecord {
    pub flags: u32,
    pub index: u32,
    /// The second count of the level's sector (restored as read).
    pub second: u16,
    /// Thing ids of the region things in the sector.
    pub regions: Vec<u32>,
}

/// An entrance or conversation place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub sector: i32,
    pub pose: Matrix,
    pub number: u32,
    pub word: u32,
}

/// A volume.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volume {
    pub sector: i32,
    pub pose: Matrix,
    pub words: [u32; 4],
}

/// A scene record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneRecord {
    pub thing_count: u32,
    pub word_a: u32,
    /// 0 in every file; a thing's scene reference ≥ 0 refers to it.
    pub scene_id: u32,
    pub file: Name32,
    /// Short name (for the level scene: unspecified bytes).
    pub short_name: Name32,
    pub long_name: Name32,
    pub fog_mode: u32,
    pub fog_colour: [f32; 3],
    pub fog_near: f32,
    pub fog_far: f32,
    pub far_clip: f32,
    pub word_b: u32,
    pub room_type: u32,
    pub sky_model: Name32,
    pub sky_animation: Name32,
    pub templates: Vec<Name32>,
    pub word_c: u32,
    pub music: Name32,
    pub music_volume: u32,
    pub ambient: Name32,
    pub ambient_volume: u32,
}

/// A pending script timer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimerRecord {
    pub instance: u32,
    pub key: u32,
    /// Due game time, ms.
    pub due: u32,
    pub args: [u32; 4],
}

/// A script capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureRecord {
    pub thing: u32,
    pub instance: u32,
    pub value: u32,
}

/// A world file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldFile {
    pub sectors: Vec<SectorRecord>,
    pub entrances: Vec<Place>,
    pub conversation_places: Vec<Place>,
    pub volumes: Vec<Volume>,
    pub level_scene: Option<SceneRecord>,
    pub location_scene: Option<SceneRecord>,
    pub things: Vec<ThingRecord>,
    pub timers: Vec<TimerRecord>,
    pub captures: Vec<CaptureRecord>,
}

fn read_places(r: &mut Reader<'_>) -> Result<Vec<Place>, SaveError> {
    let n = r.count("place count", MAX_LIST)?;
    (0..n)
        .map(|_| {
            Ok(Place {
                sector: r.i32()?,
                pose: r.matrix()?,
                number: r.u32()?,
                word: r.u32()?,
            })
        })
        .collect()
}

fn write_places(w: &mut Writer, p: &[Place]) {
    w.count(p.len());
    for p in p {
        w.i32(p.sector);
        w.matrix(&p.pose);
        w.u32(p.number);
        w.u32(p.word);
    }
}

impl SceneRecord {
    fn read(r: &mut Reader<'_>) -> Result<SceneRecord, SaveError> {
        r.mark(MARK_SCENE_RECORD)?;
        let thing_count = r.u32()?;
        let word_a = r.u32()?;
        let scene_id = r.u32()?;
        let file = r.name()?;
        let short_name = r.name()?;
        let long_name = r.name()?;
        let fog_mode = r.u32()?;
        let fog_colour = r.f32s()?;
        let fog_near = r.f32()?;
        let fog_far = r.f32()?;
        let far_clip = r.f32()?;
        let word_b = r.u32()?;
        let room_type = r.u32()?;
        let sky_model = r.name()?;
        let sky_animation = r.name()?;
        let nt = r.count("template file count", MAX_LIST)?;
        let templates = (0..nt).map(|_| r.name()).collect::<Result<_, _>>()?;
        let word_c = r.u32()?;
        let music = r.name()?;
        let music_volume = r.u32()?;
        let ambient = r.name()?;
        let ambient_volume = r.u32()?;
        Ok(SceneRecord {
            thing_count,
            word_a,
            scene_id,
            file,
            short_name,
            long_name,
            fog_mode,
            fog_colour,
            fog_near,
            fog_far,
            far_clip,
            word_b,
            room_type,
            sky_model,
            sky_animation,
            templates,
            word_c,
            music,
            music_volume,
            ambient,
            ambient_volume,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(MARK_SCENE_RECORD);
        w.u32(self.thing_count);
        w.u32(self.word_a);
        w.u32(self.scene_id);
        w.name(&self.file);
        w.name(&self.short_name);
        w.name(&self.long_name);
        w.u32(self.fog_mode);
        w.f32s(&self.fog_colour);
        w.f32(self.fog_near);
        w.f32(self.fog_far);
        w.f32(self.far_clip);
        w.u32(self.word_b);
        w.u32(self.room_type);
        w.name(&self.sky_model);
        w.name(&self.sky_animation);
        w.count(self.templates.len());
        for t in &self.templates {
            w.name(t);
        }
        w.u32(self.word_c);
        w.name(&self.music);
        w.u32(self.music_volume);
        w.name(&self.ambient);
        w.u32(self.ambient_volume);
    }

    fn normalize(&mut self) {
        for n in [
            &mut self.file,
            &mut self.short_name,
            &mut self.long_name,
            &mut self.sky_model,
            &mut self.sky_animation,
            &mut self.music,
            &mut self.ambient,
        ] {
            n.normalize();
        }
        for t in &mut self.templates {
            t.normalize();
        }
    }
}

fn read_scene_part(r: &mut Reader<'_>) -> Result<Option<SceneRecord>, SaveError> {
    r.mark(MARK_SCENE)?;
    Ok(if r.presence()? {
        Some(SceneRecord::read(r)?)
    } else {
        None
    })
}

fn write_scene_part(w: &mut Writer, s: &Option<SceneRecord>) {
    w.u32(MARK_SCENE);
    w.presence(s.is_some());
    if let Some(s) = s {
        s.write(w);
    }
}

impl WorldFile {
    pub(crate) fn read(
        r: &mut Reader<'_>,
        scripts: &mut dyn ScriptDataLen,
    ) -> Result<WorldFile, SaveError> {
        r.mark(MARK_WORLD)?;
        r.mark(MARK_SECTORS)?;
        let mut sectors = Vec::new();
        while r.peek_u32() == Some(MARK_SECTOR) {
            r.mark(MARK_SECTOR)?;
            let flags = r.u32()?;
            let index = r.u32()?;
            let n = r.u16()?;
            let second = r.u16()?;
            let regions = (0..n).map(|_| r.u32()).collect::<Result<_, _>>()?;
            sectors.push(SectorRecord {
                flags,
                index,
                second,
                regions,
            });
        }
        r.mark(MARK_PLACES)?;
        let entrances = read_places(r)?;
        let conversation_places = read_places(r)?;
        r.mark(MARK_VOLUMES)?;
        let nv = r.count("volume count", MAX_LIST)?;
        let mut volumes = Vec::with_capacity(nv);
        for _ in 0..nv {
            volumes.push(Volume {
                sector: r.i32()?,
                pose: r.matrix()?,
                words: r.u32s()?,
            });
        }
        let level_scene = read_scene_part(r)?;
        let location_scene = read_scene_part(r)?;
        r.mark(MARK_THINGS)?;
        let nt = r.count("thing count", MAX_LIST)?;
        let mut ctx = Ctx { scripts, depth: 0 };
        let mut things = Vec::with_capacity(nt);
        for _ in 0..nt {
            things.push(ThingRecord::read(r, &mut ctx)?);
        }
        r.mark(MARK_TIMERS)?;
        let n = r.count("timer count", MAX_LIST)?;
        let mut timers = Vec::with_capacity(n);
        for _ in 0..n {
            timers.push(TimerRecord {
                instance: r.u32()?,
                key: r.u32()?,
                due: r.u32()?,
                args: r.u32s()?,
            });
        }
        r.mark(MARK_CAPTURES)?;
        let n = r.count("capture count", MAX_LIST)?;
        let mut captures = Vec::with_capacity(n);
        for _ in 0..n {
            captures.push(CaptureRecord {
                thing: r.u32()?,
                instance: r.u32()?,
                value: r.u32()?,
            });
        }
        Ok(WorldFile {
            sectors,
            entrances,
            conversation_places,
            volumes,
            level_scene,
            location_scene,
            things,
            timers,
            captures,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.u32(MARK_WORLD);
        w.u32(MARK_SECTORS);
        for s in &self.sectors {
            w.u32(MARK_SECTOR);
            w.u32(s.flags);
            w.u32(s.index);
            w.u16(s.regions.len() as u16);
            w.u16(s.second);
            w.u32s(&s.regions);
        }
        w.u32(MARK_PLACES);
        write_places(w, &self.entrances);
        write_places(w, &self.conversation_places);
        w.u32(MARK_VOLUMES);
        w.count(self.volumes.len());
        for v in &self.volumes {
            w.i32(v.sector);
            w.matrix(&v.pose);
            w.u32s(&v.words);
        }
        write_scene_part(w, &self.level_scene);
        write_scene_part(w, &self.location_scene);
        w.u32(MARK_THINGS);
        w.count(self.things.len());
        for t in &self.things {
            t.write(w);
        }
        w.u32(MARK_TIMERS);
        w.count(self.timers.len());
        for t in &self.timers {
            w.u32(t.instance);
            w.u32(t.key);
            w.u32(t.due);
            w.u32s(&t.args);
        }
        w.u32(MARK_CAPTURES);
        w.count(self.captures.len());
        for c in &self.captures {
            w.u32(c.thing);
            w.u32(c.instance);
            w.u32(c.value);
        }
    }

    /// Clears the unspecified bytes (name tails, box values of non-box shapes).
    pub fn normalize(&mut self) {
        for s in [&mut self.level_scene, &mut self.location_scene]
            .into_iter()
            .flatten()
        {
            s.normalize();
        }
        for t in &mut self.things {
            t.normalize();
        }
    }

    /// The scene record a thing's scene reference names: −2 the level scene, −1 none, any other value the location
    /// scene.
    pub fn scene_of(&self, scene_ref: i32) -> Option<&SceneRecord> {
        match scene_ref {
            super::thing::SCENE_LEVEL => self.level_scene.as_ref(),
            super::thing::SCENE_NONE => None,
            _ => self.location_scene.as_ref(),
        }
    }

    /// Every thing record of the file, nested item records included, depth first.
    pub fn all_things(&self) -> Vec<&ThingRecord> {
        let mut out = Vec::new();
        for t in &self.things {
            out.push(t);
            out.extend(t.nested());
        }
        out
    }
}
