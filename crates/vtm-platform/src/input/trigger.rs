//! A physical input an action can be bound to: a key or a mouse button.

use super::MouseButton;
use super::dik::Dik;

/// A key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trigger {
    Key(Dik),
    Mouse(MouseButton),
}

impl Trigger {
    /// The name stored in `masquerade.ini`: the DirectInput key name, or `MOUSE1` .. `MOUSE5`.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Trigger::Key(k) => k.name(),
            Trigger::Mouse(b) => Some(match b {
                MouseButton::Left => "MOUSE1",
                MouseButton::Right => "MOUSE2",
                MouseButton::Middle => "MOUSE3",
                MouseButton::X1 => "MOUSE4",
                MouseButton::X2 => "MOUSE5",
            }),
        }
    }

    /// The input of a stored name.
    pub fn from_name(name: &str) -> Option<Trigger> {
        MouseButton::ALL
            .into_iter()
            .map(Trigger::Mouse)
            .find(|t| t.name() == Some(name))
            .or_else(|| Dik::from_key_name(name).map(Trigger::Key))
    }

    /// Whether the input may be part of typed text, so it must not act while a text field has the focus. Function
    /// keys and mouse buttons never are.
    pub fn may_type(self) -> bool {
        match self {
            Trigger::Mouse(_) => false,
            Trigger::Key(k) => !matches!(
                k,
                Dik::F1
                    | Dik::F2
                    | Dik::F3
                    | Dik::F4
                    | Dik::F5
                    | Dik::F6
                    | Dik::F7
                    | Dik::F8
                    | Dik::F9
                    | Dik::F10
                    | Dik::F11
                    | Dik::F12
                    | Dik::F13
                    | Dik::F14
                    | Dik::F15
            ),
        }
    }
}
