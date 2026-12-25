//! Where a check run spends its time.
use std::time::{Duration, Instant};

#[derive(Default)]
struct Sum(u32, Duration);
impl Sum {
    fn add(&mut self, since: Instant) {
        self.0 += 1;
        self.1 += since.elapsed();
    }
}

#[derive(Default)]
pub(super) struct Spent {
    loading: Option<Instant>,
    loads: Sum,
    drawn: Sum,
    unseen: Sum,
    pictures: Sum,
}
impl Spent {
    /// A room begins to load. The next frame ends it.
    pub(super) fn load(&mut self) {
        self.loading = Some(Instant::now());
    }
    pub(super) fn begin(&mut self) -> Instant {
        if let Some(since) = self.loading.take() {
            self.loads.add(since);
        }
        Instant::now()
    }
    pub(super) fn frame(&mut self, since: Instant, drawn: bool) {
        if drawn {
            self.drawn.add(since);
        } else {
            self.unseen.add(since);
        }
    }
    pub(super) fn picture(&mut self, since: Instant) {
        self.pictures.add(since);
    }
}
impl std::fmt::Display for Spent {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Time")?;
        for (name, Sum(count, time)) in [
            ("rooms loaded", &self.loads),
            ("frames drawn", &self.drawn),
            ("frames not drawn", &self.unseen),
            ("pictures written", &self.pictures),
        ] {
            write!(f, "   {count} {name} {:.1} s", time.as_secs_f32())?;
        }
        Ok(())
    }
}
