//! Every window of the game, filled as in ordinary play or to the brim.
use super::{faces, ink, ink::Ink};
use crate::{
    data::GameData,
    gate::{
        bench::{Edit, Shelf},
        canvas::Point,
        inventory::{District, Piece, forge::Quality},
        party::Partner,
        prague::{Visit, dialogue::Talk},
        *,
    },
    present::UiImages,
};
use render::ui2d::soft::Picture;
use std::sync::OnceLock;

/// The five logical shapes and the two usual full-size screens, in real pixels.
pub(in crate::gate) const SHAPES: [(&str, (u32, u32)); 7] = [
    ("1280x720", (1280, 720)),
    ("1280x800", (1280, 800)),
    ("1280x960", (1024, 768)),
    ("1680x720", (3360, 1440)),
    ("2560x720", (5120, 1440)),
    ("1920x1080 real", (1920, 1080)),
    ("2560x1600 real", (2560, 1600)),
];
/// A cursor that is over nothing.
pub(in crate::gate) const AWAY: Point = (-4000, -4000);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::gate) enum Fill {
    Plain,
    /// The longest names, full bags, a big party and a long record.
    Full,
}
pub(in crate::gate) type Open = fn(&mut Gate, &Handle);
use Panel as P;

/// Every window and its states. A new `Panel` needs a line here.
pub(in crate::gate) const WINDOWS: &[(&str, Open)] = &[
    ("world", |g, _| explore(g)),
    ("world fight", |_, _| {}),
    ("world labels", |g, _| g.hud.labels = true),
    ("world reaction", |g, _| {
        g.phase = Phase::React;
        g.turn = g.team();
    }),
    ("world defeat", |g, _| g.phase = Phase::Defeat),
    ("context foe", |g, h| {
        g.open_context(h, g.team(), (640, 300))
    }),
    ("context corner", |g, handle| {
        let (w, h) = g.layout().size;
        g.open_context(handle, g.team(), (w as i32 - 4, h as i32 - 4));
    }),
    ("start", |g, _| title(g, P::Start)),
    ("start options", |g, _| title(g, P::Options)),
    ("start quit", |g, _| title(g, P::Quit)),
    ("options", |g, _| g.panel = P::Options),
    ("audio", |g, _| g.panel = P::Audio),
    ("return to title", |g, _| g.panel = P::ReturnToTitle),
    ("quit", |g, _| g.panel = P::Quit),
    ("display", |g, _| g.panel = P::Display),
    ("hud size", |g, _| g.panel = P::HudSize),
    ("loot", |g, _| loot(g, 0)),
    ("loot last page", |g, _| loot(g, 1)),
    ("examine foe", |g, _| g.panel = P::Examine(g.team())),
    ("inventory", |g, _| g.panel = P::Inventory),
    ("inventory details", |g, _| {
        g.panel = P::Inventory;
        g.hud.details = longest(&g.campaign.bag);
    }),
    ("inventory split", |g, h| {
        g.panel = P::Inventory;
        let item = Item::ALL.iter().find(|&&i| g.campaign.bag.spare(i) > 1);
        if let Some(&i) = item {
            g.act(h, Action::Split(i, true));
        }
    }),
    ("armoury", |g, _| g.panel = P::Jewels),
    ("armoury compare", |g, h| bench(g, h, &[Edit::Compare])),
    ("armoury trial", |g, h| bench(g, h, &[Edit::Trial])),
    ("armoury triggers", |g, h| bench(g, h, &[Edit::Triggers])),
    ("armoury give", |g, h| {
        let mark = piece(g);
        bench(g, h, &[Edit::Give(mark)]);
    }),
    ("armoury worn", |g, h| {
        bench(g, h, &[Edit::Shelf(Shelf::Worn)])
    }),
    ("armoury store", |g, h| {
        bench(g, h, &[Edit::Shelf(Shelf::Store)])
    }),
    ("armoury scrolls", |g, h| bench(g, h, &[Edit::Tab(true)])),
    ("powers 1", |g, _| g.panel = P::Maneuvers(0)),
    ("powers 2", |g, _| g.panel = P::Maneuvers(1)),
    ("powers 3", |g, _| g.panel = P::Maneuvers(2)),
    ("powers 4", |g, _| g.panel = P::Maneuvers(3)),
    ("powers 5", |g, _| g.panel = P::Maneuvers(4)),
    ("planner", |g, _| g.panel = P::Planner),
    ("feeding offer", |g, _| {
        explore(g);
        g.panel = P::Feeding(feeding::Source::Offer(0));
    }),
    ("feeding foe", |g, _| {
        g.panel = P::Feeding(feeding::Source::Opponent(g.team()));
    }),
    ("training", |g, _| {
        explore(g);
        g.panel = P::Training;
    }),
    ("targeting strike", |g, _| aim(g, Attack::Strike)),
    ("targeting shot", |g, _| aim(g, Attack::Shot)),
    ("customize", |g, _| g.panel = P::Customize(0, None)),
    ("customize square", |g, _| {
        g.panel = P::Customize(0, Some(3))
    }),
    ("storage", |g, _| g.panel = P::Camp),
    ("sheet", |g, _| g.panel = P::Sheet),
    ("keys", |g, _| g.panel = P::Keys),
    ("keys end", |g, _| {
        g.panel = P::Keys;
        g.keys.scroll(999);
    }),
    ("saves", |g, _| saves(g)),
    ("saves overwrite", |g, _| {
        saves(g);
        g.hud.confirm_slot = Some(Action::WriteSlot(3));
    }),
    ("map", |g, _| g.panel = P::Map),
    ("journal", |g, _| g.panel = P::Journal),
    ("world place", |g, _| {
        far(g);
        explore(g);
    }),
    ("place map", |g, _| {
        far(g);
        g.panel = P::Map;
    }),
    ("place journal", |g, _| {
        far(g);
        g.panel = P::Journal;
    }),
    ("log", |g, _| g.panel = P::Log),
    ("menu", |g, _| g.panel = P::Menu),
    ("confirm", |g, _| g.panel = P::Confirm),
    ("departure", |g, _| g.panel = P::Departure),
    ("victory", |g, _| g.panel = P::Victory),
    ("shop smith", |g, _| g.story.shop = Some(Visit::Smith)),
    ("shop unorna", |g, _| g.story.shop = Some(Visit::Unorna)),
    ("shop late", |g, _| g.story.shop = Some(Visit::Event(65))),
    ("talk", |g, _| {
        g.story.talk = Some(Talk::sample(
            "Archbishop Geza",
            "The night has teeth, my son. Rest while the sun holds them shut.",
            &[],
        ));
    }),
    ("talk answers", |g, _| {
        let line = "I would sooner walk into the mines alone and unarmed than leave one of \
                    these people behind for the creatures that wait below the city tonight.";
        g.story.talk = Some(Talk::sample("Teutonic hammer guard", line, &[line; 5]));
    }),
    ("lighting", |g, _| g.lab.preview = true),
];

/// Stands the party in the place with the longest name of the chronicle.
fn far(g: &mut Gate) {
    let longest = (0..=u8::MAX).max_by_key(|&i| chronicle::name(i).chars().count());
    g.campaign.journey.room = prague::Room::Place(longest.unwrap_or(0));
}
fn explore(g: &mut Gate) {
    g.phase = Phase::Explore;
    g.round = 0;
    g.target = None;
    g.panel = P::World;
}
fn title(g: &mut Gate, p: Panel) {
    g.startup = true;
    g.panel = p;
}
fn aim(g: &mut Gate, k: Attack) {
    g.panel = P::Targeting(g.team(), k, targeting::Origin::World);
}
fn piece(g: &Gate) -> u64 {
    let all = &g.campaign.bag.pieces.0;
    all.iter()
        .max_by_key(|p| p.item.name().len())
        .map_or(0, |p| p.mark)
}
fn bench(g: &mut Gate, h: &Handle, steps: &[Edit]) {
    explore(g);
    g.panel = P::Jewels;
    g.act(h, Action::Bench(Edit::Select(piece(g))));
    for &e in steps {
        g.act(h, Action::Bench(e));
    }
}
fn loot(g: &mut Gate, page: usize) {
    explore(g);
    g.panel = P::Loot(0);
    g.hud.loot_page = page;
}
fn saves(g: &mut Gate) {
    g.panel = P::Saves;
    g.hud.slots = (0..12)
        .map(|i| resume::SlotInfo {
            label: format!("Slot {}", i + 1),
            detail: "Teutonic knights' stronghold   /   Night 12   /   Level 24".into(),
            occupied: i % 3 != 2,
            loadable: i % 3 == 0,
        })
        .collect();
}
fn longest(b: &inventory::Bag) -> Option<Item> {
    let has = Item::ALL.iter().copied().filter(|&i| b.count(i) > 0);
    has.max_by_key(|i| i.name().len())
}

/// The most crowded copy of each wearable kind that the normal draw gives.
fn crowded() -> &'static [Piece] {
    static ALL: OnceLock<Vec<Piece>> = OnceLock::new();
    ALL.get_or_init(|| {
        let worn = Item::ALL.iter().copied().filter(|i| i.slot().is_some());
        worn.map(|i| {
            let rolls = (1..=400).map(|n| Piece::roll(i, District::NewYork, n));
            let mut best = rolls
                .max_by_key(|p| {
                    (
                        p.quality == Quality::Relic,
                        p.curse.is_some(),
                        p.inscription().is_some(),
                        p.slots,
                    )
                })
                .unwrap();
            let mut gems: Vec<_> = Item::STONES
                .iter()
                .copied()
                .filter(|s| s.cut().is_some_and(|c| c.fits(i)))
                .collect();
            gems.sort_by_key(|s| std::cmp::Reverse(s.name().len()));
            for (slot, gem) in best.stones[..usize::from(best.slots)].iter_mut().zip(gems) {
                *slot = Some(gem);
            }
            best
        })
        .collect()
    })
}

/// A company in a fight, ready for any window.
pub(in crate::gate) fn scene(fill: Fill) -> (Gate, Handle) {
    let full = fill == Fill::Full;
    let foes = if full {
        vec![Kind::Resident(chronicle::Resident::TeutonHammer); 7]
    } else {
        vec![Kind::Szlachta; 2]
    };
    let (mut g, h) = choice::tests::scene(&foes);
    (g.map.min, g.map.max) = ([-300., -300., 0.], [300., 300., 60.]);
    recruit(&mut g, if full { 3 } else { 1 });
    if full {
        fill_bags(&mut g);
        g.note = "Choose a connected slope at least half a metre higher or lower.".into();
    }
    g.sites.push(chest(&g, full));
    write_log(&mut g, if full { 200 } else { 4 });
    g.turns = vec![Default::default(); g.team() - 1];
    g.order = (0..g.units.len()).collect();
    g.target = Some(g.team());
    for (n, u) in g.units.iter_mut().enumerate() {
        u.at = [90. * (n % 4) as f32, 130. * (n / 4) as f32 - 160., 0.];
    }
    g.hud.views.visible = vec![true; g.units.len()];
    g.hud.views.near = vec![true; g.sites.len()];
    (g, h)
}
fn recruit(g: &mut Gate, count: usize) {
    let all = [Partner::wilhem(), Partner::serena(), Partner::erik()];
    for p in all.into_iter().take(count) {
        let k = g.campaign.party.others.len() + 1;
        let id = 80 + k;
        let mut u = Unit::new(id as i32, id, Kind::Knight, [0.; 3], 0);
        u.person = Some(p.person);
        u.engaged = true;
        g.campaign.party.others.push(p);
        g.units.insert(k, u);
    }
}
fn fill_bags(g: &mut Gate) {
    for &i in Item::ALL {
        g.campaign
            .bag
            .add(i, if i.slot().is_some() { 1 } else { 99 });
        g.campaign.stash[i as usize] = 2;
    }
    g.campaign.bag.pieces.0.extend_from_slice(crowded());
    let mut stored = crowded().to_vec();
    for p in &mut stored {
        p.mark += 1 << 40;
    }
    g.campaign.stored.0.extend(stored);
}
fn chest(g: &Gate, full: bool) -> Site {
    Site {
        stand: None,
        container: true,
        key: 9001,
        id: 9001,
        at: g.units[0].at,
        cell: 0,
        kind: SiteKind::Loot,
        name: if full {
            "Reliquary beneath the altar"
        } else {
            "Chest"
        },
        loot: if full {
            Item::ALL.iter().map(|&i| (i, 1)).collect()
        } else {
            vec![(Item::Silver, 40), (Item::Flask, 1)]
        },
        used: false,
    }
}
fn write_log(g: &mut Gate, rows: usize) {
    use vtm_game::rpg::dark_ages::{Roll, Strike};
    let mut face = 0;
    let mut dice = |n| {
        Roll::make(n, 6, true, &mut || {
            face = (face * 7 + 3) % 10;
            face + 1
        })
    };
    for n in 0..rows {
        g.round = 1 + n as u32 / 9;
        if n % 5 == 0 {
            let source = "Dexterity 5 + Athletics 4 + Celerity 3".into();
            g.record_test(0, "Resist the bite", &dice(12), 6, source, "Held fast");
            continue;
        }
        let hit = Impact {
            who: n % g.units.len(),
            to: g.units.len() - 1 - n % g.units.len(),
            kind: Attack::Strike,
            defense: Defense::Dodge(0),
        };
        let blow = Strike {
            attack: dice(12),
            defense: dice(9),
            damage: dice(14),
            soak: dice(8),
            difficulty: 6,
            connected: n % 3 > 0,
            ..Default::default()
        };
        g.strike_entry(&hit, (KNIGHT, RAT), &blow, None);
    }
}

/// Draws windows with one set of fonts.
pub(in crate::gate) struct Stage {
    pub images: UiImages,
}
impl Stage {
    /// Without game files.
    pub fn bare() -> Self {
        Self {
            images: faces::stand_ins(),
        }
    }
    /// With the installation in VTM_DATA, for tests that are not part of the
    /// ordinary run.
    pub fn installed() -> Self {
        let root = std::env::var_os("VTM_DATA").expect("VTM_DATA names the game folder");
        Self {
            images: UiImages::new(GameData::open(std::path::Path::new(&root), None)),
        }
    }
    /// One frame, with the cursor over the middle of a unit.
    pub fn draw(&mut self, g: &mut Gate, cursor: Point) -> Ink {
        let layout = g.layout();
        let share = |v: i32, side: u32| (v as f32 + 0.5) * layout.scale / side.max(1) as f32;
        let at = (
            share(cursor.0, layout.pixels.0),
            share(cursor.1, layout.pixels.1),
        );
        assert!(g.draw(&mut self.images, at), "The interface is shown");
        let mut ink = Ink::take();
        ink.trace = ink::trace(self.images.kit().0.frame.corners());
        ink
    }
    /// The picture of the last frame, over an even grey for the world.
    pub fn picture(&mut self) -> Picture {
        let (frame, textures) = self.images.kit().0.hand_over();
        let (w, h) = frame.size();
        let mut picture = Picture::filled(w, h, 0xff46_4646);
        picture.paint(frame, textures);
        picture
    }
}
/// A window at a screen shape, with the cursor over nothing.
pub(in crate::gate) fn open(window: Open, pixels: (u32, u32), fill: Fill) -> (Gate, Handle) {
    let (mut g, h) = scene(fill);
    g.display.pixels = pixels;
    let size = g.layout().size;
    g.hud
        .views
        .look_from([-760., -260., 560.], [60., 120., 30.], size);
    window(&mut g, &h);
    (g, h)
}

#[test]
fn every_panel_has_a_window_here() {
    let mut seen = std::collections::BTreeSet::new();
    let mut stage = Stage::bare();
    for (name, window) in WINDOWS {
        let (mut g, _) = open(*window, (1280, 720), Fill::Plain);
        let ink = stage.draw(&mut g, AWAY);
        assert_eq!(ink.size, (1280, 720), "{name}");
        assert!(!ink.words.is_empty() || *name == "world labels", "{name}");
        seen.insert(number(g.panel));
    }
    assert_eq!(seen, (0..30).collect());
}
/// Fails to compile when a panel is added, so that nobody forgets its window.
fn number(p: Panel) -> usize {
    match p {
        P::World => 0,
        P::Start => 1,
        P::Options => 2,
        P::Audio => 3,
        P::ReturnToTitle => 4,
        P::Quit => 5,
        P::Display => 6,
        P::HudSize => 7,
        P::Loot(_) => 8,
        P::Examine(_) => 9,
        P::Context(..) => 10,
        P::Inventory => 11,
        P::Jewels => 12,
        P::Maneuvers(_) => 13,
        P::Planner => 14,
        P::Feeding(_) => 15,
        P::Training => 16,
        P::Targeting(..) => 17,
        P::Customize(..) => 18,
        P::Camp => 19,
        P::Sheet => 20,
        P::Keys => 21,
        P::Saves => 22,
        P::Map => 23,
        P::Journal => 24,
        P::Log => 25,
        P::Menu => 26,
        P::Confirm => 27,
        P::Departure => 28,
        P::Victory => 29,
    }
}
