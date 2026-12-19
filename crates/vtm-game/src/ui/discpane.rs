//! Clicks on the discipline slots, carrying a discipline and dropping it on a status-bar hot slot.
//!
//! The rules are a small state ([`DiscDrag`]) that follows one left-button press at a time: the press slot (§1
//! "Click"), the summed movement while the button stays down and the drag start, the carried discipline and
//! the member it was taken for, and what the release does. [`drop_changes`] gives the quick-slot
//! changes of a drop on a hot slot. The engine feeds the state with the frame's press, movement and release and
//! carries out what it returns: the quick-slot changes, the selection (with its select sound after the release sound)
//! and the redraw of the slots.

/// A discipline slot: a pane slot `slot0` … `slot4` of `disciplinePane.nui`, a hot slot `sbDiscipline0` … `5`
/// of `statusBarSP.nui`, or the current slot `sbCurrentDiscipline`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscSlot {
    Pane(usize),
    Hot(i32),
    Current,
}

/// The pane slots of the discipline pane.
pub const PANE_SLOTS: usize = 5;

/// The drag threshold: a drag starts in the first frame in which the absolute value of either summed movement
/// exceeds 2 virtual pixels.
pub const DRAG_THRESHOLD: f32 = 2.0;

/// The size of the carried icon as the cursor draws it: 27 × 32 virtual pixels.
pub const CARRY_ICON_SIZE: (i32, i32) = (27, 32);

impl DiscSlot {
    /// The slot of an element (pane stem and element name, lower case as the UI keeps them), `None` for any other
    /// element.
    pub fn of(pane: &str, element: &str) -> Option<DiscSlot> {
        match pane {
            "disciplinepane" => {
                let n = element.strip_prefix("slot")?.parse::<usize>().ok()?;
                // `slot<n>` only, not `slot<n>dots` / `slot<n>text` (the parse above refuses those).
                (n < PANE_SLOTS).then_some(DiscSlot::Pane(n))
            }
            "statusbarsp" | "statusbarmp" if element == "sbcurrentdiscipline" => {
                Some(DiscSlot::Current)
            }
            "statusbarsp" | "statusbarmp" => {
                let q = element.strip_prefix("sbdiscipline")?.parse::<i32>().ok()?;
                (0..crate::ui::hud::HOT_SLOTS as i32)
                    .contains(&q)
                    .then_some(DiscSlot::Hot(q))
            }
            _ => None,
        }
    }

    /// Whether the slot can be a source of a carry or selects at a click: a pane slot or a hot
    /// slot; the current slot only shows.
    pub fn is_source(self) -> bool {
        !matches!(self, DiscSlot::Current)
    }
}

/// A carried discipline: its name and the controlled member it was taken for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carry {
    pub discipline: String,
    pub member: i64,
}

/// What a release does, for the engine to carry out in this order: first the drop (`carried` gets quick slot
/// `q`, [`drop_changes`]), then the click on `click` (the release was made on the slot where the press was made:
/// select what that slot shows now, after the drop).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    pub drop: Option<(String, i32)>,
    pub click: Option<DiscSlot>,
}

/// The state of the discipline slots' mouse handling.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscDrag {
    /// The left button is down (pressed and not yet released).
    held: bool,
    /// The discipline slot the left button was pressed on (`None`: another element, or none).
    press: Option<DiscSlot>,
    /// The summed movement while the button is down, virtual pixels.
    sum: (f32, f32),
    /// The drag start of this press was seen (the carry test is made once per press, §3.1).
    started: bool,
    carry: Option<Carry>,
}

impl DiscDrag {
    /// The left button is down.
    pub fn held(&self) -> bool {
        self.held
    }

    /// The carried discipline, if any.
    pub fn carry(&self) -> Option<&Carry> {
        self.carry.as_ref()
    }

    /// A left-button press on `at` (the hover element when it is a discipline slot): the sums start at 0.
    pub fn press(&mut self, at: Option<DiscSlot>) {
        self.held = true;
        self.press = at;
        self.sum = (0.0, 0.0);
        self.started = false;
        self.carry = None;
    }

    /// Mouse movement (`dx`, `dy` virtual pixels) while the button is down. In the frame of the drag start the
    /// carry test is made once: when `under` (the slot under the cursor at that moment and the discipline it shows)
    /// is a pane slot or a hot slot that shows a discipline and nothing `refuses` (an item on the cursor, the
    /// advancement screen open), that discipline is carried for `member`. Returns true in the drag-start frame.
    pub fn motion(
        &mut self,
        (dx, dy): (f32, f32),
        under: Option<(DiscSlot, Option<&str>)>,
        refused: bool,
        member: i64,
    ) -> bool {
        if !self.held || self.started {
            return false;
        }
        self.sum.0 += dx;
        self.sum.1 += dy;
        if self.sum.0.abs() <= DRAG_THRESHOLD && self.sum.1.abs() <= DRAG_THRESHOLD {
            return false;
        }
        self.started = true;
        if let Some((slot, Some(d))) = under
            && slot.is_source()
            && !refused
        {
            self.carry = Some(Carry {
                discipline: d.to_string(),
                member,
            });
        }
        true
    }

    /// The controlled member as it is now: a change from the member the carry was taken for ends the carry at
    /// once (the cursor shows its normal image; the later release assigns nothing).
    pub fn controlled(&mut self, member: i64) {
        if self.carry.as_ref().is_some_and(|c| c.member != member) {
            self.carry = None;
        }
    }

    /// The left button's release on `at` (the hover element when it is a discipline slot). `refused`: the advancement
    /// screen is open. The carry ends; the sums restart.
    pub fn release(&mut self, at: Option<DiscSlot>, refused: bool) -> Release {
        let carry = self.carry.take();
        let press = self.press.take();
        self.held = false;
        self.sum = (0.0, 0.0);
        self.started = false;
        let drop = match (carry, at) {
            (Some(c), Some(DiscSlot::Hot(q))) => Some((c.discipline, q)),
            _ => None,
        };
        let click = at.filter(|&s| press == Some(s) && s.is_source() && !refused);
        Release { drop, click }
    }
}

/// The quick-slot changes of a drop of `carried` on hot slot `q`: the discipline the slot shows
/// (`shown`, the picture it shows, `hud` §4.1) gets −1 and the carried one gets `q`; nothing when the slot
/// shows the carried discipline itself. Other disciplines with quick slot `q` keep it; the carried discipline's old
/// quick slot is simply replaced.
pub fn drop_changes(shown: Option<&str>, carried: &str, q: i32) -> Vec<(String, i32)> {
    match shown {
        Some(x) if x.eq_ignore_ascii_case(carried) => Vec::new(),
        Some(x) => vec![(x.to_string(), -1), (carried.to_string(), q)],
        None => vec![(carried.to_string(), q)],
    }
}
