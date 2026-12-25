//! One number for every level the game can visit. A place of the chronicle keeps the number of its chapter. The stops
//! of the light tour that are not in the chronicle, Prague by day and the mines, follow from 200 in their order.
use super::{Campaign, chronicle, lighting, prague::Room};
use lighting::STOPS;

/// The number of the first stop of the light tour.
const STOP: u8 = 200;

/// A party that has just arrived at the place with this number.
pub(super) fn arrive(id: u8) -> Option<Campaign> {
    if let Some(stop) = id.checked_sub(STOP) {
        return STOPS.get(usize::from(stop)).map(|&p| lighting::visit(p));
    }
    let known = !chronicle::location(id).1.is_empty();
    known.then(|| Campaign::default().enter(Room::Place(id), 0))
}

/// The name of the level file at this number, in small letters and without its ending.
pub(super) fn map(id: u8) -> Option<String> {
    let level = arrive(id)?.scene().0.to_lowercase();
    Some(level.trim_end_matches(".nil").to_owned())
}

/// All numbers of a level file, the first of them its usual one. A number that brings no people of its own to the
/// level comes last.
pub(super) fn numbers(map: &str) -> Vec<u8> {
    let mut ids = all()
        .filter(|(_, m)| m.eq_ignore_ascii_case(map))
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    ids.sort_by_key(|&id| arrive(id).is_some_and(|c| c.scene().1.is_empty()));
    ids
}

/// The number of a place on a journey, or the usual one of its level.
pub(super) fn number(room: Room) -> Option<u8> {
    let own = |id: &u8| arrive(*id).is_some_and(|c| c.journey.room == room);
    (0..=u8::MAX).find(own).or_else(|| {
        let level = room.scene(1).0.to_lowercase();
        numbers(level.trim_end_matches(".nil")).first().copied()
    })
}

/// Every number with the level file it stands for.
pub(super) fn all() -> impl Iterator<Item = (u8, String)> {
    (0..=u8::MAX).filter_map(|id| map(id).map(|m| (id, m)))
}

/// The numbers in a list such as `12,40-46,200`, or all of them.
pub(super) fn list(text: &str) -> Result<Vec<u8>, String> {
    if text == "all" {
        return Ok(all().map(|(id, _)| id).collect());
    }
    let number = |s: &str| s.parse::<u8>().map_err(|_| format!("Unknown location {s}"));
    let mut out = Vec::new();
    for part in text.split(',') {
        if let Some((a, b)) = part.split_once('-') {
            // A range may have gaps, a single number has to exist.
            out.extend((number(a)?..=number(b)?).filter(|&id| map(id).is_some()));
        } else {
            let id = number(part)?;
            map(id).ok_or_else(|| format!("Unknown location {part}"))?;
            out.push(id);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_has_its_own_level() {
        let all = all().collect::<Vec<_>>();
        assert_eq!(all.len(), 115);
        assert_eq!(numbers("P1_UNIV"), [6, 66, 206]);
        assert_eq!(numbers("p1_sim3"), [214]);
        assert_eq!(numbers("p1_cnvt"), [201, 67]);
        assert_eq!(number(Room::Place(66)), Some(66));
        assert_eq!(number(Room::Inn), Some(205));
        // Old Town and the East Gate by night.
        assert_eq!(number(Room::Patrol), Some(12));
        assert_eq!(number(Room::NightGate), Some(11));
        assert_eq!(map(29).as_deref(), Some(chronicle::location(29).1));
        assert!(map(0).is_none() && map(199).is_none() && map(215).is_none());
        let levels = all
            .iter()
            .map(|(_, m)| m)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(levels.len(), 108);
    }

    #[test]
    fn a_list_of_numbers_can_hold_ranges() {
        assert_eq!(list("12,18-21,200").unwrap(), [12, 18, 20, 21, 200]);
        assert!(list("19").is_err() && list("12,").is_err() && list("5-x").is_err());
        assert_eq!(list("all").unwrap().len(), 115);
    }
}
