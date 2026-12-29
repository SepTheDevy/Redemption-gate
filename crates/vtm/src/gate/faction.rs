//! Whom an enemy fights for. A faction has plans, blows and powers it
//! prefers, a habit of its own and one weakness that a player can find and
//! use. None of it touches traits or health, and whatever helps an enemy is
//! said in the log.

use super::*;
use choice::Why;
use discipline::Gift;
use instinct::Intent;
use pack::Scheme;
use vtm_game::rpg::dark_ages::Damage;

/// Torchlight reaches this far in a fight.
const LIGHT: f32 = 4. * METRE;
/// This far from every friend, a hero stands alone.
const ALONE: f32 = 5. * METRE;
/// Knights this close cover each other's backs.
const SHOULDER: f32 = 2. * METRE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Faction {
    Beasts,
    Tzimisce,
    Nosferatu,
    Cappadocians,
    Tremere,
    Watch,
    Lasombra,
    Teutons,
    Leopold,
    Setites,
    Wraiths,
    Sabbat,
    Giovanni,
    Ventrue,
}

impl Faction {
    pub(super) fn name(self) -> &'static str {
        use Faction::*;
        match self {
            Beasts => "Beasts",
            Tzimisce => "Tzimisce",
            Nosferatu => "Nosferatu",
            Cappadocians => "Cappadocians",
            Tremere => "Tremere",
            Watch => "Night watch",
            Lasombra => "Lasombra",
            Teutons => "Teutonic Knights",
            Leopold => "Society of Leopold",
            Setites => "Followers of Set",
            Wraiths => "Wraiths",
            Sabbat => "Sabbat",
            Giovanni => "Giovanni",
            Ventrue => "Ventrue guards",
        }
    }

    /// How it fights and what to do about it, for the enemy sheet.
    ///
    /// Without a torch in the party's bags it names another counter.
    pub(super) fn hint(self, torch: bool) -> &'static str {
        use Faction::*;
        match self {
            Beasts if !torch => "They pick off strays. Stay close together.",
            Nosferatu if !torch => "They strike, then slip behind you. Hold one and it can't.",
            Lasombra if !torch => "Shadows spoil your aim from afar. Fight them hand to hand.",
            Setites if !torch => "Their gaze freezes one hero. Keep the others ready.",
            Beasts => "They pick off strays and keep away from a lit torch.",
            Tzimisce => "Kill the master and its creatures strike at whatever is closest.",
            Nosferatu => "They strike, then slip behind you. Torchlight stops both.",
            Cappadocians => "Bring down their last master and the risen dead crumble.",
            Tremere => "They throw fire again and again. It needs room, so corner or hold them.",
            Watch => "They hold together. A show of power shakes them.",
            Lasombra => "Shadows hide them. A lit torch tears the shadows apart.",
            Teutons => "Side by side they have no open back. Pull them apart.",
            Leopold => "One pins, one drives the stake. Stop either one.",
            Setites => "Their gaze freezes one hero. Torchlight dazzles them.",
            Wraiths => "Each haunts one hero and never helps another.",
            Sabbat => "They only attack. Hold one and the pack comes for you.",
            Giovanni => "Kill one and the family rages, careless of its own safety.",
            Ventrue => "The guards shield their officer. Their gunmen aim for the weapon arm.",
        }
    }

    /// How much it likes a plan. A plan to press with parts to hand out is
    /// to seize one hero for another to strike.
    pub(super) fn plan(self, scheme: Scheme, seize: bool) -> f32 {
        use Faction::*;
        use Scheme::*;
        match (self, scheme) {
            (Beasts, Isolate) => 1.6,
            (Beasts, Hold | Protect) => 0.2,
            (Tzimisce, Press) if seize => 1.4,
            (Tzimisce, Hold | Withdraw) => 0.4,
            (Nosferatu, Isolate) => 1.6,
            (Nosferatu, Withdraw) => 1.3,
            (Nosferatu, Hold) => 0.4,
            (Cappadocians, Protect) => 1.6,
            (Cappadocians, Isolate) => 0.5,
            (Tremere, Protect) => 1.5,
            (Tremere, Isolate) => 0.6,
            (Watch, Hold | Withdraw) => 1.4,
            (Watch, Isolate) => 0.5,
            (Lasombra, Press) if seize => 1.5,
            (Lasombra, Isolate) => 1.3,
            (Teutons, Hold | Protect) => 1.6,
            (Teutons, Isolate | Withdraw) => 0.5,
            (Teutons, Press) if seize => 0.5,
            (Leopold, Press) if seize => 1.7,
            (Leopold, Withdraw) => 1.3,
            (Setites, Isolate | Protect) => 1.3,
            (Setites, Press) if seize => 1.2,
            (Wraiths, Press) if !seize => 1.,
            (Wraiths, _) => 0.1,
            (Sabbat, Press) if seize => 1.3,
            (Sabbat, Hold | Protect | Withdraw) => 0.1,
            (Giovanni, Hold) => 1.6,
            (Giovanni, Isolate) => 0.6,
            (Ventrue, Protect) => 1.6,
            (Ventrue, Hold) => 1.4,
            (Ventrue, Isolate) => 0.6,
            _ => 1.,
        }
    }

    /// How much it likes a blow.
    pub(super) fn blow(self, kind: Attack) -> f32 {
        use Attack::{Great, Sweep, Tackle};
        use Faction::*;
        let zone = kind.aimed().map(|x| x.1);
        let head = matches!(zone, Some(Location::Head));
        let arm = matches!(zone, Some(Location::Arm));
        let leg = matches!(zone, Some(Location::Leg));
        match self {
            Beasts if leg => 1.4,
            Tzimisce if matches!(kind, Great | Tackle) => 1.4,
            Nosferatu if leg || kind == Sweep => 1.4,
            Cappadocians if zone.is_some() || matches!(kind, Great | Sweep | Tackle) => 0.5,
            Watch if kind == Sweep => 1.5,
            Lasombra if head => 1.4,
            Teutons if kind == Great => 1.3,
            Leopold if leg => 1.3,
            Setites if arm => 1.2,
            Sabbat if head || matches!(kind, Great | Tackle) => 1.5,
            Giovanni if leg => 1.6,
            Giovanni if arm => 1.3,
            Ventrue if arm => 1.7,
            _ => 1.,
        }
    }

    /// How much it likes a power.
    pub(super) fn gift(self, gift: Gift) -> f32 {
        use Faction::*;
        match (self, gift) {
            (Tremere, Gift::Flame) => 1.4,
            (Setites, Gift::Gaze) => 1.5,
            (Ventrue, Gift::Awe | Gift::Fear) => 1.3,
            (Cappadocians, Gift::Rigor) => 1.3,
            (Sabbat, Gift::Call | Gift::Rage) => 0.7,
            _ => 1.,
        }
    }

    /// The order for a plan in its own words. The watch, beasts and the dead
    /// have none.
    pub(super) fn order(self, scheme: Scheme, hero: &str) -> Option<String> {
        use Faction::*;
        use Scheme::*;
        let line = match (self, scheme) {
            (Tzimisce, Press) => "Hold {} still! I have work to do on that flesh.",
            (Tzimisce, Hold) => "Let them come to my table!",
            (Tzimisce, Protect) => "Flesh of mine, to me!",
            (Tzimisce, Isolate) => "Tear {} loose from the herd!",
            (Tzimisce, Withdraw) => "Back to the pits!",
            (Nosferatu, Press) => "Drag {} down into the dark!",
            (Nosferatu, Hold) => "Hush. Let them come to us.",
            (Nosferatu, Protect) => "Keep the light off me!",
            (Nosferatu, Isolate) => "{} strays. Take them in the dark.",
            (Nosferatu, Withdraw) => "Into the tunnels!",
            (Cappadocians, Press) => "Dead hands, take {}!",
            (Cappadocians, Hold) => "The dead are patient. So are we.",
            (Cappadocians, Protect) => "Rise, and stand before me!",
            (Cappadocians, Isolate) => "Part {} from the living!",
            (Cappadocians, Withdraw) => "Back among the tombs!",
            (Tremere, Press) => "Hold {} in place. I need only a moment.",
            (Tremere, Hold) => "Stay behind the wards. Let them come.",
            (Tremere, Protect) => "Keep them off me while I work!",
            (Tremere, Isolate) => "Cut {} off. One subject at a time.",
            (Tremere, Withdraw) => "Back to the inner circle!",
            (Lasombra, Press) => "Shadows, hold {} fast!",
            (Lasombra, Hold) => "We wait in the dark. They must come to us.",
            (Lasombra, Protect) => "Close ranks around me!",
            (Lasombra, Isolate) => "Let the dark have {}!",
            (Lasombra, Withdraw) => "The night hides us. Back!",
            (Teutons, Press) => "Seize {}, in God's name!",
            (Teutons, Hold) => "Shields together! Not one step back!",
            (Teutons, Protect) => "Guard your commander!",
            (Teutons, Isolate) => "Drive {} away from the rest!",
            (Teutons, Withdraw) => "Fall back in order! Face them!",
            (Leopold, Press) => "Pin {}! The stake is ready!",
            (Leopold, Hold) => "Stand fast! God is with us!",
            (Leopold, Protect) => "Cover the brother!",
            (Leopold, Isolate) => "Split {} from the pack!",
            (Leopold, Withdraw) => "Abort! Everybody out!",
            (Setites, Press) => "Coil around {}!",
            (Setites, Hold) => "Wait. The serpent strikes last.",
            (Setites, Protect) => "Shield the temple!",
            (Setites, Isolate) => "Lure {} away from the light!",
            (Setites, Withdraw) => "Shed this skin! Back!",
            (Sabbat, Press) => "Hold {} down! Rip them open!",
            (Sabbat, Hold) => "Let them come and bleed!",
            (Sabbat, Protect) => "Touch me and the pack eats you!",
            (Sabbat, Isolate) => "{} is ours! Cut the rest off!",
            (Sabbat, Withdraw) => "Back! We feed later!",
            (Giovanni, Press) => "Grab {}! Make it hurt!",
            (Giovanni, Hold) => "Cover the doors! Nobody gets through!",
            (Giovanni, Protect) => "Look after the family!",
            (Giovanni, Isolate) => "Get {} away from the others!",
            (Giovanni, Withdraw) => "Out the back! Move!",
            (Ventrue, Press) => "Get hold of {}. Do it now.",
            (Ventrue, Hold) => "Hold your position. That's an order.",
            (Ventrue, Protect) => "You're paid to stand in front of me. Do it!",
            (Ventrue, Isolate) => "Separate {} from the others.",
            (Ventrue, Withdraw) => "We're leaving. Cover the exit.",
            (Beasts | Watch | Wraiths, _) => return None,
        };
        Some(line.replace("{}", hero))
    }
}

impl Unit {
    /// Only Maqqabah fights for nobody.
    pub(super) fn faction(&self) -> Option<Faction> {
        use Faction::*;
        use Resident as R;
        let r = match self.kind {
            Kind::Christof => return None,
            Kind::Rat | Kind::Leader => return Some(Beasts),
            Kind::Szlachta | Kind::Captain | Kind::WarGhoul | Kind::Ahzra => {
                return Some(Tzimisce);
            }
            Kind::Knight => return Some(Watch),
            Kind::Resident(r) => r,
        };
        Some(match r {
            R::Maqqabah => return None,
            R::Hellhound | R::Wolf | R::Spider | R::SewerSpider | R::Alligator | R::Viper => Beasts,
            R::Vukodlak
            | R::Zulo
            | R::BoneWarden
            | R::WarBeast
            | R::Sculpted
            | R::Vozhd
            | R::RevenantGuard
            | R::TzimFledgling
            | R::TzimNeonate
            | R::TzimElder => Tzimisce,
            R::Whisper
            | R::Stalker
            | R::Cutpurse
            | R::Ravager
            | R::Hewer
            | R::Warden
            | R::Thrall
            | R::Vaclav
            | R::Stowaway
            | R::StowawayElder => Nosferatu,
            R::Archivist
            | R::Curator
            | R::Cantor
            | R::Buried
            | R::Adept
            | R::Corpse
            | R::BoneSword
            | R::BoneGreat
            | R::BoneBow
            | R::Mercurio => Cappadocians,
            R::Hopper
            | R::VileHopper
            | R::BroodHopper
            | R::Apprentice
            | R::Magus
            | R::Sorcerer
            | R::Regent
            | R::Gargoyle
            | R::Ardan
            | R::Virstania
            | R::Etrius => Tremere,
            R::WatchBlade | R::WatchPole | R::WatchBow => Watch,
            R::SwordGhoul | R::GreatGhoul | R::BowGhoul | R::AxeGhoul | R::DarkHunter => Lasombra,
            R::TeutonSword | R::TeutonHammer | R::TeutonMace | R::RedKnight | R::BlackKnight => {
                Teutons
            }
            R::ShockAide
            | R::Incinerator
            | R::LeopoldGuard
            | R::StakeAide
            | R::StakeHunter
            | R::HolyAide
            | R::Allatius
            | R::LeopoldAide => Leopold,
            R::Cobra
            | R::Cultist
            | R::SerpentBlade
            | R::SerpentFire
            | R::SerpentGun
            | R::Grenadier
            | R::Harpoon
            | R::Lucretia => Setites,
            R::Wraith | R::OldWraith | R::Entombed => Wraiths,
            R::DockSabbat | R::SewerGun | R::SewerLauncher | R::Underprince => Sabbat,
            R::GioRevolver
            | R::GioRifle
            | R::GioAuto
            | R::GioPipe
            | R::GioBat
            | R::GioFist
            | R::GioSaw
            | R::GioStake
            | R::GioRocket => Giovanni,
            R::VenPistol
            | R::VenShot
            | R::VenPipe
            | R::VenBat
            | R::VenSaw
            | R::VenFire
            | R::ModernOrsi => Ventrue,
        })
    }

    fn of(&self, faction: Faction) -> bool {
        self.faction() == Some(faction)
    }

    /// Made or raised the creatures that fight for it.
    fn master(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Captain
                | Kind::Resident(
                    TzimFledgling
                        | TzimNeonate
                        | TzimElder
                        | Archivist
                        | Curator
                        | Cantor
                        | Buried
                        | Adept
                        | Mercurio
                )
        )
    }

    /// Fights on somebody else's will.
    fn thrall(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Szlachta
                | Kind::WarGhoul
                | Kind::Resident(
                    WarBeast | Sculpted | BoneWarden | Corpse | BoneSword | BoneGreat | BoneBow
                )
        )
    }

    /// The others count on it like on a leader.
    pub(super) fn mainstay(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Resident(StakeAide | StakeHunter | ShockAide | VenPipe | VenBat | VenSaw)
        )
    }
}

/// Who stands where.
impl Gate {
    /// The colours most of a group fights under.
    pub(super) fn banner(&self, pack: &[usize]) -> Option<Faction> {
        let of = |f| pack.iter().filter(|&&i| self.units[i].of(f)).count();
        pack.iter()
            .rev()
            .filter_map(|&i| self.units[i].faction())
            .max_by_key(|&f| of(f))
    }

    /// A lit torch in a hero's hand reaches this spot.
    pub(super) fn torchlit(&self, at: Pos) -> bool {
        (0..self.team()).any(|i| {
            let u = &self.units[i];
            u.alive() && self.kit_bag(i).lit && distance(u.at, at) <= LIGHT
        })
    }

    /// Two knights side by side leave no open back.
    pub(super) fn shielded(&self, i: usize) -> bool {
        let u = &self.units[i];
        i >= self.team() && u.of(Faction::Teutons) && !u.condition.prone && self.beside(i, u.at)
    }

    /// Another knight stands right beside this place.
    pub(super) fn beside(&self, who: usize, at: Pos) -> bool {
        self.standing().any(|x| {
            let u = &self.units[x];
            x != who
                && u.of(Faction::Teutons)
                && !u.condition.prone
                && distance(u.at, at) <= SHOULDER
        })
    }

    /// Dice for striking an enemy from the side or from behind.
    pub(super) fn open_side(&self, who: usize, to: usize) -> u8 {
        if self.shielded(to) {
            return 0;
        }
        let u = &self.units[to];
        let dice = u.condition.flank(self.units[who].at, u.at);
        // Emeralds close it as well, the wearer's or those of a neighbour.
        if dice > 0 && self.hedged(who, to).is_some() {
            return 0;
        }
        dice
    }

    /// Out for blood after a death in the family.
    pub(super) fn furious(&self, i: usize) -> bool {
        self.units[i].condition.nerve.fury >= self.round.max(1)
    }

    /// Dice its faction gives an enemy's attack, and dice it takes away.
    pub(super) fn zeal(&self, who: usize) -> (u8, u8) {
        if who < self.team() {
            return (0, 0);
        }
        let u = &self.units[who];
        let dazzled = u.of(Faction::Setites) && self.torchlit(u.at);
        (
            u8::from(self.furious(who)),
            u8::from(u.condition.nerve.adrift) + u8::from(dazzled),
        )
    }

    /// This hero has an enemy in its grip.
    fn holds(&self, hero: usize) -> bool {
        let rules = match hero.checked_sub(1) {
            None => Some(&self.rules),
            Some(n) => self.turns.get(n).map(|t| &t.rules),
        };
        rules
            .and_then(|r| r.grip)
            .is_some_and(|g| g.holder != g.foe)
    }

    /// Strikes and then works its way behind its target, except in the light.
    pub(super) fn slips(&self, who: usize) -> bool {
        self.units[who].of(Faction::Nosferatu)
            && !self.first_steps()
            && !self.torchlit(self.units[who].at)
    }
}

/// What a faction makes of a fight.
impl Gate {
    /// How it rates a hero: a factor and the reason.
    pub(super) fn mark(&self, n: usize, i: usize) -> Option<(f32, Why)> {
        use Faction::*;
        let (u, v) = (&self.units[n], &self.units[i]);
        let away = |t: usize| distance(u.at, self.units[t].at);
        let others = || (0..self.team()).filter(|&t| t != i && self.units[t].alive());
        let nearest = || others().all(|t| away(i) <= away(t));
        let faction = u.faction()?;
        if u.condition.nerve.adrift {
            return Some((if nearest() { 4. } else { 0.25 }, Why::Blindly));
        }
        if faction == Beasts && self.kit_bag(i).lit {
            return Some((0.35, Why::Torch));
        }
        if self.first_steps() {
            return None;
        }
        let alone = || {
            others().next().is_some() && others().all(|t| distance(v.at, self.units[t].at) >= ALONE)
        };
        match faction {
            Beasts | Nosferatu if alone() => Some((1.4, Why::Strays)),
            Tzimisce if u.thrall() && nearest() => Some((1.5, Why::Nearest)),
            Setites if v.hostile().threatens() => Some((0.3, Why::Frozen)),
            Wraiths if u.condition.quarry.is_some_and(|q| Some(q.1) == v.person) => {
                Some((1.6, Why::Haunts))
            }
            Sabbat if self.holds(i) => Some((1.8, Why::Rescue)),
            _ => None,
        }
    }

    /// The stance a faction takes whatever the plan says.
    pub(super) fn custom(&self, i: usize, leading: usize, contact: bool) -> Option<(Intent, Why)> {
        use Faction::*;
        if self.first_steps() {
            return None;
        }
        let u = &self.units[i];
        let faction = u.faction()?;
        let servants = || {
            u.master()
                && !u.unyielding()
                && !contact
                && self
                    .standing()
                    .any(|x| self.units[x].thrall() && self.units[x].of(faction))
        };
        let before = u.condition.intent;
        match faction {
            Sabbat if u.f.wound_level() < 4 => Some((Intent::Press, Why::Reckless)),
            Giovanni if self.furious(i) => Some((Intent::Press, Why::Revenge)),
            Cappadocians if servants() => Some((Intent::Guard, Why::Servants)),
            Tzimisce if self.round == 1 && servants() => Some((Intent::Guard, Why::Servants)),
            Nosferatu
                if leading > 0 && self.round > 1 && before == Intent::Press && self.slips(i) =>
            {
                Some((Intent::Circle, Why::Slips))
            }
            Setites
                if leading > 0
                    && self.round == 1
                    && !contact
                    && u.gifts().contains(&Gift::Gaze) =>
            {
                Some((Intent::Circle, Why::Gazes))
            }
            _ => None,
        }
    }

    /// How many of the risen dead crumble with this enemy, the last of their
    /// masters.
    pub(super) fn binds(&self, i: usize) -> usize {
        let u = &self.units[i];
        let kin = |k: &usize| self.units[*k].of(Faction::Cappadocians);
        if !(u.master() && kin(&i))
            || self
                .standing()
                .filter(kin)
                .any(|k| k != i && self.units[k].master())
        {
            return 0;
        }
        self.standing()
            .filter(kin)
            .filter(|&k| self.units[k].thrall())
            .count()
    }

    /// What a death means to the others of its faction.
    pub(super) fn feel_kin(&mut self, fallen: usize) {
        use Faction::*;
        let dead = &self.units[fallen];
        let Some(faction) = dead.faction() else {
            return;
        };
        let (name, master) = (dead.name().to_owned(), dead.master());
        let kin: Vec<usize> = self
            .standing()
            .filter(|&i| i != fallen && self.units[i].of(faction))
            .collect();
        match faction {
            Tzimisce | Cappadocians if master => {
                if kin.iter().any(|&i| self.units[i].master()) {
                    return;
                }
                let risen = faction == Cappadocians;
                let mut lost = false;
                for i in kin {
                    let u = &mut self.units[i];
                    if !u.thrall() {
                        continue;
                    }
                    lost = true;
                    if risen {
                        let whole = u.f.health();
                        u.f.injure(Damage::Aggravated, whole);
                    } else {
                        u.condition.nerve.adrift = true;
                    }
                }
                if lost && risen {
                    self.log(format!(
                        "Nothing binds the risen dead without {name}. They crumble."
                    ));
                } else if lost {
                    self.log(format!(
                        "Without {name} the creatures strike at whatever is closest."
                    ));
                }
            }
            Giovanni => {
                let killer = self.units[HERO].person;
                let round = self.round + 1;
                for &i in &kin {
                    let c = &mut self.units[i].condition;
                    c.grudge = killer.or(c.grudge);
                    c.nerve.fury = round;
                }
                if let Some(&i) = kin.iter().find(|&&i| self.units[i].speaks()) {
                    let line = "That was family! You pay for that!";
                    self.log(format!("{}: \"{line}\"", self.units[i].name()));
                    self.sound
                        .voices
                        .ask(&self.units[i], acoustics::Line::Order);
                }
            }
            _ => {}
        }
    }

    /// A hero's power seen by mortals who never saw one before.
    pub(super) fn feel_awe(&mut self, who: usize) {
        if who >= self.team() || self.phase == Phase::Explore {
            return;
        }
        let mut shaken = None;
        for i in self.standing().collect::<Vec<_>>() {
            if !self.units[i].of(Faction::Watch) {
                continue;
            }
            let round = self.round;
            let n = &mut self.units[i].condition.nerve;
            if !std::mem::replace(&mut n.awed, true) {
                n.shock = (n.shock + 1).min(nerve::Nerve::MOST);
                n.last = round;
                shaken.get_or_insert(i);
            }
        }
        if let Some(i) = shaken {
            self.log(format!(
                "{} makes the sign of the cross. Mortals fear what they have just seen.",
                self.units[i].name()
            ));
        }
    }

    /// What to do about a faction, with what the party carries.
    pub(super) fn advice(&self, faction: Faction) -> &'static str {
        faction.hint((0..self.team()).any(|i| self.kit_bag(i).count(Item::Torch) > 0))
    }

    /// Says who the enemy is when a fight starts, and later, once a fight,
    /// what a player has just done right.
    pub(super) fn tell_weakness(&mut self) {
        use Faction::*;
        if self.round == 1 {
            let mut met = Vec::new();
            for i in self.standing().filter(|&i| self.units[i].boss().is_none()) {
                met.extend(self.units[i].faction().filter(|f| !met.contains(f)));
            }
            for faction in met {
                self.log(format!("{}. {}", faction.name(), self.advice(faction)));
            }
        }
        let mut told = Vec::new();
        for i in self.standing().collect::<Vec<_>>() {
            let u = &self.units[i];
            let Some(faction) = u.faction() else {
                continue;
            };
            if u.condition.nerve.told {
                told.push(faction);
            }
            if told.contains(&faction) {
                continue;
            }
            let name = u.name();
            let lit = self.torchlit(u.at);
            let line = match faction {
                Beasts if lit => format!("{name} shrinks back from the torch."),
                Nosferatu if lit => format!("The torch leaves {name} nowhere to hide."),
                Setites if lit => format!("{name} flinches from the torchlight."),
                Teutons if self.shielded(i) => {
                    format!("{name} stands shoulder to shoulder with another knight.")
                }
                _ => continue,
            };
            told.push(faction);
            self.units[i].condition.nerve.told = true;
            self.log(line);
        }
    }

    /// Torchlight ends Shadow Play.
    pub(super) fn tear_shadows(&mut self) {
        for i in self.standing().collect::<Vec<_>>() {
            let u = &self.units[i];
            let dark = u.of(Faction::Lasombra) && u.hostile().active(Gift::Shadow);
            if dark && self.torchlit(u.at) {
                self.log(format!(
                    "The torchlight tears the shadows around {} apart.",
                    self.units[i].name()
                ));
                self.units[i].hostile_mut().torn = true;
            }
        }
    }
}

/// Fire.
impl Gate {
    /// A Tremere can burn again after a round. Everybody else is done with a
    /// power once it was used.
    pub(super) fn used_up(&self, who: usize, gift: Gift) -> bool {
        let u = &self.units[who];
        let again = gift == Gift::Flame && u.of(Faction::Tremere) && !self.first_steps();
        u.hostile().raised(gift) && !(again && self.round >= u.hostile().burnt + 2)
    }

    /// Too close to a hero to throw fire. A master burns at any distance.
    pub(super) fn cramped(&self, who: usize) -> bool {
        let u = &self.units[who];
        u.of(Faction::Tremere) && !u.unyielding() && self.range(who) <= self.reach(who)
    }
}

#[cfg(test)]
mod tests;
