//! Practice fights for reading and for comparing the three levels. `ONLY` names
//! the fights, `N` is their number. A `story` is one fight told step by step:
//! `ONLY` names it, `N` is its seed and `SKILL` the level.
use super::*;
pub(super) use bestiary::Role;
pub(super) use chronicle::Resident;

pub(super) struct Played {
    pub end: End,
    pub rounds: u32,
    pub wounds: u32,
    pub steps: usize,
    pub log: String,
    pub rng: u64,
    pub me: Habits,
}

/// Play one fight and keep its log in reading order. A star marks the record
/// of an enemy decision.
pub(super) fn play(g: &mut Gate, h: &Handle, skill: Skill, seed: u64) -> Played {
    let fights = g.campaign.level().fights;
    let mut me = Habits::new(seed, skill);
    let mut end = End::Unfinished;
    let (mut steps, mut rounds) = (0, 0);
    let mut log = String::new();
    for _ in 0..STEPS {
        steps += 1;
        redraw(g, h);
        rounds = rounds.max(g.round);
        if let Some(e) = over(g, fights) {
            end = e;
            break;
        }
        match g.phase {
            Phase::Player | Phase::React if g.walk.is_none() => {
                let m = Mind::new(g, h, &me);
                let foes: Vec<_> = m
                    .foes()
                    .iter()
                    .map(|&i| {
                        let u = &g.units[i];
                        format!(
                            "{} {i} {:.0}m -{}",
                            u.name(),
                            g.range(i) / METRE,
                            u.f.wounds
                        )
                    })
                    .collect();
                let line = format!(
                    "{} {:?} -{} blood {} [{}]",
                    g.hero().name(),
                    g.phase,
                    g.hero().f.wounds,
                    m.blood(),
                    foes.join(", ")
                );
                decide(g, h, &mut me);
                if let Some(i) = me.last.take() {
                    log += &format!("> {line} {i:?}\n");
                }
            }
            _ => g.advance(h, 10_000),
        }
        for c in g.choices.drain() {
            log += &format!("    * {}\n", c.line());
        }
        for l in g.history.drain(..).rev() {
            log += &format!("      {l}\n");
        }
    }
    Played {
        end,
        rounds,
        wounds: g.units[..g.team()]
            .iter()
            .map(|u| u32::from(u.f.wounds))
            .sum(),
        steps,
        log,
        rng: g.rng,
        me,
    }
}

/// A party on the open practice floor, eight metres from the foes.
pub(super) fn floor(seed: u64, others: Vec<party::Partner>, foes: &[Role]) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::starting(true, false, Level::Standard);
    if !others.is_empty() {
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        v.pool = 9;
        v.celerity = 2;
        v.potence = 2;
        c.journey.vitae = Some(v);
        c.party.others = others;
    }
    let mut g = Gate::new(seed, c, None);
    g.map = nav::Map::practice_floor();
    for i in 0..g.team() + foes.len() {
        let hero = i < g.team();
        let row = if hero { i } else { i - g.team() } as f32;
        let side = 45. * (row - 1.5);
        let x = if hero { -220. } else { 220. };
        let kind = match foes.get(i.wrapping_sub(g.team())) {
            Some(Role::Resident(r)) => Kind::Resident(*r),
            Some(_) => Kind::Szlachta,
            None => Kind::Christof,
        };
        let mut u = Unit::new((i + 1) as i32, 29 + i, kind, [x, side, 0.], 0);
        if hero {
            let c = g.campaign.sheet(i);
            u.person = Some(c.party.lead);
            u.f = Gate::equipped_fighter(&c, 0);
        } else {
            u.assign(foes[i - g.team()], &g.campaign);
        }
        u.condition.facing = if hero { [1., 0.] } else { [-1., 0.] };
        u.engaged = true;
        g.units.push(u);
    }
    g.hud.views.visible = vec![true; g.units.len()];
    g.wits = wits::Wits::from_dice(g.rng);
    g.target = Some(g.team());
    g.blood_bar();
    g.round_start();
    g.activate();
    (g, h)
}

fn many(
    id: &str,
    skill: Skill,
    fights: u32,
    mut begin: impl FnMut(u64) -> (Gate, Handle),
) -> String {
    use std::fmt::Write;
    let (mut won, mut open) = (0, 0);
    let mut lost = vec![];
    let (mut rounds, mut wounds, mut inputs, mut most) = (0, 0, 0, 0);
    let mut stuck = std::collections::BTreeMap::<String, u32>::new();
    for n in 0..fights {
        let (mut g, h) = begin(seed(n));
        let p = play(&mut g, &h, skill, seed(n));
        match p.end {
            End::Won => won += 1,
            End::Lost => lost.push(n),
            End::Unfinished => {
                open += 1;
                *stuck.entry(format!("Unfinished in fight {n}")).or_default() += 1;
            }
        }
        rounds += p.rounds;
        wounds += p.wounds;
        inputs += p.me.inputs;
        most = most.max(p.steps);
        for s in p.me.rescues {
            *stuck.entry(format!("{s} in fight {n}")).or_default() += 1;
        }
    }
    let n = fights as f32;
    let mut out = String::new();
    writeln!(
        out,
        "{id:9} {skill:?}: won {won} lost {} unfinished {open}, rounds {:.1}, wounds {:.1}, inputs {inputs}, rescues {}, steps {most}, lost {:?}",
        lost.len(),
        rounds as f32 / n,
        wounds as f32 / n,
        stuck.values().sum::<u32>(),
        &lost[..lost.len().min(9)]
    )
    .unwrap();
    for (s, n) in stuck {
        writeln!(out, "      {n} x {s}").unwrap();
    }
    out
}

pub(super) fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Fights on the practice floor, hard enough to tell the levels apart.
fn drills() -> Vec<(&'static str, Vec<party::Partner>, Vec<Role>)> {
    use Resident::*;
    let old = || party::Partner::cast(false);
    let new = || party::Partner::cast(true);
    let r = Role::Resident;
    vec![
        ("guard", vec![], vec![Role::Guard]),
        ("guards", vec![], vec![Role::Guard; 2]),
        ("captain", vec![], vec![Role::Captain]),
        ("ghouls-4", old(), vec![Role::WarGhoul; 4]),
        ("ghouls-6", old(), vec![Role::WarGhoul; 6]),
        ("tzim-4", old(), vec![r(TzimNeonate); 4]),
        (
            "elder",
            old(),
            vec![r(TzimElder), r(TzimNeonate), r(TzimNeonate)],
        ),
        (
            "gio-5",
            new(),
            vec![
                r(GioAuto),
                r(GioRifle),
                r(GioRevolver),
                r(GioBat),
                r(GioSaw),
            ],
        ),
        ("beasts", new(), vec![r(WarBeast); 3]),
        (
            "ventrue",
            new(),
            vec![r(VenShot), r(VenPistol), r(VenSaw), r(VenBat), r(VenPipe)],
        ),
    ]
}

#[test]
#[ignore = "a long comparison"]
fn drill() {
    let only = var("ONLY").unwrap_or_default();
    let fights = var("N").map_or(40, |n| n.parse().unwrap());
    for (id, ..) in drills() {
        if !only.is_empty() && !only.split(',').any(|o| o == id) {
            continue;
        }
        std::thread::scope(|s| {
            let all = measure::SKILLS.map(|k| {
                s.spawn(move || {
                    let (_, others, foes) = drills().into_iter().find(|d| d.0 == id).unwrap();
                    many(id, k, fights, |n| floor(n, others.clone(), &foes))
                })
            });
            for t in all {
                print!("{}", t.join().unwrap());
            }
        });
    }
}

#[test]
#[ignore = "uses the local game archives"]
fn story() {
    let Some(id) = var("ONLY") else {
        println!("ONLY names the fight to tell");
        return;
    };
    let n = seed(var("N").map_or(0, |n| n.parse().unwrap()));
    let skill = match var("SKILL").map(|s| s.to_lowercase()).as_deref() {
        Some("new") => Skill::New,
        Some("average") => Skill::Average,
        Some("expert") | None => Skill::Expert,
        Some(s) => panic!("SKILL is new, average or expert, not {s}"),
    };
    let (mut g, h) = match drills().into_iter().find(|d| d.0 == id) {
        Some((_, others, foes)) => floor(n, others, &foes),
        None => rooms::Stage::open(rooms::ENCOUNTERS.iter().find(|e| e.id == id).unwrap()).begin(n),
    };
    let p = play(&mut g, &h, skill, n);
    println!(
        "{}{:?} rounds {} wounds {} {:?}",
        p.log, p.end, p.rounds, p.wounds, p.me.rescues
    );
}
