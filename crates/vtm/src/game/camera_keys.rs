//! The original camera keys. Redemption Gate has bindings of its own for the
//! same keys, so nothing may listen behind its back.
use vtm_game::camera::{LookKeys, follow::FollowKeys};
use vtm_platform::input::{Dik, Input, MouseButton};

/// The keys held in this frame. `live` is false while another view owns them.
pub(super) fn camera_keys(input: &Input, live: bool) -> (LookKeys, FollowKeys) {
    if !live {
        return Default::default();
    }
    let k = |d: Dik| input.key_down(d);
    (
        LookKeys {
            mouse_look: k(Dik::NUMPAD5) || k(Dik::X) || input.button_down(MouseButton::X2),
            head_look: k(Dik::Z) || input.button_down(MouseButton::X1),
        },
        FollowKeys {
            yaw_left: k(Dik::NUMPAD4),
            yaw_right: k(Dik::NUMPAD6),
            pitch_up: k(Dik::NUMPAD2),
            pitch_down: k(Dik::NUMPAD8),
            zoom_out: u8::from(k(Dik::MINUS)) + u8::from(k(Dik::SUBTRACT)),
            zoom_in: u8::from(k(Dik::EQUALS)) + u8::from(k(Dik::ADD)),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_platform::input::{Injection, InputConfig};

    #[test]
    fn the_gate_silences_the_original_camera() {
        let mut input = Input::new(InputConfig::default());
        for dik in [
            Dik::X,
            Dik::Z,
            Dik::NUMPAD5,
            Dik::NUMPAD4,
            Dik::NUMPAD6,
            Dik::NUMPAD2,
            Dik::NUMPAD8,
            Dik::MINUS,
            Dik::EQUALS,
        ] {
            input.inject(Injection::Key { dik, down: true }, 0);
        }
        let (look, keys) = camera_keys(&input, true);
        assert!(look.mouse_look && look.head_look);
        assert!(keys.yaw_left && keys.yaw_right && keys.pitch_up && keys.pitch_down);
        assert_eq!((keys.zoom_out, keys.zoom_in), (1, 1));
        assert_eq!(camera_keys(&input, false), Default::default());
    }

    #[test]
    fn side_buttons_belong_to_whoever_owns_the_view() {
        let mut input = Input::new(InputConfig::default());
        for button in [MouseButton::X1, MouseButton::X2] {
            input.inject(Injection::MouseButton { button, down: true }, 0);
        }
        let (look, _) = camera_keys(&input, true);
        assert!(look.mouse_look && look.head_look);
        assert_eq!(camera_keys(&input, false).0, LookKeys::default());
    }
}
