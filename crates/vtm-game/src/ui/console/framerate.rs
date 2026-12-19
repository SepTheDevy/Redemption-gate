//! The frame-rate line of the console's `framerate` switch: a message-log line made
//! about once per second of real time while the switch is on, carrying the frame rate and five counters of the most
//! recent drawing of the world.

/// The counters of the most recent world drawing that follow the frame rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawCounts {
    /// The triangles drawn for the world's sector geometry.
    pub sector_triangles: u32,
    /// The number of sectors seen.
    pub sectors: u32,
    /// The number of models drawn.
    pub models: u32,
    /// The mesh faces drawn in the renderer's batched meshes.
    pub mesh_faces: u32,
    /// The particle figure: the counter `CodexWorld.GetLastEmitterRenderCount` reads, which nothing in the game sets,
    /// so 0 in every line.
    pub particles: u32,
}

/// The period state of the line: the real time of the previous line (the
/// first period begins at program start) and the frames counted since.
#[derive(Clone, Copy, Debug)]
pub struct FrameRateLine {
    since_ms: u64,
    frames: u32,
}

/// The real time that must have gone by since the previous line (more than this many ms).
pub const PERIOD_MS: u64 = 1000;

impl FrameRateLine {
    /// The state at program start (the UI start-up at real time `start_ms`).
    pub fn new(start_ms: u64) -> FrameRateLine {
        FrameRateLine {
            since_ms: start_ms,
            frames: 0,
        }
    }

    /// The UI update of a frame at real time `now_ms` (whole ms) with the switch `on`: the frame rate when this frame
    /// makes a line. While the switch is off nothing is made and no frame is counted. When more than 1000 ms have gone
    /// by since the previous line, the line reports n × 1000 / e (n the frames counted in that time, e its whole ms,
    /// rounded to a single) and starts a new period from this frame; otherwise the frame is counted.
    pub fn frame(&mut self, now_ms: u64, on: bool) -> Option<f32> {
        if !on {
            return None;
        }
        let e = now_ms.saturating_sub(self.since_ms);
        if e > PERIOD_MS {
            let rate = (f64::from(self.frames) * 1000.0 / e as f64) as f32;
            self.since_ms = now_ms;
            self.frames = 0;
            Some(rate)
        } else {
            self.frames += 1;
            None
        }
    }
}

/// The line's text: the six figures in their order, each after a short label of its own (the
/// wording of the labels is not fixed by the spec); the frame rate with two decimals, padded to at least three
/// characters.
pub fn line_text(rate: f32, c: &DrawCounts) -> String {
    format!(
        "fps {rate:3.2}  tris {}  sectors {}  models {}  faces {}  particles {}",
        c.sector_triangles, c.sectors, c.models, c.mesh_faces, c.particles
    )
}
