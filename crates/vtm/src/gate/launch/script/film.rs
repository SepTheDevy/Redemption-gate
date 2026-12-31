//! Moving pictures of a script. ffmpeg turns the raw frames into a file. The
//! sound comes from `--sound-trace`, which keeps the same clock.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

pub(super) struct Film {
    encoder: Child,
    size: (u32, u32),
    frames: u32,
    name: String,
}
impl Film {
    pub fn open(name: &str, file: PathBuf, size: (u32, u32), step: u32) -> Result<Self, String> {
        let encoder = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
            .args(["-s", &format!("{}x{}", size.0, size.1)])
            .args(["-r", &format!("1000/{step}"), "-i", "pipe:0", "-an"])
            .args(["-c:v", "libx264", "-preset", "fast", "-crf", "17"])
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(file)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot record a film. {e}"))?;
        Ok(Self {
            encoder,
            size,
            frames: 0,
            name: name.into(),
        })
    }
    pub fn add(&mut self, size: (u32, u32), rgb: &[u8]) -> Result<(), String> {
        if size != self.size {
            return Err(format!("the film {} changed its size", self.name));
        }
        self.frames += 1;
        let pipe = self.encoder.stdin.as_mut().ok_or("the film is closed")?;
        pipe.write_all(rgb).map_err(|e| e.to_string())
    }
    /// Waits for the file and says what is in it.
    pub fn end(mut self) -> Result<String, String> {
        drop(self.encoder.stdin.take());
        let status = self.encoder.wait().map_err(|e| e.to_string())?;
        status
            .success()
            .then(|| format!("film {} holds {} pictures", self.name, self.frames))
            .ok_or_else(|| format!("the film {} was not finished", self.name))
    }
}
