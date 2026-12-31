//! Read-only combat previews and the corresponding record of a resolved roll.
//! Profiles, dice pools, target numbers and odds all come from the combat engine.
use super::{turns::Maneuver, *};
use vtm_game::rpg::dark_ages::Damage;

pub(super) const BULLET_DODGE: &str =
    "Against bullets you end behind cover or prone. Prone you cannot defend again.";

pub(super) fn initiative_log(
    name: &str,
    f: Fighter,
    die: u8,
    score: i16,
    spear: bool,
    slow: bool,
) -> String {
    let (_, rating) = f.initiative(die);
    let kit = f.mods.kit.value(vtm_game::rpg::dark_ages::Edge::Quick);
    format!(
        "{name}   Initiative {score} = d10 [{die}] + rating {rating} (Dex {} + Wits {} + Celerity {}) - {} wounds - {} armour{}{}{}",
        f.dex,
        f.wits,
        f.celerity,
        f.penalty(),
        f.armor_penalty(),
        if kit == 0 {
            String::new()
        } else {
            format!(" {kit:+} gear")
        },
        if spear { " - 2 reach" } else { "" },
        if slow { " - 2 knockdown" } else { "" }
    )
}

fn modifier(line: &mut String, amount: u8, sign: char, source: &str) {
    if amount > 0 {
        line.push_str(&format!(" {sign}{amount} {source}"));
    }
}

fn pool_modifiers(line: &mut String, f: Fighter, dex: bool) {
    if dex {
        modifier(line, f.celerity, '+', "Celerity");
        modifier(line, f.armor_penalty(), '-', "armour");
    }
    modifier(line, f.penalty(), '-', "wounds");
    modifier(line, f.step_cost(), '-', "multiple");
    if f.mods.ignore_pain {
        line.push_str(" (pain ignored)");
    }
}

pub(super) fn pool(f: Fighter, mut traits: String, dex: bool) -> String {
    pool_modifiers(&mut traits, f, dex);
    traits
}

pub(super) fn athletic(f: Fighter) -> String {
    pool(
        f,
        format!("Dexterity {} + Athletics {}", f.dex, f.athletics),
        true,
    )
}

fn attack_traits(k: Attack, f: Fighter) -> String {
    if f.track == HealthTrack::Vozhd && k.uses_strength() {
        let mut line = format!("Vozhd cap / Dexterity {} + Brawl {}", f.dex, f.brawl);
        pool_modifiers(&mut line, f, false);
        return line;
    }
    let (attr, dots, ability, skill, bonus) = k.traits(f);
    let split = k.fire().is_some() && f.mods.shots > 1;
    let mut line = format!("{attr} {dots} + {ability} {skill}");
    if k.uses_strength() {
        modifier(
            &mut line,
            f.potence - f.automatic_strength(),
            '+',
            "Potence",
        );
    }
    if !split {
        modifier(&mut line, bonus, '+', k.label());
    }
    // The foe can get up before the next attack, so that part has its own name.
    let mut upright = f;
    upright.mods.kit.enemy_prone = false;
    let gear = upright.attack_gear(k);
    for (dice, source) in [(gear, "gear"), (f.attack_gear(k) - gear, "vs prone")] {
        modifier(
            &mut line,
            dice.unsigned_abs(),
            if dice < 0 { '-' } else { '+' },
            source,
        );
    }
    if split {
        // The shots divide only what stands before this. The rest counts in full.
        modifier(&mut line, f.celerity, '+', "Celerity");
        line.push_str(&format!(
            " shared between {} shots ({} each)",
            f.mods.shots,
            f.shot_share(k)
        ));
        modifier(&mut line, bonus, '+', k.label());
        pool_modifiers(&mut line, Fighter { celerity: 0, ..f }, true);
        return line;
    }
    pool_modifiers(&mut line, f, attr == "Dexterity");
    line
}

pub(super) fn defense_traits(d: Defense, f: Fighter) -> String {
    let (ability, dots, prior) = match d {
        Defense::Parry(n) => ("Melee", f.skill, n),
        Defense::Dodge(n) => ("Athletics", f.athletics, n),
        Defense::Block(n) => ("Brawl", f.brawl, n),
        Defense::None => return Step::Guard(d).label().into(),
    };
    let mut line = format!("Dexterity {} + {ability} {dots}", f.dex);
    modifier(&mut line, f.mods.charm.guard_dice, '+', "technique");
    let gear = f.defense_gear(d);
    modifier(
        &mut line,
        gear.unsigned_abs(),
        if gear < 0 { '-' } else { '+' },
        "gear",
    );
    pool_modifiers(&mut line, f, true);
    // Wounds and armour cannot take more dice than there are. A technique
    // comes on top of whatever is left.
    let own = (f.dex + dots + f.celerity).saturating_add_signed(gear);
    let (step, earlier) = f.steadied(d);
    let lost = f.penalty() + f.step_cost() - step + f.armor_penalty();
    if f.mods.charm.guard_dice > 0 {
        modifier(&mut line, lost.saturating_sub(own), '+', "minimum");
    }
    modifier(&mut line, prior, '-', "prior defenses");
    modifier(&mut line, step + earlier, '+', Item::Sentinel.name());
    line
}

fn damage_source(k: Attack, f: Fighter) -> String {
    let mut plain = f;
    plain.mods.kit = Default::default();
    let base = k.rated_damage(plain);
    let extra_gear = k.rated_damage(f).saturating_sub(base);
    if k.launcher() {
        return format!("{} {base}", k.label());
    }
    if k == Attack::Water {
        return format!("Holy water {base}");
    }
    let (normal, extra) = if let Some((delivery, zone, _)) = k.aimed() {
        (
            Attack::called(delivery, Location::Body, false).rated_damage(plain),
            zone.label(),
        )
    } else if matches!(k, Attack::Great | Attack::Disarm | Attack::Riposte)
        || k == Attack::Sweep && matches!(f.weapon, Weapon::Staff | Weapon::Spear)
    {
        (f.damage, k.label())
    } else if k.bow() {
        (base, k.label())
    } else {
        (f.strength, k.label())
    };
    let mut line = if let Some(s) = k.fire() {
        format!("{} {normal}", s.gun.item().name())
    } else if k.bow() {
        if f.weapon == Weapon::Crossbow {
            format!("Crossbow {normal}")
        } else if f.weapon == Weapon::Longbow {
            format!("Longbow {normal}")
        } else {
            format!("Shortbow {normal}")
        }
    } else {
        let mut line = format!("Strength {}", f.strength);
        modifier(
            &mut line,
            normal.saturating_sub(f.strength),
            '+',
            &format!("{:?}", f.weapon),
        );
        line
    };
    modifier(&mut line, base.saturating_sub(normal), '+', extra);
    modifier(&mut line, extra_gear, '+', "gear");
    modifier(
        &mut line,
        (k.base_damage(f) - k.rated_damage(f)).saturating_sub(f.automatic_strength()),
        '+',
        "Potence",
    );
    line
}

/// Successes that a paid Endurance adds to the soak without a roll.
pub(super) fn sure_soak(k: Attack, v: Fighter) -> u8 {
    let soaks = !matches!(
        k,
        Attack::Jet | Attack::Water | Attack::Hold | Attack::Disarm | Attack::Feed(_)
    );
    if v.mods.active_fortitude && soaks {
        v.fortitude
    } else {
        0
    }
}

// Isolate the actual contribution from armour and Stamina. This also handles
// piercing, bypass, mortal lethal wounds and attacks that permit no soak.
pub(super) fn soak_source(k: Attack, a: Fighter, v: Fighter) -> String {
    soak_breakdown(k, a, v, k.enchanted_damage(a, v, 0))
}
/// Does the blow go past armour that is worn there? Hairline and the weapon's
/// own way in only count where it does not pierce everything anyway.
pub(super) fn bypassed(k: Attack, a: Fighter, v: Fighter) -> bool {
    let rating = k.armor_rating(v);
    let way_in = a.mods.charm.bypass || a.mods.relic.bypass;
    rating > 0 && (k.bypass() || way_in && rating > k.piercing(a))
}
pub(super) fn soak_breakdown(k: Attack, a: Fighter, v: Fighter, damage: Damage) -> String {
    if k == Attack::Water {
        return "Holy water cannot be soaked".into();
    }
    if k == Attack::Jet {
        return format!("Fortitude {}   /   Fire", v.fortitude);
    }
    let count = |victim| k.soak_as(a, victim, damage);
    let pool = count(v);
    let armour = pool.saturating_sub(count(Fighter {
        armor: 0,
        helmet: false,
        ..v
    }));
    let stamina = pool.saturating_sub(count(Fighter { stamina: 0, ..v }));
    let gear = if k.hits_helmet() {
        "helmet"
    } else if v.bone_plates {
        "plates"
    } else {
        "armour"
    };
    let rating = k.armor_rating(v);
    let mut plain = v;
    plain.mods.kit = Default::default();
    let ward = pool.saturating_sub(count(plain));
    let mut line = format!("Stamina {stamina} + {gear} {}", armour.saturating_sub(ward));
    modifier(&mut line, ward, '+', "ward");
    if bypassed(k, a, v) {
        line.push_str(&format!(" (rating {rating}, bypassed)"));
    } else if rating == 0 && (v.helmet || v.armor > 0) {
        line.push_str(" (uncovered)");
    } else if k.piercing(a) > 0 {
        line.push_str(&format!(" (rating {rating}, piercing {})", k.piercing(a)));
    }
    if k.soak_difficulty(v) == 5 {
        line.push_str("   /   Serpent’s Flesh");
    }
    modifier(&mut line, v.innate_soak, '+', "innate");
    modifier(
        &mut line,
        v.fortitude,
        '+',
        if v.mods.active_fortitude {
            "automatic Fortitude"
        } else {
            "Fortitude"
        },
    );
    line
}

pub(super) fn action(roll: &Roll, difficulty: u8) -> String {
    faces(roll, difficulty, false, false)
}

fn faces(roll: &Roll, difficulty: u8, willpower: bool, specialty: bool) -> String {
    let n = roll.dice.len().saturating_sub(usize::from(roll.extra_dice));
    let rolled = roll.faces();
    let (base, extra) = rolled.split_at(n);
    let bonus = if extra.is_empty() {
        String::new()
    } else {
        format!(" +{} extra [{extra}]", extra.len())
    };
    let bonus = if roll.potence > 0 {
        format!("{bonus} +{} automatic Potence", roll.potence)
    } else {
        bonus
    };
    let ones = roll.dice.iter().filter(|&&d| d == 1).count();
    let cancellation = match (ones, roll.cancelled) {
        (0, _) => String::new(),
        (_, 0) => " (no successes to cancel)".into(),
        (1, 1) => " (1 cancels one success)".into(),
        (_, 1) => format!(" ({ones} ones cancel one success)"),
        (_, n) => format!(" ({ones} ones cancel {n} successes)"),
    };
    format!(
        "{n}d10 [{base}]{bonus} vs {difficulty}{}{} = {}{}{cancellation}",
        if specialty { " (tens x2)" } else { "" },
        if willpower || roll.willpower {
            " +1 Willpower"
        } else {
            ""
        },
        roll.successes,
        if roll.botch { " botch" } else { "" }
    )
}

/// Keep the same name on the model, response strip, tooltip and roll.
pub(super) fn attack_name(kind: Attack, weapon: Weapon) -> &'static str {
    match (kind, weapon) {
        (Attack::Strike, Weapon::Bite) => "Fangs",
        (Attack::Strike, Weapon::Talons) => "Talons",
        (Attack::Strike, Weapon::Feral) => "Feral claws",
        _ => kind.label(),
    }
}

pub(super) fn attack_source(kind: Attack, attacker: Fighter) -> String {
    let mut source = attack_traits(kind, attacker);
    modifier(&mut source, attacker.mods.attack_bonus, '+', "bonus");
    modifier(&mut source, attacker.mods.attack_penalty, '-', "penalty");
    source
}
pub(super) fn difficulty_source(kind: Attack, attacker: Fighter, defender: Fighter) -> String {
    let mut factors = attack_difficulty(kind, attacker, defender);
    difficulty_modifiers(&mut factors, attacker);
    modifier(&mut factors, attacker.mods.difficulty, '+', "conditions");
    factors
}
pub(super) fn damage_terms(k: Attack, a: Fighter, v: Fighter, net: u8) -> String {
    let source = damage_source(k, a);
    let mut bonus = if matches!(k, Attack::Jet | Attack::Crush | Attack::Grenade) || v.mods.immobile
    {
        String::new()
    } else if (k.fire().is_some() || k.launcher()) && !k.strafing() {
        format!(" +{} extra", net.saturating_sub(1))
    } else {
        format!(" +{net} net")
    };
    damage_changes(&mut bonus, k, a);
    format!("{source}{bonus}")
}
/// Wounds and gifts change the damage dice whatever the roll to hit was.
fn damage_changes(line: &mut String, k: Attack, f: Fighter) {
    modifier(line, k.damage_penalty(f), '-', "wounds");
    modifier(line, f.mods.charm.damage, '+', "Whetstone");
    if let Some((source, n)) = f.mods.relic.damage {
        modifier(line, n, '+', source);
    }
}
/// How the roll to hit adds damage dice, read from the engine itself. The first
/// success of a single shot only hits. Fire, a crush and a blast gain nothing.
fn damage_gain(k: Attack) -> &'static str {
    let dice = |net| k.damage_pool(RAT, net);
    if dice(1) > dice(0) {
        " + net successes"
    } else if dice(2) > dice(0) {
        " + extra successes beyond the first"
    } else {
        ""
    }
}
/// Everything that joins the base damage dice of a hit.
pub(super) fn damage_extras(k: Attack, f: Fighter) -> String {
    let mut line = damage_gain(k).to_owned();
    damage_changes(&mut line, k, f);
    line
}
/// The damage dice of a hit that beats the defense by one success, and the
/// wounds beside them that need no die. Nothing is rolled against somebody who
/// cannot move: every die counts, and no success is left over to add one.
pub(super) fn hit_dice(k: Attack, f: Fighter, v: Fighter) -> (u8, u8) {
    if k == Attack::Jet {
        return (0, 1);
    }
    if v.mods.immobile {
        return (0, k.damage_pool(f, 0));
    }
    let sure = k.automatic_damage(f, 1);
    (k.damage_pool(f, 1) - sure, sure)
}
/// The damage of a hit that beats the defense by one success.
pub(super) fn one_hit(k: Attack, f: Fighter, v: Fighter) -> String {
    let damage = k.enchanted_damage(f, v, 1).label();
    match hit_dice(k, f, v) {
        (0, sure) => format!("{sure} {damage}, no roll"),
        (n, 0) => format!("{n}d {damage}"),
        (n, sure) => format!("{n}d + {sure} guaranteed {damage}"),
    }
}
/// A ward that is ready takes its share of the wound after the soak roll.
pub(super) fn ward_note(v: Fighter) -> Option<String> {
    let n = v.mods.charm.ward;
    (n > 0).then(|| format!("Ward   /   stops up to {n} after soak"))
}
/// Both fighters are snapshots from just before impact. Armour can break and
/// the victim can change when a parry beats an unarmed attack.
pub(super) fn strike_log(
    name: &str,
    kind: Attack,
    defense: Defense,
    attacker: Fighter,
    defender: Fighter,
    s: &Strike,
) -> Vec<String> {
    let attack = if kind.strafing() {
        format!("{} allocated", s.attack.successes)
    } else if s.attack.dice.is_empty() {
        if s.connected {
            "Automatic hit"
        } else {
            "No attack roll"
        }
        .into()
    } else {
        let source = attack_source(kind, attacker);
        format!(
            "{}   /   {source}",
            faces(&s.attack, s.difficulty, attacker.mods.willpower, false)
        )
    };
    let mut lines = vec![format!(
        "{name}   {}   {attack}",
        attack_name(kind, attacker.weapon)
    )];
    if !s.attack.dice.is_empty() && s.difficulty != 6 {
        let factors = difficulty_source(kind, attacker, defender);
        lines.push(factors);
    }
    if !s.defense.dice.is_empty() {
        lines.push(format!(
            "{}   {}   /   {}",
            Step::Guard(defense).label(),
            faces(
                &s.defense,
                s.defense_difficulty,
                defender.mods.willpower,
                !defender.mods.exploding && defender.defense_specialty(defense)
            ),
            defense_traits(defense, defender)
        ));
    }
    if !s.connected {
        return lines;
    }
    let (k, a, v) = if s.counter {
        (Attack::Strike, defender.parry_weapon(), attacker)
    } else {
        (kind, attacker, defender)
    };
    if matches!(k, Attack::Hold | Attack::Feed(_)) || k.drives(a) {
        lines.push(format!("{}   /   no damage roll", k.label()));
        return lines;
    }
    if k == Attack::Jet {
        lines.push(format!(
            "Fire / 1 {} / Fortitude {} / {} lost",
            s.damage_type.label(),
            if s.soak.dice.is_empty() {
                "0".into()
            } else {
                faces(&s.soak, 5, false, false)
            },
            s.lost
        ));
        return lines;
    }
    let damage = if v.mods.immobile {
        format!("{} automatic successes", s.damage.successes)
    } else if s.damage.dice.is_empty() {
        "0 dice = 0".into()
    } else {
        faces(&s.damage, 6, false, false)
    };
    let net = s.attack.successes.abs_diff(s.defense.successes);
    let source = damage_terms(k, a, v, net);
    let label = if s.counter {
        "Counter damage"
    } else {
        "Damage"
    };
    lines.push(format!("{label}   {damage}   /   {source}"));
    if k == Attack::Disarm {
        let landed = match s.disarmed {
            0 => "weapon kept",
            _ => "weapon lost",
        };
        lines.push(format!(
            "Disarm   {} successes vs Strength {}   /   {landed}, no wounds",
            s.damage.successes, v.strength
        ));
    } else if s.damage.successes > 0 {
        let soak = if s.soak.dice.is_empty() && s.automatic_soak > 0 {
            "Automatic soak".to_string()
        } else if s.soak.dice.is_empty() {
            "No soak".to_owned()
        } else {
            format!(
                "Soak   {}",
                faces(&s.soak, k.soak_difficulty(v), false, false)
            )
        };
        let halved = if k.halved(a, v, s.damage_type) {
            ", halved after soak"
        } else {
            ""
        };
        lines.push(format!(
            "{soak}   /   {}   /   {} {}{halved}",
            soak_breakdown(k, a, v, s.damage_type),
            s.lost,
            s.damage_type.label()
        ));
        if s.broken {
            lines.push(format!(
                "{} broke   /   {} damage successes before soak against rating {}",
                if k.hits_helmet() { "Helmet" } else { "Armour" },
                s.damage.successes,
                k.armor_rating(v)
            ));
        }
    }
    lines
}

fn roll_notes(lines: &mut Vec<String>, f: Fighter, difficulty: u8) {
    lines.push(format!(
        "Each die of {difficulty} or higher scores. Each 1 cancels a rolled success."
    ));
    if f.mods.exploding {
        lines.push("Exploding tens   /   each 10 scores once and rolls another die.".into());
    }
    if f.mods.willpower {
        lines.push("Willpower adds 1 success that a 1 cannot cancel.".into());
    } else {
        lines.push("A 1 with no scoring dice is a botch.".into());
    }
}

pub(super) fn live_attack(k: Attack, f: Fighter, v: Fighter) -> String {
    let mut line = format!(
        "{} dice   /   {}   /   {}",
        f.attack_pool(k),
        attack_traits(k, f),
        attack_difficulty(k, f, v)
    );
    difficulty_modifiers(&mut line, f);
    modifier(&mut line, f.mods.difficulty, '+', "conditions");
    line
}

fn attack_difficulty(k: Attack, f: Fighter, v: Fighter) -> String {
    let (base, guard, cover) = k.difficulty_parts(f, v);
    let difficulty = k.difficulty(f, v);
    // A gun counts its range inside the base. Name it like that of a bow.
    let range = if k.fire().is_some() {
        f.mods.ballistic.unwrap_or(6).saturating_sub(6)
    } else {
        0
    };
    let mut line = format!("Difficulty {difficulty}   /   ");
    if let Some((delivery, zone, _)) = k.aimed() {
        let normal = Attack::called(delivery, Location::Body, false)
            .difficulty_parts(f, v)
            .0;
        let called = Attack::called(delivery, zone, false)
            .difficulty_parts(f, v)
            .0;
        line.push_str(&format!("base {}", normal - range));
        modifier(&mut line, range, '+', "range");
        modifier(&mut line, called - normal, '+', zone.label());
        modifier(&mut line, base - called, '+', "bypass");
    } else {
        line.push_str(&format!("base {base}"));
    }
    modifier(
        &mut line,
        guard,
        '+',
        if v.shield {
            "defender's shield"
        } else {
            "defender's sword"
        },
    );
    let shadow = u8::from(k.ranged() && v.mods.shadow_play);
    modifier(&mut line, cover - shadow, '+', "cover");
    modifier(&mut line, shadow, '+', "Shadow Play");
    line
}

fn difficulty_modifiers(line: &mut String, f: Fighter) {
    let mut single = f;
    single.mods.step = 0;
    modifier(
        line,
        f.difficulty_penalty() - single.difficulty_penalty(),
        '+',
        "multiple",
    );
    modifier(
        line,
        f.difficulty_penalty()
            - Fighter {
                outnumbered: 0,
                ..f
            }
            .difficulty_penalty(),
        '+',
        "outnumbered",
    );
    if f.mods.blinded {
        line.push_str(" +2 blind");
    }
    if f.mods.overburdened {
        line.push_str(" +1 encumbered");
    }
}

fn damage_hint(
    lines: &mut Vec<String>,
    k: Attack,
    f: Fighter,
    victim: Option<Fighter>,
    detail: bool,
) {
    if k == Attack::Hold {
        lines.push("Hold restrains the target without damage.".into());
        return;
    }
    if k.drives(f) {
        lines.push(format!("This {} does no damage.", k.label().to_lowercase()));
        return;
    }
    let automatic = victim.is_some_and(|v| v.mods.immobile);
    let convert = if automatic {
        0
    } else {
        k.automatic_damage(f, 0)
    };
    let base = k.base_damage(f) - convert;
    let fixed = k.damage_pool(f, 0) - convert;
    // The number of dice is known when the roll to hit cannot raise it.
    let known = automatic || damage_gain(k).is_empty();
    let mut pool = if automatic {
        format!("{fixed} automatic successes")
    } else if known {
        format!("{fixed}d10 at 6")
    } else {
        format!("{base}{} at 6", damage_extras(k, f))
    };
    if convert > 0 {
        pool.push_str(&format!(" + {convert} guaranteed"));
    }
    if detail && known {
        let mut changes = String::new();
        damage_changes(&mut changes, k, f);
        if !changes.is_empty() {
            pool.push_str(&format!(" ({base}{changes})"));
        }
    }
    if k == Attack::Disarm {
        lines.push(format!("Disarm   /   {pool}"));
        if detail {
            lines.push(format!("Base {base}   /   {}", damage_source(k, f)));
        }
        let target = victim.map_or("their Strength".into(), |v| {
            format!("Strength {}", v.strength)
        });
        lines.push(format!("Beat {target} to disarm. No wounds."));
        return;
    }
    let damage = k.enchanted_damage(f, victim.unwrap_or(RAT), 1);
    // Fire always burns one level. Armour neither stops it nor breaks.
    let fire = k == Attack::Jet;
    if fire {
        lines.push(format!("1 damage, no roll   /   {}", damage.label()));
    } else {
        lines.push(format!("Damage   {pool}   /   {}", damage.label()));
    }
    if f.mods.charm.daybreak && damage == Damage::Lethal {
        lines.push("Daybreak   /   3+ net successes turn the hit aggravated".into());
    }
    if detail && !fire {
        lines.push(format!("Base {base}   /   {}", damage_source(k, f)));
    }
    if let Some(v) = victim {
        let n = k.soak_pool(f, v);
        if k == Attack::Water {
            lines.push(soak_source(k, f, v));
            return;
        }
        let difficulty = if fire { 5 } else { k.soak_difficulty(v) };
        let soak = match (n, sure_soak(k, v)) {
            (0, 0) => "No soak".to_owned(),
            (0, sure) => format!("Soak   {sure} automatic"),
            (_, 0) => format!("Soak   {n}d10 at {difficulty}"),
            (_, sure) => format!("Soak   {n}d10 at {difficulty} + {sure} automatic"),
        };
        if detail {
            lines.push(format!("{soak}   /   {}", soak_source(k, f, v)));
            let rating = k.armor_rating(v);
            if rating > 0 && !fire {
                let mut line = format!(
                    "{} {rating} breaks on {}+ damage successes before soak.",
                    if k.hits_helmet() { "Helmet" } else { "Armour" },
                    k.break_threshold(f, v)
                );
                if v.mods.charm.preserve {
                    line.push_str(&format!(" {} prevents it.", wonders::Gift::Mercy.name()));
                }
                lines.push(line);
            }
            if k.halved(f, v, damage) {
                lines.push("Halve bashing after soak and round down.".into());
            }
            lines.extend(ward_note(v));
        } else {
            lines.push(soak);
        }
    }
}

impl Gate {
    pub(super) fn initiative_hint(&self, i: usize) -> Vec<String> {
        let u = &self.units[i];
        let f = self.profile(i);
        let mut lines = vec![];
        if u.engaged && !u.condition.initiative.is_empty() {
            // A blow or a weapon change since initiative must not rewrite history.
            lines.push(u.condition.initiative.clone());
        } else {
            let (_, rating) = f.initiative(0);
            lines.push(format!(
                "Rating {rating}   /   Dexterity {} + Wits {} + Celerity {}",
                f.dex, f.wits, f.celerity
            ));
            lines.push(format!(
                "Initiative now   /   d10 + {rating} - {} wounds - {} armour{}",
                f.penalty(),
                f.armor_penalty(),
                if self.outreached(i) { " - 2 reach" } else { "" }
            ));
            // The record of a roll already names its gear.
            let kit = f.mods.kit.value(vtm_game::rpg::dark_ages::Edge::Quick);
            if kit != 0 {
                lines.push(format!("Equipment   /   {kit:+} initiative"));
            }
        }
        lines.push("Higher rating wins ties. Equal ratings act together.".into());
        lines.push(format!(
            "Strength {}    Dexterity {}    Stamina {}",
            f.strength, f.dex, f.stamina
        ));
        lines.push(format!(
            "Soak   {} bashing   /   {} lethal   /   {} aggravated",
            f.soak(Damage::Bashing, 0, false),
            f.soak(Damage::Lethal, 0, false),
            f.soak(Damage::Aggravated, 0, false)
        ));
        lines.push(format!(
            "Body armour {}   /   Helmet {}   /   Innate {}   /   Fortitude {}",
            f.armor,
            u8::from(f.helmet),
            f.innate_soak,
            f.fortitude
        ));
        if f.ghoul {
            lines.push(format!(
                "Ghoul   /   Potence {}   /   Stamina soaks lethal",
                f.potence
            ));
        }
        if f.double_health {
            lines.push(format!(
                "Double health   /   {} of {} marked   /   wound level {}",
                f.wounds,
                f.health(),
                f.wound_level()
            ));
        }
        lines.push(format!(
            "Movement   {:.1} m   /   Wound penalty   {} dice",
            self.walk_metres(i),
            f.penalty()
        ));
        lines.push("V20 Dark Ages   pp. 343, 345, 348, 350-351".into());
        lines
    }

    /// Name every die that comes on top of the traits or gets lost. The clear
    /// sources go first, so the last label never has to explain a foreign die.
    fn attack_dice(
        &self,
        k: Attack,
        f: Fighter,
        target: Option<usize>,
        used: wonders::Used,
    ) -> String {
        let hero = self.hero();
        let own = self.profile(HERO).mods;
        let foe = target.map(|i| (i, &self.units[i]));
        let mut line = attack_traits(k, f);
        let mut rest = f.mods.attack_bonus;
        let mut gain = |n: u8, source: &str| {
            let n = n.min(rest);
            rest -= n;
            modifier(&mut line, n, '+', source);
        };
        for (gift, n) in self.gift_dice(HERO, k, used) {
            gain(n, gift.name());
        }
        let relics = || f.mods.relic.attack.into_iter().flatten();
        for (source, n) in relics().filter(|r| r.1 > 0) {
            gain(n.unsigned_abs(), source);
        }
        if let Some((i, u)) = foe
            && k != Attack::Crush
            && !used.struck(i)
        {
            gain(u.condition.powers.opening, "opening");
        }
        gain(own.attack_bonus, "frenzy");
        if let Some((i, u)) = foe {
            if k != Attack::Crush {
                let angle = self.open_side(HERO, i);
                gain(angle, if angle == 2 { "rear" } else { "flank" });
            }
            if f.mods.kit.aimed
                && let Some((_, n)) = self.aim
            {
                let n = k.fire().map_or(n, |s| s.gun.aim(f.mods.firearms, 3, n));
                gain(n, "aim");
            }
            if u.condition.blinded > 0 {
                gain(2, "blinded target");
            } else if self.helpless(i) {
                gain(2, "held target");
            }
            gain(u8::from(self.furious(i)), "furious target");
        }
        gain(u8::MAX, "bonus");

        let mut rest = f.mods.attack_penalty;
        let mut lose = |n: u8, source: &str| {
            let n = n.min(rest);
            rest -= n;
            modifier(&mut line, n, '-', source);
        };
        for (source, n) in relics().filter(|r| r.1 < 0) {
            lose(n.unsigned_abs(), source);
        }
        let stumble = u8::from(hero.condition.stumble);
        if !used.attacked() {
            lose(stumble, "stumble");
        }
        lose(own.attack_penalty.saturating_sub(stumble), self.curse());
        if let Some((i, _)) = foe {
            lose(self.walk_penalty(HERO, k, i, f), "movement while wounded");
        } else if self.phase != Phase::Explore {
            let tired = Condition::move_penalty(f, hero.condition.moved);
            lose(tired, "movement while wounded");
        }
        if foe.is_some_and(|(_, u)| u.condition.powers.faded) {
            lose(2, "fading target");
        }
        lose(u8::MAX, "reach");
        line
    }

    /// The hostile spell that weighs on the hero.
    fn curse(&self) -> &'static str {
        self.hero()
            .hostile()
            .spell
            .map_or("magic", |s| s.art.label())
    }

    /// Difficulty the hero brings along to every roll.
    fn hindrance(&self, line: &mut String, amount: u8) {
        let off = u8::from(self.hero().condition.unbalanced_in(self.round));
        modifier(line, off.min(amount), '+', "unbalanced");
        modifier(line, amount.saturating_sub(off), '+', self.curse());
    }

    fn conditions(
        &self,
        line: &mut String,
        f: Fighter,
        action: Option<Attack>,
        distance: Option<f32>,
        now: series::Moment,
    ) {
        difficulty_modifiers(line, f);
        let own = self.stance_at(now);
        let burden = own.mods.difficulty;
        self.hindrance(line, burden);
        let mut remaining = f.mods.difficulty.saturating_sub(burden);
        if let Some(k) = action {
            if k.ranged()
                && k.fire().is_none()
                && let Some(m) = distance
            {
                let range = k.range_penalty(f.weapon, m).unwrap_or(remaining);
                modifier(line, range, '+', "range");
                remaining = remaining.saturating_sub(range);
            }
        } else {
            let distracted = self
                .defense_at(HERO, HERO, Defense::None, own, now)
                .mods
                .difficulty
                .saturating_sub(burden);
            let spell = self.hero().hostile().defense().min(distracted);
            modifier(line, spell, '+', self.curse());
            modifier(line, distracted - spell, '+', "distracted");
            remaining = remaining.saturating_sub(distracted);
        }
        let c = &self.hero().condition;
        let limb = match (c.arm > 0, c.crippled > 0) {
            (true, false) => "injured arm",
            (false, true) => "injured leg",
            _ => "injured limb",
        };
        modifier(line, remaining, '+', limb);
    }

    pub(super) fn attack_hint(
        &self,
        k: Attack,
        target: Option<usize>,
        step: u8,
        detail: bool,
    ) -> Vec<String> {
        // A newly declared sequence consumes Willpower on its first roll. An
        // actual pending follow-up may have its own, newly purchased success.
        let now = series::Moment {
            step,
            shots: self.rules.shots,
            rolled: step > 1 && self.rules.extra.is_none(),
            ..Default::default()
        };
        self.attack_preview(k, target, now, detail)
    }

    fn attack_preview(
        &self,
        k: Attack,
        target: Option<usize>,
        now: series::Moment,
        detail: bool,
    ) -> Vec<String> {
        let target = target.filter(|&i| i != HERO && i < self.units.len());
        let f = match target {
            Some(i) if now.step == 0 && !now.drawn => self.attack_profile(k, i),
            _ => self.planned(k, target, now),
        };
        let victim = target.map(|i| self.struck(i, k, now.used));
        // With no target, show only the attacker's numbers and manoeuvre base.
        let v = victim.unwrap_or(RAT);
        let distance = target.map(|i| self.range(i) / METRE);
        let beyond = distance.is_some_and(|m| self.range_cost(HERO, k, f.weapon, m).is_none());
        let diff = k.difficulty(f, v);
        let automatic = (k == Attack::Crush || v.mods.immobile) && k.hit_chance(f, v) == 100;
        let mut lines = vec![];
        if automatic {
            lines.push("Automatic hit   /   no defense roll".into());
        } else {
            let mut first = format!("{}d10   Difficulty {diff}", f.attack_pool(k));
            if k.ranged() && beyond {
                first.push_str("   /   outside range");
            } else if target.is_some() {
                first.push_str(&format!("   /   {}% before defense", k.hit_chance(f, v)));
            }
            if f.mods.charm.attack != 0 {
                first.push_str(&format!("   /   {:+} success", f.mods.charm.attack));
            }
            lines.push(first);
        }
        let reach = self.attack_range(HERO, k, f.weapon);
        let range = if detail || k.ranged() {
            "Range"
        } else {
            "Reach"
        };
        lines.push(match target {
            Some(i) => format!(
                "{range}   {reach:.1} m   /   {}   {:.1} m away",
                self.units[i].name(),
                self.range(i) / METRE
            ),
            None => format!("{range}   {reach:.1} m   /   Choose a target for odds and soak."),
        });
        if let Some(why) = target.and_then(|i| self.far_opening(k, i, reach)) {
            lines.push(why.into());
        }
        if detail && !automatic {
            lines.push(self.attack_dice(k, f, target, now.used));
            let mut modifiers = attack_difficulty(k, f, v);
            self.conditions(&mut modifiers, f, Some(k), distance, now);
            if diff == 10 {
                modifiers.push_str(" (cap 10)");
            }
            lines.push(modifiers);
            roll_notes(&mut lines, f, diff);
            if self.phase == Phase::Player
                && now.step <= 1
                && let Some(i) = target
                && let defense @ (Defense::Parry(_) | Defense::Dodge(_) | Defense::Block(_)) =
                    self.enemy_guard(i, k)
            {
                let guard = self.defending(HERO, i, defense);
                let label = Step::Guard(defense).label();
                lines.push(if f.mods.charm.dispel {
                    format!("Expected {label}   /   fails this time")
                } else {
                    format!(
                        "Expected {label}   /   {}d10 at {}",
                        guard.defense_pool(defense),
                        guard.defense_difficulty(defense, k)
                    )
                });
            }
            lines.push("Net successes = attack successes minus defense successes.".into());
        }
        damage_hint(&mut lines, k, f, victim, detail);
        if detail {
            if self.campaign.bag.worn(Item::Blessed) {
                let ordinary = k.base_damage(self.series_profile(now.drawn));
                let blessing = k.base_damage(f).saturating_sub(ordinary);
                if blessing > 0 {
                    lines.push(format!(
                        "The base includes +{blessing} from the blessing against Ahzra."
                    ));
                }
            }
            if k != Attack::Hold && k != Attack::Disarm && k != Attack::Water && !k.drives(f) {
                lines.push(
                    "Each soak success stops one level. No botches on damage or soak.".into(),
                );
                if f.mods.exploding {
                    lines.push("Only action rolls gain extra dice from 10s.".into());
                }
            }
            if self.phase == Phase::Explore {
                lines.push("Outside sight, roll for an ambush. A tie acts first. A win grants a free strike.".into());
            }
            lines.push("V20 Dark Ages   pp. 184-185, 322-323, 333, 339-340, 343-350".into());
        }
        lines
    }

    pub(super) fn defense_hint(&self, d: Defense, step: u8, detail: bool) -> Vec<String> {
        let now = series::Moment {
            step: step.max(self.kept_step()),
            rolled: step > 1,
            ..Default::default()
        };
        self.guard_preview(d, now, step <= 1, detail)
    }

    fn guard_preview(
        &self,
        d: Defense,
        now: series::Moment,
        first: bool,
        detail: bool,
    ) -> Vec<String> {
        let (who, incoming) = self.guard_threat(first);
        let f = self.defense_at(who, HERO, d, self.stance_at(now), now);
        let diff = f.defense_difficulty(d, incoming);
        let mut roll = format!(
            "{}   /   {}d10   Difficulty {diff}",
            Step::Guard(d).label(),
            f.defense_pool(d)
        );
        if f.mods.charm.guard > 0 {
            roll.push_str(&format!("   /   +{} success", f.mods.charm.guard));
        }
        let mut lines = vec![roll];
        let reacting = self.phase == Phase::React && first;
        if reacting {
            // Cover and the gifts that are ready change the blow as in the
            // real one.
            let (attacker, struck) = self.oncoming();
            let mut hero = f;
            hero.mods.cover = struck.mods.cover;
            self.charm_protection(HERO, incoming.ranged(), &mut hero);
            let name = self.units[who].name();
            let attack = incoming.label();
            if incoming == Attack::Crush || f.mods.immobile {
                lines.push(format!("{name}   /   {attack} hits automatically."));
            } else {
                lines.push(format!(
                    "{name}   /   {attack}   {}d10 at {}",
                    attacker.attack_pool(incoming),
                    incoming.difficulty(attacker, hero)
                ));
            }
            if detail {
                damage_hint(&mut lines, incoming, attacker, Some(hero), true);
            }
            if !f.can_defend(d, incoming, attacker) {
                lines.push("This defense cannot stop the incoming attack.".into());
            }
        } else {
            lines.push("Forecast against a normal strike.".into());
        }
        if detail {
            lines.push(defense_traits(d, f));
            let clean = Fighter {
                outnumbered: 0,
                mods: vtm_game::rpg::dark_ages::Modifiers {
                    parrying_dagger: f.mods.parrying_dagger,
                    active_celerity: f.mods.active_celerity,
                    ..Default::default()
                },
                ..f
            };
            let base = clean.defense_difficulty(d, Attack::Strike);
            let mut modifiers = format!("Difficulty {diff}   /   base {base}");
            if matches!(d, Defense::Parry(_)) && f.parry_weapon().weapon == Weapon::Dagger {
                modifiers.push_str(" (dagger)");
            }
            modifier(
                &mut modifiers,
                clean.defense_difficulty(d, incoming) - base,
                '+',
                incoming.label(),
            );
            self.conditions(&mut modifiers, f, None, None, now);
            lines.push(modifiers);
            roll_notes(&mut lines, f, diff);
            lines.push("Each defense success cancels one attack success.".into());
            if !f.mods.exploding && f.defense_specialty(d) {
                lines.push("Footwork specialty   /   each 10 scores twice.".into());
            }
            if matches!(d, Defense::Parry(_)) {
                let counter = f.parry_weapon();
                let mut pool = format!(
                    "Beat an unarmed attack to counter with {} + net",
                    Attack::Strike.base_damage(counter)
                );
                damage_changes(&mut pool, Attack::Strike, counter);
                lines.push(format!("{pool} dice."));
            }
            lines.push("V20 Dark Ages   pp. 185, 322-323, 339-340, 344-345, 350".into());
        }
        if now.step == 0 {
            lines.push(
                if self.firm(d) {
                    "Full defense loses one die per further attack, from the fourth on."
                } else {
                    "Full defense loses one die per further attack."
                }
                .into(),
            );
            if matches!(d, Defense::Dodge(_)) && self.under_fire() {
                lines.push(BULLET_DODGE.into());
            }
        } else {
            lines.push("This defense applies to one attack.".into());
        }
        lines
    }

    /// The caller can inspect a draft even when another step is invalid.
    /// Full defense counts earlier rolls without incurring a series penalty.
    pub(super) fn step_hint(&self, series: Series, index: usize, detail: bool) -> Vec<String> {
        let Some(&Some(action)) = series.0.get(index) else {
            return vec![];
        };
        let now = self.moment(series, index);
        let step = now.step;
        match action {
            Step::Attack(k, to) => {
                let mut lines = self.attack_preview(k, to.or(self.plan_target()), now, detail);
                // The second gun is not chosen by hand and lends no bonus.
                if let Some(shot) = k.fire().filter(|s| s.off) {
                    let name = shot.gun.item().name();
                    lines.push(format!("{name}   /   Bonuses come from the worn gun"));
                }
                lines
            }
            Step::Guard(mut d) => {
                if series.full_defense() {
                    for _ in 0..index {
                        d = d.next();
                    }
                }
                self.guard_preview(d, now, index == 0, detail)
            }
            Step::Reload => vec!["Reload / One action, no roll".into()],
            Step::Rise | Step::Draw => {
                if step == 0 {
                    return vec!["One action   /   no roll.".into()];
                }
                let ability = if action == Step::Rise {
                    "Athletics"
                } else {
                    "Melee"
                };
                let mut lines = vec![format!(
                    "Dexterity + {ability}   /   success allows the next action."
                )];
                if let Ok(costs) = self.series_preview(series)
                    && let Some(&(n, diff)) = costs.get(index)
                {
                    lines.insert(0, format!("{n}d10   Difficulty {diff}"));
                    if detail {
                        let mut f = self.profile(HERO);
                        f.outnumbered = self.outnumbered(self.plan_target());
                        f.mods.step = step;
                        let dots = if action == Step::Rise {
                            f.athletics
                        } else {
                            f.skill
                        };
                        let mut source = format!("Dexterity {} + {ability} {dots}", f.dex);
                        pool_modifiers(&mut source, f, true);
                        lines.push(source);
                        let mut modifiers = format!("Difficulty {diff}   /   base 4");
                        difficulty_modifiers(&mut modifiers, f);
                        self.hindrance(&mut modifiers, f.mods.difficulty);
                        lines.push(modifiers);
                        roll_notes(&mut lines, f, diff);
                        lines.push("V20 Dark Ages   pp. 322-323, 333".into());
                    }
                }
                lines
            }
        }
    }

    fn combination_hint(&self, p: Plan, detail: bool) -> Vec<String> {
        let (series, costs) = match self.checked_series(p) {
            Ok(valid) => valid,
            Err(reason) => return vec![reason.into()],
        };
        let mut lines = Vec::new();
        for (i, (n, diff)) in costs.into_iter().enumerate() {
            let name = series.0[i].unwrap().label();
            lines.push(format!(
                "{}.  {name}   /   {n}d10   Difficulty {diff}",
                i + 1
            ));
            if detail {
                let hints = self.step_hint(series, i, true);
                if matches!(series.0[i], Some(Step::Attack(..)))
                    && let Some(first) = hints.first()
                {
                    lines.pop();
                    lines.push(format!("{}.  {name}   /   {first}", i + 1));
                }
                if i > 0 && matches!(p, Plan::Hail(_)) {
                    lines.extend(hints.into_iter().skip(2).take(2));
                } else {
                    lines.extend(hints.into_iter().skip(1));
                }
            }
        }
        if matches!(p, Plan::Hail(_)) {
            lines.push("Only the first shot gains aim dice.".into());
        }
        lines
    }

    /// What the relics say about a command that shows its dice.
    fn told_by_relics(&self, a: Action) -> Vec<String> {
        let (p, to) = match a {
            Action::Against(i, k) => (Plan::Single(k), Some(i)),
            Action::Select(k) | Action::Attack(k) => (Plan::Single(k), self.plan_target()),
            Action::Defend(d) => (Plan::Guard(d), None),
            Action::Plan(p) => (p, self.plan_target()),
            _ => return Vec::new(),
        };
        self.relic_words(p, to)
    }

    pub(super) fn dice_hint(&self, a: Action, detail: bool) -> Option<Vec<String>> {
        let mut lines = match a {
            Action::AimPart(k) => return Some(self.location_hint(k, detail)),
            Action::Compose(_) | Action::Plan(Plan::Series(_)) => {
                return Some(self.planner_hint(a, detail));
            }
            Action::Select(k)
            | Action::Attack(k)
            | Action::Plan(Plan::Single(k))
            | Action::Against(_, k) => {
                let target = match a {
                    Action::Against(i, _) => Some(i),
                    _ => self.plan_target(),
                };
                let mut lines = self.attack_hint(k, target, 0, detail);
                if let Some(blurb) = self.attack_blurb(k) {
                    lines.push(blurb.into());
                }
                lines
            }
            Action::Defend(d) | Action::Plan(Plan::Guard(d)) => self.defense_hint(d, 0, detail),
            Action::Plan(
                p @ (Plan::Pair(..) | Plan::Hail(_) | Plan::Rise(true) | Plan::Ready(true)),
            ) => self.combination_hint(p, detail),
            _ => return None,
        };
        if let Action::Plan(p) = a
            && !self.can_plan(p)
        {
            let reason = self.plan_reason(p);
            if !lines.iter().any(|l| l == reason) {
                lines.push(reason.into());
            }
        }
        lines.extend(self.told_by_relics(a));
        if !detail {
            let key = self.keys.name(Bind::Labels);
            if !key.is_empty() {
                lines.push(format!("Hold {key} for the calculation."));
            }
        }
        Some(lines)
    }
}

/// The numbers of a breakdown, added up as a player would.
#[cfg(test)]
pub(super) fn total(line: &str) -> i32 {
    let mut sign = 1;
    let mut sum = 0;
    for word in line.split("   /   ").next().unwrap().split_whitespace() {
        match (word, word.parse::<i32>()) {
            ("+", _) => sign = 1,
            ("-", _) => sign = -1,
            (_, Ok(n)) => sum += std::mem::replace(&mut sign, 1) * n,
            _ => (),
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Gate {
        let mut g = Gate::new(73, Campaign::default(), None);
        for (i, kind) in [Kind::Christof, Kind::Szlachta].into_iter().enumerate() {
            let mut u = Unit::new(i as i32, i, kind, [METRE * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 10 - i as i16;
            g.units.push(u);
        }
        g.order = vec![0, 1];
        g.phase = Phase::Player;
        g.round = 1;
        g.target = Some(1);
        g
    }

    #[test]
    fn a_called_shot_uses_only_the_chosen_zones_armour() {
        let mut g = scene();
        let text = g.attack_hint(Attack::Strike, Some(1), 0, true).join(" ");
        assert!(text.contains("Soak   3d10 at 6") && text.contains("Stamina 3 + armour 0"));
        // Test a real armoured opponent. Add a cap to distinguish it from the coat.
        g.units[1].kind = Kind::Captain;
        g.units[1].f = Kind::Captain.stats();
        g.units[1].f.helmet = true;
        let k = Attack::called(Delivery::Bow, Location::Head, true);
        let text = g.attack_hint(k, Some(1), 0, true).join(" ");
        assert!(
            text.contains("base 6 +2 Head +2 bypass") && text.contains("Shortbow 2 +1 Head"),
            "{text}"
        );
        assert!(text.contains("helmet 0 (rating 1, bypassed)"));
        let k = Attack::called(Delivery::Melee, Location::Leg, false);
        let text = g.attack_hint(k, Some(1), 0, true).join(" ");
        assert!(text.contains("armour 0 (uncovered)"));
        let text = g.attack_hint(Attack::Strike, Some(1), 0, true).join(" ");
        // The torso coat stacks with ghoul Stamina. Bypass affects only the coat.
        assert!(text.contains("Soak   5d10 at 6") && !text.contains("helmet"));
        assert!(text.contains("Stamina 3 + armour 2"));
        let text = g.attack_hint(Attack::Bypass, Some(1), 0, true).join(" ");
        assert!(text.contains("Soak   3d10 at 6") && text.contains("Stamina 3 + armour 0"));
        g.units[1].f.ghoul = false;
        let text = g.attack_hint(Attack::Strike, Some(1), 0, true).join(" ");
        assert!(text.contains("Soak   2d10 at 6") && text.contains("Stamina 0 + armour 2"));
    }

    #[test]
    fn logging_only_counts_cancellations_that_happened() {
        let mut dice = [1, 1, 1, 10, 1].into_iter();
        let roll = Roll::action(4, 6, false, true, true, &mut || dice.next().unwrap());
        assert_eq!((roll.cancelled, roll.successes), (1, 1));
        let detail = action(&roll, 6);
        assert!(detail.contains("4 ones cancel one success"));
        assert!(detail.contains("+1 Willpower"));
        assert!(detail.contains("+1 extra [1]"));
    }

    #[test]
    fn exploding_tens_split_original_and_extra_faces_without_a_second_specialty() {
        let mut g = scene();
        g.units[0].f.mods.exploding = true;
        let hint = g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
        assert!(hint.contains("Exploding tens") && !hint.contains("Footwork"));
        let mut dice = [10, 6, 1, 2, 2, 10, 1, 10, 10, 10].into_iter();
        let (mut a, mut v) = (g.hero().f, RAT);
        let s = strike(&mut a, &mut v, Defense::None, Attack::Shot, || {
            dice.next().unwrap()
        });
        assert_eq!((s.attack.extra_dice, s.attack.successes), (2, 1));
        assert_eq!((s.damage.extra_dice, s.damage.successes), (0, 3));
        let log =
            strike_log("Christof", Attack::Shot, Defense::None, g.hero().f, RAT, &s).join(" ");
        assert!(log.contains("5d10 [X6122] +2 extra [X1] vs 6 = 1"), "{log}");
        assert!(log.contains("2 ones cancel 2 successes"));
        assert!(log.contains("3d10 [XXX] vs 6 = 3"));
    }

    #[test]
    fn movement_and_wounds_reduce_separate_rolls() {
        let mut g = scene();
        g.units[0].f.wounds = 4;
        g.units[0].condition.moved = 1.1 * METRE;
        let k = Attack::Strike;
        let f = g.attack_profile(k, 1);
        let text = g.attack_hint(k, Some(1), 0, true).join(" ");
        assert!(
            text.contains("-2 movement while wounded") && !text.contains("-2 reach"),
            "{text}"
        );
        assert!(text.contains("+ net successes -2 wounds"), "{text}");
        assert_eq!(f.attack_pool(k), 2);
        let (mut a, mut v) = (f, RAT);
        let s = strike(&mut a, &mut v, Defense::None, k, || 8);
        let log = strike_log("Christof", k, Defense::None, f, RAT, &s).join(" ");
        assert!(log.contains("+2 net -2 wounds"), "{log}");
        assert_eq!(s.damage.dice.len(), usize::from(k.damage_pool(f, 2)));
        let bow = g.attack_hint(Attack::Shot, Some(1), 0, true).join(" ");
        assert!(!bow.contains("+ net successes -2 wounds"));
    }

    #[test]
    fn preview_uses_the_declared_step_and_never_spends_resources() {
        let mut g = scene();
        g.units[0].f.wounds = 2;
        g.aim = Some((1, 3));
        g.rules.willpower = true;
        let bag = g.campaign.bag.clone();
        let shot = Some(Step::Attack(Attack::Shot, Some(1)));
        let series = Series([shot, shot, None, None]);
        let rolls = g.series_preview(series).unwrap();
        let one = g.step_hint(series, 0, true).join(" ");
        let two = g.step_hint(series, 1, true).join(" ");
        for (&(n, diff), text) in rolls.iter().zip([&one, &two]) {
            assert!(
                text.contains(&format!("{n}d10   Difficulty {diff}")),
                "{text}"
            );
            assert!(text.contains("Dexterity 4 + Archery 2"));
            assert!(text.contains("-1 armour -1 wounds"));
            assert!(text.contains("Range   60.0 m"));
        }
        assert!(one.contains("+3 aim") && one.contains("100% before defense"));
        assert!(!two.contains("aim") && !two.contains("Willpower"));
        assert!(two.contains("-2 multiple") && two.contains("+2 multiple"));
        assert_eq!(g.campaign.bag, bag);
        assert_eq!(g.rng, 73);
        assert!(g.rules.willpower);
        assert_eq!(g.aim, Some((1, 3)));
    }

    #[test]
    fn a_full_guard_loses_dice_without_the_multiple_action_difficulty() {
        let g = scene();
        let dodge = Some(Step::Guard(Defense::Dodge(0)));
        let full = Series([dodge, dodge, None, None]);
        let mixed = Series([Some(Step::Attack(Attack::Strike, None)), dodge, None, None]);
        let text = g.step_hint(full, 1, true).join(" ");
        assert!(text.contains("5d10   Difficulty 6") && text.contains("-1 prior defenses"));
        assert!(text.contains("Footwork"));
        let text = g.step_hint(mixed, 1, true).join(" ");
        assert!(text.contains("4d10   Difficulty 8") && text.contains("-2 multiple"));
        assert!(!text.contains("prior defenses"));
    }

    #[test]
    fn a_guard_names_the_spell_that_makes_it_harder() {
        let mut g = scene();
        g.units[0].hostile_mut().spell =
            serde_json::from_value(serde_json::json!({"art": "Call", "dice": 2, "left": 2}))
                .unwrap();
        let text = g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
        assert!(text.contains("+2 Call the Wild"), "{text}");
        assert!(!text.contains("distracted"), "{text}");
        g.units[0].condition.distracted = g.round;
        let text = g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
        assert!(text.contains("+2 Call the Wild +2 distracted"), "{text}");
    }

    #[test]
    fn a_split_pool_says_how_many_shots_share_it() {
        let mut f = KNIGHT;
        f.mods.firearms = 3;
        f.mods.ballistic = Some(6);
        f.mods.attack_bonus = 1;
        f.wounds = 3;
        let shot = Gun::Revolver.shot(FireMode::Single);
        assert!(!attack_source(shot, f).contains("shared"));
        f.mods.shots = 2;
        f.mods.step = 1;
        let line = attack_source(shot, f);
        let (all, rest) = line.split_once(" shared between 2 shots (").unwrap();
        let (share, rest) = rest.split_once(" each)").unwrap();
        assert_eq!(total(all) / 2, share.parse::<i32>().unwrap(), "{line}");
        let left = total(&format!("{share}{rest}"));
        assert_eq!(left, i32::from(f.attack_pool(shot)), "{line}");
    }

    #[test]
    fn a_guard_that_wounds_ate_up_still_adds_up() {
        let mut f = KNIGHT;
        (f.dex, f.athletics, f.wounds, f.armor) = (1, 1, 6, 4);
        f.mods.charm.guard_dice = 3;
        for (d, dots) in [
            (Defense::Dodge(0), 1),
            (Defense::Dodge(1), 1),
            (Defense::Dodge(0), 5),
        ] {
            f.athletics = dots;
            let line = defense_traits(d, f);
            assert_eq!(total(&line), i32::from(f.defense_pool(d)), "{line}");
            assert!(f.defense_pool(d) > 0);
        }
    }

    #[test]
    fn a_gun_beyond_its_range_names_the_range_once() {
        let mut g = scene();
        g.campaign.bag.add(Item::Revolver, 1);
        let shot = Gun::Revolver.shot(FireMode::Single);
        for (ballistic, range) in [(4, 0), (6, 0), (8, 2)] {
            let mut f = KNIGHT;
            f.mods.firearms = 3;
            f.mods.ballistic = Some(ballistic);
            let line = difficulty_source(shot, f, RAT);
            let (head, parts) = line.split_once("   /   base ").unwrap();
            assert_eq!(parts.matches("range").count(), range / 2, "{line}");
            assert_eq!(total(head), total(parts), "{line}");
        }
        let range = f32::from(Gun::Revolver.profile().range);
        g.units[1].at = [1.5 * range * METRE, 0., 0.];
        g.units[1].f.mods.cover = 0;
        let f = g.attack_profile(shot, 1);
        assert_eq!(f.mods.ballistic, Some(8), "{}", g.range(1) / METRE);
        let hint = g.attack_hint(shot, Some(1), 0, true);
        let line = hint.iter().find(|l| l.starts_with("Difficulty ")).unwrap();
        assert_eq!(line.matches("range").count(), 1, "{line}");
        let (head, parts) = line.split_once("   /   base ").unwrap();
        assert_eq!(total(head), total(parts), "{line}");
    }

    #[test]
    fn the_forecast_knows_the_endurance_a_foe_will_pay_for() {
        let mut g = scene();
        g.units[0].f.vampire = true;
        let u = &mut g.units[1];
        u.kind = Kind::Resident(Resident::BlackKnight);
        u.assign(Role::Resident(Resident::BlackKnight), &g.campaign);
        (u.f.fortitude, u.f.wounds, u.blood) = (2, 1, 3);
        let k = Attack::Strike;
        let text = g.attack_hint(k, Some(1), 0, false).join(" ");
        let plain = k.soak_pool(KNIGHT, g.profile(1));
        g.enemy_soak(1, k);
        let real = g.profile(1);
        assert!(real.mods.active_fortitude);
        let dice = k.soak_pool(KNIGHT, real);
        assert_eq!(dice + 2, plain);
        let soak = format!("Soak   {dice}d10 at 6 + 2 automatic");
        assert!(text.contains(&soak), "{text}");
        // Paid once a turn and gone with the first blow.
        assert_eq!(g.units[1].blood, 2);
        g.units[1].hostile_mut().iron = false;
        let text = g.attack_hint(k, Some(1), 0, false).join(" ");
        assert!(text.contains(&format!("Soak   {plain}d10 at 6")), "{text}");
        assert!(!text.contains("automatic"), "{text}");
    }

    /// Everything the tooltip says about the damage of one attack.
    fn harm(k: Attack, victim: Fighter) -> String {
        let mut lines = vec![];
        damage_hint(&mut lines, k, KNIGHT, Some(victim), true);
        lines.join(" ")
    }

    #[test]
    fn a_single_shot_promises_damage_only_beyond_its_first_success() {
        let bullet = |mode| Gun::Pistol.shot(mode);
        for k in [
            bullet(FireMode::Single),
            bullet(FireMode::Burst),
            Attack::StakeBolt,
        ] {
            assert_eq!(k.damage_pool(KNIGHT, 1), k.damage_pool(KNIGHT, 0));
            let text = harm(k, KNIGHT);
            assert!(
                text.contains("+ extra successes beyond the first at 6"),
                "{text}"
            );
        }
        for k in [Attack::Strike, Attack::Shot, bullet(FireMode::Strafe)] {
            assert_eq!(k.damage_pool(KNIGHT, 1), k.damage_pool(KNIGHT, 0) + 1);
            let text = harm(k, KNIGHT);
            assert!(text.contains("+ net successes at 6"), "{text}");
        }
    }

    #[test]
    fn fire_and_blasts_do_not_promise_net_successes() {
        let victim = Fighter {
            vampire: true,
            fortitude: 2,
            ..KNIGHT
        };
        for k in [Attack::Jet, Attack::Grenade] {
            assert_eq!(k.damage_pool(KNIGHT, 3), k.damage_pool(KNIGHT, 0));
            let text = harm(k, victim);
            assert!(!text.contains("successes at"), "{text}");
        }
        assert!(harm(Attack::Grenade, victim).contains("5d10 at 6"));
        // Fire always burns one level. Only Fortitude soaks it, at 5.
        let text = harm(Attack::Jet, victim);
        assert!(
            text.contains("1 damage, no roll   /   aggravated"),
            "{text}"
        );
        assert!(
            text.contains("Soak   2d10 at 5   /   Fortitude 2"),
            "{text}"
        );
        assert!(
            !text.contains("breaks") && !text.contains("Strength"),
            "{text}"
        );
        // The short line beside an incoming attack says the same.
        let short = |k| one_hit(k, KNIGHT, victim);
        assert_eq!(short(Attack::Jet), "1 aggravated, no roll");
        assert_eq!(short(Attack::Grenade), "5d lethal");
        assert_eq!(
            short(Attack::Strike),
            format!("{}d lethal", KNIGHT.damage + 1)
        );
    }

    #[test]
    fn a_victim_who_cannot_move_takes_the_damage_without_a_roll() {
        let mut still = KNIGHT;
        still.mods.immobile = true;
        for k in [Attack::Strike, Attack::Great, Attack::Punch, Attack::Jet] {
            let (mut a, mut v) = (KNIGHT, still);
            let s = vtm_game::rpg::dark_ages::strike(&mut a, &mut v, Defense::None, k, || 2);
            assert!(s.connected && s.damage.dice.is_empty(), "{k:?}");
            let sure = s.damage.successes;
            assert_eq!(hit_dice(k, KNIGHT, still), (0, sure), "{k:?}");
            let kind = s.damage_type.label();
            assert_eq!(one_hit(k, KNIGHT, still), format!("{sure} {kind}, no roll"));
        }
        // Strength that needs no die is not counted among the dice.
        let mut strong = KNIGHT;
        strong.potence = 2;
        strong.mods.active_potence = true;
        let (n, sure) = hit_dice(Attack::Strike, strong, KNIGHT);
        assert!(n > 0 && sure > 0);
        let text = one_hit(Attack::Strike, strong, KNIGHT);
        assert_eq!(text, format!("{n}d + {sure} guaranteed lethal"));
    }

    #[test]
    fn the_soak_line_uses_the_difficulty_of_the_roll() {
        let mut victim = KNIGHT;
        assert!(harm(Attack::Strike, victim).contains("d10 at 6   /   Stamina"));
        victim.mods.serpent_skin = true;
        let text = harm(Attack::Strike, victim);
        assert!(text.contains("d10 at 5   /   Stamina"), "{text}");
    }

    #[test]
    fn detailed_and_quick_hints_distinguish_automatic_damage_and_control() {
        let g = scene();
        let hold = g.attack_hint(Attack::Hold, Some(1), 0, true).join(" ");
        assert!(hold.contains("Strength 3 + Brawl 2"));
        assert!(!hold.contains("-1 armour") && !hold.contains("Damage   "));
        let crush = g.attack_hint(Attack::Crush, Some(1), 0, false).join(" ");
        assert!(crush.contains("Automatic hit") && crush.contains("3d10 at 6"));
        assert!(!crush.contains("net successes"));
        let disarm = g.attack_hint(Attack::Disarm, Some(1), 0, false).join(" ");
        // Disarm compares raw Strength. Potence applies to the rolled pools only.
        assert!(disarm.contains("Beat Strength 2") && disarm.contains("No wounds"));
        let ghoul = g.units[1].f;
        assert_eq!(
            damage_source(Attack::Strike, ghoul),
            "Strength 2 +1 Talons +1 Potence"
        );
        assert!(!attack_traits(Attack::Strike, ghoul).contains("Potence"));
        assert!(attack_traits(Attack::Tackle, ghoul).contains("+1 Potence"));
        let sweep = Action::Select(Attack::Sweep);
        assert!(!g.hint(sweep).iter().any(|s| s.starts_with("Range   ")));
        assert!(
            g.dice_hint(sweep, true)
                .unwrap()
                .iter()
                .any(|s| s.starts_with("Range   "))
        );
    }

    #[test]
    fn an_initiative_snapshot_outlives_wounds_and_equipment_changes() {
        let mut g = scene();
        let mut f = g.hero().f;
        f.wounds = 2;
        let (score, _) = f.initiative(10);
        let line = initiative_log("Christof", f, 10, score - 4, true, true);
        assert!(line.contains("11 = d10 [10] + rating 7"));
        assert!(line.contains("- 1 wounds - 1 armour - 2 reach - 2 knockdown"));
        g.units[0].condition.initiative = line.clone();
        g.units[0].f.armor = 0;
        assert_eq!(g.initiative_hint(0)[0], line);
    }

    #[test]
    fn log_shows_raw_faces_net_successes_and_armour_before_it_breaks() {
        let (mut a, mut v) = (KNIGHT, Fighter { armor: 3, ..RAT });
        let (before_a, before_v) = (a, v);
        let s = strike(&mut a, &mut v, Defense::None, Attack::Shot, || 10);
        assert!(s.broken && v.armor == 0);
        let log = strike_log(
            "Christof",
            Attack::Shot,
            Defense::None,
            before_a,
            before_v,
            &s,
        )
        .join(" ");
        assert!(log.contains("5d10 [XXXXX]") && log.contains("Shortbow 2 +5 net"));
        assert!(log.contains("armour 1 (rating 3, piercing 2)"));
        assert!(log.contains("6 lethal") && log.contains("7 damage successes before soak"));
    }

    #[test]
    fn a_counter_uses_the_actual_offhand_and_reverses_the_victim() {
        let (mut a, mut v) = (RAT, KNIGHT);
        v.mods.parrying_dagger = true;
        let (before_a, before_v) = (a, v);
        let mut attack_rolls = a.attack_pool(Attack::Strike);
        let d = Defense::Parry(0);
        let s = strike(&mut a, &mut v, d, Attack::Strike, || {
            if attack_rolls > 0 {
                attack_rolls -= 1;
                2
            } else {
                10
            }
        });
        let log = strike_log("Giant Rat", Attack::Strike, d, before_a, before_v, &s).join(" ");
        assert!(s.counter && log.starts_with("Giant Rat   Fangs"));
        assert!(log.contains("Counter damage") && log.contains("Strength 3 +1 Dagger +6 net"));
        assert!(log.contains("No soak"));
    }
}
