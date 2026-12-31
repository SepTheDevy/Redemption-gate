//! Where on the body a blow goes. Every part is a button of its own and says
//! its chance, so one click is enough. The panel of the game holds the marked
//! part, and whether the blow goes for a gap in the armour.
use super::*;
use crate::gate::{
    Kind as Creature, Location, Resident,
    ui::world::{Aim, Deed},
};

pub const PARTS: usize = Location::ALL.len();
/// The word of a part that has no cover while others have some.
pub const BARE: &str = "Bare";

/// The two lines below the parts, about the marked one.
pub struct Facts {
    pub name: &'static str,
    pub dice: String,
    pub damage: String,
    pub soak: String,
    /// What speaks against it, and whether the game refuses it.
    pub warn: Option<(String, bool)>,
    pub effect: String,
}

fn name(g: &Gate, i: usize, part: Location) -> &'static str {
    let beast = matches!(
        g.units[i].kind,
        Creature::Rat | Creature::Leader | Creature::Resident(Resident::Hellhound)
    );
    match part {
        Location::Arm if beast => "Foreleg",
        Location::Hand if beast => "Paw",
        Location::Leg if beast => "Hind leg",
        _ => part.label(),
    }
}
/// What the pointer would say about the blow at this part.
fn aim(g: &Gate, n: usize) -> Option<&Aim> {
    g.hud.world.called.as_ref()?.part(n)
}
fn refused(g: &Gate, n: usize) -> Option<String> {
    let aim = aim(g, n)?;
    if aim.deed == Deed::Walk && aim.toward.is_none() {
        return Some("Not in sight. Walk up first.".into());
    }
    aim.reason().map(|why| plain(&g.brief(why)))
}
/// One short line beside the name.
fn head(g: &Gate, k: Attack, n: usize) -> String {
    let moves = aim(g, n).is_some_and(|a| a.walk.is_some());
    if let Some(s) = k.fire() {
        let bag = &g.campaign.bag;
        let (loaded, spare) = (bag.load(s.gun).total(), bag.count(s.gun.ammo()));
        format!("{loaded} loaded, {spare} spare.")
    } else if g.phase == Phase::Explore && g.rules.sneaking {
        "Ambush.".into()
    } else if moves {
        "Moves up first.".into()
    } else {
        "Click a part to strike.".into()
    }
}

pub(super) fn view(g: &Gate, i: usize, k: Attack) -> Option<ChoiceView> {
    let (mode, sel, by) = k.aimed()?;
    g.units.get(i)?;
    let mut v = ChoiceView::new(g, Kind::Aim).of(g, i);
    // Another foe is another question.
    v.of.3 = i;
    let back = Row::new("", "Back", Action::Close);
    if k.spray() {
        let friend = g.sweep_targets(i, k).into_iter().any(|j| j < g.team());
        let word = if friend { "Fire anyway" } else { "Fire" };
        let mut fire = Row::new("", word, Action::ConfirmAttack);
        fire.on = true;
        fire.off = refused(g, 0);
        v.rows = vec![fire, back];
        v.head = head(g, k, 0);
        return Some(v);
    }
    let victim = g.profile(i);
    let armoured = Location::ALL
        .into_iter()
        .any(|p| p.armor_rating(victim) > 0);
    for (n, part) in Location::ALL.into_iter().enumerate() {
        let armour = part.armor_rating(victim);
        let at = Attack::called(mode, part, by && armour > 0);
        let mut row = Row::new("", name(g, i, part), Action::Against(i, at));
        row.on = part == sel;
        row.chance = aim(g, n).and_then(|a| a.chance).map(percent);
        row.off = refused(g, n);
        if armoured {
            row.note = match armour {
                0 => BARE.into(),
                _ if at.bypass() => "Gap".into(),
                n if victim.bone_plates => format!("Plates {n}"),
                n => format!("Armour {n}"),
            };
        }
        if row.on {
            v.head = head(g, at, n);
        }
        v.rows.push(row);
    }
    if armoured {
        let act = Action::AimPart(Attack::called(mode, sel, !by));
        let mut gap = Row::new("", "Bypass armour, +2 difficulty", act);
        gap.on = by;
        v.rows.push(gap);
    }
    v.rows.push(back);
    Some(v)
}

pub fn facts(g: &Gate) -> Option<Facts> {
    let Panel::Targeting(i, k, _) = g.panel else {
        return None;
    };
    let (mode, part, by) = k.aimed()?;
    g.units.get(i)?;
    let victim = g.profile(i);
    let (k, n) = if k.spray() {
        (k, 0)
    } else {
        let gap = by && part.armor_rating(victim) > 0;
        let n = Location::ALL.iter().position(|&p| p == part)?;
        (Attack::called(mode, part, gap), n)
    };
    let f = g.attack_profile(k, i);
    let braced = g.struck(i, k, Default::default());
    let soak = match (k.soak_pool(f, braced), dice::sure_soak(k, braced)) {
        (0, 0) => "none".into(),
        (0, sure) => format!("{sure} sure"),
        (n, 0) => format!("{n} dice"),
        (n, sure) => format!("{n} dice and {sure} sure"),
    };
    let (dice, at) = (f.attack_pool(k), k.difficulty(f, victim));
    let kind = k.enchanted_damage(f, victim, 1).label();
    let (name, effect) = match k.fire().filter(|_| k.spray()) {
        Some(s) => (s.label(), spread(g, i, k)),
        None => (name(g, i, part), effect(part, victim.vampire).into()),
    };
    // A sweep still rolls: its successes are shared between everybody there.
    let still = victim.mods.immobile && !k.strafing();
    Some(Facts {
        name,
        dice: if still {
            "always hits, no roll".into()
        } else {
            format!("{dice} dice at difficulty {at}")
        },
        damage: match dice::hit_dice(k, f, victim) {
            (0, 0) => "none".into(),
            (0, sure) => format!("{sure} {kind}, no roll"),
            (n, 0) => format!("{n} dice {kind}"),
            (n, sure) => format!("{n} dice and {sure} sure {kind}"),
        },
        soak,
        warn: warn(g, i, k, n),
        effect,
    })
}
fn warn(g: &Gate, i: usize, k: Attack, n: usize) -> Option<(String, bool)> {
    if let Some(why) = refused(g, n) {
        return Some((why, true));
    }
    let friend = |j: &usize| k.strafing() && *j < g.team();
    if let Some(j) = g.sweep_targets(i, k).into_iter().find(friend) {
        let name = g.units[j].name();
        return Some((format!("{name} stands in the line of fire."), false));
    }
    let said = aim(g, n).and_then(|a| a.warn.first().cloned());
    let note = || g.guard_note(HERO, i, k).map(String::from);
    said.or_else(note).map(|text| (text, false))
}
/// Whom a burst hits that is not aimed at a part.
fn spread(g: &Gate, i: usize, k: Attack) -> String {
    let all = g.sweep_targets(i, k);
    if !k.strafing() {
        return "Full auto cannot pick a part of the body.".into();
    }
    match all.as_slice() {
        [_] => "Half the successes against a lone target.".into(),
        all => format!("Shares its successes between {} within 3 m.", all.len()),
    }
}
/// What a hit there does beside its damage.
fn effect(part: Location, vampire: bool) -> &'static str {
    match part {
        Location::Body => "The easiest part to hit.",
        Location::Arm | Location::Hand => "A wound here hinders the use of weapons.",
        Location::Leg => "A wound here hinders dodging.",
        Location::Eye => "A hit can blind.",
        Location::Heart if vampire => "A hit alone does not stake the heart.",
        Location::Head | Location::Heart => "A hit here does extra damage.",
    }
}

/// The part that is marked now, for the panel of the game.
pub fn marked(v: &ChoiceView, s: &Shared) -> Option<Location> {
    let own = v.kind == Kind::Aim && v.rows.len() > 2 && s.choice.of == Some(v.of);
    own.then(|| Location::ALL.get(s.choice.hot?).copied())?
}
/// The keys this question keeps for itself. Nobody ends a turn by accident
/// while a place is chosen.
pub fn owns(key: Dik) -> bool {
    let arrows = matches!(key, Dik::UP | Dik::DOWN | Dik::LEFT | Dik::RIGHT);
    arrows
        || matches!(
            key,
            Dik(2..=11) | Dik::RETURN | Dik::NUMPADENTER | Dik::SPACE | Dik::G
        )
}
pub(super) fn press(v: &ChoiceView, s: &mut Shared, key: Dik) -> Option<Does> {
    let parts = v.rows.len() > 2;
    match key {
        Dik(n @ 2..=8) if parts => take(v, s, usize::from(n - 2)),
        Dik::RETURN | Dik::NUMPADENTER => take(v, s, v.hot?),
        Dik::ESCAPE => Some(Does::Act(Action::Close)),
        Dik::G => {
            let gap = v.rows.get(PARTS).map(|r| r.act);
            gap.filter(|a| matches!(a, Action::AimPart(_)))
                .map(Does::Act)
        }
        Dik::LEFT | Dik::UP | Dik::RIGHT | Dik::DOWN if parts => {
            let at = v.hot.unwrap_or(0).min(PARTS - 1);
            let by = if matches!(key, Dik::LEFT | Dik::UP) {
                PARTS - 1
            } else {
                1
            };
            remember(v, s).hot = Some((at + by) % PARTS);
            None
        }
        _ => None,
    }
}
/// The parts say it all in the lines below them. Only a refused one and the
/// switch have more to tell.
pub(super) fn tip(g: &Gate, v: &ChoiceView, id: Id) -> Option<Tip> {
    let (n, r) = v.rows.iter().enumerate().find(|(n, _)| row(*n) == id)?;
    if let Some(why) = &r.off {
        return Some(Tip {
            title: r.name.to_string(),
            rows: vec![Say::Reason(why.clone())],
            ..Tip::default()
        });
    }
    if n != PARTS || !matches!(r.act, Action::AimPart(_)) {
        return None;
    }
    let Panel::Targeting(i, k, _) = g.panel else {
        return None;
    };
    let (mode, part, _) = k.aimed()?;
    let (k, victim) = (Attack::called(mode, part, false), g.profile(i));
    let armour = k.armor_rating(victim);
    let text = if armour == 0 {
        "No armour covers this part."
    } else if k.piercing(g.attack_profile(k, i)) >= armour {
        "This weapon already pierces the armour there."
    } else {
        "Goes for a gap in the armour, which then soaks nothing."
    };
    Some(Tip {
        title: "Bypass armour".into(),
        rows: vec![Say::Text(text.into())],
        foot: "G".into(),
        ..Tip::default()
    })
}
