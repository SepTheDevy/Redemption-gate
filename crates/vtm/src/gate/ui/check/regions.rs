//! Can every control be seen, reached and hit.
use super::{
    Finding,
    ink::{Ink, Zone, apart, holds, middle},
};
use crate::gate::{
    Action, Panel,
    canvas::{Box2, inside},
};

/// Smallest comfortable side of a control, in logical pixels.
const SIDE: i32 = 24;

/// Controls that may be smaller, each with its reason.
fn small(a: Action) -> Option<&'static str> {
    Some(match a {
        Action::Divider(_) => "a grip between two groups, as high as the bar",
        Action::LogRow(_) => "a line of text; the whole log opens larger",
        _ => return None,
    })
}
/// The round map has its buttons on the rim, where its square reaches below
/// them. They are drawn later and win. Its sides are read back from whole
/// pixels and may differ a little.
fn rim(z: &Zone) -> bool {
    z.action == Action::Open(Panel::Map) && z.rect[2].abs_diff(z.rect[3]) <= 2
}
/// Things in the world, which windows cover on purpose, and quiet areas.
fn backdrop(z: &Zone) -> bool {
    matches!(
        z.action,
        Action::Block | Action::Target(_) | Action::Site(_) | Action::Move(_)
    )
}
/// A companion standing in the world, who also has a portrait to click.
fn figure(z: &Zone, later: &[Zone]) -> bool {
    matches!(z.action, Action::Focus(_)) && later.iter().any(|o| o.action == z.action)
}
/// The controls above the last curtain. A box over the whole screen takes
/// every click that misses the open window.
fn open(mut zones: Vec<Zone>, ink: &Ink) -> Vec<Zone> {
    let curtain = |z: &Zone| holds(z.rect, [0, 0, ink.size.0, ink.size.1]);
    let first = zones.iter().rposition(curtain).map_or(0, |n| n + 1);
    zones.split_off(first)
}
pub(super) fn kind(a: Action) -> String {
    let s = format!("{a:?}");
    s.split_once('(').map_or(s.as_str(), |p| p.0).to_owned()
}

pub(super) fn audit(regions: &[(Box2, Action)], ink: &Ink) -> Vec<Finding> {
    let mut out = Vec::new();
    let zones = open(ink.live(regions), ink);
    let screen = [0, 0, ink.size.0, ink.size.1];
    for (n, z) in zones.iter().enumerate() {
        if backdrop(z) || figure(z, &zones[n + 1..]) {
            continue;
        }
        let name = kind(z.action);
        let mut tell = |what: &str| out.push(Finding(format!("{name} {what}")));
        let [_, _, w, h] = z.rect;
        if w <= 0 || h <= 0 {
            tell("has no size");
            continue;
        }
        if !holds(screen, z.rect) {
            tell("leaves the screen");
        }
        if small(z.action).is_none() && (w < SIDE || h < SIDE) {
            tell(&format!("is small, {w} x {h}"));
        }
        let at = middle(z.rect);
        let top = zones.iter().rev().find(|o| inside(o.rect, at));
        if inside(screen, at) && top.is_none_or(|t| t.action != z.action) {
            let by = top.map_or("nothing".into(), |t| kind(t.action));
            tell(&format!("is hidden below {by}"));
        } else if ink.buried(z).is_some() {
            tell("works through a card");
        }
        for o in &zones[n + 1..] {
            let crossing =
                !apart(z.rect, o.rect) && !holds(z.rect, o.rect) && !holds(o.rect, z.rect);
            if crossing && !rim(z) && !backdrop(o) && o.action != z.action {
                tell(&format!("overlaps {}", kind(o.action)));
            }
        }
    }
    out
}

#[test]
fn the_audit_sees_each_kind_of_fault() {
    use super::ink;
    let look = |zones: &[([i32; 4], Action)], card: Option<[i32; 4]>| {
        ink::sheet(400, 300);
        for &(r, a) in zones {
            ink::zone(r, a);
        }
        if let Some(r) = card {
            ink::card(r);
        }
        let found = audit(zones, &Ink::take());
        found.into_iter().map(|f| f.0).collect::<Vec<_>>()
    };
    let (a, b) = (Action::Save, Action::Load);
    assert!(look(&[([10, 10, 40, 24], a), ([10, 34, 40, 24], b)], None).is_empty());
    assert_eq!(
        look(&[([390, 10, 40, 24], a)], None),
        ["Save leaves the screen"]
    );
    assert_eq!(
        look(&[([10, 10, 40, 20], a)], None),
        ["Save is small, 40 x 20"]
    );
    assert_eq!(
        look(&[([10, 10, 40, 24], a), ([12, 12, 30, 30], b)], None),
        ["Save is hidden below Load", "Save overlaps Load"]
    );
    assert_eq!(
        look(&[([10, 10, 40, 24], a)], Some([0, 0, 90, 90])),
        ["Save works through a card"]
    );
}
