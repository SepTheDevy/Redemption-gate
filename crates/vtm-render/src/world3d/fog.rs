//! Scene fog state.
//!
//! With scene fog mode 1 the renderer sets a linear table fog from the scene's near and far distances and a fog colour
//! `[0, R, G, B]`; additive modes take black fog. Fog is enabled only in modes whose fog column is on.

use super::modes::{FogColour, Mode};

/// The scene's fog settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneFog {
    /// Fog mode: 1 is linear table fog; any other value means no fog.
    pub mode: u32,
    pub near: f32,
    pub far: f32,
    pub colour: [u8; 3],
}

/// The table fog mode of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableMode {
    None,
    Linear,
}

impl TableMode {
    /// The name the device stream uses for the mode.
    pub fn name(self) -> &'static str {
        match self {
            TableMode::None => "D3DFOG_NONE",
            TableMode::Linear => "D3DFOG_LINEAR",
        }
    }
}

impl SceneFog {
    /// The table fog mode the scene selects.
    pub fn table_mode(&self) -> TableMode {
        if self.mode == 1 {
            TableMode::Linear
        } else {
            TableMode::None
        }
    }

    /// `FOGENABLE` in a mode: the scene has fog and the mode's fog column is on.
    pub fn enabled_in(&self, mode: &Mode) -> bool {
        self.table_mode() == TableMode::Linear && mode.fog
    }

    /// `FOGCOLOR` in a mode: `[0, R, G, B]` of the scene colour, or black for the additive modes.
    pub fn colour_in(&self, mode: &Mode) -> [u8; 4] {
        match mode.fog_colour {
            FogColour::Black => [0, 0, 0, 0],
            FogColour::Scene => [0, self.colour[0], self.colour[1], self.colour[2]],
        }
    }
}

/// One fog record of the device: a value of a fog render state.
#[derive(Clone, Debug, PartialEq)]
pub enum FogRecord {
    Enable(bool),
    TableMode(TableMode),
    Start(f32),
    End(f32),
    Colour([u8; 4]),
}

/// The fog records a scene sets once at its start, and then the records of every mode in the table. `Start` and `End`
/// are set once, `TableMode` to linear only for a fog scene.
pub fn setup_records(scene: &SceneFog) -> Vec<FogRecord> {
    let mut out = vec![
        FogRecord::Enable(false),
        FogRecord::TableMode(TableMode::None),
    ];
    if scene.table_mode() == TableMode::Linear {
        out.push(FogRecord::TableMode(TableMode::Linear));
        out.push(FogRecord::Start(scene.near));
        out.push(FogRecord::End(scene.far));
    }
    out
}

/// Every fog record a mode can make the device hold, for a scene.
pub fn mode_records(scene: &SceneFog, mode: &Mode) -> Vec<FogRecord> {
    vec![
        FogRecord::Enable(scene.enabled_in(mode)),
        FogRecord::Colour(scene.colour_in(mode)),
    ]
}
