//! Collects what a run found out, on the console and below target/ui-script.
use std::path::PathBuf;
use std::time::Duration;

pub(super) struct Report {
    dir: PathBuf,
    pub line: usize,
    pub text: String,
    pub shape: Option<(u32, u32)>,
    failed: usize,
    lines: Vec<String>,
}
impl Report {
    pub fn new(script: &str) -> Result<Self, String> {
        let dir = PathBuf::from("target/ui-script").join(script);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self {
            dir,
            line: 0,
            text: String::new(),
            shape: None,
            failed: 0,
            lines: vec![],
        })
    }
    #[cfg(test)]
    pub fn failures(&self) -> usize {
        self.failed
    }
    #[cfg(test)]
    pub fn bare() -> Self {
        Self {
            dir: PathBuf::new(),
            line: 0,
            text: String::new(),
            shape: None,
            failed: 0,
            lines: vec![],
        }
    }
    fn place(&self) -> String {
        match self.shape {
            Some((w, h)) => format!("line {} at {w}x{h}", self.line),
            None => format!("line {}", self.line),
        }
    }
    pub fn say(&mut self, s: &str) {
        let s = format!("{}: {s}", self.place());
        println!("{s}");
        self.lines.push(s);
    }
    pub fn fail(&mut self, why: &str) {
        self.failed += 1;
        let s = format!("FAILED {}: {}   ({why})", self.place(), self.text);
        println!("{s}");
        self.lines.push(s);
    }
    pub fn film(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.mp4"))
    }
    pub fn picture(&mut self, name: &str, png: &[u8]) -> Result<(), String> {
        let file = match self.shape {
            Some((w, h)) => format!("{name}-{w}x{h}.png"),
            None => format!("{name}.png"),
        };
        let path = self.dir.join(file);
        std::fs::write(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
        self.say(&format!("picture {}", path.display()));
        Ok(())
    }
    pub fn finish(mut self) -> Result<(), String> {
        let end = verdict(self.failed);
        self.lines.push(end.clone());
        let path = self.dir.join("report.txt");
        let written = std::fs::write(&path, self.lines.join("\n") + "\n");
        println!("{end}");
        written.map_err(|e| format!("{}: {e}", path.display()))?;
        if self.failed == 0 { Ok(()) } else { Err(end) }
    }
}
pub(super) fn verdict(failed: usize) -> String {
    if failed == 0 {
        "ui-script: ok".into()
    } else {
        format!("ui-script: {failed} failed")
    }
}
pub(super) fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}
/// Mean, middle, the slowest twentieth and the worst, in milliseconds.
pub(super) fn spread(times: &[Duration]) -> String {
    if times.is_empty() {
        return "no pictures".into();
    }
    let mut t: Vec<f64> = times.iter().map(|d| ms(*d)).collect();
    t.sort_by(f64::total_cmp);
    let mean = t.iter().sum::<f64>() / t.len() as f64;
    let at = |q: usize| t[(t.len() - 1) * q / 100];
    format!(
        "mean {mean:.2}, median {:.2}, p95 {:.2}, max {:.2} ms",
        at(50),
        at(95),
        at(100)
    )
}
