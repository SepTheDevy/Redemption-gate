//! The clean world render layer: projection and eye coordinates, clip planes,
//! the sector walk and portal narrowing, material mode device states, fog state, frame and draw
//! class order, the single-texture pass plan with lightmap references, the lightmap upload and texel expansion, the skinning blend,
//! the light style curves, light splats, shadows, marks and queued effects,
//! particle emitters of all fourteen types and the game trigonometry the projection and the camera share.
//!
//! All of this is CPU maths and state logic that tests run without a GPU. `scene` turns the plain-data draws of a
//! world view into `RenderDevice` requests (clipping, mode states, fog); the wgpu device executes them.

pub mod arena;
pub mod census;
pub mod effects;
pub mod facing;
pub mod fog;
pub mod gentle;
pub mod lightmap;
pub mod lod;
pub mod modes;
pub mod motion;
pub mod particles;
pub mod passes;
pub mod projection;
pub mod scene;
pub mod sectors;
pub mod shadow;
pub mod skin;
pub mod sphere;
pub mod splat;
pub mod styles;
pub mod trig;
