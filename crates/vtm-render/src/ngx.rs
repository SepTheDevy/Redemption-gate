//! NVIDIA NGX on Vulkan for DLSS super resolution and DLAA (engine extension, `dlss` §2, §5, §6). Built
//! only with the DLSS SDK (`build.rs`, cfg `vtm_dlss`); this is the one module of DLSS with `unsafe` code.
//!
//! The declarations below are written for the calls the engine makes of NGX's public C interface (DLSS SDK v310.9.16,
//! `DLSS_Programming_Guide_Release.pdf`): the Vulkan instance and device extensions NGX asks for (guide §2.3.1), its
//! initialisation with a project identifier for a custom engine, the capability query of DLSS, the
//! optimal render size of a mode, and the creation, evaluation and release of the DLSS feature.
//! Parameters are passed by NGX's parameter names. The Vulkan handles come from wgpu-hal.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use ash::vk;
use wgpu::hal::api::Vulkan;

use crate::device::Dlss;
use crate::wgpu_device::DlssTargets;

/// A C `wchar_t`: 16 bits on Windows, 32 bits elsewhere.
#[cfg(windows)]
type WChar = u16;
#[cfg(not(windows))]
type WChar = u32;

/// NGX's API version of the SDK (`NVSDK_NGX_Version_API`, 1.5.0).
const SDK_API_VERSION: i32 = 0x15;
/// The DLSS SDK the engine is built for.
pub const SDK_VERSION: &str = "310.9.16";
/// The DLSS feature library next to the executable.
#[cfg(windows)]
pub const FEATURE_LIBRARY: &str = "nvngx_dlss.dll";
#[cfg(not(windows))]
pub const FEATURE_LIBRARY: &str = "libnvidia-ngx-dlss.so.310.9.16";

const RESULT_SUCCESS: u32 = 1;
const FEATURE_SUPER_SAMPLING: i32 = 1;
const ENGINE_TYPE_CUSTOM: i32 = 0;
const IDENTIFIER_PROJECT_ID: i32 = 1;
const RESOURCE_IMAGE_VIEW: i32 = 0;
/// The DLSS creation flag of motion vectors at the render size (guide §3.6.2); no other flag is set: low dynamic range
/// colour, motion vectors without the jitter, depth 0 near and 1 far.
const DLSS_FLAG_MV_LOW_RES: i32 = 1 << 1;
/// NGX's render preset M (`NVSDK_NGX_DLSS_Hint_Render_Preset`): the DLSS 4.5 model the guide makes the
/// default of Performance and describes as sharper and more stable than presets J and K (the default of DLAA, Quality
/// and Balanced), at a cost closer to theirs on RTX 40 series and later adapters.
const DLSS_PRESET_M: u32 = 13;
/// The engine's project identifier (a custom engine without an NVIDIA application id, guide §5.2.1: GUID-like).
const PROJECT_ID: &CStr = c"0c6f9a4e-5d1b-4b7e-9f3a-7e2d8c41b6a5";
/// The engine version NGX is given: the release version.
const ENGINE_VERSION: &CStr = vtm_platform::release::VERSION_C;

/// Whether an NGX result is a failure (its top 12 bits are the failure code).
fn failed(r: u32) -> bool {
    r & 0xFFF0_0000 == 0xBAD0_0000
}

fn check(what: &str, r: u32) -> Result<(), String> {
    if failed(r) {
        Err(format!("{what} failed (NGX result {r:#010x})"))
    } else {
        Ok(())
    }
}

#[repr(C)]
struct PathListInfo {
    path: *const *const WChar,
    length: u32,
}

#[repr(C)]
struct LoggingInfo {
    callback: Option<unsafe extern "C" fn(*const c_char, i32, i32)>,
    minimum_level: i32,
    disable_other_sinks: bool,
}

#[repr(C)]
struct FeatureCommonInfo {
    path_list: PathListInfo,
    internal: *mut c_void,
    logging: LoggingInfo,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ProjectIdDescription {
    project_id: *const c_char,
    engine_type: i32,
    engine_version: *const c_char,
}

#[repr(C)]
union IdentifierValue {
    project: ProjectIdDescription,
    application_id: u64,
}

#[repr(C)]
struct ApplicationIdentifier {
    kind: i32,
    value: IdentifierValue,
}

#[repr(C)]
struct FeatureDiscoveryInfo {
    sdk_version: i32,
    feature: i32,
    identifier: ApplicationIdentifier,
    data_path: *const WChar,
    info: *const FeatureCommonInfo,
}

#[repr(C)]
struct FeatureRequirement {
    supported: i32,
    min_hw_architecture: u32,
    min_os_version: [c_char; 255],
}

/// The image-view member of NGX's Vulkan resource; it is the larger member of the resource's union (the other is a
/// buffer handle and a size), so it stands for the whole union.
#[repr(C)]
struct ImageViewInfo {
    view: vk::ImageView,
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    format: vk::Format,
    width: u32,
    height: u32,
}

#[repr(C)]
struct ResourceVk {
    image: ImageViewInfo,
    kind: i32,
    read_write: bool,
}

/// NGX's opaque parameter map and feature handle.
#[repr(C)]
struct Param {
    _opaque: [u8; 0],
}
#[repr(C)]
struct Handle {
    _opaque: [u8; 0],
}

type OptimalSettingsFn = unsafe extern "C" fn(*mut Param) -> u32;

unsafe extern "C" {
    fn NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements(
        info: *const FeatureDiscoveryInfo,
        count: *mut u32,
        props: *mut *mut vk::ExtensionProperties,
    ) -> u32;
    fn NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(
        instance: vk::Instance,
        physical: vk::PhysicalDevice,
        info: *const FeatureDiscoveryInfo,
        count: *mut u32,
        props: *mut *mut vk::ExtensionProperties,
    ) -> u32;
    fn NVSDK_NGX_VULKAN_GetFeatureRequirements(
        instance: vk::Instance,
        physical: vk::PhysicalDevice,
        info: *const FeatureDiscoveryInfo,
        out: *mut FeatureRequirement,
    ) -> u32;
    #[allow(clippy::too_many_arguments)]
    fn NVSDK_NGX_VULKAN_Init_with_ProjectID(
        project_id: *const c_char,
        engine_type: i32,
        engine_version: *const c_char,
        data_path: *const WChar,
        instance: vk::Instance,
        physical: vk::PhysicalDevice,
        device: vk::Device,
        gipa: vk::PFN_vkGetInstanceProcAddr,
        gdpa: vk::PFN_vkGetDeviceProcAddr,
        info: *const FeatureCommonInfo,
        sdk_version: i32,
    ) -> u32;
    fn NVSDK_NGX_VULKAN_Shutdown1(device: vk::Device) -> u32;
    fn NVSDK_NGX_VULKAN_GetCapabilityParameters(out: *mut *mut Param) -> u32;
    fn NVSDK_NGX_VULKAN_AllocateParameters(out: *mut *mut Param) -> u32;
    fn NVSDK_NGX_VULKAN_DestroyParameters(params: *mut Param) -> u32;
    fn NVSDK_NGX_VULKAN_CreateFeature1(
        device: vk::Device,
        cmd: vk::CommandBuffer,
        feature: i32,
        params: *mut Param,
        out: *mut *mut Handle,
    ) -> u32;
    fn NVSDK_NGX_VULKAN_EvaluateFeature_C(
        cmd: vk::CommandBuffer,
        handle: *const Handle,
        params: *const Param,
        progress: *const c_void,
    ) -> u32;
    fn NVSDK_NGX_VULKAN_ReleaseFeature(handle: *mut Handle) -> u32;
    fn NVSDK_NGX_Parameter_SetI(params: *mut Param, name: *const c_char, value: i32);
    fn NVSDK_NGX_Parameter_SetUI(params: *mut Param, name: *const c_char, value: u32);
    fn NVSDK_NGX_Parameter_SetF(params: *mut Param, name: *const c_char, value: f32);
    fn NVSDK_NGX_Parameter_SetVoidPointer(
        params: *mut Param,
        name: *const c_char,
        value: *mut c_void,
    );
    fn NVSDK_NGX_Parameter_GetI(params: *mut Param, name: *const c_char, out: *mut i32) -> u32;
    fn NVSDK_NGX_Parameter_GetUI(params: *mut Param, name: *const c_char, out: *mut u32) -> u32;
    fn NVSDK_NGX_Parameter_GetVoidPointer(
        params: *mut Param,
        name: *const c_char,
        out: *mut *mut c_void,
    ) -> u32;
}

/// A path as a NUL-terminated C wide string.
fn wide(p: &Path) -> Vec<WChar> {
    let s = p.to_string_lossy();
    #[cfg(windows)]
    let mut v: Vec<WChar> = s.encode_utf16().collect();
    #[cfg(not(windows))]
    let mut v: Vec<WChar> = s.chars().map(|c| c as u32).collect();
    v.push(0);
    v
}

/// NGX's log lines (debug level; `VTM_NGX_LOG` set: NGX's verbose lines, also on the standard error).
unsafe extern "C" fn ngx_log(message: *const c_char, _level: i32, _feature: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: NGX passes a NUL-terminated string valid for the call.
    let m = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let m = m.trim_end();
    if std::env::var_os("VTM_NGX_LOG").is_some() {
        eprintln!("ngx: {m}");
    }
    log::debug!("ngx: {m}");
}

/// The executable's directory (where the feature library is looked up, `dlss` §6); on Windows as the system reports
/// it, without the `\\?\` prefix `canonicalize` would add, since the path is handed to NGX.
fn exe_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("executable path: {e}"))?;
    let exe = if cfg!(windows) {
        exe
    } else {
        exe.canonicalize().unwrap_or(exe)
    };
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "executable without a directory".to_string())
}

/// What NGX's discovery and initialisation read: the application data path, the one feature-library directory (the
/// executable's) and the common feature information pointing at it. Boxed so that the pointers stay put.
struct Discovery {
    data_path: Vec<WChar>,
    dir: Vec<WChar>,
    paths: [*const WChar; 1],
    common: FeatureCommonInfo,
}

impl Discovery {
    /// The discovery of this process; fails when the feature library is not next to the executable.
    fn new() -> Result<Box<Discovery>, String> {
        let dir = exe_dir()?;
        let lib = dir.join(FEATURE_LIBRARY);
        if !lib.is_file() {
            return Err(format!(
                "the DLSS feature library {FEATURE_LIBRARY} is not in the executable's directory {}",
                dir.display()
            ));
        }
        // Q904 (m8-dlss): NGX's application data path (logs and temporary files) is a directory of the system's
        // temporary directory, never the game folder.
        let data = std::env::temp_dir().join("vtm-ngx");
        let _ = std::fs::create_dir_all(&data);
        let mut d = Box::new(Discovery {
            data_path: wide(&data),
            dir: wide(&dir),
            paths: [null()],
            common: FeatureCommonInfo {
                path_list: PathListInfo {
                    path: null(),
                    length: 1,
                },
                internal: null_mut(),
                logging: LoggingInfo {
                    callback: Some(ngx_log),
                    minimum_level: if std::env::var_os("VTM_NGX_LOG").is_some() {
                        2
                    } else {
                        0
                    },
                    disable_other_sinks: false,
                },
            },
        });
        d.paths[0] = d.dir.as_ptr();
        d.common.path_list.path = d.paths.as_ptr();
        Ok(d)
    }

    fn info(&self) -> FeatureDiscoveryInfo {
        FeatureDiscoveryInfo {
            sdk_version: SDK_API_VERSION,
            feature: FEATURE_SUPER_SAMPLING,
            identifier: ApplicationIdentifier {
                kind: IDENTIFIER_PROJECT_ID,
                value: IdentifierValue {
                    project: ProjectIdDescription {
                        project_id: PROJECT_ID.as_ptr(),
                        engine_type: ENGINE_TYPE_CUSTOM,
                        engine_version: ENGINE_VERSION.as_ptr(),
                    },
                },
            },
            data_path: self.data_path.as_ptr(),
            info: &self.common,
        }
    }
}

/// The names of an NGX extension list, kept for the life of the process (wgpu-hal takes `'static` names; the lists are
/// short and asked for once per device).
fn extension_names(count: u32, props: *mut vk::ExtensionProperties) -> Vec<&'static CStr> {
    if props.is_null() {
        return Vec::new();
    }
    (0..count as usize)
        .filter_map(|i| {
            // SAFETY: NGX returned `count` initialised entries at `props`, which stay valid until NGX is asked again.
            let p = unsafe { &*props.add(i) };
            let name = p.extension_name_as_c_str().ok()?;
            let owned: &'static CStr = Box::leak(CString::from(name).into_boxed_c_str());
            Some(owned)
        })
        .collect()
}

/// A Vulkan-only wgpu instance with the instance extensions NGX asks for (those the loader offers).
pub fn vulkan_instance() -> Result<wgpu::Instance, String> {
    let disc = Discovery::new()?;
    let info = disc.info();
    let mut count = 0u32;
    let mut props: *mut vk::ExtensionProperties = null_mut();
    // SAFETY: `info` and what it points at (`disc`) are valid for the call; the out pointers are valid.
    let r = unsafe {
        NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements(&info, &mut count, &mut props)
    };
    check("the instance extension query", r)?;
    let names = extension_names(count, props);
    let desc = wgpu::hal::InstanceDescriptor {
        name: "vtm",
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: Default::default(),
        backend_options: Default::default(),
        telemetry: None,
        display: None,
    };
    let add = Box::new(
        move |args: wgpu::hal::vulkan::CreateInstanceCallbackArgs<'_, '_, '_>| {
            // SAFETY: enumerating the loader's instance extensions has no precondition.
            let offered = unsafe { args.entry.enumerate_instance_extension_properties(None) }
                .unwrap_or_default();
            for n in &names {
                let ok = offered
                    .iter()
                    .any(|p| p.extension_name_as_c_str() == Ok(*n));
                if ok && !args.extensions.contains(n) {
                    args.extensions.push(n);
                }
            }
        },
    );
    // SAFETY: the callback only adds extensions the loader offers and removes nothing.
    let hal = unsafe { wgpu::hal::vulkan::Instance::init_with_callback(&desc, Some(add)) }
        .map_err(|e| format!("Vulkan instance with NGX's extensions: {e}"))?;
    // SAFETY: `hal` is a valid Vulkan instance just made; wgpu takes it over.
    Ok(unsafe { wgpu::Instance::from_hal::<Vulkan>(hal) })
}

/// Opens the wgpu device of a Vulkan adapter with the device extensions NGX asks for as well.
pub fn open_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let open = {
        // SAFETY: the guard is used only within this block, while the adapter lives.
        let Some(hal) = (unsafe { adapter.as_hal::<Vulkan>() }) else {
            return Err("the adapter is not a Vulkan adapter".into());
        };
        let instance = hal.shared_instance().raw_instance().handle();
        let physical = hal.raw_physical_device();
        let disc = Discovery::new()?;
        let info = disc.info();
        let mut count = 0u32;
        let mut props: *mut vk::ExtensionProperties = null_mut();
        // SAFETY: live instance and physical device handles; `info` and the out pointers are valid for the call.
        let r = unsafe {
            NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(
                instance, physical, &info, &mut count, &mut props,
            )
        };
        check("the device extension query", r)?;
        let names = extension_names(count, props);
        let caps = hal.physical_device_capabilities();
        if let Some(missing) = names.iter().find(|n| !caps.supports_extension(n)) {
            return Err(format!(
                "the adapter lacks the device extension {} NGX needs",
                missing.to_string_lossy()
            ));
        }
        let add = Box::new(
            move |args: wgpu::hal::vulkan::CreateDeviceCallbackArgs<'_, '_, '_>| {
                for n in &names {
                    if !args.extensions.contains(n) {
                        args.extensions.push(n);
                    }
                }
            },
        );
        // SAFETY: the callback adds only extensions the physical device supports and removes nothing.
        unsafe {
            hal.open_with_callback(
                desc.required_features,
                &desc.required_limits,
                &desc.memory_hints,
                Some(add),
            )
        }
        .map_err(|e| format!("Vulkan device with NGX's extensions: {e}"))?
    };
    // SAFETY: `open` was made from this adapter's hal adapter with the descriptor's features.
    unsafe { adapter.create_device_from_hal(open, desc) }
        .map_err(|e| format!("wgpu device with NGX's extensions: {e}"))
}

/// A parameter name as a C string.
fn name(n: &CStr) -> *const c_char {
    n.as_ptr()
}

/// NGX initialised on a device with DLSS supported.
pub struct Ngx {
    device: vk::Device,
    caps: *mut Param,
    _disc: Box<Discovery>,
}

/// A created DLSS feature and the parameter map its evaluations use.
pub struct Feature {
    handle: *mut Handle,
    params: *mut Param,
}

impl Ngx {
    /// Initialises NGX on `device` and checks that DLSS super resolution runs on it: the static requirements (adapter,
    /// driver, OS), the initialisation and the capability parameters. The error is the reason DLSS is unavailable.
    pub fn init(
        _instance: &wgpu::Instance,
        _adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        log_details: bool,
    ) -> Result<Ngx, String> {
        let disc = Discovery::new()?;
        let info = disc.info();
        // SAFETY: the guard is used only within this function, while the device lives.
        let Some(hal) = (unsafe { device.as_hal::<Vulkan>() }) else {
            return Err("the device is not a Vulkan device".into());
        };
        let raw = hal.raw_device().handle();
        let physical = hal.raw_physical_device();
        let shared = hal.shared_instance();
        let instance = shared.raw_instance().handle();
        let gipa = shared.entry().static_fn().get_instance_proc_addr;
        let gdpa = shared.raw_instance().fp_v1_0().get_device_proc_addr;
        // SAFETY: an all-zero requirement record is a valid out value.
        let mut req: FeatureRequirement = unsafe { std::mem::zeroed() };
        // SAFETY: live handles; `info` and `req` are valid for the call.
        let r =
            unsafe { NVSDK_NGX_VULKAN_GetFeatureRequirements(instance, physical, &info, &mut req) };
        // The query is an early answer only (the guide §2.3: static conditions); when it cannot answer (NGX gives
        // "not implemented" after an earlier shutdown in the same process), the capability parameters below decide.
        if failed(r) {
            log::debug!("vtm-render: NGX feature requirement query: result {r:#010x}");
        } else if req.supported != 0 {
            let why = match req.supported {
                2 => "the driver is too old",
                4 => "the adapter does not support it",
                8 => "the operating system is too old",
                _ => "it is not supported on this system",
            };
            return Err(format!("DLSS {why} (NGX requirement {:#x})", req.supported));
        }
        // SAFETY: live instance, physical device and device of the same chain with their loader functions; the
        // strings and `disc` stay valid for the call.
        let r = unsafe {
            NVSDK_NGX_VULKAN_Init_with_ProjectID(
                PROJECT_ID.as_ptr(),
                ENGINE_TYPE_CUSTOM,
                ENGINE_VERSION.as_ptr(),
                disc.data_path.as_ptr(),
                instance,
                physical,
                raw,
                gipa,
                gdpa,
                &disc.common,
                SDK_API_VERSION,
            )
        };
        check("NGX initialisation", r)?;
        let mut caps: *mut Param = null_mut();
        // SAFETY: NGX is initialised; the out pointer is valid.
        let r = unsafe { NVSDK_NGX_VULKAN_GetCapabilityParameters(&mut caps) };
        if failed(r) || caps.is_null() {
            // SAFETY: NGX was initialised on this device.
            unsafe { NVSDK_NGX_VULKAN_Shutdown1(raw) };
            return Err(format!(
                "NGX capability parameters failed (NGX result {r:#010x})"
            ));
        }
        let ngx = Ngx {
            device: raw,
            caps,
            _disc: disc,
        };
        let available = ngx.get_i(c"SuperSampling.Available").unwrap_or(0);
        if available == 0 {
            let update = ngx.get_i(c"SuperSampling.NeedsUpdatedDriver").unwrap_or(0) != 0;
            let init = ngx.get_i(c"SuperSampling.FeatureInitResult").unwrap_or(0);
            return Err(if update {
                let major = ngx
                    .get_ui(c"SuperSampling.MinDriverVersionMajor")
                    .unwrap_or(0);
                let minor = ngx
                    .get_ui(c"SuperSampling.MinDriverVersionMinor")
                    .unwrap_or(0);
                format!("DLSS needs a newer driver ({major}.{minor} or later)")
            } else {
                format!(
                    "DLSS is not available on this adapter (NGX result {:#010x})",
                    init as u32
                )
            });
        }
        let msg = format!(
            "NVIDIA DLSS available: NGX API {SDK_API_VERSION:#x} (DLSS SDK {SDK_VERSION}), feature library {FEATURE_LIBRARY}"
        );
        if log_details {
            log::info!("vtm-render: {msg}");
        } else {
            log::debug!("vtm-render: {msg}");
        }
        Ok(ngx)
    }

    fn get_i(&self, n: &CStr) -> Option<i32> {
        let mut v = 0i32;
        // SAFETY: `caps` is NGX's live capability map; the out pointer is valid.
        let r = unsafe { NVSDK_NGX_Parameter_GetI(self.caps, name(n), &mut v) };
        (r == RESULT_SUCCESS || !failed(r)).then_some(v)
    }

    fn get_ui(&self, n: &CStr) -> Option<u32> {
        let mut v = 0u32;
        // SAFETY: as in `get_i`.
        let r = unsafe { NVSDK_NGX_Parameter_GetUI(self.caps, name(n), &mut v) };
        (!failed(r)).then_some(v)
    }

    /// The render size NGX recommends for mode `d` at output size `out` (the DLSS guide §3.2.1); `None` for Off or when
    /// NGX gives none.
    pub fn optimal_render_size(&self, d: Dlss, out: (u32, u32)) -> Option<(u32, u32)> {
        let pq = d.perf_quality()?;
        let mut cb: *mut c_void = null_mut();
        // SAFETY: `caps` is live; the out pointer is valid.
        unsafe {
            NVSDK_NGX_Parameter_GetVoidPointer(
                self.caps,
                name(c"DLSSOptimalSettingsCallback"),
                &mut cb,
            )
        };
        if cb.is_null() {
            return None;
        }
        // SAFETY: NGX stores this function under that name in the capability map (its optimal settings callback).
        let f: OptimalSettingsFn =
            unsafe { std::mem::transmute::<*mut c_void, OptimalSettingsFn>(cb) };
        // SAFETY: `caps` is live; the names are valid C strings.
        let r = unsafe {
            NVSDK_NGX_Parameter_SetUI(self.caps, name(c"Width"), out.0);
            NVSDK_NGX_Parameter_SetUI(self.caps, name(c"Height"), out.1);
            NVSDK_NGX_Parameter_SetI(self.caps, name(c"PerfQualityValue"), pq);
            NVSDK_NGX_Parameter_SetI(self.caps, name(c"RTXValue"), 0);
            f(self.caps)
        };
        if failed(r) {
            return None;
        }
        let w = self.get_ui(c"OutWidth")?;
        let h = self.get_ui(c"OutHeight")?;
        (w > 0 && h > 0).then_some((w, h))
    }

    /// Creates the DLSS feature for mode `d` from `render` to `output` (one command buffer, waited for).
    pub fn create_feature(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        d: Dlss,
        render: (u32, u32),
        output: (u32, u32),
    ) -> Result<Feature, String> {
        let pq = d.perf_quality().ok_or("DLSS is off")?;
        let mut params: *mut Param = null_mut();
        // SAFETY: NGX is initialised; the out pointer is valid.
        check("parameter allocation", unsafe {
            NVSDK_NGX_VULKAN_AllocateParameters(&mut params)
        })?;
        // SAFETY: `params` was just allocated by NGX; the names are valid C strings.
        unsafe {
            NVSDK_NGX_Parameter_SetUI(params, name(c"CreationNodeMask"), 1);
            NVSDK_NGX_Parameter_SetUI(params, name(c"VisibilityNodeMask"), 1);
            NVSDK_NGX_Parameter_SetUI(params, name(c"Width"), render.0);
            NVSDK_NGX_Parameter_SetUI(params, name(c"Height"), render.1);
            NVSDK_NGX_Parameter_SetUI(params, name(c"OutWidth"), output.0);
            NVSDK_NGX_Parameter_SetUI(params, name(c"OutHeight"), output.1);
            NVSDK_NGX_Parameter_SetI(params, name(c"PerfQualityValue"), pq);
            NVSDK_NGX_Parameter_SetI(
                params,
                name(c"DLSS.Feature.Create.Flags"),
                DLSS_FLAG_MV_LOW_RES,
            );
            NVSDK_NGX_Parameter_SetI(params, name(c"DLSS.Enable.Output.Subrects"), 0);
            // The DLSS 4.5 model for every mode offered (Q914 (m8-dlss2)).
            for n in [
                c"DLSS.Hint.Render.Preset.DLAA",
                c"DLSS.Hint.Render.Preset.Quality",
                c"DLSS.Hint.Render.Preset.Balanced",
                c"DLSS.Hint.Render.Preset.Performance",
            ] {
                NVSDK_NGX_Parameter_SetUI(params, name(n), DLSS_PRESET_M);
            }
        }
        let mut handle: *mut Handle = null_mut();
        let raw_device = self.device;
        let mut enc = device.create_command_encoder(&Default::default());
        // SAFETY: the raw command buffer is only recorded into by NGX during the callback; wgpu ends and submits it.
        let r = unsafe {
            enc.as_hal_mut::<Vulkan, _, _>(|e| {
                let e = e?;
                Some(NVSDK_NGX_VULKAN_CreateFeature1(
                    raw_device,
                    e.raw_handle(),
                    FEATURE_SUPER_SAMPLING,
                    params,
                    &mut handle,
                ))
            })
        };
        queue.submit([enc.finish()]);
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let r = r.ok_or("no Vulkan command encoder")?;
        if failed(r) || handle.is_null() {
            // SAFETY: `params` is NGX's and no longer used.
            unsafe { NVSDK_NGX_VULKAN_DestroyParameters(params) };
            return Err(format!(
                "DLSS feature creation failed (NGX result {r:#010x})"
            ));
        }
        Ok(Feature { handle, params })
    }

    /// Releases a feature (the GPU is done with it: the caller waited).
    pub fn release_feature(&self, f: Feature) {
        // SAFETY: the handle and map were made by NGX and are not used again.
        unsafe {
            NVSDK_NGX_VULKAN_ReleaseFeature(f.handle);
            NVSDK_NGX_VULKAN_DestroyParameters(f.params);
        }
    }

    /// Records and submits one evaluation of `f`: the scene colour, depth copy and motion vectors of `t` (in the
    /// sampled-image state) into its output image (in the storage state), with the frame's jitter (render pixels, the
    /// motion vectors' direction system) and the reset flag.
    pub fn evaluate(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        f: &Feature,
        t: &DlssTargets,
        jitter: [f32; 2],
        reset: bool,
    ) -> Result<(), String> {
        let image = |tex: &wgpu::Texture,
                     view: &wgpu::TextureView,
                     format: vk::Format,
                     (w, h): (u32, u32),
                     rw: bool|
         -> Option<ResourceVk> {
            // SAFETY: the guards are read for their handles only, while the textures live.
            let img = unsafe { tex.as_hal::<Vulkan>() }.map(|h| unsafe { h.raw_handle() })?;
            // SAFETY: as above.
            let v = unsafe { view.as_hal::<Vulkan>() }.map(|h| unsafe { h.raw_handle() })?;
            Some(ResourceVk {
                image: ImageViewInfo {
                    view: v,
                    image: img,
                    range: vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    },
                    format,
                    width: w,
                    height: h,
                },
                kind: RESOURCE_IMAGE_VIEW,
                read_write: rw,
            })
        };
        let missing = || "a DLSS target is not a Vulkan image".to_string();
        let mut color = image(
            &t.color,
            &t.color_view,
            vk::Format::R8G8B8A8_UNORM,
            t.render,
            false,
        )
        .ok_or_else(missing)?;
        let mut depth = image(
            &t.zcopy,
            &t.zcopy_view,
            vk::Format::R32_SFLOAT,
            t.render,
            false,
        )
        .ok_or_else(missing)?;
        let mut motion = image(
            &t.motion,
            &t.motion_view,
            vk::Format::R16G16_SFLOAT,
            t.render,
            false,
        )
        .ok_or_else(missing)?;
        let mut out = image(
            &t.out,
            &t.out_view,
            vk::Format::R8G8B8A8_UNORM,
            t.output,
            true,
        )
        .ok_or_else(missing)?;
        let p = f.params;
        let ptr = |r: &mut ResourceVk| r as *mut ResourceVk as *mut c_void;
        // SAFETY: `p` is the feature's live map; the resources live until the evaluation below is recorded.
        unsafe {
            NVSDK_NGX_Parameter_SetVoidPointer(p, name(c"Color"), ptr(&mut color));
            NVSDK_NGX_Parameter_SetVoidPointer(p, name(c"Output"), ptr(&mut out));
            NVSDK_NGX_Parameter_SetVoidPointer(p, name(c"Depth"), ptr(&mut depth));
            NVSDK_NGX_Parameter_SetVoidPointer(p, name(c"MotionVectors"), ptr(&mut motion));
            for n in [
                c"TransparencyMask",
                c"ExposureTexture",
                c"DLSS.Input.Bias.Current.Color.Mask",
            ] {
                NVSDK_NGX_Parameter_SetVoidPointer(p, name(n), null_mut());
            }
            NVSDK_NGX_Parameter_SetF(p, name(c"Jitter.Offset.X"), jitter[0]);
            NVSDK_NGX_Parameter_SetF(p, name(c"Jitter.Offset.Y"), jitter[1]);
            NVSDK_NGX_Parameter_SetF(p, name(c"Sharpness"), 0.0);
            NVSDK_NGX_Parameter_SetI(p, name(c"Reset"), i32::from(reset));
            NVSDK_NGX_Parameter_SetF(p, name(c"MV.Scale.X"), 1.0);
            NVSDK_NGX_Parameter_SetF(p, name(c"MV.Scale.Y"), 1.0);
            NVSDK_NGX_Parameter_SetUI(p, name(c"DLSS.Render.Subrect.Dimensions.Width"), t.render.0);
            NVSDK_NGX_Parameter_SetUI(
                p,
                name(c"DLSS.Render.Subrect.Dimensions.Height"),
                t.render.1,
            );
            for n in [
                c"DLSS.Input.Color.Subrect.Base.X",
                c"DLSS.Input.Color.Subrect.Base.Y",
                c"DLSS.Input.Depth.Subrect.Base.X",
                c"DLSS.Input.Depth.Subrect.Base.Y",
                c"DLSS.Input.MV.Subrect.Base.X",
                c"DLSS.Input.MV.Subrect.Base.Y",
                c"DLSS.Output.Subrect.Base.X",
                c"DLSS.Output.Subrect.Base.Y",
            ] {
                NVSDK_NGX_Parameter_SetUI(p, name(n), 0);
            }
            NVSDK_NGX_Parameter_SetF(p, name(c"DLSS.Pre.Exposure"), 1.0);
            NVSDK_NGX_Parameter_SetF(p, name(c"DLSS.Exposure.Scale"), 1.0);
        }
        let mut enc = device.create_command_encoder(&Default::default());
        let handle = f.handle;
        // SAFETY: NGX records into the raw command buffer during the callback only; wgpu ends and submits it. The
        // inputs are in the sampled-image state and the output in the storage state (the caller's transitions), and
        // NGX leaves them so (the DLSS guide §3.4).
        let r = unsafe {
            enc.as_hal_mut::<Vulkan, _, _>(|e| {
                let e = e?;
                Some(NVSDK_NGX_VULKAN_EvaluateFeature_C(
                    e.raw_handle(),
                    handle,
                    p,
                    null(),
                ))
            })
        };
        queue.submit([enc.finish()]);
        let r = r.ok_or("no Vulkan command encoder")?;
        check("DLSS evaluation", r)
    }
}

impl Drop for Ngx {
    fn drop(&mut self) {
        // SAFETY: the capability map is NGX's; NGX was initialised on `device`, which is still alive (the render device
        // drops its NGX before its wgpu device, after waiting for the GPU).
        unsafe {
            NVSDK_NGX_VULKAN_DestroyParameters(self.caps);
            NVSDK_NGX_VULKAN_Shutdown1(self.device);
        }
    }
}
