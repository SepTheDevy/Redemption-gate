//! The small picture beside a save.
//!
//! The drawing side hands over one finished picture of the game. The writer
//! makes it small and stores it, so the game never waits. A picture belongs
//! to a save only while it is the newer of the two: an older build that
//! replaces the save without a picture leaves none that would be wrong.
use super::super::{Gate, Panel, saver};
use super::{FRESH, file_name, own};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Rows from the top, four bytes per pixel: red, green, blue and 255.
pub(in crate::gate) type Shot = crate::hd::Png;

/// The size of a stored picture never goes past this.
pub(super) const SIZE: (u32, u32) = (640, 400);

/// So long after an arrival nobody is photographed for the autosave.
const SETTLED: Duration = Duration::from_millis(1500);
/// The most that one picture counts for it. On a computer that still loads,
/// seconds pass with hardly a picture, and nobody stands in his light yet.
pub(super) const STEP: Duration = Duration::from_millis(50);

/// Beside the save, with the same name.
pub(super) fn file(save: &Path) -> PathBuf {
    save.with_extension("png")
}

/// Every small pixel is the average of all pixels below it.
pub(super) fn shrink(width: u32, height: u32, rgb: &[u8]) -> Option<Shot> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgb.len() != w.checked_mul(h)?.checked_mul(3)? {
        return None;
    }
    let scale = (SIZE.0 as f64 / width as f64)
        .min(SIZE.1 as f64 / height as f64)
        .min(1.);
    let small = |n: u32| ((n as f64 * scale).round() as usize).max(1);
    let (sw, sh) = (small(width), small(height));
    let mut rgba = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        let rows = y * h / sh..((y + 1) * h / sh).max(y * h / sh + 1);
        for x in 0..sw {
            let (from, to) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1));
            let mut sum = [0u64; 3];
            for row in rows.clone() {
                for p in rgb[(row * w + from) * 3..(row * w + to) * 3].chunks_exact(3) {
                    for (s, &c) in sum.iter_mut().zip(p) {
                        *s += u64::from(c);
                    }
                }
            }
            let n = (rows.len() * (to - from)) as u64;
            rgba.extend(sum.map(|s| ((s + n / 2) / n) as u8));
            rgba.push(255);
        }
    }
    Some(Shot {
        width: sw as u32,
        height: sh as u32,
        rgba,
    })
}

pub(super) fn encode(s: &Shot) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, s.width, s.height);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(&s.rgba))
        .map_err(|e| e.to_string())?;
    Ok(out)
}
/// None for anything that is not one of our small pictures.
pub(super) fn decode(bytes: &[u8]) -> Option<Shot> {
    // The size stands in the first bytes. A huge one must not be unpacked.
    let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if side(16)? > SIZE.0 || side(20)? > SIZE.1 {
        return None;
    }
    crate::hd::read_png(bytes).ok()
}

impl Gate {
    /// A save was written and has no picture yet.
    pub(super) fn wish_picture(&mut self, slot: usize) {
        let still = self.world_hidden();
        let s = &mut self.desk.slots;
        if slot == 0 {
            if s.autosaved.is_some_and(|t| t.elapsed() < FRESH) {
                return;
            }
            s.autosaved = Some(Instant::now());
            s.seen = Duration::ZERO;
        } else if slot != 1 && !own(slot) {
            return;
        }
        match (&s.view, &s.dir) {
            // The window that saved hides the world, so its picture was taken before.
            (Some(view), Some(dir)) if still => {
                store(dir, vec![slot], view.clone());
                s.stale = true;
            }
            _ if !s.bare.contains(&slot) => s.bare.push(slot),
            _ => {}
        }
    }
    /// A window that stops the world lies over it, so the picture taken
    /// before it opened still shows the game.
    pub(super) fn world_hidden(&self) -> bool {
        self.panel != Panel::World || (self.awake() && !self.ui.windows.world_runs(false, false))
    }
    /// Before a window opens that can save: asks for a picture of the world.
    pub(in crate::gate) fn ask_picture(&mut self) {
        self.desk.slots.asked = true;
    }
    /// True if the next finished picture should be handed over.
    pub(in crate::gate) fn wants_picture(&self) -> bool {
        let s = &self.desk.slots;
        // A place needs a moment until everybody stands in the right light.
        // Only the autosave of the arrival is that early.
        let early = s.autosaved.is_some() && s.seen < SETTLED;
        let bare = s.bare.iter().any(|&slot| slot != 0 || !early);
        self.panel == Panel::World && !self.startup && (s.asked || bare)
    }
    /// Once a frame, when the world is drawn and the interface is not: takes
    /// an ordered picture of it, or orders one. Never waits for the card.
    pub(crate) fn hand_scene(&mut self, dev: &mut dyn render::device::RenderDevice) {
        let arrived = dev.take_scene().map(|p| (p.width, p.height, p.rgb));
        if self.scene_arrived(arrived) {
            dev.ask_scene();
        }
    }
    /// Takes a picture that is wanted. True when one should be ordered.
    pub(super) fn scene_arrived(&mut self, picture: Option<(u32, u32, Vec<u8>)>) -> bool {
        if !self.wants_picture() {
            return false;
        }
        match picture {
            Some((width, height, rgb)) => {
                self.hand_picture(width, height, rgb);
                false
            }
            None => true,
        }
    }
    /// The finished picture of the game, rows from the top, three bytes per
    /// pixel. Returns at once.
    pub(in crate::gate) fn hand_picture(&mut self, width: u32, height: u32, rgb: Vec<u8>) {
        let s = &mut self.desk.slots;
        s.asked = false;
        let slots = std::mem::take(&mut s.bare);
        let Some(dir) = s.dir.clone() else { return };
        s.viewed = Some(Instant::now());
        s.stale |= !slots.is_empty();
        let (tx, rx) = mpsc::channel();
        s.shots.push(rx);
        let _ = saver::act(&dir, move |dir| {
            let shot = Arc::new(shrink(width, height, &rgb).ok_or("Not a picture.")?);
            let _ = tx.send(shot.clone());
            write(dir, &slots, &shot)
        });
    }
}
fn store(dir: &Path, slots: Vec<usize>, shot: Arc<Shot>) {
    let _ = saver::act(dir, move |dir| write(dir, &slots, &shot));
}
/// A save without its picture is still a good save, so a fault is only logged.
fn write(dir: &Path, slots: &[usize], shot: &Shot) -> Result<(), String> {
    if slots.is_empty() {
        return Ok(());
    }
    let bytes = encode(shot)?;
    for &n in slots {
        let name = file_name(n);
        let path = file(&dir.join(&name));
        if let Err(e) = saver::replace(&path, &bytes) {
            log::warn!("No picture for {name}. {e}");
        }
    }
    Ok(())
}
