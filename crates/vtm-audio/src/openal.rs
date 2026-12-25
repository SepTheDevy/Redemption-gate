//! OpenAL Soft output, loaded at run time through `libloading` (no binding crate).
//!
//! OpenAL only receives the finished bus (mixer §5.1): 16-bit stereo at the bus rate through one source with gain 1,
//! direct channels (no panning of the two bus channels), no distance model and no effect. A loopback device
//! (`ALC_SOFT_loopback`) renders the same output offline for deterministic tests; it renders 32-bit float (so
//! OpenAL Soft's dithering of 16-bit output never applies) which is converted back to 16-bit exactly.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_uint, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

use libloading::Library;

use crate::AudioError;
use crate::mixer::Mixer;

type ALuint = c_uint;
type ALint = c_int;
type ALenum = c_int;
type ALsizei = c_int;
type Device = *mut c_void;
type Context = *mut c_void;

const AL_NONE: ALenum = 0;
const AL_TRUE: ALint = 1;
const AL_SOURCE_RELATIVE: ALenum = 0x202;
const AL_POSITION: ALenum = 0x1004;
const AL_GAIN: ALenum = 0x100A;
const AL_SOURCE_STATE: ALenum = 0x1010;
const AL_PLAYING: ALint = 0x1012;
const AL_BUFFERS_QUEUED: ALenum = 0x1015;
const AL_BUFFERS_PROCESSED: ALenum = 0x1016;
const AL_ROLLOFF_FACTOR: ALenum = 0x1021;
const AL_FORMAT_STEREO16: ALenum = 0x1103;
const AL_DIRECT_CHANNELS_SOFT: ALenum = 0x1033;
const ALC_FREQUENCY: ALint = 0x1007;
const ALC_FORMAT_CHANNELS_SOFT: ALint = 0x1990;
const ALC_FORMAT_TYPE_SOFT: ALint = 0x1991;
const ALC_FLOAT_SOFT: ALint = 0x1406;
const ALC_STEREO_SOFT: ALint = 0x1501;
const ALC_HRTF_SOFT: ALint = 0x1992;
const ALC_OUTPUT_LIMITER_SOFT: ALint = 0x199A;
const ALC_FALSE: ALint = 0;

macro_rules! al_fns {
    ($($field:ident : $name:literal => fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Fns { $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Fns {
            fn load(lib: &Library) -> Result<Fns, AudioError> {
                // SAFETY: each symbol is looked up by its public OpenAL name and typed with its public prototype.
                unsafe {
                    Ok(Fns { $($field: *lib.get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(
                        concat!($name, "\0").as_bytes()).map_err(|e| AudioError::Library(format!("{}: {e}", $name)))?,)* })
                }
            }
        }
    };
}

al_fns! {
    open_device: "alcOpenDevice" => fn(*const c_char) -> Device;
    close_device: "alcCloseDevice" => fn(Device) -> u8;
    create_context: "alcCreateContext" => fn(Device, *const ALint) -> Context;
    destroy_context: "alcDestroyContext" => fn(Context);
    is_extension_present: "alcIsExtensionPresent" => fn(Device, *const c_char) -> u8;
    get_proc_address: "alcGetProcAddress" => fn(Device, *const c_char) -> *mut c_void;
    gen_sources: "alGenSources" => fn(ALsizei, *mut ALuint);
    delete_sources: "alDeleteSources" => fn(ALsizei, *const ALuint);
    gen_buffers: "alGenBuffers" => fn(ALsizei, *mut ALuint);
    delete_buffers: "alDeleteBuffers" => fn(ALsizei, *const ALuint);
    buffer_data: "alBufferData" => fn(ALuint, ALenum, *const c_void, ALsizei, ALsizei);
    source_queue_buffers: "alSourceQueueBuffers" => fn(ALuint, ALsizei, *const ALuint);
    source_unqueue_buffers: "alSourceUnqueueBuffers" => fn(ALuint, ALsizei, *mut ALuint);
    source_play: "alSourcePlay" => fn(ALuint);
    source_stop: "alSourceStop" => fn(ALuint);
    get_sourcei: "alGetSourcei" => fn(ALuint, ALenum, *mut ALint);
    sourcei: "alSourcei" => fn(ALuint, ALenum, ALint);
    sourcef: "alSourcef" => fn(ALuint, ALenum, c_float);
    source3f: "alSource3f" => fn(ALuint, ALenum, c_float, c_float, c_float);
    distance_model: "alDistanceModel" => fn(ALenum);
    get_error: "alGetError" => fn() -> ALenum;
}

type SetThreadContext = unsafe extern "C" fn(Context) -> u8;
type LoopbackOpen = unsafe extern "C" fn(*const c_char) -> Device;
type RenderSamples = unsafe extern "C" fn(Device, *mut c_void, ALsizei);

/// The OpenAL Soft library, loaded at run time.
pub struct OpenAl {
    fns: Fns,
    _lib: Library,
}

/// File names of the OpenAL Soft library per platform.
pub fn library_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["soft_oal.dll", "OpenAL32.dll"]
    } else if cfg!(target_os = "macos") {
        &["libopenal.1.dylib", "libopenal.dylib"]
    } else {
        &["libopenal.so.1", "libopenal.so"]
    }
}

impl OpenAl {
    /// Load OpenAL Soft from `dir` (by full path) or, with None, by name from the system's library path.
    pub fn load(dir: Option<&Path>) -> Result<Arc<OpenAl>, AudioError> {
        let mut last = String::from("no candidate");
        for name in library_names() {
            let path = dir.map_or_else(|| Path::new(name).to_path_buf(), |d| d.join(name));
            // SAFETY: loading OpenAL Soft runs its library constructors only, which have no preconditions.
            match unsafe { Library::new(&path) } {
                Ok(lib) => {
                    let fns = Fns::load(&lib)?;
                    return Ok(Arc::new(OpenAl { fns, _lib: lib }));
                }
                Err(e) => last = format!("{}: {e}", path.display()),
            }
        }
        Err(AudioError::Library(last))
    }

    fn proc<T: Copy>(&self, device: Device, name: &CStr) -> Option<T> {
        // SAFETY: alcGetProcAddress accepts a null or open device and a NUL-terminated name.
        let p = unsafe { (self.fns.get_proc_address)(device, name.as_ptr()) };
        if p.is_null() {
            return None;
        }
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
        // SAFETY: T is the function pointer type of the named extension function (same size as a pointer).
        Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }
}

/// Number of OpenAL buffers kept queued on a real device.
const QUEUE_BUFFERS: usize = 4;
/// Frames per queued buffer on a real device (8 mixer fragments, about 65 ms at 22,050 Hz).
const BUFFER_FRAMES: usize = 1440;

/// One OpenAL device + context + source that plays the mixer bus.
pub struct BusOutput {
    al: Arc<OpenAl>,
    device: Device,
    context: Context,
    source: ALuint,
    free: Vec<ALuint>,
    all: Vec<ALuint>,
    rate: u32,
    set_thread_context: SetThreadContext,
    render: Option<RenderSamples>,
}

// SAFETY: the device and context handles are only used through `&mut self`, and every call first makes the context
// current for the calling thread (ALC_EXT_thread_local_context).
unsafe impl Send for BusOutput {}

impl BusOutput {
    /// Open the default (or named) playback device for a bus at `rate`.
    pub fn open_device(
        al: Arc<OpenAl>,
        name: Option<&str>,
        rate: u32,
    ) -> Result<BusOutput, AudioError> {
        let cname = name.map(|n| CString::new(n).unwrap_or_default());
        // SAFETY: a null name selects the default device.
        let device =
            unsafe { (al.fns.open_device)(cname.as_ref().map_or(ptr::null(), |c| c.as_ptr())) };
        if device.is_null() {
            return Err(AudioError::Device("alcOpenDevice failed".into()));
        }
        let attrs = [ALC_HRTF_SOFT, ALC_FALSE, 0];
        Self::finish(al, device, &attrs, rate, false)
    }

    /// Open a loopback device that renders the bus offline at `rate`, stereo float.
    pub fn open_loopback(al: Arc<OpenAl>, rate: u32) -> Result<BusOutput, AudioError> {
        let open: LoopbackOpen = al
            .proc(ptr::null_mut(), c"alcLoopbackOpenDeviceSOFT")
            .ok_or_else(|| AudioError::Device("ALC_SOFT_loopback not available".into()))?;
        // SAFETY: a null name opens the loopback device.
        let device = unsafe { open(ptr::null()) };
        if device.is_null() {
            return Err(AudioError::Device(
                "alcLoopbackOpenDeviceSOFT failed".into(),
            ));
        }
        let attrs = [
            ALC_FREQUENCY,
            rate as ALint,
            ALC_FORMAT_CHANNELS_SOFT,
            ALC_STEREO_SOFT,
            ALC_FORMAT_TYPE_SOFT,
            ALC_FLOAT_SOFT,
            ALC_HRTF_SOFT,
            ALC_FALSE,
            ALC_OUTPUT_LIMITER_SOFT,
            ALC_FALSE,
            0,
        ];
        Self::finish(al, device, &attrs, rate, true)
    }

    fn finish(
        al: Arc<OpenAl>,
        device: Device,
        attrs: &[ALint],
        rate: u32,
        loopback: bool,
    ) -> Result<BusOutput, AudioError> {
        let fail = |al: &OpenAl, why: &str| {
            // SAFETY: the device was opened above and is closed once.
            unsafe { (al.fns.close_device)(device) };
            Err(AudioError::Device(why.into()))
        };
        // SAFETY: device is open; the name is NUL-terminated.
        if unsafe {
            (al.fns.is_extension_present)(device, c"ALC_EXT_thread_local_context".as_ptr())
        } == 0
        {
            return fail(&al, "ALC_EXT_thread_local_context not available");
        }
        let Some(set_thread_context) = al.proc::<SetThreadContext>(device, c"alcSetThreadContext")
        else {
            return fail(&al, "alcSetThreadContext not available");
        };
        let render = if loopback {
            al.proc::<RenderSamples>(device, c"alcRenderSamplesSOFT")
        } else {
            None
        };
        if loopback && render.is_none() {
            return fail(&al, "alcRenderSamplesSOFT not available");
        }
        // SAFETY: device is open and attrs is zero-terminated.
        let context = unsafe { (al.fns.create_context)(device, attrs.as_ptr()) };
        if context.is_null() {
            return fail(&al, "alcCreateContext failed");
        }
        let f = &al.fns;
        let mut source = 0;
        let mut all = vec![0; QUEUE_BUFFERS];
        // SAFETY: the context is made current for this thread before the AL calls; output pointers are valid.
        unsafe {
            set_thread_context(context);
            (f.distance_model)(AL_NONE);
            (f.gen_sources)(1, &mut source);
            (f.gen_buffers)(all.len() as ALsizei, all.as_mut_ptr());
            (f.sourcef)(source, AL_GAIN, 1.0);
            (f.sourcef)(source, AL_ROLLOFF_FACTOR, 0.0);
            (f.sourcei)(source, AL_SOURCE_RELATIVE, AL_TRUE);
            (f.source3f)(source, AL_POSITION, 0.0, 0.0, 0.0);
            (f.sourcei)(source, AL_DIRECT_CHANNELS_SOFT, AL_TRUE);
            let err = (f.get_error)();
            set_thread_context(ptr::null_mut());
            if err != 0 {
                (f.destroy_context)(context);
                return fail(&al, &format!("source setup failed (AL error {err:#x})"));
            }
        }
        Ok(BusOutput {
            free: all.clone(),
            all,
            al,
            device,
            context,
            source,
            rate,
            set_thread_context,
            render,
        })
    }

    fn current(&self) {
        // SAFETY: the context belongs to this output and is alive.
        unsafe { (self.set_thread_context)(self.context) };
    }

    /// Reclaim the buffers the source has finished playing.
    fn reclaim(&mut self) {
        let f = &self.al.fns;
        let mut processed = 0;
        // SAFETY: the context is current; the output pointers are valid.
        unsafe {
            (f.get_sourcei)(self.source, AL_BUFFERS_PROCESSED, &mut processed);
            for _ in 0..processed {
                let mut b = 0;
                (f.source_unqueue_buffers)(self.source, 1, &mut b);
                self.free.push(b);
            }
        }
    }

    /// Queue interleaved stereo frames; allocates more OpenAL buffers when none is free.
    fn queue(&mut self, frames: &[i16]) {
        let f = &self.al.fns;
        let b = match self.free.pop() {
            Some(b) => b,
            None => {
                let mut b = 0;
                // SAFETY: the context is current; the output pointer is valid.
                unsafe { (f.gen_buffers)(1, &mut b) };
                self.all.push(b);
                b
            }
        };
        // SAFETY: the context is current; `frames` is valid for its byte length.
        unsafe {
            (f.buffer_data)(
                b,
                AL_FORMAT_STEREO16,
                frames.as_ptr().cast(),
                std::mem::size_of_val(frames) as ALsizei,
                self.rate as ALsizei,
            );
            (f.source_queue_buffers)(self.source, 1, &b);
        }
    }

    fn ensure_playing(&self) {
        let f = &self.al.fns;
        let mut state = 0;
        let mut queued = 0;
        // SAFETY: the context is current; the output pointers are valid.
        unsafe {
            (f.get_sourcei)(self.source, AL_SOURCE_STATE, &mut state);
            (f.get_sourcei)(self.source, AL_BUFFERS_QUEUED, &mut queued);
            if state != AL_PLAYING && queued > 0 {
                (f.source_play)(self.source);
            }
        }
    }

    /// Discard audio queued before a location change or a save reload.
    pub fn discard_queued(&mut self) {
        self.current();
        // SAFETY: the source belongs to the current context. Stopping marks
        // all queued buffers processed, so reclaim can take them back.
        unsafe {
            (self.al.fns.source_stop)(self.source);
        }
        self.reclaim();
    }

    /// Real-time output: keep the source's queue filled from the mixer. Call it regularly (every game frame).
    pub fn pump(&mut self, mixer: &mut Mixer) {
        self.current();
        self.reclaim();
        // Keep enough audio for a slow game frame. Reduce the response time
        // of the positional mix from 261 ms to 98 ms of queued sound at most.
        let frames = if mixer.cave_active() {
            3 * crate::mixer::FRAGMENT as usize
        } else {
            BUFFER_FRAMES
        };
        let mut buf = vec![0i16; frames * 2];
        while !self.free.is_empty() {
            let n = mixer.read(&mut buf);
            if n == 0 {
                break;
            }
            self.queue(&buf[..n * 2]);
            if n < frames {
                break;
            }
        }
        self.ensure_playing();
    }

    /// Loopback only: queue `bus` (interleaved stereo frames) and render exactly that many frames of output.
    pub fn render_bus(&mut self, bus: &[i16]) -> Result<Vec<i16>, AudioError> {
        let render = self
            .render
            .ok_or_else(|| AudioError::Device("not a loopback device".into()))?;
        self.current();
        self.reclaim();
        let frames = bus.len() / 2;
        if frames == 0 {
            return Ok(Vec::new());
        }
        self.queue(bus);
        self.ensure_playing();
        let mut out = vec![0f32; frames * 2];
        // SAFETY: the device is a loopback device; `out` holds `frames` stereo float frames.
        unsafe { render(self.device, out.as_mut_ptr().cast(), frames as ALsizei) };
        self.reclaim();
        Ok(out
            .iter()
            .map(|&x| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
            .collect())
    }
}

impl Drop for BusOutput {
    fn drop(&mut self) {
        let f = &self.al.fns;
        // SAFETY: all handles were created by this output and are released once, with its context current.
        unsafe {
            (self.set_thread_context)(self.context);
            (f.source_stop)(self.source);
            (f.delete_sources)(1, &self.source);
            (f.delete_buffers)(self.all.len() as ALsizei, self.all.as_ptr());
            (self.set_thread_context)(ptr::null_mut());
            (f.destroy_context)(self.context);
            (f.close_device)(self.device);
        }
    }
}
