//! Every number the fight uses is the sum of the parts written down for it.
use super::*;

fn told(name: &str, book: &[Part], n: impl Into<f64>) {
    let sum: f64 = book.iter().map(|p| f64::from(p.n)).sum();
    let n = n.into();
    assert!((sum - n).abs() < 1e-3, "{name}: {book:?} is not {n}");
    for p in book {
        assert!(p.n != 0. && !p.name.trim().is_empty(), "{name}: {p:?}");
        assert!(p.name.chars().count() <= 40, "{name}: {p:?}");
    }
}

#[test]
fn the_parts_of_every_number_add_up_to_it() {
    let mut d = sample::Dice(7);
    let all = sample::attacks();
    let mut book = Vec::new();
    macro_rules! same {
        ($name:literal, $call:expr, $plain:expr) => {{
            book.clear();
            let told_as = $call(&mut book);
            assert_eq!(told_as, $plain, $name);
            told($name, &book, told_as);
        }};
    }
    for _ in 0..6000 {
        let (a, v) = (sample::fighter(&mut d), sample::fighter(&mut d));
        let (k, n) = (d.pick(&all), d.upto(4));
        let def = match d.upto(3) {
            0 => Defense::None,
            1 => Defense::Parry(n),
            2 => Defense::Dodge(n),
            _ => Defense::Block(n),
        };
        same!("attack", |l| a.attack_pool_in(k, l), a.attack_pool(k));
        same!("guard", |l| v.defense_pool_in(def, l), v.defense_pool(def));
        same!("hit", |l| k.difficulty_in(a, v, l), k.difficulty(a, v));
        same!(
            "guard difficulty",
            |l| v.defense_difficulty_in(def, k, l),
            v.defense_difficulty(def, k)
        );
        same!("rated", |l| k.rated_damage_in(a, l), k.rated_damage(a));
        same!("base", |l| k.base_damage_in(a, l), k.base_damage(a));
        same!("damage", |l| k.damage_pool_in(a, n, l), k.damage_pool(a, n));
        for kind in [Damage::Bashing, Damage::Lethal, Damage::Aggravated] {
            same!(
                "soak",
                |l| v.soak_in(kind, n, false, l),
                v.soak(kind, n, false)
            );
            same!(
                "soak against",
                |l| k.soak_as_in(a, v, kind, l),
                k.soak_as(a, v, kind)
            );
        }
        same!("movement", |l| v.movement_in(l), v.movement());
        book.clear();
        let start = v.initiative_in(n + 1, &mut book);
        assert_eq!(start, v.initiative(n + 1));
        told("initiative", &book, f64::from(start.0));
    }
}

#[test]
fn a_cause_is_worth_exactly_what_it_added_to_the_rules() {
    for &c in Cause::ALL {
        if matches!(c.field(), Field::Dexterity | Field::Damage) {
            let mut f = KNIGHT;
            f.shift(c, 2);
            assert_eq!(f.mods.causes.get(c), 2, "{c:?}");
        } else {
            let mut m = KNIGHT.mods;
            m.add(c, 2);
            assert_eq!(m.causes.get(c), 2, "{c:?}");
            m.undo(c, 2);
            let left = (
                m.attack_bonus,
                m.attack_penalty,
                m.difficulty,
                m.causes.get(c),
            );
            assert_eq!(left, (0, 0, 0, 0), "{c:?}");
        }
        assert!(!c.label().is_empty() && c.label().chars().count() <= 40);
    }
}
