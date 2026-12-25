//! The display mode a run draws at and its changes at run time (`menus` §10.4.3: the display page's OK
//! applies the chosen mode at once, without a restart, in the menus and over a running game).
//!
//! The game resolution lives in several places: the render device's back buffer (the presenter), the input's game
//! size and cursor, the menu runtime's game size (rollover, clicks), the scene's camera rectangle
//! and the display page's current mode. They all follow one [`SharedDisplay`]: the display
//! options set it ([`crate::menus::EngineUiHost`]), the menu runtime hands the new size to the input in the same
//! update, and the game's scene and the presenter take it before they draw, so the frame drawn after the OK is
//! drawn whole at the new size.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use vtm_formats::config::{ImageQuality, RenderValues};

/// Which lightmap setting applies in this run. A command-line override
/// lasts until the player changes this particular slider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightmapSetting {
    #[default]
    Disabled,
    Stored,
    Override(u32),
}

/// The display state shared by the subsystems.
#[derive(Debug)]
pub struct DisplayState {
    /// The game resolution (W, H): the back buffer, the input's game size, the camera rectangle.
    size: Cell<(u32, u32)>,
    /// Render values the display options applied that the game has not taken yet.
    render: RefCell<Option<RenderValues>>,
    /// The anti-aliasing step 0..3 (engine addition, `antiAlias`): the presenter's device follows it.
    anti_alias: Cell<u32>,
    quality: Cell<ImageQuality>,
    pub lightmaps: Cell<LightmapSetting>,
    /// F10 temporarily bypasses the selected enhancements without editing them.
    enhancements_off: Cell<bool>,
    enhancements_pending: Cell<bool>,
    pub hd_available: Cell<bool>,
    pub surface: Cell<Option<(u32, u32)>>,
    /// Whether the window presents on the vertical blank (`vsync` §3: value 8 of the `optionFlags` in force
    /// clear): the presenter of `vtm play` follows it; test-mode runs keep their present mode.
    vsync: Cell<bool>,
    /// Whether DLSS is available.
    dlss_available: Cell<bool>,
    /// The session's DLSS step 0..4: the stored `dlss`, `--dlss`, or the advanced page's.
    dlss_step: Cell<u32>,
    /// F11 temporarily selects Off, or previews DLAA when comparing with supersampling.
    dlss_flipped: Cell<bool>,
    /// The DLSS step the device draws the scene with (the presenter writes it after applying [`DisplayState::dlss`]).
    dlss_drawn: Cell<u32>,
    /// F11 flips whose message-log lines are not written yet.
    dlss_flips: Cell<u32>,
    /// A count of F10/F11 flips, and the count the presenter had applied when it last wrote `dlss_drawn`: the lines of the
    /// flips are written once the two agree.
    sampling_flip_serial: Cell<u64>,
    sampling_applied_serial: Cell<u64>,
    /// Whether ray tracing is available.
    rt_available: Cell<bool>,
    /// The session's ray-tracing step 0..4: the stored `rayTracing`, `--rt`, or the advanced page's.
    rt_step: Cell<u32>,
    /// F9 turned ray tracing off for the session.
    rt_flipped: Cell<bool>,
    /// The step the device draws the scene with (the presenter writes it after applying [`DisplayState::rt`]).
    rt_drawn: Cell<u32>,
    /// F9 flips whose message-log lines are not written yet, and the serials that bind them to the drawn state.
    rt_flips: Cell<u32>,
    rt_flip_serial: Cell<u64>,
    rt_applied_serial: Cell<u64>,
}

/// The display state of a run.
pub type SharedDisplay = Rc<DisplayState>;

impl DisplayState {
    /// The state of a run that starts at `size`.
    pub fn shared(size: (u32, u32)) -> SharedDisplay {
        Rc::new(DisplayState {
            size: Cell::new(size),
            render: RefCell::new(None),
            anti_alias: Cell::new(0),
            quality: Cell::default(),
            lightmaps: Cell::default(),
            enhancements_off: Cell::new(false),
            enhancements_pending: Cell::new(false),
            hd_available: Cell::new(false),
            surface: Cell::new(None),
            vsync: Cell::new(true),
            dlss_available: Cell::new(false),
            dlss_step: Cell::new(0),
            dlss_flipped: Cell::new(false),
            dlss_drawn: Cell::new(0),
            dlss_flips: Cell::new(0),
            sampling_flip_serial: Cell::new(0),
            sampling_applied_serial: Cell::new(0),
            rt_available: Cell::new(false),
            rt_step: Cell::new(0),
            rt_flipped: Cell::new(false),
            rt_drawn: Cell::new(0),
            rt_flips: Cell::new(0),
            rt_flip_serial: Cell::new(0),
            rt_applied_serial: Cell::new(0),
        })
    }

    /// The game resolution now.
    pub fn size(&self) -> (u32, u32) {
        self.size.get()
    }

    /// Apply command-line choices to the session only. The menu can preview
    /// another value and cancel back to this one, even while F10 is active.
    pub fn start_quality(&self, mut quality: ImageQuality, setting: LightmapSetting) {
        self.lightmaps.set(setting);
        if let LightmapSetting::Override(step) = setting {
            quality.lightmaps = step;
        }
        self.set_quality(quality);
    }

    pub fn selected_lightmaps(&self) -> u32 {
        self.quality.get().lightmaps
    }

    /// Changing the sampling mode in Advanced ends the comparison. A
    /// change to an unrelated slider keeps the current comparison intact.
    pub fn set_quality(&self, quality: ImageQuality) {
        if self.quality.replace(quality).supersampling != quality.supersampling
            && self.dlss_step.get() == 0
        {
            self.dlss_flipped.set(false);
        }
    }

    pub(crate) fn set_hd_enabled(&self, enabled: bool) {
        let mut quality = self.quality.get();
        if quality.disable_hd == enabled {
            quality.disable_hd = !enabled;
            self.set_quality(quality);
        }
    }

    /// Bypass the engine additions together. In particular, the default
    /// settings alone would still load HD replacements when installed.
    pub fn frame_quality(&self) -> ImageQuality {
        if self.enhancements_off.get() {
            ImageQuality {
                filtering: 1, // Off
                disable_hd: true,
                ..Default::default()
            }
        } else {
            let mut q = self.quality.get();
            if self.lightmaps.get() == LightmapSetting::Disabled {
                q.lightmaps = 0;
            }
            q
        }
    }

    /// HD textures disabled by F10 can be reused when the comparison ends.
    pub fn hd_paused(&self) -> bool {
        self.enhancements_off.get() && !self.quality.get().disable_hd
    }

    /// Keep the F9 and F11 session overrides intact across both presses.
    pub fn flip_enhancements(&self) {
        self.enhancements_off.set(!self.enhancements_off.get());
        self.enhancements_pending.set(true);
        self.sampling_flip_serial
            .set(self.sampling_flip_serial.get() + 1);
    }

    /// Keep the requested game mode separate from the drawable pixel extent.
    pub fn output_size(&self) -> (u32, u32) {
        self.output_for(self.frame_quality())
    }

    pub fn output_for(&self, q: vtm_formats::config::ImageQuality) -> (u32, u32) {
        let size = self.size();
        let outer = if q.native {
            self.surface
                .get()
                .filter(|&(w, h)| w > 0 && h > 0)
                .unwrap_or(size)
        } else {
            size
        };
        let aspect = if q.classic_aspect { (4, 3) } else { size };
        let [_, _, w, h] = vtm_platform::input::fit_rect(outer, aspect);
        (w, h)
    }

    /// Sets the game resolution; a zero side is refused (the size is kept). Returns whether it changed.
    pub fn set_size(&self, size: (u32, u32)) -> bool {
        if size.0 == 0 || size.1 == 0 || size == self.size.get() {
            return false;
        }
        self.size.set(size);
        true
    }

    /// The anti-aliasing step now (0 off, 1 2x, 2 4x, 3 8x).
    pub fn anti_alias(&self) -> u32 {
        if self.enhancements_off.get() {
            0
        } else {
            self.anti_alias.get()
        }
    }

    /// Sets the anti-aliasing step (a value outside 0..3 is off); the presenter applies it before the next frame.
    pub fn set_anti_alias(&self, step: u32) {
        self.anti_alias
            .set(vtm_formats::config::anti_alias_step(step));
    }

    /// Whether the window presents on the vertical blank now.
    pub fn vsync(&self) -> bool {
        self.vsync.get()
    }

    /// Sets whether the window presents on the vertical blank; the presenter of `vtm play` applies it before the next
    /// frame.
    pub fn set_vsync(&self, vsync: bool) {
        self.vsync.set(vsync);
    }

    /// Whether DLSS is available.
    pub fn dlss_available(&self) -> bool {
        self.dlss_available.get()
    }

    /// Sets whether DLSS is available (the presenter, from its device).
    pub fn set_dlss_available(&self, available: bool) {
        self.dlss_available.set(available);
    }

    /// The session's DLSS step (what the advanced page or `--dlss` set; F11 does not change it).
    pub fn dlss_step(&self) -> u32 {
        self.dlss_step.get()
    }

    /// Sets the session's DLSS step (a value outside 0..4 is Off) and undoes an F11 flip; the presenter applies it
    /// before the next frame.
    pub fn set_dlss_step(&self, step: u32) {
        self.dlss_step.set(vtm_formats::config::dlss_step(step));
        self.dlss_flipped.set(false);
    }

    /// The session mode after the F11 override and output size rules.
    pub fn dlss(&self) -> u32 {
        if self.enhancements_off.get() || !self.dlss_available.get() {
            return 0;
        }
        let step = self.dlss_step.get();
        if self.dlss_flipped.get() {
            // With supersampling selected, compare at full resolution.
            return u32::from(step == 0 && self.quality.get().supersampling != 0);
        }
        if self.quality.get().all_dlss_modes {
            step
        } else {
            vtm_formats::config::dlss_step_at(step, self.output_size())
        }
    }

    /// Whether the output size in force offers DLSS's upscaling steps.
    pub fn dlss_upscaling(&self) -> bool {
        // The menu still edits the selected configuration during an F10 comparison.
        let q = self.quality.get();
        q.all_dlss_modes || vtm_formats::config::dlss_upscaling(self.output_for(q))
    }

    /// F11 normally switches between the session's DLSS mode and Off.
    /// With supersampling selected it switches between that setup and DLAA.
    pub fn flip_dlss(&self) -> bool {
        let comparing = self.quality.get().supersampling != 0;
        if self.enhancements_off.get()
            || !self.dlss_available.get()
            || (self.dlss_step.get() == 0 && !comparing)
        {
            return false;
        }
        self.dlss_flipped.set(!self.dlss_flipped.get());
        self.dlss_flips.set(self.dlss_flips.get() + 1);
        self.sampling_flip_serial
            .set(self.sampling_flip_serial.get() + 1);
        true
    }

    /// The DLSS step the device draws the scene with now (the presenter's report, [`DisplayState::set_dlss_drawn`]).
    pub fn dlss_drawn(&self) -> u32 {
        self.dlss_drawn.get()
    }

    /// The presenter's report after applying [`DisplayState::dlss`] to its device: the step the device draws with
    /// (Off when it could not make the mode asked for). The flips made so far are applied by it.
    pub fn set_dlss_drawn(&self, step: u32) {
        self.dlss_drawn.set(step);
        self.sampling_applied_serial
            .set(self.sampling_flip_serial.get());
    }

    /// Only announce a change once the presenter has applied it. If the
    /// device declined DLAA, the selected supersampling level still runs.
    pub fn take_sampling_lines(&self) -> Vec<String> {
        if self.sampling_applied_serial.get() != self.sampling_flip_serial.get() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let n = self.dlss_flips.replace(0);
        let drawn = self.dlss_drawn.get();
        if n != 0 {
            lines.resize(n as usize, dlss_message(drawn));
        }
        if self.enhancements_pending.replace(false) {
            let state = if self.enhancements_off.get() {
                "off"
            } else {
                "on"
            };
            lines.push(format!("Graphics enhancements: {state}"));
        }
        if n != 0 && self.quality.get().supersampling != 0 {
            let label = match (drawn, self.frame_quality().supersampling) {
                (0, 1) => "2x",
                (0, 2) => "4x",
                _ => "off",
            };
            lines.push(format!("Supersampling: {label}"));
        }
        lines
    }

    /// Whether ray tracing is available.
    pub fn rt_available(&self) -> bool {
        self.rt_available.get()
    }

    /// Sets whether ray tracing is available (the presenter, from its device).
    pub fn set_rt_available(&self, available: bool) {
        self.rt_available.set(available);
    }

    /// The session's ray-tracing step (what the advanced page or `--rt` set; F9 does not change it).
    pub fn rt_step(&self) -> u32 {
        self.rt_step.get()
    }

    /// Sets the session's ray-tracing step (a value outside 0..4 is Off) and undoes an F9 flip; the presenter applies
    /// it before the next frame.
    pub fn set_rt_step(&self, step: u32) {
        self.rt_step
            .set(vtm_formats::config::ray_tracing_step(step));
        self.rt_flipped.set(false);
    }

    /// The step the scene is to be drawn with (what the presenter asks its device for and what the scene build
    /// follows): the session's step, Off while F9 has turned it off or ray tracing is not available.
    pub fn rt(&self) -> u32 {
        if !self.enhancements_off.get() && self.rt_available.get() && !self.rt_flipped.get() {
            self.rt_step.get()
        } else {
            0
        }
    }

    /// F9: flips ray tracing between the session's step and Off and notes a
    /// message-log line for the flip ([`DisplayState::take_rt_lines`]); returns whether it flipped (not when ray
    /// tracing is unavailable or the step is Off).
    pub fn flip_rt(&self) -> bool {
        if self.enhancements_off.get() || !self.rt_available.get() || self.rt_step.get() == 0 {
            return false;
        }
        self.rt_flipped.set(!self.rt_flipped.get());
        self.rt_flips.set(self.rt_flips.get() + 1);
        self.rt_flip_serial.set(self.rt_flip_serial.get() + 1);
        true
    }

    /// The step the device draws the scene with now (the presenter's report).
    pub fn rt_drawn(&self) -> u32 {
        self.rt_drawn.get()
    }

    /// The presenter's report after applying [`DisplayState::rt`] to its device: the step the device draws with.
    pub fn set_rt_drawn(&self, step: u32) {
        self.rt_drawn.set(step);
        self.rt_applied_serial.set(self.rt_flip_serial.get());
    }

    /// The message-log lines of the F9 flips, one per flip, once the presenter has reported the state the frames
    /// after it are drawn with; empty while a flip waits for the presenter.
    pub fn take_rt_lines(&self) -> Vec<String> {
        let n = self.rt_flips.get();
        if n == 0 || self.rt_applied_serial.get() != self.rt_flip_serial.get() {
            return Vec::new();
        }
        self.rt_flips.set(0);
        vec![rt_message(self.rt_drawn.get()); n as usize]
    }

    /// Hands applied render values to the game (the last ones win).
    pub fn set_render(&self, values: RenderValues) {
        *self.render.borrow_mut() = Some(values);
    }

    /// The render values applied since the last call, if any.
    pub fn take_render(&self) -> Option<RenderValues> {
        self.render.borrow_mut().take()
    }
}

/// The message-log line of an F11 flip: `NVIDIA DLSS: <mode>` or
/// `NVIDIA DLSS: off`.
pub fn dlss_message(step: u32) -> String {
    let d = render::device::Dlss::new(step);
    if d.is_on() {
        format!("NVIDIA DLSS: {}", d.label())
    } else {
        "NVIDIA DLSS: off".to_string()
    }
}

/// The message-log line of an F9 flip: `Ray tracing: <step>` or
/// `Ray tracing: off`.
pub fn rt_message(step: u32) -> String {
    format!(
        "Ray tracing: {}",
        render::device::RayTracing::new(step).label()
    )
}

/// The size of line `index` of the display page's mode list; `None` for no line selected or a
/// line the list does not hold (the size is then kept).
pub fn mode_size(modes: &[(u32, u32)], index: Option<usize>) -> Option<(u32, u32)> {
    index.and_then(|i| modes.get(i).copied())
}
