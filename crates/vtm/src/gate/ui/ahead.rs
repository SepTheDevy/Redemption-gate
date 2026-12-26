//! Pictures that are made ahead by threads of their own. To find, open and
//! decode one icon of the game takes three milliseconds or more, and the
//! marble of a large screen twenty: both used to hold up the running game.
use super::{
    kit::{Files, Source},
    ornament, stock,
};
use std::sync::{
    Arc,
    mpsc::{Receiver, TryRecvError, channel},
};

/// The marble for one scale.
pub(super) type Stone = ((u32, u32), Vec<u8>);

/// Cores for the marble while the game goes on.
const CORES: usize = 4;

#[cfg(not(test))]
fn marble(scale: f32) -> Stone {
    ornament::marble(scale, CORES)
}

/// Every test sets up a screen of its own. They share one marble a scale:
/// painted anew for each of them it took most of the computer.
#[cfg(test)]
fn marble(scale: f32) -> Stone {
    use std::sync::{Mutex, OnceLock};
    type Made = Vec<(u32, Arc<OnceLock<Stone>>)>;
    static MADE: Mutex<Made> = Mutex::new(Vec::new());
    let bits = scale.to_bits();
    let one = {
        let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
        match made.iter().find(|m| m.0 == bits) {
            Some(m) => m.1.clone(),
            None => {
                made.push((bits, Arc::default()));
                made[made.len() - 1].1.clone()
            }
        }
    };
    one.get_or_init(|| ornament::marble(scale, CORES)).clone()
}

#[derive(Default)]
enum Icons {
    #[default]
    Idle,
    Coming(Receiver<(&'static str, Source)>),
    Done,
}

#[derive(Default)]
pub(super) struct Ahead {
    icons: Icons,
    /// The scale of the marble that was asked for last, and the marble as
    /// long as it is awaited.
    stone: Option<(u32, Option<Receiver<Stone>>)>,
}

impl Ahead {
    /// Starts to read the stock. Without a thread every icon is read when it
    /// is shown.
    fn start(files: Files) -> Icons {
        let Some(data) = files.0.map(Arc::clone) else {
            return Icons::Idle;
        };
        let (to, from) = channel();
        let read = move || {
            for name in stock::names() {
                let made = Source::load(Files(Some(&data)), name);
                if to.send((*name, made)).is_err() {
                    return;
                }
            }
        };
        let thread = std::thread::Builder::new().name("icons".into());
        match thread.spawn(read) {
            Ok(_) => Icons::Coming(from),
            Err(_) => Icons::Done,
        }
    }

    /// The next icon that is ready. Never waits.
    pub fn icon(&mut self, files: Files) -> Option<(&'static str, Source)> {
        if let Icons::Idle = self.icons {
            self.icons = Self::start(files);
        }
        let Icons::Coming(from) = &self.icons else {
            return None;
        };
        let next = from.try_recv();
        if let Err(TryRecvError::Disconnected) = next {
            self.icons = Icons::Done;
        }
        next.ok()
    }

    /// Asks for the marble of a scale, and returns it once when it is ready.
    /// Never waits. A marble for a scale that is gone is thrown away.
    pub fn stone(&mut self, scale: f32) -> Option<Stone> {
        let bits = scale.to_bits();
        if let Some((_, Some(from))) = &self.stone {
            let made = match from.try_recv() {
                Err(TryRecvError::Empty) => return None,
                made => made.ok(),
            };
            let (old, _) = self.stone.as_mut()?;
            if *old == bits {
                self.stone = Some((bits, None));
                return made;
            }
            self.stone = None;
        }
        if !matches!(self.stone, Some((old, _)) if old == bits) {
            let (to, from) = channel();
            let paint = move || to.send(marble(scale));
            let thread = std::thread::Builder::new().name("marble".into());
            self.stone = Some((bits, thread.spawn(paint).ok().map(|_| from)));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marble_comes_once_and_only_for_the_scale_in_use() {
        let mut ahead = Ahead::default();
        let mut wait = |scale: f32| {
            let start = std::time::Instant::now();
            loop {
                if let Some(made) = ahead.stone(scale) {
                    return Some(made);
                }
                // On a busy computer the painter gets its turn late.
                if start.elapsed().as_secs() > 120 {
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        assert_eq!(wait(0.5), Some(ornament::marble(0.5, 16)));
        // The size changed while the old one was still being painted.
        let mut ahead = Ahead::default();
        assert_eq!(ahead.stone(0.5), None);
        let start = std::time::Instant::now();
        let made = loop {
            if let Some(made) = ahead.stone(0.625) {
                break made;
            }
            assert!(start.elapsed().as_secs() < 120);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(made, ornament::marble(0.625, 16));
        // Once it is there nobody paints it again.
        for _ in 0..3 {
            assert_eq!(ahead.stone(0.625), None);
            assert!(matches!(ahead.stone, Some((_, None))));
        }
    }

    #[test]
    fn without_a_game_nothing_is_read() {
        let mut ahead = Ahead::default();
        assert!(ahead.icon(Files(None)).is_none());
        assert!(matches!(ahead.icons, Icons::Idle));
    }
}
