//! The `tga` loaded-data summary.

use serde_json::Value;
use vtm_trace::loaded::payload_hash;

use super::decode_rgba;
use crate::summary::{Summary, ok, rejected};

/// The TGA 2.0 footer signature at the end of a file.
pub const FOOTER_SIGNATURE: &[u8] = b"TRUEVISION-XFILE.\0";

/// Whether a file ends in a TGA 2.0 footer.
pub fn has_footer(bytes: &[u8]) -> bool {
    bytes.len() >= 26 && bytes.ends_with(FOOTER_SIGNATURE)
}

/// The summary of a `.tga` file: `rejected` when it is shorter than its header (the texture path accepts every other
/// file).
pub fn summary(bytes: &[u8]) -> Summary {
    let Some((h, rgba)) = decode_rgba(bytes) else {
        return rejected();
    };
    let mut s = ok();
    let mut put = |k: &str, v: Value| {
        s.insert(k.into(), v);
    };
    put("width", h.width.into());
    put("height", h.height.into());
    put("image_type", h.image_type.into());
    put("bpp", h.depth.into());
    put("alpha_bits", h.alpha_bits().into());
    let origin = match (h.top_first(), h.right_first()) {
        (false, false) => "bottom_left",
        (false, true) => "bottom_right",
        (true, false) => "top_left",
        (true, true) => "top_right",
    };
    put("origin", origin.into());
    put("id_length", h.id_length.into());
    put("colormap", (h.colormap_type != 0).into());
    put("footer", has_footer(bytes).into());
    put("rgba_sha256", payload_hash(&rgba).into());
    let alphas = rgba.chunks_exact(4).map(|p| p[3]);
    put(
        "alpha_min",
        alphas.clone().min().map_or(Value::Null, Value::from),
    );
    put("alpha_max", alphas.max().map_or(Value::Null, Value::from));
    s
}
