//! NVIDIA DLSS (engine extension, `dlss` §6): the build links NGX only when the DLSS SDK path is given at
//! build time in `VTM_DLSS_SDK` and the target is Windows or Linux on x86-64; it then sets the `vtm_dlss` cfg that
//! compiles the NGX code in. Without it (the merge gate, macOS, every other target) nothing of NGX is built and DLSS is
//! never available.

use std::path::PathBuf;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(vtm_dlss)");
    println!("cargo::rerun-if-env-changed=VTM_DLSS_SDK");
    let Some(sdk) = std::env::var_os("VTM_DLSS_SDK").filter(|v| !v.is_empty()) else {
        return;
    };
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if arch != "x86_64" {
        println!(
            "cargo::warning=VTM_DLSS_SDK ignored: DLSS is built for x86-64 Windows and Linux only"
        );
        return;
    }
    let sdk = PathBuf::from(sdk);
    let lib = match os.as_str() {
        "linux" => sdk.join("lib/Linux_x86_64"),
        "windows" => sdk.join("lib/Windows_x86_64/x64"),
        _ => {
            println!(
                "cargo::warning=VTM_DLSS_SDK ignored: DLSS is built for Windows and Linux only"
            );
            return;
        }
    };
    println!("cargo::rustc-cfg=vtm_dlss");
    println!("cargo::rustc-link-search=native={}", lib.display());
    if os == "linux" {
        println!(
            "cargo::rerun-if-changed={}",
            lib.join("libnvsdk_ngx.a").display()
        );
        println!("cargo::rustc-link-lib=static=nvsdk_ngx");
        println!("cargo::rustc-link-lib=dylib=stdc++");
        println!("cargo::rustc-link-lib=dylib=dl");
    } else {
        // The SDK's MSVC libraries (the DLSS guide §5.1.1): `nvsdk_ngx_s.lib` for the static C runtime (`/MT`, Rust's
        // `crt-static`), `nvsdk_ngx_d.lib` for the dynamic one (`/MD`, Rust's default on MSVC; Q909). A Windows build
        // that links them is an MSVC build (`tools/package.py`); a GNU target only checks.
        if env != "msvc" {
            println!(
                "cargo::warning=VTM_DLSS_SDK: the NGX libraries are MSVC libraries; a {env} build can only be checked"
            );
        }
        let features = std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
        let name = if features.split(',').any(|f| f == "crt-static") {
            "nvsdk_ngx_s"
        } else {
            "nvsdk_ngx_d"
        };
        println!(
            "cargo::rerun-if-changed={}",
            lib.join(format!("{name}.lib")).display()
        );
        println!("cargo::rustc-link-lib=static={name}");
        // NGX reads the Windows registry even when only the renderer is linked.
        println!("cargo::rustc-link-lib=dylib=advapi32");
    }
}
