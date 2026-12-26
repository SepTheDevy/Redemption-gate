//! Rendering: the `RenderDevice` abstraction, its wgpu implementation, and WGSL shaders that emulate the
//! Direct3D 7 fixed-function subset of `ffp`; plus a reader and replayer of the neutral device
//! command stream.

pub mod air;
pub mod atmosphere;
pub mod bounce;
pub mod cast;
pub mod device;
pub mod devstream;
pub mod fast;
pub mod fixed_function;
pub mod gputime;
pub mod lights;
pub mod magic;
pub mod marks;
pub mod movers;
pub mod outline;
/// True for builds linked with the NVIDIA DLSS SDK, even on a non-RTX computer.
pub const DLSS_SDK: bool = cfg!(vtm_dlss);
#[cfg(vtm_dlss)]
mod ngx;
pub mod perf;
pub mod r2d;
pub mod raster;
/// Hardware ray tracing (engine extension, `raytracing`); only with the cargo feature `raytracing`.
#[cfg(feature = "raytracing")]
pub mod rt;
pub mod shaders;
pub mod sight;
pub mod style;
pub mod surface;
pub mod ui2d;
pub mod weather;
pub mod wgpu_device;
pub mod windows;
pub mod world3d;

pub use device::RenderDevice;
/// The wgpu the device is made with (its present modes are named by [`wgpu_device::present_mode`]).
pub use wgpu;
pub use wgpu_device::WgpuDevice;
