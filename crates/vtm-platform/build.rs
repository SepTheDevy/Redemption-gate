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
}
