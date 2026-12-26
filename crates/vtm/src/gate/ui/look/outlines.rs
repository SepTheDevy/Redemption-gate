//! The outlines of the small signs on a field of 24 by 24, as lines of a pen
//! 1.9 wide. One table, so that a sign has its shape in one place.
use super::sign::Part::{self, *};

macro_rules! signs {
    ($($name:ident: $($part:expr),+;)+) => {
        /// A small sign. They are told apart by their shape alone.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(in crate::gate) enum Sign {
            $($name),+
        }
        impl Sign {
            #[cfg(test)]
            pub const LIST: &'static [Self] = &[$(Self::$name),+];
            pub(in crate::gate) fn parts(self) -> &'static [Part] {
                match self {
                    $(Self::$name => &[$($part),+]),+
                }
            }
        }
    };
}

signs! {
    All: Line("M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z");
    Ankh: Line("M12 11.5C7 7 8.5 2.5 12 2.5C15.5 2.5 17 7 12 11.5V21.5M6 13h12");
    Arrow: Line("M4 20 19 5M19 5l-5 .8M19 5l-.8 5M4 20l.5-3.5M4 20l3.5-.5");
    Auto: Line("M20 12a8 8 0 1 1-2.6-5.9M20 3.5v4.5h-4.5M12 7.5V12l3 2");
    Bag: Line("M6 9h12l1.5 11h-15zM9 9V7a3 3 0 0 1 6 0v2");
    Bar: Line("M3 8h18v8H3zM9 8v8M15 8v8");
    Blade: Line("M19.5 4.5 9 15M19.5 4.5l-.8 4L10.5 16.5M19.5 4.5l-4 .8L7.5 13.5M6 12.5l5.5 5.5M7.5 16.5 4 20");
    Blind: Line("M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12zM4.5 20 19.5 4");
    Blood: Body("M12 3c4 6 6 8.5 6 12a6 6 0 0 1-12 0c0-3.5 2-6 6-12z");
    BloodRim: Line("M12 3c4 6 6 8.5 6 12a6 6 0 0 1-12 0c0-3.5 2-6 6-12z");
    Book: Line("M4 5c3-1 6-1 8 1 2-2 5-2 8-1v14c-3-1-6-1-8 1-2-2-5-2-8-1zM12 6v14");
    Boot: Line("M8 3h7v9c1 2 5 2 5 5v3H8zM8 7h7M8 17h12");
    Bow: Line("M7 3c8 2 12 8 10 18M7 3l10 18M3 14l12-6M15 8l-4 .5M15 8l-2 3.5");
    Cam: Line("M3 8h4l2-3h6l2 3h4v11H3zM8.5 13a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0z");
    Check: Heavy("M5 12.5l4.5 4.5L19 7");
    Chest: Line("M4 11h16v9H4zM4 11c0-4 2-6 4-6h8c2 0 4 2 4 6M10.5 11v3h3v-3");
    Clock: Line("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM12 7v5l3.5 2");
    Close: Line("M6 6l12 12M18 6 6 18");
    Coat: Line("M8.5 4 4 7l2 4.5L7.5 11v9h9v-9l1.5.5L20 7l-4.5-3c-1 2-6 2-7 0zM12 6v14");
    Coin: Body("M4.5 12a7.5 7.5 0 1 0 15 0a7.5 7.5 0 1 0 -15 0z"), Cut("M12 8v8M9.8 10h4.4");
    Cost: Line("M7 7.5l4.5 4.5L7 16.5 2.5 12zM17.5 6c2 3 3.5 4.5 3.5 6.5a3.5 3.5 0 0 1-7 0C14 10.5 15.5 9 17.5 6z");
    Daze: Line("M12 12a1.5 1.5 0 0 1 3 0 3.5 3.5 0 0 1-7 0 5.5 5.5 0 0 1 11 0 7.5 7.5 0 0 1-15 0");
    Die: Line("M12 2.5 20.5 9 17.5 20h-11L3.5 9zM12 2.5 8 11l4 6 4-6zM3.5 9 8 11M20.5 9 16 11M6.5 20 12 17l5.5 3");
    Disarm: Line("M14 4l-8 8M5 10l4 4M6.5 13 4 16M20 20l-4-4m0 4 4-4");
    Door: Line("M6 21V6c0-2 3-3 6-3s6 1 6 3v15M4 21h16M14.5 12.5v2");
    Down: Heavy("M6 9.5l6 6 6-6");
    Eye: Line("M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12zM9.4 12a2.6 2.6 0 1 0 5.2 0a2.6 2.6 0 1 0 -5.2 0z");
    Fall: Heavy("M12 4v15M5.5 12.5 12 19l6.5-6.5");
    Flask: Line("M10 3.5h4M10.5 3.5V9L6 17.5c-.8 1.8.2 3 2 3h8c1.8 0 2.8-1.2 2-3L13.5 9V3.5M8 14.5h8");
    Fangs: Line("M3 6.5c4 3 14 3 18 0M6.5 8.4 8.7 17l2.6-8M12.7 9l2.6 8 2.2-8.6");
    Fast: Line("M4.5 6v12l7.5-6zM12.5 6v12l7.5-6z");
    Flee: Line("M10 4H5v16h5M9 12h11M16 8l4 4-4 4");
    Gem: Line("M7.5 5h9l4 5-8.5 10L3.5 10zM3.5 10h17M9.5 10 12 20l2.5-10L12 5z");
    Give: Line("M3 14l4-2 6 1.5c1 .3.8 1.8-.5 1.8H9M12.5 15l6-3c1.5-.6 2.5 1 1.2 2L13 19H7l-4 1M14 4v6M11.5 7.5 14 10l2.5-2.5");
    Glove: Line("M8 21v-5l-3-4c0-1.5 1.5-2 2.5-1L9 12.5V5.5a1.4 1.4 0 0 1 2.8 0V4.3a1.4 1.4 0 0 1 2.8 0v1.4a1.3 1.3 0 0 1 2.6.2V14l-1 3v4zM8 17.5h8");
    Goal: Line("M12 3.5 20.5 12 12 20.5 3.5 12zM12 8.5l3.5 3.5-3.5 3.5L8.5 12z");
    Group: Line("M5 8a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM14 9a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM2.5 19c.5-4 2.5-6 5.5-6s5 2 5.5 6M14 14c3.5-.8 6 1 6.5 5");
    Hand: Line("M8 12V5.5a1.5 1.5 0 0 1 3 0V11m0-6.5a1.5 1.5 0 0 1 3 0V11m0-5a1.5 1.5 0 0 1 3 0v8c0 4-2 7-6 7s-5-2-7-6l-1-2c1-1.5 2.5-1 4 1");
    Heart: Line("M12 20C5 15 3.5 11.5 3.5 9a4.2 4.2 0 0 1 8.5-1 4.2 4.2 0 0 1 8.5 1c0 2.5-1.5 6-8.5 11z");
    Helm: Line("M5 14c0-6 3-10 7-10s7 4 7 10v3l-4 3v-5h-6v5l-4-3zM12 4v11");
    Help: Line("M8.5 9a3.5 3.5 0 1 1 5.2 3c-1.2.7-1.7 1.4-1.7 2.8M12 18.6v.2");
    Horn: Line("M4 9.5v5h3.5L13 19V5L7.5 9.5zM16.5 9a4.5 4.5 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11");
    Keys: Line("M2.5 6.5h19v11h-19zM6 10h.1M9.5 10h.1M13 10h.1M16.5 10h1M7.5 14h9");
    Kick: Line("M5 4l5 6 2 7 7-1M12 17l-2 4M10 10l5-1");
    Leg: Line("M9 3v8l-1 6-2 3h8l1-3-1-6V3");
    Left: Heavy("M14.5 6l-6 6 6 6");
    LetGo: Line("M12 3v11M7.5 9.5 12 14l4.5-4.5M4 19h16");
    Link: Line("M8.5 5.5a3.5 3.5 0 0 1 7 0v4a3.5 3.5 0 0 1-7 0zM8.5 14.5a3.5 3.5 0 0 1 7 0v4a3.5 3.5 0 0 1-7 0zM12 9v6");
    Lock: Line("M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3");
    LockOpen: Line("M3.5 11h11v9h-11zM12 11V7.5a3.5 3.5 0 0 1 7 0v3");
    Log: Line("M5 5h14M5 9.5h14M5 14h9M5 18.5h11");
    Look: Line("M3 7.5V3.5h4M17 3.5h4v4M21 16.5v4h-4M7 20.5H3v-4M5.5 12c3.2-4.6 9.8-4.6 13 0-3.2 4.6-9.8 4.6-13 0z"), Full("M10 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z");
    Map: Line("M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2zM9 4v14M15 6v14");
    Menu: Heavy("M5 7h14M5 12h14M5 17h14");
    Minus: Heavy("M5 12h14");
    MouseLeft: Line("M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1-12 0V9a6 6 0 0 1 6-6z"), Full("M12 3.5A6 6 0 0 0 6 9.5V10h6z");
    MouseRight: Line("M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1-12 0V9a6 6 0 0 1 6-6z"), Full("M12 3.5a6 6 0 0 1 6 6v.5h-6z");
    MouseWheel: Line("M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1-12 0V9a6 6 0 0 1 6-6z"), Full("M10.6 6.5h2.8v5h-2.8z");
    Neck: Line("M5 4c0 7 3 11 7 11s7-4 7-11M12 15v1.5M12 16.5l2.2 2.3L12 21l-2.2-2.2z");
    No: Line("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM6 6l12 12");
    North: Line("M12 2.5L18 21L12 17L6 21zM12 2.5V17");
    Order: Line("M4 7h11M4 12h8M4 17h5M18 6v12M15 15l3 3 3-3");
    Panel: Line("M3 4h18v16h-18zM3 8.5h18M8 8.5V20");
    Parted: Line("M8.5 8V5.5a3.5 3.5 0 0 1 7 0V8M8.5 16v2.5a3.5 3.5 0 0 0 7 0V16");
    Parry: Line("M5 4l14 14M19 4 5 18M4 15l5 5M20 15l-5 5");
    Person: Line("M8.5 7.5a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0zM5 20c.5-5 3.5-7 7-7s6.5 2 7 7");
    Plus: Heavy("M12 5v14M5 12h14");
    Prone: Line("M3 15a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM9.5 16.5 14 13.5 21 17.5M13 17.5h8M3 20.5h18");
    Quick: Full("M13.5 2.5 5 13.5h6L9.5 21.5 19 10h-6.5z");
    Quill: Line("M4 20c2-6 6-13 16-16-1 7-5 11-11 12M4 20l5-7M9 16l4-5");
    Right: Heavy("M9.5 6l6 6-6 6");
    Ring: Line("M6 15a6 6 0 1 0 12 0a6 6 0 1 0 -12 0zM9 6l1.5-2.5h3L15 6l-3 3z");
    Rise: Heavy("M12 20V5M5.5 11.5 12 5l6.5 6.5");
    Run: Line("M12.6 4.5a1.9 1.9 0 1 0 3.8 0a1.9 1.9 0 1 0 -3.8 0zM6 10l4-2.5 4 1.5 2 3 3 .5M12 9l-2 5 4 2.5-1 5M10 14l-2 3.5-4 .5");
    Same: Line("M6 9.5h12M6 14.5h12");
    Screen: Line("M3 4.5h18v12h-18zM9 20h6M12 16.5V20");
    Scroll: Line("M7 4h11v13M7 4a2 2 0 0 0-2 2v2h4M7 4a2 2 0 0 1 2 2v12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-1h-9M12 8.5h3.5M12 12h3.5");
    Search: Line("M4.5 10.5a6 6 0 1 0 12 0a6 6 0 1 0 -12 0zM15 15l5.5 5.5");
    Sheath: Line("M12 3v9M9 6l3-3 3 3M8 12h8M9 12l1.5 9h3L15 12");
    Shield: Line("M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z");
    Sneak: Line("M3 12c3-4 15-4 18 0-1.5 4-5 4.5-7 2.5-1-1-3-1-4 0-2 2-5.5 1.5-7-2.5z");
    Split: Line("M4 6h7v12H4zM13 6h7v12h-7z");
    Star: Full("M12 3l2.6 5.8 6.2.7-4.6 4.2 1.3 6.2L12 16.8 6.5 19.9l1.3-6.2L3.2 9.5l6.2-.7z");
    Step: Line("M5 5v14M9 5l10 7-10 7z");
    Swap: Line("M4 8h13l-3.5-3.5M20 16H7l3.5 3.5");
    Tilt: Line("M13 5a2.4 2.4 0 1 0 4.8 0a2.4 2.4 0 1 0 -4.8 0zM14 9 9.5 15 5 20M9.5 15l5 5M8 8.5l5.5 2 5 1.5");
    Trash: Line("M5 7h14M9.5 7V4.5h5V7M6.5 7l1 13h9l1-13M10.5 10.5v6M13.5 10.5v6");
    Turns: Line("M3 7h5v10h-5zM9.5 5h5v14h-5zM16 7h5v10h-5z");
    Undo: Line("M8.5 5 4 9.5 8.5 14M4 9.5h10.5a5 5 0 0 1 0 10H9");
    Unlock: Heavy("M7.5 11V7a4.5 4.5 0 0 1 8.7-1.7"), Full("M4.5 10.5h15v10.5h-15z"), Cut("M12 14.5v3");
    Up: Heavy("M6 14.5l6-6 6 6");
    Warn: Line("M12 3.5 21.5 20h-19zM12 9.5v5M12 17.2v.3");
}
