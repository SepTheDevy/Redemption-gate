use super::super::super::super::*;
use super::super::pace;
use vtm_platform::input::{Injection, InputConfig};

mod ending;
mod looking;
mod steady;

/// A fight on an empty floor, driven by the real update.
struct Bout {
    g: Gate,
    h: Handle,
    input: Input,
    now: u32,
    frame: u32,
}

impl Bout {
    fn new(seed: u64, foes: usize, frame: u32) -> Self {
        let c = Campaign::starting(true, false, crate::gate::Level::Standard);
        let mut g = Gate::new(seed, c, None);
        g.map = nav::Map::practice_floor();
        let place = [
            [0., 0., 0.],
            [230., 0., 0.],
            [-420., 90., 0.],
            [60., 480., 0.],
        ];
        for (i, at) in place.into_iter().take(1 + foes).enumerate() {
            let kind = if i == 0 {
                Kind::Christof
            } else {
                Kind::Szlachta
            };
            let mut u = Unit::new(1 + i as i32, 50 + i, kind, at, 0);
            u.score = 9 - 2 * i as i16;
            u.engaged = true;
            u.f = kind.opponent(&g.campaign);
            g.units.push(u);
        }
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        g.hud.views.visible = vec![true; 1 + foes];
        g.phase = Phase::Player;
        g.order = (0..=foes).collect();
        g.target = Some(1);
        g.round = 1;
        g.remaining = 12. * METRE;
        Self {
            g,
            h: Handle(crate::live::Live::new(Default::default())),
            input: Input::new(InputConfig::default()),
            now: 0,
            frame,
        }
    }
    fn picture(&mut self) {
        self.now += self.frame;
        self.g.update(&self.h, &mut self.input, self.frame);
    }
    /// Pictures until something is true. The time it took.
    fn until(&mut self, done: impl Fn(&Gate) -> bool) -> u32 {
        let from = self.now;
        while !done(&self.g) {
            assert!(self.now - from < 30_000, "the fight stands still");
            self.picture();
        }
        self.now - from
    }
    /// Pictures for this long.
    fn wait(&mut self, ms: u32) {
        let end = self.now + ms;
        while self.now < end {
            self.picture();
        }
    }
    fn press(&mut self, dik: Dik, down: bool) {
        self.input.inject(Injection::Key { dik, down }, self.now);
    }
    /// A short press, seen in the next picture.
    fn tap(&mut self, dik: Dik) {
        self.press(dik, true);
        self.press(dik, false);
    }
    /// Until the player has to decide something.
    fn decision(&mut self) -> u32 {
        self.until(|g| {
            matches!(g.phase, Phase::React | Phase::Defeat | Phase::Explore)
                || g.phase == Phase::Player && g.ready()
        })
    }
    fn own(&self) -> bool {
        self.g.phase == Phase::Player && self.g.current() == HERO
    }
}

#[derive(Default)]
struct Times {
    usable: Vec<u32>,
    control: Vec<u32>,
    handed: Vec<u32>,
    acts: Vec<u32>,
    enemy: Vec<u32>,
}

/// Plays fights like a quick player and takes the time of everything.
fn measured(frame: u32) -> Times {
    let mut t = Times::default();
    for seed in 0..60 {
        let mut b = Bout::new(1 + seed * 97, 3, frame);
        while b.g.round < 9 && matches!(b.g.phase, Phase::Player) {
            t.usable.push(b.until(|g| g.ready()));
            let near = (1..b.g.units.len()).find(|&i| b.g.units[i].alive() && b.g.range(i) < 260.);
            if let Some(i) = near
                && !b.g.hero().acted
            {
                b.g.act(&b.h, Action::Against(i, Attack::Strike));
                if matches!(b.g.panel, Panel::Targeting(..)) {
                    b.g.act(&b.h, Action::ConfirmAttack);
                }
                b.until(|g| g.pending.is_some() || g.ready());
                if b.g.pending.is_some() {
                    b.until(|g| g.pending.is_none());
                    t.control
                        .push(b.until(|g| g.ready() || g.phase != Phase::Resolve));
                }
            }
            if !b.own() {
                break;
            }
            let turn = (b.g.round, b.g.turn);
            b.g.act(&b.h, Action::End);
            t.handed
                .push(b.until(|g| (g.round, g.turn) != turn || g.phase != Phase::Player));
            let mut first = true;
            while matches!(b.g.phase, Phase::Enemy | Phase::Resolve | Phase::React) {
                let turn = (b.g.round, b.g.turn);
                let from = b.now;
                let acts = b.until(|g| g.phase != Phase::Enemy || g.walk.is_some());
                if std::mem::take(&mut first) {
                    t.acts.push(acts);
                }
                while (b.g.round, b.g.turn) == turn
                    && matches!(b.g.phase, Phase::Enemy | Phase::Resolve | Phase::React)
                {
                    if b.g.phase == Phase::React && b.g.ready() {
                        b.g.act(&b.h, Action::End);
                    }
                    b.picture();
                }
                t.enemy.push(b.now - from);
            }
        }
    }
    t
}

/// The middle and the slowest tenth.
fn slow_and_median(v: &mut [u32]) -> (u32, u32) {
    v.sort_unstable();
    (v[v.len() / 2], v[v.len() * 9 / 10])
}

#[test]
fn a_scripted_fight_keeps_the_limits() {
    let mut t = measured(16);
    // The walks to the player are long here, so a whole turn has no hard limit.
    for (name, v, limit) in [
        ("own turn usable", &mut t.usable, 50),
        ("control after a blow", &mut t.control, 400),
        ("End Turn to the next turn", &mut t.handed, 50),
        ("next actor acts", &mut t.acts, 250),
        ("whole enemy turn", &mut t.enemy, u32::MAX),
    ] {
        let n = v.len();
        let slow = slow_and_median(v);
        println!("{name}: {slow:?} n {n}");
        assert!(n > 100 && v[n - 1] <= limit, "{name} took {}", v[n - 1]);
    }
}
