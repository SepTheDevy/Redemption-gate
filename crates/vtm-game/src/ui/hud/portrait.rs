//! Clicks on a portrait's hotspot `statusHotspot<k>`: what a left or a right click does, decided
//! from what the controlled member carries on the cursor, the distance to the clicked member, its current discipline
//! and whether a shop is open. The live engine carries the outcome out with its own paths (the party's selection, the
//! item system's inventory placement, the use button's discipline cast, the negative flash).
//!
//! The hotspot clicks are taken only while the status bar's hotspot is the hover element: a status bar that is closed
//! (a conversation) or covered by another layer (the advancement screen, a menu screen, the city map) gets no click,
//! which is how "the HUD buttons are switched off" reaches the hotspots here (VERIFICATION Q503).

/// The 3-D distance within which an item on the cursor goes to the clicked member.
pub const HAND_OVER_DISTANCE: f64 = 400.0;

/// What the controlled member carries on the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    Nothing,
    /// A scroll (item type 11) that carries a discipline: whether that discipline has the `game.ndd` flag 0x80
    /// (TARGET HEAD). Whether the controlled member may use it is not tested here (rev 20, Q502).
    Scroll {
        target_head: bool,
    },
    /// Any other item (a scroll without a discipline included).
    Item,
}

/// A click on a member's portrait hotspot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortraitClick {
    /// The right button (else the left one).
    pub right: bool,
    /// The clicked member is the controlled member.
    pub own: bool,
    pub carried: Carried,
    /// The 3-D distance from the controlled member to the clicked member; `None` when either has no position in the
    /// running location (VERIFICATION Q501).
    pub distance: Option<f64>,
    /// The trade screen (a shop) is open.
    pub shop_open: bool,
    /// The controlled member's current discipline has the `game.ndd` flag 0x80 (TARGET HEAD).
    pub current_target_head: bool,
}

/// What the click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortraitAction {
    Nothing,
    /// The clicked member becomes the controlled member (no sound).
    Select,
    /// The item on the cursor goes into the clicked member's inventory with its `wear` foley (`foley` rev 9
    /// §4.1).
    HandOver,
    /// The cursor flashes negative (and the UI sound `NEGATIVE`, `items` §11).
    Refuse,
    /// The scroll's discipline is cast from the scroll on the clicked member.
    CastScroll,
    /// The controlled member's current discipline is cast on the clicked member.
    CastCurrent,
}

/// The rule of §3.4 (rev 20; Q500, Q502).
///
/// * Left click: on the controlled member's own portrait nothing, with or without an item on the cursor. Otherwise
///   with nothing on the cursor the member becomes controlled; with an item the item is handed over to a member within
///   400 units (3-D, exactly 400 included), else the item stays and the cursor flashes negative.
/// * Right click: nothing while a shop is open. A scroll with a discipline on the cursor: cast from the scroll on the
///   member when the discipline has TARGET HEAD, else the cursor flashes negative (no fall-through to the current
///   discipline). Nothing on the cursor or any other item: the current discipline when it has TARGET HEAD, else the
///   cursor flashes negative. The own portrait casts on that member itself.
pub fn portrait_click(c: &PortraitClick) -> PortraitAction {
    use PortraitAction as A;
    if !c.right {
        return match c.carried {
            _ if c.own => A::Nothing,
            Carried::Nothing => A::Select,
            _ if c.distance.is_some_and(|d| d <= HAND_OVER_DISTANCE) => A::HandOver,
            _ => A::Refuse,
        };
    }
    if c.shop_open {
        return A::Nothing;
    }
    match c.carried {
        Carried::Scroll { target_head: true } => A::CastScroll,
        Carried::Scroll { target_head: false } => A::Refuse,
        _ if c.current_target_head => A::CastCurrent,
        _ => A::Refuse,
    }
}
