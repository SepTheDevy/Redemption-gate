//! FFmpeg (LGPL build, shared libraries) loaded at run time with `libloading`: the few public calls the Bink player
//! needs, declared by hand. Only the leading, long-stable fields of the public structs are declared; they are read
//! through pointers the libraries hand out, never allocated here.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

use libloading::Library;

use crate::VideoError;

/// AVMEDIA_TYPE_VIDEO / AVMEDIA_TYPE_AUDIO.
pub const MEDIA_VIDEO: c_int = 0;
pub const MEDIA_AUDIO: c_int = 1;
/// AV_SAMPLE_FMT_* values used by the Bink audio decoder.
pub const SAMPLE_S16: c_int = 1;
pub const SAMPLE_FLT: c_int = 3;
pub const SAMPLE_S16P: c_int = 6;
pub const SAMPLE_FLTP: c_int = 8;
/// AV_LOG_QUIET.
const LOG_QUIET: c_int = -8;

/// The leading fields of AVFormatContext.
#[repr(C)]
pub struct FormatContext {
    av_class: *const c_void,
    iformat: *const c_void,
    oformat: *const c_void,
    priv_data: *mut c_void,
    pb: *mut c_void,
    ctx_flags: c_int,
    pub nb_streams: u32,
    pub streams: *mut *mut Stream,
}

/// The leading fields of AVStream.
#[repr(C)]
pub struct Stream {
    av_class: *const c_void,
    pub index: c_int,
    pub id: c_int,
    pub codecpar: *mut CodecParameters,
}

/// The leading fields of AVCodecParameters.
#[repr(C)]
pub struct CodecParameters {
    pub codec_type: c_int,
    pub codec_id: c_int,
}

/// The leading fields of AVPacket.
#[repr(C)]
pub struct Packet {
    buf: *mut c_void,
    pub pts: i64,
    pub dts: i64,
    pub data: *mut u8,
    pub size: c_int,
    pub stream_index: c_int,
}

/// The leading fields of AVFrame.
#[repr(C)]
pub struct Frame {
    pub data: [*mut u8; 8],
    pub linesize: [c_int; 8],
    pub extended_data: *mut *mut u8,
    pub width: c_int,
    pub height: c_int,
    pub nb_samples: c_int,
    pub format: c_int,
}

macro_rules! ff_fns {
    ($($lib:literal . $field:ident : $name:literal => fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Fns { $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Fns {
            /// `libs` = [avutil, avcodec, avformat].
            fn load(libs: [&Library; 3]) -> Result<Fns, VideoError> {
                // SAFETY: each symbol is looked up by its public FFmpeg name and typed with its public prototype.
                unsafe {
                    Ok(Fns { $($field: *libs[$lib].get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(
                        concat!($name, "\0").as_bytes()).map_err(|e| VideoError::Library(format!("{}: {e}", $name)))?,)* })
                }
            }
        }
    };
}

ff_fns! {
    0.log_set_level: "av_log_set_level" => fn(c_int);
    0.frame_alloc: "av_frame_alloc" => fn() -> *mut Frame;
    0.frame_free: "av_frame_free" => fn(*mut *mut Frame);
    0.frame_unref: "av_frame_unref" => fn(*mut Frame);
    1.packet_alloc: "av_packet_alloc" => fn() -> *mut Packet;
    1.packet_free: "av_packet_free" => fn(*mut *mut Packet);
    1.packet_unref: "av_packet_unref" => fn(*mut Packet);
    1.find_decoder: "avcodec_find_decoder" => fn(c_int) -> *const c_void;
    1.alloc_context: "avcodec_alloc_context3" => fn(*const c_void) -> *mut c_void;
    1.free_context: "avcodec_free_context" => fn(*mut *mut c_void);
    1.parameters_to_context: "avcodec_parameters_to_context" => fn(*mut c_void, *const CodecParameters) -> c_int;
    1.open: "avcodec_open2" => fn(*mut c_void, *const c_void, *mut c_void) -> c_int;
    1.send_packet: "avcodec_send_packet" => fn(*mut c_void, *const Packet) -> c_int;
    1.receive_frame: "avcodec_receive_frame" => fn(*mut c_void, *mut Frame) -> c_int;
    2.open_input: "avformat_open_input" => fn(*mut *mut FormatContext, *const c_char, *const c_void, *mut c_void) -> c_int;
    2.close_input: "avformat_close_input" => fn(*mut *mut FormatContext);
    2.read_frame: "av_read_frame" => fn(*mut FormatContext, *mut Packet) -> c_int;
}

/// The three FFmpeg libraries.
pub struct Ffmpeg {
    fns: Fns,
    _format: Library,
    _codec: Library,
    _util: Library,
}

/// File names of (avutil, avcodec, avformat) of FFmpeg 6.1 per platform.
pub fn library_names() -> [&'static str; 3] {
    if cfg!(windows) {
        ["avutil-58.dll", "avcodec-60.dll", "avformat-60.dll"]
    } else if cfg!(target_os = "macos") {
        [
            "libavutil.58.dylib",
            "libavcodec.60.dylib",
            "libavformat.60.dylib",
        ]
    } else {
        ["libavutil.so.58", "libavcodec.so.60", "libavformat.so.60"]
    }
}

impl Ffmpeg {
    /// Load FFmpeg from `dir` (full paths, in dependency order) or, with None, by name from the library path.
    pub fn load(dir: Option<&Path>) -> Result<Arc<Ffmpeg>, VideoError> {
        let open = |name: &str| {
            let path = dir.map_or_else(|| Path::new(name).to_path_buf(), |d| d.join(name));
            // SAFETY: loading the FFmpeg libraries runs their constructors only, which have no preconditions.
            unsafe { Library::new(&path) }
                .map_err(|e| VideoError::Library(format!("{}: {e}", path.display())))
        };
        let [u, c, f] = library_names();
        let util = open(u)?;
        let codec = open(c)?;
        let format = open(f)?;
        let fns = Fns::load([&util, &codec, &format])?;
        // SAFETY: av_log_set_level only stores the level.
        unsafe { (fns.log_set_level)(LOG_QUIET) };
        Ok(Arc::new(Ffmpeg {
            fns,
            _format: format,
            _codec: codec,
            _util: util,
        }))
    }
}

/// One decoded unit from the demuxer.
pub enum Unit {
    /// A video frame: (Y, U, V) planes copied out with their sizes.
    Video(crate::yuv::Picture),
    /// Interleaved float samples of one audio packet of the first audio stream, all frames the decoder gave for it.
    Audio { samples: Vec<f32>, channels: usize },
}

/// A demuxer + decoders for one file.
pub struct Demuxer {
    ff: Arc<Ffmpeg>,
    fmt: *mut FormatContext,
    video: Option<(c_int, *mut c_void)>,
    audio: Option<(c_int, *mut c_void)>,
    audio_channels: usize,
    packet: *mut Packet,
    frame: *mut Frame,
}

// SAFETY: the FFmpeg contexts are owned by this value and only used through `&mut self`.
unsafe impl Send for Demuxer {}

impl Demuxer {
    /// Open `path` and set up the video decoder and, with `audio_channels` (from the file header), the decoder of
    /// the first audio stream.
    pub fn open(
        ff: Arc<Ffmpeg>,
        path: &Path,
        audio_channels: Option<usize>,
    ) -> Result<Demuxer, VideoError> {
        let with_audio = audio_channels.is_some();
        let cpath = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| VideoError::Format("path".into()))?;
        let f = &ff.fns;
        let mut fmt: *mut FormatContext = ptr::null_mut();
        // SAFETY: fmt is a valid out-pointer; the path is NUL-terminated.
        let r = unsafe { (f.open_input)(&mut fmt, cpath.as_ptr(), ptr::null(), ptr::null_mut()) };
        if r < 0 || fmt.is_null() {
            return Err(VideoError::Format(format!(
                "{}: FFmpeg cannot open it ({r})",
                path.display()
            )));
        }
        // SAFETY: allocation calls without preconditions.
        let (packet, frame) = unsafe { ((f.packet_alloc)(), (f.frame_alloc)()) };
        let mut d = Demuxer {
            ff: ff.clone(),
            fmt,
            video: None,
            audio: None,
            audio_channels: audio_channels.unwrap_or(1).max(1),
            packet,
            frame,
        };
        if packet.is_null() || frame.is_null() {
            return Err(VideoError::Library("allocation failed".into()));
        }
        // SAFETY: fmt is an open format context; streams holds nb_streams valid stream pointers.
        let streams: Vec<*mut Stream> = unsafe {
            let n = (*fmt).nb_streams as usize;
            (0..n).map(|i| *(*fmt).streams.add(i)).collect()
        };
        for s in streams {
            // SAFETY: s is a valid stream with codec parameters.
            let (index, par) = unsafe { ((*s).index, (*s).codecpar) };
            // SAFETY: par is valid.
            let kind = unsafe { (*par).codec_type };
            let want = (kind == MEDIA_VIDEO && d.video.is_none())
                || (with_audio && kind == MEDIA_AUDIO && d.audio.is_none());
            if !want {
                continue;
            }
            let ctx = open_decoder(&ff, par)?;
            if kind == MEDIA_VIDEO {
                d.video = Some((index, ctx));
            } else {
                d.audio = Some((index, ctx));
            }
        }
        if d.video.is_none() {
            return Err(VideoError::Format(format!(
                "{}: no video stream",
                path.display()
            )));
        }
        Ok(d)
    }

    /// Read and decode the next unit (video frame or audio packet); None at the end of the file.
    pub fn next_unit(&mut self) -> Result<Option<Unit>, VideoError> {
        let ff = self.ff.clone();
        let f = &ff.fns;
        loop {
            // SAFETY: fmt and packet are valid; the packet is unreferenced after use.
            let r = unsafe { (f.read_frame)(self.fmt, self.packet) };
            if r < 0 {
                return Ok(None);
            }
            // SAFETY: packet was filled by av_read_frame.
            let index = unsafe { (*self.packet).stream_index };
            let unit = if self.video.is_some_and(|(i, _)| i == index) {
                let ctx = self.video.unwrap().1;
                self.decode(ctx, true)?
            } else if self.audio.is_some_and(|(i, _)| i == index) {
                let ctx = self.audio.unwrap().1;
                self.decode(ctx, false)?
            } else {
                None
            };
            // SAFETY: the packet is valid.
            unsafe { (f.packet_unref)(self.packet) };
            if let Some(u) = unit {
                return Ok(Some(u));
            }
        }
    }

    fn decode(&self, ctx: *mut c_void, video: bool) -> Result<Option<Unit>, VideoError> {
        let f = &self.ff.fns;
        // SAFETY: ctx is an open decoder, packet holds the current packet.
        let r = unsafe { (f.send_packet)(ctx, self.packet) };
        if r < 0 {
            return Err(VideoError::Decode(format!("send packet ({r})")));
        }
        let mut picture = None;
        let mut samples = Vec::new();
        let channels = self.audio_channels;
        // SAFETY: frame is a valid AVFrame; the decoder fills it and it is unreferenced after use.
        while unsafe { (f.receive_frame)(ctx, self.frame) } >= 0 {
            let fr = unsafe { &*self.frame };
            if video {
                picture = Some(copy_picture(fr));
            } else {
                append_samples(fr, channels, &mut samples)?;
            }
            unsafe { (f.frame_unref)(self.frame) };
        }
        Ok(if video {
            picture.map(Unit::Video)
        } else {
            Some(Unit::Audio { samples, channels })
        })
    }
}

fn open_decoder(ff: &Ffmpeg, par: *const CodecParameters) -> Result<*mut c_void, VideoError> {
    let f = &ff.fns;
    // SAFETY: par is a valid AVCodecParameters; the decoder lookup and context calls follow the public API.
    unsafe {
        let codec = (f.find_decoder)((*par).codec_id);
        if codec.is_null() {
            return Err(VideoError::Library(format!(
                "no decoder for codec id {}",
                (*par).codec_id
            )));
        }
        let mut ctx = (f.alloc_context)(codec);
        if ctx.is_null() {
            return Err(VideoError::Library("avcodec_alloc_context3 failed".into()));
        }
        if (f.parameters_to_context)(ctx, par) < 0 || (f.open)(ctx, codec, ptr::null_mut()) < 0 {
            (f.free_context)(&mut ctx);
            return Err(VideoError::Library("cannot open decoder".into()));
        }
        Ok(ctx)
    }
}

/// Copy the Y, U, V planes of a decoded frame (4:2:0) out of FFmpeg's buffers, unchanged.
fn copy_picture(fr: &Frame) -> crate::yuv::Picture {
    let (w, h) = (fr.width.max(0) as usize, fr.height.max(0) as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let plane = |i: usize, pw: usize, ph: usize| {
        let mut out = Vec::with_capacity(pw * ph);
        let stride = fr.linesize[i] as isize;
        for row in 0..ph {
            // SAFETY: plane i of a decoded 4:2:0 frame holds `ph` rows of at least `pw` bytes at `stride` spacing.
            let line =
                unsafe { std::slice::from_raw_parts(fr.data[i].offset(row as isize * stride), pw) };
            out.extend_from_slice(line);
        }
        out
    };
    crate::yuv::Picture {
        width: w,
        height: h,
        y: plane(0, w, h),
        u: plane(1, cw, ch),
        v: plane(2, cw, ch),
    }
}

/// Append the samples of an audio frame with `ch` channels as interleaved floats.
fn append_samples(fr: &Frame, ch: usize, out: &mut Vec<f32>) -> Result<(), VideoError> {
    let n = fr.nb_samples.max(0) as usize;
    // SAFETY (all arms): a decoded audio frame holds nb_samples samples per channel, one plane per channel for the
    // planar formats, interleaved in data[0] otherwise.
    match fr.format {
        SAMPLE_FLTP => {
            for i in 0..n {
                for c in 0..ch {
                    out.push(unsafe { *(fr.data[c] as *const f32).add(i) });
                }
            }
        }
        SAMPLE_S16P => {
            for i in 0..n {
                for c in 0..ch {
                    out.push(f32::from(unsafe { *(fr.data[c] as *const i16).add(i) }) / 32768.0);
                }
            }
        }
        SAMPLE_FLT => {
            out.extend_from_slice(unsafe {
                std::slice::from_raw_parts(fr.data[0] as *const f32, n * ch)
            });
        }
        SAMPLE_S16 => {
            let s = unsafe { std::slice::from_raw_parts(fr.data[0] as *const i16, n * ch) };
            out.extend(s.iter().map(|&x| f32::from(x) / 32768.0));
        }
        other => {
            return Err(VideoError::Decode(format!(
                "unsupported audio sample format {other}"
            )));
        }
    }
    Ok(())
}

impl Drop for Demuxer {
    fn drop(&mut self) {
        let f = &self.ff.fns;
        // SAFETY: every handle was created by `open` and is freed once.
        unsafe {
            for (_, mut ctx) in [self.video.take(), self.audio.take()].into_iter().flatten() {
                (f.free_context)(&mut ctx);
            }
            (f.packet_free)(&mut self.packet);
            (f.frame_free)(&mut self.frame);
            (f.close_input)(&mut self.fmt);
        }
    }
}
