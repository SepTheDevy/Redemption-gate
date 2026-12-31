//! What is going on with one fighter, read from the live state.
//!
//! A number on a badge is the strength of the effect. How long it stays is told
//! apart from it, see [`Lasts`].
use super::*;
use discipline::{Art, Gift};

type List = Vec<Badge>;

impl Gate {
    pub(in crate::gate) fn buffs(&self, i: usize) -> Vec<Badge> {
        let shown = |u: &&Unit| u.alive() && !u.dormant() && !u.unseen();
        let Some(u) = self.units.get(i).filter(shown) else {
            return Vec::new();
        };
        if i >= self.team() && self.hud.views.visible.get(i) != Some(&true) {
            return Vec::new();
        }
        let mut list = Vec::with_capacity(7);
        beast(self, i, &mut list);
        gifts(self, i, &mut list);
        if i < self.team() {
            worn::wearer(self, i, &mut list);
        } else {
            worn::target(self, i, &mut list);
        }
        let Some(paid) = own(self, i, &mut list) else {
            return Vec::new();
        };
        arts(u, &mut list);
        body(self, i, &mut list);
        foe(u, &mut list);
        blood(u, paid, &mut list);
        list.sort_by_key(|b| b.state as u8);
        list
    }
}

/// Hunger and the Beast itself. Both tell a story of their own, see
/// `badge_words`.
fn beast(g: &Gate, i: usize, list: &mut List) {
    if let Some((title, _, left)) = g.beast_mark(i) {
        list.push(Badge::new(RAGE, title, "The Beast strains at its leash").number(left));
    }
    if g.famished(i) {
        let danger = "Fresh blood in a fight can wake the Beast";
        list.push(Badge::new("feedingIcon", HUNGRY, danger).passive());
    }
}

/// Gifts of worn things that wait for their moment.
fn gifts(g: &Gate, i: usize, list: &mut List) {
    let imprint = &g.units[i].condition.imprint;
    for x in imprint.ready() {
        let icon = if x.rare() {
            "sapphiresIcon"
        } else {
            "rubiesIcon"
        };
        list.push(Badge::new(icon, imprint.name(x), x.held(i >= g.team())));
    }
}

/// What a member pays for, keeps up or holds ready. Says whether Fortitude is
/// among it. None for somebody who is just leaving the party.
fn own(g: &Gate, i: usize, list: &mut List) -> Option<bool> {
    let u = &g.units[i];
    let Some(person) = u.person else {
        return Some(false);
    };
    let (v, r, aim) = if i == HERO {
        (g.campaign.vitae(), &g.rules, g.aim)
    } else {
        let m = g.campaign.party.others.get(i - 1)?;
        let t = g.turns.get(i - 1)?;
        (m.vitality, &t.rules, t.aim)
    };
    let mut paid = false;
    if let Some(v) = v {
        if v.eyes {
            let eyes = Badge::new(
                Art::Eyes.icon(),
                "Eyes of the Beast",
                "Night sight up to 21 m",
            );
            list.push(eyes.until(Lasts::Will));
        }
        if v.strength > 0 {
            let b = Badge::new(Power::Strength.icon(), "Blood strength", "Extra Strength");
            list.push(b.number(v.strength).until(Lasts::Scene));
        }
        if v.feral {
            let claws = |text| Badge::new(Power::Feral.icon(), "Feral Weapons", text);
            list.push(if u.f.weapon == Weapon::Feral {
                claws("Claws deal aggravated damage").until(Lasts::Scene)
            } else {
                claws("Sheathe your weapon to use claws").waiting()
            });
        }
        if g.heightened(person) {
            let text = "Double sight range when selected";
            let b = Badge::new(Power::Senses.icon(), "Heightened Senses", text);
            list.push(b.until(Lasts::Will));
        }
        let n = g.servants(person);
        if n > 0 {
            let b = Badge::new(
                Power::Hordes.icon(),
                "Shambling Hordes",
                "Servants in this area",
            );
            list.push(b.number(n as u8));
        }
        if r.fortified && u.f.fortitude > 0 {
            paid = true;
            let text = "Automatic soak for this attack";
            let b = Badge::new(Power::Fortitude.icon(), "Fortitude", text);
            list.push(b.number(u.f.fortitude));
        }
    }
    if r.pain {
        let b = Badge::new("FortitudeIcon", "Ignore pain", "Ignore wound penalties");
        list.push(b.until(Lasts::Turn));
    }
    if r.willpower {
        let b = Badge::new(
            "trueFaithIcon",
            "Willpower",
            "One automatic success reserved",
        );
        list.push(b.until(Lasts::Turn));
    }
    let dice = aim.map_or(0, |(_, turns)| g.aim_dice(i, turns));
    if dice > 0 {
        list.push(Badge::new("TrueSightIcon", "Aim", "Bonus on your next shot").number(dice));
    }
    if i == HERO && g.rules.sneaking {
        const CLOAK: &str = "CloakOfShadowsIcon";
        list.push(if g.in_shadow() {
            let text = "Unseen until you attack or interact";
            Badge::new(Power::Unseen.icon(), "Unseen Presence", text)
        } else if g.silence() {
            let text = "Sound suppressed within 7 m";
            Badge::new(CLOAK, "Silence of Death", text).until(Lasts::Will)
        } else {
            Badge::new(CLOAK, "Hiding", "Reduced detection range").until(Lasts::Will)
        });
    }
    Some(paid)
}

/// Disciplines and rituals of the party, on whoever they rest.
fn arts(u: &Unit, list: &mut List) {
    use Art::*;
    use Lasts::{Fight, Rounds, Unsaid, Will};
    let m = &u.condition.powers.magic;
    let (w, t, z) = (u.wild(), u.thought(), u.rites());
    let awe = m.awe.map_or(0, |(_, rounds)| rounds);
    for (on, art, text, n, lasts) in [
        (
            t.mask > 0,
            Mask,
            "Reduced attack dice on the next hit",
            t.mask,
            Unsaid,
        ),
        (
            t.shelter(),
            Vanish,
            "Hidden until the cloak breaks",
            0,
            Unsaid,
        ),
        (
            t.fade > 0,
            Vanish,
            "Fewer attack dice against you until its caster acts again",
            2,
            Unsaid,
        ),
        (
            t.memory > 0,
            Touch,
            "Extra defense against the next attack",
            t.memory,
            Unsaid,
        ),
        (
            t.sight > 0,
            Flight,
            "Forewarned by an astral scout",
            0,
            Rounds(t.sight),
        ),
        (
            t.exposed,
            Invade,
            "Cannot defend the next attack",
            0,
            Unsaid,
        ),
        (
            m.majesty > 0,
            Majesty,
            "Courage required to attack",
            m.majesty,
            Fight,
        ),
        (
            awe > 0,
            Awe,
            "Fewer attack dice against the caster",
            0,
            Rounds(awe),
        ),
        (w.obey, Whisper, "Gives up its next turn", 0, Unsaid),
        (
            w.swarm > 0,
            Call,
            "Defense difficulty +2",
            0,
            Rounds(w.swarm),
        ),
        (
            w.rage > 0,
            Unleash,
            "More attack dice. No defense",
            0,
            Rounds(w.rage),
        ),
        (
            w.pacified > 0,
            Song,
            "Powers silenced",
            0,
            Rounds(w.pacified),
        ),
        (w.wolf, WolfForm, "Claws and double movement", 0, Will),
        (z.acid, Acid, "Aggravated unarmed damage", 0, Rounds(1)),
        (
            z.ward > 0,
            Seal,
            "Attack dice blocked on the next hit",
            z.ward,
            Unsaid,
        ),
        (z.familiar, Familiar, "One extra defense die", 0, Fight),
        (z.possessed, Possess, "Stronger servants", 0, Fight),
        (z.decay, Decay, "Weakened equipment", 0, Fight),
        (z.bent > 0, Gnarl, "No parry or block", 0, Rounds(z.bent)),
        (
            z.wither > 0,
            Atrophy,
            "Weakened attacks",
            0,
            Rounds(z.wither),
        ),
    ] {
        if on {
            list.push(
                Badge::new(art.icon(), art.label(), text)
                    .number(n)
                    .until(lasts),
            );
        }
    }
    if let Some(e) = m.influence {
        let b = Badge::new(e.art.icon(), e.art.label(), "Under supernatural influence");
        list.push(b.until(Rounds(e.rounds)));
    }
    if let Some(art) = w.shelter {
        list.push(Badge::new(art.icon(), art.label(), "Until the next action"));
    }
}

/// Falls, blows and fear.
fn body(g: &Gate, i: usize, list: &mut List) {
    let c = &g.units[i].condition;
    if c.hobbled {
        let text = "Half movement on the next move";
        list.push(Badge::new(Item::Basilisk.icon(), "Hobbled", text));
    }
    if c.next_stride > 0 {
        list.push(Badge::new(Item::Runners.icon(), STRIDE, "").number(c.next_stride));
    }
    if c.stumble {
        let text = "One die less on the next attack";
        list.push(Badge::new("quarterstaffIcon", "Stumbling", text));
    }
    let (now, next) = (g.round, g.round.saturating_add(1));
    if c.rise_slow == next {
        let b = Badge::new("vigorMortisIcon", "Slow rise", "-2 initiative");
        list.push(b.until(Lasts::Next));
    }
    // The plate of a foe says this beside its name.
    let dazed = i < g.team() && now > 0;
    // The ravens have a badge of their own for the rounds they cover.
    let birds = g.units[i].wild().swarm;
    for (icon, title, text, this, later) in [
        (
            "FlashIcon",
            "Dazed",
            "Cannot act or defend",
            dazed && c.dazed == now,
            dazed && c.dazed > now && !g.keeps_next(i),
        ),
        (
            "BloodStaminaIcon",
            "Unbalanced",
            "+1 attack and defense difficulty",
            c.unbalanced_in(now),
            c.unbalanced_in(next),
        ),
        (
            "mirrorVisageIcon",
            "Distracted",
            "+2 defense difficulty",
            c.distracted_in(now) && birds == 0,
            c.distracted_in(next) && birds < 2,
        ),
    ] {
        if let Some(lasts) = Lasts::span(this, later) {
            list.push(Badge::new(icon, title, text).until(lasts));
        }
    }
    if c.disarmed {
        let b = Badge::new("brassKnucklesIcon", "Disarmed", "Fights with bare hands");
        list.push(b.until(Lasts::Fight));
    }
    if c.nerve.mood == nerve::Mood::Shaken {
        let text = "One attack die fewer. May break soon";
        list.push(Badge::new(Gift::Fear.icon(), "Shaken", text));
    }
    if c.powers.opening > 0 {
        let text = "Bonus dice on the next incoming attack";
        list.push(Badge::new(Power::Soul.icon(), "Exposed", text).number(c.powers.opening));
    }
    // On the ground, held, blinded and limping, for everybody. The rest has
    // a line of its own above.
    for p in g.plights(i).into_iter().filter(|p| !p.icon.is_empty()) {
        list.push(Badge::new(p.icon, p.word, p.text).until(p.lasts));
    }
    if c.powers.faded {
        let text = "Two fewer attack dice against this target until its next turn";
        list.push(Badge::new(Power::Unseen.icon(), "Vanish", text).number(2));
    }
}

/// Spells of the other side and what its own blood does.
fn foe(u: &Unit, list: &mut List) {
    use Lasts::{Fight, Rounds};
    let m = u.hostile();
    if let Some(s) = m.spell {
        let b = Badge::new(s.art.icon(), s.art.label(), s.effect());
        list.push(b.until(Rounds(s.left)));
    }
    for (gift, text, lasts) in [
        (Gift::Skin, "Scales protect against claws", Rounds(m.scales)),
        (
            Gift::Shadow,
            "Ranged attacks against this ghoul at +1 difficulty",
            Fight,
        ),
        (Gift::Cold, "Ignores wound penalties", Rounds(m.cold)),
        (Gift::Maw, "Aggravated tongue lash", Rounds(1)),
        (Gift::Shape, "Aggravated claws and double movement", Fight),
    ] {
        if m.active(gift) {
            let b = Badge::new(gift.icon(), gift.label(), text);
            list.push(b.number(gift.rank(u).2).until(lasts));
        }
    }
    let earth = u.condition.earth;
    if earth > 0 {
        let text = "+1 Strength and +2 Stamina";
        let b = Badge::new("FortitudeIcon", "Strength of the Earth", text);
        list.push(b.until(Rounds(earth)));
    }
    if m.precision > 0 {
        let b = Badge::new(
            Gift::Read.icon(),
            Gift::Read.label(),
            "Extra dice on next attack",
        );
        list.push(b.number(m.precision));
    }
    if m.bone > 0 {
        let b = Badge::new(Gift::Bone.icon(), Gift::Bone.label(), "Extra damage dice");
        list.push(b.number(m.bone));
    }
    if u.condition.cover > 0 {
        let b = Badge::new("ShieldCrossIcon", "Cover", "Harder to hit at range");
        list.push(b.number(u.condition.cover));
    }
}

/// Potence, Celerity and Fortitude: always there, and stronger when paid for.
fn blood(u: &Unit, paid: bool, list: &mut List) {
    let (f, p) = (u.f, &u.condition.powers);
    if f.potence > 0 {
        let b = |text| Badge::new("PotenceIcon", "Potence", text).number(f.potence);
        list.push(if p.potence {
            b("Automatic Strength successes").until(Lasts::Rounds(1))
        } else {
            b("Extra Strength dice").passive()
        });
    }
    if f.celerity > 0 {
        let text = if p.late {
            "Extra physical action"
        } else if p.pending > 0 {
            "Physical actions left after regular turns"
        } else {
            "Dexterity, movement and initiative"
        };
        let b = Badge::new("CelerityIcon", "Celerity", text);
        list.push(if p.speed > 0 {
            let left = p.pending + u8::from(p.late);
            b.number(left).until(Lasts::Rounds(1))
        } else {
            b.number(f.celerity).passive()
        });
    }
    if !paid && f.fortitude > 0 {
        let b = Badge::new(Power::Fortitude.icon(), "Fortitude", "Extra soak dice");
        list.push(b.number(f.fortitude).passive());
    }
}
