//! Derive HUD effects from the owner’s current turn and character sheet.
//! No second timer or list survives an end of turn, a handoff, or a load.
use super::{canvas::*, vitae::Power, *};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Active,
    Passive,
    Ready,
}

/// This badge prints its number inside the sentence, see `explain`.
const STRIDE: &str = "Long stride";

#[derive(Clone, Copy)]
pub(super) struct Badge {
    pub(super) icon: &'static str,
    pub(super) title: &'static str,
    detail: &'static str,
    rank: u8,
    state: State,
}

impl Badge {
    pub(super) fn active(self) -> bool {
        self.state == State::Active
    }
    pub(super) fn label(self) -> String {
        if self.rank > 0 {
            format!("{}  {}", self.title, self.rank)
        } else {
            self.title.into()
        }
    }
    pub(super) fn explain(self, u: &Unit) -> String {
        use discipline::Art::*;
        if self.title == STRIDE {
            return format!("+{} m on the next move", self.rank);
        }
        let m = &u.condition.powers.magic;
        if let Some((source, rounds)) = m.awe
            && self.title == Awe.label()
        {
            let time = if rounds == 1 {
                "this round"
            } else {
                "2 rounds"
            };
            return format!("-2 attack dice vs {}   /   {time}", source.name());
        }
        if let Some(v) = m.influence
            && self.title == v.art.label()
        {
            return match v.art {
                Summon => format!("Drawn toward {}", v.source.name()),
                Charm => "Stands down until hurt or released".into(),
                _ if v.strength >= 3 => "Cowers on the next action".into(),
                _ if v.strength == 1 => "-1 attack die".into(),
                _ => format!("-{} attack dice", v.strength),
            };
        }
        self.detail.into()
    }

    pub(super) fn state_text(self) -> &'static str {
        match self.state {
            State::Active => "Active",
            State::Passive => "Passive",
            State::Ready => "Inactive",
        }
    }
}

/// One lasting effect in finished words, for the new screen.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Effect {
    pub icon: &'static str,
    pub label: String,
    pub text: String,
    pub state: &'static str,
    pub rank: u8,
    pub active: bool,
}

impl Gate {
    /// Everything that lasts on one fighter, active things first.
    pub(super) fn effects(&self, i: usize) -> Vec<Effect> {
        let told = |b: Badge| Effect {
            icon: b.icon,
            label: b.label(),
            text: b.explain(&self.units[i]),
            state: b.state_text(),
            rank: b.rank,
            active: b.state == State::Active,
        };
        self.buffs(i).into_iter().map(told).collect()
    }
    // Use the same live list for the initiative rail, target tooltip and plate.
    // The effect just applied by the party takes precedence over an enemy stance.
    pub(super) fn foe_effects(&self, i: usize) -> Vec<Badge> {
        if i < self.team() {
            return Vec::new();
        }
        let mut list = self.buffs(i);
        list.retain(|b| b.state == State::Active);
        list
    }

    pub(super) fn buffs(&self, i: usize) -> Vec<Badge> {
        use State::*;
        let Some(u) = self
            .units
            .get(i)
            .filter(|u| u.alive() && !u.dormant() && !u.unseen())
        else {
            return Vec::new();
        };
        if i >= self.team() && self.hud.views.visible.get(i) != Some(&true) {
            return Vec::new();
        }
        let mut badges = Vec::with_capacity(7);
        let mut add = |icon, title, detail, rank, state| {
            badges.push(Badge {
                icon,
                title,
                detail,
                rank,
                state,
            })
        };
        let f = u.f;
        for g in u.condition.imprint.ready() {
            add(
                if g.rare() {
                    "sapphiresIcon"
                } else {
                    "rubiesIcon"
                },
                u.condition.imprint.name(g),
                g.held(i >= self.team()),
                0,
                Active,
            );
        }
        let mut paid = false;
        if let Some(person) = u.person {
            let (v, r, aim) = if i == HERO {
                (self.campaign.vitae(), &self.rules, self.aim)
            } else if let (Some(m), Some(t)) =
                (self.campaign.party.others.get(i - 1), self.turns.get(i - 1))
            {
                (m.vitality, &t.rules, t.aim)
            } else {
                return Vec::new();
            };
            if let Some(v) = v {
                if v.eyes {
                    add(
                        discipline::Art::Eyes.icon(),
                        "Eyes of the Beast",
                        "Night sight up to 21 m",
                        0,
                        Active,
                    );
                }
                if v.strength > 0 {
                    add(
                        Power::Strength.icon(),
                        "Blood strength",
                        "Extra Strength this scene",
                        v.strength,
                        Active,
                    );
                }
                if v.feral {
                    if f.weapon == Weapon::Feral {
                        add(
                            Power::Feral.icon(),
                            "Feral Weapons",
                            "Claws deal aggravated damage",
                            0,
                            Active,
                        );
                    } else {
                        add(
                            Power::Feral.icon(),
                            "Feral Weapons",
                            "Sheathe your weapon to use claws",
                            0,
                            Ready,
                        );
                    }
                }
                if self.heightened(person) {
                    add(
                        Power::Senses.icon(),
                        "Heightened Senses",
                        "Double sight range when selected",
                        0,
                        Active,
                    );
                }
                let n = self.servants(person);
                if n > 0 {
                    add(
                        Power::Hordes.icon(),
                        "Shambling Hordes",
                        "Servants in this area",
                        n as u8,
                        Active,
                    );
                }
                if r.fortified && f.fortitude > 0 {
                    paid = true;
                    add(
                        Power::Fortitude.icon(),
                        "Fortitude",
                        "Automatic soak for this attack",
                        f.fortitude,
                        Active,
                    );
                }
            }
            if r.pain {
                add(
                    "FortitudeIcon",
                    "Ignore pain",
                    "Ignore wound penalties this turn",
                    0,
                    Active,
                );
            }
            if r.willpower {
                add(
                    "trueFaithIcon",
                    "Willpower",
                    "One automatic success reserved",
                    0,
                    Active,
                );
            }
            let dice = aim.map_or(0, |(_, turns)| self.aim_dice(i, turns));
            if dice > 0 {
                add(
                    "TrueSightIcon",
                    "Aim",
                    "Bonus on your next shot",
                    dice,
                    Active,
                );
            }
            if i == HERO && self.rules.sneaking {
                if self.in_shadow() {
                    add(
                        Power::Unseen.icon(),
                        "Unseen Presence",
                        "Unseen until you attack or interact",
                        0,
                        Active,
                    );
                } else if self.silence() {
                    add(
                        "CloakOfShadowsIcon",
                        "Silence of Death",
                        "Sound suppressed within 7 m",
                        0,
                        Active,
                    );
                } else {
                    add(
                        "CloakOfShadowsIcon",
                        "Hiding",
                        "Reduced detection range",
                        0,
                        Active,
                    );
                }
            }
        }
        {
            use discipline::Art::*;
            let m = &u.condition.powers.magic;
            let w = u.wild();
            let t = u.thought();
            let z = u.rites();
            for (show, art, tip, n) in [
                (
                    t.mask > 0,
                    Mask,
                    "Reduced attack dice on the next hit",
                    t.mask,
                ),
                (t.shelter(), Vanish, "Hidden until the cloak breaks", 0),
                (t.fade > 0, Vanish, "Fewer attack dice against you", 2),
                (
                    t.memory > 0,
                    Touch,
                    "Extra defense against the next attack",
                    t.memory,
                ),
                (
                    t.sight > 0,
                    Flight,
                    "Forewarned by an astral scout",
                    t.sight,
                ),
                (t.exposed, Invade, "Cannot defend the next attack", 0),
                (
                    m.majesty > 0,
                    Majesty,
                    "Courage required to attack",
                    m.majesty,
                ),
                (
                    m.awe.is_some(),
                    Awe,
                    "Fewer attack dice against the caster",
                    0,
                ),
                (w.obey, Whisper, "Waits instead of acting", 0),
                (w.swarm > 0, Call, "Defense difficulty +2", w.swarm),
                (w.rage > 0, Unleash, "More attack dice. No defense", w.rage),
                (w.pacified > 0, Song, "Powers silenced", w.pacified),
                (w.wolf, WolfForm, "Claws and double movement", 0),
                (z.acid, Acid, "Aggravated unarmed damage", 0),
                (
                    z.ward > 0,
                    Seal,
                    "Attack dice blocked on the next hit",
                    z.ward,
                ),
                (z.familiar, Familiar, "One extra defense die", 0),
                (z.possessed, Possess, "Stronger servants", 0),
                (z.decay, Decay, "Weakened equipment", 0),
                (z.bent > 0, Gnarl, "No parry or block", z.bent),
                (z.wither > 0, Atrophy, "Weakened attacks", z.wither),
            ] {
                if show {
                    add(art.icon(), art.label(), tip, n, Active);
                }
            }
            if let Some(e) = m.influence {
                add(
                    e.art.icon(),
                    e.art.label(),
                    "Under supernatural influence",
                    e.rounds,
                    Active,
                );
            }
            if let Some(art) = w.shelter {
                add(art.icon(), art.label(), "Until the next action", 0, Active);
            }
        }
        if u.condition.hobbled {
            add(
                Item::Basilisk.icon(),
                "Hobbled",
                "Half movement on the next move",
                0,
                Active,
            );
        }
        let c = &u.condition;
        if c.next_stride > 0 {
            add(Item::Runners.icon(), STRIDE, "", c.next_stride, Active);
        }
        if c.stumble {
            add(
                "quarterstaffIcon",
                "Stumbling",
                "One die less on the next attack",
                0,
                Active,
            );
        }
        let (now, next) = (self.round, self.round.saturating_add(1));
        if c.rise_slow == next {
            add(
                "vigorMortisIcon",
                "Slow rise",
                "-2 initiative next round",
                0,
                Active,
            );
        }
        // The plate of a foe says this beside its name.
        let lost = c.dazed == now || c.dazed > now && !self.keeps_next(i);
        if i < self.team() && now > 0 && lost {
            let text = if c.dazed == now {
                "Cannot act or defend this round"
            } else {
                "Cannot act or defend next round"
            };
            add("FlashIcon", "Dazed", text, 0, Active);
        }
        let birds = u.wild().swarm;
        for (icon, title, this, later, [once, soon, both]) in [
            (
                "BloodStaminaIcon",
                "Unbalanced",
                c.unbalanced_in(now),
                c.unbalanced_in(next),
                [
                    "+1 attack and defense difficulty this round",
                    "+1 attack and defense difficulty next round",
                    "+1 attack and defense difficulty for 2 rounds",
                ],
            ),
            // The ravens have a badge of their own for the rounds they cover.
            (
                "mirrorVisageIcon",
                "Distracted",
                c.distracted_in(now) && birds == 0,
                c.distracted_in(next) && birds < 2,
                [
                    "+2 defense difficulty this round",
                    "+2 defense difficulty next round",
                    "+2 defense difficulty for 2 rounds",
                ],
            ),
        ] {
            let text = match (this, later) {
                (true, true) => both,
                (true, false) => once,
                (false, true) => soon,
                _ => continue,
            };
            add(icon, title, text, 0, Active);
        }
        if u.condition.disarmed {
            add(
                "brassKnucklesIcon",
                "Disarmed",
                "Fights with bare hands until the battle ends",
                0,
                Active,
            );
        }
        if u.condition.nerve.mood == nerve::Mood::Shaken {
            add(
                discipline::Gift::Fear.icon(),
                "Shaken",
                "One attack die fewer. May break soon",
                0,
                Active,
            );
        }
        if u.condition.powers.opening > 0 {
            add(
                Power::Soul.icon(),
                "Exposed",
                "Bonus dice on the next incoming attack",
                u.condition.powers.opening,
                Active,
            );
        }
        // On the ground, held, blinded and limping, for everybody. The rest has
        // a line of its own above.
        for p in self.plights(i).into_iter().filter(|p| !p.icon.is_empty()) {
            add(p.icon, p.word, p.text, 0, Active);
        }
        if u.condition.powers.faded {
            add(
                Power::Unseen.icon(),
                "Vanish",
                "Two fewer attack dice against this target",
                2,
                Active,
            );
        }
        let m = u.hostile();
        if let Some(s) = m.spell {
            add(s.art.icon(), s.art.label(), s.effect(), s.left, Active);
        }
        use discipline::Gift;
        for (art, tip) in [
            (Gift::Skin, "Scales protect against claws"),
            (
                Gift::Shadow,
                "Ranged attacks against this ghoul at +1 difficulty",
            ),
            (Gift::Cold, "Ignores wound penalties"),
            (Gift::Maw, "Aggravated tongue lash"),
            (Gift::Shape, "Aggravated claws and double movement"),
        ] {
            if m.active(art) {
                add(art.icon(), art.label(), tip, art.rank(u).2, Active);
            }
        }
        if m.precision > 0 {
            add(
                Gift::Read.icon(),
                Gift::Read.label(),
                "Extra dice on next attack",
                m.precision,
                Active,
            );
        }
        if m.bone > 0 {
            add(
                Gift::Bone.icon(),
                Gift::Bone.label(),
                "Extra damage dice",
                m.bone,
                Active,
            );
        }
        if u.condition.cover > 0 {
            add(
                "ShieldCrossIcon",
                "Cover",
                "Harder to hit at range",
                u.condition.cover,
                Active,
            );
        }
        if f.potence > 0 {
            add(
                "PotenceIcon",
                "Potence",
                if u.condition.powers.potence {
                    "Automatic Strength successes this round"
                } else {
                    "Extra Strength dice"
                },
                f.potence,
                if u.condition.powers.potence {
                    Active
                } else {
                    Passive
                },
            );
        }
        if f.celerity > 0 {
            add(
                "CelerityIcon",
                "Celerity",
                if u.condition.powers.late {
                    "Extra physical action"
                } else if u.condition.powers.pending > 0 {
                    "Physical actions left after regular turns"
                } else {
                    "Dexterity, movement and initiative"
                },
                if u.condition.powers.speed > 0 {
                    u.condition.powers.pending + u8::from(u.condition.powers.late)
                } else {
                    f.celerity
                },
                if u.condition.powers.speed > 0 {
                    Active
                } else {
                    Passive
                },
            );
        }
        if !paid && f.fortitude > 0 {
            add(
                Power::Fortitude.icon(),
                "Fortitude",
                "Extra soak dice",
                f.fortitude,
                Passive,
            );
        }
        badges.sort_by_key(|b| b.state as u8);
        badges
    }

    /// The count tile owns the overflow, so narrow UI cannot lose an
    /// active effect. Badges are information only, never action bindings.
    pub(super) fn buff_row(
        &self,
        c: &mut Canvas,
        who: usize,
        [left, top, cols, rows]: Box2,
        side: i32,
    ) {
        let buffs = self.buffs(who);
        let capacity = (cols * rows) as usize;
        for (k, b) in buffs.iter().enumerate().take(capacity) {
            let x = left + (k as i32 % cols) * side;
            let y = top + (k as i32 / cols) * side;
            let r = [x, y, side, side];
            let hot = c.zone(r, Action::Block);
            let tint = match b.state {
                State::Active => MINT,
                State::Passive => SILVER,
                State::Ready => DIM,
            };
            let border = if hot {
                IVORY
            } else if b.state == State::Active {
                MINT
            } else {
                RIM
            };
            let inner = [x + 1, y + 1, side - 2, side - 2];
            c.rect(inner, if hot { 0xff382736 } else { 0xef0c0b10 });
            c.border(inner, border);
            if k + 1 == capacity && buffs.len() > capacity {
                c.center(
                    x + side / 2,
                    y + side / 2 + 4,
                    &format!("+{}", buffs.len() - k),
                    IVORY,
                    SMALL,
                );
                if hot {
                    c.tooltip(
                        r,
                        self.units[who].name(),
                        buffs[k..]
                            .iter()
                            .map(|b| format!("{}  /  {}", b.label(), b.state_text()))
                            .collect(),
                    );
                }
            } else {
                let value = if b.state == State::Ready { 0.52 } else { 1.3 };
                c.emblem(b.icon, [x + 2, y + 2, side - 4, side - 4], value, tint);
                if b.state == State::Active {
                    c.diamond(x + side - 4, y + side - 4, 4, INK);
                    c.diamond(x + side - 4, y + side - 4, 3, MINT);
                }
                if hot {
                    c.tooltip(
                        r,
                        b.label(),
                        vec![
                            format!("{}  /  {}", self.units[who].name(), b.state_text()),
                            b.explain(&self.units[who]),
                        ],
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badges_stay_with_their_owner_and_expire_with_the_live_effect() {
        let mut c = Campaign::default();
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        v.strength = 2;
        c.journey.vitae = Some(v);
        c.journey.story.fealty = 2;
        c.recruit_wilhem();
        let mut g = Gate::new(1, c, None);
        for i in 0..2 {
            let mut u = Unit::new(15 + i as i32, 100 + i, Kind::Christof, [0.; 3], 0);
            let c = g.campaign.sheet(i);
            u.person = Some(c.party.lead);
            u.f = Gate::equipped_fighter(&c, i as u8);
            u.engaged = true;
            g.units.push(u);
        }
        g.order = vec![0, 1];
        g.phase = Phase::Player;
        g.rules.willpower = true;
        let active = |g: &Gate, i| {
            g.buffs(i)
                .into_iter()
                .filter(|b| b.state == State::Active)
                .map(|b| b.label())
                .collect::<Vec<_>>()
        };
        let names = active(&g, 0);
        assert!(names.iter().any(|n| n == "Blood strength  2"));
        assert!(names.iter().any(|n| n == "Willpower"));
        assert!(active(&g, 1).is_empty());
        g.take_control(1);
        assert!(active(&g, 0).is_empty());
        assert_eq!(names, active(&g, 1));
        assert!(g.buffs(0).iter().any(|b| b.state == State::Passive));
        g.turns[0].rules.willpower = false;
        g.campaign.party.others[0]
            .vitality
            .as_mut()
            .unwrap()
            .strength = 0;
        assert!(active(&g, 1).is_empty());
        assert!(g.buffs(2).is_empty());
    }

    /// The trigger "Hit while a Discipline is active" and the badges agree.
    #[test]
    fn a_discipline_runs_as_long_as_its_own_badge_shows() {
        type Sets = fn(&mut Gate, usize);
        let runs: [(&str, Sets); 9] = [
            ("Heightened", |g, i| match i {
                0 => g.campaign.journey.vitae.as_mut().unwrap().eyes = true,
                _ => {
                    let v = &mut g.campaign.party.others[i - 1].vitality;
                    v.as_mut().unwrap().eyes = true;
                }
            }),
            ("Majesty", |g, i| {
                g.units[i].condition.powers.magic.majesty = 2;
            }),
            ("Mask", |g, i| g.units[i].thought_mut().mask = 2),
            ("Astral", |g, i| {
                let t = g.units[i].thought_mut();
                (t.sight, t.astral) = (1, true);
            }),
            ("Wolf", |g, i| g.units[i].wild_mut().wolf = true),
            ("Acid", |g, i| g.units[i].rites_mut().acid = true),
            ("Seal", |g, i| g.units[i].rites_mut().ward = 2),
            ("Familiar", |g, i| g.units[i].rites_mut().familiar = true),
            ("Possess", |g, i| g.units[i].rites_mut().possessed = true),
        ];
        let others: [(&str, Sets); 5] = [
            ("Nothing", |_, _| ()),
            ("Willpower", |g, i| g.rules_mut(i).willpower = true),
            ("Hobbled", |g, i| g.units[i].condition.hobbled = true),
            ("Decay", |g, i| g.units[i].rites_mut().decay = true),
            ("Rage", |g, i| g.units[i].wild_mut().rage = 2),
        ];
        let runs = runs.into_iter().map(|x| (x, true));
        let others = others.into_iter().map(|x| (x, false));
        for ((name, set), own) in runs.chain(others) {
            for i in 0..2 {
                let foe = Kind::Resident(Resident::BoneSword);
                let (mut g, _) = relics::tests::fight(&[foe]);
                let active = |g: &Gate| {
                    let b = g.buffs(i).into_iter();
                    b.filter(|b| b.state == State::Active).count()
                };
                let before = active(&g);
                assert!(!g.discipline_runs(i), "{name} {i}");
                set(&mut g, i);
                assert_eq!(g.discipline_runs(i), own, "{name} {i}");
                assert!(!g.discipline_runs(1 - i), "{name} {i}");
                assert_eq!(active(&g) > before, name != "Nothing", "{name} {i}");
            }
        }
    }

    /// The rifle's optic adds two dice. The badge, the glance and the gun
    /// tray all promise what the shot gets.
    #[test]
    fn aiming_promises_the_dice_that_the_shot_gets() {
        let guns = Gun::ALL.into_iter().map(|g| g.item());
        for item in guns.chain([Item::Bow]) {
            let (mut g, h) = choice::tests::company();
            g.turn = 0;
            g.target = Some(2);
            let b = &mut g.campaign.bag;
            b.add(item, 1);
            b.add(Item::Arrow, 10);
            assert!(b.worn(item) || b.equip(item));
            if let Some(gun) = item.gun() {
                b.add(gun.ammo(), 20);
                b.reload(gun);
            }
            b.ranged = true;
            g.refresh(&h);
            g.units[HERO].f.mods.firearms = 3;
            g.units[2].at = [6. * METRE, 0., 0.];
            let k = g.primary();
            let plain = g.attack_profile(k, 2).attack_pool(k);
            for turns in 1..=3 {
                g.aim = Some((2, turns));
                let gain = g.attack_profile(k, 2).attack_pool(k) - plain;
                assert!(gain >= turns, "{item:?}");
                let shown = |g: &Gate, i| {
                    g.buffs(i)
                        .into_iter()
                        .find(|b| b.title == "Aim")
                        .map(|b| b.rank)
                };
                assert_eq!(shown(&g, HERO), Some(gain), "{item:?}");
                g.take_control(1);
                assert_eq!(shown(&g, 1), Some(gain), "{item:?} of a companion");
                g.take_control(1);
                if turns == 3 {
                    g.aim = None;
                    let mut t = Tooltip {
                        source: [0; 4],
                        title: String::new(),
                        lines: vec![],
                        badge: None,
                        accent: 0,
                        more: None,
                        peek: None,
                    };
                    g.finish_tip(Action::Plan(Plan::Aim), &mut t, true);
                    let told = t.lines.join(" ");
                    assert!(
                        told.contains(&format!("Up to +{gain}.")),
                        "{item:?}: {told}"
                    );
                    assert!(told.contains("moved more than 7 m"), "{told}");
                    if let Some(gun) = item.gun() {
                        let tray = g.aim_tip(gun);
                        assert!(tray.contains(&format!("Up to {gain} dice")), "{tray}");
                    }
                }
            }
        }
    }

    /// Christof and a visible rat leader in a fight. The gifts wait on one of them.
    fn duel(who: usize, gifts: &[wonders::Gift]) -> Gate {
        let mut g = Gate::new(1, Campaign::default(), None);
        let mut u = Unit::new(15, 100, Kind::Christof, [0.; 3], 0);
        u.person = Some(g.campaign.party.lead);
        u.f = Gate::equipped_fighter(&g.campaign, 0);
        g.units.push(u);
        g.units
            .push(Unit::new(16, 101, Kind::Leader, [METRE, 0., 0.], 0));
        for u in &mut g.units {
            u.engaged = true;
        }
        g.hud.views.visible = vec![true; 2];
        g.round = 3;
        g.phase = Phase::Player;
        let primed = gifts.iter().fold(0u64, |n, &x| n | 1 << (x as u64));
        g.units[who].condition.imprint = serde_json::from_value(serde_json::json!({
            "spent": 0, "primed": primed, "last": 0
        }))
        .unwrap();
        g
    }
    fn told(g: &Gate, who: usize, title: &str) -> Option<String> {
        g.buffs(who)
            .into_iter()
            .find(|b| b.title == title)
            .map(|b| b.explain(&g.units[who]))
    }

    #[test]
    fn a_waiting_gift_is_described_for_the_one_who_holds_it() {
        use wonders::Gift;
        // Toll is what Last Dance and Saint's Ash leave on their own wearer.
        // The numbers come from the rules that use the gifts up.
        let mut g = duel(0, &[Gift::Lead, Gift::Rescue, Gift::Toll]);
        let mut f = g.units[0].f;
        let before = f.mods.attack_bonus;
        g.charm_attack(0, None, Attack::Strike, Default::default(), &mut f);
        g.charm_protection(0, false, &mut f);
        let text = |g: &Gate, x: Gift| told(g, 0, x.name()).unwrap();
        assert_eq!(
            text(&g, Gift::Lead),
            format!(
                "Your next hit roll gets +{} dice",
                f.mods.attack_bonus - before
            )
        );
        assert_eq!(
            text(&g, Gift::Rescue),
            format!("Wards the next {} damage", f.mods.charm.ward)
        );
        let toll = text(&g, Gift::Toll);
        let lost = -g.units[0].condition.imprint.initiative();
        assert_eq!(toll, format!("Lose {lost} initiative next round"));

        let g = duel(0, &[Gift::Hearth]);
        let mut f = g.units[0].f;
        g.charm_protection(0, false, &mut f);
        assert_eq!(
            text(&g, Gift::Hearth),
            format!("Wards the next {} damage", f.mods.charm.ward)
        );
        // Every other gift keeps the sentence of its rule.
        let g = duel(0, &[Gift::Edge]);
        assert_eq!(text(&g, Gift::Edge), Gift::Edge.effect());
    }

    #[test]
    fn a_waiting_gift_on_a_foe_speaks_of_the_foe() {
        use wonders::Gift;
        let g = duel(1, &[Gift::Toll]);
        assert_eq!(
            told(&g, 1, Gift::Toll.name()).unwrap(),
            "Foe loses 2 initiative next round"
        );
        assert!(told(&g, 0, Gift::Toll.name()).is_none());
    }

    #[test]
    fn every_waiting_gear_effect_has_a_badge_with_its_number() {
        for who in [0, 1] {
            let mut g = duel(who, &[]);
            for title in ["Long stride", "Stumbling", "Unbalanced", "Distracted"] {
                assert!(told(&g, who, title).is_none(), "{title}");
            }
            let metres = |g: &Gate| {
                let mut c = g.units[who].condition.clone();
                c.travel_budget(5., false) / METRE
            };
            let base = metres(&g);
            for n in 1..=4 {
                g.units[who].condition.next_stride = n;
                assert_eq!(metres(&g) - base, f32::from(n));
                assert_eq!(
                    told(&g, who, "Long stride").unwrap(),
                    format!("+{n} m on the next move")
                );
            }
            g.units[who].condition.travel_budget(5., false);
            assert!(told(&g, who, "Long stride").is_none());

            let dice = g.profile(who).mods.attack_penalty;
            g.units[who].condition.stumble = true;
            assert_eq!(g.profile(who).mods.attack_penalty - dice, 1);
            assert_eq!(
                told(&g, who, "Stumbling").unwrap(),
                "One die less on the next attack"
            );
        }
    }

    #[test]
    fn a_penalty_badge_names_the_rounds_it_covers() {
        for who in [0, 1] {
            let mut g = duel(who, &[]);
            let costs = |g: &Gate| {
                [
                    g.profile(who).mods.difficulty,
                    g.defending(1 - who, who, Defense::Dodge(0)).mods.difficulty,
                ]
            };
            let clean = costs(&g);
            let lines = |g: &Gate| ["Unbalanced", "Distracted"].map(|t| told(g, who, t));
            assert_eq!(lines(&g), [None, None]);

            let round = g.round;
            g.units[who].condition.unbalance(round);
            assert_eq!(costs(&g), clean);
            assert_eq!(
                lines(&g)[0].as_deref(),
                Some("+1 attack and defense difficulty next round")
            );
            g.round += 1;
            assert_eq!(costs(&g), clean.map(|n| n + 1));
            assert_eq!(
                lines(&g)[0].as_deref(),
                Some("+1 attack and defense difficulty this round")
            );
            let round = g.round;
            g.units[who].condition.unbalance(round);
            assert_eq!(
                lines(&g)[0].as_deref(),
                Some("+1 attack and defense difficulty for 2 rounds")
            );
            g.round += 2;
            assert_eq!(costs(&g), clean);
            assert_eq!(lines(&g), [None, None]);

            let round = g.round;
            g.units[who].condition.distract(round);
            assert_eq!(costs(&g), clean);
            assert_eq!(
                lines(&g)[1].as_deref(),
                Some("+2 defense difficulty next round")
            );
            g.round += 1;
            assert_eq!(costs(&g), [clean[0], clean[1] + 2]);
            assert_eq!(
                lines(&g)[1].as_deref(),
                Some("+2 defense difficulty this round")
            );
            let round = g.round;
            g.units[who].condition.distract(round);
            assert_eq!(
                lines(&g)[1].as_deref(),
                Some("+2 defense difficulty for 2 rounds")
            );
            g.round += 2;
            assert_eq!(lines(&g), [None, None]);
        }
    }

    #[test]
    fn a_fall_or_a_daze_that_costs_the_next_round_has_a_badge() {
        let mut g = duel(0, &[]);
        let lines = |g: &Gate, who| ["Slow rise", "Dazed"].map(|t| told(g, who, t));
        for who in [0, 1] {
            assert_eq!(lines(&g, who), [None, None]);
            g.units[who].condition.rise_slow = g.round + 1;
            assert_eq!(
                lines(&g, who),
                [Some("-2 initiative next round".into()), None]
            );
        }
        // The next initiative roll uses it up.
        g.round += 1;
        assert_eq!(lines(&g, 0), [None, None]);
        assert_eq!(lines(&g, 1), [None, None]);

        for u in &mut g.units {
            u.condition.dazed = g.round + 1;
        }
        let soon = "Cannot act or defend next round";
        assert_eq!(lines(&g, 0), [None, Some(soon.into())]);
        // The plate of a foe says so beside its name.
        assert!(g.caption(1).contains("Dazed"));
        assert_eq!(lines(&g, 1), [None, None]);
        g.round += 1;
        let now = "Cannot act or defend this round";
        assert_eq!(lines(&g, 0), [None, Some(now.into())]);
        g.round += 1;
        assert_eq!(lines(&g, 0), [None, None]);
        // Between fights no round is running.
        g.round = 0;
        g.units[0].condition.dazed = 0;
        assert_eq!(lines(&g, 0), [None, None]);
    }

    #[test]
    fn a_hero_who_keeps_the_next_turn_is_not_called_dazed() {
        let mut g = duel(1, &[]);
        let round = g.round;
        g.units[0].condition.denied = round;
        g.units[0].condition.dazed = round + 1;
        assert_eq!(told(&g, 0, "Dazed"), None);
        g.round_start();
        assert!(!g.hero().acted);
        g.units[0].condition.dazed = g.round + 1;
        assert!(told(&g, 0, "Dazed").is_some());
        g.round_start();
        assert!(g.hero().acted);
        assert!(told(&g, 0, "Dazed").is_some());
    }

    #[test]
    fn a_distraction_the_ravens_already_show_is_not_listed_twice() {
        let mut g = duel(1, &[]);
        let ravens = discipline::Art::Call.label();
        let round = g.round;
        g.units[1].condition.distract(round);
        g.units[1].condition.distracted_now = round;
        g.units[1].wild_mut().swarm = 2;
        assert!(told(&g, 1, ravens).is_some());
        assert_eq!(told(&g, 1, "Distracted"), None);
        // The birds leave before the next round. The penalty itself stays.
        g.units[1].wild_mut().swarm = 1;
        assert!(told(&g, 1, ravens).is_some());
        assert_eq!(
            told(&g, 1, "Distracted").unwrap(),
            "+2 defense difficulty next round"
        );
    }

    #[test]
    fn the_mark_of_grudge_is_shown_under_its_own_name() {
        use wonders::Gift::{self, Quench, Vendetta};
        let shown = |gifts: &[Gift]| {
            let g = duel(1, gifts);
            [Quench, Vendetta].map(|gift| told(&g, 1, gift.name()).is_some())
        };
        assert_eq!(shown(&[Quench]), [true, false]);
        assert_eq!(shown(&[Quench, Vendetta]), [false, true]);
    }
}
