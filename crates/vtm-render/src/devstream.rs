//! Reader and replayer of the neutral device command stream: every record is
//! turned into the corresponding [`RenderDevice`] request, in record order; `shot` records are handed to a
//! callback. Payloads are kept by digest only while a later record still needs them (a first pass counts uses).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use crate::device::{
    Address, ArgSource, Argb, Blend, ClearFlags, ClearRect, CmpFunc, Cull, DeviceError, DrawCall,
    Filter, FogMode, GammaRamp, MipFilter, Primitive, Rect, RenderDevice, RenderState, Shade,
    StageState, TexArg, TexOp, TexelFormat, TextureDesc, VertexFormat, Viewport, ZEnable,
};

/// Errors of reading or replaying a stream.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("line {line}: {msg}")]
    Format { line: usize, msg: String },
    #[error("line {line}: device: {err}")]
    Device { line: usize, err: DeviceError },
    #[error("shot {name}: {msg}")]
    Shot { name: String, msg: String },
}

/// A `shot` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub name: String,
    pub file: String,
    pub gamma_file: Option<String>,
    pub w: u32,
    pub h: u32,
}

/// The stream header's essentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub case: String,
    pub width: u32,
    pub height: u32,
}

/// Counts of a finished replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub records: usize,
    pub draws: usize,
    pub presents: usize,
    pub shots: usize,
}

fn open_lines(path: &Path) -> std::io::Result<impl Iterator<Item = std::io::Result<String>>> {
    let f = File::open(path)?;
    let gz = flate2::read::MultiGzDecoder::new(BufReader::with_capacity(1 << 20, f));
    Ok(BufReader::with_capacity(1 << 20, gz).lines())
}

/// Reads only the header (the first line).
pub fn read_header(path: &Path) -> Result<Header, ReplayError> {
    let line = open_lines(path)?.next().ok_or(ReplayError::Format {
        line: 1,
        msg: "empty stream".into(),
    })??;
    let v: Value = serde_json::from_str(&line).map_err(|e| ReplayError::Format {
        line: 1,
        msg: e.to_string(),
    })?;
    parse_header(&v).map_err(|msg| ReplayError::Format { line: 1, msg })
}

fn parse_header(v: &Value) -> Result<Header, String> {
    if v["k"] != "header" || v["format"] != "vtm-device-stream" {
        return Err("not a device stream header".into());
    }
    if v["version"] != 1 {
        return Err(format!("unsupported version {}", v["version"]));
    }
    let res = v["res"].as_array().ok_or("header without res")?;
    let dim = |i: usize| {
        res.get(i)
            .and_then(Value::as_u64)
            .map(|x| x as u32)
            .ok_or("bad res")
    };
    Ok(Header {
        case: v["case"].as_str().unwrap_or("").to_string(),
        width: dim(0)?,
        height: dim(1)?,
    })
}

const PAYLOAD_KEYS: [&str; 3] = ["data", "vb", "ib"];

/// First pass: how many records use each payload digest.
fn count_payloads(path: &Path) -> Result<HashMap<String, u32>, ReplayError> {
    let mut counts = HashMap::new();
    let pats: Vec<String> = PAYLOAD_KEYS
        .iter()
        .map(|k| format!("\"{k}_sha256\":\""))
        .collect();
    for line in open_lines(path)? {
        let line = line?;
        for p in &pats {
            for (i, _) in line.match_indices(p.as_str()) {
                if let Some(d) = line.get(i + p.len()..i + p.len() + 64) {
                    *counts.entry(d.to_string()).or_insert(0) += 1;
                }
            }
        }
    }
    Ok(counts)
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("odd hex length".into());
    }
    let b = s.as_bytes();
    let nib = |c: u8| -> Result<u8, String> {
        match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err("bad hex digit".into()),
        }
    };
    (0..b.len() / 2)
        .map(|i| Ok(nib(b[2 * i])? << 4 | nib(b[2 * i + 1])?))
        .collect()
}

struct Payloads {
    remaining: HashMap<String, u32>,
    kept: HashMap<String, std::rc::Rc<Vec<u8>>>,
}

impl Payloads {
    /// The payload `key` of record `r` (decoding it on its first occurrence).
    fn take(&mut self, r: &Value, key: &str) -> Result<std::rc::Rc<Vec<u8>>, String> {
        let digest = r[format!("{key}_sha256")]
            .as_str()
            .ok_or_else(|| format!("missing {key}_sha256"))?
            .to_string();
        let data = match r.get(key).and_then(Value::as_str) {
            Some(hex) => std::rc::Rc::new(hex_decode(hex)?),
            None => self
                .kept
                .get(&digest)
                .cloned()
                .ok_or_else(|| format!("payload {digest} used before it was given"))?,
        };
        let left = self.remaining.get_mut(&digest).map(|c| {
            *c = c.saturating_sub(1);
            *c
        });
        match left {
            Some(n) if n > 0 => {
                self.kept.insert(digest, data.clone());
            }
            _ => {
                self.kept.remove(&digest);
            }
        }
        Ok(data)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Value parsing

fn strip<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.strip_prefix(prefix)
}

fn cmp_func(v: &Value) -> Option<CmpFunc> {
    Some(match strip(v.as_str()?, "D3DCMP_")? {
        "NEVER" => CmpFunc::Never,
        "LESS" => CmpFunc::Less,
        "EQUAL" => CmpFunc::Equal,
        "LESSEQUAL" => CmpFunc::LessEqual,
        "GREATER" => CmpFunc::Greater,
        "NOTEQUAL" => CmpFunc::NotEqual,
        "GREATEREQUAL" => CmpFunc::GreaterEqual,
        "ALWAYS" => CmpFunc::Always,
        _ => return None,
    })
}

fn blend(v: &Value) -> Option<Blend> {
    Some(match strip(v.as_str()?, "D3DBLEND_")? {
        "ZERO" => Blend::Zero,
        "ONE" => Blend::One,
        "SRCCOLOR" => Blend::SrcColor,
        "INVSRCCOLOR" => Blend::InvSrcColor,
        "SRCALPHA" => Blend::SrcAlpha,
        "INVSRCALPHA" => Blend::InvSrcAlpha,
        "DESTALPHA" => Blend::DestAlpha,
        "INVDESTALPHA" => Blend::InvDestAlpha,
        "DESTCOLOR" => Blend::DestColor,
        "INVDESTCOLOR" => Blend::InvDestColor,
        "SRCALPHASAT" => Blend::SrcAlphaSat,
        "BOTHSRCALPHA" => Blend::BothSrcAlpha,
        "BOTHINVSRCALPHA" => Blend::BothInvSrcAlpha,
        _ => return None,
    })
}

fn fog_mode(v: &Value) -> Option<FogMode> {
    Some(match strip(v.as_str()?, "D3DFOG_")? {
        "NONE" => FogMode::None,
        "EXP" => FogMode::Exp,
        "EXP2" => FogMode::Exp2,
        "LINEAR" => FogMode::Linear,
        _ => return None,
    })
}

fn boolean(v: &Value) -> Option<bool> {
    v.as_bool().or_else(|| v.as_u64().map(|x| x != 0))
}

fn color(v: &Value) -> Option<Argb> {
    let a = v.as_array()?;
    let c = |i: usize| a.get(i).and_then(Value::as_u64).map(|x| x.min(255) as u8);
    Some(Argb::new(c(0)?, c(1)?, c(2)?, c(3)?))
}

fn float(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn uint(v: &Value) -> Option<u32> {
    v.as_u64().map(|x| x.min(u64::from(u32::MAX)) as u32)
}

/// Parses one render state (`D3DRENDERSTATE_*` name and typed value).
pub fn parse_render_state(name: &str, v: &Value) -> Result<RenderState, String> {
    let bad = || format!("bad value {v} for {name}");
    let n = strip(name, "D3DRENDERSTATE_").ok_or_else(|| format!("unknown render state {name}"))?;
    Ok(match n {
        "ZENABLE" => RenderState::ZEnable(match v {
            Value::String(s) => match s.as_str() {
                "D3DZB_FALSE" => ZEnable::False,
                "D3DZB_TRUE" => ZEnable::True,
                "D3DZB_USEW" => ZEnable::UseW,
                _ => return Err(bad()),
            },
            Value::Bool(b) => {
                if *b {
                    ZEnable::True
                } else {
                    ZEnable::False
                }
            }
            Value::Number(x) => match x.as_u64() {
                Some(0) => ZEnable::False,
                Some(1) => ZEnable::True,
                Some(2) => ZEnable::UseW,
                _ => return Err(bad()),
            },
            _ => return Err(bad()),
        }),
        "ZWRITEENABLE" => RenderState::ZWriteEnable(boolean(v).ok_or_else(bad)?),
        "ZFUNC" => RenderState::ZFunc(cmp_func(v).ok_or_else(bad)?),
        "ZBIAS" => RenderState::ZBias(uint(v).ok_or_else(bad)?.min(16)),
        "ALPHATESTENABLE" => RenderState::AlphaTestEnable(boolean(v).ok_or_else(bad)?),
        "ALPHAFUNC" => RenderState::AlphaFunc(cmp_func(v).ok_or_else(bad)?),
        "ALPHAREF" => RenderState::AlphaRef(uint(v).ok_or_else(bad)?),
        "ALPHABLENDENABLE" => RenderState::AlphaBlendEnable(boolean(v).ok_or_else(bad)?),
        "SRCBLEND" => RenderState::SrcBlend(blend(v).ok_or_else(bad)?),
        "DESTBLEND" => RenderState::DestBlend(blend(v).ok_or_else(bad)?),
        "CULLMODE" => RenderState::CullMode(match v.as_str().ok_or_else(bad)? {
            "D3DCULL_NONE" => Cull::None,
            "D3DCULL_CW" => Cull::Cw,
            "D3DCULL_CCW" => Cull::Ccw,
            _ => return Err(bad()),
        }),
        "SHADEMODE" => RenderState::ShadeMode(match v.as_str().ok_or_else(bad)? {
            "D3DSHADE_FLAT" => Shade::Flat,
            "D3DSHADE_GOURAUD" | "D3DSHADE_PHONG" => Shade::Gouraud,
            _ => return Err(bad()),
        }),
        "FOGENABLE" => RenderState::FogEnable(boolean(v).ok_or_else(bad)?),
        "FOGTABLEMODE" => RenderState::FogTableMode(fog_mode(v).ok_or_else(bad)?),
        "FOGVERTEXMODE" => RenderState::FogVertexMode(fog_mode(v).ok_or_else(bad)?),
        "FOGSTART" | "FOGTABLESTART" => RenderState::FogStart(float(v).ok_or_else(bad)?),
        "FOGEND" | "FOGTABLEEND" => RenderState::FogEnd(float(v).ok_or_else(bad)?),
        "FOGDENSITY" | "FOGTABLEDENSITY" => RenderState::FogDensity(float(v).ok_or_else(bad)?),
        "FOGCOLOR" => RenderState::FogColor(color(v).ok_or_else(bad)?),
        "SPECULARENABLE" => RenderState::SpecularEnable(boolean(v).ok_or_else(bad)?),
        "TEXTUREFACTOR" => RenderState::TextureFactor(color(v).ok_or_else(bad)?),
        _ => RenderState::Inert,
    })
}

fn tex_op(v: &Value) -> Option<TexOp> {
    Some(match strip(v.as_str()?, "D3DTOP_")? {
        "DISABLE" => TexOp::Disable,
        "SELECTARG1" => TexOp::SelectArg1,
        "SELECTARG2" => TexOp::SelectArg2,
        "MODULATE" => TexOp::Modulate,
        "MODULATE2X" => TexOp::Modulate2x,
        "MODULATE4X" => TexOp::Modulate4x,
        "ADD" => TexOp::Add,
        "ADDSIGNED" => TexOp::AddSigned,
        "ADDSIGNED2X" => TexOp::AddSigned2x,
        "SUBTRACT" => TexOp::Subtract,
        "ADDSMOOTH" => TexOp::AddSmooth,
        "BLENDDIFFUSEALPHA" => TexOp::BlendDiffuseAlpha,
        "BLENDTEXTUREALPHA" => TexOp::BlendTextureAlpha,
        "BLENDFACTORALPHA" => TexOp::BlendFactorAlpha,
        "BLENDTEXTUREALPHAPM" => TexOp::BlendTextureAlphaPm,
        "BLENDCURRENTALPHA" => TexOp::BlendCurrentAlpha,
        "PREMODULATE" => TexOp::PreModulate,
        "MODULATEALPHA_ADDCOLOR" => TexOp::ModulateAlphaAddColor,
        "MODULATECOLOR_ADDALPHA" => TexOp::ModulateColorAddAlpha,
        "MODULATEINVALPHA_ADDCOLOR" => TexOp::ModulateInvAlphaAddColor,
        "MODULATEINVCOLOR_ADDALPHA" => TexOp::ModulateInvColorAddAlpha,
        "BUMPENVMAP" => TexOp::BumpEnvMap,
        "BUMPENVMAPLUMINANCE" => TexOp::BumpEnvMapLuminance,
        "DOTPRODUCT3" => TexOp::DotProduct3,
        _ => return None,
    })
}

/// Parses a texture-stage argument (`["D3DTA_TEXTURE", "D3DTA_COMPLEMENT"]`) or a plain name.
pub fn parse_tex_arg(v: &Value) -> Option<TexArg> {
    let names: Vec<&str> = match v {
        Value::Array(a) => a.iter().map(Value::as_str).collect::<Option<_>>()?,
        Value::String(s) => vec![s.as_str()],
        _ => return None,
    };
    let mut arg = TexArg::plain(ArgSource::Current);
    let mut have_source = false;
    for n in names {
        match strip(n, "D3DTA_")? {
            "COMPLEMENT" => arg.complement = true,
            "ALPHAREPLICATE" => arg.alpha_replicate = true,
            src => {
                arg.source = match src {
                    "DIFFUSE" => ArgSource::Diffuse,
                    "CURRENT" => ArgSource::Current,
                    "TEXTURE" => ArgSource::Texture,
                    "TFACTOR" => ArgSource::TFactor,
                    "SPECULAR" => ArgSource::Specular,
                    _ => return None,
                };
                have_source = true;
            }
        }
    }
    have_source.then_some(arg)
}

fn address(v: &Value) -> Option<Address> {
    Some(match strip(v.as_str()?, "D3DTADDRESS_")? {
        "WRAP" => Address::Wrap,
        "MIRROR" => Address::Mirror,
        "CLAMP" => Address::Clamp,
        "BORDER" => Address::Border,
        _ => return None,
    })
}

fn filter(v: &Value, prefix: &str) -> Option<Filter> {
    Some(match strip(v.as_str()?, prefix)? {
        "POINT" => Filter::Point,
        "LINEAR" | "FLATCUBIC" | "GAUSSIANCUBIC" | "ANISOTROPIC" => Filter::Linear,
        _ => return None,
    })
}

/// Parses one texture-stage state; `ADDRESS` gives two states (U and V).
pub fn parse_stage_state(name: &str, v: &Value) -> Result<Vec<StageState>, String> {
    let bad = || format!("bad value {v} for {name}");
    let n = strip(name, "D3DTSS_").ok_or_else(|| format!("unknown stage state {name}"))?;
    Ok(vec![match n {
        "COLOROP" => StageState::ColorOp(tex_op(v).ok_or_else(bad)?),
        "ALPHAOP" => StageState::AlphaOp(tex_op(v).ok_or_else(bad)?),
        "COLORARG1" => StageState::ColorArg1(parse_tex_arg(v).ok_or_else(bad)?),
        "COLORARG2" => StageState::ColorArg2(parse_tex_arg(v).ok_or_else(bad)?),
        "ALPHAARG1" => StageState::AlphaArg1(parse_tex_arg(v).ok_or_else(bad)?),
        "ALPHAARG2" => StageState::AlphaArg2(parse_tex_arg(v).ok_or_else(bad)?),
        "TEXCOORDINDEX" => {
            let (index, gen_mode) = match v {
                Value::Object(_) => (
                    uint(&v["index"]).ok_or_else(bad)?,
                    v["gen"].as_str().unwrap_or(""),
                ),
                _ => (uint(v).ok_or_else(bad)? & 0xffff, "D3DTSS_TCI_PASSTHRU"),
            };
            if gen_mode != "D3DTSS_TCI_PASSTHRU" {
                log::warn!(
                    "vtm-render: texture-coordinate generation {gen_mode} not supported; pass-through used"
                );
            }
            StageState::TexCoordIndex(index)
        }
        "ADDRESS" => {
            let a = address(v).ok_or_else(bad)?;
            return Ok(vec![StageState::AddressU(a), StageState::AddressV(a)]);
        }
        "ADDRESSU" => StageState::AddressU(address(v).ok_or_else(bad)?),
        "ADDRESSV" => StageState::AddressV(address(v).ok_or_else(bad)?),
        "MAGFILTER" => StageState::MagFilter(filter(v, "D3DTFG_").ok_or_else(bad)?),
        "MINFILTER" => StageState::MinFilter(filter(v, "D3DTFN_").ok_or_else(bad)?),
        "MIPFILTER" => StageState::MipFilter(match strip(v.as_str().ok_or_else(bad)?, "D3DTFP_") {
            Some("NONE") => MipFilter::None,
            Some("POINT") => MipFilter::Point,
            Some("LINEAR") => MipFilter::Linear,
            _ => return Err(bad()),
        }),
        "BORDERCOLOR" => StageState::BorderColor(color(v).ok_or_else(bad)?),
        _ => StageState::Inert,
    }])
}

fn primitive(v: &Value) -> Option<Primitive> {
    Some(match strip(v.as_str()?, "D3DPT_")? {
        "POINTLIST" => Primitive::PointList,
        "LINELIST" => Primitive::LineList,
        "LINESTRIP" => Primitive::LineStrip,
        "TRIANGLELIST" => Primitive::TriangleList,
        "TRIANGLESTRIP" => Primitive::TriangleStrip,
        "TRIANGLEFAN" => Primitive::TriangleFan,
        _ => return None,
    })
}

/// Parses an FVF name list (SDK layout order).
pub fn parse_fvf(v: &Value) -> Result<VertexFormat, String> {
    let mut f = VertexFormat::default();
    let mut sets = 0usize;
    let mut sizes: HashMap<usize, u8> = HashMap::new();
    for n in v.as_array().ok_or("fvf is not a list")? {
        let n = n.as_str().ok_or("fvf entry is not a string")?;
        let s = strip(n, "D3DFVF_").ok_or_else(|| format!("bad fvf {n}"))?;
        match s {
            "XYZRHW" => f.xyzrhw = true,
            "XYZ" => f.xyzrhw = false,
            "NORMAL" => f.normal = true,
            "DIFFUSE" => f.diffuse = true,
            "SPECULAR" => f.specular = true,
            _ if s.starts_with("TEXCOORDSIZE") => {
                // TEXCOORDSIZEn(i)
                let rest = &s["TEXCOORDSIZE".len()..];
                let (size, idx) = rest
                    .strip_suffix(')')
                    .and_then(|r| r.split_once('('))
                    .ok_or_else(|| format!("bad fvf {n}"))?;
                let size: u8 = size.parse().map_err(|_| format!("bad fvf {n}"))?;
                let idx: usize = idx.parse().map_err(|_| format!("bad fvf {n}"))?;
                sizes.insert(idx, size);
            }
            _ if s.starts_with("TEX") => {
                sets = s[3..].parse().map_err(|_| format!("bad fvf {n}"))?;
            }
            _ => return Err(format!("unsupported fvf {n}")),
        }
    }
    f.tex_sizes = (0..sets)
        .map(|i| sizes.get(&i).copied().unwrap_or(2))
        .collect();
    Ok(f)
}

fn viewport(r: &Value) -> Option<Viewport> {
    Some(Viewport {
        x: uint(&r["x"])?,
        y: uint(&r["y"])?,
        w: uint(&r["w"])?,
        h: uint(&r["h"])?,
        min_z: float(&r["min_z"]).unwrap_or(0.0),
        max_z: float(&r["max_z"]).unwrap_or(1.0),
    })
}

fn rect(v: &Value) -> Option<Rect> {
    let a = v.as_array()?;
    let c = |i: usize| a.get(i).and_then(uint);
    Some(Rect {
        x: c(0)?,
        y: c(1)?,
        w: c(2)?,
        h: c(3)?,
    })
}

fn apply_rs(dev: &mut dyn RenderDevice, name: &str, v: &Value) -> Result<(), String> {
    if name.starts_with("D3DRENDERSTATE_WRAP") && v.as_array().is_some_and(|a| !a.is_empty()) {
        log::warn!(
            "vtm-render: {name} {v} (texture wrapping of interpolation) is not specified; ignored"
        );
    }
    if name == "D3DRENDERSTATE_FILLMODE" && v != "D3DFILL_SOLID" {
        log::warn!("vtm-render: fill mode {v} is not specified; solid used");
    }
    dev.set_render_state(parse_render_state(name, v)?);
    Ok(())
}

fn apply_tss(
    dev: &mut dyn RenderDevice,
    stage: usize,
    name: &str,
    v: &Value,
) -> Result<(), String> {
    for s in parse_stage_state(name, v)? {
        dev.set_stage_state(stage, s);
    }
    Ok(())
}

/// Replays the stream at `path` into `dev`. `on_shot` is called at every `shot` record with the device in the
/// state the shot records.
pub fn replay(
    path: &Path,
    dev: &mut dyn RenderDevice,
    on_shot: &mut dyn FnMut(&Shot, &mut dyn RenderDevice) -> Result<(), String>,
) -> Result<Summary, ReplayError> {
    let mut payloads = Payloads {
        remaining: count_payloads(path)?,
        kept: HashMap::new(),
    };
    let mut sum = Summary::default();
    for (i, line) in open_lines(path)?.enumerate() {
        let ln = i + 1;
        let line = line?;
        let r: Value = serde_json::from_str(&line).map_err(|e| ReplayError::Format {
            line: ln,
            msg: e.to_string(),
        })?;
        sum.records += 1;
        let fmt = |msg: String| ReplayError::Format { line: ln, msg };
        let dev_err = |err: DeviceError| ReplayError::Device { line: ln, err };
        let k = r["k"]
            .as_str()
            .ok_or_else(|| fmt("record without k".into()))?;
        match k {
            "header" => {
                let h = parse_header(&r).map_err(fmt)?;
                if (h.width, h.height) != dev.size() {
                    return Err(fmt(format!(
                        "stream is {}x{}, device is {}x{}",
                        h.width,
                        h.height,
                        dev.size().0,
                        dev.size().1
                    )));
                }
            }
            "initial_state" => {
                if let Some(m) = r["rs"].as_object() {
                    for (name, v) in m {
                        apply_rs(dev, name, v).map_err(fmt)?;
                    }
                }
                if let Some(stages) = r["tss"].as_array() {
                    for (s, m) in stages.iter().enumerate() {
                        if let Some(m) = m.as_object() {
                            for (name, v) in m {
                                apply_tss(dev, s, name, v).map_err(fmt)?;
                            }
                        }
                    }
                }
                if let Some(vp) = viewport(&r["viewport"]) {
                    dev.set_viewport(vp);
                }
            }
            "tex_create" => {
                let id = uint(&r["tex"]).ok_or_else(|| fmt("bad tex".into()))?;
                let name = r["format"]["name"].as_str().unwrap_or("");
                let format = TexelFormat::from_name(name)
                    .ok_or_else(|| fmt(format!("unsupported texel format {name}")))?;
                let desc = TextureDesc {
                    width: uint(&r["w"]).ok_or_else(|| fmt("bad w".into()))?,
                    height: uint(&r["h"]).ok_or_else(|| fmt("bad h".into()))?,
                    levels: uint(&r["levels"]).unwrap_or(1),
                    format,
                };
                dev.create_texture(id, desc).map_err(dev_err)?;
            }
            "tex_upload" => {
                let id = uint(&r["tex"]).ok_or_else(|| fmt("bad tex".into()))?;
                let level = uint(&r["level"]).ok_or_else(|| fmt("bad level".into()))?;
                let rc = rect(&r["rect"]).ok_or_else(|| fmt("bad rect".into()))?;
                let data = payloads.take(&r, "data").map_err(fmt)?;
                dev.upload_texture(id, level, rc, &data).map_err(dev_err)?;
            }
            "tex_release" => {
                dev.release_texture(uint(&r["tex"]).ok_or_else(|| fmt("bad tex".into()))?);
            }
            "texture" => {
                let stage = uint(&r["stage"]).ok_or_else(|| fmt("bad stage".into()))? as usize;
                dev.set_texture(stage, uint(&r["tex"]));
            }
            "rs" => {
                let name = r["state"].as_str().ok_or_else(|| fmt("bad state".into()))?;
                apply_rs(dev, name, &r["value"]).map_err(fmt)?;
            }
            "tss" => {
                let stage = uint(&r["stage"]).ok_or_else(|| fmt("bad stage".into()))? as usize;
                let name = r["state"].as_str().ok_or_else(|| fmt("bad state".into()))?;
                apply_tss(dev, stage, name, &r["value"]).map_err(fmt)?;
            }
            "viewport" => dev.set_viewport(viewport(&r).ok_or_else(|| fmt("bad viewport".into()))?),
            "transform" | "material" | "light" | "light_enable" | "checkpoint" | "note"
            | "failed_call" => {}
            "begin_scene" => dev.begin_scene(),
            "end_scene" => dev.end_scene(),
            "clear" => {
                let mut flags = ClearFlags::default();
                for f in r["flags"]
                    .as_array()
                    .ok_or_else(|| fmt("bad flags".into()))?
                {
                    match f.as_str() {
                        Some("D3DCLEAR_TARGET") => flags.target = true,
                        Some("D3DCLEAR_ZBUFFER") => flags.zbuffer = true,
                        Some("D3DCLEAR_STENCIL") => flags.stencil = true,
                        _ => return Err(fmt(format!("bad clear flag {f}"))),
                    }
                }
                let rects: Option<Vec<ClearRect>> = match &r["rects"] {
                    Value::Null => None,
                    Value::Array(a) => Some(
                        a.iter()
                            .map(|q| {
                                let q = q.as_array()?;
                                let c =
                                    |i: usize| q.get(i).and_then(Value::as_i64).map(|x| x as i32);
                                Some([c(0)?, c(1)?, c(2)?, c(3)?])
                            })
                            .collect::<Option<_>>()
                            .ok_or_else(|| fmt("bad clear rect".into()))?,
                    ),
                    _ => return Err(fmt("bad rects".into())),
                };
                let col = color(&r["color"]).ok_or_else(|| fmt("bad color".into()))?;
                let z = float(&r["z"]).unwrap_or(1.0);
                dev.clear(
                    rects.as_deref(),
                    flags,
                    col,
                    z,
                    uint(&r["stencil"]).unwrap_or(0),
                );
            }
            "draw" => {
                let prim = primitive(&r["prim"]).ok_or_else(|| fmt("bad prim".into()))?;
                let format = parse_fvf(&r["fvf"]).map_err(fmt)?;
                let stride = uint(&r["stride"]).ok_or_else(|| fmt("bad stride".into()))? as usize;
                let count =
                    uint(&r["vertices"]).ok_or_else(|| fmt("bad vertices".into()))? as usize;
                let vb = payloads.take(&r, "vb").map_err(fmt)?;
                let ib = if r["indices"].is_null() {
                    None
                } else {
                    let b = payloads.take(&r, "ib").map_err(fmt)?;
                    Some(
                        b.chunks_exact(2)
                            .map(|c| u16::from_le_bytes([c[0], c[1]]))
                            .collect::<Vec<u16>>(),
                    )
                };
                dev.draw(&DrawCall {
                    primitive: prim,
                    format: &format,
                    stride,
                    vertex_count: count,
                    vertices: &vb,
                    indices: ib.as_deref(),
                });
                sum.draws += 1;
            }
            "rt_write" => {
                let rc = rect(&r["rect"]).ok_or_else(|| fmt("bad rect".into()))?;
                let data = payloads.take(&r, "data").map_err(fmt)?;
                dev.write_back_buffer(rc, &data).map_err(dev_err)?;
            }
            "gamma_ramp" => {
                let table = |key: &str| -> Result<[u16; 256], ReplayError> {
                    let a = r[key].as_array().ok_or_else(|| fmt(format!("bad {key}")))?;
                    if a.len() != 256 {
                        return Err(fmt(format!("{key} has {} entries", a.len())));
                    }
                    let mut t = [0u16; 256];
                    for (o, x) in t.iter_mut().zip(a) {
                        *o = x
                            .as_u64()
                            .ok_or_else(|| fmt(format!("bad {key}")))?
                            .min(65535) as u16;
                    }
                    Ok(t)
                };
                dev.set_gamma_ramp(&GammaRamp {
                    red: table("red")?,
                    green: table("green")?,
                    blue: table("blue")?,
                });
            }
            "shot" => {
                let shot = Shot {
                    name: r["name"].as_str().unwrap_or("").to_string(),
                    file: r["file"].as_str().unwrap_or("").to_string(),
                    gamma_file: r["gamma_file"].as_str().map(str::to_string),
                    w: uint(&r["w"]).unwrap_or(0),
                    h: uint(&r["h"]).unwrap_or(0),
                };
                on_shot(&shot, dev).map_err(|msg| ReplayError::Shot {
                    name: shot.name.clone(),
                    msg,
                })?;
                sum.shots += 1;
            }
            "present" => {
                dev.present().map_err(dev_err)?;
                sum.presents += 1;
            }
            "end" => {
                if let Some(n) = r["records"].as_u64()
                    && n as usize != sum.records
                {
                    return Err(fmt(format!("end says {n} records, read {}", sum.records)));
                }
            }
            other => return Err(fmt(format!("unknown record kind {other}"))),
        }
    }
    Ok(sum)
}
