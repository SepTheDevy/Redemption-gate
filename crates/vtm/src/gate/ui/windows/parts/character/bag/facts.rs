//! The numbers beside the figure: how it is, its attributes and its defense,
//! and what its weapons do. They are the figures of the fight, asked again only
//! when something changed.
use super::*;
use crate::gate::{
    badges,
    ballistics::Equipment,
    figures::{Figure, Worth, arms::Armed, body::Trait, short},
    ui::{
        look::{Bar, Points, Pour},
        tip::Row,
        view::bits::Life,
        windows::kinds,
    },
};
use inventory::Item;

/// The height of everything at its full size.
pub const HIGH: f32 = 470.;
/// The least height in which nothing must scroll.
const TIGHT: f32 = 380.;
/// So many pictures pass before the lasting effects are read again.
const PAUSE: u8 = 24;

/// Everything the numbers come from. Another key means new numbers.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    who: Person,
    items: u32,
    wounds: [u8; 3],
    blood: Option<u8>,
    will: u8,
    hands: [bool; 2],
    moment: Moment,
}

/// One line of the lists.
struct Line {
    name: String,
    value: String,
    /// Its place in the numbers of a comparison.
    of: usize,
    works: bool,
    tip: Tip,
}
/// What one weapon does.
pub struct Weapon {
    pub name: &'static str,
    /// Dice of the attack and of a plain hit, as every comparison names them.
    pub does: [f32; 2],
    /// Lethal or bashing.
    pub kind: &'static str,
    /// It is the one that strikes now.
    pub ready: bool,
    tip: Tip,
}
pub struct Facts {
    key: Key,
    pause: u8,
    life: Life,
    blood: Option<(u8, u8)>,
    will: (u8, u8),
    bars: [Tip; 3],
    effects: Vec<badges::Effect>,
    /// Name, points without help, points now.
    attributes: Vec<(String, u8, u8, Tip)>,
    guards: Vec<Line>,
    pub melee: Weapon,
    pub bow: Option<Weapon>,
    /// What the bow or the gun shoots with, and how much of it is there.
    pub ammo: (Item, u16),
}

impl Facts {
    fn key(g: &Gate, who: Person, i: usize) -> Key {
        let f = &g.units[i].f;
        let bag = g.campaign.bag_of(who);
        Key {
            who,
            items: g.items.turn,
            wounds: [f.wounds, f.bashing, f.aggravated],
            blood: g.vitae_of(i).map(|v| v.pool),
            will: g.resolve_left(i),
            hands: [
                bag.is_some_and(|b| b.ranged),
                bag.is_some_and(|b| b.sheathed),
            ],
            moment: moment(g),
        }
    }
    /// Reads the numbers again if they may have changed.
    pub fn renew(old: &mut Option<Self>, g: &Gate, who: Person) {
        let i = g.campaign.party.index(who);
        let Some(i) = i.filter(|&i| i < g.units.len()) else {
            *old = None;
            return;
        };
        let key = Self::key(g, who, i);
        if let Some(f) = old.as_mut().filter(|f| f.key == key) {
            f.pause = f.pause.saturating_sub(1);
            if f.pause > 0 {
                return;
            }
            f.pause = PAUSE;
            // A stance or a wound of the mind is no key, but changes the dice.
            let mut pairs = f.guards.iter().skip(1).zip(guards(g, i));
            let steady = pairs.all(|(l, (r, ..))| l.value == dice(&r));
            if steady && f.effects == lasting(g, i) {
                return;
            }
        }
        *old = Some(Self::read(g, who, i, key));
    }
    fn read(g: &Gate, who: Person, i: usize, key: Key) -> Self {
        let sheet = g.sheet_of(i);
        let u = &g.units[i];
        let life = Life::of(u);
        let vitae = g.vitae_of(i);
        let blood = g.blood_figures(i);
        let told_blood = |f: &Figure| Row::Text(format!("{} {}", f.name, f.value()));
        let mut bars = [
            told(&g.health_figure(i)),
            blood.first().map(told).unwrap_or_default(),
            told(&g.willpower_figure(i)),
        ];
        bars[0].rows.insert(1, Row::Text(life.word.clone()));
        bars[1].rows.extend(blood.iter().skip(1).map(told_blood));
        let attribute = |f: Figure| {
            let now = f.worth.total().clamp(0., 20.) as u8;
            // The first reason is what the person has learned.
            let own = f.parts.first().map_or(now, |p| p.n.max(0.) as u8);
            (f.name.to_string(), own, now, told(&f))
        };
        let mut attributes: Vec<_> = Trait::ATTRIBUTES
            .iter()
            .map(|&t| attribute(g.trait_on(&sheet, i, t)))
            .collect();
        let [perception, ..] = Gate::fixed_traits();
        attributes.push(attribute(perception));
        let plain = |f: Figure, of: usize| Line {
            name: f.name.to_string(),
            value: dice(&f),
            of,
            works: true,
            tip: told(&f),
        };
        let mut soak = plain(g.soak_figure(i, dark_ages::Damage::Lethal), 5);
        soak.name = "Soak".into();
        let mut guards = vec![soak];
        for (roll, why, of) in self::guards(g, i) {
            let mut line = plain(roll, of);
            if let Some(why) = why {
                line.works = false;
                line.tip.rows = vec![Row::Reason(why.into())];
            }
            guards.push(line);
        }
        guards.push(plain(g.initiative_figure(i), 7));
        let [walk, run] = g.stride_figures(i);
        let mut step = plain(walk, 8);
        step.name = "Move".into();
        step.tip.title = "Move".into();
        let far = format!("{} {}. {}", run.name, run.value(), run.note);
        step.tip.rows.push(Row::Text(far));
        guards.push(step);
        let arms = g.arsenal(i);
        let bag = g.campaign.bag_of(who);
        let bow = bag.is_some_and(|b| b.ranged && !b.sheathed);
        let find = |s: Slot| {
            let i = bag.and_then(|b| b.get(s))?;
            arms.iter().find(|a| a.item == Some(i))
        };
        let gun = bag.and_then(|b| b.get(Slot::Ranged)?.gun());
        let ammo = gun.map_or(Item::Arrow, |g| g.ammo());
        let fitting = Fitting::new(&g.campaign, who);
        let does = |s| {
            fitting.as_ref().map_or([0.; 2], |f| {
                let all = f.now(g, s);
                [all[0], all[1]]
            })
        };
        Self {
            pause: PAUSE,
            life,
            blood: vitae.map(|v| (v.pool, v.limits().0)),
            will: (key.will, campaign::resolve()),
            bars,
            effects: lasting(g, i),
            attributes,
            guards,
            melee: weapon(find(Slot::Main).or(arms.last()), does(Slot::Main), !bow),
            bow: find(Slot::Ranged).map(|a| weapon(Some(a), does(Slot::Ranged), bow)),
            ammo: (ammo, bag.map_or(0, |b| b.count(ammo))),
            key,
        }
    }
    pub fn tip(&self, id: Id) -> Option<Tip> {
        if id == ARROWS {
            let (item, n) = self.ammo;
            let bow = item == Item::Arrow;
            return Some(Tip {
                icon: Some(item.icon()),
                title: if bow { "Arrows" } else { item.name() }.into(),
                kind: "Ammunition".into(),
                rows: vec![Row::Text(match (n, bow) {
                    (0, true) => "None left. A bow needs them.".into(),
                    (0, false) => "None left. This gun needs them.".into(),
                    (_, true) => format!("{n} in the bag. A shot takes one."),
                    _ => format!("{n} in the bag."),
                })],
                ..Tip::default()
            });
        }
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let n = usize::from(n.checked_sub(NUMBERS)?);
        let part = |from: usize, len: usize| n.checked_sub(from).filter(|k| *k < len);
        if n < 3 {
            return Some(self.bars[n].clone());
        }
        if let Some(e) = part(EFFECTS, 10).and_then(|k| self.effects.get(k)) {
            return Some(Tip {
                icon: Some(e.icon),
                title: e.label.clone(),
                kind: e.state.into(),
                rows: vec![Row::Text(e.text.clone())],
                foot: e.lasts.words().unwrap_or_default(),
                ..Tip::default()
            });
        }
        if let Some(a) = part(ATTRIBUTES, 10).and_then(|k| self.attributes.get(k)) {
            return Some(a.3.clone());
        }
        if let Some(l) = part(GUARDS, 10).and_then(|k| self.guards.get(k)) {
            return Some(l.tip.clone());
        }
        match n {
            WEAPONS => Some(self.melee.tip.clone()),
            _ if n == WEAPONS + 1 => Some(self.bow.as_ref()?.tip.clone()),
            _ => None,
        }
    }
}
const EFFECTS: usize = 10;
const ATTRIBUTES: usize = 20;
const GUARDS: usize = 30;
pub const WEAPONS: usize = 40;
pub fn number(n: usize) -> Id {
    Id::Button(Button::Other(NUMBERS + n as u16))
}

/// The three defenses with what is missing and their place in a comparison.
fn guards(g: &Gate, i: usize) -> [(Figure, Option<&'static str>, usize); 3] {
    let mut of = [2, 4, 3].into_iter();
    g.stands(i, None, dark_ages::Attack::Strike)
        .map(|s| (s.roll, s.why, of.next().unwrap_or(2)))
}
/// Makes a comparison start from the numbers of the lists: the trial itself
/// knows neither who is slow to rise nor who is held.
pub(in crate::gate) fn level(g: &Gate, who: Person, t: &mut Tried) {
    let i = g.campaign.party.index(who);
    let Some(i) = i.filter(|&i| i < g.units.len()) else {
        return;
    };
    let [walk, _] = g.stride_figures(i);
    let body = [
        (g.soak_figure(i, dark_ages::Damage::Lethal), 5),
        (g.soak_figure(i, dark_ages::Damage::Bashing), 6),
        (g.initiative_figure(i), 7),
        (walk, 8),
        (g.soak_figure(i, dark_ages::Damage::Aggravated), 9),
    ];
    let stands = guards(g, i).into_iter().filter(|s| s.1.is_none());
    for (f, of) in body.into_iter().chain(stands.map(|s| (s.0, s.2))) {
        let by = f.worth.total() - t.now[of];
        t.now[of] += by;
        t.then[of] = (t.then[of] + by).max(0.);
    }
}
fn lasting(g: &Gate, i: usize) -> Vec<badges::Effect> {
    let mut all = g.effects(i);
    all.retain(|e| e.active || e.state == "Passive");
    all
}
/// The dice without the difficulty: that belongs to the tooltip.
fn dice(f: &Figure) -> String {
    match f.worth {
        Worth::Dice { dice: 1, .. } => "1 die".into(),
        Worth::Dice { dice, .. } => format!("{dice} dice"),
        _ => f.value(),
    }
}
/// A number with its reasons.
pub fn told(f: &Figure) -> Tip {
    let mut rows = vec![Row::Big(f.value(), String::new(), String::new())];
    let more = [f.sum(), f.hard_sum()]
        .into_iter()
        .filter(|s| !s.is_empty());
    rows.extend(more.map(Row::Text));
    if !f.note.is_empty() {
        rows.push(Row::Text(f.note.to_string()));
    }
    Tip {
        title: f.name.to_string(),
        rows,
        ..Tip::default()
    }
}
fn weapon(a: Option<&Armed>, does: [f32; 2], ready: bool) -> Weapon {
    let blow = a.and_then(|a| a.blows.first());
    let name = a.map_or("Bare hands", |a| a.name);
    let harm = blow.and_then(|b| b.harm.as_ref());
    let kind = match harm.map(|h| h.worth) {
        Some(Worth::Damage { kind, .. }) => kind.label(),
        _ => "damage",
    };
    let mut tip = Tip {
        icon: a.and_then(|a| a.item).map(Item::icon),
        title: name.into(),
        kind: if ready { "In use" } else { "" }.into(),
        ..Tip::default()
    };
    for f in blow
        .iter()
        .flat_map(|b| [Some(&b.roll), b.harm.as_ref()])
        .flatten()
    {
        tip.rows
            .push(Row::Text(format!("{}: {}", f.name, f.value())));
        let sums = [f.sum(), f.hard_sum()]
            .into_iter()
            .filter(|s| !s.is_empty());
        tip.rows.extend(sums.map(Row::Text));
    }
    if let Some(b) = blow {
        tip.foot = format!("Reach {} m", short(b.reach));
    }
    Weapon {
        name,
        does,
        kind,
        ready,
        tip,
    }
}

/// The old and the new number of a comparison, if they differ.
pub fn change(trial: Option<&Tried>, of: usize) -> Option<(f32, f32)> {
    let t = trial?;
    let (now, then) = (*t.now.get(of)?, *t.then.get(of)?);
    ((now - then).abs() > 0.01).then_some((now, then))
}
/// A line of the lists while something is compared.
pub fn changed(p: &mut Paint<'_, '_>, r: Rect, name: &str, (now, then): (f32, f32)) {
    let (a, b) = (kinds::figure(now), kinds::figure(then));
    p.compare(r, name, &a, &b, Some(then > now));
}

/// The column. It gets closer when the window is low, and scrolls at last.
/// `seen` is the part of the window that shows it, from top to bottom.
pub fn column(p: &mut Paint<'_, '_>, mine: &State, r: Rect, seen: Point) {
    let Some(f) = &mine.facts else { return };
    let trial = mine.trial.as_ref().map(|t| t.numbers);
    if r[3] >= TIGHT || r[3] >= HIGH {
        lists(p, f, trial.as_ref(), r, seen);
        return;
    }
    let area = [r[0], r[1], r[2] + BAR + 6., r[3]];
    p.scroll(Track::Page(WIN), area, TIGHT, |p, [x, y, ..], seen| {
        lists(p, f, trial.as_ref(), [x, y, r[2], TIGHT], seen);
    });
}
fn lists(
    p: &mut Paint<'_, '_>,
    f: &Facts,
    trial: Option<&Tried>,
    [x, mut y, w, h]: Rect,
    seen: Point,
) {
    let head = |p: &mut Paint<'_, '_>, y: f32, name: &str| {
        if sees(seen, y, 22.) {
            p.heading([x, y, w, 22.], name);
        }
    };
    // 0 is the closest, 1 the size of the drawing.
    let k = ((h - TIGHT) / (HIGH - TIGHT)).clamp(0., 1.);
    let size = |low: f32, high: f32| (low + (high - low) * k).round();
    let (line, step) = (size(25., 29.), size(20., 23.));
    let will = (f.will.0, f.will.1);
    let part = |(n, most): (u8, u8)| f32::from(n) / f32::from(most.max(1));
    let text = |(n, most): (u8, u8)| format!("{n} / {most}");
    let health = (f.life.left, f.life.most);
    let mut meters = vec![("Health", 0, health, 0, Pour::Health)];
    if let Some(blood) = f.blood {
        meters.push(("Blood", 1, blood, blood.1, Pour::Blood));
    }
    meters.push(("Willpower", 2, will, will.1, Pour::Will));
    for (name, n, count, steps, pour) in meters {
        if !sees(seen, y - 1., 24.) {
            y += line;
            continue;
        }
        p.say([x, y, 84., 22.], name, plain(16., LABEL));
        let bar = Bar {
            part: part(count),
            steps,
            pour,
            text: &text(count),
            ..Bar::default()
        };
        p.meter([x + 86., y + 1., w - 86., 21.], &bar);
        p.put([x, y - 1., w, 24.], number(n), Traits::TIP);
        y += line;
    }
    y += size(1., 6.);
    if sees(seen, y, 26.) {
        effects(p, f, [x, y, w, 26.]);
    }
    y += size(30., 38.);
    head(p, y, "Attributes");
    y += size(23., 28.);
    for (n, (name, own, now, _)) in f.attributes.iter().enumerate() {
        if !sees(seen, y - 1.5, step) {
            y += step;
            continue;
        }
        let points = Points {
            have: *own.min(now),
            more: now.saturating_sub(*own),
            spend: 0,
            most: (*now).max(5),
        };
        let side = 11.;
        let wide = side * 1.32 * f32::from(points.most) - side * 0.32;
        p.say([x, y, w - wide - 8., 20.], name, plain(16., LABEL));
        p.dots([x + w - wide, y + 4.5], side, points);
        p.put(
            [x, y - 1.5, w, step.max(23.5)],
            number(ATTRIBUTES + n),
            Traits::TIP,
        );
        y += step;
    }
    y += size(6., 14.);
    head(p, y, "Defense");
    y += size(23., 28.);
    for (n, line) in f.guards.iter().enumerate() {
        if !sees(seen, y - 1.5, step) {
            y += step;
            continue;
        }
        let r = [x, y, w, 20.];
        match change(trial, line.of) {
            Some(pair) => changed(p, r, &line.name, pair),
            None if line.works => p.pair(r, &line.name, &line.value, IVORY),
            None => p.pair(r, &line.name, "None", OFF),
        }
        p.put(
            [x, y - 1.5, w, step.max(23.5)],
            number(GUARDS + n),
            Traits::TIP,
        );
        y += step;
    }
}
/// What lasts on the person now, and that there is more of it.
fn effects(p: &mut Paint<'_, '_>, f: &Facts, [x, y, w, h]: Rect) {
    let Some(first) = f.effects.first() else {
        p.say([x, y, w, h], "No effects right now", plain(16., OFF));
        return;
    };
    let many = f.effects.len() - 1;
    let more = format!("and {many} more");
    let room = match many {
        0 => w,
        _ => w - p.wide(&more, plain(16., SILVER)) - 10.,
    };
    p.c.emblem(first.icon, [x, y, h, h], 1., SILVER);
    let tint = if first.active { MINT } else { IVORY };
    p.say(
        [x + h + 8., y, room - h - 8., h],
        &first.label,
        plain(16., tint),
    );
    p.put([x, y, room, h], number(EFFECTS), Traits::TIP);
    if many > 0 {
        p.link([x + room + 10., y, w - room - 10., h], MORE, &more);
    }
}
