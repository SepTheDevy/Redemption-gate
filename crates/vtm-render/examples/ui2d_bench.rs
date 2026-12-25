//! Times the interface list: building, comparing, sending and drawing 500, 2,000 and 5,000 rectangles.
//!
//! ```text
//! cargo run --release -p vtm-render --example ui2d_bench                 times on the graphics card
//! cargo run --release -p vtm-render --example ui2d_bench -- page.ppm     the test page by the processor painter
//! ```

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use vtm_render::ui2d::soft::Picture;
use vtm_render::ui2d::{UiFrame, UiTexture, UiTextures, premultiply};
use vtm_render::{RenderDevice, WgpuDevice, wgpu};

const ROUNDS: usize = 300;
const WHITE: u32 = 0xffff_ffff;

struct Sheets {
    letters: UiTexture,
    marble: UiTexture,
}

/// Soft dots in place of letters, and grey noise in place of marble.
fn sheets(t: &mut UiTextures) -> Sheets {
    let dot = |i: u32| {
        let (x, y) = ((i % 1024 % 16) as f32 - 7.5, (i / 1024 % 16) as f32 - 7.5);
        let cover = (6. - x.hypot(y) + 0.5).clamp(0., 1.);
        ((cover * 255.) as u32) << 24 | 0xff_ffff
    };
    let letters: Vec<u32> = (0..1024 * 1024).map(dot).collect();
    let grain = |i: u32| {
        let v = (i.wrapping_mul(2_654_435_761) >> 27) + 24;
        0xff00_0000 | (v * 0x01_0101)
    };
    let marble: Vec<u32> = (0..512 * 512).map(grain).collect();
    let mut make = |side, argb: &[u32]| t.create(side, side, premultiply(argb)).expect("sheet");
    Sheets {
        letters: make(1024, &letters),
        marble: make(512, &marble),
    }
}

/// Panels of fifty rectangles each: a clip, marble, a frame, a timer and rows of letters.
fn page(f: &mut UiFrame, s: &Sheets, size: (u32, u32), count: usize, turn: f32) {
    f.begin(size);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let panels = count.div_ceil(50);
    let columns = (panels as f32 * w / h).sqrt().ceil().max(1.);
    let rows = (panels as f32 / columns).ceil();
    let (pw, ph) = ((w / columns).floor(), (h / rows).floor());
    for i in 0..panels {
        let x = (i as f32 % columns) * pw;
        let y = (i as f32 / columns).floor() * ph;
        let r = [x + 4., y + 4., pw - 8., ph - 8.];
        f.shadow(r, 6., 8., 0xa000_0000);
        f.tile(s.marble, r, [0.; 2], 1., WHITE);
        f.rounded(r, 6., 0x6010_0408, 1., 0xffc8_a050);
        f.push_clip(r);
        f.arc([x + 26., y + 26.], 14., 4., 0., turn * TAU, 0xffb0_1e39);
        let line = ((pw - 60.) / 11.).floor().max(1.) as usize;
        for k in 0..45 {
            let at = [
                x + 48. + (k % line) as f32 * 11.,
                y + 10. + (k / line) as f32 * 18.,
            ];
            let part = [(k % 64) as f32 * 16., (k / 64) as f32 * 16., 16., 16.];
            f.sprite(s.letters, part, [at[0], at[1], 16., 16.], 0xffe8_dcc0);
        }
        f.pop_clip();
    }
}

/// The middle of `ROUNDS` runs.
fn middle(mut run: impl FnMut(usize) -> Duration) -> f64 {
    let mut all: Vec<_> = (0..ROUNDS).map(&mut run).collect();
    all.sort();
    all[ROUNDS / 2].as_secs_f64() * 1e6
}

fn timed(f: impl FnOnce()) -> Duration {
    let start = Instant::now();
    f();
    start.elapsed()
}

fn wait(d: &WgpuDevice) {
    let _ = d.wgpu().0.poll(wgpu::PollType::wait_indefinitely());
}

fn bench(size: (u32, u32)) {
    let mut d = match WgpuDevice::new_offscreen(size.0, size.1, Default::default()) {
        Ok(d) => d,
        Err(e) => return println!("no graphics card: {e}"),
    };
    let mut t = UiTextures::new();
    let s = sheets(&mut t);
    println!("{} x {}, microseconds, middle of {ROUNDS}", size.0, size.1);
    println!(
        "rects  batches  KiB  build  compare  draw same  draw timers  draw all new  card at most"
    );
    for count in [500, 2000, 5000] {
        let mut f = UiFrame::new();
        let build = middle(|i| timed(|| page(&mut f, &s, size, count, i as f32 / 300.)));
        let last = f.clone();
        let mut same = true;
        let compare = middle(|_| timed(|| same &= std::hint::black_box(&f) == &last));
        assert!(same);
        let mut draw = |f: &UiFrame| {
            let took = timed(|| assert!(d.draw_ui(f, &t)));
            wait(&d);
            took
        };
        draw(&f);
        let still = middle(|_| draw(&f));
        let timers = middle(|i| {
            page(&mut f, &s, size, count, i as f32 / 300.);
            draw(&f)
        });
        // Every corner somewhere else: less room for the panels every other time.
        let all = middle(|i| {
            let size = [(size.0 - 64, size.1 - 64), size][i % 2];
            page(&mut f, &s, size, count, 0.5);
            draw(&f)
        });
        // Many draws in one go: the card is the slow one, or the time is an upper limit.
        let many = timed(|| {
            for _ in 0..ROUNDS {
                d.draw_ui(&f, &t);
            }
            wait(&d);
        });
        println!(
            "{count:5}  {:7}  {:3}  {build:5.0}  {compare:7.0}  {still:9.0}  {timers:11.0}  {all:12.0}  {:12.0}",
            f.batches().len(),
            f.bytes() / 1024,
            many.as_secs_f64() * 1e6 / ROUNDS as f64,
        );
    }
}

fn main() -> std::io::Result<()> {
    if let Some(path) = std::env::args().nth(1) {
        let mut t = UiTextures::new();
        let s = sheets(&mut t);
        let mut f = UiFrame::new();
        page(&mut f, &s, (960, 540), 400, 0.7);
        let mut p = Picture::filled(960, 540, 0xff40_4858);
        p.paint(&f, &t);
        let mut out = format!("P6 {} {} 255\n", p.width, p.height).into_bytes();
        out.extend(p.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
        return std::fs::write(path, out);
    }
    bench((2560, 1440));
    bench((3840, 2160));
    Ok(())
}
