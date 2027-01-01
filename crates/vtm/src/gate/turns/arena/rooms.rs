//! Real rooms, real groups and a quick way back to the first round.
use super::*;
use crate::game::{self, InstallClips, SharedRand};
use prague::dialogue::Cue;
use vtm_game::anim::clip::ClipLibrary;
use vtm_game::world::World;

mod list;
mod tests;
pub(super) use list::ENCOUNTERS;

type Files = (Install, ClipLibrary<InstallClips>);

/// One frame of the walk.
const FRAME: u32 = 20;
/// The longest walk takes under a minute. Three more are a party in a loop.
const FRAMES: usize = 12_000;
/// A seed starts the walk between these path lengths before the alarm.
const LEAD: std::ops::Range<f32> = 300.0..750.;
/// Path between two saves on the way in.
const SAVE: f32 = 70.;

/// One loaded room. The handle is not `Send`: open one stage per thread.
pub(super) struct Stage {
    encounter: &'static Encounter,
    files: Option<Files>,
    scene: World,
    /// Saves on the last stretch before the group. A seed picks one.
    starts: Vec<Campaign>,
    live: Option<Handle>,
    /// The next fights find the party with [`company::wear`].
    pub worn: bool,
    /// The first hero holds a lit torch as the fight begins.
    pub torch: bool,
    /// How well the enemies of the next fights play.
    pub level: Level,
    /// Gear for the members of the party, see `VTM_AI_FINDS`.
    pub finds: Option<Vec<Vec<Item>>>,
    /// The party wears nothing but [`company::old_gear`].
    pub old_gear: bool,
}

impl Stage {
    pub fn open(encounter: &'static Encounter) -> Self {
        let c = arrival(encounter);
        let mut files = files();
        let scene = scene(&mut files.0, &c);
        let mut stage = Self {
            encounter,
            files: Some(files),
            scene,
            starts: Vec::new(),
            live: None,
            worn: false,
            torch: false,
            level: Level::Standard,
            finds: None,
            old_gear: false,
        };
        stage.starts = stage.approach(c);
        for c in &stage.starts {
            assert!(c.valid(), "{} could not be a save", encounter.id);
        }
        stage
    }
    pub fn encounter(&self) -> &'static Encounter {
        self.encounter
    }
    /// The party has just met the group: initiative is rolled and the first
    /// actor is up. The same seed always gives the same fight. The fight
    /// before it is over: its handle loses the room. Where the walk of a seed
    /// meets somebody else, the party comes the straight way instead.
    pub fn begin(&mut self, seed: u64) -> (Gate, Handle) {
        let mut whim = Whim(seed ^ 0x524f_4f4d);
        let first = whim.below(self.starts.len());
        let side = whim.below(9) as f32 * 20. - 80.;
        let mut met = Vec::new();
        for i in 0..self.starts.len() {
            let mut c = self.starts[(first + i) % self.starts.len()].clone();
            c.level = self.level;
            if self.old_gear {
                company::old_gear(&mut c);
            }
            if self.worn {
                company::wear(&mut c);
                assert!(c.valid(), "{} with worn", self.encounter.id);
            }
            if let Some(sets) = &self.finds {
                company::gear(&mut c, sets);
                assert!(c.valid(), "{} with {sets:?}", self.encounter.id);
            }
            if self.torch {
                if c.bag.count(Item::Torch) == 0 {
                    c.bag.add(Item::Torch, 1);
                }
                c.bag.lit = true;
            }
            for side in [side, 0.] {
                let (mut g, h) = self.walk_in(c.clone(), seed, side, &mut |_| ());
                if self.met(&g) {
                    g.hud.views.visible = vec![true; g.units.len()];
                    g.blood_bar();
                    return (g, h);
                }
                let group = joined(&g);
                if !met.contains(&group) {
                    met.push(group);
                }
            }
        }
        panic!(
            "{} expected {:?} on {:?}, met {met:?}",
            self.encounter.id, self.encounter.foes, self.level
        );
    }

    /// Walk from the entrance to the group and save on the way. Whoever
    /// notices the party before that counts as beaten.
    fn approach(&mut self, entrance: Campaign) -> Vec<Campaign> {
        let id = self.encounter.id;
        let mut trail = vec![(0., entrance)];
        let mut sides = [0., 40., -40., 80., -80.].into_iter();
        let mut side = sides.next().unwrap();
        loop {
            let (mut walked, from) = trail.last().unwrap().clone();
            let saves = trail.len();
            let mut at = None;
            let (g, _) = self.walk_in(from, 1, side, &mut |g| {
                let now = g.hero().at;
                walked += at.replace(now).map_or(0., |a| distance(a, now));
                if walked >= trail.last().unwrap().0 + SAVE {
                    trail.push((walked, g.snapshot()));
                }
            });
            if self.met(&g) {
                let near = |w: f32| LEAD.contains(&(walked - w));
                if trail.iter().any(|t| near(t.0)) {
                    trail.retain(|t| near(t.0));
                } else {
                    trail.truncate(1);
                }
                return trail.into_iter().map(|t| t.1).collect();
            }
            let beaten = joined(&g);
            assert!(!beaten.is_empty(), "{id} ends without a fight. {}", g.note);
            if beaten.iter().any(|k| self.encounter.foes.contains(k)) {
                // Seen from another side the group may come as listed.
                trail.truncate(saves);
                side = sides
                    .next()
                    .unwrap_or_else(|| panic!("{id}: {beaten:?} came instead"));
                continue;
            }
            for (_, c) in &mut trail {
                c.level_mut().defeated.extend(&beaten);
            }
        }
    }
    fn met(&self, g: &Gate) -> bool {
        let foes = self.encounter.foes;
        let who = joined(g);
        who.len() == foes.len() && who.iter().all(|k| foes.contains(k))
    }

    /// Lead the party to the group until somebody notices it. `side` is how
    /// far beside the straight way the first steps go.
    fn walk_in(
        &mut self,
        c: Campaign,
        seed: u64,
        side: f32,
        look: &mut dyn FnMut(&Gate),
    ) -> (Gate, Handle) {
        let (mut g, mut h) = self.load(c, seed);
        let mut aside = (side != 0.).then(|| self.aside(&g, &h, side)).flatten();
        for _ in 0..FRAMES {
            if g.phase != Phase::Explore {
                return (g, h);
            }
            if let Some(next) = g.reload.take() {
                (g, h) = self.load(next, seed);
            }
            if g.walk.is_none() && !g.cinematic() {
                if let Some(p) = aside.take() {
                    g.walk_to(&h, HERO, p, Goal::Ground);
                } else {
                    self.step_up(&mut g, &h);
                }
            }
            self.confront(&mut g, &h);
            look(&g);
            frame(&mut g, &h, FRAME);
        }
        panic!(
            "{} waits at {:?}. {}",
            self.encounter.id,
            g.hero().at,
            g.note
        );
    }
    /// Allatius never starts a fight. The party calls him out as soon as it is
    /// near enough, not when it stands on his toes.
    fn confront(&self, g: &mut Gate, h: &Handle) {
        let waits = |u: &Unit| u.kind == Kind::Resident(chronicle::Resident::Allatius);
        let Some(foe) = g.units.iter().find(|u| waits(u) && u.alive()) else {
            return;
        };
        let (at, key) = (g.hero().at, foe.key);
        if foe.key != self.encounter.foes[0]
            || g.cinematic()
            || distance(at, foe.at) > world::USE
            || !g.map.sight(h, at, foe.at)
        {
            return;
        }
        if let Some(i) = g.sites.iter().position(|s| s.key == key) {
            if let Some(w) = g.walk.take() {
                world::stand(h, g.units[w.who].id);
            }
            g.use_site(h, i);
        }
    }
    fn step_up(&self, g: &mut Gate, h: &Handle) {
        let key = self.encounter.foes[0];
        let foe = (g.team()..g.units.len()).find(|&i| g.units[i].key == key && g.units[i].alive());
        if let Some(i) = foe {
            let at = g.units[i].at;
            if !g.walk_to(h, HERO, at, Goal::Enemy(i)) {
                self.open_way(g, h);
            }
            return;
        }
        // Some only turn into enemies when they have been spoken to.
        let at = self.scene.things[key].position;
        let site = (0..g.sites.len())
            .filter(|&i| matches!(g.sites[i].kind, SiteKind::Prague(prague::Visit::Event(_))))
            .min_by(|&a, &b| distance(g.sites[a].at, at).total_cmp(&distance(g.sites[b].at, at)));
        if let Some(i) = site {
            g.use_site(h, i);
        }
    }
    /// No way leads to the group yet. Work the nearest switch in reach.
    fn open_way(&self, g: &mut Gate, h: &Handle) {
        let at = g.hero().at;
        let mut sites: Vec<_> = (0..g.sites.len())
            .filter(|&i| {
                let s = &g.sites[i];
                !s.used
                    && match s.kind {
                        SiteKind::Mechanism => true,
                        SiteKind::Prague(prague::Visit::Event(_)) => {
                            matches!(s.name, "Lever" | "Switch" | "Stone gate" | "Loading bay")
                        }
                        _ => false,
                    }
            })
            .collect();
        sites.sort_by(|&a, &b| distance(g.sites[a].at, at).total_cmp(&distance(g.sites[b].at, at)));
        for i in sites {
            g.use_site(h, i);
            if g.walk.is_some() || g.sites[i].used || g.cinematic() || g.phase != Phase::Explore {
                return;
            }
        }
    }
    /// A spot beside the way to the group, reached without a wall between.
    fn aside(&self, g: &Gate, h: &Handle, side: f32) -> Option<Pos> {
        let at = g.hero().at;
        let to = self.scene.things[self.encounter.foes[0]].position;
        let route = g.map.route(&g.map.tree(at), at, to)?;
        let mut left = 200.;
        let mut a = at;
        for b in route {
            let d = distance(a, b);
            if d > left {
                let on: Pos = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * left / d);
                let (x, y) = ((b[0] - a[0]) / d, (b[1] - a[1]) / d);
                let p = g.map.locate([on[0] - y * side, on[1] + x * side, on[2]]).1;
                return g.map.sight(h, on, p).then_some(p);
            }
            left -= d;
            a = b;
        }
        None
    }

    /// Set the room up as the game does after loading a save. Only the files
    /// and the parsed scene stay from the fight before.
    fn load(&mut self, c: Campaign, seed: u64) -> (Gate, Handle) {
        self.load_turn(c, None, seed)
    }
    /// The same for a save from the middle of a fight.
    fn load_turn(&mut self, c: Campaign, turn: Option<resume::Quick>, seed: u64) -> (Gate, Handle) {
        if let Some(h) = self.live.take() {
            let mut s = h.st();
            self.files = s.install.take().zip(s.clips.take());
            s.running = None;
        }
        let (g, h) = load_scene(
            self.files.take().unwrap(),
            self.scene.clone(),
            c,
            turn,
            seed,
        );
        self.live = Some(h.clone());
        (g, h)
    }
}

fn load_scene(
    files: Files,
    scene: World,
    c: Campaign,
    turn: Option<resume::Quick>,
    seed: u64,
) -> (Gate, Handle) {
    let (install, mut clips) = files;
    let mut g = Gate::enter_campaign(seed, c, None);
    g.resume = turn;
    let mut r = game::rehearsal_unseen(&install, scene);
    // Weapons in hand have ids of their own, so the count of things is no free id.
    let next_guid = r.world.start_ids(1).next;
    g.prepare_unseen(&mut r, &install);
    let mut rand = SharedRand::new(66);
    game::level_start_motions(&install, &mut r, &mut clips, &mut rand, false);
    let h = Handle(crate::live::Live::new(Default::default()));
    {
        let mut s = h.st();
        s.next_guid = next_guid;
        s.install = Some(install);
        s.running = Some(r);
        s.clips = Some(clips);
        s.rand = Some(rand);
    }
    // Without this every wall is glass: enemies see, meet and aim through it.
    h.open_rpg();
    h.refresh_sight();
    g.settle_bodies(&h);
    (g, h)
}

/// The party on the doorstep, before anybody has seen it.
fn arrival(e: &Encounter) -> Campaign {
    let mut c = company::campaign(e);
    (e.setup)(&mut c);
    assert!(c.valid(), "the story never gets to {} like this", e.id);
    c
}
/// Scene keys of the enemies in the fight.
fn joined(g: &Gate) -> Vec<usize> {
    g.units[g.team()..]
        .iter()
        .filter(|u| u.engaged)
        .map(|u| u.key)
        .collect()
}

pub(super) fn files() -> Files {
    let path = std::env::var_os("VTM_DATA").expect("VTM_DATA names the game files");
    let data = std::path::Path::new(&path);
    let open =
        || Install::open(data).unwrap_or_else(|e| panic!("VTM_DATA: {}: {e}", data.display()));
    let source = open();
    (
        open(),
        ClipLibrary::new(InstallClips::new(source.fs, source.res)),
    )
}
fn scene(install: &mut Install, c: &Campaign) -> World {
    let (level, src) = c.scene();
    let mut world = install
        .chronicle_location(
            level.as_bytes(),
            (!src.is_empty()).then_some(src.as_bytes()),
            0,
            b"christof",
        )
        .unwrap();
    assert!(Gate::new(1, c.clone(), None).stage_company(install, &mut world));
    world
}

/// What [`Gate::update`] does with a party on its way and no keys pressed.
/// Conversations are skipped and take the first answer, except that the party
/// refuses what Vukodlak offers. That is the third, and only then he fights.
pub(super) fn frame(g: &mut Gate, h: &Handle, dt: u32) {
    g.release_poses(h, dt);
    g.rise_step(h, dt);
    g.factory_alarm(h, dt);
    g.tower_tick(h, dt);
    if g.cinematic() {
        let ask = g.story.talk.as_ref().filter(|t| t.waiting).map(|t| t.cue);
        let say = ask.map(|cue| Action::Answer(if cue == Cue::OfferVuk { 2 } else { 0 }));
        g.scene_tick(h, dt, Some(say.unwrap_or(Action::Skip)));
        return;
    }
    let exploring = g.phase == Phase::Explore && !g.rules.stepping;
    if exploring && let Some(v) = &mut g.campaign.journey.vitae {
        v.elapsed(dt);
    }
    g.advance(h, dt);
    if g.team() > 1 {
        g.company_tick(h, if exploring { dt } else { 0 });
    }
}

/// How this party walks in. It never touches the combat dice.
struct Whim(u64);
impl Whim {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % n as u64) as usize
    }
}
