use super::*;
use inventory::District;
use std::cell::RefCell;
use std::collections::HashSet;

/// A copy that keeps to the rules from before edition 1.
fn old(item: Item, region: District, roll: u64) -> Piece {
    Piece {
        edition: 0,
        ..Piece::roll(item, region, roll)
    }
}

thread_local! {
    static LENT: RefCell<Vec<(Person, Rule)>> = const { RefCell::new(Vec::new()) };
}
/// Gear of edition 0 never draws the newer triggers and gifts. A test lends
/// them to a hero for as long as it keeps this.
pub(super) struct Loan(Person, Rule);
impl Drop for Loan {
    fn drop(&mut self) {
        LENT.with_borrow_mut(|l| {
            if let Some(n) = l.iter().position(|&x| x == (self.0, self.1)) {
                l.remove(n);
            }
        });
    }
}
pub(super) fn lend(who: Person, cue: Cue, gift: Gift) -> Loan {
    let rule = Rule { cue, gift };
    LENT.with_borrow_mut(|l| l.push((who, rule)));
    Loan(who, rule)
}
pub(super) fn lent(who: Option<Person>) -> impl Iterator<Item = (Item, Rule, bool)> {
    let mut rules = LENT.with_borrow(Clone::clone);
    rules.retain(|x| Some(x.0) == who);
    rules.into_iter().map(|(_, r)| (Item::Mail, r, false))
}

#[test]
fn actual_draws_have_distinct_usable_cues_and_rewards() {
    let mut draws = HashSet::new();
    let mut skills = HashSet::new();
    let mut magic = HashSet::new();
    let mut cuts = HashSet::new();
    let mut hits = [0; 6];
    let mut totals = [0; 6];
    let mut sun = 0;
    let mut again = 0;
    let regions = [
        District::Mines,
        District::Prague,
        District::Vienna,
        District::Castle,
        District::London,
        District::NewYork,
    ];
    let hosts = [
        Item::Sword,
        Item::Spear,
        Item::Shield,
        Item::Mail,
        Item::Helm,
        Item::Gloves,
        Item::Bow,
        Item::Hammer,
        Item::Axe,
        Item::Pistol,
        Item::Staff,
    ];
    let stones = Item::ALL
        .iter()
        .copied()
        .filter(|i| i.cut().is_some())
        .collect::<Vec<_>>();
    for j in 0..320_000 {
        let p = old(hosts[j % hosts.len()], regions[j % 6], j as u64 + 1);
        totals[j % 6] += 1;
        if let Some(r) = p.inscription() {
            if r.gift.rare() {
                hits[j % 6] += 1;
                magic.insert(r);
            } else {
                skills.insert(r);
            }
            if j < 1024 {
                let restored: Piece =
                    serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
                assert_eq!(restored.inscription(), Some(r));
                assert!(!r.text().is_empty() && !r.kind().is_empty());
            }
            if r.gift == Gift::Sun && p.item == Item::Axe {
                sun += 1;
            }
            if r.gift == Gift::Again && r.cue == Cue::Touch {
                again += 1;
            }
            draws.insert(r);
            assert!(!(r.cue == Cue::Finish && r.gift.needs_foe()));
        }
        let stone = stones[(mix(j as u64) % stones.len() as u64) as usize];
        if p.slots > 0
            && let Some(r) = p.setting(stone)
        {
            assert_ne!(p.inscription().map(|n| n.gift), Some(r.gift));
            assert!(!r.gift.rare());
            cuts.insert(r);
            draws.insert(r);
        }
    }
    let cues = draws.iter().map(|r| r.cue).collect::<HashSet<_>>();
    let rewards = draws.iter().map(|r| r.gift).collect::<HashSet<_>>();
    println!(
        "Test draws {} skills {} enchanted {} settings {} cues {} gifts {} rare by region {:?} sun axes {sun} second swings {again}",
        draws.len(),
        skills.len(),
        magic.len(),
        cuts.len(),
        cues.len(),
        rewards.len(),
        hits
    );
    assert_eq!(cues.len(), draw::OLD_CUES);
    assert_eq!(rewards.len(), draw::OLD_GIFTS);
    assert!(draws.len() >= 1400 && sun > 0 && again > 0);
    for j in 0..6 {
        assert!(hits[j] * 1000 > totals[j] * 6 && hits[j] * 1000 < totals[j] * 34);
    }
    assert!(Gift::ALL.len() <= 64);
}

#[test]
fn every_named_cut_brings_a_usable_setting_and_loose_tools_never_roll() {
    for &item in Item::ALL {
        let mut p = Piece::roll(item, District::Vienna, 12);
        if item.slot().is_none() {
            assert_eq!(p.inscription(), None);
        }
        for &g in Item::ALL.iter().filter(|g| g.cut().is_some()) {
            let rule = p.setting(g);
            assert_eq!(rule.is_some(), g.cut().unwrap().fits(item));
            if let Some(r) = rule {
                p.stones[0] = Some(g);
                assert!(p.rules().any(|(s, rule)| s == Some(g) && rule == r));
                p.stones[0] = None;
            }
        }
    }
}

/// A save keeps the pack and the used gifts as numbers from these lists, and
/// gear and gems draw their gifts by number. An entry that moves would change
/// old packs and gear. Anything new may only follow the last one. Old gear
/// draws from the first 65 triggers and the first 45 gifts and no others.
#[test]
fn items_gifts_and_triggers_keep_their_numbers() {
    fn pin<T: Copy + std::fmt::Debug>(list: &[T], number: fn(T) -> usize, names: &str) {
        let mut names = names.split_whitespace();
        for (n, &entry) in list.iter().enumerate() {
            let now = format!("{entry:?}");
            assert_eq!((number(entry), Some(now.as_str())), (n, names.next()));
        }
        assert_eq!(names.next(), None);
    }
    let drawn = "Lead Flare Twins Passage Rescue Snag Fault Toll Jinx Luck Rush Check \
        Recoil Brand Cushion Stitch Aid Set Knit Scarlet Brace Shale Temper Glass Shell \
        Read Breath Center Daze Veil Sun Edge Halo Gifted Quench Courage Vow Hearth Hound \
        Return Again Tempo Rally Step Echo";
    let bonds = "Feast Spring Root Knell Duelist Hammerfall Ash Borrow Vendetta Mercy";
    let later = "Face Relay Taunt Fade Spread Swap";
    pin(
        Gift::ALL,
        |g| g as usize,
        &format!("{drawn} {bonds} {later}"),
    );
    assert_eq!((draw::OLD_CUES, draw::OLD_GIFTS), (65, 45));
    for &g in Gift::ALL {
        assert_eq!(g.bond(), (45..55).contains(&(g as u8)), "{g:?}");
        assert_eq!(BONDS & g.bit() != 0, g.bond(), "{g:?}");
    }
    let cues = "Touch Cut Crush Break Finish Clean Narrow Foiled Rebuff Miss Fumble Ten \
        One Spend Head Leg Arm Hand Heart Eye Gap Great Sweep Kick Punch Counter Grab Fang \
        Second Shot Long Near Charge Still Behind Fresh Chase Duel Crowd Strong Undead \
        Mortal Start Late Hurt Pure Last Dodge Block Parry Draw Turn Botch Soak Resist \
        Ranged Claws Steel Bruised Bleed Scar First Brink Brave Ambushed \
        Reel Pinned Joined Power Twice Ruse Wait";
    pin(Cue::ALL, |c| c as usize, cues);
    let gear = "Sword Dagger Spear Blessed Bow Shield Cloth Mail Helm Gloves Amulet Ring \
        Arrow Minor Elixir Major Holy Stake Remedy Torch Silver Gold Hewer Kestrel Warden \
        FineCut Gallows Swift Relay Bell Vow Hunter IronCollar Maker Fang Mercy Ash Censer \
        Boar Yew Sentinel Star Wrestler Wind Twins Raven Halberd Flask Hammer Ainkurn \
        Revolver Magnum Pistol HeavyPistol Rifle Compact Smg Assault Shotgun AutoShotgun \
        Nine Cartridges HeavyRounds RifleAmmo Shells Bracelet Boots Jerkin Quilted \
        Brigandine Pilgrim Splint Cuirass Acolyte Harness Plate BoneMail Siege Oilskin \
        Riding SoftVest Flak Carrier Tactical Kettle Sallet Visor Courier Ballistic \
        Slippers Sabatons Buskins Waders Runners Treads Staff Mace Axe Claymore Scythe \
        ScrollVigor ScrollWild ScrollVeil ScrollCourt ScrollRite";
    let gems = "Thorn Vine Cinder Fletching Rain Ford Quill Matins Pulse Scar Noose Hook \
        Fencer Bold Harbour Chalice Canticle Hawk Harvest Jackal ThornKing Hedge \
        Executioner RedGlass Silence Current Sextant Reliquary Hunger Court Ward Breaker \
        Gale WardenGem Spite Sear Razor Duelist Flurry Mirror Flood Glasswing HunterGlass \
        Flint Rush Locksmith Wolf Sacrament Debt Remnant Basilisk Stag Pit Hollow \
        Kingslayer Afterglow Oathbreaker WarDrum BlackIce Tempest SentinelGem Whirlpool \
        Northlight ThornShot Prism Aurora Eclipse Bishop Penitent NightCourt";
    let relics = "HeartShield Manipulation Femur Wraps LongCount GiantsBlood EvilAxe SisterBlades \
        Knot Conrad Finger Pelt Jacket Hood Nail IvoryBow ThiefHand BerserkerHammer SixthBullet \
        Soles BloodPearl Charisma Gauntlets";
    pin(
        Item::ALL,
        |i| i as usize,
        &format!("{gear} {gems} {relics}"),
    );
    assert!(Item::ALL.ends_with(Item::RELICS));
    assert!(Item::ALL[..175].ends_with(Item::STONES));
    assert_eq!(Item::STONES.first(), Some(&Item::Thorn));
}

pub(super) fn fight(group: bool) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::default();
    let mut v = vitae::Vitae::christof(true);
    v.pool = 4;
    c.journey.vitae = Some(v);
    c.willpower = 3;
    if group {
        c.recruit_wilhem();
        c.party.others[0].willpower = 3;
    }
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    let n = g.team();
    for i in 0..n + 2 {
        let kind = if i < n {
            Kind::Christof
        } else if i == n {
            Kind::Leader
        } else {
            Kind::Knight
        };
        let mut u = Unit::new(i as i32 + 1, i + 1, kind, [26. * i as f32, 0., 0.], 0);
        u.f = KNIGHT;
        u.f.weapon = Weapon::Sword;
        u.f.vampire = i <= n;
        u.engaged = true;
        u.score = 15 - i as i16;
        u.rating = 7;
        u.blood = 4;
        if i < n {
            u.person = Some(if i == 0 {
                Person::Christof
            } else {
                Person::Wilhem
            });
        }
        g.units.push(u);
    }
    g.hud.views.visible = vec![true; g.units.len()];
    g.order = (0..g.units.len()).collect();
    g.target = Some(n);
    g.phase = Phase::Player;
    g.round = 1;
    g.remaining = g.hero().f.movement() * METRE;
    (g, h)
}

fn equipped(g: &mut Gate, item: Item, cue: Cue, gift: Gift) -> Piece {
    let p = (1..1_000_000)
        .map(|k| old(item, District::Vienna, k))
        .find(|p| p.inscription() == Some(Rule { cue, gift }))
        .unwrap();
    let b = &mut g.campaign.bag;
    b.clear_slot(item.slot().unwrap());
    b.add(item, 1);
    b.pieces.0.push(p);
    assert!(b.put_on(item, p.mark));
    g.units[0].f = Gate::equipped_fighter(&g.campaign, 0);
    p
}

pub(super) fn hit(kind: Attack) -> Effect {
    Effect {
        reeled: false,
        who: 0,
        to: 1,
        kind,
        follow: false,
        s: Strike {
            connected: true,
            lost: 1,
            damage: Roll {
                successes: 1,
                ..Default::default()
            },
            attack: Roll {
                successes: 3,
                dice: vec![10, 8, 7],
                ..Default::default()
            },
            ..Default::default()
        },
    }
}

/// This gift answers a hit on the first foe.
fn pulse(actor: usize, gift: Gift) -> Pulse {
    Pulse {
        actor,
        foe: 2,
        item: Item::Sword,
        socket: false,
        rule: Rule {
            cue: Cue::Touch,
            gift,
        },
    }
}

pub(super) fn apply(g: &mut Gate, e: &Effect) {
    let mut pulses = vec![];
    g.collect_wonders(e, &mut pulses);
    g.fire_wonders(pulses);
}

#[test]
fn cinder_waits_for_a_foe_it_can_hurt() {
    for (vampire, ghoul) in [(false, false), (true, false), (false, true)] {
        let (mut g, _) = fight(false);
        g.units[1].f.vampire = vampire;
        g.units[1].f.ghoul = ghoul;
        let f = g.units[1].f;
        let burns = vampire || ghoul;
        // Only these two soak lethal wounds better than fire.
        assert_eq!(
            f.soak(Damage::Lethal, 0, false) > f.soak(Damage::Aggravated, 0, false),
            burns
        );
        g.units[0].condition.imprint.keep(Gift::Brand);
        assert_eq!(
            g.offense(0, Attack::Strike, 1).mods.charm.ignite,
            burns,
            "the preview"
        );
        let s = opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
        assert!(s.damage.successes > 0);
        assert_eq!(s.damage_type == Damage::Aggravated, burns);
        assert_eq!(g.hero().condition.imprint.has(Gift::Brand), !burns);
    }
}

#[test]
fn daybreak_waits_for_a_foe_it_can_hurt() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Axe, Cue::Clean, Gift::Sun);
    // A vampire, then a mortal.
    for (to, burns) in [(1, true), (2, false)] {
        assert_eq!(g.units[to].f.vampire, burns);
        assert_eq!(g.offense(0, Attack::Strike, to).mods.charm.daybreak, burns);
    }
    // Without a target nobody can tell yet, so the sheet still names it.
    let mut f = g.profile(0);
    g.charm_attack(0, None, Attack::Strike, Default::default(), &mut f);
    assert!(f.mods.charm.daybreak);
}

#[test]
fn actual_axe_changes_the_dice_before_soak_only_at_three_net_successes() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Axe, Cue::Clean, Gift::Sun);
    let impact = Impact {
        who: 0,
        to: 1,
        kind: Attack::Strike,
        defense: Defense::Dodge(0),
    };
    let mut f = g.attack_profile(Attack::Strike, 1);
    let mut v = g.defending(0, 1, impact.defense);
    assert!(f.mods.charm.daybreak);
    v.stamina = 4;
    v.fortitude = 1;
    v.armor = 2;
    v.innate_soak = 0;
    f.dex = 6;
    f.skill = 5;
    let n = f.attack_pool(Attack::Strike);
    let m = v.defense_pool(impact.defense);
    assert!(n >= 4 && m >= 2);
    for net in [2, 3, 3] {
        let mut dice = (0..n)
            .map(|j| if j < 4 { 9 } else { 2 })
            .chain((0..m).map(|j| if j < 4 - net { 9 } else { 2 }));
        let f = Fighter {
            mods: g.attack_profile(Attack::Strike, 1).mods,
            ..f
        };
        let (mut a, mut b) = (f, v);
        let s = strike(&mut a, &mut b, impact.defense, impact.kind, || {
            dice.next().unwrap_or(8)
        });
        assert_eq!(s.attack.successes - s.defense.successes, net);
        let fire = net == 3 && f.mods.charm.daybreak;
        assert_eq!(s.charm.daybreak, fire);
        assert_eq!(
            s.damage_type,
            if fire {
                Damage::Aggravated
            } else {
                Damage::Lethal
            }
        );
        assert_eq!(s.soak.dice.len(), if fire { 3 } else { 7 });
        g.spend_charms(&impact, f, v, &s);
        assert_eq!(g.hero().condition.imprint.spent != 0, net == 3);
    }
    g.round += 1;
    assert!(!g.attack_profile(Attack::Strike, 1).mods.charm.daybreak);
}

#[test]
fn extra_swing_uses_the_action_queue_and_a_real_roll_cannot_repeat() {
    let (mut g, h) = fight(false);
    equipped(&mut g, Item::Sword, Cue::Touch, Gift::Again);
    let mut e = hit(Attack::Strike);
    // Outnumbered, this second swing would have difficulty 10.
    apply(&mut g, &e);
    assert!(g.rules.queue.is_empty() && g.hero().condition.imprint.empty());
    g.units[2].at[0] = METRE * 6.;
    e.s.connected = false;
    apply(&mut g, &e);
    assert!(g.rules.queue.is_empty());
    e.s.connected = true;
    apply(&mut g, &e);
    apply(&mut g, &e);
    assert_eq!(g.rules.queue.len(), 1);
    for _ in 0..3 {
        g.end_turn();
    }
    assert_eq!(g.current(), HERO);
    assert_eq!(g.rules.extra.unwrap().step, 2);
    assert!(!g.action_free());
    assert_eq!(g.attack_profile(Attack::Strike, 1).mods.step, 2);
    assert!(g.possible(Attack::Strike, 1));
    g.attack(&h, Attack::Strike);
    assert!(g.rules.queue.is_empty());
    g.round += 1;
    e.follow = true;
    apply(&mut g, &e);
    assert!(g.rules.queue.is_empty());
}

#[test]
fn a_relic_and_an_old_second_swing_never_share_a_round() {
    let ready = |relic: bool| {
        let (mut g, _) = fight(false);
        equipped(&mut g, Item::Sword, Cue::Touch, Gift::Again);
        g.units[2].at[0] = METRE * 6.;
        g.campaign.bag.add(Item::Wraps, u16::from(relic));
        let mut e = hit(Attack::Strike);
        e.s.connected = true;
        (g, e)
    };
    // The relic came first. The technique keeps its charge for a later round.
    let (mut g, e) = ready(true);
    assert!(g.earn(HERO, Item::Wraps, 1, false));
    apply(&mut g, &e);
    assert_eq!(g.rules.queue.len(), 1);
    assert!(g.hero().condition.imprint.empty());
    g.rules.queue.clear();
    g.round += 1;
    apply(&mut g, &e);
    assert_eq!(g.rules.queue.len(), 1);
    assert_eq!(g.rules.queue[0].relic, None);
    // The technique came first.
    assert!(!g.may_earn(HERO) && !g.earn(HERO, Item::Wraps, 1, false));
    assert_eq!(g.rules.queue.len(), 1);
    g.round += 1;
    assert!(g.may_earn(HERO));
    // Nobody keeps a record for a party that has no relic.
    let (mut g, e) = ready(false);
    apply(&mut g, &e);
    assert_eq!(g.rules.queue.len(), 1);
    assert!(g.hero().condition.relics.empty());
}

#[test]
fn same_host_sheathed_dead_or_tied_cannot_grant_a_swing() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Sword, Cue::Touch, Gift::Again);
    g.units[2].at[0] = 6. * METRE;
    let e = hit(Attack::Strike);
    g.campaign.bag.sheathed = true;
    apply(&mut g, &e);
    assert!(g.rules.queue.is_empty());
    g.campaign.bag.sheathed = false;
    let mut q = Vec::new();
    g.collect_wonders(&e, &mut q);
    assert!(!q.is_empty());
    g.units[0].f.wounds = 7;
    g.fire_wonders(q);
    assert!(g.rules.queue.is_empty());
    g.units[0].f.wounds = 0;
    g.rules.queue.push_back(tactics::Follow {
        attack: Attack::Riposte,
        step: 2,
        target: 1,
        fixed: true,
        forecast: None,
        relic: None,
    });
    apply(&mut g, &e);
    assert_eq!(g.rules.queue.len(), 1);
    assert!(g.units[0].condition.imprint.empty());
}

#[test]
fn every_outcome_has_a_live_recipient_and_a_shared_budget() {
    for &gift in Gift::ALL.iter().filter(|g| !g.bond()) {
        if gift == Gift::Sun {
            continue;
        }
        let (mut g, _) = fight(true);
        assert_eq!(g.team(), 2);
        g.units[2].condition.stumble = gift == Gift::Spread;
        if gift == Gift::Relay {
            g.order = vec![0, 2, 1, 3];
        }
        g.units[0].condition.arm = 1;
        g.units[0].condition.unbalanced = 2;
        g.units[0].f.wounds = 2;
        g.units[1].f.wounds = 3;
        if gift == Gift::Again {
            g.units[3].at[0] = METRE * 6.;
            g.units[0].condition.arm = 0;
            g.units[0].f.wounds = 0;
        }
        let p = Pulse {
            actor: 0,
            foe: 2,
            item: Item::Sword,
            socket: false,
            rule: Rule {
                cue: Cue::Touch,
                gift,
            },
        };
        g.fire_wonders(vec![p, p]);
        assert_eq!(g.hero().condition.imprint.spent, gift.bit(), "{gift:?}");
        let mut state: Condition =
            serde_json::from_slice(&serde_json::to_vec(&g.hero().condition).unwrap()).unwrap();
        assert_eq!(state.imprint, g.hero().condition.imprint);
        assert!(state.imprint.valid(g.round));
        assert!(!state.imprint.allows(gift, g.round + 1));
        assert!(!state.imprint.allows(Gift::Sun, g.round));
        state.imprint.primed |= 1 << 63;
        assert!(!state.imprint.valid(g.round));
        assert!(state.imprint.allows(Gift::Sun, g.round + 1));
    }
}

#[test]
fn every_cue_can_fire_and_defensive_checks_require_the_right_guard() {
    use Cue::*;
    for &cue in Cue::ALL {
        let (mut g, _) = fight(matches!(cue, Pinned | Joined));
        let mut e = hit(Attack::Strike);
        let t = g.team() + usize::from(cue == Mortal);
        if cue.side() == Side::Defend {
            e.who = t;
            e.to = 0;
        } else {
            e.to = t;
        }
        let s = &mut e.s;
        match cue {
            Touch | Cut | Clean | Ten | Near | Still | Fresh | Undead | Mortal | Start | Pure
            | First | Ambushed | Crowd | Steel | Bleed => {}
            Crush => s.lost = 3,
            Break => s.broken = true,
            Finish => s.lost = 7,
            Narrow => s.attack.successes = 1,
            Foiled | Soak | Resist => {
                s.lost = 0;
                s.damage.successes = 2;
                s.soak.successes = 2;
            }
            Rebuff | Dodge | Block | Parry | Draw | Turn => {
                s.connected = false;
                s.lost = 0;
                s.defense.successes = if cue == Turn { 5 } else { 3 };
                s.defended_by = Some(match cue {
                    Parry => Defense::Parry(0),
                    Block => Defense::Block(0),
                    _ => Defense::Dodge(0),
                });
            }
            Miss | Botch | Fumble => {
                s.connected = false;
                s.lost = 0;
                s.attack.successes = 0;
                s.attack.botch = cue != Miss;
            }
            One => s.attack.cancelled = 1,
            Spend => s.attack.willpower = true,
            Head => e.kind = Attack::Head,
            Leg => e.kind = Attack::Limb,
            Arm | Hand | Heart => {
                e.kind = Attack::Called(
                    Delivery::Melee,
                    match cue {
                        Arm => Location::Arm,
                        Hand => Location::Hand,
                        _ => Location::Heart,
                    },
                    false,
                )
            }
            Eye => e.kind = Attack::Precise,
            Gap => e.kind = Attack::Bypass,
            Great => e.kind = Attack::Great,
            Sweep => e.kind = Attack::Sweep,
            Kick => e.kind = Attack::Kick,
            Punch | Claws => e.kind = Attack::Punch,
            Counter => e.kind = Attack::Riposte,
            Grab => e.kind = Attack::Clinch,
            Fang => e.kind = Attack::Bite,
            Second => e.follow = true,
            Shot | Ranged => e.kind = Attack::Shot,
            Long => {
                e.kind = Attack::Shot;
                g.units[t].at[0] = METRE * 11.;
            }
            Charge => g.units[0].condition.moved = 2. * METRE,
            Behind => g.units[t].condition.facing = [1., 0.],
            Chase => g.units[t].f.wounds = 1,
            Duel => g.units[2].engaged = false,
            Strong => g.units[t].f.armor = 2,
            Late => g.round = 4,
            Hurt => g.units[0].f.wounds = 4,
            Last => g.units[t].acted = true,
            Bruised => s.damage_type = Damage::Bashing,
            Scar => s.damage_type = Damage::Aggravated,
            Brink => g.units[0].f.wounds = 3,
            Brave => g.units[0].acted = true,
            Reel => e.reeled = true,
            Pinned => {
                g.turns[0].rules.grip = Some(tactics::Grip {
                    foe: t,
                    clinch: true,
                    holder: 1,
                })
            }
            Joined => {
                let _asks = lend(Person::Christof, cue, Gift::Brace);
                e.who = 1;
                g.note_blow(&e);
                e.who = 0;
            }
            Power => g.units[0].condition.powers.potence = true,
            Twice => {
                let _asks = lend(Person::Christof, cue, Gift::Brace);
                s.connected = false;
                s.lost = 0;
                s.defense.successes = 3;
                s.defended_by = Some(Defense::Dodge(0));
                assert!(!cue.matches(&g, &e, 0, t), "the first one");
                g.note_blow(&e);
            }
            // Nobody strikes a blow here.
            Ruse | Wait => {
                let _worn = lend(Person::Christof, cue, Gift::Brace);
                apply(&mut g, &e);
                assert!(g.hero().condition.imprint.empty());
                g.deed(0, cue, Some(t));
                assert!(g.hero().condition.imprint.has(Gift::Brace));
                continue;
            }
        }
        assert!(cue.matches(&g, &e, 0, t), "{cue:?}");
        if matches!(cue, Block | Dodge | Parry | Twice) {
            e.s.defended_by = None;
            assert!(!cue.matches(&g, &e, 0, t));
        }
    }
}

fn opposed(g: &mut Gate, who: usize, k: Attack, d: Defense, die: u8) -> Strike {
    clash(g, (who, 1 - who), k, d, || die)
}
pub(super) fn clash(
    g: &mut Gate,
    (who, t): (usize, usize),
    k: Attack,
    d: Defense,
    die: impl FnMut() -> u8,
) -> Strike {
    let mut a = g.offense(who, k, t);
    let mut b = g.defending(who, t, d);
    g.charm_protection(t, k.ranged(), &mut b);
    g.charm_protection(who, false, &mut a);
    let (mut f, mut v) = (a, b);
    let s = strike(&mut f, &mut v, d, k, die);
    g.spend_charms(
        &Impact {
            who,
            to: t,
            kind: k,
            defense: d,
        },
        a,
        b,
        &s,
    );
    s
}
#[test]
fn wards_only_pay_for_a_wound_and_cannot_stack_on_one_blow() {
    let (mut g, _) = fight(false);
    for gift in [Gift::Glass, Gift::Brace, Gift::Luck] {
        g.units[0].condition.imprint.keep(gift);
    }
    g.units[0].f.wounds = 6;
    g.units[0].f.armor = 0;
    g.units[0].f.stamina = 0;
    let s = opposed(&mut g, 1, Attack::Strike, Defense::None, 3);
    assert!(!s.connected && g.hero().condition.imprint.has(Gift::Glass));
    let s = opposed(&mut g, 1, Attack::Strike, Defense::None, 9);
    assert!(s.charm.rescued && s.lost == 0 && s.charm.stopped == 2);
    assert!(g.hero().condition.imprint.has(Gift::Brace));
    let s = opposed(&mut g, 1, Attack::Strike, Defense::None, 9);
    assert!(!s.charm.rescued && s.charm.stopped == 1 && s.lost > 0);
    assert!(g.hero().condition.imprint.empty());
}

#[test]
fn next_hit_conversions_and_guards_are_real_and_single_use() {
    let (mut g, _) = fight(false);
    for (gift, k, raw, changed) in [
        (
            Gift::Brand,
            Attack::Strike,
            Damage::Lethal,
            Damage::Aggravated,
        ),
        (Gift::Temper, Attack::Punch, Damage::Bashing, Damage::Lethal),
        (
            Gift::Cushion,
            Attack::Strike,
            Damage::Lethal,
            Damage::Bashing,
        ),
        (Gift::Halo, Attack::Bite, Damage::Aggravated, Damage::Lethal),
    ] {
        let i = usize::from(matches!(gift, Gift::Halo | Gift::Cushion));
        g.units[i].condition.imprint.keep(gift);
        assert_eq!(
            opposed(&mut g, 0, k, Defense::None, 9).damage_type,
            changed,
            "{gift:?}"
        );
        assert_eq!(
            opposed(&mut g, 0, k, Defense::None, 9).damage_type,
            raw,
            "{gift:?}"
        );
        assert!(g.units[i].condition.imprint.empty());
    }
    g.units[1].f.armor = 3;
    g.units[1].condition.imprint.keep(Gift::Fault);
    g.units[1].condition.imprint.keep(Gift::Quench);
    let bypass = opposed(&mut g, 0, Attack::Strike, Defense::Dodge(0), 8);
    let plain = opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
    assert!(bypass.charm.dispelled && bypass.charm.bypass);
    assert!(bypass.defense.dice.is_empty());
    assert_eq!(plain.soak.dice.len(), bypass.soak.dice.len() + 3);
    assert!(g.units[1].condition.imprint.empty());
}

#[test]
fn primed_dice_and_successes_survive_previews_and_affect_only_matching_rolls() {
    let (mut g, _) = fight(false);
    g.units[1].f.wounds = 2;
    g.units[2].at[0] = 6. * METRE;
    let basic = opposed(&mut g, 0, Attack::Head, Defense::None, 10);
    for gift in [Gift::Lead, Gift::Read, Gift::Edge, Gift::Hound] {
        g.units[0].condition.imprint.keep(gift);
    }
    let c = g.hero().condition.imprint;
    let _ = g.attack_profile(Attack::Head, 1);
    assert_eq!(c, g.hero().condition.imprint);
    let enhanced = opposed(&mut g, 0, Attack::Head, Defense::None, 10);
    assert_eq!(enhanced.attack.dice.len(), basic.attack.dice.len() + 4);
    assert_eq!(enhanced.charm.attack, 1);
    assert_eq!(enhanced.damage.dice.len(), basic.damage.dice.len() + 7);
    assert!(g.hero().condition.imprint.empty());
    for (defense, gift) in [
        (Defense::Block(0), Gift::Shale),
        (Defense::Parry(0), Gift::Shale),
        (Defense::Dodge(0), Gift::Vow),
    ] {
        g.units[0].f.armor = 2;
        let base = opposed(&mut g, 1, Attack::Strike, defense, 8);
        for b in [gift, Gift::Echo, Gift::Veil] {
            g.units[0].condition.imprint.keep(b);
        }
        let now = opposed(&mut g, 1, Attack::Strike, defense, 8);
        assert_eq!(now.attack.dice.len() + 2, base.attack.dice.len());
        assert_eq!(
            now.defense.dice.len(),
            base.defense.dice.len() + 3,
            "{defense:?}"
        );
        assert_eq!(now.charm.guard, 1);
        assert!(g.hero().condition.imprint.empty());
    }
    g.units[1].condition.imprint.keep(Gift::Jinx);
    assert_eq!(
        opposed(&mut g, 1, Attack::Strike, Defense::None, 8)
            .charm
            .attack,
        -1
    );
}

#[test]
fn ten_cursed_recipes_are_buildable_reversible_and_never_granted_by_plain_gems() {
    let mut seen = HashSet::new();
    for &item in Item::ALL.iter().filter(|i| i.capacity() >= 2) {
        let p = (0..200)
            .map(|j| Piece::roll(item, District::Vienna, j))
            .find(|x| x.slots >= 2)
            .unwrap();
        let pool = Item::ALL
            .iter()
            .copied()
            .filter(|g| g.cut().is_some_and(|c| c.fits(item)))
            .collect::<Vec<_>>();
        for &a in &pool {
            for &b in &pool {
                if a == b {
                    continue;
                }
                let mut host = p;
                host.stones[0] = Some(a);
                let before = host.next_bond(b);
                host.stones[1] = Some(b);
                assert_eq!(before, host.bond());
                host.stones.swap(0, 1);
                assert_eq!(before, host.bond());
                let (x, y) = (a.cut().unwrap(), b.cut().unwrap());
                assert_eq!(
                    before.is_some(),
                    x.family != y.family && (x.cursed() || y.cursed())
                );
                if let Some(rule) = before {
                    seen.insert(rule.gift);
                    assert!(rule.gift.bond());
                    assert!(host.rules().any(|(_, r)| r == rule));
                }
            }
        }
    }
    assert_eq!(seen.len(), 10, "{seen:?}");
}

#[test]
fn links_trade_costs_and_all_share_one_charge() {
    for &gift in Gift::ALL.iter().filter(|g| g.bond()) {
        let (mut g, _) = fight(false);
        g.units[2].engaged = false;
        g.units[0].f.wounds = 1;
        let p = Pulse {
            actor: 0,
            foe: 1,
            item: Item::Mail,
            socket: false,
            rule: Rule {
                cue: Cue::Touch,
                gift,
            },
        };
        if gift == Gift::Knell {
            g.fire_wonders(vec![p]);
            assert_eq!(
                g.hero().condition.imprint.spent,
                0,
                "A party with no necromancer keeps its charge"
            );
            g.campaign.journey.story.warehouse.exposed = true;
            assert!(g.campaign.necromancer());
        }
        g.fire_wonders(vec![p, p]);
        assert_eq!(g.hero().condition.imprint.spent, gift.bit(), "{gift:?}");
        assert!(!g.hero().condition.imprint.allows(Gift::Feast, 2));
        match gift {
            Gift::Feast => {
                assert_eq!(g.units[1].blood, 3);
                assert_eq!(g.hero().f.wounds, 0);
            }
            Gift::Spring => assert_eq!(g.hero().condition.next_stride, 4),
            Gift::Root => assert!(g.hero().f.wounds == 0 && g.hero().condition.hobbled),
            Gift::Knell => assert!(g.spend_knell() && !g.spend_knell()),
            Gift::Duelist => assert!(
                g.rules.queue.len() == 1
                    && g.hero().condition.imprint.has(Gift::Toll)
                    && !g.hero().condition.imprint.allows(Gift::Again, 2)
            ),
            Gift::Hammerfall => assert!(g.attack_profile(Attack::Strike, 1).mods.charm.brittle),
            Gift::Ash => assert!(
                g.hero().condition.imprint.has(Gift::Brand)
                    && g.hero().condition.imprint.has(Gift::Toll)
            ),
            Gift::Borrow => {
                assert_eq!(g.units[0].condition.imprint.initiative(), 2);
                assert_eq!(g.units[1].condition.imprint.initiative(), -2);
            }
            Gift::Vendetta => assert!(
                g.units[1].condition.imprint.has(Gift::Quench) && g.hero().condition.hobbled
            ),
            Gift::Mercy => {
                g.units[0].f.armor = 1;
                let hit = opposed(&mut g, 1, Attack::Strike, Defense::None, 9);
                assert!(hit.charm.saved_armor && !hit.broken);
            }
            _ => panic!(),
        }
    }
}

/// The extra difficulty a unit pays in this round: on every roll, and on top of
/// that when it defends.
fn burden(g: &Gate, i: usize) -> (u8, u8) {
    let all = g.profile(i).mods.difficulty;
    let guard = g.defending(0, i, Defense::Dodge(0)).mods.difficulty;
    (all, guard - all)
}

#[test]
fn a_gift_does_not_end_the_same_penalty_that_is_still_running() {
    let pulse = |actor, gift| Pulse {
        actor,
        foe: 2,
        item: Item::Sword,
        socket: false,
        rule: Rule {
            cue: Cue::Touch,
            gift,
        },
    };
    for (gift, cost) in [(Gift::Recoil, (1, 0)), (Gift::Daze, (0, 2))] {
        let (mut g, _) = fight(true);
        g.fire_wonders(vec![pulse(0, gift)]);
        assert_eq!(burden(&g, 2), (0, 0), "{gift:?} starts next round");
        g.round += 1;
        assert_eq!(burden(&g, 2), cost, "{gift:?}");
        // The companion strikes the same foe before the round is over.
        g.fire_wonders(vec![pulse(1, gift), pulse(1, Gift::Edge)]);
        assert_eq!(burden(&g, 2), cost, "{gift:?} lasts the whole round");
        assert_eq!(
            g.units[1].condition.imprint.spent,
            Gift::Edge.bit(),
            "{gift:?} is still there and the next rule had its turn"
        );
        g.round += 1;
        assert_eq!(burden(&g, 2), (0, 0), "{gift:?}");
        g.fire_wonders(vec![pulse(1, gift)]);
        g.round += 1;
        assert_eq!(burden(&g, 2), cost, "{gift:?} works again");
    }
}

#[test]
fn empty_hall_waits_while_the_ravens_already_cover_the_next_round() {
    let (mut g, _) = fight(false);
    g.units[1].wild_mut().swarm = 2;
    assert_eq!(g.grant(0, 1, Gift::Daze), None);
    // In their last round the ravens leave the next one free.
    g.units[1].wild_mut().swarm = 1;
    assert!(g.grant(0, 1, Gift::Daze).is_some());
    assert_eq!(burden(&g, 1), (0, 2));
    g.units[1].wild_mut().swarm = 0;
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 2));
}

#[test]
fn backlash_waits_while_the_attacker_still_suffers_from_the_last_one() {
    let (mut g, _) = fight(false);
    let wound = |g: &mut Gate| {
        g.units[0].f.wounds = 0;
        g.units[0].condition.imprint.keep(Gift::Return);
        assert!(opposed(g, 1, Attack::Strike, Defense::None, 9).lost > 0);
        g.hero().condition.imprint.has(Gift::Return)
    };
    assert!(!wound(&mut g));
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 2));
    assert!(wound(&mut g), "the charge is kept");
    assert_eq!(burden(&g, 1), (0, 2), "it lasts the whole round");
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 0));
    assert!(!wound(&mut g));
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 2));
}

#[test]
fn war_song_ends_a_lost_balance_in_this_round_and_the_next() {
    let (mut g, _) = fight(false);
    g.round = 2;
    let c = &mut g.units[0].condition;
    c.unbalance(1);
    c.unbalance(2);
    assert_eq!(burden(&g, 0), (1, 0));
    assert!(g.grant(0, 1, Gift::Courage).is_some());
    assert_eq!(burden(&g, 0), (0, 0));
    assert_eq!(g.grant(0, 1, Gift::Courage), None, "nothing is left");
    g.round += 1;
    assert_eq!(burden(&g, 0), (0, 0));
}

#[test]
fn feints_in_consecutive_rounds_add_up_to_consecutive_penalties() {
    let (mut g, h) = fight(false);
    let feint = |g: &mut Gate| {
        let fooled = (1..100).any(|seed| {
            g.rng = seed;
            g.units[0].acted = false;
            g.turn = 0;
            g.timer = 0;
            g.phase = Phase::Player;
            g.declare(&h, Plan::Feint);
            g.units[1].condition.distracted > g.round
        });
        assert!(fooled);
    };
    feint(&mut g);
    assert_eq!(burden(&g, 1), (0, 0));
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 2));
    feint(&mut g);
    assert_eq!(burden(&g, 1), (0, 2), "the first one lasts the whole round");
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 2), "the second one follows");
    g.round += 1;
    assert_eq!(burden(&g, 1), (0, 0));
}

#[test]
fn the_hordes_tooltip_and_the_roll_count_the_same_dice() {
    use vtm_game::rpg::dark_ages::Edge;
    for n in 0..8u8 {
        let (pain, bell, gear) = (n & 1 > 0, n & 2 > 0, n & 4 > 0);
        let (mut g, h) = fight(true);
        g.campaign.party.lead = Person::Serena;
        g.campaign.journey.room = prague::Room::Place(23);
        g.campaign.journey.record_corpse(101, [48., 0., 0.]);
        g.units[0].f.mods.exploding = false;
        g.units[0].f.wounds = 4;
        g.rules.pain = pain;
        if bell {
            // A friend holds it for the necromancer.
            g.units[1].condition.imprint.keep(Gift::Knell);
        }
        if gear {
            // Ten points of a line are +2 in every round.
            g.units[0].f.mods.kit.add(Edge::Bone, 10);
        }
        let f = g.hero().f;
        assert!(f.penalty() > 0);
        let hurt = if pain { 0 } else { f.penalty() };
        let dice = f.wits + 3 + 3 * u8::from(bell) + 2 * u8::from(gear) - hurt;
        let tip = g.blood_tip(vitae::Power::Hordes);
        g.mortis_power(&h, vitae::Power::Hordes);
        let feed = serde_json::to_value(&g.feed).unwrap();
        let entry = feed
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["action"] == "Mortis")
            .unwrap();
        let check = &entry["checks"][0];
        let source = check["source"].as_str().unwrap();
        assert_eq!(
            check["roll"]["dice"].as_array().unwrap().len(),
            usize::from(dice),
            "{source}"
        );
        assert!(
            tip.contains(&format!("{source}   /   Difficulty 8")),
            "{source} not in {tip:?}"
        );
        assert_eq!(source.contains("Passing Bell"), bell);
        assert_eq!(source.contains("gear"), gear);
        assert!(!g.units[1].condition.imprint.has(Gift::Knell));
    }
}

#[test]
fn no_recovery_recipient_keeps_the_charge_and_aggravated_damage_stays() {
    let (mut g, _) = fight(true);
    for j in 0..2 {
        g.units[j].f.wounds = 2;
        g.units[j].f.aggravated = 2;
    }
    for gift in [Gift::Root, Gift::Aid, Gift::Stitch, Gift::Knit] {
        assert!(g.grant(0, 2, gift).is_none());
        assert_eq!(g.hero().f.wounds, 2);
        assert!(!g.hero().condition.hobbled);
    }
    g.units[1].f.wounds = 3;
    assert!(g.grant(0, 2, Gift::Aid).is_some());
    assert_eq!(g.units[1].f.wounds, 2);
    assert_eq!(g.units[1].f.aggravated, 2);
}

#[test]
fn last_dance_queues_real_arrows_and_never_grants_free_ammunition() {
    let (mut g, _) = fight(false);
    g.units[2].engaged = false;
    g.units[1].at[0] = METRE * 6.;
    let b = &mut g.campaign.bag;
    *b = inventory::Bag::empty();
    b.add(Item::Bow, 1);
    b.equip(Item::Bow);
    b.ranged = true;
    b.sheathed = false;
    g.units[0].f.archery = 5;
    assert!(g.grant(0, 1, Gift::Duelist).is_none());
    g.campaign.bag.add(Item::Arrow, 1);
    assert!(g.grant(0, 1, Gift::Duelist).is_some());
    assert_eq!(g.rules.queue[0].attack, Attack::Shot);
    assert_eq!(g.campaign.bag.count(Item::Arrow), 1);
    assert_eq!(g.units[0].condition.imprint.initiative(), -2);
}

#[test]
fn starting_cache_has_early_conditions_for_both_sides_of_combat() {
    let mut found = HashSet::new();
    for seed in 1..=2000 {
        let mut loot = vec![];
        inventory::rewards::mines(seed, 1, 126, "container_barrel1", &mut loot);
        let mut p = inventory::rewards::preview(seed, "p1_sim1#126", loot[0].0).unwrap();
        p.stones[0] = Some(loot[1].0);
        for (stone, rule) in p.rules() {
            if matches!(
                rule.gift,
                Gift::Stitch | Gift::Brace | Gift::Again | Gift::Edge | Gift::Brand
            ) && matches!(
                rule.cue,
                Cue::Touch
                    | Cue::First
                    | Cue::Clean
                    | Cue::Finish
                    | Cue::Still
                    | Cue::Near
                    | Cue::Ten
            ) && found.insert(rule.gift)
            {
                println!(
                    "Test seed {seed} {:?} {stone:?} {:?} {:?}",
                    p.item, rule.cue, rule.gift
                );
            }
        }
    }
    assert!(
        found.contains(&Gift::Brace) && found.contains(&Gift::Stitch),
        "{found:?}"
    );
}

#[test]
fn the_story_sword_can_teach_a_second_attack_or_enchanted_hit() {
    let mut c = Campaign::default();
    c.journey.room = prague::Room::Night;
    let id = c.loot_site("heirloom", 60);
    assert_eq!(id, "p1_cnvt@heirloom/60");
    let mut found = HashSet::new();
    for seed in 1..=40_000 {
        let p = inventory::rewards::preview(seed, &id, Item::Sword).unwrap();
        assert!(p.curse.is_none() && p.bargain().is_none());
        for r in p.inscriptions() {
            if matches!(r.gift, Gift::Sun | Gift::Again | Gift::Brand)
                && matches!(r.cue, Cue::Touch | Cue::Clean)
                && found.insert(r.gift)
            {
                println!("Test heirloom {id} {seed} {:?} {:?}", r.cue, r.gift);
            }
        }
    }
    assert!(
        found.contains(&Gift::Sun) && found.contains(&Gift::Again),
        "{found:?}"
    );
}

#[test]
fn previews_show_actual_conversion_and_never_spend_the_charge() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Axe, Cue::Clean, Gift::Sun);
    for target in [None, Some(1)] {
        let lines = g.attack_hint(Attack::Strike, target, 0, true).join(" ");
        assert!(
            lines.contains("Daybreak") && lines.contains("3+ net"),
            "{lines}"
        );
    }
    assert!(g.hero().condition.imprint.empty());
    g.units[0].condition.imprint.keep(Gift::Brand);
    for target in [None, Some(1)] {
        let lines = g.attack_hint(Attack::Strike, target, 0, true).join(" ");
        assert!(
            !lines.contains("Daybreak") && lines.to_lowercase().contains("aggravated"),
            "{lines}"
        );
    }
    assert!(g.hero().condition.imprint.has(Gift::Brand));
}

#[test]
fn the_guard_calculation_shows_the_softened_blow() {
    let (mut g, _) = fight(false);
    g.turn = 1;
    g.phase = Phase::React;
    let k = g.maneuver();
    let text = |g: &Gate| g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
    let plain = text(&g);
    assert!(plain.contains("lethal"), "{plain}");
    assert!(!plain.contains("bashing"), "{plain}");
    g.units[0].condition.imprint.keep(Gift::Cushion);
    let soft = text(&g);
    assert!(g.hero().condition.imprint.has(Gift::Cushion));
    // The blow that follows is the one the text described.
    let s = opposed(&mut g, 1, k, Defense::None, 9);
    assert_eq!(s.damage_type, Damage::Bashing);
    assert!(soft.contains("bashing"), "{soft}");
    assert!(!soft.contains("lethal"), "{soft}");
    let soak = format!("Soak   {}d10", s.soak.dice.len());
    assert!(soft.contains(&soak), "{soft}");
}

#[test]
fn the_guard_calculation_names_wards_and_armour_that_will_hold() {
    let (mut g, _) = fight(false);
    g.turn = 1;
    g.phase = Phase::React;
    let k = g.maneuver();
    let text = |g: &Gate| g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
    let plain = text(&g);
    assert!(plain.contains("Armour 2 breaks on 4+"), "{plain}");
    assert!(
        !plain.contains("Ward") && !plain.contains("Oath"),
        "{plain}"
    );
    for (gift, stops) in [(Gift::Brace, 1), (Gift::Glass, 2)] {
        g.units[0].condition.imprint.keep(gift);
        let ward = text(&g);
        let line = format!("Ward   /   stops up to {stops} after soak");
        assert!(ward.contains(&line), "{gift:?}: {ward}");
    }
    g.units[0].condition.imprint.keep(Gift::Mercy);
    let oath = text(&g);
    assert!(oath.contains("Blacksmith's Oath"), "{oath}");
    // The real blow keeps both promises.
    let s = opposed(&mut g, 1, k, Defense::None, 9);
    assert!(s.damage.successes >= 4 && s.charm.saved_armor && !s.broken);
    assert_eq!(s.charm.stopped, 2);
}

#[test]
fn existing_worn_items_show_the_same_effects_after_a_round_trip() {
    let Some(path) = std::env::var_os("VTM_WONDER_FIXTURE") else {
        return;
    };
    let c = Campaign::read(std::path::Path::new(&path)).unwrap();
    let restored = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
    let read = |campaign: &Campaign| {
        std::iter::once((campaign.party.lead, &campaign.bag))
            .chain(campaign.party.others.iter().map(|m| (m.person, &m.bag)))
            .flat_map(|(who, b)| {
                b.pieces
                    .0
                    .iter()
                    .filter(|p| p.active(b, false))
                    .flat_map(move |p| {
                        p.rules().map(move |(gem, r)| {
                            format!(
                                "{who:?} / {} / {} / {}",
                                p.item.name(),
                                gem.map_or(r.kind(), Item::name),
                                r.text()
                            )
                        })
                    })
            })
            .collect::<Vec<_>>()
    };
    let rows = read(&c);
    assert_eq!(rows, read(&restored));
    for row in rows {
        println!("Test worn {row}");
    }
}

#[test]
fn a_full_storage_can_be_paged() {
    let (mut g, h) = fight(false);
    g.phase = Phase::Explore;
    for &i in Item::ALL {
        g.campaign.stash[i as usize] = 1;
    }
    g.panel = Panel::Camp;
    g.act(&h, Action::Scroll(1));
    assert!(
        g.hud.scroll > 0,
        "one page holds 35 of the {} types",
        Item::ALL.len()
    );
}

#[test]
fn moves_that_only_work_on_ahzra_name_her_everywhere() {
    let (mut g, _h) = fight(false);
    let b = &mut g.campaign.bag;
    for i in [Item::Holy, Item::Stake, Item::Bow, Item::Arrow] {
        b.add(i, 1);
    }
    if !b.worn(Item::Bow) {
        assert!(b.equip(Item::Bow));
    }
    for k in [Attack::Water, Attack::Stake, Attack::Impale] {
        let f = g.attack_profile(k, 1);
        let mut why = "";
        for (kind, works) in [(Kind::Captain, false), (Kind::Ahzra, true)] {
            g.units[1].kind = kind;
            assert_eq!(g.equipped_for(k, 1, f), works, "{k:?} against {kind:?}");
            if !works {
                why = g.plan_reason(Plan::Single(k));
            }
        }
        let (_, _, blurb, _) = maneuvers::entry(Plan::Single(k)).unwrap();
        let mut texts = vec![why.to_owned(), blurb.into()];
        for detail in [false, true] {
            texts.push(g.hit_glance(k, Some(1), f, detail).join("   /   "));
        }
        for text in texts {
            assert!(text.contains("Ahzra"), "{k:?}: {text}");
            assert!(!text.contains("vampire"), "{k:?}: {text}");
        }
    }
    // The arrow needs a bow in its slot, drawn or not.
    g.campaign.bag.ranged = false;
    let f = g.attack_profile(Attack::Impale, 1);
    assert!(g.equipped_for(Attack::Impale, 1, f));
    g.units[1].kind = Kind::Captain;
    let why = g.plan_reason(Plan::Single(Attack::Impale));
    assert!(why.contains("bow equipped"), "{why}");
}

#[test]
fn the_off_hand_dagger_can_be_put_away_beside_ainkurn() {
    let (mut g, h) = fight(false);
    g.phase = Phase::Explore;
    let b = &mut g.campaign.bag;
    b.add(Item::Ainkurn, 1);
    b.hold_dagger(true);
    assert!(b.equip(Item::Ainkurn));
    assert!(b.dual && b.valid());
    let one_hand = b.fighter(0, false).damage;

    g.declare(&h, Plan::Dual);
    assert_eq!(g.note, "Ainkurn in both hands. +1 damage die.");
    let b = &g.campaign.bag;
    assert!(!b.dual && b.valid());
    assert_eq!(b.fighter(0, false).damage, one_hand + 1);
    g.declare(&h, Plan::Dual);
    assert!(g.campaign.bag.dual);

    // A shield takes the hand. The stance ends and the reason names the blade.
    g.campaign.bag.add(Item::Shield, 1);
    assert!(g.campaign.bag.equip(Item::Shield));
    g.declare(&h, Plan::Dual);
    assert_eq!(
        g.note,
        "Requires a broadsword, blessed sword or Ainkurn, a spare dagger and no shield."
    );
    assert!(!g.campaign.bag.dual);
}

#[test]
fn a_gift_refused_in_combat_gives_the_real_reason() {
    let (mut g, h) = fight(true);
    g.campaign.bag.add(Item::Elixir, 1);
    g.transfer(&h, Person::Wilhem, Item::Elixir);
    assert_ne!(g.note, "Unequip the item first.");
}

#[test]
fn hairline_and_the_oath_wait_for_something_to_break() {
    for i in 0..2 {
        // Hairline marks the foe, Blacksmith's Oath protects the wearer.
        for (gift, holder) in [(Gift::Fault, 2), (Gift::Mercy, i)] {
            for (armor, helmet) in [(0, false), (2, false), (0, true)] {
                let (mut g, _) = fight(true);
                g.units[holder].f.armor = armor;
                g.units[holder].f.helmet = helmet;
                g.fire_wonders(vec![pulse(i, gift), pulse(i, Gift::Edge)]);
                let worn = armor > 0 || helmet;
                // Bare, the charge stays and the next rule gets its chance.
                let used = if worn { gift } else { Gift::Edge };
                assert_eq!(
                    g.units[i].condition.imprint.spent,
                    used.bit(),
                    "{i} {gift:?} {armor} {helmet}"
                );
                assert_eq!(g.units[holder].condition.imprint.has(gift), worn);
            }
        }
    }
}

#[test]
fn stress_fracture_waits_for_a_blow_that_meets_armour() {
    let (mut g, _) = fight(false);
    g.units[0].condition.imprint.keep(Gift::Hammerfall);
    // A bare foe, then a leg that light armour leaves open.
    for (armor, kind) in [(0, Attack::Strike), (2, Attack::Limb)] {
        g.units[1].f.armor = armor;
        g.units[1].f.helmet = false;
        let s = opposed(&mut g, 0, kind, Defense::None, 9);
        assert!(s.damage.successes > 0 && !s.broken);
        assert!(g.hero().condition.imprint.has(Gift::Hammerfall), "{kind:?}");
    }
    assert!(opposed(&mut g, 0, Attack::Strike, Defense::None, 9).broken);
    assert!(g.hero().condition.imprint.empty());
}

/// Attack dice lost, difficulty added, half speed and extra metres.
fn setbacks(g: &Gate, i: usize) -> (u8, u8, bool, u8) {
    let (m, c) = (g.profile(i).mods, &g.units[i].condition);
    (m.attack_penalty, m.difficulty, c.hobbled, c.next_stride)
}

#[test]
fn splint_and_its_cursed_link_clear_what_really_slows_the_party() {
    use inventory::gems::Echo as Stone;
    for i in 0..2 {
        for (gift, metres) in [(Gift::Set, 0), (Gift::Spring, 4)] {
            for (round, harm, said) in [
                (1, Stone::Hobble, "half speed"),
                (1, Stone::Bind, "stumble"),
                // Off balance for the next round, then for the running one.
                (1, Stone::Shock, "imbalance"),
                (2, Stone::Shock, "imbalance"),
            ] {
                let (mut g, _) = fight(true);
                assert!(g.echo_effect(2, i, harm).is_some());
                g.round = round;
                g.fire_wonders(vec![pulse(i, gift), pulse(i, Gift::Edge)]);
                let why = format!("{i} {gift:?} {said} in round {round}");
                assert_eq!(g.units[i].condition.imprint.spent, gift.bit(), "{why}");
                assert!(serde_json::to_string(&g.feed).unwrap().contains(said));
                g.round = 2;
                assert_eq!(setbacks(&g, i), (0, 0, false, metres), "{why}");
            }
        }
    }
}

#[test]
fn splint_waits_for_something_to_clear() {
    use inventory::gems::Echo as Stone;
    for i in 0..2 {
        for (gift, over) in [(Gift::Set, false), (Gift::Set, true), (Gift::Spring, false)] {
            let (mut g, _) = fight(true);
            // The other one's trouble is not the wearer's.
            assert!(g.echo_effect(2, 1 - i, Stone::Bind).is_some());
            if over {
                assert!(g.echo_effect(2, i, Stone::Shock).is_some());
                g.round = 3;
            }
            if gift == Gift::Spring {
                g.units[i].condition.next_stride = 4;
            }
            g.fire_wonders(vec![pulse(i, gift), pulse(i, Gift::Edge)]);
            let spent = g.units[i].condition.imprint.spent;
            assert_eq!(spent, Gift::Edge.bit(), "{i} {gift:?} {over}");
            assert_eq!(setbacks(&g, 1 - i).0, 1);
        }
    }
}

#[test]
fn splint_steadies_a_wearer_whose_own_attack_was_botched() {
    let (mut g, h) = fight(false);
    equipped(&mut g, Item::Helm, Cue::Fumble, Gift::Set);
    let mut e = hit(Attack::Strike);
    e.s = Strike {
        attack: Roll {
            botch: true,
            dice: vec![1],
            ..Default::default()
        },
        ..Default::default()
    };
    g.rules.effects.push(e);
    g.order.truncate(g.turn + 1);
    g.phase = Phase::Resolve;
    g.finish(&h);
    assert_eq!(g.hero().condition.imprint.spent, Gift::Set.bit());
    assert_eq!(setbacks(&g, HERO).0, 0);
}

#[test]
fn false_death_also_turns_a_stake() {
    let (mut g, _) = fight(false);
    let f = &mut g.units[0].f;
    f.stamina = 0;
    f.armor = 0;
    f.fortitude = 0;
    g.units[0].condition.imprint.keep(Gift::Luck);
    let s = opposed(&mut g, 1, Attack::Stake, Defense::None, 10);
    assert!(s.charm.rescued && !s.staked);
    let f = g.hero().f;
    assert_eq!(f.wounds + s.lost, f.health() - 1);
    assert!(!g.hero().condition.imprint.has(Gift::Luck));
}

/// Land these lethal blows on one party member at the same initiative. The
/// flag marks a blow that False Death already answered when it was rolled.
fn together(g: &mut Gate, h: &Handle, to: usize, blows: &[(u8, bool)]) {
    for &(lost, rescued) in blows {
        let mut e = hit(Attack::Strike);
        e.who = g.team();
        e.to = to;
        e.s.lost = lost;
        e.s.damage_type = Damage::Lethal;
        e.s.charm.rescued = rescued;
        g.rules.effects.push(e);
    }
    g.order.truncate(g.turn + 1);
    g.phase = Phase::Resolve;
    g.finish(h);
}

#[test]
fn false_death_also_stops_blows_that_are_fatal_only_together() {
    for i in 0..2 {
        for (blows, ready) in [
            ([(2, false), (2, false)], true),
            ([(2, false), (3, true)], false),
            ([(3, true), (7, false)], false),
        ] {
            let (mut g, h) = fight(true);
            g.units[i].f.wounds = 3;
            if ready {
                g.units[i].condition.imprint.keep(Gift::Luck);
            }
            together(&mut g, &h, i, &blows);
            let u = &g.units[i];
            assert!(u.alive(), "{i} {blows:?}");
            assert_eq!(u.f.health() - u.f.wounds, 1, "{i} {blows:?}");
            assert!(!u.condition.imprint.has(Gift::Luck));
            // Once is once.
            together(&mut g, &h, i, &[(1, false)]);
            assert!(!g.units[i].alive());
        }
    }
}

#[test]
fn false_death_waits_while_simultaneous_blows_leave_a_level() {
    let (mut g, h) = fight(false);
    g.units[0].condition.imprint.keep(Gift::Luck);
    together(&mut g, &h, 0, &[(3, false), (3, false)]);
    assert_eq!(g.hero().f.wounds, 6);
    assert!(g.hero().condition.imprint.has(Gift::Luck));
}

#[test]
fn a_foe_who_falls_only_to_two_simultaneous_blows_is_a_kill() {
    let (mut g, h) = fight(true);
    equipped(&mut g, Item::Sword, Cue::Finish, Gift::Edge);
    let foe = g.team();
    let f = &mut g.units[foe].f;
    f.wounds = f.health() - 3;
    // The companion strikes first, then the wearer.
    for who in [1, 0] {
        let mut e = hit(Attack::Strike);
        (e.who, e.to) = (who, foe);
        e.s.lost = 2;
        e.s.damage_type = Damage::Lethal;
        g.rules.effects.push(e);
    }
    g.order.truncate(g.turn + 1);
    g.phase = Phase::Resolve;
    g.finish(&h);
    assert!(!g.units[foe].alive());
    assert!(g.hero().condition.imprint.has(Gift::Edge));
}

#[test]
fn readied_protection_also_meets_a_flame() {
    let (mut g, h) = fight(true);
    let shown = [Gift::Shell, Gift::Brace, Gift::Halo, Gift::Luck];
    for x in shown {
        g.units[0].condition.imprint.keep(x);
    }
    let last = g.units[0].f.health() - 1;
    let ready = |g: &Gate| shown.map(|x| g.units[0].condition.imprint.has(x));
    let burn = |g: &mut Gate, i: usize, n: u8| {
        g.queue_burn(i, i, n);
        g.resolve_burns(&h, &mut vec![], &mut vec![]);
        (g.units[i].f.wounds, g.units[i].f.aggravated)
    };
    // The strongest ward answers first, and alone.
    assert_eq!(burn(&mut g, 0, 2), (0, 0));
    assert_eq!(ready(&g), [false, true, true, true]);
    // White Halo changes what a smaller ward lets through.
    assert_eq!(burn(&mut g, 0, 2), (1, 0));
    assert_eq!(ready(&g), [false, false, false, true]);
    g.units[0].f.wounds = last;
    assert_eq!(burn(&mut g, 0, 3), (last, 0));
    assert!(g.hero().alive());
    assert_eq!(ready(&g), [false; 4]);
    let told = serde_json::to_string(&g.feed).unwrap();
    for x in shown {
        assert!(told.contains(x.name()), "{}", x.name());
    }
    // A friend's ward counts as well. A flame with nothing in its way still burns.
    g.units[1].condition.imprint.keep(Gift::Brace);
    assert_eq!(burn(&mut g, 1, 2), (1, 1));
    assert!(!g.units[1].condition.imprint.has(Gift::Brace));
    burn(&mut g, 0, 1);
    assert!(!g.hero().alive());
}

#[test]
fn one_false_death_answers_a_flame_and_the_blows_of_the_same_moment() {
    for i in 0..2 {
        // The flame alone kills, only both kill, or the blow was answered
        // when it was rolled.
        for (flame, blow, ready) in [
            (9, (1, false), true),
            (1, (6, false), true),
            (2, (3, true), false),
            (9, (3, true), false),
        ] {
            let (mut g, h) = fight(true);
            g.units[i].f.wounds = 3;
            if ready {
                g.units[i].condition.imprint.keep(Gift::Luck);
            }
            g.queue_burn(i, i, flame);
            together(&mut g, &h, i, &[blow]);
            let u = &g.units[i];
            assert!(u.alive(), "{i} {flame} {blow:?}");
            assert_eq!(u.f.health() - u.f.wounds, 1, "{i} {flame} {blow:?}");
            assert!(!u.condition.imprint.has(Gift::Luck));
            // The next flame is another moment.
            g.queue_burn(i, i, 1);
            together(&mut g, &h, i, &[]);
            assert!(!g.units[i].alive());
        }
    }
}

/// Puts on mail with this trigger, or lends it if no mail draws it.
fn mail_with(g: &mut Gate, cue: Cue) -> Option<Loan> {
    if cue as usize >= draw::OLD_CUES {
        return Some(lend(Person::Christof, cue, Gift::Brace));
    }
    let gift = (1..1_000_000)
        .filter_map(|k| old(Item::Mail, District::Vienna, k).inscription())
        .find(|r| r.cue == cue)
        .unwrap()
        .gift;
    equipped(g, Item::Mail, cue, gift);
    None
}

/// Every trigger that worn mail answers with when this blow lands.
fn woken(e: &Effect) -> Vec<Cue> {
    let woken = |&cue: &Cue| {
        let (mut g, _) = fight(false);
        let _worn = mail_with(&mut g, cue);
        let mut pulses = vec![];
        g.collect_wonders(e, &mut pulses);
        assert!(pulses.len() < 2, "{cue:?} answers the same blow twice");
        !pulses.is_empty()
    };
    Cue::ALL.iter().copied().filter(woken).collect()
}

#[test]
fn a_counter_hurts_the_attacker_and_credits_the_one_who_parried() {
    use Cue::*;
    let mut e = hit(Attack::Punch);
    e.s.counter = true;
    e.s.defended_by = Some(Defense::Parry(0));
    e.s.attack.successes = 1;
    e.s.defense = Roll {
        successes: 4,
        dice: vec![7, 8, 9, 6],
        ..Default::default()
    };
    // The foe parries the hero's punch and wounds him.
    assert_eq!(woken(&e), [Steel, Bleed, First, Ambushed]);
    e.s.attack.successes = 0;
    assert_eq!(woken(&e), [Miss, Steel, Bleed, First, Ambushed]);
    e.s.attack.botch = true;
    assert_eq!(woken(&e), [Fumble, Steel, Bleed, First, Ambushed]);
    // The hero parries the foe's punch and wounds it.
    (e.who, e.to) = (1, 0);
    let mine = |e: &Effect| {
        let all = woken(e);
        assert!(all.contains(&Counter) && !all.contains(&Miss) && !all.contains(&Fumble));
        all.into_iter()
            .filter(|c| c.side() == Side::Defend)
            .collect::<Vec<_>>()
    };
    assert_eq!(mine(&e), [Botch]);
    e.s.attack.botch = false;
    e.s.attack.successes = 1;
    assert_eq!(mine(&e), [Parry, Turn]);
}

#[test]
fn a_bite_that_drinks_is_a_bite_and_nothing_else() {
    let mut e = hit(Attack::Feed(2));
    e.s.lost = 0;
    e.s.damage = Roll::default();
    assert_eq!(woken(&e), [Cue::Fang]);
    e.s.connected = false;
    assert_eq!(woken(&e), []);
    // The foe parries the fangs and strikes back.
    e.s.connected = true;
    e.s.lost = 1;
    e.s.counter = true;
    assert!(!woken(&e).contains(&Cue::Fang));
    assert!(woken(&hit(Attack::Bite)).contains(&Cue::Fang));
}

#[test]
fn a_countered_attacker_still_suffers_the_wound() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Mail, Cue::Bleed, Gift::Brace);
    let mut e = hit(Attack::Punch);
    e.s.counter = true;
    e.s.lost = 1;
    e.s.damage_type = Damage::Lethal;
    apply(&mut g, &e);
    assert!(g.hero().condition.imprint.has(Gift::Brace));
}

#[test]
fn white_halo_answers_the_flame_jet_that_really_burns() {
    let (mut g, _) = fight(true);
    let burn = |g: &mut Gate, i: usize| {
        let s = clash(g, (2, i), Attack::Jet, Defense::None, || 8);
        assert!(s.connected);
        (s.lost, s.damage_type)
    };
    for i in 0..2 {
        assert_eq!(burn(&mut g, i), (1, Damage::Aggravated));
        g.units[i].condition.imprint.keep(Gift::Halo);
        // Fortitude or a ward alone stops these, so the gift is not needed.
        g.units[i].f.fortitude = 2;
        assert_eq!(burn(&mut g, i).0, 0);
        g.units[i].f.fortitude = 0;
        g.units[i].condition.imprint.keep(Gift::Shell);
        assert_eq!(burn(&mut g, i).0, 0);
        assert!(!g.units[i].condition.imprint.has(Gift::Shell));
        assert!(g.units[i].condition.imprint.has(Gift::Halo));

        assert_eq!(burn(&mut g, i), (1, Damage::Lethal));
        assert!(g.units[i].condition.imprint.empty());
        assert_eq!(burn(&mut g, i), (1, Damage::Aggravated));
    }
}

#[test]
fn tell_waits_for_a_called_shot_and_ignores_a_body_shot() {
    let (mut g, _) = fight(false);
    g.units[1].f.armor = 2;
    let body = |mode| Gun::Compact.shot(mode);
    let bullet = |zone, gap| {
        let fire = Gun::Pistol.shot(FireMode::Single).fire().unwrap();
        Attack::called(Delivery::Bullet(fire), zone, gap)
    };
    let bow = |zone, gap| Attack::called(Delivery::Bow, zone, gap);
    for (kind, named) in [
        (Attack::Strike, false),
        (Attack::Shot, false),
        (Attack::Throw, false),
        (body(FireMode::Single), false),
        (body(FireMode::Burst), false),
        (body(FireMode::Auto), false),
        (body(FireMode::Strafe), false),
        (Attack::Head, true),
        (bow(Location::Leg, false), true),
        (bow(Location::Body, true), true),
        (bullet(Location::Hand, false), true),
        // Aimed between the plates of the body armour.
        (bullet(Location::Body, true), true),
    ] {
        let bonus = |g: &Gate| g.offense(0, kind, 1).mods.attack_bonus;
        g.units[0].condition.imprint = Imprint::default();
        let before = bonus(&g);
        g.units[0].condition.imprint.keep(Gift::Read);
        assert_eq!(bonus(&g), before + 2 * u8::from(named), "{kind:?}");
        let s = opposed(&mut g, 0, kind, Defense::None, 8);
        assert!(!s.attack.dice.is_empty(), "{kind:?} was never rolled");
        assert_eq!(
            g.hero().condition.imprint.has(Gift::Read),
            !named,
            "{kind:?}"
        );
    }
}

/// The first foe takes a turn against a ready Blind Spot. Is it still ready?
fn veiled(g: &mut Gate, h: &Handle) -> bool {
    g.units[0].condition.imprint.keep(Gift::Veil);
    g.units[1].acted = false;
    g.turn = 1;
    g.phase = Phase::Enemy;
    g.enemy_attack(h);
    assert!(g.units[1].acted && g.pending.is_none());
    g.hero().condition.imprint.has(Gift::Veil)
}

#[test]
fn blind_spot_is_used_up_when_it_takes_a_foes_last_dice() {
    let (mut g, h) = fight(false);
    let dice = |g: &Gate, k| g.offense(1, k, 0).attack_pool(k);
    g.units[1].f.wounds = 6;
    assert!(dice(&g, Attack::Strike) > 0);
    assert!(!veiled(&mut g, &h));
    assert!(g.history.iter().any(|l| l.contains(Gift::Veil.name())));
    // The attack after it has its dice again.
    assert!(dice(&g, Attack::Strike) > 0);

    // Without the gift this foe would shoot. It has no blow at this range.
    let shot = Gun::Pistol.shot(FireMode::Single);
    g.units[1].kind = Kind::Resident(Resident::VenPistol);
    g.units[1].f.mods.firearms = 3;
    g.units[1].at = [5. * METRE, 0., 0.];
    assert!(dice(&g, shot) > 0 && !g.can_hit(&h, 1, 0, Attack::Strike));
    assert!(!veiled(&mut g, &h));
}

#[test]
fn blind_spot_waits_when_the_foe_had_no_attack_to_lose() {
    let (mut g, h) = fight(false);
    g.units[1].f.wounds = 6;
    let near = g.units[1].at;
    g.units[1].at = [5. * METRE, 0., 0.];
    assert!(veiled(&mut g, &h));
    // The penalty of a botch alone already takes the only die.
    g.units[1].at = near;
    g.units[1].condition.stumble = true;
    assert!(veiled(&mut g, &h));
    assert!(!g.units[1].condition.stumble);
    assert!(!veiled(&mut g, &h));
}

#[test]
fn stillness_waits_until_there_is_pain_to_ignore() {
    let (mut g, _) = fight(false);
    let dice = |g: &Gate| g.offense(0, Attack::Strike, 1).attack_pool(Attack::Strike);
    let ready = |g: &Gate| g.hero().condition.imprint.has(Gift::Breath);
    let fresh = dice(&g);
    g.units[0].condition.imprint.keep(Gift::Breath);
    // Neither a whole body nor a first bruise costs any dice.
    for wounds in [0, 1] {
        g.units[0].f.wounds = wounds;
        assert!(!g.offense(0, Attack::Strike, 1).mods.ignore_pain);
        opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
        assert!(ready(&g), "{wounds} wounds");
    }
    g.units[0].f.wounds = 4;
    g.rules.pain = true;
    opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
    assert!(ready(&g), "Willpower already held the pain back");
    g.rules.pain = false;
    assert_eq!(dice(&g), fresh);
    opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
    assert!(!ready(&g));
    assert_eq!(dice(&g) + 2, fresh);
}

#[test]
fn a_guard_marked_by_dowsing_or_grudge_fails_against_whoever_attacks_first() {
    let dodge = Defense::Dodge(0);
    for gift in [Gift::Quench, Gift::Vendetta] {
        for who in [0, 1] {
            let (mut g, _) = fight(true);
            assert!(g.grant(0, 2, gift).is_some());
            // An attack that nobody defends against leaves the mark alone.
            let open = clash(&mut g, (who, 2), Attack::Strike, Defense::None, || 3);
            assert!(!open.charm.dispelled);
            let first = clash(&mut g, (who, 2), Attack::Strike, dodge, || 3);
            assert!(first.charm.dispelled && first.defense.dice.is_empty());
            let second = clash(&mut g, (who, 2), Attack::Strike, dodge, || 3);
            assert!(!second.charm.dispelled && !second.defense.dice.is_empty());
        }
        let rule = Rule {
            cue: Cue::Rebuff,
            gift,
        };
        for text in [gift.effect(), rule.brief()] {
            assert!(
                text.contains("oe's next") && text.contains("fails"),
                "{text}"
            );
        }
    }
}

#[test]
fn off_beat_only_promises_to_clear_a_slow_rise_that_is_already_coming() {
    let (mut g, _) = fight(false);
    g.units[0].condition.rise_slow = g.round + 1;
    assert!(g.grant(0, 1, Gift::Rally).is_some());
    let c = &g.hero().condition;
    assert_eq!((c.rise_slow, c.next_stride), (0, 2));
    assert!(c.imprint.empty(), "nothing is kept for a later fall");
    let rule = Rule {
        cue: Cue::Dodge,
        gift: Gift::Rally,
    };
    for text in [rule.gift.effect(), rule.brief()] {
        assert!(text.contains("slow rise") && text.contains("2 m"), "{text}");
        assert!(!text.contains("your next slow rise"), "{text}");
    }
}

#[test]
fn off_beat_does_not_report_metres_when_a_longer_stride_is_waiting() {
    let (mut g, _) = fight(false);
    let next = g.round + 1;
    let mut told = |slow, stride| {
        let c = &mut g.units[0].condition;
        c.rise_slow = if slow { next } else { 0 };
        c.next_stride = stride;
        g.grant(0, 1, Gift::Rally)
    };
    assert_eq!(told(true, 3).unwrap(), "Slow rise cleared");
    assert_eq!(told(true, 0).unwrap(), "Slow rise cleared / +2 m");
    assert_eq!(told(false, 0).unwrap(), "+2 m next move");
    assert_eq!(told(false, 3), None);
    assert_eq!(g.hero().condition.next_stride, 3);
}

#[test]
fn recoil_hinders_the_foes_attack_and_defence_and_every_text_says_so() {
    let (mut g, _) = fight(false);
    let dodge = Defense::Dodge(0);
    let rolls = |g: &Gate| {
        let foe = g.offense(1, Attack::Strike, 0);
        let guard = g.defending(0, 1, dodge);
        [
            Attack::Strike.difficulty(foe, g.defending(1, 0, Defense::None)),
            guard.defense_difficulty(dodge, Attack::Strike),
        ]
    };
    let before = rolls(&g);
    let told = g.grant(0, 1, Gift::Recoil).unwrap();
    assert_eq!(rolls(&g), before);
    g.round += 1;
    assert_eq!(rolls(&g), before.map(|n| n + 1));
    g.round += 1;
    assert_eq!(rolls(&g), before);
    let rule = Rule {
        cue: Cue::Touch,
        gift: Gift::Recoil,
    };
    let card = Item::Afterglow.note();
    for text in [rule.gift.effect(), rule.brief(), card, told.as_str()] {
        for part in ["attack", "defen", "+1", "difficulty", "next round"] {
            assert!(text.contains(part), "{part} is missing: {text}");
        }
    }
}

#[test]
fn a_countered_botch_still_counts() {
    let (mut g, _) = fight(false);
    equipped(&mut g, Item::Mail, Cue::Botch, Gift::Brace);
    let mut e = hit(Attack::Punch);
    e.who = 1;
    e.to = 0;
    e.s.counter = true;
    e.s.attack.botch = true;
    e.s.attack.successes = 0;
    e.s.defense.successes = 2;
    apply(&mut g, &e);
    assert!(g.hero().condition.imprint.has(Gift::Brace));
}

/// A foe's punch without a success. This party member parries and strikes back.
fn struck_back(g: &mut Gate, i: usize) -> Strike {
    let (foe, k) = (g.team(), Attack::Punch);
    let miss = vec![2; g.offense(foe, k, i).attack_pool(k).into()];
    let mut dice = miss.into_iter().chain(std::iter::repeat(8));
    let s = clash(g, (foe, i), k, Defense::Parry(0), || dice.next().unwrap());
    assert!(s.counter && s.damage.successes > 0);
    s
}

#[test]
fn a_blow_struck_back_uses_the_gifts_for_the_next_hit() {
    for i in 0..2 {
        for (gift, weapon, plain, changed) in [
            (
                Gift::Brand,
                Weapon::Sword,
                Damage::Lethal,
                Damage::Aggravated,
            ),
            (Gift::Temper, Weapon::Staff, Damage::Bashing, Damage::Lethal),
        ] {
            let (mut g, _) = fight(true);
            g.units[i].f.weapon = weapon;
            g.units[i].condition.imprint.keep(gift);
            assert_eq!(struck_back(&mut g, i).damage_type, changed, "{gift:?}");
            assert!(g.units[i].condition.imprint.empty(), "{gift:?}");
            assert_eq!(struck_back(&mut g, i).damage_type, plain, "{gift:?}");
        }

        let (mut g, _) = fight(true);
        let foe = g.team();
        g.units[foe].f.armor = 8;
        let plain = struck_back(&mut g, i);
        assert!(!plain.broken);
        g.units[i].condition.imprint.keep(Gift::Edge);
        let sharp = struck_back(&mut g, i);
        assert_eq!(sharp.damage.dice.len(), plain.damage.dice.len() + 2);
        g.units[i].condition.imprint.keep(Gift::Hammerfall);
        assert!(struck_back(&mut g, i).broken);
        g.units[foe].condition.imprint.keep(Gift::Fault);
        let bypass = struck_back(&mut g, i);
        assert!(bypass.charm.bypass);
        assert_eq!(bypass.soak.dice.len() + 8, plain.soak.dice.len());
        for u in [i, foe] {
            assert!(g.units[u].condition.imprint.empty());
        }
    }
}

#[test]
fn daybreak_needs_the_enchanted_weapon_to_strike_back() {
    for dagger in [false, true] {
        let (mut g, _) = fight(false);
        equipped(&mut g, Item::Axe, Cue::Clean, Gift::Sun);
        g.units[0].f.mods.parrying_dagger = dagger;
        let s = struck_back(&mut g, 0);
        assert_eq!(s.charm.daybreak, !dagger);
        assert_eq!(s.damage_type == Damage::Aggravated, !dagger);
        // The charge is only gone when it worked.
        assert_eq!(g.hero().condition.imprint.allows(Gift::Sun, 1), dagger);
    }
}

#[test]
fn a_parry_that_strikes_no_blow_keeps_the_gifts_for_the_next_hit() {
    let (mut g, _) = fight(false);
    for gift in [Gift::Brand, Gift::Temper, Gift::Edge, Gift::Hammerfall] {
        g.units[0].condition.imprint.keep(gift);
    }
    g.units[1].condition.imprint.keep(Gift::Fault);
    let waiting = |g: &Gate| [0, 1].map(|i| g.units[i].condition.imprint);
    let before = waiting(&g);
    // A sword is only turned aside. Barehanded, a tie is not enough either.
    g.units[1].f.brawl = 3;
    for kind in [Attack::Strike, Attack::Punch] {
        let s = opposed(&mut g, 1, kind, Defense::Parry(0), 8);
        assert!(!s.counter && !s.connected, "{kind:?}");
        assert_eq!(waiting(&g), before, "{kind:?}");
    }
}

#[test]
fn the_parry_preview_counts_a_waiting_whetstone() {
    let (mut g, _) = fight(false);
    let hint = |g: &Gate| g.defense_hint(Defense::Parry(0), 0, true).join(" ");
    assert!(!hint(&g).contains("Whetstone"));
    g.units[0].condition.imprint.keep(Gift::Edge);
    let text = hint(&g);
    assert!(text.contains("+ net +2 Whetstone dice."), "{text}");
    assert!(g.hero().condition.imprint.has(Gift::Edge));
}

#[test]
fn the_calculation_counts_whetstone() {
    let (mut g, _) = fight(false);
    let line = |lines: Vec<String>| {
        lines
            .into_iter()
            .find(|l| l.starts_with("Damage") || l.starts_with("Disarm   /"))
            .unwrap()
    };
    g.units[0].f.wounds = 2;
    let pool = |g: &Gate| Attack::Strike.damage_pool(g.attack_profile(Attack::Strike, 1), 0);
    let plain = pool(&g);
    g.units[0].condition.imprint.keep(Gift::Edge);
    assert_eq!(pool(&g), plain + 2);
    let text = line(g.attack_hint(Attack::Strike, Some(1), 0, true));
    assert!(
        text.contains("+ net successes -1 wounds +2 Whetstone at 6"),
        "{text}"
    );
    // The short hint shows the same dice.
    let text = line(g.attack_hint(Attack::Strike, Some(1), 0, false));
    assert!(text.contains("+2 Whetstone"), "{text}");
    // Knocking a weapon away does no damage and keeps the gift.
    let text = line(g.attack_hint(Attack::Disarm, Some(1), 0, true));
    assert!(!text.contains("Whetstone"), "{text}");
    // In a plan only the first blow has it.
    let blow = Some(series::Step::Attack(Attack::Strike, Some(1)));
    let plan = series::Series([blow, blow, None, None]);
    let text = line(g.step_hint(plan, 0, true));
    assert!(text.contains("+2 Whetstone"), "{text}");
    let text = line(g.step_hint(plan, 1, true));
    assert!(!text.contains("Whetstone"), "{text}");
}

/// The signed numbers of a calculation line add up to the dice it explains.
fn named_dice(line: &str) -> i32 {
    line.split_whitespace()
        .filter_map(|word| word.parse::<i32>().ok())
        .sum()
}

#[test]
fn every_extra_attack_die_is_named_after_its_source() {
    for (gift, k, name) in [
        (Gift::Read, Attack::Head, "+2 Tell"),
        (Gift::Lead, Attack::Strike, "+2 Wayfinder"),
    ] {
        let (mut g, _) = fight(false);
        g.units[0].condition.imprint.keep(gift);
        let text = g.attack_hint(k, Some(1), 0, true).join(" ");
        assert!(text.contains(name), "{text}");
        assert!(!text.contains("held target"), "{text}");
    }
    let (mut g, _) = fight(false);
    g.units[0].condition.imprint.keep(Gift::Read);
    g.units[0].condition.imprint.keep(Gift::Lead);
    g.units[0].wild_mut().rage = 2;
    g.units[1].condition.powers.opening = 3;
    g.units[1].condition.blinded = 1;
    let line = &g.attack_hint(Attack::Head, Some(1), 0, true)[2];
    for part in [
        "+2 Tell",
        "+2 Wayfinder",
        "+3 opening",
        "+2 frenzy",
        "+2 blinded target",
    ] {
        assert!(line.contains(part), "{line}");
    }
    let pool = g.attack_profile(Attack::Head, 1).attack_pool(Attack::Head);
    assert_eq!(named_dice(line), i32::from(pool), "{line}");
}

#[test]
fn every_lost_attack_die_is_named_after_its_source() {
    let (mut g, _) = fight(false);
    g.units[0].f.dex = 5;
    g.units[0].f.skill = 5;
    g.units[0].condition.stumble = true;
    g.units[0].hostile_mut().spell =
        serde_json::from_value(serde_json::json!({"art": "Fear", "dice": 1, "left": 2})).unwrap();
    g.units[1].condition.powers.faded = true;
    g.units[1].f.weapon = Weapon::Spear;
    let line = &g.attack_hint(Attack::Strike, Some(1), 0, true)[2];
    for part in [
        "-1 stumble",
        "-1 Dread Gaze",
        "-2 fading target",
        "-1 reach",
    ] {
        assert!(line.contains(part), "{line}");
    }
    let pool = g
        .attack_profile(Attack::Strike, 1)
        .attack_pool(Attack::Strike);
    assert_eq!(named_dice(line), i32::from(pool), "{line}");
}

#[test]
fn a_plan_names_spent_dice_on_its_first_arrow_only() {
    let (mut g, _) = fight(false);
    g.units[2].at[0] = 6. * METRE;
    g.units[0].condition.imprint.keep(Gift::Lead);
    g.units[1].condition.powers.opening = 2;
    let shot = Some(series::Step::Attack(Attack::Shot, Some(1)));
    let plan = series::Series([shot, shot, None, None]);
    let costs = g.series_preview(plan).unwrap();
    for (i, (n, _)) in costs.into_iter().enumerate() {
        let line = &g.step_hint(plan, i, true)[2];
        assert_eq!(named_dice(line), i32::from(n), "{line}");
        for name in ["+2 Wayfinder", "+2 opening"] {
            assert_eq!(line.contains(name), i == 0, "{line}");
        }
    }
}

#[test]
fn afterimage_waits_for_an_active_defence() {
    let (mut g, _) = fight(false);
    let fresh = g.units[0].f;
    g.units[0].condition.imprint.keep(Gift::Echo);
    let s = opposed(&mut g, 1, Attack::Strike, Defense::None, 8);
    assert_eq!(s.defense.successes, 0);
    assert!(g.hero().condition.imprint.has(Gift::Echo));
    g.units[0].f = fresh;
    let s = opposed(&mut g, 1, Attack::Strike, Defense::Dodge(0), 8);
    assert_eq!(s.charm.guard, 1);
    assert!(!g.hero().condition.imprint.has(Gift::Echo));
}

#[test]
fn false_death_also_stops_a_flood_of_bashing() {
    let (mut g, _) = fight(false);
    g.units[0].condition.imprint.keep(Gift::Luck);
    let f = &mut g.units[0].f;
    f.wounds = 5;
    f.bashing = 5;
    f.armor = 0;
    f.stamina = 0;
    g.units[1].f.weapon = Weapon::Staff;
    let s = opposed(&mut g, 1, Attack::Strike, Defense::None, 9);
    assert_eq!(s.damage_type, Damage::Bashing);
    let mut after = g.units[0].f;
    after.injure(s.damage_type, s.lost);
    assert!(s.charm.rescued && after.conscious());
    assert!(!g.hero().condition.imprint.has(Gift::Luck));
}

#[test]
fn the_forecast_before_a_fight_uses_the_first_round_that_will_be_rolled() {
    let (mut g, h) = fight(false);
    g.phase = Phase::Explore;
    g.round = 0;
    g.campaign.rounds = 4;
    g.refresh(&h);
    assert_eq!(g.profile(HERO).mods.kit.beat, 0);
    // Once the round has started, the counter already stands on it.
    g.round = 1;
    g.campaign.rounds = 5;
    assert_eq!(g.profile(HERO).mods.kit.beat, 0);
}

#[test]
fn an_exploration_turn_grants_the_movement_the_sheet_shows() {
    use vtm_game::rpg::dark_ages::Edge;
    let (mut g, h) = fight(false);
    g.phase = Phase::Explore;
    g.round = 0;
    let mut seen = [false; 2];
    for rounds in 0..5 {
        g.campaign.rounds = rounds;
        g.refresh(&h);
        let plain = g.profile(HERO).movement();
        g.units[HERO].f.mods.kit.add(Edge::Stride, 2);
        let shown = g.profile(HERO).movement();
        g.explore_turn();
        assert_eq!(g.remaining, shown * METRE, "After round {rounds}");
        seen[usize::from(shown > plain)] = true;
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn a_gear_comparison_counts_the_same_round_as_the_sheet() {
    use inventory::affix::Line;
    use vtm_game::rpg::dark_ages::Edge;
    let line = |stat, rank| Some(Line { stat, rank });
    let mut seen = HashSet::new();
    // Before a fight the sheet stands on its first round. In a fight the
    // counter already does.
    for (round, phase) in [(0, Phase::Explore), (1, Phase::Player), (2, Phase::Player)] {
        for rounds in 0..5 {
            let (mut g, h) = fight(false);
            g.phase = phase;
            g.round = round;
            g.campaign.rounds = rounds;
            let mut p = Piece::roll(Item::Sword, District::Prague, 82);
            p.curse = None;
            p.stats = [None; 5];
            p.stats[0] = line(Edge::Blade, 2);
            p.stats[1] = line(Edge::Opening, 5);
            g.campaign.bag.add(Item::Sword, 1);
            g.campaign.bag.pieces.0.push(p);
            let note = g.compare_copy(Item::Sword, Some(p));
            assert!(g.campaign.bag.wear_piece(p.mark));
            g.refresh(&h);
            let shown = g.profile(HERO).attack_pool(Attack::Strike);
            assert!(
                note.contains(&format!("Strike {shown}d")),
                "Round {round}, {rounds} rounds fought: {shown} dice on the sheet, {note}"
            );
            seen.insert(shown);
        }
    }
    assert_eq!(seen.len(), 3);
}

#[test]
fn a_plan_spends_a_primed_guard_on_its_first_dodge_only() {
    let (mut g, _) = fight(false);
    g.units[2].at[0] = 6. * METRE;
    let dodge = Some(series::Step::Guard(Defense::Dodge(0)));
    let plan = series::Series([dodge, dodge, None, None]);
    let plain = g.series_preview(plan).unwrap();
    g.units[0].condition.imprint.keep(Gift::Vow);
    let primed = g.series_preview(plan).unwrap();
    assert_eq!(primed[0].0, plain[0].0 + 3);
    assert_eq!(primed[1], plain[1]);
}
#[test]
fn a_readied_afterimage_shows_its_success_on_the_next_guard_only() {
    let (mut g, _) = fight(false);
    let dodge = Some(series::Step::Guard(Defense::Dodge(0)));
    let plan = series::Series([dodge, dodge, None, None]);
    let first = |g: &Gate, i| g.step_hint(plan, i, false)[0].clone();
    assert!(!first(&g, 0).contains("success"), "{}", first(&g, 0));
    g.units[0].condition.imprint.keep(Gift::Echo);
    assert!(first(&g, 0).contains("+1 success"), "{}", first(&g, 0));
    assert!(!first(&g, 1).contains("success"), "{}", first(&g, 1));
}
#[test]
fn a_planned_volley_spends_a_primed_charm_on_its_first_arrow_only() {
    let (mut g, _) = fight(false);
    g.units[2].at[0] = 6. * METRE;
    g.units[1].f.shield = false;
    let shot = Some(series::Step::Attack(Attack::Shot, Some(1)));
    let plan = series::Series([shot, shot, None, None]);
    let plain = g.series_preview(plan).unwrap();
    g.units[0].condition.imprint.keep(Gift::Lead);
    let primed = g.series_preview(plan).unwrap();
    assert_eq!(primed[0].0, plain[0].0 + 2);
    assert_eq!(primed[1], plain[1]);
}

#[test]
fn every_step_of_a_plan_rolls_the_dice_it_was_promised() {
    use series::{Series, Step};
    let shot = Some(Step::Attack(Attack::Shot, Some(1)));
    let dodge = Some(Step::Guard(Defense::Dodge(0)));
    for plan in [[shot, shot, dodge, None], [dodge, shot, dodge, None]] {
        let (mut g, _) = fight(false);
        g.units[2].at[0] = 6. * METRE;
        g.units[1].f.shield = false;
        for gift in [Gift::Lead, Gift::Vow, Gift::Step] {
            g.units[0].condition.imprint.keep(gift);
        }
        let costs = g.series_preview(Series(plan)).unwrap();
        let mut rolled = vec![];
        for (i, step) in plan.into_iter().flatten().enumerate() {
            let n = i as u8 + 1;
            rolled.push(match step {
                Step::Attack(k, _) => {
                    g.rules.extra = Some(tactics::Follow {
                        attack: k,
                        step: n,
                        target: 1,
                        fixed: true,
                        forecast: None,
                        relic: None,
                    });
                    let s = opposed(&mut g, 0, k, Defense::None, 8);
                    (s.attack.dice.len() as u8, s.difficulty)
                }
                Step::Guard(d) => {
                    g.rules.guard_step = n;
                    let s = opposed(&mut g, 1, Attack::Strike, d, 8);
                    (s.defense.dice.len() as u8, s.defense_difficulty)
                }
                _ => unreachable!(),
            });
        }
        assert_eq!(rolled, costs, "{plan:?}");
    }
}

#[test]
fn split_fire_forecasts_no_aimed_shot_gear() {
    use vtm_game::rpg::dark_ages::Edge;
    let (mut g, _) = fight(false);
    let b = &mut g.campaign.bag;
    b.clear_slot(Slot::Ranged);
    b.add(Item::Pistol, 1);
    b.add(Item::Nine, 15);
    assert!(b.equip(Item::Pistol));
    assert!(b.reload(Gun::Pistol) > 0);
    g.units[0].f.armor = 0;
    g.units[0].f.mods.firearms = 5;
    g.aim = Some((1, 3));
    let shot = Gun::Pistol.shot(FireMode::Single);
    let plan = series::Series([
        Some(series::Step::Attack(shot, Some(1))),
        Some(series::Step::Attack(shot, Some(2))),
        None,
        None,
    ]);
    let plain = g.series_preview(plan).unwrap();
    g.units[0].f.mods.kit.add(Edge::Sighted, 10);
    // A split volley gives up the aim, so no shot of it is an "aimed shot".
    assert_eq!(g.series_preview(plan).unwrap(), plain);
}

#[test]
fn the_initiative_note_keeps_to_the_roll_that_was_made() {
    use vtm_game::rpg::dark_ages::Edge;
    let (mut g, _) = fight(false);
    g.units[0].condition.initiative = "Initiative 15 = d10 [5] + rating 10".into();
    let before = g.initiative_hint(0);
    // A weapon drawn after the roll must not rewrite it.
    g.units[0].f.mods.kit.add(Edge::Quick, 5);
    assert_eq!(g.initiative_hint(0), before);
    // Before a roll the note still announces the gear.
    g.units[0].condition.initiative.clear();
    let now = g.initiative_hint(0).join(" ");
    assert!(now.contains("Equipment   /   +1 initiative"), "{now}");
}

#[test]
fn a_guard_planned_after_a_throw_forgets_the_thrown_weapon() {
    let (mut g, h) = fight(false);
    g.units[2].at[0] = 6. * METRE;
    let plan = series::Series([
        Some(series::Step::Attack(Attack::Throw, Some(1))),
        Some(series::Step::Guard(Defense::Dodge(0))),
        None,
        None,
    ]);
    let b = &mut g.campaign.bag;
    if b.count(Item::Dagger) == 0 {
        b.add(Item::Dagger, 1);
    }
    assert!(b.equip(Item::Dagger));
    g.refresh(&h);
    let plain = g.series_preview(plan).unwrap();
    for mark in 1..=20 {
        let b = &mut g.campaign.bag;
        b.clear_slot(Slot::Main);
        b.pieces.0.clear();
        b.pieces.0.push(Piece {
            edition: 0,
            ..Piece::example(Item::Dagger, mark, Item::Rain)
        });
        assert!(b.wear_piece(mark));
        g.refresh(&h);
        // The dagger and its dodge stone are in storage when the dodge is rolled.
        assert_eq!(g.series_preview(plan).unwrap()[1], plain[1], "mark {mark}");
    }
    // The real turn keeps the promise.
    for foe in 1..3 {
        g.units[foe].acted = true;
    }
    g.declare(&h, Plan::Series(plan));
    g.advance(&h, 2_000);
    g.advance(&h, 2_000);
    assert_eq!(g.campaign.bag.get(Slot::Main), None);
    let f = g.defending(1, HERO, g.guard);
    let real = (
        f.defense_pool(g.guard),
        f.defense_difficulty(g.guard, Attack::Strike),
    );
    assert_eq!(real, plain[1]);
}

#[test]
fn the_convent_at_night_and_its_second_attack_never_share_a_mark() {
    let mut both = 0;
    for seed in 1..=4000 {
        let mut c = Campaign::default().with_finds(seed);
        c.journey.room = prague::Room::Night;
        c.spoils(62, false);
        c.journey.room = prague::Room::Assault;
        c.spoils(62, false);
        both += usize::from(c.bag.pieces.0.len() == 2);
        assert!(c.bag.valid() && c.unique_pieces(), "campaign {seed}");
    }
    assert!(both > 100, "only {both} campaigns with two pieces");
}

#[test]
fn the_loot_window_shows_the_copy_that_is_then_taken() {
    let (mut g, h) = fight(false);
    g.phase = Phase::Explore;
    g.campaign.loot_seed = 13;
    let mut marks = std::collections::BTreeSet::new();
    // The same place pays out twice, two copies each time.
    for held in [0, 2] {
        g.sites = vec![Site {
            stand: None,
            container: true,
            key: 62,
            id: 0,
            at: g.hero().at,
            cell: 0,
            kind: SiteKind::Loot,
            name: "Chest",
            loot: vec![(Item::Arrow, 3), (Item::Helm, 2)],
            used: false,
        }];
        g.panel = Panel::Loot(0);
        let shown = g.loot_copy(Item::Helm).unwrap();
        // Looking twice or taking something else changes nothing.
        g.take_loot(&h, Some(Item::Arrow));
        assert_eq!(g.loot_copy(Item::Helm), Some(shown));
        g.take_loot(&h, Some(Item::Helm));
        assert!(g.sites[0].used);
        let pieces: Vec<_> = g.campaign.live_pieces().copied().collect();
        assert_eq!(pieces.len(), held + 2);
        assert!(marks.insert(shown.mark), "shown twice");
        assert!(pieces.contains(&shown));
        assert!(g.campaign.unique_pieces());
        g.campaign.level_mut().opened.clear();
    }
}

#[test]
fn the_log_names_the_hero_who_drops_prone() {
    for (who, name) in [(0, "Christof"), (1, "Wilhem")] {
        let (mut g, h) = fight(true);
        g.take_control(who);
        g.declare(&h, Plan::Prone);
        let line = format!("{name} drops prone. Light cover against missiles.");
        assert!(g.history.contains(&line), "{name}: {:?}", g.history);
    }
}

#[test]
fn off_hand_dagger_powers_count() {
    let mut b = inventory::Bag::empty();
    b.add(Item::Sword, 1);
    b.add(Item::Dagger, 1);
    b.pieces
        .0
        .push(Piece::example(Item::Dagger, 77, Item::Quill));
    assert!(b.equip(Item::Dagger));
    let main = b.kit(0, false);
    assert!(b.equip(Item::Sword));
    let bare = b.kit(0, false);
    assert_ne!(main, bare);
    // The plain sword adds nothing, so the dagger has to count exactly once.
    b.dual = true;
    assert_eq!(b.kit(0, false), main);
    assert!(b.has_stone(Item::Quill, false));
    for (sheathed, ranged, form) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        (b.sheathed, b.ranged) = (sheathed, ranged);
        assert_eq!(b.kit(0, form), bare);
        assert!(!b.has_stone(Item::Quill, form));
    }
}

#[test]
fn the_off_hand_dagger_brings_its_gifts_to_the_fight() {
    let (mut g, _) = fight(false);
    let gifts = |g: &Gate| {
        let mut pulses = vec![];
        g.collect_wonders(&hit(Attack::Strike), &mut pulses);
        pulses.iter().map(|p| p.rule.gift).collect::<Vec<_>>()
    };
    equipped(&mut g, Item::Dagger, Cue::Touch, Gift::Edge);
    assert!(g.campaign.bag.equip(Item::Sword));
    assert!(gifts(&g).is_empty());
    g.campaign.bag.dual = true;
    assert_eq!(gifts(&g), [Gift::Edge]);
    assert!(!g.attack_profile(Attack::Strike, 1).mods.charm.daybreak);

    equipped(&mut g, Item::Dagger, Cue::Clean, Gift::Sun);
    assert!(g.campaign.bag.equip(Item::Sword));
    let sun = |g: &Gate| g.attack_profile(Attack::Strike, 1).mods.charm.daybreak;
    assert!(!sun(&g));
    g.campaign.bag.dual = true;
    assert!(sun(&g));
    g.campaign.bag.sheathed = true;
    assert!(!sun(&g));
}

/// A flame that burns a hero counts like any other hit. One that backfires, or
/// that a hero threw, wakes nothing.
#[test]
fn a_hurled_flame_wakes_what_any_other_wound_would() {
    let flame = |from: usize, to: usize, n: u8| -> Vec<Cue> {
        let answers = |&cue: &Cue| {
            let (mut g, h) = fight(false);
            let _worn = mail_with(&mut g, cue);
            let mut pulses = vec![];
            g.queue_burn(from, to, n);
            g.resolve_burns(&h, &mut vec![], &mut pulses);
            assert!(pulses.len() < 2, "{cue:?} answers the same flame twice");
            !pulses.is_empty()
        };
        Cue::ALL.iter().copied().filter(answers).collect()
    };
    let mut e = hit(Attack::Jet);
    (e.who, e.to) = (1, 0);
    e.s = Strike {
        connected: true,
        lost: 2,
        damage_type: vtm_game::rpg::dark_ages::Damage::Aggravated,
        ..Default::default()
    };
    let same = woken(&e);
    for cue in [Cue::Ranged, Cue::Scar, Cue::First] {
        assert!(same.contains(&cue), "{same:?}");
    }
    assert_eq!(flame(1, 0, 2), same);
    assert!(flame(1, 1, 1).is_empty());
    assert!(flame(0, 1, 2).is_empty());
}

#[test]
fn backlash_answers_a_flame_like_any_other_wound() {
    let told = |g: &Gate| {
        (
            g.units[0].condition.imprint.has(Gift::Return),
            g.units[1].condition.distracted_in(g.round + 1),
        )
    };
    let burnt = |ward: bool, wounded: bool| {
        (0..5000)
            .find_map(|seed| {
                let (mut g, h) = fight(false);
                g.rng = seed;
                g.units[0].condition.imprint.keep(Gift::Return);
                if ward {
                    g.units[0].condition.imprint.keep(Gift::Shell);
                }
                g.throw_flame(1, 0, 3);
                let hit = g.units[0].rites().burn > 0;
                g.finish(&h);
                (hit && (g.units[0].f.wounds > 0) == wounded).then(|| told(&g))
            })
            .expect("a flame that ends like this")
    };
    assert_eq!(burnt(false, true), (false, true));
    // A flame that a ward stopped is no wound. The gift keeps waiting.
    assert_eq!(burnt(true, false), (true, false));
}

#[test]
fn hairline_waits_for_armour_that_the_weapon_does_not_pierce() {
    let blow = |weapon, armor, ready| {
        let (mut g, _) = fight(false);
        g.units[0].f.weapon = weapon;
        g.units[1].f.armor = armor;
        if ready {
            g.units[1].condition.imprint.keep(Gift::Fault);
        }
        let s = opposed(&mut g, 0, Attack::Strike, Defense::None, 8);
        assert_eq!(
            s.charm.bypass,
            ready && !g.units[1].condition.imprint.has(Gift::Fault)
        );
        (s.soak.dice.len(), s.charm.bypass)
    };
    for (weapon, pierced) in [(Weapon::Sword, 0), (Weapon::Spear, 2), (Weapon::Dagger, 2)] {
        for armor in 1..=pierced {
            let (with, without) = (blow(weapon, armor, true), blow(weapon, armor, false));
            assert_eq!(with, without, "{weapon:?} against armour {armor}");
        }
        let (with, without) = (
            blow(weapon, pierced + 1, true),
            blow(weapon, pierced + 1, false),
        );
        assert_eq!(with, (without.0 - 1, true), "{weapon:?}");
    }
}

/// The first blow of a plan spends a waiting gift only if that blow could use
/// it, so the second one still counts on it.
#[test]
fn a_planned_blow_leaves_hairline_where_the_weapon_pierces() {
    let later = |weapon, armor| {
        let (mut g, _) = fight(false);
        g.units[HERO].f.weapon = weapon;
        g.units[1].f.armor = armor;
        g.units[1].condition.imprint.keep(Gift::Fault);
        let mut now = series::Moment::default();
        now.used
            .attack(Attack::Strike, g.profile(HERO), Some((1, g.profile(1))));
        g.planned(Attack::Strike, Some(1), now).mods.charm.bypass
    };
    assert!(later(Weapon::Spear, 2));
    assert!(!later(Weapon::Spear, 3));
    assert!(!later(Weapon::Sword, 1));
}

#[test]
fn the_forecast_knows_that_a_marked_foe_cannot_guard() {
    let (mut g, _) = fight(false);
    // A wounded leader defends instead of saving its action.
    g.units[1].f.wounds = 2;
    let line = |g: &Gate| {
        g.attack_hint(Attack::Strike, Some(1), 0, true)
            .into_iter()
            .find(|l| l.starts_with("Expected"))
            .unwrap()
    };
    assert!(line(&g).contains("d10"), "{}", line(&g));
    g.units[1].condition.imprint.keep(Gift::Quench);
    assert!(line(&g).ends_with("fails this time"), "{}", line(&g));
    let d = g.enemy_guard(1, Attack::Strike);
    assert_ne!(d, Defense::None);
    let s = opposed(&mut g, HERO, Attack::Strike, d, 5);
    assert!(s.charm.dispelled && s.defense.dice.is_empty());
}

/// Guards answer while the others act. A throw that is declared between two of
/// them happens afterwards, so both still have the weapon in hand.
#[test]
fn a_guard_behind_a_queued_throw_still_has_the_weapon() {
    for (guard, gem) in [
        (Defense::Dodge(0), Item::Rain),
        (Defense::Parry(0), Item::Thorn),
    ] {
        for mark in 1..=8 {
            let (mut g, h) = fight(false);
            g.units[2].engaged = false;
            let b = &mut g.campaign.bag;
            b.clear_slot(Slot::Main);
            b.pieces.0.clear();
            b.pieces.0.push(Piece::example(Item::Dagger, mark, gem));
            assert!(b.wear_piece(mark));
            g.refresh(&h);
            let plan = series::Series([
                Some(series::Step::Guard(guard)),
                Some(series::Step::Attack(Attack::Throw, Some(1))),
                Some(series::Step::Guard(guard)),
                None,
            ]);
            let promised = g.series_preview(plan).map(|v| v[2]);
            g.declare(&h, Plan::Series(plan));
            assert_eq!(g.rules.queue.len(), 1, "{}", g.note);
            g.next_guard();
            assert_eq!(g.rules.queue.len(), 1, "the throw still waits");
            assert!(g.campaign.bag.get(Slot::Main).is_some());
            let f = g.defending(1, HERO, g.guard);
            let rolled = (
                f.defense_pool(g.guard),
                f.defense_difficulty(g.guard, Attack::Strike),
            );
            assert_eq!(promised, Ok(rolled), "{guard:?} with dagger {mark}");
        }
    }
}

/// A close attack from further away walks first. What the walk changes is
/// already in the dice that are shown.
#[test]
fn a_close_attack_with_a_walk_rolls_the_dice_it_showed() {
    for (item, wounds) in [
        (Some(Item::Tactical), 0),
        (None, 0),
        (None, 4),
        (Some(Item::Tactical), 4),
    ] {
        let mut landed = 0;
        for tenths in 10..=80 {
            let (mut g, h) = fight(false);
            // Nobody stands in the way.
            g.units[2].engaged = false;
            g.units[2].at = [0., 40. * METRE, 0.];
            g.units[1].at[0] = tenths as f32 * 0.1 * METRE;
            if let Some(item) = item {
                let b = &mut g.campaign.bag;
                b.add(item, 1);
                assert!(b.equip(item));
            }
            g.units[HERO].f.wounds = wounds;
            g.refresh(&h);
            g.remaining = g.hero().f.movement() * METRE;
            let told = g.attack_hint(Attack::Strike, Some(1), 0, true);
            let start = g.hero().at;
            g.declare(&h, Plan::Single(Attack::Strike));
            for _ in 0..200 {
                if g.pending.is_some() || !g.note.is_empty() && g.walk.is_none() {
                    break;
                }
                g.advance(&h, 100);
            }
            if g.pending.is_none() {
                // Refused before the first step, or too far for this turn.
                let refused = g.note.starts_with("Wounds and movement leave no");
                assert!(
                    refused && g.hero().at == start || g.note.starts_with("Out of reach"),
                    "{item:?}, {wounds} wounds, {tenths}: {}",
                    g.note
                );
                continue;
            }
            landed += 1;
            let f = g.offense(HERO, Attack::Strike, 1);
            let rolled = format!(
                "{}d10   Difficulty {}",
                f.attack_pool(Attack::Strike),
                Attack::Strike.difficulty(f, g.profile(1))
            );
            let far = tenths as f32 * 0.1;
            assert!(
                told[0].starts_with(&rolled),
                "{item:?}, {wounds} wounds, {far} m: {} / {rolled}",
                told[0]
            );
        }
        assert!(landed > 30, "{item:?}, {wounds} wounds: {landed}");
    }
}

#[test]
fn a_walk_that_takes_the_last_dice_is_refused_before_it_starts() {
    let strike = Plan::Single(Attack::Strike);
    let (mut g, h) = fight(false);
    g.units[2].engaged = false;
    g.units[HERO].f.wounds = 4;
    g.refresh(&h);
    g.units[HERO].f.skill = 0;
    g.remaining = g.hero().f.movement() * METRE;
    // In reach there is something to roll.
    assert!(g.can_plan(strike));
    g.units[1].at[0] = 4.7 * METRE;
    assert!(!g.can_plan(strike));
    assert_eq!(
        g.plan_reason(strike),
        "Wounds and movement leave no attack dice."
    );
    let before = (g.hero().at, g.remaining);
    g.attack(&h, Attack::Strike);
    let key = g.keys.hint(Bind::Slot9);
    assert_eq!(
        g.note,
        format!("Wounds and movement leave no attack dice. Ignore Pain or approach first [{key}].")
    );
    assert!(g.pending.is_none() && !g.hero().acted);
    assert_eq!((g.hero().at, g.remaining), before);
    g.rules.pain = true;
    assert!(g.can_plan(strike));
    // Out of this turn's movement the hero still only walks closer.
    g.rules.pain = false;
    g.units[1].at[0] = 12. * METRE;
    assert!(g.can_plan(strike));
}

/// Dowsing and Grudge leave the same mark. The log names the one that was worn.
#[test]
fn the_mark_of_grudge_keeps_its_own_name() {
    for gift in [Gift::Quench, Gift::Vendetta] {
        let (mut g, _) = fight(false);
        assert!(g.grant(0, 1, gift).is_some());
        assert!(g.units[1].condition.imprint.valid(g.round));
        g.history.clear();
        let s = opposed(&mut g, 0, Attack::Strike, Defense::Dodge(0), 5);
        assert!(s.charm.dispelled);
        let used = format!("{} / {} used", g.units[1].name(), gift.name());
        assert!(g.history.iter().any(|l| l.contains(&used)), "{used}");
        assert!(g.units[1].condition.imprint.empty());
    }
}

/// Christof stands on the ground that this boss has marked, and the boss's
/// turn has come and gone. Wilhem got out in time.
fn on_marked_ground(boss: Resident, seed: u64, ready: impl FnOnce(&mut Gate)) -> Gate {
    use crate::gate::pack::tests::{NEAR, field, turn};
    let (mut g, h) = field(NEAR, &[(boss, [80., 0., 0.])]);
    g.round = 2;
    g.rng = 7;
    g.portend();
    assert!(g.omens().next().is_some(), "{boss:?}");
    g.units[1].at = [0., 900., 0.];
    ready(&mut g);
    g.rng = seed;
    assert!(turn(&mut g, &h, 2));
    g
}

#[test]
fn what_waits_for_harm_also_waits_on_marked_ground() {
    use Resident::{Cobra, Etrius};
    let with = |boss, seed, gift| {
        on_marked_ground(boss, seed, |g| {
            assert!(g.units[0].condition.imprint.keep(gift));
        })
    };
    let mut seen = [0; 6];
    for seed in 1..80 {
        // The cobra comes along, the fire does not. Each ward knows its own.
        for (boss, right, wrong) in [
            (Cobra, Gift::Glass, Gift::Shell),
            (Etrius, Gift::Shell, Gift::Glass),
        ] {
            let lost = on_marked_ground(boss, seed, |_| ()).units[0].f.wounds;
            let g = with(boss, seed, right);
            assert_eq!(g.units[0].f.wounds, lost.saturating_sub(2), "{boss:?}");
            assert_eq!(g.units[0].condition.imprint.has(right), lost == 0);
            let g = with(boss, seed, wrong);
            assert_eq!(g.units[0].f.wounds, lost, "{boss:?}");
            assert!(g.units[0].condition.imprint.has(wrong));
            seen[usize::from(boss == Etrius)] += u8::from(lost > 0);

            // A blow that kills leaves one level once.
            let near = |g: &mut Gate| g.units[0].f.wounds = g.units[0].f.health() - 1;
            let down = !on_marked_ground(boss, seed, near).units[0].alive();
            let g = on_marked_ground(boss, seed, |g| {
                near(g);
                g.units[0].condition.imprint.keep(Gift::Luck);
            });
            let u = &g.units[0];
            assert!(u.alive() && u.f.wounds == u.f.health() - 1, "{boss:?}");
            assert_eq!(u.condition.imprint.has(Gift::Luck), !down);
            seen[2 + usize::from(boss == Etrius)] += u8::from(down);
        }
        // Both change the harm before it is soaked and wait if nothing hit.
        let lost = on_marked_ground(Etrius, seed, |_| ()).units[0].f;
        assert_eq!(lost.aggravated, lost.wounds);
        let g = with(Etrius, seed, Gift::Halo);
        let u = &g.units[0];
        assert_eq!((u.f.aggravated, u.f.bashing), (0, 0));
        assert!(lost.wounds == 0 || !u.condition.imprint.has(Gift::Halo));
        assert!(u.f.wounds == 0 || !u.condition.imprint.has(Gift::Halo));
        seen[4] += u8::from(u.f.wounds > 0);

        let lost = on_marked_ground(Cobra, seed, |_| ()).units[0].f;
        assert_eq!(lost.bashing, 0);
        let g = with(Cobra, seed, Gift::Cushion);
        let u = &g.units[0];
        assert_eq!(u.f.bashing, u.f.wounds);
        assert!(lost.wounds == 0 || !u.condition.imprint.has(Gift::Cushion));
        assert!(u.f.wounds == 0 || !u.condition.imprint.has(Gift::Cushion));
        seen[5] += u8::from(u.f.wounds > 0);
    }
    assert!(seen.iter().all(|&n| n > 3), "{seen:?}");
}

#[test]
fn a_wound_from_marked_ground_wakes_what_waits_for_wounds() {
    use Resident::Cobra;
    let (mut hurt, mut missed) = (0, 0);
    for seed in 1..40 {
        let g = on_marked_ground(Cobra, seed, |g| {
            equipped(g, Item::Mail, Cue::Bleed, Gift::Brace);
            g.units[0].condition.imprint.keep(Gift::Return);
        });
        let u = &g.units[0];
        let wounded = u.f.wounds > 0;
        assert_eq!(u.condition.imprint.has(Gift::Brace), wounded);
        // Backlash waits for the same wound.
        assert_eq!(!u.condition.imprint.has(Gift::Return), wounded);
        assert_eq!(g.history.iter().any(|l| l.contains("Backlash / ")), wounded);
        hurt += u8::from(wounded);
        missed += u8::from(!wounded);
    }
    assert!(hurt > 3 && missed > 0, "{hurt} {missed}");
}

/// Foes around the target count once the hero is there, and those who are left
/// behind don't. The difficulty that is shown already says so.
#[test]
fn a_walk_into_or_out_of_a_crowd_rolls_the_difficulty_it_showed() {
    for beside_target in [true, false] {
        let mut changed = 0;
        for tenths in 10..=80 {
            let (mut g, h) = fight(false);
            let far = tenths as f32 * 0.1 * METRE;
            g.units[1].at = [far, 0., 0.];
            let x = if beside_target { far } else { 0. } - 0.8 * METRE;
            g.units[2].at = [x, 1.2 * METRE, 0.];
            g.refresh(&h);
            g.remaining = g.hero().f.movement() * METRE;
            let before = g.outnumbered(Some(1));
            let told = g.attack_hint(Attack::Strike, Some(1), 0, true);
            g.declare(&h, Plan::Single(Attack::Strike));
            for _ in 0..200 {
                if g.pending.is_some() || !g.note.is_empty() && g.walk.is_none() {
                    break;
                }
                g.advance(&h, 100);
            }
            if g.pending.is_none() {
                assert!(g.note.starts_with("Out of reach"), "{tenths}: {}", g.note);
                continue;
            }
            let f = g.offense(HERO, Attack::Strike, 1);
            let rolled = format!(
                "{}d10   Difficulty {}",
                f.attack_pool(Attack::Strike),
                Attack::Strike.difficulty(f, g.profile(1))
            );
            assert!(
                told[0].starts_with(&rolled),
                "{beside_target}, {tenths}: {} / {rolled}",
                told[0]
            );
            changed += usize::from(before != g.outnumbered(Some(1)));
        }
        assert!(changed > 20, "{beside_target}: {changed}");
    }
}

/// What a badly hurt hero cannot do in one turn takes two. The hint at the
/// start of the turn says so, and the second turn has the dice.
#[test]
fn a_hero_too_hurt_to_walk_and_strike_steps_closer_first() {
    let strike = Plan::Single(Attack::Strike);
    // The foe has done nothing and the hero is next.
    let turn = |g: &mut Gate| {
        g.order = vec![1, HERO];
        g.turn = 0;
        g.phase = Phase::Enemy;
        g.units[HERO].acted = false;
        g.end_turn();
        assert!(g.phase == Phase::Player && g.current() == HERO);
    };
    let hurt = |dex: u8| {
        let (mut g, h) = fight(false);
        g.units[2].engaged = false;
        g.units[HERO].f.wounds = 4;
        g.refresh(&h);
        g.units[HERO].f.skill = 0;
        g.units[HERO].f.dex = dex;
        g.units[1].at[0] = 4.7 * METRE;
        g.campaign.willpower = 0;
        turn(&mut g);
        (g, h)
    };
    let (mut g, h) = hurt(KNIGHT.dex);
    let key = g.keys.hint(Bind::Slot9);
    assert_eq!(
        g.note,
        format!("Too hurt to walk there and strike   /   Approach    [{key}]")
    );
    assert!(g.closer_first(Attack::Strike, 1) && !g.can_plan(strike));
    g.guide(&h);
    for _ in 0..200 {
        if g.walk.is_none() {
            break;
        }
        g.advance(&h, 100);
    }
    assert!(g.range(1) <= g.reach(HERO), "{}", g.range(1) / METRE);
    // The steps count for the rest of this turn, so there is nothing closer
    // to go to. The next turn starts beside the foe with every die.
    assert!(!g.closer_first(Attack::Strike, 1) && !g.can_plan(strike));
    g.attack(&h, Attack::Strike);
    assert_eq!(
        g.note,
        "Wounds and movement leave no attack dice. Try Ignore Pain or end the turn."
    );
    g.end_turn();
    turn(&mut g);
    assert!(g.round == 2 && g.hero().f.wounds == 4 && g.hero().f.skill == 0);
    assert_eq!(g.note, "");
    assert!(g.can_plan(strike));
    g.attack(&h, Attack::Strike);
    assert!(g.pending.is_some(), "{}", g.note);
    // Whoever has no die beside the foe either is not sent there.
    let (g, _) = hurt(1);
    let key = g.keys.hint(Bind::Skills);
    assert_eq!(g.note, format!("No melee dice   /   Moves    [{key}]"));
    assert!(!g.closer_first(Attack::Strike, 1));
}

/// A ward can keep out what armour and Stamina let through. That is not a hit
/// they soaked.
#[test]
fn only_armour_and_stamina_soak_a_hit_fully() {
    let (g, _) = fight(false);
    let mut e = hit(Attack::Strike);
    e.s.damage.successes = 3;
    e.s.lost = 0;
    for soaked in 0..=4 {
        e.s.soak.successes = soaked;
        assert_eq!(Cue::Foiled.matches(&g, &e, 0, 1), soaked >= 3, "{soaked}");
        assert_eq!(Cue::Soak.matches(&g, &e, 1, 0), soaked >= 3, "{soaked}");
    }
}

/// Bruises count half for a vampire, on marked ground as after a blow.
#[test]
fn still_air_softens_marked_ground_as_it_softens_a_blow() {
    let mut hurt = 0;
    for seed in 1..80 {
        let coil = |soft: bool| {
            let g = on_marked_ground(Resident::Cobra, seed, |g| {
                g.units[0].f.vampire = true;
                if soft {
                    assert!(g.units[0].condition.imprint.keep(Gift::Cushion));
                }
            });
            g.units[0].f.wounds
        };
        let lost = coil(false);
        assert_eq!(coil(true), lost / 2, "{seed}");
        hurt += u32::from(lost);
    }
    assert!(hurt > 20, "{hurt}");
}

/// An enemy can lose heart in the very moment a blow is on its way. The log
/// keeps the hit and the wound, so the gear that waits for them wakes as well.
/// Whoever leaves was not killed.
#[test]
fn a_blow_in_the_moment_of_leaving_wakes_gear() {
    use crate::gate::nerve::Way;
    use crate::gate::pack::tests::{NEAR, field, turn};
    let moment = |sword: Piece, kind, way, seed: u64| {
        let foes = [(kind, [70., 0., 0.]), (kind, [900., 0., 0.])];
        let (mut g, h) = field(NEAR, &foes);
        let b = &mut g.campaign.bag;
        b.clear_slot(sword.item.slot().unwrap());
        b.add(sword.item, 1);
        b.pieces.0.push(sword);
        assert!(b.put_on(sword.item, sword.mark));
        g.refresh(&h);
        // Christof and the enemy act together. His wounds wait for its turn,
        // and it has had enough.
        g.order = vec![0, 2, 1, 3];
        (g.units[2].score, g.units[2].rating) = (g.units[0].score, g.units[0].rating);
        let n = &mut g.units[2].condition.nerve;
        (n.broke, n.shock) = (Some((g.round, way)), 9);
        n.ran = u8::from(way == Way::Run);
        g.pending = Some(Impact {
            who: 0,
            to: 2,
            kind: Attack::Strike,
            defense: Defense::None,
        });
        g.rng = seed * 7919;
        (g.turn, g.timer, g.phase) = (0, 0, Phase::Resolve);
        g.advance(&h, 1);
        if g.rules.effects.last().is_none_or(|e| e.s.lost == 0) {
            return None;
        }
        assert!(turn(&mut g, &h, 1));
        for _ in 0..60 {
            if !g.rules.effects.is_empty() {
                g.advance(&h, 10_000);
            }
        }
        assert_eq!(g.units[2].condition.nerve.gone, Some(way));
        Some(g)
    };
    // These gifts only leave a mark on whoever wears the gear.
    let marks = [
        Gift::Brand,
        Gift::Glass,
        Gift::Shell,
        Gift::Luck,
        Gift::Brace,
    ];
    for cue in [Cue::Touch, Cue::Cut, Cue::Finish] {
        let (sword, gift) = (1..1_000_000)
            .map(|k| old(Item::Sword, District::Vienna, k))
            .find_map(|p| {
                let r = p.inscription()?;
                (r.cue == cue && marks.contains(&r.gift)).then_some((p, r.gift))
            })
            .unwrap();
        for (kind, way) in [
            (Resident::WatchBlade, Way::Run),
            (Resident::TeutonSword, Way::Yield),
        ] {
            let (mut wounds, mut woke) = (0, 0);
            for g in (1..=100).filter_map(|s| moment(sword, kind, way, s)) {
                wounds += 1;
                woke += u32::from(g.units[0].condition.imprint.has(gift));
            }
            assert!(wounds > 20, "{cue:?} {wounds}");
            let due = if cue == Cue::Finish { 0 } else { wounds };
            assert_eq!(woke, due, "{cue:?} {way:?}");
        }
    }
}

/// Whoever kept a piece keeps what it does. New tables, triggers and gifts are
/// only for what is found from now on, see `Piece::edition`.
#[test]
fn gear_already_owned_keeps_its_rules() {
    let mut sum = 0_u64;
    let mut add = |item: Item, seat: u64, r: Rule| {
        sum =
            mix(sum ^ mix((item as u64) << 40 | seat << 24 | (r.cue as u64) << 8 | r.gift as u64));
    };
    for &item in Item::ALL[..Item::Knot as usize]
        .iter()
        .filter(|i| i.slot().is_some())
    {
        let stones = || {
            Item::ALL
                .iter()
                .filter(|g| g.cut().is_some_and(|c| c.fits(item)))
        };
        for (n, &region) in REGIONS.iter().cycle().take(300).enumerate() {
            let mut p = Piece::roll(item, region, n as u64 + 1);
            p.edition = 0;
            for (stone, r) in p.rules() {
                add(item, stone.map_or(0, |s| s as u64), r);
            }
            for &gem in stones().skip(n % 5).step_by(5) {
                add(item, gem as u64, p.setting(gem).unwrap());
            }
            if p.slots > 1 {
                let mut gems = stones().skip(n % 7).step_by(7);
                p.stones[0] = gems.next().copied();
                p.stones[1] = gems.next().copied();
                for (stone, r) in p.rules() {
                    add(item, stone.map_or(0, |s| s as u64), r);
                }
            }
        }
    }
    assert_eq!(sum, 0xc831_3cca_239e_b948);
}
pub(super) const REGIONS: [District; 6] = [
    District::Mines,
    District::Prague,
    District::Vienna,
    District::Castle,
    District::London,
    District::NewYork,
];
