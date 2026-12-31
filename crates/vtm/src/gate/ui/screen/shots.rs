//! Paints the main screen without the game and without a graphics card: for
//! the tests of its parts, and into files, to look at it.
use super::*;
use crate::{
    gate::{
        Attack, FireMode, Gun, Item, Kind, METRE, Phase, Unit as Fighter,
        canvas::{Canvas, View},
        discipline::{Gift, Spell},
        tactics::Follow,
        ui::{
            Ui,
            check::stage::{self, Fill, Stage},
            gesture::Ms,
            spot::{Button, Id, Point, Spot, Spots, Unit},
            tip::Cost,
        },
    },
    present::UiImages,
};
use render::ui2d::soft::Picture;

/// Over nothing.
pub const AWAY: Point = [-4000., -4000.];

/// One picture of `g.display.pixels` with the pointer at a pixel. The answer is
/// everything that can be touched, in pixels of the picture.
pub fn draw(images: &mut UiImages, g: &Gate, ui: &mut Ui, at: Point, now: Ms) -> Vec<Spot> {
    draw_with(images, g, ui, at, now, |_| {}).list
}
/// The same with something on top, such as a tooltip.
pub fn draw_with(
    images: &mut UiImages,
    g: &Gate,
    ui: &mut Ui,
    at: Point,
    now: Ms,
    top: impl FnOnce(&mut Paint<'_, '_>),
) -> Spots {
    let pixels = g.display.pixels;
    let percent = |n: u32| n as f32 / 100.;
    let unit = Unit::of(
        [pixels.0, pixels.1],
        percent(g.settings.interface_size),
        None,
    );
    ui.frame(unit, unit.area([pixels.0, pixels.1]), now);
    let view = View {
        size: pixels,
        scale: unit.scale,
        free: unit.scale,
        text: percent(g.settings.text_size),
        pointer: at,
    };
    let mut spots = Spots::new(unit);
    let mut c = Canvas::new(images, view);
    let screen = g.arranged(pixels);
    let mut p = Paint::new(&mut c, &mut spots, ui, now);
    show(g, &mut p, &screen);
    top(&mut p);
    c.finish(&mut vec![], &mut vec![]);
    spots
}

/// A name, the moment as `check::stage::WINDOWS` calls it, how full it is, and
/// what the player has changed.
type Moment = (&'static str, &'static str, Fill, fn(&mut Gate));
const MOMENTS: [Moment; 23] = [
    ("explore", "world", Fill::Plain, |_| {}),
    ("fight", "world fight", Fill::Plain, |_| {}),
    ("aim", "world fight", Fill::Plain, |g| {
        g.armed = Some(Attack::Strike);
    }),
    ("defend", "world reaction", Fill::Plain, |_| {}),
    // The round before went by without a turn, so the answer costs none.
    ("defend-free", "world reaction", Fill::Plain, |g| {
        g.round = 5;
        g.units[0].condition.denied = 4;
    }),
    ("full", "world fight", Fill::Full, |_| {}),
    ("rows", "world fight", Fill::Full, |g| {
        g.settings.rows = 4;
        g.settings.locked = false;
    }),
    ("swapped", "world fight", Fill::Plain, |g| {
        g.settings.screen.swapped = true;
    }),
    ("log", "world fight", Fill::Full, |g| {
        g.settings.screen.log = LogSize::Tall;
    }),
    ("company", "world", Fill::Full, |g| {
        g.campaign.party.others[1].waiting = true;
        g.settings.map_turns = true;
    }),
    ("twelve", "world fight", Fill::Full, |g| {
        for n in 0..12 - g.units.len().min(12) {
            let at = [60. * n as f32, 60., 0.];
            let mut u = Fighter::new(60 + n as i32, 60 + n, Kind::Szlachta, at, 0);
            u.engaged = true;
            g.units.push(u);
        }
        g.hud.views.visible = vec![true; g.units.len()];
        g.order = (0..g.units.len()).collect();
        for (n, u) in g.units.iter_mut().enumerate() {
            u.f.wounds = if n < 4 { [0, 2, 5, 1][n] } else { n as u8 % 3 };
            u.acted = n > 0 && n < 3;
        }
        g.target = Some(5);
    }),
    ("middle", "world fight", Fill::Full, |g| {
        g.settings.screen.log = LogSize::Middle;
    }),
    ("shut", "world fight", Fill::Plain, |g| {
        g.settings.screen.log = LogSize::Shut;
    }),
    ("gun", "world fight", Fill::Plain, |g| {
        armed(g);
        let mode = Gun::Smg.shot(FireMode::Burst);
        g.armed = Some(mode);
    }),
    ("foe", "world fight", Fill::Plain, |g| {
        g.phase = Phase::Enemy;
        g.turn = g.team();
    }),
    ("follow", "world fight", Fill::Plain, |g| {
        g.rules.extra = Some(Follow {
            attack: Attack::Strike,
            step: 2,
            target: g.team(),
            fixed: false,
            forecast: None,
            relic: None,
        });
    }),
    ("offer", "feeding offer", Fill::Plain, |_| {}),
    ("drink", "feeding foe", Fill::Plain, |_| {}),
    ("steps", "world", Fill::Plain, |g| g.rules.stepping = true),
    // The highest question box there is, and the widest line of offers.
    ("spelled", "world reaction", Fill::Plain, |g| {
        let who = g.current();
        g.units[who].condition.settled = Some((g.round, Attack::Great));
        spell(g);
    }),
    ("bound", "world fight", Fill::Plain, |g| {
        armed(g);
        spell(g);
    }),
    ("chain", "world fight", Fill::Full, |g| {
        let foe = g.team();
        let kinds = [(Attack::Strike, foe), (Attack::Strike, foe + 1)];
        let mut series = crate::gate::series::Series::default();
        for (place, (k, i)) in series.0.iter_mut().zip(kinds) {
            let [x, y, z] = g.units[0].at;
            g.units[i].at = [x + 45., y + 20. * (i - foe) as f32, z];
            *place = Some(crate::gate::series::Step::Attack(k, Some(i)));
        }
        g.hud.new_screen = true;
        let chain = g.hud.world.chain.insert(Default::default());
        chain.series = series;
    }),
    ("powers", "world fight", Fill::Full, powers),
];

/// Many lasting effects at once: for this round, for more, for the next one
/// and without an end. The first hero has more of them than fit beside him.
pub fn powers(g: &mut Gate) {
    spell(g);
    let (round, team) = (g.round, g.team());
    for (i, u) in g.units.iter_mut().enumerate() {
        u.condition.unbalance(round);
        if i < team {
            u.thought_mut().sight = 2;
            u.rites_mut().acid = true;
            u.rites_mut().familiar = true;
        } else {
            u.rites_mut().wither = 3;
            u.rites_mut().bent = 2;
            u.wild_mut().swarm = 1;
        }
    }
    let u = &mut g.units[0];
    u.thought_mut().mask = 2;
    u.rites_mut().ward = 3;
    u.wild_mut().rage = 3;
    u.wild_mut().swarm = 1;
    u.hostile_mut().cold = 2;
}

fn spell(g: &mut Gate) {
    g.units[0].hostile_mut().spell = Some(Spell {
        art: Gift::Command,
        dice: 1,
        left: 2,
    });
}

/// A gun that knows every way to fire, loaded and in the hand.
fn armed(g: &mut Gate) {
    let b = &mut g.campaign.bag;
    b.add(Item::Smg, 1);
    b.add(Item::Nine, 48);
    b.equip(Item::Smg);
    b.reload(Gun::Smg);
    b.ranged = true;
}
const SIZES: [((u32, u32), u32); 5] = [
    ((1920, 1080), 100),
    ((2560, 1600), 100),
    ((1280, 720), 100),
    ((3440, 1440), 100),
    ((1920, 1080), 150),
];

const HEAD: u32 = 128;
/// A plain head and shoulders. The true ones need a graphics card.
fn stand_in() -> Vec<u8> {
    let side = HEAD as f32;
    let mut all = Vec::with_capacity((HEAD * HEAD * 4) as usize);
    for n in 0..HEAD * HEAD {
        let (x, y) = ((n % HEAD) as f32 / side - 0.5, (n / HEAD) as f32 / side);
        let head = (x / 0.2).hypot((y - 0.42) / 0.27) < 1.;
        let body = (x / 0.46).hypot((y - 1.05) / 0.36) < 1.;
        let c = match (head, body) {
            (true, _) => [176, 150, 134],
            (_, true) => [84, 70, 78],
            _ => [30, 27, 36],
        };
        all.extend([c[0], c[1], c[2], 255]);
    }
    all
}

/// Lends every portrait that plain head.
pub fn heads(images: &mut UiImages, g: &Gate) {
    for u in &g.units {
        let kit = images.kit().0;
        let head = kit.textures.create(HEAD, HEAD, stand_in()).unwrap();
        kit.shots.lend(u.portrait(), head);
    }
}

/// VTM_DATA names the game folder, VTM_SHOTS the folder for the pictures and
/// VTM_PAGES a part of a name such as `fight-1920`. The pictures show the
/// installed game, so they never lie in the source tree.
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").expect("VTM_SHOTS"));
    let only = std::env::var("VTM_PAGES").unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let mut stage = Stage::installed();
    for (name, window, fill, change) in MOMENTS {
        for (pixels, size) in SIZES {
            let name = format!("{name}-{}x{}-{size}", pixels.0, pixels.1);
            if !name.contains(&only) {
                continue;
            }
            let open = stage::WINDOWS.iter().find(|w| w.0 == window).unwrap().1;
            let (mut g, h) = stage::open(open, pixels, fill);
            g.settings.interface_size = size;
            g.sync_bar();
            change(&mut g);
            g.weigh_chain(&h);
            // Something is used up, so the pictures show how that looks.
            g.units[0].f.wounds = 2;
            g.campaign.willpower = 5;
            g.remaining = 0.7 * g.walk_metres(0) * METRE;
            // The sheets grow in the first frame and are whole in the second.
            let mut ui = Ui::default();
            heads(&mut stage.images, &g);
            if g.armed.is_some() {
                // What the bar says about the square being aimed.
                ui.screen.wants = vec![Cost::Action(1), Cost::Will(1), Cost::Arrows(3)];
            }
            for now in [1000, 9000] {
                draw(&mut stage.images, &g, &mut ui, AWAY, now);
            }
            let (frame, textures) = stage.images.kit().0.hand_over();
            let (w, h) = frame.size();
            let mut img = Picture::filled(w, h, 0xff3a_3a34);
            img.paint(frame, textures);
            let rgb: Vec<u8> = img
                .rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let png = vtm_trace::writer::encode_png_rgb(w, h, &rgb).unwrap();
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
    }
}

/// All parts together at every moment, shape and size.
#[test]
fn everything_stands_inside_the_picture() {
    let mut small = Vec::new();
    let mut stage = Stage::bare();
    for (name, window, fill, change) in MOMENTS {
        for (pixels, size) in SIZES {
            let open = stage::WINDOWS.iter().find(|w| w.0 == window).unwrap().1;
            let (mut g, h) = stage::open(open, pixels, fill);
            g.settings.interface_size = size;
            g.sync_bar();
            change(&mut g);
            g.weigh_chain(&h);
            let mut ui = Ui::default();
            let unit = place::unit([pixels.0 as f32, pixels.1 as f32], size as f32 / 100.);
            let mut ids = Vec::new();
            for s in draw(&mut stage.images, &g, &mut ui, AWAY, 1000) {
                let [x, y, w, h] = s.rect;
                assert!(
                    !ids.contains(&s.id),
                    "{name} {pixels:?} {size}: twice {:?}",
                    s.id
                );
                ids.push(s.id);
                // States and the blood only have a tooltip: a click there is one
                // on the card or the tile behind them.
                let tells = match s.id {
                    Id::Button(Button::Other(n @ 3300..=3399)) => n % 20 <= 10,
                    // Below 2000 are the marks and corners of the bottom group.
                    Id::Button(Button::Other(n)) => matches!(n, 0..=2998 | 3001..=3099),
                    Id::Divider(_) => true,
                    _ => false,
                };
                if !(tells || w.min(h) >= 27.4 * unit.min(1.)) {
                    let what = format!("{:?} {w} x {h} at {unit}", s.id);
                    small.push(format!("{name} {pixels:?} {size}: {what}"));
                }
                let (right, low) = (pixels.0 as f32 + 0.5, pixels.1 as f32 + 0.5);
                assert!(
                    x >= -0.5 && y >= -0.5 && x + w <= right && y + h <= low,
                    "{name} {pixels:?} {size}: {:?} {:?}",
                    s.id,
                    s.rect
                );
            }
        }
    }
    assert!(small.is_empty(), "{small:#?}");
}

/// One place for the button of the log, so that a second click undoes the first.
#[test]
fn the_button_of_the_log_stays_in_its_corner() {
    let mut stage = Stage::bare();
    let corner = |log: LogSize, stage: &mut Stage| {
        let open = stage::WINDOWS
            .iter()
            .find(|w| w.0 == "world fight")
            .unwrap()
            .1;
        let (mut g, _h) = stage::open(open, (1920, 1080), Fill::Full);
        g.settings.screen.log = log;
        let mut ui = Ui::default();
        let id = super::super::view::log::view(&g, &ui.screen, 5).button.id;
        let all = draw(&mut stage.images, &g, &mut ui, AWAY, 1000);
        let [x, y, w, h] = all.iter().find(|s| s.id == id).unwrap().rect;
        [x + w / 2., y + h / 2.]
    };
    let shut = corner(LogSize::Shut, &mut stage);
    for log in [LogSize::Small, LogSize::Middle, LogSize::Tall] {
        let [x, y] = corner(log, &mut stage);
        assert!(
            (x - shut[0]).abs() <= 1. && (y - shut[1]).abs() <= 1.,
            "{log:?}"
        );
    }
}

/// The places around the bar never move, whatever happens in the fight.
#[test]
fn the_same_things_stand_in_the_same_places() {
    use crate::gate::ui::{
        spot::Id,
        view::{Toll, arms, choice, close, portrait},
    };
    let fixed: [Id; 9] = [
        portrait::ID,
        arms::MELEE,
        arms::RANGED,
        arms::CHANGE,
        arms::SHEATHE,
        arms::OFF,
        arms::GUARD,
        close::ID,
        close::SIDE,
    ];
    let mut stage = Stage::bare();
    for (pixels, _) in &SIZES[..4] {
        let mut first: Option<Vec<_>> = None;
        for (name, window, fill, change) in MOMENTS {
            if ["rows", "swapped", "steps"].contains(&name) {
                continue;
            }
            let open = stage::WINDOWS.iter().find(|w| w.0 == window).unwrap().1;
            let (mut g, _h) = stage::open(open, *pixels, fill);
            change(&mut g);
            let all = draw(&mut stage.images, &g, &mut Ui::default(), AWAY, 1000);
            let one = |id: Id| {
                let mut found = all.iter().filter(|s| s.id == id);
                let r = found.next().unwrap_or_else(|| panic!("{name}: no {id:?}"));
                assert!(found.next().is_none(), "{name}: two of {id:?}");
                r.rect
            };
            let at: Vec<_> = fixed.iter().map(|&id| one(id)).collect();
            for t in [Toll::Action, Toll::Move, Toll::Will] {
                one(t.id());
            }
            match &first {
                Some(old) => assert_eq!(*old, at, "{name} {pixels:?}"),
                None => first = Some(at),
            }
            // The question stands between the bar and the target.
            let asked = all.iter().find(|s| s.id == choice::GROUND);
            assert_eq!(
                asked.is_some(),
                choice::view(&g, &Default::default()).is_some(),
                "{name}"
            );
            if let Some(q) = asked {
                let top = g.arranged(*pixels).at(Part::Target).bottom();
                assert!(q.rect[1] >= top, "{name} {pixels:?}: covers the target");
                // The two that fight stand in the middle of the picture.
                let middle = pixels.1 as f32 * 0.44;
                assert!(q.rect[1] >= middle, "{name} {pixels:?}: {:?}", q.rect);
                assert!(q.rect[1] + q.rect[3] <= one(Toll::Action.id())[1] + 1.);
            }
        }
    }
}
