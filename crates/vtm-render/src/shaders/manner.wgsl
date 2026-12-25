// The look of a place as the shaders need it, filled in by manner.rs. Colours are linear light.
@group(0) @binding(15) var<uniform> manner: Manner;
struct Manner {
    // Tint of the light painted into the level, and how far that light leans towards it.
    tint: vec3f,
    lean: f32,
    // Share of the painted light that stays on walls and on people, then its contrast around
    // the pivot. An exponent of zero leaves it alone.
    keep: f32,
    keep_people: f32,
    contrast: f32,
    pivot: f32,
    // Sun or moon, colour times strength. The flag is zero when the place keeps its old one.
    key: vec3f,
    has_key: f32,
    // Light from everywhere, colour times strength.
    fill: vec3f,
    // How far tall things in front of the party are darkened.
    clearing: f32,
    // A thin edge of light on people, colour times strength.
    rim: vec3f,
    // One when a look was written for this place. Zero keeps the light the game had before.
    dressed: f32,
    // Even air: its colour, and how much of the view it hides per world unit.
    haze: vec3f,
    density: f32,
    wet: f32,
    puddles: f32,
    streaks: f32,
    snow: f32,
    // How strongly every lamp glows in the air.
    halos: f32,
    // What the player has set in the lighting panel, one for the place as it came.
    lamp_power: f32,
    key_power: f32,
    exposure: f32,
}
