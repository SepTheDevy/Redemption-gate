//! The only way a file of a save folder reaches the disk.
//!
//! The game hands over a finished snapshot and goes on. One thread turns it
//! into bytes, writes them beside the target, waits for the disk and renames
//! the result over the old file, so a crash never leaves half a save. Files are
//! written in the order they were handed over. Whoever reads one waits first.
use super::{Gate, Panel, Phase, campaign::Campaign, resume};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// Small changes that follow each other closely share one write.
const QUIET: Duration = Duration::from_millis(500);
/// Steady changes never keep the disk waiting longer than this.
const LATEST: Duration = Duration::from_secs(3);

type Bytes = Result<Vec<u8>, String>;
type Make = Box<dyn FnOnce() -> Bytes + Send>;
type Work = Box<dyn FnOnce(&Path) -> Result<(), String> + Send>;
type Reply = mpsc::Sender<Result<(), String>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum When {
    /// After a short pause, together with whatever changes until then.
    Soon,
    /// As soon as the writer is free.
    Now,
}

/// How a write ended that nobody waited for.
#[derive(Debug)]
pub(super) struct Outcome {
    pub path: PathBuf,
    pub result: Result<(), String>,
}

struct Job {
    path: PathBuf,
    work: Work,
    /// The oldest change that is not on disk yet.
    since: Instant,
    last: Instant,
    urgent: bool,
    reply: Option<Reply>,
}
impl Job {
    fn due(&self, quiet: Duration) -> Instant {
        if self.urgent {
            self.since
        } else {
            (self.last + quiet).min(self.since + LATEST)
        }
    }
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    busy: Option<PathBuf>,
    done: VecDeque<Outcome>,
    closing: bool,
}
struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    quiet: Duration,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wait<'a>(&self, q: MutexGuard<'a, Queue>) -> MutexGuard<'a, Queue> {
        self.changed.wait(q).unwrap_or_else(|e| e.into_inner())
    }
    fn run(&self) {
        let mut q = self.lock();
        loop {
            // An urgent file takes along everything that was handed over before it.
            let Some(due) = q.jobs.iter().map(|j| j.due(self.quiet)).min() else {
                if q.closing {
                    return;
                }
                q = self.wait(q);
                continue;
            };
            let left = due.saturating_duration_since(Instant::now());
            if !q.closing && !left.is_zero() {
                q = self
                    .changed
                    .wait_timeout(q, left)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
                continue;
            }
            let Some(job) = q.jobs.pop_front() else {
                continue;
            };
            q.busy = Some(job.path.clone());
            drop(q);
            let result = finish(&job.path, job.work);
            if let Err(e) = &result {
                log::error!("Cannot write {}. {e}", job.path.display());
            }
            q = self.lock();
            q.busy = None;
            if let Some(reply) = job.reply {
                let _ = reply.send(result);
            } else {
                // Nobody collects these without a game, for example in tests.
                if q.done.len() == 64 {
                    q.done.pop_front();
                }
                q.done.push_back(Outcome {
                    path: job.path,
                    result,
                });
            }
            self.changed.notify_all();
        }
    }
}

pub(super) struct Writer {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Writer {
    fn new(quiet: Duration) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            changed: Condvar::new(),
            quiet,
        });
        let own = shared.clone();
        let thread = std::thread::Builder::new()
            .name("saves".into())
            .spawn(move || own.run())
            .map_err(|e| log::error!("Saves are written without a thread of their own. {e}"))
            .ok();
        Self { shared, thread }
    }
    fn hand_over(&self, path: &Path, when: When, make: Make, reply: Option<Reply>) {
        let now = Instant::now();
        let mut job = Job {
            path: full(path),
            work: Box::new(move |path| replace(path, &make()?)),
            since: now,
            last: now,
            urgent: when == When::Now,
            reply,
        };
        let mut q = self.shared.lock();
        // The newer state takes over the deadline, but not the place: all that
        // was handed over in between must still reach the disk before it.
        if let Some(k) = q
            .jobs
            .iter()
            .rposition(|j| j.path == job.path)
            .filter(|k| q.jobs[*k].reply.is_none())
            && let Some(old) = q.jobs.remove(k)
        {
            job.since = old.since;
            job.urgent |= old.urgent;
        }
        self.queue(q, job);
    }
    fn queue(&self, mut q: MutexGuard<'_, Queue>, job: Job) {
        q.jobs.push_back(job);
        if self.thread.is_none() {
            q.closing = true;
            drop(q);
            self.shared.run();
        } else {
            self.shared.changed.notify_all();
        }
    }
    fn put(&self, path: &Path, when: When, make: Make) {
        self.hand_over(path, when, make, None);
    }
    /// Writes in the same order as all others and waits for the result.
    fn now(&self, path: &Path, make: Make) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.hand_over(path, When::Now, make, Some(tx));
        rx.recv()
            .unwrap_or_else(|_| Err("The writer has stopped.".into()))
    }
    /// Work on a file that is no new content for it. All that waits for the
    /// same file is written first instead of being replaced.
    fn act(&self, path: &Path, work: Work) -> mpsc::Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        let now = Instant::now();
        let job = Job {
            path: full(path),
            work,
            since: now,
            last: now,
            urgent: true,
            reply: Some(tx),
        };
        self.queue(self.shared.lock(), job);
        rx
    }
    fn wait_for(&self, of: impl Fn(&Path) -> bool) {
        let mut q = self.shared.lock();
        loop {
            let mut open = q.busy.as_deref().is_some_and(&of);
            for j in q.jobs.iter_mut().filter(|j| of(&j.path)) {
                j.urgent = true;
                open = true;
            }
            if !open {
                return;
            }
            self.shared.changed.notify_all();
            q = self.shared.wait(q);
        }
    }
    fn settle(&self, path: &Path) {
        let path = full(path);
        self.wait_for(|p| p == path);
    }
    fn flush(&self) {
        self.wait_for(|_| true);
    }
    fn hurry(&self) {
        for j in &mut self.shared.lock().jobs {
            j.urgent = true;
        }
        self.shared.changed.notify_all();
    }
    fn take(&self, dir: &Path) -> Vec<Outcome> {
        let mut q = self.shared.lock();
        if q.done.is_empty() {
            return Vec::new();
        }
        let dir = full(dir);
        let (own, rest) = std::mem::take(&mut q.done)
            .into_iter()
            .partition(|o: &Outcome| o.path.parent() == Some(&dir));
        q.done = rest;
        Vec::from(own)
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.shared.changed.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn full(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.into())
}

/// A panic in here must not leave a reader waiting for ever.
fn finish(path: &Path, work: Work) -> Result<(), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(path)))
        .unwrap_or_else(|_| Err("The state could not be prepared.".into()))
}

/// The unfinished file. A second game in the same folder has another one.
pub(super) fn unfinished(path: &Path) -> PathBuf {
    path.with_extension(format!("{}.tmp", std::process::id()))
}

/// A virus scanner or a backup may hold a file for a moment.
pub(super) fn patient<T>(mut act: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for pause in [20, 60, 180, 500, 1200] {
        match act() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(pause));
            }
            result => return result,
        }
    }
    act()
}

/// The bytes must be on the disk before the file takes its name. Otherwise a
/// power cut can leave an empty file where the old save was.
pub(super) fn write_through(mut file: std::fs::File, data: &[u8]) -> std::io::Result<()> {
    file.write_all(data)?;
    file.sync_all()
}

/// The old file stays whole until the new one is complete on the disk.
pub(super) fn replace(path: &Path, data: &[u8]) -> Result<(), String> {
    replace_by(path, |f| write_through(f, data))
}
pub(super) fn replace_by(
    path: &Path,
    fill: impl FnOnce(std::fs::File) -> std::io::Result<()>,
) -> Result<(), String> {
    let tmp = unfinished(path);
    std::fs::File::create(&tmp)
        .and_then(fill)
        .and_then(|()| patient(|| std::fs::rename(&tmp, path)))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
}

static WRITER: LazyLock<Writer> = LazyLock::new(|| Writer::new(QUIET));

pub(super) fn put(path: &Path, when: When, make: impl FnOnce() -> Bytes + Send + 'static) {
    WRITER.put(path, when, Box::new(make));
}
pub(super) fn now(
    path: &Path,
    make: impl FnOnce() -> Bytes + Send + 'static,
) -> Result<(), String> {
    WRITER.now(path, Box::new(make))
}
/// Runs beside the game, after everything handed over before it. The result
/// arrives in the receiver. The work must not wait for the writer.
pub(super) fn act(
    path: &Path,
    work: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> mpsc::Receiver<Result<(), String>> {
    WRITER.act(path, Box::new(work))
}
/// Every reader of a save folder calls this first.
pub(super) fn settle(path: &Path) {
    WRITER.settle(path);
}
pub(super) fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    settle(path);
    patient(|| std::fs::read(path))
}
pub(super) fn flush() {
    WRITER.flush();
}
pub(super) fn bytes(state: &impl Serialize) -> Bytes {
    serde_json::to_vec_pretty(state).map_err(|e| e.to_string())
}

/// Lives as long as the game and brings every waiting file to the disk, also
/// when the game ends with an error or a panic.
pub(super) struct Guard(());
impl Guard {
    pub(super) fn new() -> Self {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            before(info);
            // The rest of the game may not survive long enough for the guard.
            if std::thread::current().name() != Some("saves") {
                flush();
            }
        }));
        Self(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        flush();
    }
}

/// What the player was doing. A change of it closes a chapter for the disk.
#[derive(Clone, PartialEq)]
pub(super) struct Beat {
    phase: Phase,
    panel: std::mem::Discriminant<Panel>,
    turn: (u32, usize, u32),
}

impl Beat {
    fn of(g: &Gate) -> Self {
        Self {
            phase: g.phase,
            panel: std::mem::discriminant(&g.panel),
            turn: (g.round, g.turn, g.rules.steps),
        }
    }
}

impl Gate {
    /// Once per frame: a fight, a turn or a closed window sends waiting changes
    /// off at once, and finished files are reported.
    pub(super) fn tend_saves(&mut self) {
        self.tend_slots();
        let beat = Beat::of(self);
        if self.beat.as_ref() != Some(&beat) {
            self.beat = Some(beat);
            WRITER.hurry();
        }
        let Some(dir) = &self.saves else { return };
        for o in WRITER.take(dir) {
            self.report_save(o);
        }
    }
    /// Waits for every file and reports it, for checks that look at once.
    pub(super) fn settle_saves(&mut self) {
        flush();
        self.tend_saves();
        self.settle_slots();
    }
    fn report_save(&mut self, o: Outcome) {
        let name = o.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let slot = resume::SLOTS.iter().position(|s| *s == name);
        if slot == Some(0) {
            self.unsaved = o.result.is_err();
        }
        let error = o.result.err().map(|e| {
            if o.path.exists() {
                format!("The previous save is intact. {e}")
            } else {
                e
            }
        });
        if let Some(n) = slot {
            self.slot_written(n, error.as_deref());
        }
        match (slot, error) {
            (Some(0), Some(e)) => self.message(format!("Save failed. {e}")),
            (Some(1), None) => self.message("Quicksave written."),
            (Some(1), Some(e)) => self.message(format!("Quicksave failed. {e}")),
            (Some(n), e) if n > 1 => self.report_slot(n, e),
            (None, Some(e)) if name == "interface.json" => {
                self.display.message = format!("Could not save interface. {e}");
                self.note = self.display.message.clone();
            }
            (None, Some(e)) if name == "controls.json" => self.keys.save_failed(&e),
            _ => {}
        }
    }
}

impl Campaign {
    /// Hands the state over. It reaches the disk within a moment, together
    /// with the changes that follow at once.
    pub(super) fn save_soon(self, path: &Path) {
        let target = path.to_path_buf();
        put(path, When::Soon, move || self.prepare(&target));
    }
}

#[cfg(test)]
mod tests;
