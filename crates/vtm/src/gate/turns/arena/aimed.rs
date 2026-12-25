//! What the pointer promises against what the press does, in installed rooms.
use super::rooms::{ENCOUNTERS, Stage, frame};
use super::*;
use crate::gate::ui::world::proof::{Outcome, Pick, prove};
use std::collections::BTreeMap;

const PLACES: usize = 200;
const DT: u32 = 16;
/// Asked in one turn before the turn is handed on.
const ASKED: usize = 6;

/// Runs until the hero may choose again. False when the fight is over.
fn next_turn(g: &mut Gate, h: &Handle) -> bool {
    for _ in 0..20_000 {
        match g.phase {
            Phase::Defeat | Phase::Explore => return false,
            Phase::Player if g.pending.is_none() && g.walk.is_none() => return true,
            Phase::React => g.enemy_swing(h),
            _ => {}
        }
        frame(g, h, DT);
    }
    false
}

/// `VTM_ENCOUNTER` chooses the group, as for the other fights of the arena.
#[test]
#[ignore = "uses the local game archives"]
fn two_hundred_places_do_what_they_promise() {
    let id = std::env::var("VTM_ENCOUNTER").unwrap_or_else(|_| "convent".into());
    let encounter = ENCOUNTERS
        .iter()
        .find(|e| e.id == id)
        .expect("an encounter");
    let mut stage = Stage::open(encounter);
    let mut pick = Pick(7);
    let mut seen = BTreeMap::<Outcome, usize>::new();
    let mut said = BTreeMap::<String, usize>::new();
    let (mut places, mut seed) = (0, 0);
    while places < PLACES {
        seed += 1;
        assert!(seed < 200, "{places} places only. {seen:?}");
        let (mut g, h) = stage.begin(seed);
        while places < PLACES && next_turn(&mut g, &h) {
            for _ in 0..ASKED {
                // A spent turn refuses everything. One look at it now and then is enough.
                let spent = g.hero().acted || g.remaining < METRE;
                if g.phase != Phase::Player
                    || !g.ready()
                    || places == PLACES
                    || spent && pick.below(4) > 0
                {
                    break;
                }
                g.hud.views.visible = (0..g.units.len())
                    .map(|i| g.party_sees(&h, &g.units[i]))
                    .collect();
                let place = pick.place(&g);
                let end = prove(&mut g, &h, place, &mut |g| frame(g, &h, DT));
                *seen.entry(end).or_default() += 1;
                if end == Outcome::Refused {
                    *said.entry(g.note.clone()).or_default() += 1;
                }
                places += 1;
                if !next_turn(&mut g, &h) {
                    break;
                }
            }
            if g.phase == Phase::Player {
                g.end_turn();
            }
        }
    }
    println!("{id}: {places} places in {seed} fights, {seen:?}");
    println!("{said:#?}");
    assert!(seen.contains_key(&Outcome::Refused));
    assert!(seen.contains_key(&Outcome::Struck) || seen.contains_key(&Outcome::WalkedAndStruck));
}
