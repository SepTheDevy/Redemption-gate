//! Camera path playback.

use vtm_formats::archive::{Resource, Resources};
use vtm_formats::world::ncp;
use vtm_platform::fs::GameFs;

use super::pose::{Angles, Vec3};
use super::trig::normalise360;

/// Why a path could not be played.
#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("camera path {0} not found")]
    NotFound(String),
    #[error("camera path {0}: {1}")]
    Invalid(String, String),
}

/// Reads `Paths\<file>` through the resource lookup and parses it; a key count of 0 or above 128
/// is refused.
pub fn load(res: &Resources, fs: &GameFs, file: &[u8]) -> Result<ncp::Path, PathError> {
    let name = String::from_utf8_lossy(file).into_owned();
    let opened = res
        .open_resource(fs, &Resource::CameraPath(file))
        .ok_or_else(|| PathError::NotFound(name.clone()))?;
    let mut stream = opened.stream;
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let got = stream.read(&mut buf, 1, 4096);
        if got == 0 {
            break;
        }
        data.extend_from_slice(&buf[..got]);
    }
    ncp::parse(&data).map_err(|e| PathError::Invalid(name, e.to_string()))
}

/// The pose a path gives at parameter `p`: eye and normalised angles, and whether `p` is past the
/// end time.
pub fn pose_at(path: &ncp::Path, p: f32) -> (Vec3, Angles, bool) {
    let keys = &path.keys;
    let last = keys.len() - 1;
    let end = keys[last].time;
    if p > end || last == 0 {
        let k = &keys[last];
        return (k.position, angles_of(k.angles), p > end);
    }
    // The largest i ≤ K − 2 with t_i ≤ p, passing every key whose time is ≤ p.
    let mut i = 0;
    while i + 1 < last && keys[i + 1].time <= p {
        i += 1;
    }
    let k = &keys[i];
    if keys[i + 1].time == k.time {
        // A zero-length last segment reached exactly at the end time: its coefficients are stale;
        // the pose is the next key's.
        let n = &keys[i + 1];
        return (n.position, angles_of(n.angles), false);
    }
    let s = (p - k.time) * k.inv_length;
    // The polynomials are evaluated in double precision and rounded once (the rounding order is not pinned, §7.3).
    let s = f64::from(s);
    let poly = |base: [f32; 3], c: &[[f32; 3]; 3]| -> [f32; 3] {
        std::array::from_fn(|a| {
            let c = |i: usize| f64::from(c[i][a]);
            (f64::from(base[a]) + s * (c(0) + s * (c(1) + s * c(2)))) as f32
        })
    };
    let eye = poly(k.position, &k.position_coeffs);
    let ang = poly(k.angles, &k.angle_coeffs);
    (eye, angles_of(ang), false)
}

fn angles_of(a: [f32; 3]) -> Angles {
    Angles::new(normalise360(a[0]), normalise360(a[1]), normalise360(a[2]))
}

/// The script caller of `PlayPath`, handed back with `pathended`: the script instance and the first
/// `PlayPath` argument, both opaque to the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PathCaller {
    pub instance: u64,
    pub viewer: u64,
}

/// A playing path.
#[derive(Clone, Debug)]
pub struct Playback {
    pub path: ncp::Path,
    /// Path units per second of real time.
    pub speed: f32,
    /// The path parameter p.
    pub p: f32,
    pub caller: PathCaller,
    /// Slow down before the last key instead of stopping dead.
    pub soft_stop: bool,
    /// Seconds since the last key, and the field of view that belongs to it.
    pub(super) rest: (f32, f32),
}

/// The result of one path update.
pub(super) enum Step {
    /// p was already past the end: nothing changes.
    Hold,
    /// The new pose; `ended` in the update in which p first exceeds the end time.
    Pose {
        eye: Vec3,
        angles: Angles,
        ended: bool,
    },
}

impl Playback {
    pub fn new(path: ncp::Path, speed: f32, caller: PathCaller) -> Playback {
        Playback {
            path,
            speed,
            p: 0.0,
            caller,
            soft_stop: false,
            rest: (0.0, 0.0),
        }
    }

    /// The field of view while the last picture stands: it closes in, slowly at first, and comes to rest.
    pub(super) fn creep(&mut self, dt_s: f32, fov: f32) -> Option<f32> {
        if !self.is_past_end() {
            return None;
        }
        if self.rest.0 == 0.0 {
            self.rest.1 = fov;
        }
        self.rest.0 += dt_s;
        let t = self.rest.0 * self.rest.0;
        Some(self.rest.1 * (1.0 - 0.16 * t / (t + 60.0)))
    }

    /// The end time L (the last key's time, `ncp` §4).
    pub fn end_time(&self) -> f32 {
        self.path.keys.last().map_or(0.0, |k| k.time)
    }

    pub fn is_past_end(&self) -> bool {
        self.p > self.end_time()
    }

    /// One camera update in path mode with Δr in seconds.
    pub(super) fn step(&mut self, dt_s: f32) -> Step {
        if self.is_past_end() {
            return Step::Hold;
        }
        let mut speed = self.speed;
        if self.soft_stop && self.path.keys.len() > 1 {
            // An even deceleration over the last part of the way.
            let left = (self.end_time() - self.p) / self.speed.max(0.01);
            let brake = (self.end_time() / self.speed.max(0.01) * 0.25).clamp(0.05, 0.5);
            speed *= (left / brake).clamp(0.01, 1.0).sqrt();
        }
        self.p += dt_s * speed;
        let (eye, angles, ended) = pose_at(&self.path, self.p);
        Step::Pose { eye, angles, ended }
    }

    /// Developer speed change: kept within [10, 1000].
    pub fn change_speed(&mut self, delta: f32) {
        self.speed = (self.speed + delta).clamp(10.0, 1000.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_picture_closes_in_slowly_and_comes_to_rest() {
        let mut p = Playback::new(
            ncp::Path::default(),
            30.0,
            PathCaller {
                instance: 0,
                viewer: 0,
            },
        );
        assert_eq!(p.creep(0.1, 90.0), None);
        p.p = 1.0;
        let mut last = 90.0;
        let mut fastest = 0f32;
        for _ in 0..1200 {
            let fov = p.creep(1.0 / 60.0, last).unwrap();
            assert!(fov <= last);
            fastest = fastest.max((last - fov) * 60.0);
            last = fov;
        }
        assert!(fastest < 1.5, "{fastest}");
        assert!((76.0..80.0).contains(&last), "{last}");
    }
}
