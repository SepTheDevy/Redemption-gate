//! The cards of the moves: what each shows, says and offers.
use super::*;

pub struct Card {
    pub plan: Plan,
    pub only: Only,
    pub name: String,
    icon: &'static str,
    line: String,
    /// The dice, or how many steps it has.
    big: String,
    beats: Vec<Beat>,
    costs: Vec<Cost>,
    pub why: Option<&'static str>,
    bar: Option<String>,
    /// What it brings into the row. None for a move that stands alone.
    pub steps: Option<Series>,
    /// Why it does not fit into the row as it is now.
    full: Option<&'static str>,
}
impl Card {
    /// What stands on the bar. A riposte alone cannot.
    pub fn tile(&self) -> Option<Tile> {
        (self.plan != Plan::Single(Attack::Riposte)).then_some(Tile::Skill(self.plan))
    }
    pub fn found(&self, word: &str) -> bool {
        [self.name.as_str(), &self.line, words::kind(self.plan)]
            .iter()
            .any(|s| s.to_lowercase().contains(word))
    }
}

/// Every move that can be shown, in the order of its group.
fn plans(g: &Gate, leads: bool) -> Vec<Plan> {
    let mut all: Vec<Plan> = Vec::with_capacity(64);
    let mut add = |p| {
        if !all.contains(&p) {
            all.push(p);
        }
    };
    if leads {
        g.own_moves().into_iter().for_each(|s| add(Plan::Series(s)));
    }
    for entry in crate::gate::maneuvers::catalog() {
        add(entry.0);
        if entry.0 == Plan::Single(Attack::Shot) && leads {
            guns(g).into_iter().for_each(&mut add);
        }
    }
    add(Plan::Single(Attack::Riposte));
    all
}
/// How else the gun in the hand shoots.
fn guns(g: &Gate) -> Vec<Plan> {
    use crate::gate::FireMode::{Auto, Burst, Strafe};
    let Some(gun) = g.campaign.bag.gun() else {
        return vec![];
    };
    let quick = [Burst, Auto, Strafe].into_iter();
    let quick = quick.filter(|_| gun.profile().automatic);
    let mut all: Vec<Plan> = quick.map(|m| Plan::Single(gun.shot(m))).collect();
    all.push(Plan::Reload(false));
    all
}

/// What makes every card new at once.
#[derive(Clone, Copy, PartialEq)]
pub struct Mark {
    who: Person,
    lead: Person,
    foe: Option<usize>,
    turn: (crate::gate::Phase, u32, usize),
}
/// Without such a change a card is read again only every so many pictures,
/// eight are a tenth of a second.
const ROUNDS: usize = 8;

/// Reads everything the page shows from the game. The dice of sixty moves in
/// every picture would cost more than the rest of the screen, so every card
/// keeps its own until its turn comes.
pub fn refresh(g: &Gate, mine: &mut State, who: Person) {
    let old = std::mem::take(&mut mine.cards);
    let Some(i) = g.campaign.party.index(who).filter(|&i| i < g.units.len()) else {
        return;
    };
    let lead = g.campaign.party.lead;
    (mine.who, mine.leads, mine.idle) = (who, who == lead, acts(g, who));
    let foe = g.plan_target().filter(|&i| i < g.units.len());
    mine.foe = foe.map(|i| g.log_name(i)).unwrap_or_default();
    mine.row.look(g);
    let vampire = g.sheet_of(i).vitae().is_some();
    let turn = (g.phase, g.round, g.turn);
    let about = Some(Mark {
        who,
        lead,
        foe,
        turn,
    });
    let same = std::mem::replace(&mut mine.about, about) == about;
    mine.round = (mine.round + 1) % ROUNDS;
    let mut old = old.into_iter().map(Some).collect::<Vec<_>>();
    for (n, plan) in plans(g, mine.leads).into_iter().enumerate() {
        let steps = mine.leads.then(|| row::steps_of(g, plan)).flatten();
        let rests = same && n % ROUNDS != mine.round;
        let kept = old
            .get_mut(n)
            .filter(|_| rests)
            .and_then(|c| c.take_if(|c| c.plan == plan));
        if let Some(mut card) = kept {
            card.full = steps.and_then(|s| row::joined(mine.row.steps, s, None).err());
            card.steps = steps;
            mine.cards.push(card);
            continue;
        }
        let card = card(g, i, plan, foe, vampire, mine, steps);
        mine.cards.push(card);
    }
}
fn card(
    g: &Gate,
    i: usize,
    plan: Plan,
    foe: Option<usize>,
    vampire: bool,
    mine: &State,
    steps: Option<Series>,
) -> Card {
    let riposte = plan == Plan::Single(Attack::Riposte);
    let (name, icon) = if riposte {
        let step = Step::Attack(Attack::Riposte, None);
        ("Riposte".to_owned(), step.icon())
    } else {
        face(g, plan, mine.leads)
    };
    let beats = if mine.leads {
        dice(g, plan)
    } else {
        others(g, i, plan, foe)
    };
    let tile = Tile::Skill(plan);
    let big = match plan {
        Plan::Series(s) => format!("{} steps", s.count()),
        _ => words::all_dice(&beats),
    };
    Card {
        plan,
        only: words::only(plan),
        name,
        icon,
        line: line(plan, vampire, &beats),
        big,
        costs: if riposte {
            vec![]
        } else {
            view::bar::prices(g, tile)
        },
        why: (mine.leads && !riposte)
            .then(|| g.tile_reason(tile))
            .flatten(),
        bar: (!riposte).then(|| on_bar(g, mine.who, tile)).flatten(),
        full: steps.and_then(|s| row::joined(mine.row.steps, s, None).err()),
        steps,
        beats,
    }
}
fn face(g: &Gate, plan: Plan, leads: bool) -> (String, &'static str) {
    if let Plan::Series(s) = plan {
        let icon = s.0[0].map_or("DaggerThornsIcon", Step::icon);
        return (g.own_name(s), icon);
    }
    if leads {
        let (_, name, icon, _) = g.face(Tile::Skill(plan));
        return (name.to_owned(), icon);
    }
    let entry = crate::gate::maneuvers::entry(plan).expect("a move of the list");
    let icon = crate::gate::bar::plan_icon(plan, entry.3);
    (entry.1.to_owned(), icon)
}
/// The rolls of a move of the leader.
fn dice(g: &Gate, plan: Plan) -> Vec<Beat> {
    use crate::gate::FireMode::Single;
    match plan {
        Plan::Series(s) => g.drafted_figures(s),
        Plan::Single(Attack::Shot) if g.campaign.bag.gun().is_some() => {
            let gun = g.campaign.bag.gun().map(|gun| gun.shot(Single));
            gun.map_or(vec![], |k| g.move_figures(Plan::Single(k)))
        }
        // Without a guard before it there is no roll to show.
        Plan::Single(Attack::Riposte) => vec![],
        // While the rules refuse it, its steps still have their dice.
        Plan::Pair(..) | Plan::Hail(_) | Plan::Ready(true) | Plan::Rise(true) => {
            Gate::as_series(plan).map_or(vec![], |s| g.drafted_figures(s))
        }
        _ => g.move_figures(plan),
    }
}
/// The rolls of somebody who does not lead, as far as the game knows them.
fn others(g: &Gate, i: usize, plan: Plan, foe: Option<usize>) -> Vec<Beat> {
    match plan {
        Plan::Single(Attack::Riposte) => vec![],
        Plan::Single(k) => {
            let b = g.blow(i, k, foe);
            vec![Beat {
                name: b.name,
                roll: b.roll,
                harm: b.harm,
                foe,
            }]
        }
        Plan::Guard(d) => {
            let all = g.stands(i, foe, Attack::Strike);
            let one = all.into_iter().find(|s| s.defense == d);
            one.map(|s| Beat {
                name: s.name,
                roll: s.roll,
                harm: None,
                foe,
            })
            .into_iter()
            .collect()
        }
        _ => vec![],
    }
}
/// The second line: what is special, or the damage and the chance.
fn line(plan: Plan, vampire: bool, beats: &[Beat]) -> String {
    if let Plan::Series(s) = plan {
        return words::steps(s);
    }
    let brief = words::brief(plan, vampire);
    if !brief.is_empty() {
        return brief.into();
    }
    let Some(b) = beats.first() else {
        return "One action".into();
    };
    let harm = b.harm.as_ref().and_then(words::harm);
    let all: Vec<_> = harm.into_iter().chain(b.roll.percent()).collect();
    if all.is_empty() {
        words::kind(plan).into()
    } else {
        all.join(", ")
    }
}

pub fn show(p: &mut Paint<'_, '_>, r: Rect, n: usize, mine: &State) {
    let card = &mine.cards[n];
    let off = mine.off(card);
    let ink = strong(if card.big.len() > 3 { 16. } else { 20. }, IVORY).right();
    let wide = p.wide(&card.big, ink);
    let sign = card.steps.is_some() && n < SIGNS;
    let id = Id::Row(List::Moves, n as u32);
    let held = matches!(&p.ui.carry, Some(c) if c.from == id);
    let look = Look {
        icon: card.icon,
        name: &card.name,
        line: &card.line,
        shut: false,
        off: off.as_deref().filter(|_| mine.leads),
        on: false,
        right: [wide + 6., if sign { 30. } else { 6. }],
    };
    super::super::powers::card(p, r, id, &look);
    if held {
        p.fill(r, 0x90100e15);
        p.dashes(r, RUBY);
    }
    let end = r[0] + r[2] - 10.;
    let tint = if off.is_some() && mine.leads {
        OFF
    } else {
        IVORY
    };
    p.say(
        [end - wide - 2., r[1] + 5., wide + 2., 24.],
        &card.big,
        ink.color(tint),
    );
    if sign {
        plus(p, [end - 20., r[1] + 28., 24., 24.], n, card);
    }
    if card.bar.is_some() {
        // At the picture: beside the dice it would read as a part of them.
        let at = [r[0] + 5., r[1] + 33., 20., 18.];
        p.fill(at, 0xd0100e15);
        p.c.sign(Sign::Bar, [at[0] + 1., at[1], 18., 18.], MINT);
    }
}
/// Puts the move into the row. Its place is large enough for a quick hand.
fn plus(p: &mut Paint<'_, '_>, r: Rect, n: usize, card: &Card) {
    let id = Id::Button(Button::Other(PLUS + n as u16));
    let feel = p.feel(id);
    p.put(r, id, Traits::TIP).off = card.full.map(Into::into);
    let open = card.full.is_none();
    if open && feel.hot > 0. {
        p.fill(r, faint(RUBY, feel.hot));
    }
    p.border(r, if open { SILVER } else { RIM });
    let tint = if open { IVORY } else { OFF };
    p.c.sign(Sign::Plus, [r[0] + 4., r[1] + 4., 16., 16.], tint);
}

pub fn tip(g: &Gate, mine: &State, card: &Card, long: bool) -> Tip {
    let mut rows = Vec::new();
    let blurb = match card.plan {
        Plan::Single(Attack::Riposte) => Some("Strikes back after a defense that held."),
        Plan::Series(_) => None,
        plan => g.plan_blurb(plan),
    };
    if let Some(text) = blurb {
        rows.push(Said::Text(text.into()));
    }
    match card.beats.as_slice() {
        [one] => rows.extend(words::told(one, &mine.foe, long)),
        all => rows.extend(words::each(all)),
    }
    if let Plan::Series(s) = card.plan {
        rows.push(Said::Text(combine::advice(g, s)));
    }
    if !card.costs.is_empty() {
        rows.push(Said::Cost(card.costs.clone()));
    }
    rows.extend(mine.off(card).map(Said::Reason));
    if let Some(key) = card.bar.as_ref().filter(|k| !k.is_empty()) {
        rows.push(Said::Key(key.clone(), "Use".into()));
    }
    Tip {
        icon: Some(card.icon),
        title: card.name.clone(),
        kind: words::kind(card.plan).into(),
        rows,
        ..Tip::default()
    }
}
pub fn plus_tip(g: &Gate, mine: &State, card: &Card) -> Tip {
    let mut rows = Vec::new();
    if let Some(why) = card.full {
        rows.push(Said::Reason(why.into()));
    } else if let Some(Ok(after)) = card.steps.map(|s| row::joined(mine.row.steps, s, None)) {
        let all = g.drafted_figures(after);
        let dice = words::all_dice(&all);
        rows.push(Said::Text(format!("Dice of the row then: {dice}")));
        rows.extend(row::too_hard(g, after).map(|why| Said::Reason(why.into())));
    }
    Tip {
        title: format!("Add {}", card.name),
        kind: format!("Step {}", (mine.row.count() + 1).min(row::MOST)),
        rows,
        ..Tip::default()
    }
}
fn short(title: &str, text: &str, off: Option<&str>) -> Tip {
    let mut rows = vec![Said::Text(text.into())];
    rows.extend(off.map(|why| Said::Reason(why.into())));
    Tip {
        title: title.into(),
        rows,
        ..Tip::default()
    }
}
/// What the places of the row say.
pub fn row_tip(g: &Gate, mine: &State, n: u16, long: bool) -> Option<Tip> {
    let row = &mine.row;
    let none = (row.count() == 0).then_some("The row is empty.");
    Some(match n {
        STRIKE => {
            let text = if row.count() == 0 {
                "Does the whole row in one turn.".into()
            } else {
                format!(
                    "{}.\n{}",
                    combine::spent(g, row),
                    combine::advice(g, row.steps)
                )
            };
            short(combine::verb(row), &text, row.why.or(none))
        }
        KEEP => short("Save", "It stands on the bar under Custom.", row.keep),
        CLEAR => short("Clear", "Takes every step out of the row.", none),
        NAME => short("Name", "The name on the bar under Custom.", None),
        _ if (CROSS..CROSS + 4).contains(&n) => {
            let step = row.steps.0[usize::from(n - CROSS)]?;
            short("Remove", step.label(), None)
        }
        _ if (STEP..STEP + 4).contains(&n) => {
            let at = usize::from(n - STEP);
            let step = row.steps.0[at]?;
            let beat = row.beats.get(at)?;
            let mut rows = words::told(beat, row.aims.get(at).map_or("", |s| s), long);
            let lost = words::lost(&beat.roll);
            if !lost.is_empty() {
                rows.push(Said::Text(format!("As step {}: {lost}.", at + 1)));
            }
            let foes = g.draft_targets().len() > 1;
            if foes && matches!(step, Step::Attack(..)) {
                rows.push(Said::Key("Click".into(), "Next foe".into()));
            }
            Tip {
                icon: Some(step.icon()),
                title: step.label().into(),
                kind: format!("Step {}", at + 1),
                rows,
                ..Tip::default()
            }
        }
        _ => return None,
    })
}

pub fn menu(g: &Gate, mine: &State, card: &Card) -> Vec<Line> {
    let mut rows = Vec::new();
    let tile = card.tile();
    if let Some(tile) = tile.filter(|_| mine.leads) {
        let mut first = Line::new("Use now", use_now(g.face(tile).3)[1]).main();
        first.off = mine.off(card);
        first.key = card.bar.clone().unwrap_or_default();
        rows.push(first);
    }
    if card.steps.is_some() {
        let mut into = Line::new("Add to the row", deed(Deed::Join(card.plan)));
        into.off = card.full.map(str::to_owned);
        rows.push(into.sign(Sign::Plus));
    }
    let ways = tile.map_or(vec![], |t| view::bar::variants(g, t));
    if mine.leads && !ways.is_empty() {
        let ways = ways.into_iter().map(|v| {
            let mut line = Line::new(&v.name, Does::Act(v.action));
            (line.strong, line.icon) = (v.now, Some(v.icon));
            line.off = v.off.map(str::to_owned);
            line
        });
        rows.push(Line::more("More ways", ways.collect()));
    }
    if let Some(tile) = tile {
        let mut bar = Line::new("Put on the bar", put(tile)).gap();
        bar.off = if mine.leads {
            let why = g.own_bar().add_reason(tile, g.bar_sight());
            why.map(str::to_owned)
        } else {
            mine.off(card)
        };
        rows.push(bar.sign(Sign::Bar));
    }
    if let Plan::Series(s) = card.plan {
        rows.push(Line::new("Change", deed(Deed::Change(s))).gap());
        rows.push(Line::new("Rename", deed(Deed::Rename(s))).sign(Sign::Quill));
        rows.push(Line::new("Delete", deed(Deed::Delete(s))).sign(Sign::Trash));
    }
    rows
}
pub fn step_menu(g: &Gate, mine: &State, n: u8) -> Option<(String, Vec<Line>)> {
    let step = mine.row.steps.0[usize::from(n)]?;
    let mut rows = Vec::new();
    if let Step::Attack(_, now) = step {
        let mut foes = vec![];
        let mut any = Line::new("Whoever is the target", deed(Deed::Aim(n, None)));
        any.strong = now.is_none();
        foes.push(any);
        for i in g.draft_targets() {
            let mut line = Line::new(&g.log_name(i), deed(Deed::Aim(n, Some(i))));
            line.strong = now == Some(i);
            foes.push(line);
        }
        rows.push(Line::more("Against", foes));
    }
    let last = mine.row.count() as u8 - 1;
    let steps = mine.row.steps;
    let mut shift = |text, to: Option<u8>, sign, none: &str| {
        let after = to.map(|to| row::moved(steps, n.into(), to.into()));
        let mut line = Line::new(text, deed(Deed::Move(n, to.unwrap_or(n)))).sign(sign);
        line.off = match after {
            None => Some(none.to_owned()),
            Some(Err(why)) => Some(why.to_owned()),
            Some(Ok(_)) => None,
        };
        rows.push(line);
    };
    shift("Earlier", n.checked_sub(1), Sign::Left, "It is the first.");
    let after = (n < last).then_some(n + 1);
    shift("Later", after, Sign::Right, "It is the last.");
    rows.push(
        Line::new("Remove", deed(Deed::Remove(n)))
            .sign(Sign::Trash)
            .gap(),
    );
    Some((step.label().into(), rows))
}
