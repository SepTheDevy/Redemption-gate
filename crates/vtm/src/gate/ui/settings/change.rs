//! Changing a setting, putting it back to the start and taking that back.
use super::{
    super::super::{Gate, interface::Settings},
    Item, Page, START,
};

/// What the last reset changed. It is gone after the next reset.
#[derive(Debug)]
pub struct Undo {
    /// The page that was reset, or none for a single setting.
    pub page: Option<Page>,
    /// What was changed, with its value before and after.
    changes: Vec<(&'static str, [i32; 2])>,
    /// The same for the dividers of the bar. They follow the size of its icons
    /// and have no line in the table.
    cuts: [[i32; 2]; 2],
}

impl Gate {
    /// Changes settings that need nothing but the change, and saves them.
    pub(super) fn tune(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings);
        self.settings.sanitize();
        self.save_interface();
    }
    /// Takes a value, the nearest one if it does not fit. False if the setting
    /// does not exist or cannot be used now.
    pub(in crate::gate) fn set_setting(&mut self, id: &str, value: i32) -> bool {
        let Some(item) = Item::find(id) else {
            return false;
        };
        self.take_value(item, item.kind.fit(value))
    }
    /// Puts an earlier value back as it was. A value that came from an older
    /// version may lie between two steps of its slider, and stays there.
    pub(in crate::gate) fn restore_setting(&mut self, id: &str, value: i32) -> bool {
        let Some(item) = Item::find(id) else {
            return false;
        };
        let value = match item.kind {
            super::Kind::Slider { least, most, .. } => value.clamp(least, most),
            kind => kind.fit(value),
        };
        self.take_value(item, value)
    }
    fn take_value(&mut self, item: &Item, value: i32) -> bool {
        if (item.blocked)(self, value).is_some() {
            return false;
        }
        if value != item.read(self) {
            (item.write)(self, value);
        }
        true
    }
    /// The next value in a direction. A switch and a choice go round, past
    /// everything that is blocked. A slider stops at its ends.
    pub(in crate::gate) fn step_setting(&mut self, id: &str, by: i32) -> bool {
        let Some(item) = Item::find(id) else {
            return false;
        };
        let now = item.read(self);
        let count = match item.kind {
            super::Kind::Switch => 2,
            super::Kind::Choice(list) => list.len() as i32,
            super::Kind::Slider { .. } => return self.set_setting(id, now + by * item.kind.step()),
        };
        (1..count)
            .map(|n| (now + by.signum() * n).rem_euclid(count))
            .any(|v| self.set_setting(id, v))
    }
    pub(in crate::gate) fn reset_setting(&mut self, id: &str) -> bool {
        self.reset_items(None, Item::find(id).into_iter())
    }
    /// Every setting of the page back to the start. The keys keep their own
    /// button. False if nothing was changed.
    pub(in crate::gate) fn reset_page(&mut self, page: Page) -> bool {
        self.reset_items(Some(page), page.items().iter())
    }
    fn reset_items(
        &mut self,
        page: Option<Page>,
        items: impl Iterator<Item = &'static Item>,
    ) -> bool {
        let cuts = self.settings.cuts;
        // One setting can move another, as the size of the icons does.
        let all = || Page::ALL.into_iter().flat_map(|p| p.items());
        let old: Vec<_> = all().map(|i| i.read(self)).collect();
        for i in items {
            let start = i.start(&START);
            if i.read(self) != start {
                self.set_setting(i.id, start);
            }
        }
        let changes: Vec<_> = (all().zip(old))
            .map(|(i, old)| (i.id, [old, i.read(self)]))
            .filter(|(_, [old, now])| now != old)
            .collect();
        let changed = !changes.is_empty();
        if changed {
            self.desk.undo = Some(Undo {
                page,
                changes,
                cuts: [cuts, self.settings.cuts],
            });
        }
        changed
    }
    /// Why this value cannot be chosen now.
    pub(in crate::gate) fn setting_blocked(&self, id: &str, value: i32) -> Option<&'static str> {
        let item = Item::find(id)?;
        (item.blocked)(self, item.kind.fit(value))
    }
    /// Some settings of a page back to the start, as one change to take back.
    pub(in crate::gate) fn reset_settings(&mut self, page: Page, ids: &[&str]) -> bool {
        let items = ids.iter().filter_map(|id| Item::find(id));
        self.reset_items(Some(page), items)
    }
    /// What the last reset did, for the button that takes it back.
    pub(in crate::gate) fn settings_undo(&self) -> Option<&Undo> {
        self.desk.undo.as_ref()
    }
    /// Takes the last reset back. What the player set since then stays.
    pub(in crate::gate) fn undo_reset(&mut self) -> bool {
        let Some(undo) = self.desk.undo.take() else {
            return false;
        };
        let [cuts, reset] = undo.cuts;
        let now = self.settings.cuts;
        let kept = if now == reset { cuts } else { now };
        let mut untouched = undo.changes;
        untouched.retain(|(id, [_, reset])| self.setting(id) == Some(*reset));
        for (id, [old, _]) in &untouched {
            self.restore_setting(id, *old);
        }
        // The size of the icons has just moved them once more.
        if kept != self.settings.cuts {
            self.tune(|s| s.cuts = kept);
        }
        !untouched.is_empty()
    }
}
