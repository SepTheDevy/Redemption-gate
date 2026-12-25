//! A short depth-tested sheet swept by the weapon's actual skinned vertices.
//! Lives in the current scene, never in the save or in the combat RNG.
use crate::scene3d::atmosphere::magic::{Nature, Source};
use render::world3d::{
    arena::{FrameArena, Polys},
    scene::WorldVertex,
};
use std::collections::VecDeque;

type V = [f64; 3];

fn minus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn length(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn mix(a: V, b: V, t: f64) -> V {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}
fn vertex(pos: V, colour: V, t: f64) -> WorldVertex {
    let c = colour.map(|v| (v * t).clamp(0., 255.) as u32);
    WorldVertex {
        pos,
        diffuse: 0xff000000 | (c[0] << 16) | (c[1] << 8) | c[2],
        uv: [[0.5; 2]; 2],
    }
}

const TAIL: u64 = 124;
/// Milliseconds between two rounds of a burst.
const ROUND: u64 = 96;
/// By then the light of the last round has died away.
const AFTERGLOW: u64 = 700;

#[derive(Clone, Copy, Debug)]
struct Sample {
    ms: u64,
    hand: V,
    tip: V,
}

// Interpolate the hand and blade separately with time-weighted cubic
// tangents. Renormalise the edge so a fast turn doesn't shorten the sword.
// All knots are real poses, including the newest and oldest endpoints.
fn between([p, a, b, q]: [Sample; 4], t: f64) -> Sample {
    let ms = (b.ms - a.ms) as f64;
    let curve = |part: fn(Sample) -> V| {
        let v = minus(part(b), part(p));
        let w = minus(part(q), part(a));
        let f = t * (1. - t) * (1. - t) * ms / (b.ms - p.ms).max(1) as f64;
        let g = t * t * (t - 1.) * ms / (q.ms - a.ms).max(1) as f64;
        let base = mix(part(a), part(b), t * t * (3. - 2. * t));
        std::array::from_fn(|i| base[i] + v[i] * f + w[i] * g)
    };
    let hand = curve(|s| s.hand);
    let tip = curve(|s| s.tip);
    let span = (1. - t) * length(minus(a.tip, a.hand)) + t * length(minus(b.tip, b.hand));
    let edge = mix(
        hand,
        tip,
        (span / length(minus(tip, hand)).max(0.01)).min(1.6),
    );
    Sample {
        ms: a.ms + (t * ms).round() as u64,
        hand,
        tip: edge,
    }
}

#[derive(Default)]
pub(crate) struct Sweep {
    owner: Option<usize>,
    start: u64,
    emit_until: u64,
    points: VecDeque<Sample>,
    contact: Option<(u64, V, bool)>,
    flash: Option<(u64, V, u64)>,
}
impl Sweep {
    pub(crate) fn flash(&mut self, now: u64, point: V, count: u64) {
        self.flash = Some((now, point, count));
    }
    pub(crate) fn begin(&mut self, who: usize, now: u64, duration: u32) {
        self.owner = Some(who);
        self.start = now;
        self.emit_until = now + u64::from(duration.clamp(320, 1350)) * 59 / 100;
        self.points.clear();
        self.contact = None;
    }

    pub(crate) fn sampling(&self, who: usize, now: u64) -> bool {
        let windup = (self.emit_until - self.start) / 3;
        self.owner == Some(who) && (self.start + windup..=self.emit_until).contains(&now)
    }

    /// The sword and its shield are separate sub-models. The most distant
    /// vertex from the hand identifies the point of the equipped blade.
    pub(crate) fn sample(&mut self, now: u64, hand: V, positions: impl Iterator<Item = V>) {
        if self.points.back().is_some_and(|p| p.ms == now) || !hand.iter().all(|v| v.is_finite()) {
            return;
        }
        let Some(tip) = positions
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .max_by(|a, b| length(minus(*a, hand)).total_cmp(&length(minus(*b, hand))))
        else {
            return;
        };
        let size = length(minus(tip, hand));
        if !(10.0..220.).contains(&size) {
            return;
        }
        if let Some(last) = self.points.back()
            && (now < last.ms
                || now - last.ms > TAIL
                || length(minus(hand, last.hand)) > 90.
                || (length(minus(last.tip, last.hand)) - size).abs() > 10.)
        {
            self.points.clear();
        }
        self.points.push_back(Sample { ms: now, hand, tip });
    }

    // Only a collision (including a parry) makes a glint. Misses still
    // displace air and draw the ribbon.
    pub(crate) fn contact(&mut self, who: usize, now: u64, at: V, metal: bool) {
        if self.owner == Some(who)
            && let Some(s) = self.points.back()
            && now.saturating_sub(s.ms) <= 95
        {
            // Some monster models are much shorter than the slash animation.
            // Keep the glint on their surface even on a follow-through.
            let toward = minus(s.hand, at);
            let surface = mix(at, s.hand, (14. / length(toward).max(1.)).min(1.));
            self.contact = Some((now, surface, metal));
        }
    }

    /// The light of its rounds, and the spark where metal meets metal.
    pub(crate) fn sources(&self, now: u64, out: &mut Vec<Source>) {
        let source = |nature, at: V, began: u64| {
            let age = now.checked_sub(began)? as f32;
            Some(Source::new(nature, at.map(|c| c as f32), age))
        };
        if let Some((began, at, rounds)) = self.flash {
            out.extend(source(Nature::Powder, at, began).map(|s| Source {
                rounds: (rounds as u8, ROUND as f32),
                ..s
            }));
        }
        if let Some((began, at, true)) = self.contact {
            out.extend(source(Nature::Sparks, at, began));
        }
    }

    pub(crate) fn draw(&mut self, now: u64, arena: &mut FrameArena, right: V, up: V) -> Polys {
        let start = arena.mark();
        if let Some((at, p, n)) = self.flash {
            let ms = now.saturating_sub(at);
            if ms >= n * ROUND + AFTERGLOW {
                self.flash = None;
            } else if ms < n * ROUND {
                let fade = (1. - (ms % ROUND) as f64 / 70.).max(0.);
                let ray = |a: f64, r: f64| {
                    let (s, c) = a.sin_cos();
                    std::array::from_fn(|i| p[i] + r * (s * right[i] + c * up[i]))
                };
                for j in 0..12 {
                    let a = std::f64::consts::TAU * j as f64 / 12.;
                    let length = if j % 3 == 0 { 17. } else { 7. };
                    let orange = [252., 130., 42.];
                    arena.push_polygon([
                        vertex(p, [255., 255., 213.], fade),
                        vertex(ray(a - 0.42, 3.), orange, fade),
                        vertex(ray(a, length * fade), orange, 0.),
                        vertex(ray(a + 0.42, 3.), orange, fade),
                    ]);
                }
            }
        }
        if self.owner.is_none() {
            return arena.since(start);
        }
        // Keep one sample just beyond the tail so the last band fades out.
        while self.points.len() > 1 && self.points[1].ms + TAIL < now {
            self.points.pop_front();
        }
        if now > self.emit_until + TAIL + 100 || now < self.start {
            self.owner = None;
            self.contact = None;
            self.points.clear();
            return arena.since(start);
        }
        let shade = |s: Sample| {
            let time = 1. - (now.saturating_sub(s.ms) as f64 / TAIL as f64).min(1.);
            time * time
        };
        let steel = [143., 193., 238.];
        let white = [237., 250., 255.];
        // Nonuniform stops across the blade. A narrow bright edge, a second
        // line near the fuller and a broad transparent falloff at the grip.
        let bands = [
            (0.36, 0., steel),
            (0.55, 0.050, steel),
            (0.82, 0.155, steel),
            (0.84, 0.27, steel),
            (0.87, 0.155, steel),
            (0.968, 0.32, steel),
            (0.988, 0.9, white),
            (1.004, 0.30, steel),
            (1.04, 0., steel),
        ];
        for j in 1..self.points.len() {
            let (a, b) = (self.points[j - 1], self.points[j]);
            let travel = length(minus(b.tip, a.tip));
            let dt = b.ms.saturating_sub(a.ms).max(1);
            let speed = ((travel / dt as f64 - 0.06) * 1.5).clamp(0., 1.);
            if travel < 0.25 || speed == 0. || shade(b) == 0. {
                continue;
            }
            let edge = |p: Sample, (f, k, tint): (f64, f64, V)| {
                vertex(mix(p.hand, p.tip, f), tint, shade(p) * speed * k)
            };
            let knots = [
                self.points[j.saturating_sub(2)],
                a,
                b,
                *self.points.get(j + 1).unwrap_or(&b),
            ];
            let divisions = (travel / 7.).ceil().clamp(1., 24.) as usize;
            let mut last = a;
            for k in 1..=divisions {
                let current = between(knots, k as f64 / divisions as f64);
                for band in bands.windows(2) {
                    arena.push_polygon([
                        edge(last, band[0]),
                        edge(current, band[0]),
                        edge(current, band[1]),
                        edge(last, band[1]),
                    ]);
                }
                last = current;
            }
        }
        if let Some((at, p, metal)) = self.contact {
            let t = now.saturating_sub(at) as f64 / if metal { 176. } else { 115. };
            if t < 1. {
                // Short flecks peel away from the contact. No particle rolls.
                let ink = if metal {
                    [255., 199., 96.]
                } else {
                    [212., 115., 55.]
                };
                let offset =
                    |x: f64, y: f64| std::array::from_fn(|j| p[j] + right[j] * x + up[j] * y);
                for i in 0..if metal { 8 } else { 4 } {
                    let (sn, cs) = (i as f64 * 2.39996 + 0.41).sin_cos();
                    let reach = (9. + f64::from(i % 3) * 5.) * if metal { 1.5 } else { 0.72 };
                    let spark = |f: f64, w: f64| {
                        offset(
                            f * reach * cs - w * sn,
                            f * reach * sn + w * cs - 9. * t * t,
                        )
                    };
                    let light = (1. - t).powi(2);
                    arena.push_polygon([
                        vertex(spark(t, 0.), ink, 0.),
                        vertex(spark(t + 0.30, 0.75), ink, light),
                        vertex(spark(t + 0.6, 0.), ink, 0.),
                        vertex(spark(t + 0.30, -0.75), ink, light),
                    ]);
                }
            }
        }
        arena.since(start)
    }
}

/// Draw into the same depth-tested additive pass as steel. The wick is the
/// actual weapon tag on the current pose. Only a successful contact lights
/// the second, short-lived burst. Cosmetic flicker never touches combat RNG.
pub(crate) fn torch(
    now: u64,
    arena: &mut FrameArena,
    right: V,
    up: V,
    tip: V,
    hit: Option<(u64, V)>,
) {
    let t = (now % 60_000) as f64 * 0.001;
    let offset =
        |p: V, x: f64, y: f64| -> V { std::array::from_fn(|j| p[j] + right[j] * x + up[j] * y) };
    let mut glow = |p: V, w: f64, h: f64, lean: f64, colour: V, gain: f64| {
        let centre = vertex(p, colour, gain);
        let edge = |i: i32| {
            let (s, c) = (std::f64::consts::TAU * f64::from(i % 10) / 10.).sin_cos();
            vertex(offset(p, c * w + lean * s, s * h), colour, 0.)
        };
        for i in 0..10 {
            arena.push_polygon([centre, edge(i), edge(i + 1)]);
        }
    };
    let sway = 2. * (t * 13.).sin() + 1.4 * (t * 23.).cos();
    let heat = 1. + 0.14 * (t * 19.).sin() + 0.07 * (t * 29.).cos();
    let amber = [255., 86., 14.];
    let gold = [255., 183., 57.];
    glow(offset(tip, 0., 4.), 16., 21., sway, amber, 0.29 * heat);
    glow(offset(tip, sway * 0.4, 6.), 5., 12. * heat, sway, amber, 1.);
    glow(offset(tip, -1., 3.), 3.4, 8. * heat, -sway * 0.4, gold, 1.);
    glow(tip, 3.5, 5., 0., [255., 240., 154.], 0.86);
    for k in 0..3 {
        let age = (t * 2.4 + f64::from(k) / 3.).fract();
        let p = offset(
            tip,
            sway + (age * 7. + f64::from(k)).sin() * 4.,
            7. + 19. * age,
        );
        glow(p, 1.2, 2.6, sway * 0.3, gold, 1. - age);
    }
    if let Some((ms, at)) = hit
        && (ms..ms.saturating_add(340)).contains(&now)
    {
        let age = (now - ms) as f64 / 340.;
        let fade = (1. - age).powi(2);
        glow(at, 33., 29., 0., amber, fade);
        for i in 0..11 {
            let (s, c) = (f64::from(i) * 2.39996).sin_cos();
            let d = (0.23 + age) * (21. + 7. * f64::from(i % 4));
            let p = offset(at, d * c, d * s + 26. * age - 19. * age * age);
            glow(p, 1.8, 4., c * 2., gold, fade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn render(s: &mut Sweep, t: u64) -> Vec<WorldVertex> {
        let mut a = FrameArena::new();
        let p = s.draw(t, &mut a, [1., 0., 0.], [0., 0., 1.]);
        a.vertices(p).to_vec()
    }
    #[test]
    fn only_a_moving_equipped_blade_leaves_a_sheet() {
        let mut s = Sweep::default();
        assert!(!s.sampling(3, 0));
        s.begin(3, 100, 650);
        assert!(!s.sampling(4, 110));
        assert!(!s.sampling(3, 110));
        assert!(s.sampling(3, 285));
        for ms in [112, 132] {
            s.sample(
                ms,
                [0.; 3],
                [[2., 2., 0.], [60., 0., 0.], [f64::NAN; 3]].into_iter(),
            );
        }
        assert!(render(&mut s, 132).is_empty());
        s.sample(152, [0.; 3], [[46., 38., 0.], [1., 1., 0.]].into_iter());
        let v = render(&mut s, 152);
        assert!(!v.is_empty());
        assert!(v.iter().all(|q| q.pos.iter().all(|x| x.is_finite())));
        assert!(v.iter().any(|q| q.pos[1] > 36.));
        assert!(render(&mut s, 350).is_empty());
        assert!(!s.sampling(3, 599));
        assert!(render(&mut s, 990).is_empty() && s.owner.is_none());
    }
    #[test]
    fn the_interpolated_blade_keeps_its_length_and_follows_the_tip() {
        let a = Sample {
            ms: 30,
            hand: [0.; 3],
            tip: [0., 65., 0.],
        };
        let b = Sample {
            ms: 80,
            hand: [4., 0., 0.],
            tip: [69., 0., 0.],
        };
        let knots = [a, a, b, b];
        for i in 0..=10 {
            let p = between(knots, f64::from(i) / 10.);
            assert!((length(minus(p.tip, p.hand)) - 65.).abs() < 1e-6);
        }
        assert_eq!(between(knots, 0.).tip, a.tip);
        assert_eq!(between(knots, 1.).tip, b.tip);
    }
    #[test]
    fn discontinuities_never_draw_a_line_across_a_teleport() {
        let mut s = Sweep::default();
        s.begin(2, 0, 700);
        s.sample(15, [0.; 3], [[65., 0., 0.]].into_iter());
        s.sample(45, [500., 0., 0.], [[565., 0., 0.]].into_iter());
        assert!(render(&mut s, 45).is_empty());
        s.contact(2, 45, [523., 10., 0.], true);
        assert!(!render(&mut s, 46).is_empty());
        s.begin(2, 47, 700);
        assert!(render(&mut s, 48).is_empty());
    }
}
