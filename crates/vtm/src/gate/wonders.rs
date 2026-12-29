//! Conditional equipment. A trigger and a reward form one readable rule.
//! Keep discriminants append-only. They identify spent and primed effects in saves.
use super::*;
use inventory::{Piece, forge::mix, gems::Family};
use vtm_game::rpg::dark_ages::{Damage, Location};

mod draw;
mod marks;
#[cfg(test)]
mod tests;

macro_rules! cues {
    ($($id:ident $side:ident $label:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub(super) enum Cue { $($id),+ }
        impl Cue {
            pub(super) const ALL: &'static [Self] = &[$(Self::$id),+];
            pub(super) fn label(self) -> &'static str { match self { $(Self::$id => $label),+ } }
            fn side(self) -> Side { match self { $(Self::$id => Side::$side),+ } }
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Attack,
    Defend,
    /// No blow at all. The engine calls `Gate::deed` in the moment it is done.
    Deed,
}

cues! {
    Touch Attack "Hit",
    Cut Attack "Wound a foe",
    Crush Attack "Deal 3+ damage",
    Break Attack "Break armour",
    Finish Attack "Kill",
    Clean Attack "Hit with 3+ net successes",
    Narrow Attack "Hit by exactly 1",
    Foiled Attack "Have a hit fully soaked",
    Rebuff Attack "Have an attack defended",
    Miss Attack "Miss without a botch",
    Fumble Attack "Botch an attack",
    Ten Attack "Roll a 10 and hit",
    One Attack "Hit despite a cancelled success",
    Spend Attack "Hit using Willpower",
    Head Attack "Hit the head",
    Leg Attack "Hit a leg",
    Arm Attack "Hit the weapon arm",
    Hand Attack "Hit a hand",
    Heart Attack "Hit the heart",
    Eye Attack "Hit an eye",
    Gap Attack "Hit through an armour gap",
    Great Attack "Land a heavy blow",
    Sweep Attack "Land a sweep",
    Kick Attack "Land a kick",
    Punch Attack "Land a punch",
    Counter Attack "Land a riposte",
    Grab Attack "Clinch a foe",
    Fang Attack "Land a bite",
    Second Attack "Land a follow-up",
    Shot Attack "Land a ranged hit",
    Long Attack "Hit beyond 10 m",
    Near Attack "Hit within 3 m",
    Charge Attack "Hit after moving 2 m",
    Still Attack "Hit without moving",
    Behind Attack "Hit from behind",
    Fresh Attack "Wound an unhurt foe",
    Chase Attack "Wound a hurt foe",
    Duel Attack "Wound the last foe",
    Crowd Attack "Hit among 2+ nearby foes",
    Strong Attack "Wound a foe through armour",
    Undead Attack "Wound a vampire",
    Mortal Attack "Wound a mortal",
    Start Attack "Hit in the opening round",
    Late Attack "Hit from round 3 on",
    Hurt Attack "Hit at half health or less",
    Pure Attack "Hit while unhurt",
    Last Attack "Hit a foe who has acted",
    Dodge Defend "Dodge a hit",
    Block Defend "Block a hit",
    Parry Defend "Parry a hit",
    Draw Defend "Tie on defence",
    Turn Defend "Defend by 2+ successes",
    Botch Defend "Attacker botches",
    Soak Defend "Soak the whole blow",
    Resist Defend "Soak 2+ points",
    Ranged Defend "Survive a ranged hit",
    Claws Defend "Survive an unarmed hit",
    Steel Defend "Survive an armed melee hit",
    Bruised Defend "Take bashing damage",
    Bleed Defend "Take lethal damage",
    Scar Defend "Take aggravated damage",
    First Defend "Take damage at full health",
    Brink Defend "Fall to half health or less",
    Brave Defend "Take damage after acting",
    Ambushed Defend "Take damage before acting",
    // Only gear found since edition 1 draws from here on, see `Piece::edition`.
    Reel Attack "Hit a foe off balance",
    Pinned Attack "Hit a foe an ally is holding",
    Joined Attack "Hit a foe an ally hit this round",
    Power Attack "Hit while a Discipline is active",
    Twice Defend "Stop a second blow in one round",
    Ruse Deed "Win a diversion",
    Wait Deed "Delay your turn",
}

macro_rules! gifts {
    ($($id:ident $sphere:ident $kind:ident $name:literal $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub(super) enum Gift { $($id),+ }
        impl Gift {
            pub(super) const ALL: &'static [Self] = &[$(Self::$id),+];
            pub(super) fn name(self) -> &'static str {match self { $(Self::$id => $name),+ } }
            pub(super) fn effect(self) -> &'static str {match self { $(Self::$id => $text),+ } }
            pub(super) fn sphere(self) -> &'static str {match self { $(Self::$id => stringify!($sphere)),+ } }
            pub(super) fn rare(self) -> bool { match self { $(Self::$id => Tier::$kind == Tier::Wonder),+ } }
            pub(super) fn bond(self)->bool{match self { $(Self::$id => Tier::$kind == Tier::Bond),+ }}
            fn bit(self) -> u64 { 1 << (self as u8) }
        }
    }
}
#[derive(PartialEq, Eq)]
enum Tier {
    Bond,
    Skill,
    Wonder,
}

gifts! {
    Lead Correspondence Skill "Wayfinder" "Nearest ally gets +2d on their next hit roll",
    Flare Correspondence Skill "Lantern" "Party gets +2d on its next attack against this foe",
    Twins Correspondence Wonder "Twin Knots" "Link the two nearest foes. Both lose 1d on their next attack",
    Passage Correspondence Wonder "Seven Roads" "All living allies gain 3 m on their next move",
    Rescue Correspondence Wonder "Safe Harbour" "Most hurt ally wards the next 2 damage",

    Snag Entropy Skill "Loose Rivet" "Foe stumbles and loses 1d on their next attack",
    Fault Entropy Skill "Hairline" "Next attack on this foe ignores worn armour",
    Toll Entropy Wonder "Black Bell" "Foe loses 2 initiative next round",
    Jinx Entropy Wonder "Widow's Coin" "Cancel one success on the foe's next attack",
    Luck Entropy Wonder "False Death" "Turn the next fatal blow into 1 HP left, once",

    Rush Forces Skill "Surge" "Gain 4 m on your next move",
    Check Forces Skill "Heel Hook" "Foe moves at half speed next turn",
    Recoil Forces Skill "Recoil" "Foe attacks and defends at +1 difficulty next round",
    Brand Forces Wonder "Cinder" "Your next lethal hit on a vampire or ghoul becomes aggravated",
    Cushion Forces Wonder "Still Air" "Next lethal hit on you becomes bashing",

    Stitch Life Skill "Field Stitch" "Heal one level of ordinary wounds",
    Aid Life Skill "Suture" "Heal one level on the most wounded ally",
    Set Life Skill "Splint" "Clear your stumble, imbalance, half speed, limb and eye penalties",
    Knit Life Wonder "Heartwood" "Heal 1 ordinary HP on every party member",
    Scarlet Life Wonder "Red Thread" "Draw 1 blood from this foe if you can hold it",

    Brace Matter Skill "Bastion" "Stop 1 damage from the next wound",
    Shale Matter Skill "Crag" "Next block or parry rolls +3d",
    Temper Matter Wonder "Quicksilver" "Next bashing hit becomes lethal",
    Glass Matter Wonder "Glass Vein" "Stop 2 damage from the next melee wound",
    Shell Matter Wonder "Dragonfly" "Stop 2 damage from the next ranged wound",

    Read Mind Skill "Tell" "Your next called attack rolls +2d",
    Breath Mind Skill "Stillness" "Ignore pain on your next attack",
    Center Mind Skill "Iron Vow" "Recover 1 Willpower",
    Daze Mind Wonder "Empty Hall" "Foe defends at +2 difficulty next round",
    Veil Mind Wonder "Blind Spot" "Next attack against you loses 2 dice",

    Sun Prime Wonder "Daybreak" "This lethal hit on a vampire or ghoul becomes aggravated before soak",
    Edge Prime Skill "Whetstone" "Your next damaging attack rolls +2 damage dice",
    Halo Prime Wonder "White Halo" "Next aggravated hit on you becomes lethal",
    Gifted Prime Wonder "Covenant" "Lowest Willpower ally regains 1 point",
    Quench Prime Wonder "Dowsing" "The foe's next dodge, block or parry fails, whoever attacks",

    Courage Spirit Skill "War Song" "Remove stumble and imbalance from your party",
    Vow Spirit Skill "Defiance" "Your next dodge rolls +3d",
    Hearth Spirit Wonder "Hearth" "Everyone wards the next 1 damage",
    Hound Spirit Wonder "Grave Hound" "Next attack on a wounded foe gains 1 success",
    Return Spirit Wonder "Backlash" "On your next wound the attacker defends at +2 difficulty next round",

    Again Time Skill "Second Wind" "Earn a second swing at round end, with action penalties",
    Tempo Time Skill "Quick Draw" "Next round start 2 initiative earlier",
    Rally Time Skill "Off Beat" "Cancel a pending slow rise and gain 2 m of movement",
    Step Time Wonder "Borrowed Hour" "Ignore the next multiple-action attack penalty",
    Echo Time Wonder "Afterimage" "Your next active defence gains 1 success",
    Feast Life Bond "Carrion Bloom" "Drain 1 blood and heal 1 ordinary HP if fed",
    Spring Life Bond "Wild Hunt" "Clear stumble, imbalance, half speed, limb and eye penalties. +4 m next move",
    Root Matter Bond "Deep Roots" "Heal one level but halve your next move",
    Knell Spirit Bond "Passing Bell" "A trained ally or wearer gets +3d on the party's next Shambling Hordes",
    Duelist Time Bond "Last Dance" "Queue a second strike or shot. Lose 2 initiative next round",
    Hammerfall Matter Bond "Stress Fracture" "Next hit breaks armour at its rating instead of double",
    Ash Forces Bond "Saint's Ash" "Next lethal hit on a vampire or ghoul turns aggravated. Lose 2 initiative next round",
    Borrow Time Bond "Stolen Hour" "Steal 2 initiative from the attacker next round",
    Vendetta Mind Bond "Grudge" "The foe's next dodge, block or parry fails. Your next move is halved",
    Mercy Prime Bond "Blacksmith's Oath" "Prevent your next armour break this fight",
    // Only gear found since edition 1 draws from here on, see `Piece::edition`.
    Face Spirit Skill "Turn Its Head" "The foe turns to face you. Its back is open to your allies",
    Relay Time Skill "Call the Next" "The nearest ally who has not acted yet acts right after you",
    Taunt Mind Skill "Challenge" "On its next turn this foe attacks you if it can reach you",
    Fade Correspondence Skill "Slip Away" "Foes go for someone else until your next turn",
    Spread Entropy Skill "Contagion" "Its stumble, limp or distraction also takes the nearest foe within 3 m",
    Swap Matter Skill "Quick Hands" "Your next weapon change is free and keeps your turn",
}

impl Gift {
    /// The rule text speaks to whoever wears the gear. That is still right on a
    /// foe. A hero can also hold what a friend's gear gave him, or a price that
    /// the rule otherwise puts on the foe.
    pub(super) fn held(self, foe: bool) -> &'static str {
        match self {
            Self::Toll if !foe => "Lose 2 initiative next round",
            Self::Lead => "Your next hit roll gets +2 dice",
            Self::Rescue => "Wards the next 2 damage",
            Self::Hearth => "Wards the next 1 damage",
            Self::Face if foe => {
                "Keeps facing one hero until its next turn. Its back is open to the others"
            }
            Self::Taunt if foe => {
                "Goes for the hero who challenged it on its next free turn, if it can reach them"
            }
            _ => self.effect(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) struct Rule {
    pub cue: Cue,
    pub gift: Gift,
}
impl Rule {
    pub(super) fn text(self) -> String {
        format!(
            "{}  /  {}  >  {}",
            self.gift.name(),
            self.cue.label(),
            self.gift.effect()
        )
    }
    pub(super) fn kind(self) -> &'static str {
        if self.gift.bond() {
            "Cursed link"
        } else if self.gift.rare() {
            self.gift.sphere()
        } else {
            "Technique"
        }
    }
}

mod play;
mod resolve;
pub(super) use marks::Marks;
pub(super) use play::{Used, conversions};

/// Worn pieces supply opportunities. Charges live on the character, so swapping,
/// duplicate copies, saving and reloading cannot reset an expended gift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Imprint {
    spent: u64,
    primed: u64,
    last: u32,
}
/// The bits of the ten links of cursed stones. One of them works in a fight.
const BONDS: u64 = (1 << (Gift::Mercy as u8 + 1)) - (1 << Gift::Feast as u8);

impl Imprint {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    pub(super) fn valid(self, round: u32) -> bool {
        self.last <= round
            && self.spent >> Gift::ALL.len() == 0
            && self.primed >> Gift::ALL.len() == 0
    }
    fn allows(self, g: Gift, round: u32) -> bool {
        self.spent & g.bit() == 0
            && (self.last == 0 || self.last != round)
            && (!g.bond() || self.spent & BONDS == 0)
            && (!matches!(g, Gift::Again | Gift::Duelist)
                || self.spent & (Gift::Again.bit() | Gift::Duelist.bit()) == 0)
    }
    fn spend(&mut self, g: Gift, round: u32) {
        self.spent |= g.bit();
        self.last = round;
    }
    pub(super) fn has(self, g: Gift) -> bool {
        self.primed & g.bit() != 0
    }
    pub(super) fn keep(&mut self, g: Gift) -> bool {
        let new = !self.has(g);
        self.primed |= g.bit();
        new
    }
    fn take(&mut self, g: Gift) -> bool {
        let held = self.has(g);
        self.primed &= !g.bit();
        if g == Gift::Quench {
            self.primed &= !Gift::Vendetta.bit();
        }
        held
    }
    pub(super) fn ready(self) -> impl Iterator<Item = Gift> {
        Gift::ALL
            .iter()
            .copied()
            .filter(move |g| self.has(*g) && *g != Gift::Vendetta)
    }
    /// Grudge leaves the same mark as Dowsing, under its own name.
    pub(super) fn name(self, g: Gift) -> &'static str {
        if g == Gift::Quench && self.has(Gift::Vendetta) {
            Gift::Vendetta.name()
        } else {
            g.name()
        }
    }
    pub(super) fn initiative(&mut self) -> i16 {
        2 * (i16::from(self.take(Gift::Tempo)) - i16::from(self.take(Gift::Toll)))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pulse {
    actor: usize,
    foe: usize,
    item: Item,
    rule: Rule,
    socket: bool,
}
impl Gate {
    fn equipped_rules(&self, i: usize) -> impl Iterator<Item = (Item, Rule, bool)> + '_ {
        let bag = self.kit_bag(i);
        let form = self.units[i].wild().in_form();
        let worn = bag
            .pieces
            .0
            .iter()
            .copied()
            .filter(move |p| p.active(bag, form))
            .flat_map(|p| {
                p.rules()
                    .map(move |(stone, rule)| (stone.unwrap_or(p.item), rule, stone.is_some()))
            });
        #[cfg(test)]
        let worn = worn.chain(tests::lent(self.units[i].person));
        worn
    }
    pub(super) fn collect_wonders(&self, e: &Effect, out: &mut Vec<Pulse>) {
        let sides = [
            (e.to, e.who, Side::Attack),
            (e.to, e.who, Side::Defend),
            (e.who, e.to, Side::Attack),
            (e.who, e.to, Side::Defend),
        ];
        // A counter is a second blow inside the first. Both of them struck,
        // and both were struck at.
        let sides = if e.s.counter { &sides } else { &sides[1..3] };
        for &(actor, foe, side) in sides {
            // Whoever leaves in the moment of a blow was still struck by it.
            let stands = |u: &Unit| u.alive() || u.condition.nerve.gone.is_some();
            if actor >= self.team()
                || foe < self.team()
                || !self.units[actor].alive()
                || !stands(&self.units[foe])
            {
                continue;
            }
            let used = self.units[actor].condition.imprint;
            for (item, rule, socket) in self.equipped_rules(actor) {
                if rule.gift == Gift::Sun
                    || side != rule.cue.side()
                    || !used.allows(rule.gift, self.round)
                {
                    continue;
                }
                if rule.gift == Gift::Duelist && (e.follow || e.s.counter) {
                    continue;
                }
                if rule.gift == Gift::Again
                    && (e.follow
                        || e.s.counter
                        || e.kind.ranged()
                        || e.kind.unarmed(self.units[actor].attack_weapon()))
                {
                    continue;
                }
                // Only the wearer's own turn can hand the next one on.
                if rule.gift == Gift::Relay
                    && (actor != e.who || e.s.counter || self.rules.interrupt)
                {
                    continue;
                }
                if rule.cue.matches(self, e, actor, foe) {
                    out.push(Pulse {
                        actor,
                        foe,
                        item,
                        rule,
                        socket,
                    });
                }
            }
        }
    }

    pub(super) fn fire_wonders(&mut self, mut pulses: Vec<Pulse>) {
        // Resolve benefits after ALL simultaneous injuries. No slain healer
        // can undo a killing blow and no reflected attack can start a loop.
        pulses.sort_by_key(|p| {
            (
                !p.rule.gift.rare(),
                !p.rule.gift.bond(),
                p.socket,
                p.item as usize,
            )
        });
        for Pulse {
            actor,
            foe,
            item,
            rule,
            ..
        } in pulses
        {
            let g = rule.gift;
            let u = &self.units[actor];
            if !u.alive()
                || !u.condition.imprint.allows(g, self.round)
                || g.needs_foe() && !self.units[foe].alive()
            {
                continue;
            }
            if let Some(line) = self.grant(actor, foe, g) {
                self.units[actor].condition.imprint.spend(g, self.round);
                self.gear_log(actor, item, rule, line);
            }
        }
    }
    /// Something was done without a blow. At most one gift answers it.
    pub(super) fn deed(&mut self, i: usize, cue: Cue, foe: Option<usize>) {
        let used = self.units[i].condition.imprint;
        let foe = foe.filter(|&f| self.units[f].alive());
        let pulses: Vec<_> = self
            .equipped_rules(i)
            .filter(|(_, rule, _)| {
                rule.cue == cue
                    && used.allows(rule.gift, self.round)
                    && (foe.is_some() || !rule.gift.needs_foe())
            })
            .map(|(item, rule, socket)| Pulse {
                actor: i,
                foe: foe.unwrap_or(i),
                item,
                rule,
                socket,
            })
            .collect();
        self.fire_wonders(pulses);
    }
}

impl Cue {
    fn matches(self, g: &Gate, e: &Effect, i: usize, f: usize) -> bool {
        use Cue::*;
        let s = &e.s;
        let a = &g.units[i];
        let b = &g.units[f];
        // After a counter the attacker has missed. Only the answer landed.
        let missed = s.counter && i == e.who && self.side() == Side::Attack;
        let (k, roll) = if s.counter && !missed {
            (Attack::Riposte, &s.defense)
        } else {
            (e.kind, &s.attack)
        };
        let hit = s.connected && !missed;
        let injured = hit && s.lost > 0;
        let net = s.attack.successes.abs_diff(s.defense.successes);
        let defended = s.attack.successes > 0 && s.defense.successes >= s.attack.successes;
        let zone = if hit {
            k.aimed().map(|(_, z, _)| z)
        } else {
            None
        };
        let close = || distance(a.at, b.at) / METRE;
        let half = 2 * a.f.wounds >= a.f.health();
        if self.side() == Side::Attack {
            // Fixed damage and non-attacks cannot farm hit triggers. A drink
            // deals no damage. It is a bite and no other kind of hit.
            if !marks::rolled(k, roll) || matches!(k, Attack::Feed(_)) && self != Fang {
                return false;
            }
        } else if s.counter
            && (i == e.who) == matches!(self, Dodge | Block | Parry | Draw | Turn | Twice | Botch)
        {
            // The one who parried defended. The one who attacked was hurt.
            return false;
        }
        match self {
            Touch => hit,
            Cut => injured,
            Crush => injured && s.lost >= 3,
            Break => hit && s.broken,
            Finish => hit && b.ended(s, g.round),
            Clean => hit && net >= 3,
            Narrow => hit && net == 1,
            Foiled => {
                hit && s.damage.successes > 0
                    && s.lost == 0
                    && s.soak.successes.saturating_add(s.automatic_soak) >= s.damage.successes
            }
            Rebuff => defended && !s.counter,
            Miss => !hit && roll.successes == 0 && !roll.botch,
            Fumble => roll.botch,
            Ten => hit && roll.dice.contains(&10),
            One => hit && roll.cancelled > 0,
            Spend => hit && roll.willpower,
            Head => zone == Some(Location::Head),
            Leg => zone == Some(Location::Leg),
            Arm => zone == Some(Location::Arm),
            Hand => zone == Some(Location::Hand),
            Heart => zone == Some(Location::Heart),
            Eye => zone == Some(Location::Eye),
            Gap => hit && k.bypass(),
            Great => hit && k == Attack::Great,
            Sweep => hit && k == Attack::Sweep,
            Kick => hit && k == Attack::Kick,
            Punch => hit && k == Attack::Punch,
            Counter => hit && k == Attack::Riposte,
            Grab => hit && k == Attack::Clinch,
            Fang => hit && matches!(k, Attack::Bite | Attack::Feed(_)),
            Second => hit && e.follow && !s.counter,
            Shot => hit && k.ranged(),
            Long => hit && close() > 10.,
            Near => hit && close() <= 3.,
            Charge => hit && a.condition.moved >= 2. * METRE,
            Still => hit && a.condition.moved == 0.,
            Behind => hit && g.open_side(i, f) == 2,
            Fresh => injured && b.f.wounds == 0,
            Chase => injured && b.f.wounds > 0,
            Duel => {
                injured
                    && !g
                        .units
                        .iter()
                        .enumerate()
                        .skip(g.team())
                        .any(|(j, u)| j != f && u.alive() && u.engaged)
            }
            Crowd => {
                hit && g
                    .units
                    .iter()
                    .skip(g.team())
                    .filter(|u| {
                        u.alive() && u.engaged && !u.unseen() && distance(u.at, a.at) <= 3. * METRE
                    })
                    .take(2)
                    .count()
                    >= 2
            }
            Strong => injured && k.armor_rating(b.f) > 0,
            Undead => injured && b.f.vampire,
            Mortal => injured && b.mortal_vessel(),
            Start => hit && g.round == 1,
            Late => hit && g.round >= 3,
            Hurt => hit && half,
            Pure => hit && a.f.wounds == 0,
            Last => hit && b.acted,
            Dodge => defended && matches!(s.defended_by, Some(Defense::Dodge(_))),
            Block => defended && matches!(s.defended_by, Some(Defense::Block(_))),
            Parry => defended && matches!(s.defended_by, Some(Defense::Parry(_))),
            Draw => defended && net == 0,
            Turn => defended && net >= 2,
            Botch => s.attack.botch,
            Soak => {
                hit && s.damage.successes > 0
                    && s.lost == 0
                    && s.soak.successes.saturating_add(s.automatic_soak) >= s.damage.successes
            }
            Resist => {
                hit && s.soak.successes.saturating_add(s.automatic_soak) >= 2
                    && s.damage.successes >= 2
            }
            Ranged => hit && k.ranged(),
            Claws => hit && !k.ranged() && k.unarmed(b.attack_weapon()),
            Steel => hit && !k.ranged() && !k.unarmed(b.attack_weapon()),
            Bruised => injured && s.damage_type == Damage::Bashing,
            Bleed => injured && s.damage_type == Damage::Lethal,
            Scar => injured && s.damage_type == Damage::Aggravated,
            First => injured && a.f.wounds == 0,
            Brink => {
                injured
                    && !half
                    && a.f.wounds.saturating_add(s.lost).saturating_mul(2) >= a.f.health()
            }
            Brave => injured && a.acted,
            Ambushed => injured && !a.acted,
            Reel => hit && e.reeled,
            Pinned => hit && g.friend_holds(i, f),
            Joined => hit && g.friend_hit(i, f),
            Power => hit && g.discipline_runs(i),
            Twice => marks::stopped(s) && a.condition.marks.stopped_in(g.round) == 1,
            // No blow does these. `Gate::deed` asks for them.
            Ruse | Wait => false,
        }
    }
}

impl Gate {
    /// Who in the party holds a ready Passing Bell.
    pub(super) fn knell(&self) -> Option<usize> {
        (0..self.team()).find(|&j| {
            let u = &self.units[j];
            u.alive() && u.condition.imprint.has(Gift::Knell)
        })
    }
    pub(super) fn spend_knell(&mut self) -> bool {
        let Some(j) = self.knell() else {
            return false;
        };
        self.units[j].condition.imprint.take(Gift::Knell);
        self.trace(format!(
            "Passing Bell / {} shares 3 Mortis dice",
            self.units[j].name()
        ));
        true
    }
}
