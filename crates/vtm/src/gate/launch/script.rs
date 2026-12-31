//! `--ui-script FILE` plays a text file against the interface in the
//! offscreen run. The pointer and the keys go through the device queue, so a
//! script sees the same delays, covers and focus rules as a player.
//! `ui-scripts/README.txt` lists the words.
use super::*;
mod expect;
mod film;
mod parse;
mod random;
mod report;
mod run;
mod start;
mod target;
#[cfg(test)]
mod tests;
mod watch;
pub(super) use target::{hit, place, reach, unit, zones};
pub(in crate::gate) use watch::painted;
pub(crate) use watch::whole;

/// What the load loop does after the script had its say.
pub(super) enum Flow {
    Go,
    Restart,
    Done,
}
/// The five shapes every window has to fit.
const SHAPES: [(u32, u32); 5] = [
    (1280, 720),
    (1280, 800),
    (1280, 960),
    (1680, 720),
    (2560, 720),
];
/// A frame of play at 50 pictures a second.
const STEP: u32 = 20;

pub(super) struct Script {
    lines: Vec<parse::Line>,
    /// The next line.
    at: usize,
    /// Where the shapes begin and which one is on.
    shape: Option<(usize, usize)>,
    setup: start::Setup,
    open: Option<Panel>,
    pub size: (u32, u32),
    pub step: u32,
    run: run::Run,
    report: report::Report,
    /// The film that runs, and how long the whole script has played.
    film: Option<film::Film>,
    played: u32,
    profile: Profile,
}
/// The private folder of the run. It holds nothing of the player and goes away
/// with the script, also after an error.
#[derive(Default)]
struct Profile(Option<PathBuf>);
impl Profile {
    /// Only a folder that the offscreen run made for itself counts.
    fn dir(&self) -> Option<&Path> {
        let dir = self.0.as_deref()?;
        let name = dir.file_name()?.to_string_lossy();
        // A file on its way would come back after the folder is empty.
        saver::flush();
        name.starts_with("mines-check-").then_some(dir)
    }
    /// Saves and switches of one part must not leak into the next.
    fn empty(&self) -> std::io::Result<()> {
        let Some(dir) = self.dir() else {
            return Ok(());
        };
        for f in std::fs::read_dir(dir)? {
            let f = f?.path();
            if f.is_dir() {
                std::fs::remove_dir_all(f)?;
            } else {
                std::fs::remove_file(f)?;
            }
        }
        Ok(())
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        if let Some(dir) = self.dir() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
impl Script {
    pub fn from_args(args: &[String]) -> Result<Option<Self>, String> {
        let Some(n) = args.iter().position(|a| a == "--ui-script") else {
            return Ok(None);
        };
        let file = args.get(n + 1).ok_or("Pass a file after --ui-script")?;
        if !args.iter().any(|a| a == "--verify") {
            return Err("--ui-script needs --verify".into());
        }
        let path = Path::new(file);
        let text = std::fs::read_to_string(path).map_err(|e| format!("ui-script {file}: {e}"))?;
        let lines = parse::read(&text).map_err(|e| format!("ui-script {file}, {e}"))?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        watch::turn(true);
        Ok(Some(Self {
            step: lines
                .iter()
                .find_map(|l| match l.cmd {
                    parse::Command::Step(ms) => Some(ms),
                    _ => None,
                })
                .unwrap_or(STEP),
            report: report::Report::new(&stem)?,
            lines,
            at: 0,
            shape: None,
            setup: Default::default(),
            open: None,
            size: SIZE,
            run: Default::default(),
            film: None,
            played: 0,
            profile: Profile::default(),
        }))
    }
    /// Whether this run plays on the new main screen.
    pub fn new_screen(&self) -> bool {
        self.setup.new_screen
    }
    /// Reads the opening lines and hands the load loop its campaign.
    pub fn first(
        &mut self,
        saves: Option<&Path>,
        campaign: &mut Campaign,
        resume: &mut Option<resume::Quick>,
        startup: &mut bool,
        seed: &mut u64,
    ) -> Result<(), String> {
        // A new block of opening lines forgets the one before it.
        if self.lines.get(self.at).is_some_and(|l| l.cmd.opens()) {
            // Only the choice of the screen holds for the whole file.
            self.setup = start::Setup {
                new_screen: self.setup.new_screen,
                ..Default::default()
            };
        }
        while let Some(l) = self.lines.get(self.at)
            && l.cmd.opens()
        {
            self.setup.take(&l.cmd);
            self.at += 1;
        }
        if self.profile.0.is_none() {
            self.profile.0 = saves.map(Path::to_path_buf);
        }
        self.profile
            .empty()
            .map_err(|e| format!("the private profile cannot be emptied. {e}"))?;
        // The names of keys in a script are those of an English keyboard.
        vtm_platform::input::printed::learn(|_| None);
        let first = self.setup.first(saves)?;
        (*campaign, *resume) = (first.campaign, first.resume);
        (*startup, *seed) = (first.title, first.seed);
        self.open = first.open;
        self.run.rest();
        Ok(())
    }
    /// Called before every frame.
    pub fn before(&mut self, eng: &mut Engine) -> Result<Flow, String> {
        let live = eng.hooks.game.live();
        let Some(g) = eng.core.gate.as_mut() else {
            return Err("the game is gone".into());
        };
        let mut desk = run::Desk {
            g,
            h: live.as_ref(),
            input: &mut eng.core.input,
            now: eng.core.clock.last_reading(),
            step: self.step,
        };
        if let Some(p) = self.open.take()
            && let Some(h) = desk.h
        {
            desk.g.act(h, Action::Open(p));
            // On the new screen the window of the same name stands for it.
            if desk.g.panel != p && !desk.g.ui.windows.any() {
                return Err(format!("the panel {p:?} did not open. {}", desk.g.note));
            }
        }
        loop {
            if self.run.play(&mut desk, &mut self.report) {
                break;
            }
            let Some(l) = self.lines.get(self.at) else {
                if let Some((body, n)) = self.shape
                    && n + 1 < SHAPES.len()
                {
                    self.shape = Some((body, n + 1));
                    self.size = SHAPES[n + 1];
                    self.report.shape = Some(self.size);
                    self.at = body;
                    self.run.rest();
                    return Ok(Flow::Restart);
                }
                return Ok(Flow::Done);
            };
            // A new starting point in the middle of a file begins again.
            if l.cmd.opens() {
                return Ok(Flow::Restart);
            }
            self.at += 1;
            self.report.line = l.no;
            self.report.text.clone_from(&l.text);
            match l.cmd {
                parse::Command::Size(w, h) => {
                    self.size = (w, h);
                    self.run.settle();
                }
                parse::Command::Shapes => {
                    self.shape = Some((self.at, 0));
                    self.size = SHAPES[0];
                    self.report.shape = Some(self.size);
                    self.run.settle();
                }
                _ => self.run.begin(&l.cmd, &mut desk, &mut self.report),
            }
        }
        let shot = self.run.shot.is_some();
        desk.g.hud.views.capture = shot;
        eng.core.want_capture = shot || self.rolls();
        Ok(Flow::Go)
    }
    /// Called after every frame, before anybody else looks at the picture.
    pub fn after(&mut self, eng: &mut Engine) -> Result<(), String> {
        if let Some(g) = eng.core.gate.as_mut() {
            self.run.painted(g, &mut self.report);
        }
        let shot = self.run.shot.take();
        if shot.is_some() || self.rolls() {
            let cap = eng.core.take_capture().ok_or("Missing GPU capture")?;
            if let Some(name) = shot {
                let png =
                    encode_png_rgb(cap.width, cap.height, &cap.rgb).map_err(|e| e.to_string())?;
                self.report.picture(&name, &png)?;
            }
            self.roll((cap.width, cap.height), &cap.rgb)?;
        }
        if self.run.film == Some(None) {
            self.cut()?;
        }
        self.played += self.step;
        Ok(())
    }
    /// Whether the next frame belongs into a film.
    fn rolls(&self) -> bool {
        match &self.run.film {
            Some(change) => change.is_some(),
            None => self.film.is_some(),
        }
    }
    fn roll(&mut self, size: (u32, u32), rgb: &[u8]) -> Result<(), String> {
        if let Some(name) = self.run.film.take_if(|f| f.is_some()).flatten() {
            self.cut()?;
            let file = self.report.film(&name);
            self.film = Some(film::Film::open(&name, file, size, self.step)?);
            self.report
                .say(&format!("film {name} begins at {} ms", self.played));
        }
        self.film.as_mut().map_or(Ok(()), |f| f.add(size, rgb))
    }
    fn cut(&mut self) -> Result<(), String> {
        self.run.film = None;
        if let Some(film) = self.film.take() {
            let what = film.end()?;
            self.report.say(&what);
        }
        Ok(())
    }
    /// A game that closes early must not pass with the rest unread.
    fn unplayed(&self) -> Option<String> {
        let shapes = self.shape.is_some_and(|(_, n)| n + 1 < SHAPES.len());
        let next = self.lines.get(self.at).map(|l| l.no);
        match next {
            Some(no) => Some(format!("the game closed before line {no}")),
            None if shapes => Some("the game closed before the last shape".into()),
            None if self.run.asks() => Some("the game closed before the answer".into()),
            None => None,
        }
    }
    /// The last lines of the run. An error makes the program end with 1.
    pub fn finish(mut self) -> Result<(), String> {
        watch::turn(false);
        self.cut()?;
        if let Some(why) = self.unplayed() {
            self.report.fail(&why);
        }
        self.report.finish()
    }
}
