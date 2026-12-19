//! The release version: the build-time environment `VTM_RELEASE_VERSION`,
//! `x.y.z` (three decimal numbers without leading zeros, not `0.0.0`), or `0.0.1` when it is unset or empty (local
//! builds). Any other value stops the build. The value reaches the crate as `VTM_RELEASE_VERSION_CHECKED`
//! ([`release::VERSION`](src/release.rs)).

const DEFAULT: &str = "0.0.1";

/// Whether `v` is a release version: `x.y.z`, each part a decimal number of at most 9 digits without a leading zero
/// (0 itself allowed), and not 0.0.0 (the rule of `tools/release/version.sh`).
fn valid(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            (1..=9).contains(&p.len())
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
        && parts.iter().any(|p| *p != "0")
}

fn main() {
    println!("cargo::rerun-if-env-changed=VTM_RELEASE_VERSION");
    let given = std::env::var("VTM_RELEASE_VERSION").unwrap_or_default();
    let version = if given.is_empty() {
        DEFAULT
    } else {
        given.as_str()
    };
    if !valid(version) {
        panic!(
            "VTM_RELEASE_VERSION={version:?} is not a release version: x.y.z with decimal numbers without leading \
             zeros, at least 0.0.1"
        );
    }
    println!("cargo::rustc-env=VTM_RELEASE_VERSION_CHECKED={version}");
    link_clang_runtime();
}

/// SDL's Cocoa code uses `@available(macOS …)` checks, which Clang lowers to calls to `__isPlatformVersionAtLeast`
/// from its compiler runtime. Rust's std defines that symbol only weakly and internally, so release builds with LTO
/// drop it and the link fails. Link Clang's own `libclang_rt.osx.a` instead; std's weak copy never conflicts with it.
fn link_clang_runtime() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var_os("CARGO_FEATURE_SDL").is_none()
    {
        return;
    }
    println!("cargo::rerun-if-env-changed=CC");
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let out = std::process::Command::new(&cc)
        .arg("-print-resource-dir")
        .output()
        .unwrap_or_else(|e| panic!("could not run {cc} -print-resource-dir: {e}"));
    assert!(out.status.success(), "{cc} -print-resource-dir failed");
    let dir = std::path::Path::new(String::from_utf8_lossy(&out.stdout).trim()).join("lib/darwin");
    assert!(
        dir.join("libclang_rt.osx.a").is_file(),
        "libclang_rt.osx.a not found in {}",
        dir.display()
    );
    println!("cargo::rustc-link-search=native={}", dir.display());
    println!("cargo::rustc-link-lib=static:-bundle=clang_rt.osx");
}
