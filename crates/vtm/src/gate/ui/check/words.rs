//! Is every word whole, inside its frame and free of other words.
use super::{Finding, ink::Ink};
use crate::gate::Item;
use std::collections::BTreeMap;

type Names = fn(&str) -> bool;
/// Texts that may be shortened, by the window that shows them. The full text
/// appears when the cursor rests on them. Labels, titles and numbers of the
/// same windows must be whole.
const SHORTENED: &[(&str, Names)] = &[("loot", item), ("shop", item)];

fn item(text: &str) -> bool {
    Item::ALL.iter().any(|i| i.name() == text)
}

pub(super) fn audit(window: &str, ink: &Ink) -> Vec<Finding> {
    gather(each(window, ink))
}
pub(super) fn each(window: &str, ink: &Ink) -> Vec<Finding> {
    let mut all = ink.faults();
    let allowed = |text: &str| {
        let mut rows = SHORTENED.iter();
        rows.any(|(w, names)| window.starts_with(w) && names(text))
    };
    let cut = ink.short.iter().filter(|(whole, short)| whole != short);
    let cut = cut.filter(|(whole, _)| !allowed(whole));
    all.extend(cut.map(|(whole, _)| format!("\"{whole}\" is shortened")));
    all.sort();
    all.dedup();
    all.into_iter().map(Finding).collect()
}

/// One line for a fault that many texts share, so that the list of known
/// faults does not change with every new item.
fn gather(all: Vec<Finding>) -> Vec<Finding> {
    let kind = |s: &str| s.rsplit_once('"').map_or("", |p| p.1).to_owned();
    let mut count = BTreeMap::new();
    for Finding(s) in &all {
        *count.entry(kind(s)).or_insert(0) += 1;
    }
    let mut out = all;
    out.retain(|s| count[&kind(&s.0)] <= MANY);
    for (what, _) in count.iter().filter(|(_, n)| **n > MANY) {
        let what = if what.is_empty() {
            " over others"
        } else {
            what
        };
        out.push(Finding(format!("many texts:{what}")));
    }
    out
}
const MANY: usize = 3;

#[test]
fn the_recorder_sees_overlaps_edges_frames_and_covers() {
    use super::ink;
    let write = |s: &str, x: i32, y: i32| {
        ink::write(s, !0, 1);
        ink::letter([x as f32, y as f32, 40., 1.]);
        ink::wrote();
    };
    let faults = |paint: &dyn Fn()| {
        ink::sheet(200, 100);
        paint();
        Ink::take().faults()
    };
    assert!(
        faults(&|| {
            write("one", 10, 10);
            write("two", 60, 10);
        })
        .is_empty()
    );
    assert_eq!(
        faults(&|| {
            write("one", 10, 10);
            write("two", 40, 10);
        }),
        ["\"two\" over \"one\""]
    );
    assert_eq!(
        faults(&|| write("one", 165, 10)),
        ["\"one\" touches the screen edge"]
    );
    assert_eq!(
        faults(&|| {
            ink::frame([5, 5, 30, 30]);
            write("one", 10, 10);
        }),
        ["\"one\" leaves its frame"]
    );
    assert_eq!(
        faults(&|| {
            write("one", 10, 10);
            ink::fill([10, 5, 20, 20], !0);
        }),
        ["\"one\" is partly painted over"]
    );
    // A window laid over the text hides it without a fault.
    assert!(
        faults(&|| {
            write("one", 10, 10);
            ink::card([0, 0, 60, 25]);
            write("two", 5, 10);
        })
        .is_empty()
    );
}

#[test]
fn only_names_of_items_may_be_shortened_in_a_loot_window() {
    let judge = |window: &str, text: &str| {
        super::ink::sheet(200, 100);
        let mut ink = Ink::take();
        ink.short.push((text.into(), "...".into()));
        each(window, &ink).len()
    };
    let name = Item::ALL[0].name();
    assert_eq!(judge("loot last page", name), 0);
    assert_eq!(judge("loot", "Take all"), 1);
    assert_eq!(judge("armoury", name), 1);
}
