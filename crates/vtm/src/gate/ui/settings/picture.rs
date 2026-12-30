//! Window, sync and image quality. The words and the effect of the image
//! scaler are those of the display page before.
use super::{
    super::super::{
        Gate,
        interface::{Adjust, Mode, SIZES},
    },
    Choice, Item, Kind, Source, free,
};
use render::device::VSync;

const MODES: &[Choice] = &[
    (
        "Windowed",
        "Resize from a window edge or choose a size below.",
    ),
    (
        "Borderless",
        "Use the desktop without a frame. Keep the desktop mode.",
    ),
    (
        "Fullscreen",
        "Use an exclusive mode matching the desktop resolution.",
    ),
];
pub(super) const WINDOWS: &[Choice] = &[
    ("960 x 540", ""),
    ("1280 x 720", ""),
    ("1600 x 900", ""),
    ("1920 x 1080", ""),
    ("2560 x 1440", ""),
];
const SYNCS: &[Choice] = &[
    ("On", "A steady picture without tearing."),
    (
        "Off",
        "The fastest answer to your hand. The picture can tear.",
    ),
    ("Adaptive", "Like On, but a late picture is shown at once."),
    (
        "Fast",
        "No tearing and little delay. The graphics card works harder.",
    ),
];
const RAYS: &[Choice] = &[
    (
        "Off",
        "Keep world lighting and contact shadows without rays.",
    ),
    ("Shadows", "Trace shadows cast by actors and objects."),
    ("Lights", "Trace shadows and dynamic lights."),
    ("High", "Trace occlusion beyond the camera’s view."),
    (
        "Ultra",
        "Add reflections and a second shadow ray per sample.",
    ),
];
pub(super) const SCALER: &[Choice] = &[
    ("Off", "Render the scene at output resolution without DLSS."),
    ("DLAA", "Smooth edges at native resolution."),
    ("Quality", "Upscale the 3D scene while keeping fine detail."),
    ("Balanced", "Trade a little more detail for speed."),
    (
        "Performance",
        "Use the lowest internal resolution for more speed.",
    ),
];
const DETAIL: &[Choice] = &[
    (
        "Native",
        "Draw the 3D world at the full display resolution.",
    ),
    (
        "Balanced",
        "Draw up to two million pixels for a more detailed world.",
    ),
    (
        "Smooth",
        "Draw up to 1.14 million pixels for faster camera turns.",
    ),
    (
        "Native Fast",
        "Keep full resolution with lighter shadows, reflections and fog.",
    ),
];
const TEXTURES: &[Choice] = &[
    (
        "Original",
        "Use the original textures from the game archives.",
    ),
    (
        "Neural HD",
        "Use the installed HD pack wherever a match exists.",
    ),
];

pub(super) const ITEMS: &[Item] = &[
    Item {
        id: "screen",
        group: "Window",
        name: "Screen mode",
        hint: "How the game uses the monitor.",
        kind: Kind::Choice(MODES),
        source: Source::Window,
        write: |g, v| {
            g.display.request = Mode::at(v);
        },
        blocked: free,
    },
    Item {
        id: "window",
        group: "Window",
        name: "Window size",
        hint: "The size in windowed mode.",
        kind: Kind::Choice(WINDOWS),
        source: Source::Settings(|s| s.window as i32),
        write: resize_window,
        blocked: free,
    },
    Item {
        id: "sync",
        group: "Window",
        name: "Vertical sync",
        hint: "How new pictures reach the monitor.",
        kind: Kind::Choice(SYNCS),
        source: Source::Settings(|s| s.sync as i32),
        write: |g, v| g.adjust(Adjust::Sync(VSync::ALL[v as usize])),
        blocked: |g, v| {
            // On always works. Before the first picture nothing is known yet.
            let offers = g.display.syncs;
            (v > 0 && !offers.get(v as usize).is_some_and(|&o| o))
                .then_some("This monitor does not offer it.")
        },
    },
    Item {
        id: "rays",
        group: "Quality",
        name: "Ray tracing",
        hint: "Light and shadow in the world.",
        kind: Kind::Choice(RAYS),
        source: Source::Settings(|s| s.ray_tracing as i32),
        write: |g, v| g.adjust(Adjust::RayTracing(v as u32)),
        blocked: |g, _| {
            (!g.display.rt_available).then_some("Ray tracing unavailable in this session.")
        },
    },
    Item {
        id: "dlss",
        group: "Quality",
        name: "NVIDIA DLSS",
        hint: "How the 3D scene is scaled to the monitor.",
        kind: Kind::Choice(SCALER),
        source: Source::Settings(|s| s.dlss as i32),
        write: |g, v| g.adjust(Adjust::Dlss(v as u32)),
        blocked: |g, _| (!g.display.dlss_available).then_some("DLSS unavailable in this session."),
    },
    Item {
        id: "world_detail",
        group: "Quality",
        name: "3D resolution",
        hint: "Keep text and controls sharp while changing the detail of the world.",
        kind: Kind::Choice(DETAIL),
        source: Source::Settings(|s| s.world_detail as i32),
        write: |g, v| g.tune(|s| s.world_detail = v as usize),
        blocked: |g, v| {
            (v > 0 && (g.display.dlss_drawn != 0 || g.display.rt_drawn != 0))
                .then_some("Turn off ray tracing and NVIDIA scaling first.")
        },
    },
    Item {
        id: "textures",
        group: "Quality",
        name: "Textures",
        hint: "The surfaces of people and places.",
        kind: Kind::Choice(TEXTURES),
        source: Source::Settings(|s| s.hd_textures.into()),
        write: |g, v| g.adjust(Adjust::Hd(v == 1)),
        blocked: |g, _| (!g.display.hd_available).then_some("No HD texture pack loaded."),
    },
];

/// Another size acts at once in a window. Otherwise it waits for one.
fn resize_window(g: &mut Gate, v: i32) {
    let i = (v as usize).min(SIZES.len() - 1);
    g.tune(|s| s.window = i);
    if g.setting("screen") == Some(Mode::Windowed as i32) {
        g.display.request = Some(Mode::Windowed);
    } else {
        g.display.message = "Window size saved for windowed mode.".into();
    }
}

impl Gate {
    /// What the graphics card really draws now, below the choices.
    pub(in crate::gate) fn picture_line(&self) -> String {
        let d = &self.display;
        let name = |list: &[Choice], n: u32| list.get(n as usize).map_or("", |c| c.0);
        let scene = self.world_resolution();
        let scaler = match d.dlss_drawn {
            0 if scene.is_some() || self.fast_lighting() => {
                DETAIL[self.settings.world_detail].0.into()
            }
            0 => "Native".into(),
            1 => "DLAA".into(),
            n => format!("DLSS {}", name(SCALER, n)),
        };
        let (w, h) = d.pixels;
        let size = match scene.or(d.dlss_input) {
            Some((a, b)) if (a, b) != (w, h) => format!("{a} x {b} to {w} x {h}"),
            _ => format!("{w} x {h}"),
        };
        let skin = name(TEXTURES, d.hd_drawn.into());
        let rays = name(RAYS, d.rt_drawn);
        let rays = rays.to_lowercase();
        format!("Active: {size}, {scaler}, Ray tracing {rays}, {skin} textures")
    }
}
