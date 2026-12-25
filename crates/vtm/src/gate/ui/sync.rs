//! Vertical sync as a choice of the display settings. The renderer follows it without a restart.
use super::super::{
    Action, Gate,
    canvas::Canvas,
    interface::{Adjust, Settings},
};
use render::device::{RenderDevice, VSync};

fn name(sync: VSync) -> &'static str {
    match sync {
        VSync::On => "On",
        VSync::Off => "Off",
        VSync::Adaptive => "Adaptive",
        VSync::Newest => "Fast",
    }
}

fn hint(sync: VSync) -> &'static str {
    match sync {
        VSync::On => "On: a steady picture without tearing.",
        VSync::Off => "Off: the fastest answer to your hand. The picture can tear.",
        VSync::Adaptive => "Adaptive: like On, but a late picture is shown at once.",
        VSync::Newest => "Fast: no tearing and little delay. The graphics card works harder.",
    }
}

impl Settings {
    /// The choice in force. A saved one this display lacks counts as On and stays saved for the other display.
    fn vsync(&self, offered: [bool; 4]) -> VSync {
        VSync::ALL
            .into_iter()
            .find(|&v| v as usize == self.sync && offered[v as usize])
            .unwrap_or_default()
    }
}

/// The next choice this display offers.
fn next(now: VSync, offered: [bool; 4]) -> VSync {
    (1..=VSync::ALL.len())
        .map(|n| VSync::ALL[(now as usize + n) % VSync::ALL.len()])
        .find(|&v| offered[v as usize])
        .unwrap_or_default()
}

impl Gate {
    /// Before a picture is presented: the device takes the choice and tells what the display offers.
    pub(crate) fn follow_sync(&mut self, dev: &mut dyn RenderDevice) {
        self.display.syncs = VSync::ALL.map(|v| dev.offers_sync(v));
        dev.set_sync(self.settings.vsync(self.display.syncs));
    }

    pub(in crate::gate) fn sync_choice(&self, c: &mut Canvas) {
        let offered = self.display.syncs;
        let now = self.settings.vsync(offered);
        let r = [858, 523, 198, 39];
        c.button(
            r,
            &format!("Vertical sync: {}", name(now)),
            Action::Adjust(Adjust::Sync(next(now, offered))),
            now != VSync::Off,
        );
        let mut lines: Vec<String> = VSync::ALL
            .into_iter()
            .filter(|&v| offered[v as usize])
            .map(|v| hint(v).into())
            .collect();
        lines.push("Click for the next choice.".into());
        c.tooltip(r, "Vertical sync", lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_saved_and_loaded() {
        let dir = std::env::temp_dir().join(format!("vtm-gate-sync-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut g = Gate::new(7, super::super::super::Campaign::default(), None);
        g.saves = Some(dir.clone());
        assert_eq!(g.settings.sync, VSync::On as usize);
        for v in [VSync::Off, VSync::Adaptive, VSync::Newest, VSync::On] {
            g.adjust(Adjust::Sync(v));
            assert_eq!(Settings::load(Some(&dir)).vsync([true; 4]), v);
        }
        // The layout reset keeps it, like the other graphics choices.
        g.adjust(Adjust::Sync(VSync::Off));
        g.adjust(Adjust::Reset);
        assert_eq!(g.settings.sync, VSync::Off as usize);
        // A file from before the choice, and one with nonsense.
        super::super::super::saver::flush();
        for (text, want) in [("{}", 0), (r#"{"sync":77}"#, 3)] {
            std::fs::write(dir.join("interface.json"), text).unwrap();
            assert_eq!(Settings::load(Some(&dir)).sync, want);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_offered_choices_come_up() {
        let plain = [true, true, false, false];
        assert_eq!(next(VSync::On, plain), VSync::Off);
        assert_eq!(next(VSync::Off, plain), VSync::On);
        assert_eq!(next(VSync::Off, [true; 4]), VSync::Adaptive);
        assert_eq!(next(VSync::On, [false; 4]), VSync::On);
        let mut s = Settings {
            sync: VSync::Newest as usize,
            ..Default::default()
        };
        assert_eq!(s.vsync(plain), VSync::On);
        assert_eq!(s.vsync([true; 4]), VSync::Newest);
        s.sync = 1;
        assert_eq!(s.vsync(plain), VSync::Off);
    }
}
