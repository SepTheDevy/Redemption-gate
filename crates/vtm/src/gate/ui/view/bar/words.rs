//! The tooltips of the bar, its menus and the variants of a thing.
use super::super::super::{
    flow::Order,
    menu::{Does, Line},
    tip::{Row, Tip},
    window::Win,
};
use super::*;
use FireMode as Fire;
use hotbar::Edit;

const FULL: &str = "The bar has all its rows.";
const LEAST: &str = "Two rows always stay.";

pub(super) fn plus_off(rows: usize) -> Option<&'static str> {
    (rows >= ROWS[1]).then_some(FULL)
}
pub(super) fn minus_off(rows: usize) -> Option<&'static str> {
    (rows <= ROWS[0]).then_some(LEAST)
}
pub(super) fn name(g: &Gate, tile: Tile) -> String {
    match tile {
        Tile::Gap => String::new(),
        Tile::Skill(Plan::Series(s)) => g.own_name(s),
        tile => g.face(tile).1.to_owned(),
    }
}
fn kind(tile: Tile) -> &'static str {
    match tile {
        Tile::Use(_) => "Item",
        Tile::Blood(_) => "Power",
        Tile::Skill(Plan::Pair(..) | Plan::Series(_) | Plan::Hail(_)) => "Custom move",
        Tile::Skill(Plan::Guard(_)) => "Defense",
        _ => "Move",
    }
}

/// One way to use a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: String,
    pub icon: &'static str,
    pub action: Action,
    pub off: Option<&'static str>,
    /// The one a plain press uses now.
    pub now: bool,
}
pub(super) fn has_variants(g: &Gate, tile: Tile) -> bool {
    match tile {
        Tile::Skill(Plan::Single(Attack::Strike | Attack::Shot | Attack::Throw)) => true,
        Tile::Skill(Plan::Guard(d)) => d != Defense::None,
        FLAME => g.campaign.has_dots(training::FLAMES) > 1,
        _ => false,
    }
}
const FLAME: Tile = Tile::Blood(vitae::Power::Art(discipline::Art::Flame));

/// The other ways to use a thing: where to aim, how to shoot, what to add to a
/// guard, how strong to cast. The rules say which of them are open.
pub fn variants(g: &Gate, tile: Tile) -> Vec<Variant> {
    let places = |how: Delivery| {
        let all = Location::ALL.into_iter().filter(|&l| l != Location::Body);
        all.map(move |l| Plan::Single(Attack::called(how, l, false)))
    };
    let plans: Vec<Plan> = match tile {
        Tile::Skill(Plan::Single(Attack::Strike)) => places(Delivery::Melee)
            .chain([Attack::Great, Attack::Bypass, Attack::Disarm].map(Plan::Single))
            .collect(),
        Tile::Skill(Plan::Single(Attack::Throw)) => places(Delivery::Throw).collect(),
        Tile::Skill(Plan::Single(Attack::Shot)) => match g.campaign.bag.gun() {
            Some(gun) => {
                let quick = [Fire::Burst, Fire::Auto, Fire::Strafe].map(|m| gun.shot(m));
                let quick = quick.into_iter().filter(|_| gun.profile().automatic);
                let aimed = gun.shot(Fire::Single).aimed().map(|a| places(a.0));
                (quick.map(Plan::Single))
                    .chain(aimed.into_iter().flatten())
                    .collect()
            }
            None => places(Delivery::Bow)
                .chain([Plan::Hail(2), Plan::Hail(3)])
                .chain([Attack::Suppress, Attack::Impale].map(Plan::Single))
                .collect(),
        },
        Tile::Skill(Plan::Guard(d)) if d != Defense::None => {
            [Attack::Strike, Attack::Riposte, Attack::Shot]
                .map(|k| Plan::Pair(d, k))
                .to_vec()
        }
        FLAME => return flames(g),
        _ => return vec![],
    };
    (plans.into_iter())
        .filter(|&p| maneuvers::entry(p).is_some())
        .map(|p| {
            let tile = Tile::Skill(p);
            let (_, _, icon, action) = g.face(tile);
            Variant {
                name: name(g, tile),
                icon,
                action,
                off: g.tile_reason(tile),
                now: matches!(action, Action::Select(k) if super::aimed(g) == Some(k)),
            }
        })
        .collect()
}
fn flames(g: &Gate) -> Vec<Variant> {
    let known = usize::from(g.campaign.has_dots(training::FLAMES));
    let now = g.casting_level(discipline::Art::Flame);
    let ranks = training::Study::levels(training::FLAMES);
    (ranks.iter().take(known).zip(1u8..))
        .map(|(rank, n)| Variant {
            name: (*rank).to_owned(),
            icon: discipline::Art::Flame.icon(),
            action: Action::FlameRank(n),
            off: None,
            now: n == now,
        })
        .collect()
}

/// The tooltip of a spot of the bar.
pub fn tip(g: &Gate, id: Id, long: bool) -> Option<Tip> {
    if g.units.is_empty() {
        return None;
    }
    let sight = g.bar_sight();
    let arranged = g.bar_arranged();
    let key = |bind, text: &str| {
        let cap = g.keys.name(bind);
        (!cap.is_empty()).then(|| Row::Key(cap, text.to_owned()))
    };
    let of = |title: String, rows: Vec<Option<Row>>| {
        Some(Tip {
            title,
            rows: rows.into_iter().flatten().collect(),
            ..Tip::default()
        })
    };
    let text = |t: &str| Some(Row::Text(t.to_owned()));
    let no = |why: Option<&str>| why.map(|w| Row::Reason(w.to_owned()));
    match id {
        Id::Bar(n) => thing(g, usize::from(n), long),
        LOCK if sight.locked => of(
            "Locked".into(),
            vec![
                text("Nothing can be moved by accident; new things can still be dropped in."),
                key(Bind::Lock, "Unlock"),
            ],
        ),
        LOCK => of(
            "Unlocked".into(),
            vec![
                text(
                    "Drag to arrange, drag out to remove, drag the red marks to share the columns.",
                ),
                key(Bind::Lock, "Lock"),
            ],
        ),
        PLUS => of(
            format!("Add a row ({} of {})", sight.rows, ROWS[1]),
            vec![
                match g.bar_waiting() {
                    0 => None,
                    1 => text("1 more thing is waiting in the next rows."),
                    n => text(&format!("{n} more things are waiting in the next rows.")),
                },
                no(plus_off(sight.rows)),
                key(Bind::AddRow, "Add a row"),
            ],
        ),
        MINUS => of(
            format!("Take a row away ({} of {})", sight.rows, ROWS[1]),
            vec![
                text("What stands in it comes back with the row."),
                no(minus_off(sight.rows)),
                key(Bind::LessRow, "Take a row away"),
            ],
        ),
        PLATE => {
            let c = g.campaign.bars.filter?;
            of(
                format!("Only what takes {}", c.label()),
                vec![text("Click to show the bar as it was.")],
            )
        }
        Id::Divider(_) if arranged => of(
            "Shared columns".into(),
            vec![
                text("Drag to give one part more columns and the other fewer."),
                no(sight.locked.then_some(hotbar::LOCKED)),
            ],
        ),
        id => {
            if let Some(n) = numbered(id, MORE, hotbar::CELLS) {
                let tile = g.bar_picture()[n];
                return has_variants(g, tile)
                    .then(|| of(name(g, tile), vec![text("More ways to use it.")]))?;
            }
            let n = numbered(id, TAB, LISTS.len())?;
            let what = [
                "Your own order. Only this one can be changed.",
                "All moves with a weapon or bare hands.",
                "All ways to defend yourself.",
                "All powers and special moves.",
                "Your custom moves and the common ones.",
                "Everything you carry that can be used.",
            ];
            of(
                TABS[LISTS[n].1].into(),
                vec![text(what[n]), key(Bind::CycleBar, "Next list")],
            )
        }
    }
}
/// The words of a thing come from where the old tooltips took them.
fn thing(g: &Gate, place: usize, long: bool) -> Option<Tip> {
    let tile = g.bar_picture().get(place).copied()?;
    if tile == Tile::Gap || g.units.is_empty() {
        return None;
    }
    let (_, _, icon, action) = g.face(tile);
    let mut old = canvas::Tooltip {
        source: [0; 4],
        title: String::new(),
        lines: g.hint(action),
        badge: None,
        accent: 0,
        more: None,
        peek: None,
    };
    g.finish_tip(action, &mut old, long);
    let off = g.tile_reason(tile);
    // The last line says what the right button does here.
    let ways = |line: &str| line.starts_with("Right-click");
    old.lines
        .retain(|line| Some(line.as_str()) != off && !ways(line));
    let mut rows = super::super::line::lines(&old.lines);
    // A kept row says what each of its steps brings, the name is above.
    if let Tile::Skill(Plan::Series(s)) = tile {
        rows = crate::gate::ui::windows::parts::character::moves::kept_rows(g, s);
    }
    // What cannot be done now only says why. The list of moves says what it is.
    if rows.is_empty()
        && let Tile::Skill(p) = tile
        && let Some(blurb) = g.plan_blurb(p)
    {
        rows.push(Row::Text(blurb.into()));
    }
    let costs = prices(g, tile);
    if !costs.is_empty() {
        rows.push(Row::Cost(costs));
    }
    rows.extend(off.map(|why| Row::Reason(why.to_owned())));
    let key = g.keys.place_key(place);
    if !key.is_empty() {
        rows.push(Row::Key(key, "Use".into()));
    }
    Some(Tip {
        icon: Some(icon),
        title: name(g, tile),
        kind: kind(tile).into(),
        rows,
        foot: if has_variants(g, tile) {
            "Right-click: more ways to use it.".into()
        } else {
            String::new()
        },
        ..Tip::default()
    })
}

/// The menu of the right button: title and rows.
pub fn menu(g: &Gate, id: Id) -> Option<(String, Vec<Line>)> {
    if g.units.is_empty() {
        return None;
    }
    let picture = g.bar_picture();
    if let Some(n) = numbered(id, MORE, hotbar::CELLS) {
        let tile = picture[n];
        let rows = ways(g, tile);
        return (!rows.is_empty()).then(|| (name(g, tile), rows));
    }
    let Id::Bar(place) = id else {
        return None;
    };
    let place = usize::from(place);
    let tile = *picture.get(place)?;
    let act = |edit| Does::Act(Action::Bar(edit));
    let because = |line: Line, why: Option<&str>| match why {
        Some(why) => line.off(why),
        None => line,
    };
    let arranged = g.bar_arranged();
    let locked = g.bar_sight().locked.then_some(hotbar::LOCKED);
    let undo = || {
        let mut line = Line::new("Undo the last change", act(Edit::Undo));
        line.key = g.keys.name(Bind::Undo);
        line.gap = true;
        because(line, g.own_bar().undo_reason(g.bar_sight()))
    };
    if tile == Tile::Gap {
        return arranged.then(|| (String::new(), vec![undo()]));
    }
    let mut first = Line::new("Use", act(Edit::Press(place)));
    first.strong = true;
    first.key = g.keys.place_key(place);
    let mut rows = vec![because(first, g.tile_reason(tile))];
    let ways = ways(g, tile);
    if !ways.is_empty() {
        rows.push(Line::more("Variants", ways));
    }
    if arranged {
        let to = (0..COLUMNS).filter(|&k| k != place).map(|k| {
            let key = g.keys.place_key(k);
            let there = picture[k];
            let mut line = Line::new(
                &format!("Place {}", k + 1),
                act(Edit::Put(Source::Place(place), k)),
            );
            line.key = key;
            if there != Tile::Gap {
                line.icon = Some(g.face(there).2);
            }
            line
        });
        let mut put = Line::more("Put on another place", to.collect());
        put.gap = true;
        rows.push(because(put, locked));
        rows.push(because(
            Line::new("Take off the bar", act(Edit::Clear(place))),
            locked,
        ));
    } else {
        let mut add = Line::new("Put on the bar", act(Edit::Add(tile)));
        add.gap = true;
        rows.push(because(add, g.own_bar().add_reason(tile, g.bar_sight())));
    }
    if place < COLUMNS {
        rows.push(Line::new(
            "Change the key",
            Does::Act(Action::Open(Panel::Keys)),
        ));
    }
    let page = match tile {
        Tile::Use(_) => 0,
        Tile::Blood(_) => 2,
        Tile::Skill(Plan::Guard(_)) => 4,
        _ => 3,
    };
    rows.push(Line::new(
        "Open its page",
        Does::Order(Order::Open(g.campaign.party.lead, Win::Character, page)),
    ));
    if arranged {
        rows.push(undo());
    }
    Some((name(g, tile), rows))
}
fn ways(g: &Gate, tile: Tile) -> Vec<Line> {
    if g.units.is_empty() {
        return vec![];
    }
    (variants(g, tile).into_iter())
        .map(|v| {
            let mut line = Line::new(&v.name, Does::Act(v.action));
            line.icon = Some(v.icon);
            line.strong = v.now;
            line.off = v.off.map(str::to_owned);
            line
        })
        .collect()
}
