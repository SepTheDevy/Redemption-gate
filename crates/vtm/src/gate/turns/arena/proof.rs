//! The same seeds before and after a change must give the same fights.
//!
//! Every step of a fight goes into a checksum of the whole visible state and
//! of the combat dice. Write one file per version of the game and compare.
//! Name the files in full, a short name counts from each version's own folder:
//!
//!     VTM_PROOF_OUT=<folder>/before.txt <old tests> fight_digests --ignored
//!     VTM_PROOF_OUT=<folder>/after.txt  <new tests> fight_digests --ignored
//!     diff <folder>/before.txt <folder>/after.txt
//!
//! A line holds the fight, its length, its result, the last checksum and then
//! one `step/round/checksum` mark for every [`MARK`] steps. The first mark
//! that differs says where to look. `VTM_PROOF_TRACE=<fight>` prints every
//! step of that fight with its last log line.
//!
//! The party plays by the short fixed rules in this file, then as each of the
//! simulated people, then as experts with rolled gear and gems, all of it by
//! the rules from before edition 1. The state is
//! named field by field, so this also builds against older enemy code. Every
//! mark adds the complete turn as a save would hold it. The fights by fixed
//! rules also add the tooltip of every command, short and long.
use super::*;
use digest::{Sum, plain};
use std::fmt::Write;
use vitae::{Power, Vitae};

const MARK: usize = 10;
const STEPS: usize = 3000;
const ROUNDS: u32 = 80;

fn look(sum: &mut Sum, g: &Gate) {
    sum.add(g.rng);
    sum.say((g.phase, g.round, g.turn, &g.order, g.target, g.guard));
    sum.say((g.armed, g.aim, g.remaining, g.timer));
    sum.say(g.pending.as_ref().map(|p| (p.who, p.to, p.kind, p.defense)));
    sum.say(
        g.walk
            .as_ref()
            .map(|w| (w.who, w.goal, w.left, w.route.len())),
    );
    let c = &g.campaign;
    sum.say((c.level().fights, c.level().defeated.len(), c.willpower));
    sum.say(c.vitae());
    write!(sum, "{};{}", plain(&c.bag), plain(&c.party.others)).unwrap();
    rules(sum, &g.rules);
    for t in &g.turns {
        sum.say((t.target, t.guard, t.aim, t.armed));
        rules(sum, &t.rules);
    }
    for u in &g.units {
        unit(sum, u);
    }
    // The newest line comes first and the log stops growing at 160 lines.
    sum.say(g.history.len());
    for line in g.history.iter().take(8) {
        write!(sum, "{line};").unwrap();
    }
    sum.say((&g.note, g.feed.len(), g.feed.last()));
}

/// The complete turn, as a save would hold it.
fn file(sum: &mut Sum, g: &Gate) {
    let turn: serde_json::Value = serde_json::from_slice(&g.turn_snapshot().unwrap()).unwrap();
    write!(sum, "{}", plain(turn)).unwrap();
}

/// The tooltip of every command, short and long, and whether it may be given.
fn words(sum: &mut Sum, g: &Gate) {
    use Action as A;
    let mut all: Vec<_> = maneuvers::catalog()
        .iter()
        .flat_map(|e| match e.0 {
            Plan::Single(k) => vec![A::Plan(e.0), A::Attack(k), A::Select(k), A::AimPart(k)],
            Plan::Guard(d) => vec![A::Plan(e.0), A::Defend(d)],
            p => vec![A::Plan(p)],
        })
        .collect();
    all.extend([A::QuickAttack, A::Aim, A::Delay, A::Sprint, A::End, A::Heal]);
    all.extend(
        [
            Power::Mend,
            Power::Feed,
            Power::Strength,
            Power::Senses,
            Power::Fortitude,
            Power::Hordes,
            Power::Feral,
            Power::Potence,
            Power::Celerity,
            Power::Silence,
            Power::Unseen,
            Power::Soul,
        ]
        .map(A::Blood),
    );
    all.extend(
        discipline::Art::ALL
            .iter()
            .map(|&a| A::Blood(Power::Art(a))),
    );
    all.extend(Slot::ALL.map(A::Slot));
    all.extend(g.campaign.bag.order.iter().map(|&i| A::Item(i)));
    all.extend((0..g.units.len()).map(A::Target));
    for k in [Attack::Strike, Attack::Kick, Attack::Sweep, g.primary()] {
        all.extend(foes(g).map(|i| A::Against(i, k)));
    }
    for a in all {
        sum.say(g.usable(a));
        for more in [false, true] {
            let mut tip = canvas::Tooltip {
                source: [0; 4],
                title: String::new(),
                lines: g.hint(a),
                badge: None,
                accent: 0,
                more: None,
                peek: None,
            };
            g.finish_tip(a, &mut tip, more);
            sum.say((tip.lines, tip.more, tip.badge, tip.accent));
        }
    }
}

fn rules(sum: &mut Sum, r: &Rules) {
    for a in r.queue.iter().chain(&r.extra) {
        sum.say((a.attack, a.step, a.target, a.fixed, a.forecast));
    }
    sum.say((r.extra.is_some(), &r.guards, r.first, r.guard_step));
    sum.say((r.grip, r.surprise, r.enemy_ambush, r.opening));
    sum.say((r.suppression, r.riposte_ok, r.riposte_target, r.interrupt));
    sum.say((r.willpower, r.spent, r.pain, r.delayed, r.shots));
    for e in &r.effects {
        sum.say((e.who, e.to, e.kind, e.follow, e.s.lost));
    }
}

fn unit(sum: &mut Sum, u: &Unit) {
    let (c, f) = (&u.condition, &u.f);
    sum.say((u.key, u.person, u.at, u.score, u.rating, u.blood));
    sum.say((u.acted, u.engaged, f.wounds, f.bashing, f.aggravated));
    sum.say((f.armor, f.weapon));
    sum.say((c.intent, c.full_guard, c.facing, c.moved, c.last_moved));
    sum.say((c.dazed, c.stumble, c.prone, c.unbalanced, c.rise_slow));
    sum.say((c.crippled, c.arm, c.blinded, c.distracted, c.hobbled));
    sum.say((c.cover, c.shooter_cover, c.bite, c.bite_foe, c.drained));
    sum.say((c.earth, c.invoked, c.oath, c.echoes, c.next_stride));
    if !c.powers.empty() {
        sum.say(&c.powers);
    }
}

/// One decision or one stretch of time.
fn step(g: &mut Gate, h: &Handle) {
    match g.phase {
        _ if g.walk.is_some() => g.advance(h, 10_000),
        Phase::React => {
            let d = [Defense::Parry(0), Defense::Dodge(0), Defense::None]
                [(g.round as usize + g.turn) % 3];
            if g.can_guard(d, g.rules.guard_step) {
                g.defend(h, d);
            } else {
                g.enemy_swing(h);
            }
        }
        Phase::Player => act(g, h),
        _ => g.advance(h, 10_000),
    }
}

/// The party's turn. Not clever, only fixed and varied enough to be attacked,
/// held, wounded, charmed and to win now and then.
fn act(g: &mut Gate, h: &Handle) {
    if g.give_in(h) {
        return;
    }
    if g.hero().acted {
        return g.end_turn();
    }
    for plan in [Plan::Escape, Plan::Rise(false)] {
        if g.can_plan(plan) {
            return g.declare(h, plan);
        }
    }
    if g.hero().hostile().spell.is_some() && g.can_plan(Plan::Will) {
        g.declare(h, Plan::Will);
    } else if g.hero().f.penalty() >= 5 && g.can_plan(Plan::Pain) {
        g.declare(h, Plan::Pain);
    }
    if g.round.is_multiple_of(2) && !g.late_action() {
        for power in [Power::Potence, Power::Celerity] {
            if g.usable(Action::Blood(power)) {
                g.act(h, Action::Blood(power));
            }
        }
    }
    if g.rules.extra.is_none() {
        g.target = foes(g)
            .filter(|&i| g.units[i].engaged && !g.units[i].unseen())
            .min_by_key(|&i| g.range(i) as u32);
    }
    let before = (g.rng, g.turn, g.round);
    let pair = Plan::Pair(Defense::Parry(0), g.primary());
    if g.round % 3 == 2 && g.can_plan(pair) {
        g.declare(h, pair);
    } else {
        g.attack(h, g.primary());
    }
    let idle = |g: &Gate| {
        g.phase == Phase::Player
            && g.walk.is_none()
            && !g.hero().acted
            && (g.rng, g.turn, g.round) == before
    };
    if idle(g) {
        g.attack(h, Attack::Crush);
    }
    if idle(g) {
        g.end_turn();
    }
}

fn foes(g: &Gate) -> impl Iterator<Item = usize> {
    (g.team()..g.units.len()).filter(|&i| g.units[i].alive())
}

/// Play to the end and return the line for the file.
fn digest(
    id: &str,
    g: &mut Gate,
    h: &Handle,
    mut person: Option<player::Habits>,
    mut seen: impl FnMut(&Gate),
) -> String {
    let trace = std::env::var("VTM_PROOF_TRACE").is_ok_and(|t| t == id);
    // Leaves the tooltips out, for a comparison after a change of wording.
    let play_only = std::env::var_os("VTM_PROOF_PLAY").is_some();
    let fights = g.campaign.level().fights;
    let mut sum = Sum(0);
    let mut marks = String::new();
    let (mut steps, mut asked) = (0, 0);
    look(&mut sum, g);
    let end = loop {
        // A win may open the next fight at once, so watch the counter too.
        if g.campaign.level().fights != fights || g.phase == Phase::Explore {
            break "won";
        }
        if g.phase == Phase::Defeat {
            break "lost";
        }
        if steps == STEPS || g.round > ROUNDS {
            break "unfinished";
        }
        redraw(g, h);
        if person.is_none() && g.walk.is_none() && matches!(g.phase, Phase::Player | Phase::React) {
            if asked % 4 == 0 && !play_only {
                words(&mut sum, g);
            }
            asked += 1;
        }
        match &mut person {
            Some(p) if g.walk.is_none() && matches!(g.phase, Phase::Player | Phase::React) => {
                player::decide(g, h, p);
            }
            _ => step(g, h),
        }
        steps += 1;
        look(&mut sum, g);
        seen(g);
        if steps % MARK == 0 {
            file(&mut sum, g);
        }
        let mark = format!("{steps}/r{}/{:08x}", g.round, sum.0 >> 32);
        if steps % MARK == 0 {
            write!(marks, " {mark}").unwrap();
        }
        if trace {
            let line = g.history.first().map_or("", String::as_str);
            println!("{id} {mark} {:?} {line}", g.phase);
        }
    };
    format!("{id} {steps} {end} {:016x}{marks}", sum.0)
}

use Resident as R;
use party::Partner;

/// Fights on a bare floor. No game data, and a wide mix of enemy behaviour.
struct Drill {
    id: &'static str,
    /// How many companions stand next to Christof.
    party: usize,
    foes: &'static [Role],
}

const fn drill(id: &'static str, party: usize, foes: &'static [Role]) -> Drill {
    Drill { id, party, foes }
}
const fn one(r: R) -> Role {
    Role::Resident(r)
}

#[rustfmt::skip]
const DRILLS: &[Drill] = &[
    drill("rats", 0, &[Role::FeverRat, Role::Rat, Role::Leader]),
    drill("feeders", 0, &[Role::Feeder, Role::Guard]),
    drill("officers", 1, &[Role::Captain, Role::Sentry, Role::Hunter, Role::Carrier]),
    drill("war-ghoul", 1, &[Role::WarGhoul, Role::Scout]),
    drill("ahzra", 1, &[Role::Ahzra]),
    drill("teutons", 2, &[one(R::TeutonSword), one(R::TeutonHammer), one(R::TeutonMace)]),
    drill("red-knight", 0, &[one(R::RedKnight)]),
    drill("tremere", 2, &[one(R::Magus), one(R::Apprentice), one(R::Sorcerer), one(R::Gargoyle)]),
    drill("mortis", 1, &[one(R::Cantor), one(R::Archivist), one(R::BoneSword)]),
    drill("hidden", 1, &[one(R::Stalker), one(R::Cutpurse), one(R::Whisper)]),
    drill("setites", 2, &[one(R::SerpentBlade), one(R::Cultist), one(R::Cobra), one(R::SerpentGun)]),
    drill("lucretia", 1, &[one(R::Lucretia)]),
    drill("giovanni", 2, &[one(R::GioBat), one(R::GioPipe), one(R::GioRevolver), one(R::GioAuto)]),
    drill("cold", 0, &[one(R::GioPipe), one(R::GioSaw)]),
    drill("ventrue", 1, &[one(R::VenShot), one(R::VenFire), one(R::VenBat)]),
    drill("tzimisce", 2, &[one(R::TzimElder), one(R::TzimNeonate), one(R::Hellhound)]),
    drill("wolves", 1, &[one(R::ModernOrsi), one(R::Wolf), one(R::Vukodlak)]),
    drill("lasombra", 1, &[one(R::BlackKnight), one(R::SwordGhoul), one(R::BowGhoul)]),
    drill("hunters", 1, &[one(R::StakeHunter), one(R::Incinerator), one(R::LeopoldGuard)]),
    drill("sewers", 1, &[one(R::SewerLauncher), one(R::Underprince), one(R::Alligator)]),
];

fn kind(role: Role) -> Kind {
    match role {
        Role::Resident(r) => Kind::Resident(r),
        Role::Rat | Role::FeverRat => Kind::Rat,
        Role::Leader | Role::FeverLeader => Kind::Leader,
        Role::Captain | Role::FeverCaptain => Kind::Captain,
        Role::WarGhoul => Kind::WarGhoul,
        Role::Ahzra => Kind::Ahzra,
        _ => Kind::Szlachta,
    }
}

fn stage(d: &Drill, seed: u64) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::starting(true, false, Level::Standard);
    c.journey.vitae = Some(Vitae::christof(true));
    c.party.others = Partner::cast(false);
    c.party.others.truncate(d.party);
    for v in c
        .party
        .others
        .iter_mut()
        .filter_map(|p| p.vitality.as_mut())
    {
        v.instructed = true;
    }
    let v = c.journey.vitae.as_mut().unwrap();
    (v.instructed, v.pool, v.celerity, v.potence) = (true, 9, 2, 2);
    company::old_gear(&mut c);
    let mut g = Gate::new(seed, c, None);
    g.map = nav::Map::practice_floor();
    for i in 0..g.team() {
        let mut u = Unit::new(1 + i as i32, 1 + i, Kind::Christof, [0.; 3], 0);
        u.at = [-45. * i.div_ceil(2) as f32, 45. * i as f32, 0.];
        let c = g.campaign.sheet(i);
        u.person = Some(c.party.lead);
        u.f = Gate::equipped_fighter(&c, 0);
        u.condition.facing = [1., 0.];
        g.units.push(u);
    }
    for (i, &role) in d.foes.iter().enumerate() {
        // The first two are in reach. The rest have to come or shoot.
        let at = [40. + 70. * (i / 2) as f32, [-29., 29.][i % 2], 0.];
        let mut u = Unit::new(20 + i as i32, 20 + i, kind(role), at, 0);
        u.assign(role, &g.campaign);
        u.condition.facing = [-1., 0.];
        g.units.push(u);
    }
    for u in &mut g.units {
        u.engaged = true;
    }
    g.hud.views.visible = vec![true; g.units.len()];
    g.target = Some(g.team());
    g.blood_bar();
    g.round_start();
    g.activate();
    (g, h)
}

const SEEDS: u32 = 3;
/// Fights of each simulated person in each room.
const PEOPLE: u32 = 10;

fn drills(seeds: u32, mut seen: impl FnMut(&Gate)) -> Vec<String> {
    let mut lines = Vec::new();
    for d in DRILLS {
        for n in 0..seeds {
            let (mut g, h) = stage(d, seed(n));
            let id = format!("{}/{n}", d.id);
            lines.push(digest(&id, &mut g, &h, None, &mut seen));
        }
    }
    lines
}

const CHANGED: &str = "not repeatable:";

/// Real rooms. Each one plays its first seed again at the end, so a room that
/// remembers the last fight cannot pass for a change in the enemies.
fn room(e: &'static Encounter) -> Vec<String> {
    let mut stage = rooms::Stage::open(e);
    stage.old_gear = true;
    let mut play = |n: u32, who: Option<Skill>| {
        let (mut g, h) = stage.begin(seed(n));
        let person = who.map(|s| player::Habits::new(seed(n), s));
        let id = match who {
            Some(s) => format!("{}/{s:?}/{n}", e.id),
            None => format!("{}/{n}", e.id),
        };
        digest(&id, &mut g, &h, person, |_| ())
    };
    let mut lines: Vec<_> = (0..SEEDS).map(|n| play(n, None)).collect();
    for who in [Skill::New, Skill::Average, Skill::Expert] {
        lines.extend((0..PEOPLE).map(|n| play(n, Some(who))));
    }
    let again = play(0, None);
    stage.worn = true;
    lines.extend((0..PEOPLE).map(|n| {
        let (mut g, h) = stage.begin(seed(n));
        let person = player::Habits::new(seed(n), Skill::Expert);
        digest(
            &format!("{}/worn/{n}", e.id),
            &mut g,
            &h,
            Some(person),
            |_| (),
        )
    }));
    if again != lines[0] {
        lines.push(format!("{CHANGED} {again}"));
    }
    lines
}

#[test]
fn the_same_seed_gives_the_same_fight() {
    let (mut gifts, mut stances) = (Vec::new(), Vec::new());
    let first = drills(2, |g| {
        for i in foes(g) {
            let u = &g.units[i];
            for a in &u.hostile().used {
                if !gifts.contains(a) {
                    gifts.push(*a);
                }
            }
            if !stances.contains(&u.condition.intent) {
                stances.push(u.condition.intent);
            }
        }
    });
    let second = drills(2, |_| ());
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a, b);
    }
    // A proof over fights that never end, or never leave the basics, is none.
    for end in ["won", "lost"] {
        assert!(first.iter().any(|l| l.contains(end)), "{first:#?}");
    }
    assert!(
        !first.iter().any(|l| l.contains("unfinished")),
        "{first:#?}"
    );
    assert!(gifts.len() >= 15, "{gifts:?}");
    assert!(stances.len() >= 6, "{stances:?}");
}

#[test]
#[ignore = "uses the local game archives"]
fn fight_digests() {
    // A wrong path stops here, before it costs any time.
    let out = place("VTM_PROOF_OUT").map(|path| {
        std::fs::File::create(&path)
            .unwrap_or_else(|e| panic!("VTM_PROOF_OUT: {}: {e}", path.display()))
    });
    let mut lines = drills(SEEDS, |_| ());
    // A loaded room must stay on its own thread and is large.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut rooms: Vec<_> = std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(e) = rooms::ENCOUNTERS.get(i) else {
                    return done;
                };
                done.push((i, room(e)));
            }
        };
        let all: Vec<_> = (0..8).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    rooms.sort_by_key(|&(i, _)| i);
    lines.extend(rooms.into_iter().flat_map(|(_, l)| l));
    let text = lines.join("\n") + "\n";
    match out {
        Some(mut file) => std::io::Write::write_all(&mut file, text.as_bytes()).unwrap(),
        None => print!("{text}"),
    }
    let bad: Vec<_> = text.lines().filter(|l| l.starts_with(CHANGED)).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
