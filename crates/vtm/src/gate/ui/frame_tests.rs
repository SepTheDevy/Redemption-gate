//! The order of a frame: wait for the display, read the input, update, draw, present.
use super::super::{Campaign, Gate};
use crate::{
    clock::FrameClock,
    engine::Engine,
    hooks::{Capture, Ctx, Host, HostState, Mode, Presenter, RunOptions},
};
use render::device::{RenderDevice, VSync};
use std::{cell::RefCell, rc::Rc, time::Instant};
use vtm_platform::{
    input::{Injection, Input, InputConfig},
    time::Clock,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Wait,
    Input((i32, i32)),
    Picture((i32, i32)),
}
type Steps = Rc<RefCell<Vec<Step>>>;

struct Hand(Steps, i32);
impl Host for Hand {
    fn pump(&mut self, input: &mut Input, time_ms: u32) -> HostState {
        self.1 += 7;
        let (x, y) = (self.1, 2 * self.1);
        input.inject(Injection::MouseMove { x, y }, time_ms);
        self.0.borrow_mut().push(Step::Input(input.cursor()));
        HostState {
            close_requested: false,
            active: true,
        }
    }
}

struct Screen(Steps);
impl Presenter for Screen {
    fn captures(&self) -> bool {
        false
    }
    fn await_picture(&mut self) {
        self.0.borrow_mut().push(Step::Wait);
    }
    fn present(&mut self, ctx: &mut Ctx, _: Option<&[u8]>, _: bool) -> Option<Capture> {
        self.0.borrow_mut().push(Step::Picture(ctx.input.cursor()));
        None
    }
}

fn frames(gate: bool) -> Vec<Step> {
    let steps = Steps::default();
    let mut hooks = crate::stubs::placeholder_hooks();
    hooks.host = Box::new(Hand(steps.clone(), 0));
    hooks.presenter = Box::new(Screen(steps.clone()));
    let mut eng = Engine::new(
        FrameClock::start(Clock::real()),
        Input::new(InputConfig::default()),
        RunOptions::default(),
        hooks,
    );
    eng.core.gate = gate.then(|| {
        let mut g = Gate::new(3, Campaign::default(), None);
        g.verify_fast = false;
        g
    });
    eng.core.mode = Mode::Game;
    for _ in 0..4 {
        assert!(eng.frame());
    }
    steps.take()
}

#[test]
fn a_picture_shows_the_input_read_after_the_wait_for_it() {
    let steps = frames(true);
    assert_eq!(steps.len(), 12, "{steps:?}");
    for f in steps.chunks(3) {
        let [Step::Wait, Step::Input(hand), Step::Picture(seen)] = f else {
            panic!("wrong order {f:?}");
        };
        assert_eq!(hand, seen);
    }
    // The original modes keep their frame.
    assert!(!frames(false).contains(&Step::Wait));
}

/// A real surface of a window that is never shown: every choice of vertical sync, size changes between the wait
/// and the present, and the age of the input when its picture is handed over.
#[test]
#[ignore = "Needs a graphics card."]
fn a_window_waits_first_in_every_sync_mode() {
    use vtm_platform::window::{Window, WindowConfig};
    let mut wc = WindowConfig::new("frame check", 640, 360);
    wc.hidden = true;
    wc.keep_active = true;
    let w = Window::open(&wc).unwrap();
    let size = w.pixel_size();
    // SAFETY: the window outlives the device (declared before it).
    let mut dev = unsafe {
        render::wgpu_device::WgpuDevice::new_with_window(&w, size, 640, 360, Default::default())
    }
    .unwrap();
    let measure = |dev: &mut render::wgpu_device::WgpuDevice, early: bool| {
        let (mut age, mut whole) = (0., Instant::now());
        for n in 0..90 {
            if n == 30 {
                (age, whole) = (0., Instant::now());
            }
            if early {
                dev.await_picture();
            }
            let read = Instant::now();
            // The frame's own work.
            std::thread::sleep(std::time::Duration::from_millis(3));
            dev.clear(
                None,
                render::device::ClearFlags {
                    target: true,
                    ..Default::default()
                },
                Default::default(),
                1.,
                0,
            );
            dev.present().unwrap();
            age += read.elapsed().as_secs_f32() * 1000. / 60.;
        }
        (age, whole.elapsed().as_secs_f32() * 1000. / 60.)
    };
    let (age, frame) = measure(&mut dev, false);
    eprintln!("before    input age {age:.1} ms, frame {frame:.1} ms");
    for v in VSync::ALL {
        let offered = dev.offers_sync(v);
        dev.set_sync(v);
        let (age, frame) = measure(&mut dev, true);
        eprintln!("{v:?} offered {offered}: input age {age:.1} ms, frame {frame:.1} ms");
        // A change between the wait and the present must not use the old picture.
        dev.await_picture();
        dev.set_output((700, 400 + v as u32), [0, 0, 700, 400]);
        dev.present().unwrap();
        dev.await_picture();
        dev.set_sync(if v == VSync::On {
            VSync::Off
        } else {
            VSync::On
        });
        dev.present().unwrap();
        dev.set_sync(v);
    }
    drop(dev);
    drop(w);
}
