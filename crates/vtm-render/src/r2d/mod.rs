//! The 2D pass: user interface and overlays as device draws.
//!
//! * [`mapping`]: layout space -> virtual screen -> output pixels.
//! * [`quad`]: UI quads and the full-screen tint quad: vertices, texture coordinates, diffuse, device states (§4, §5,
//!   §10.1, §11).
//! * [`image`]: UI images, element composition into layout images, keyed copies and fill words.
//! * [`text`]: glyphs from `.nfd` fonts into UI images, the shared colour tables.
//! * [`textbox`]: lines, rows, layouts, scrolling and wrapping of text boxes.
//! * [`message`]: screen messages: size, strips, content, fades.
//! * [`cursor`]: the cursor quad.
//! * [`frame`]: the plain draw list of a frame, its order, texture uploads and its execution on a
//!   `RenderDevice` as the UI layer composited after the scene, the gamma ramp last.
//!
//! Which layouts, elements, images, messages and cursor are shown is decided by the UI and handed over as a
//! [`frame::DrawList`]; nothing here holds UI behaviour.

pub mod cursor;
pub mod frame;
pub mod image;
pub mod mapping;
pub mod message;
pub mod quad;
pub mod text;
pub mod textbox;
