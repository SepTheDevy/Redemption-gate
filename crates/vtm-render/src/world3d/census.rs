//! Frame structure: the order of draw classes in a frame.
//!
//! A frame's draw classes come in fixed steps: world (and its splats), sky, things (with their shadows), transparent
//! world groups, particles, panel views, UI. Within one step any order of the classes is allowed.

/// Draw classes of §17.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// `W`: world surface group pass.
    World,
    /// `FAN`: light splat or mark on a world polygon.
    Fan,
    /// `SKY`: sky layer.
    Sky,
    /// `M`: thing model pass.
    Model,
    /// `Mt`: model tint, fade or additive pass.
    ModelTint,
    /// `SH`: projected shadow.
    Shadow,
    /// `WT`: transparent world group.
    Transparent,
    /// `PT`: particles.
    Particle,
    /// `PW`: a world draw inside a panel viewport.
    PanelWorld,
    /// `PM`: a model draw inside a panel viewport.
    PanelModel,
    /// `UI`: a UI draw of `2d`.
    Ui,
}

impl Class {
    /// The class of a census token. `M*` (not defined by §17) is read as a thing model draw; see the report's open
    /// questions.
    pub fn from_token(token: &str) -> Option<Class> {
        Some(match token {
            "W" => Class::World,
            "FAN" => Class::Fan,
            "SKY" => Class::Sky,
            "M" | "M*" => Class::Model,
            "Mt" => Class::ModelTint,
            "SH" => Class::Shadow,
            "WT" => Class::Transparent,
            "PT" => Class::Particle,
            "PW" => Class::PanelWorld,
            "PM" => Class::PanelModel,
            "UI" => Class::Ui,
            _ => return None,
        })
    }

    /// The step of §2 this class belongs to (1 world, 2 sky, 3 things, 4 transparent, 5 particles, 6 panel views,
    /// 7 UI).
    pub fn step(self) -> u8 {
        match self {
            Class::World | Class::Fan => 1,
            Class::Sky => 2,
            Class::Model | Class::ModelTint | Class::Shadow => 3,
            Class::Transparent => 4,
            Class::Particle => 5,
            Class::PanelWorld | Class::PanelModel => 6,
            Class::Ui => 7,
        }
    }
}

/// Whether a space-separated pattern (`"W FAN W ... M SH UI"`) has its classes in the order of §2. The elision `...`
/// is skipped. Returns the first offending token on failure.
pub fn check_order(pattern: &str) -> Result<(), String> {
    let mut last = 0u8;
    for token in pattern.split_whitespace() {
        if token == "..." {
            continue;
        }
        let class = Class::from_token(token).ok_or_else(|| format!("unknown class {token:?}"))?;
        let step = class.step();
        if step < last {
            return Err(format!("{token} (step {step}) after step {last}"));
        }
        last = step;
    }
    Ok(())
}

/// Counts of the tokens of each census token name in a pattern, skipping the elision.
pub fn count_token(pattern: &str, name: &str) -> usize {
    pattern.split_whitespace().filter(|t| *t == name).count()
}
