use super::*;
use vtm_platform::input::{DeviceInput, Injection, InputConfig, MouseEventKind};

#[test]
fn the_painted_pointer_is_the_fallback() {
    let mut p = Pointer {
        given: Some((Shape::default(), SIZE)),
        ..Default::default()
    };
    assert!(p.by_system(true, true, false));
    // A film, a scripted run, a camera drag.
    assert!(!p.by_system(false, true, false));
    assert!(!p.by_system(true, false, false));
    assert!(!p.by_system(true, true, true));
    p.refused = true;
    assert!(!p.by_system(true, true, false));
    p = Pointer::default();
    assert!(!p.by_system(true, true, false), "no picture yet");
}

#[test]
fn the_pointer_grows_with_the_window() {
    assert_eq!(pointer_size(720, 720), (23, 26));
    assert_eq!(pointer_size(1440, 720), (46, 52));
    assert_eq!(pointer_size(0, 720), (23, 26));
    assert_eq!(pointer_size(200, 720), (12, 12));
}

/// A press counts where it was made, also when the hand is elsewhere by the time the frame reads it.
#[test]
fn a_press_keeps_its_place_and_is_never_pushed_out() {
    let mut input = Input::new(InputConfig {
        buffer_moves: false,
        ..Default::default()
    });
    let to = |x, y| Injection::MouseMove { x, y };
    input.inject(to(100, 90), 0);
    input.inject(
        Injection::MouseButton {
            button: MouseButton::Left,
            down: true,
        },
        1,
    );
    // Far more movement than the buffer has places.
    for n in 0..600 {
        input.inject(to(101 + n % 300, 91 + n % 200), 2);
    }
    input.inject(
        Injection::MouseButton {
            button: MouseButton::Left,
            down: false,
        },
        3,
    );
    let got = input.take_mouse_events();
    assert!(!got.overflowed);
    let presses: Vec<_> = got.events.iter().map(|e| (e.kind, e.at)).collect();
    assert_eq!(
        presses,
        [
            (MouseEventKind::Button(MouseButton::Left, true), (100, 90)),
            (
                MouseEventKind::Button(MouseButton::Left, false),
                input.cursor()
            ),
        ]
    );
    assert_ne!(input.take_mouse_delta(), Default::default());
}

/// A free pointer is where the system says, without the drift of summed steps.
#[test]
fn a_free_pointer_follows_the_system() {
    let mut input = Input::new(InputConfig::default());
    assert!(input.wants_capture());
    input.set_free(true);
    assert!(!input.wants_capture());
    input.device(
        DeviceInput::MouseMotion {
            x: 321.,
            y: 123.,
            xrel: 500.,
            yrel: 0.,
        },
        0,
    );
    assert_eq!(input.cursor(), (321, 123));
}

#[test]
#[ignore = "Reads the pointer pictures from the player's installation."]
fn installed_pointers_have_pictures() {
    use crate::{data::GameData, gate::canvas::View, present::UiImages};
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut images = UiImages::new(GameData::open(std::path::Path::new(&root), None));
    let c = Canvas::new(
        &mut images,
        View {
            size: (1280, 720),
            scale: 1.,
            free: 1.,
            text: 1.,
            pointer: [0.; 2],
        },
    );
    for kind in [Kind::Point, Kind::Attack, Kind::Use] {
        for scale in [1, 2] {
            let (w, h) = (SIZE.0 * scale, SIZE.1 * scale);
            let p = c
                .pointer_picture(
                    Shape {
                        kind,
                        ..Shape::default()
                    },
                    (w, h),
                )
                .expect("A picture");
            assert_eq!(p.bgra.len(), (w * h * 4) as usize);
            let solid = |x: i32, y: i32| p.bgra[((y * w + x) * 4 + 3) as usize] > 0;
            let count = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
            assert!(
                count.filter(|&(x, y)| solid(x, y)).count() > 60,
                "{kind:?} is empty"
            );
            // The tip is at the top left, where the click counts.
            assert!(
                (0..8 * scale).any(|n| (0..=n).any(|x| solid(x, n - x))),
                "{kind:?} points elsewhere"
            );
        }
    }
}

/// Every kind has its own shape, points where it is clicked and gives way when
/// the button goes down.
#[test]
fn own_pointers_differ_and_point_at_their_tip() {
    for side in [26, 39, 58, 78] {
        let all = Kind::ALL.map(|k| draw::picture(k, false, side).ink);
        for (n, ink) in all.iter().enumerate() {
            let kind = Kind::ALL[n];
            let solid = |x: u32, y: u32| ink[((y * side + x) * 4 + 3) as usize] > 100;
            let [x, y] = draw::tip(kind).map(|v| (v * side as f32) as u32);
            assert!(solid(x, y) || solid(x + 1, y + 1), "{kind:?} at {side}");
            let far = |other: &Vec<u8>| {
                let off = ink.iter().zip(other).filter(|(a, b)| a.abs_diff(**b) > 60);
                off.count() as f32 / ink.len() as f32
            };
            let down = draw::picture(kind, true, side).ink;
            assert!(far(&down) > 0.02, "{kind:?} does not move when pressed");
            for (m, other) in all.iter().enumerate().skip(n + 1) {
                let other_kind = Kind::ALL[m];
                assert!(far(other) > 0.03, "{kind:?} looks like {other_kind:?}");
            }
        }
    }
}
