//! The bench shows the actual rule for the selected copy and the proposed cut.
//! Previews have no path to either inventory mutation or the combat dice.
use super::*;
use inventory::gems::{Colours, Echo, Family};
use relics::Bargain;
use relics::styles::ROSARY;
use std::borrow::Cow;
use wonders::{Cue, Gift, Rule};

/// What wakes a gem's own answer and what it then does.
impl Echo {
    pub(in crate::gate::bench) fn cue(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Bind | Self::Flow | Self::Rally => "Stop an attack",
            Self::Drain => "Wound a foe in melee",
            Self::Mark => "Wound the heart",
            Self::Crack => "Disarm a foe",
            Self::Answer => "Wound with a riposte",
            Self::Wind | Self::Cadence => "Wound with a follow-up",
            Self::Mend | Self::Kin => "Kill",
            Self::Hobble => "Wound a leg",
            Self::Shock => "Wound with a Great Blow",
            Self::Rescue => "Grapple a foe",
            Self::Pin => "Wound with a gun",
            Self::Dread => "Land a bite",
        }
    }
    pub(in crate::gate::bench) fn result(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Bind | Self::Pin | Self::Dread => "Foe loses 1d on their next attack",
            Self::Drain => "Drain 1 blood from this foe if able",
            Self::Mark => "Party gets +2d on next attack against this foe",
            Self::Crack => "Party gets +1d on next attack against this foe",
            Self::Flow => "Gain 3 m on your next move",
            Self::Wind => "Gain 4 m on your next move",
            Self::Rally => "Whoever has least Willpower regains 1",
            Self::Answer | Self::Rescue | Self::Cadence => "Recover 1 Willpower",
            Self::Mend => "Heal one level of ordinary wounds",
            Self::Kin => "Heal one level on the most wounded ally",
            Self::Hobble => "Foe moves at half speed next turn",
            Self::Shock => "Foe gets +1 difficulty on attacks and defences next round",
        }
    }
}

impl Rule {
    pub(super) fn colour(self) -> u32 {
        if self.gift.bond() {
            RED
        } else if self.gift.rare() {
            0xffd4a3ff
        } else {
            MINT
        }
    }
    pub(super) fn explain(self) -> Vec<String> {
        let mut lines = vec![
            format!("{}  /  {}", self.kind(), self.cue.label()),
            self.gift.effect().into(),
        ];
        if self.gift.bond() {
            lines.push(
                "First two gems, different colours, at least one cursed. One link per fight."
                    .into(),
            );
        }
        if matches!(self.gift, Gift::Again | Gift::Duelist) {
            lines.push("Only with a legal second action. Confirm at round end. One bonus attack per fight.".into());
        }
        if self.gift == Gift::Sun {
            lines.push(
                "Count successes left after defence. Armour and Fortitude still apply.".into(),
            );
        }
        if matches!(self.gift, Gift::Set | Gift::Spring | Gift::Courage) {
            lines.push(
                "Stumble costs one die on the next attack. Imbalance is +1 difficulty on attacks and defences for a round.".into(),
            );
        }
        if matches!(
            self.cue,
            Cue::Touch | Cue::Cut | Cue::Crush | Cue::Finish | Cue::Joined
        ) {
            lines.push("Crushes, holds and holy water do not count.".into());
        }
        lines.extend(self.small_print().map(String::from));
        lines.push("Once per fight. One trigger per wearer each round.".into());
        lines
    }
    /// What a reader could take for granted and would be wrong about.
    fn small_print(self) -> impl Iterator<Item = &'static str> {
        let cue = match self.cue {
            Cue::Power => Some("Your own Discipline, while its badge shows on you."),
            _ => None,
        };
        let gift = match self.gift {
            Gift::Face => Some("Nothing happens alone or while the foe is held."),
            Gift::Relay => Some("Only in your own turn. Nobody gets a second turn."),
            Gift::Taunt => Some("Not while it is held, in a rage or has announced an attack."),
            Gift::Fade => {
                Some("With nobody else in reach they still attack you. So does a foe in your hold.")
            }
            Gift::Spread => Some("Only what lies on this foe and the other one does not have."),
            Gift::Swap => Some("Swap, Sheathe or second dagger. Lost when the fight ends."),
            _ => None,
        };
        cue.into_iter().chain(gift)
    }
    pub(in crate::gate) fn brief(self) -> &'static str {
        match self.gift {
            Gift::Twins => "Nearest two foes lose 1d on their next attack",
            Gift::Return => "Next wound raises foe's defence difficulty by 2",
            Gift::Brand => "Vampires and ghouls: next lethal hit aggravated",
            Gift::Sun => "Vampires and ghouls take this hit aggravated",
            Gift::Again => "Queue a second swing with action penalties",
            Gift::Flare => "Party gets +2d on next attack against this foe",
            Gift::Lead => "Nearest ally gets +2d on their next attack",
            Gift::Passage => "Allies move 3 m farther on their next move",
            Gift::Luck => "Survive a fatal blow with 1 HP left",
            Gift::Recoil => "Foe's attack, defence difficulty +1 next round",
            Gift::Set => "Clear balance, speed, limb and eye penalties",
            Gift::Spring => "Clear balance, speed, limb and eye penalties, +4 m",
            Gift::Quench => "The foe's next dodge, block or parry fails",
            Gift::Rally => "Cancel a slow rise and gain 2 m next move",
            Gift::Step => "Your next combined moves lose no dice",
            Gift::Knell => "Party gets +3d on its next Shambling Hordes",
            Gift::Duelist => "Second attack, then -2 initiative next round",
            Gift::Hammerfall => "Next hit breaks armour at half the usual cost",
            Gift::Ash => "Vampires and ghouls: next lethal hit aggravated. -2 initiative",
            Gift::Borrow => "Steal 2 initiative from the attacker next round",
            Gift::Vendetta => "Foe's next defence fails. Halves your next move",
            Gift::Gifted => "Ally with least Willpower regains 1",
            Gift::Hound => "Gain 1 success against a wounded foe",
            Gift::Scarlet => "Drain 1 blood from this foe if able",
            Gift::Face => "Foe faces you until its turn. Its back is open",
            Gift::Relay => "Nearest ally yet to act goes right after you",
            Gift::Taunt => "Foe attacks you next turn if it can reach you",
            Gift::Fade => "Foes pick someone else until your next turn",
            Gift::Spread => "Passes stumble, limp, distraction to a foe within 3 m",
            Gift::Swap => "Your next weapon change keeps your turn",
            g => g.effect(),
        }
    }
}

/// What is written on a piece, for the places that show it by name.
pub(super) struct Heading {
    pub name: String,
    pub colour: u32,
    /// A Wonder or a bargain.
    pub rare: bool,
    pub detail: Vec<String>,
}
impl Heading {
    pub(super) fn rule(r: Rule) -> Self {
        Self {
            name: r.gift.name().into(),
            colour: r.colour(),
            rare: r.gift.rare(),
            detail: r.explain(),
        }
    }
    /// Two lines under one name. The Wonder lends its colour.
    fn then(mut self, r: Rule) -> Self {
        let mut next = Self::rule(r);
        // Both end on the same sentence.
        self.detail.pop();
        self.detail.append(&mut next.detail);
        Self {
            name: format!("{}, then {}", self.name, next.name),
            colour: if self.rare { self.colour } else { next.colour },
            rare: self.rare || next.rare,
            detail: self.detail,
        }
    }
}

impl Piece {
    /// Its own lines. Two that belong together say so before the trigger.
    pub(in crate::gate) fn led(self) -> impl Iterator<Item = (&'static str, Rule)> {
        let paired = self.paired();
        let leads = ["Pair · ", "then · "].map(|s| if paired { s } else { "" });
        leads.into_iter().zip(self.inscriptions())
    }
    /// The bargain, the line or the pair of this copy.
    pub(super) fn heading(self) -> Option<Heading> {
        if let Some(b) = self.bargain() {
            let row = Row::bargain(b);
            return Some(Heading {
                name: row.name.into(),
                colour: row.colour,
                rare: true,
                detail: row.detail,
            });
        }
        let mut lines = self.inscriptions();
        let first = Heading::rule(lines.next()?);
        Some(match lines.next() {
            Some(r) => first.then(r),
            None => first,
        })
    }
    /// The first thing it can set off, in one line for the short card.
    pub(in crate::gate) fn motto(self) -> Option<String> {
        if let Some(b) = self.bargain() {
            let c = b.card();
            let name = b.name();
            return Some(format!("Bargain  /  {name}  /  {}  >  {}", c.cue, c.result));
        }
        if self.paired() {
            let line = |r: Rule| format!("{}  /  {}", r.gift.name(), r.cue.label());
            let both: Vec<_> = self.inscriptions().map(line).collect();
            return Some(format!("Pair  /  {}", both.join(", then ")));
        }
        let (_, r) = self.rules().next()?;
        Some(format!("{}  /  {}", r.kind(), r.text()))
    }

    pub(super) fn fit_details(self, i: Item) -> Vec<String> {
        let mut lines = vec![];
        if let Some(r) = self.setting(i) {
            lines.push(format!("On {}  /  {}", self.item.name(), r.gift.name()));
            lines.push(format!("{}  >  {}", r.cue.label(), r.gift.effect()));
            if self
                .rules()
                .any(|(stone, x)| stone != Some(i) && x.gift == r.gift)
            {
                lines.push("Same reward. Either trigger spends its charge.".into());
            }
        }
        if let Some(r) = self.next_bond(i) {
            lines.push(format!("New cursed link  /  {}", r.gift.name()));
            lines.push(format!("{}  >  {}", r.cue.label(), r.gift.effect()));
        }
        lines
    }
}
/// One line of the list, ready to draw.
struct Row {
    name: &'static str,
    from: Cow<'static, str>,
    /// Where the line stands in a pair, in front of the trigger.
    lead: &'static str,
    cue: &'static str,
    result: &'static str,
    colour: u32,
    link: bool,
    preview: bool,
    detail: Vec<String>,
}
impl Row {
    fn rule(gem: Option<Item>, r: Rule) -> Self {
        let mut detail = r.explain();
        if let Some(g) = gem {
            detail.insert(0, g.name().into());
        }
        Self {
            name: r.gift.name(),
            from: gem.map_or(r.kind(), Item::name).into(),
            lead: "",
            cue: match r.cue {
                wonders::Cue::Clean => "3+ net successes",
                _ => r.cue.label(),
            },
            result: r.brief(),
            colour: r.colour(),
            link: r.gift.bond(),
            preview: false,
            detail,
        }
    }
    /// One of two lines that belong together. The trigger shares its room with
    /// the word before it, so a long one is put shorter. Its card has it in full.
    fn paired(mut self, lead: &'static str, cue: Cue) -> Self {
        self.lead = lead;
        self.cue = match cue {
            Cue::One => "Hit despite a rolled 1",
            Cue::Strong => "Wound through armour",
            Cue::Hurt => "Hit at half health",
            Cue::Steel => "Survive an armed blow",
            Cue::First => "Hurt at full health",
            Cue::Brink => "Fall to half health",
            Cue::Pinned => "Hit a foe an ally holds",
            Cue::Joined => "Hit after an ally's hit",
            Cue::Power => "Hit, Discipline active",
            Cue::Twice => "Stop a second blow",
            _ => self.cue,
        };
        let place = if lead.starts_with("Pair") {
            "First line of a pair. It helps you to the second one next round."
        } else {
            "Second line of a pair. The first one helps you to it. It also works alone."
        };
        self.detail.push(place.into());
        self
    }
    /// The gem's own effect. Its group is the charge it shares with others.
    fn answer(gem: Item) -> Option<Self> {
        let echo = gem.cut()?.echo;
        let (from, cue, result) = (echo.limit(), echo.cue(), echo.result());
        (echo != Echo::None).then(|| Self {
            name: gem.name(),
            from: from.into(),
            lead: "",
            cue,
            result,
            colour: gem.tint(),
            link: false,
            preview: false,
            detail: vec![
                format!("{from}  /  {cue}"),
                result.into(),
                format!("Once per fight. All {from} gems share this charge."),
                "Does not use up the one trigger per round.".into(),
            ],
        })
    }
    fn relic(item: Item) -> Option<Self> {
        let card = item.card()?;
        let from = "Named relic";
        Some(Self {
            name: item.name(),
            colour: item.tint(),
            ..Self::card(from, card)
        })
    }
    fn bargain(b: Bargain) -> Self {
        Self {
            name: b.name(),
            colour: AMBER,
            ..Self::card("Bargain", b.card())
        }
    }
    fn card(from: &'static str, card: relics::Card) -> Self {
        Self {
            name: from,
            from: from.into(),
            lead: "",
            cue: card.cue,
            result: card.result,
            colour: IVORY,
            link: false,
            preview: false,
            detail: vec![
                format!("{from}  /  {}", card.cue),
                card.rule.into(),
                card.price.into(),
            ],
        }
    }
    fn previewed(mut self) -> Self {
        self.preview = true;
        self.from = "Preview".into();
        self.detail
            .insert(0, "Preview only. Fit the gem to activate it.".into());
        self
    }
}
impl Piece {
    /// What this piece can set off, from top to bottom: the rule of a named
    /// relic or a bargain, its own line or pair, the link and what each gem
    /// adds. The gem in hand follows as a preview.
    fn trigger_rows(self, trial: Option<Item>) -> Vec<Row> {
        let bargain = self.bargain().map(Row::bargain);
        let mut rows: Vec<_> = Row::relic(self.item).into_iter().chain(bargain).collect();
        let mut leads = self.led().map(|(lead, _)| lead);
        for (gem, r) in self.rules() {
            let row = Row::rule(gem, r);
            rows.push(match leads.next() {
                Some(lead) if !lead.is_empty() => row.paired(lead, r.cue),
                _ => row,
            });
            rows.extend(gem.and_then(Row::answer));
        }
        if let Some(gem) = trial.filter(|&i| self.accepts(i)) {
            let link = self.next_bond(gem).map(|r| Row::rule(None, r));
            let rule = self.setting(gem).map(|r| Row::rule(Some(gem), r));
            rows.extend(
                [link, rule, Row::answer(gem)]
                    .into_iter()
                    .flatten()
                    .map(Row::previewed),
            );
        }
        rows
    }
}
/// The geometry below holds no more rows than this.
const ROWS: usize = 11;
/// And no more than this many of them are about styles.
const STYLES: usize = 2;

/// What the styles of the gem colours look like from one piece.
#[derive(Clone, Copy)]
struct Wearer {
    /// What the person at the bench wears now.
    worn: Colours,
    /// The piece on the bench is part of it.
    dressed: bool,
    /// Only a vampire bites.
    vampire: bool,
}
impl Wearer {
    /// The halves of a style that can work for this person.
    fn halves(self, family: Family) -> &'static [usize] {
        if family == Family::Bloodstone && !self.vampire {
            &[1]
        } else {
            &[0, 1]
        }
    }
    /// The style of a colour of which two gems or more are worn. `next` says
    /// that the gem in hand has this colour and fits.
    fn style(self, family: Family, next: bool) -> Option<Row> {
        const NEED: [u8; 2] = [3, 5];
        let n = self.worn.count(family);
        if n < 2 {
            return None;
        }
        let (style, gem) = (family.style(), family.name().to_lowercase());
        let halves = self.halves(family);
        // The half to name is the last one at work or else the first to come.
        let working = halves.iter().rfind(|&&k| n >= NEED[k]);
        let shown = working.copied().unwrap_or(halves[0]);
        let coming = halves.iter().find(|&&k| n < NEED[k]);
        let from = match coming {
            Some(&k) => format!("{n} of {} {gem}", NEED[k]),
            None => format!("{n} {gem}"),
        };
        let mut detail = vec![format!("You wear {n} {gem} gems.")];
        for &k in halves {
            let state = match NEED[k].saturating_sub(n) {
                0 => "at work".into(),
                more => format!("{more} more needed"),
            };
            detail.push(format!("{} gems, {state}. {}", NEED[k], style.rules[k]));
        }
        if !self.dressed {
            detail.push("You do not wear this piece. Its gems do not count yet.".into());
        } else if next {
            detail.push(format!(
                "With the gem in your hand you would wear {}.",
                n + 1
            ));
        }
        let colours = Family::ALL.iter().filter(|&&f| self.worn.count(f) > 0);
        if n > 2 && colours.count() > 3 {
            detail.push(format!(
                "A {} needs one gem of each colour and no three alike. Your {n} {gem} gems keep it asleep.",
                ROSARY.name
            ));
        } else if n == 2 && next && self.dressed && self.worn.rosary() {
            detail.push(format!(
                "A third {gem} gem would put your {} to sleep.",
                ROSARY.name
            ));
        }
        Some(Row {
            name: style.name,
            from: from.into(),
            lead: "",
            cue: style.cue,
            result: style.results[shown],
            colour: family.colour(),
            link: false,
            preview: false,
            detail,
        })
    }
    fn rosary(self, next: Option<Family>) -> Option<Row> {
        let missing = Family::ALL
            .into_iter()
            .filter(|&f| self.worn.count(f) == 0)
            .collect::<Vec<_>>();
        if missing.len() > 1 || Family::ALL.iter().any(|&f| self.worn.three(f)) {
            return None;
        }
        let mut detail = vec![ROSARY.rules[0].into()];
        let from = if let [family] = missing[..] {
            let gem = family.name().to_lowercase();
            let article = if family == Family::Emerald { "an" } else { "a" };
            detail.push(format!("Not at work. You still need {article} {gem}."));
            if self.dressed && next == Some(family) {
                detail.push("The gem in your hand would wake it.".into());
            }
            "4 of 5 colours"
        } else {
            detail.push("At work. You wear all five colours.".into());
            "5 colours"
        };
        if !self.dressed {
            detail.push("You do not wear this piece. Its gems do not count yet.".into());
        }
        Some(Row {
            name: ROSARY.name,
            from: from.into(),
            lead: "",
            cue: ROSARY.cue,
            result: ROSARY.results[0],
            colour: SILVER,
            link: false,
            preview: false,
            detail,
        })
    }
}
impl Piece {
    /// The styles this piece and the gem in hand belong to: the colours of its
    /// own gems, then the gem in hand, then the Rosary.
    fn style_rows(self, trial: Option<Item>, w: Wearer) -> Vec<Row> {
        let family = |i: Item| i.cut().map(|c| c.family);
        let next = trial.filter(|&i| self.accepts(i)).and_then(family);
        let mut colours = Vec::new();
        for f in self.stones.into_iter().flatten().filter_map(family) {
            if !colours.contains(&f) {
                colours.push(f);
            }
        }
        let own = colours.len();
        colours.extend(next.filter(|f| !colours.contains(f)));
        if colours.is_empty() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        for (n, &f) in colours.iter().enumerate() {
            if let Some(row) = w.style(f, next == Some(f)) {
                rows.push(Row {
                    preview: n >= own,
                    ..row
                });
            }
        }
        rows.extend(w.rosary(next));
        rows
    }
    /// The whole list. Styles come last and give way when it gets too long.
    /// The last row then names them.
    fn all_rows(self, trial: Option<Item>, w: Wearer) -> Vec<Row> {
        let mut rows = self.trigger_rows(trial);
        let mut styles = self.style_rows(trial, w);
        let room = ROWS.saturating_sub(rows.len()).min(STYLES);
        let rest = styles.split_off(room.min(styles.len()));
        rows.extend(styles);
        if let Some(last) = rows.last_mut() {
            let line = |r: Row| format!("Also  /  {}, {}", r.name, r.from);
            last.detail.extend(rest.into_iter().map(line));
        }
        rows
    }
}

/// The box of row `k` of `n` and the baselines of its two lines. Six rows have
/// room at full height. More of them close up, so that none slips under the
/// buttons below. A pair beside a link and four gems needs even the gaps.
fn place(k: usize, n: usize) -> (Box2, i32, i32) {
    let pitch = (301 / n as i32).min(49);
    let gap = (pitch - 27).clamp(0, 3);
    let (y, h) = (265 + k as i32 * pitch, pitch - gap);
    let spare = h - 27;
    (
        [418, y, 431, h],
        y + 12 + spare / 3,
        y + h - 3 - spare * 5 / 19,
    )
}

impl Gate {
    pub(super) fn trigger_list(&self, c: &mut Canvas, p: Piece) {
        let bag = &self.campaign.bag;
        let wearer = Wearer {
            worn: bag.colours(),
            dressed: p.in_use(bag),
            vampire: self.campaign.vitae().is_some(),
        };
        let rows = p.all_rows(self.hud.bench.gem, wearer);
        let n = rows.len();
        let previewing = rows.iter().any(|r| r.preview);
        for (k, row) in rows.into_iter().enumerate() {
            let (rect, top, bottom) = place(k, n);
            c.rect(
                rect,
                if inside(rect, c.cursor) {
                    ACTIVE
                } else if row.link {
                    WINE
                } else {
                    SUB
                },
            );
            c.rect([418, rect[1], 3, rect[3]], row.colour);
            let cue = format!("{}{}", row.lead, row.cue);
            let font = if c.width(BODY, &cue) <= 228 {
                BODY
            } else {
                SMALL
            };
            let room = 404 - c.width(font, &cue).min(228);
            let title = format!("{}  /  {}", row.name, row.from);
            let title = if c.width(BODY, &title) <= room {
                &title
            } else {
                row.name
            };
            c.txt(428, top, &c.fit(title, BODY, room), row.colour, BODY);
            c.right(
                841,
                top,
                &c.fit(&cue, font, 228),
                if row.preview { GOLD } else { SILVER },
                font,
            );
            if bottom - top >= 16 {
                line(c, 428, bottom, row.result, 413, IVORY);
            } else {
                c.txt(428, bottom, &c.fit(row.result, SMALL, 413), IVORY, SMALL);
            }
            c.tooltip(rect, row.name, row.detail);
        }
        let y = 265 + n as i32 * 49;
        if n == 0 {
            c.center(633, y + 43, "No triggers on this piece", IVORY, TITLE);
            words(
                c,
                445,
                y + 92,
                371,
                if p.slots == 0 {
                    "This piece has no sockets. See Properties for its bonuses."
                } else {
                    "Select a compatible loose gem to preview the technique it adds."
                },
                DIM,
                3,
            );
        } else if n <= 4 {
            c.line((421, y + 7), (844, y + 7), EDGE);
            c.txt(
                424,
                y + 29,
                if previewing {
                    "Gold text previews the selected gem."
                } else {
                    "Hover an effect for the full rule."
                },
                GOLD,
                BODY,
            );
            let shared = "Matching rewards share a charge, gems of one group too.";
            line(c, 424, y + 51, shared, 420, DIM);
            if n <= 3 {
                words(
                    c,
                    424,
                    y + 78,
                    413,
                    if p.slots >= 2 {
                        "Mix colours in the first two sockets with one cursed gem to make a link."
                    } else {
                        "Net successes are what you have left after defence."
                    },
                    SILVER,
                    2,
                );
            }
        }
    }
    pub(super) fn show_cut_rule(c: &mut Canvas, p: Piece, g: Item) {
        let Some(r) = p.setting(g) else {
            return;
        };
        let row = [875, 441, 300, 120];
        line(c, 878, 506, g.note(), 294, IVORY);
        let link = p.next_bond(g);
        line(
            c,
            878,
            528,
            &format!("{}  /  {}", r.gift.name(), r.cue.label()),
            294,
            r.colour(),
        );
        if let Some(b) = link {
            line(
                c,
                878,
                549,
                &format!("Link   /   {}", b.gift.name()),
                294,
                RED,
            );
        } else {
            line(c, 878, 549, r.brief(), 294, SILVER);
        }
        let mut detail = vec![g.note().into()];
        detail.extend(p.fit_details(g));
        c.tooltip(row, g.name(), detail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::{District, forge::Quality, gems::Echo};

    /// Body armour of this workmanship with these gems in its four sockets.
    fn made(quality: Quality, gems: &[Item]) -> Piece {
        let mut p = Piece::example(Item::Mail, 1, gems[0]);
        (p.quality, p.slots) = (quality, 4);
        for (socket, gem) in p.stones.iter_mut().zip(gems) {
            *socket = Some(*gem);
        }
        p
    }
    /// With one technique of its own.
    fn coat(gems: &[Item]) -> Piece {
        let p = made(Quality::Fine, gems);
        assert_eq!(p.inscriptions().count(), 1);
        p
    }
    /// With two techniques that belong together.
    fn twofold(gems: &[Item]) -> Piece {
        let p = made(Quality::Epic, gems);
        assert!(p.paired());
        p
    }
    /// The first find of this kind with this bargain.
    fn bound(b: Bargain) -> Piece {
        let (item, region) = match b {
            Bargain::Moneylender => (Item::Plate, District::Vienna),
            Bargain::Candle => (Item::Flak, District::NewYork),
            Bargain::Muzzle => (Item::Sallet, District::Vienna),
            Bargain::Judas => (Item::Boots, District::Prague),
            Bargain::Sworn => (Item::Sword, District::Prague),
        };
        (1..=50_000)
            .map(|n| Piece::roll(item, region, n))
            .find(|p| p.bargain() == Some(b))
            .unwrap()
    }
    /// The game font is not at hand here. Seven pixels for every letter and
    /// space is a cautious guess for the texts of one line.
    fn width(s: &str) -> usize {
        s.chars().count() * 7
    }

    #[test]
    fn the_trigger_list_has_a_row_for_every_gem_that_answers() {
        for &gem in Item::STONES {
            let cut = gem.cut().unwrap();
            let host = Item::ALL.iter().find(|i| cut.fits(**i)).unwrap();
            let rows = Piece::example(*host, 1, gem).trigger_rows(None);
            let own = rows
                .iter()
                .filter(|r| r.name == gem.name())
                .collect::<Vec<_>>();
            assert_eq!(own.len(), usize::from(cut.echo != Echo::None), "{gem:?}");
            for r in own {
                assert_eq!(r.from, cut.echo.limit());
                assert!(!r.cue.is_empty() && !r.result.is_empty(), "{gem:?}");
                for text in [r.cue, r.result, &r.from] {
                    assert!(r.detail.iter().any(|l| l.contains(text)), "{text}");
                }
                assert!(!r.link && !r.preview);
            }
        }
        let rows = coat(&[Item::Sacrament]).trigger_rows(None);
        let mend = rows.iter().find(|r| r.name == "Last sacrament").unwrap();
        assert_eq!(
            (mend.cue, mend.result, &*mend.from),
            ("Kill", "Heal one level of ordinary wounds", "Recovery")
        );
    }

    #[test]
    fn a_named_relic_opens_the_list_with_its_own_rule() {
        for &item in Item::RELICS {
            let card = item.card().unwrap();
            assert!(width(card.cue) <= 228, "{}", card.cue);
            assert!(width(card.result) <= 413, "{}", card.result);
            let p = Piece::roll(item, inventory::District::Prague, 3);
            let rows = p.trigger_rows(None);
            assert_eq!(rows.len(), 1, "{item:?}");
            assert_eq!((rows[0].name, rows[0].cue), (item.name(), card.cue));
            for text in [card.rule, card.price] {
                assert!(rows[0].detail.iter().any(|l| l == text), "{text}");
            }
        }
        // Every socket of the axe filled is still far from a full page.
        let mut axe = Piece::roll(Item::EvilAxe, inventory::District::Vienna, 3);
        axe.stones = [
            Some(Item::Pit),
            Some(Item::Sacrament),
            Some(Item::Hedge),
            None,
        ];
        let rows = axe.trigger_rows(None);
        assert_eq!(rows[0].name, Item::EvilAxe.name());
        assert!((4..=9).contains(&rows.len()), "{}", rows.len());
    }

    #[test]
    fn answers_stand_below_the_technique_of_their_gem() {
        let p = coat(&[Item::Sacrament, Item::Thorn, Item::Hedge]);
        let technique = |gem| p.setting(gem).unwrap().gift.name();
        let mut wanted = vec![
            p.inscription().unwrap().gift.name(),
            technique(Item::Sacrament),
            Item::Sacrament.name(),
            technique(Item::Thorn),
            technique(Item::Hedge),
            Item::Hedge.name(),
        ];
        let names = |trial| {
            p.trigger_rows(trial)
                .iter()
                .map(|r| r.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(None), wanted);
        // A gem that is already fitted has nothing to preview.
        assert_eq!(names(Some(Item::Hedge)), wanted);
        wanted.extend([technique(Item::Gale), Item::Gale.name()]);
        assert_eq!(names(Some(Item::Gale)), wanted);
        let rows = p.trigger_rows(Some(Item::Gale));
        for (k, r) in rows.iter().enumerate() {
            assert_eq!(r.preview, k >= 6);
            assert_eq!(r.preview, r.from == "Preview");
            assert_eq!(r.preview, r.detail[0].starts_with("Preview only."));
        }
    }

    #[test]
    fn the_longest_trigger_list_stays_above_the_buttons() {
        let gems = [Item::Pit, Item::Sacrament, Item::Gale, Item::Hedge];
        let full = coat(&gems);
        assert!(full.bond().is_some());
        assert_eq!(full.trigger_rows(None).len(), 10);
        let most = twofold(&gems).trigger_rows(None).len();
        assert_eq!(most, 11);
        // One gem fitted, two or three. The next one is still in the hand.
        for k in 1..4 {
            let rows = twofold(&gems[..k]).trigger_rows(Some(gems[k]));
            assert!(rows.iter().any(|r| r.preview) && rows.len() <= most);
        }
        for n in 1..=most {
            let mut free = 260;
            for k in 0..n {
                let ([_, y, _, h], top, bottom) = place(k, n);
                assert!(y >= free, "row {k} of {n}");
                // Letters are up to 11 px high and reach 3 px below the line.
                assert!(y < top - 11 && top + 12 <= bottom, "row {k} of {n}");
                assert!(bottom + 3 <= y + h, "row {k} of {n}");
                free = y + h;
            }
            assert!(free < 567, "{n} rows end at {free}");
        }
    }

    #[test]
    fn a_pair_reads_as_first_this_and_then_that() {
        let p = twofold(&[Item::Thorn]);
        let pair: Vec<_> = p.inscriptions().collect();
        let rows = p.trigger_rows(Some(Item::Hedge));
        assert_eq!(
            rows.iter().map(|r| r.lead).collect::<Vec<_>>(),
            ["Pair · ", "then · ", "", "", ""],
            "two lines, the gem in it and the gem in hand with its answer"
        );
        for (row, r) in rows.iter().zip(&pair) {
            assert_eq!((row.name, row.from.as_ref()), (r.gift.name(), r.kind()));
            assert_eq!(row.result, r.brief());
            for text in [r.cue.label(), r.gift.effect()] {
                assert!(row.detail.iter().any(|l| l.contains(text)), "{text}");
            }
        }
        assert!(rows[0].detail.iter().any(|l| l.starts_with("First line")));
        assert!(rows[1].detail.iter().any(|l| l.starts_with("Second line")));
        // The other places name both of them too.
        let names = [pair[0], pair[1]].map(|r| r.gift.name());
        let h = p.heading().unwrap();
        assert_eq!(h.name, format!("{}, then {}", names[0], names[1]));
        assert_eq!((h.colour, h.rare), (MINT, false));
        let motto = p.motto().unwrap();
        let card = p.lines();
        for (r, lead) in pair.iter().zip(["Pair · ", "then · "]) {
            assert!(h.detail.iter().any(|l| l.contains(r.cue.label())));
            assert!(motto.contains(&format!("{}  /  {}", r.gift.name(), r.cue.label())));
            let line = format!("{lead}{} / {}", r.kind(), r.text());
            assert!(card.contains(&line), "{line}: {card:?}");
        }
        let last = "Once per fight. One trigger per wearer each round.";
        assert_eq!(h.detail.iter().filter(|l| *l == last).count(), 1);
        assert_eq!(h.detail.last().unwrap(), last);
    }

    /// One line has none of these words, and its card is the one it always was.
    #[test]
    fn a_single_line_is_shown_as_before() {
        let p = coat(&[Item::Thorn]);
        let r = p.inscription().unwrap();
        let row = &p.trigger_rows(None)[0];
        assert_eq!((row.lead, row.name), ("", r.gift.name()));
        assert_eq!(row.detail, r.explain());
        let h = p.heading().unwrap();
        assert_eq!((h.name.as_str(), h.detail), (r.gift.name(), r.explain()));
        let text = format!("{}  /  {}", r.kind(), r.text());
        assert_eq!(p.motto(), Some(text));
        let card = p.lines();
        assert!(card.contains(&format!("{} / {}", r.kind(), r.text())));
        assert!(
            !card
                .iter()
                .any(|l| l.contains("Pair") || l.contains("then ·"))
        );
    }

    #[test]
    fn a_wonder_lends_its_colour_to_the_whole_pair() {
        let p = made(Quality::Relic, &[Item::Thorn]);
        assert_eq!(p.inscriptions().filter(|r| r.gift.rare()).count(), 1);
        let wonder = p.inscriptions().find(|r| r.gift.rare()).unwrap();
        let h = p.heading().unwrap();
        assert!(h.rare);
        assert_eq!(h.colour, wonder.colour());
    }

    #[test]
    fn every_trigger_has_room_beside_the_word_before_it() {
        for &cue in Cue::ALL {
            for lead in ["Pair · ", "then · "] {
                let gift = Gift::Edge;
                let row = Row::rule(None, Rule { cue, gift }).paired(lead, cue);
                let text = format!("{}{}", row.lead, row.cue);
                assert!(width(&text) <= 228, "{text}");
                assert!(row.detail[0].ends_with(cue.label()), "{:?}", row.detail);
            }
        }
    }

    #[test]
    fn a_bargain_stands_where_the_lines_would_be() {
        for b in Bargain::ALL {
            let (mut p, card) = (bound(b), b.card());
            let rows = p.trigger_rows(None);
            assert_eq!(rows.len(), 1, "{b:?}");
            let row = &rows[0];
            assert_eq!((row.name, row.from.as_ref()), (b.name(), "Bargain"));
            assert_eq!((row.cue, row.result), (card.cue, card.result));
            assert!(width(card.cue) <= 228, "{}", card.cue);
            assert!(width(card.result) <= 413, "{}", card.result);
            for text in [card.rule, card.price] {
                assert!(row.detail.iter().any(|l| l == text), "{text}");
                assert!(p.lines().iter().any(|l| l == text), "{text}");
            }
            assert!(p.lines().contains(&format!("Bargain / {}", b.name())));
            let h = p.heading().unwrap();
            assert_eq!((h.name.as_str(), h.rare), (b.name(), true));
            let motto = p.motto().unwrap();
            for text in [b.name(), card.cue, card.result] {
                assert!(motto.contains(text), "{motto}");
            }
            // It takes gems like any other piece. Its rule stays on top.
            if p.item.capacity() > 0 {
                p.slots = 1;
                p.stones[0] = Item::STONES.iter().copied().find(|&i| p.accepts(i));
                assert!(p.stones[0].is_some());
                let rows = p.trigger_rows(None);
                assert_eq!(rows[0].name, b.name());
                assert!(rows.len() > 1);
            }
        }
    }
    fn wearer(g: &Gate, dressed: bool) -> Wearer {
        Wearer {
            worn: g.campaign.bag.colours(),
            dressed,
            vampire: true,
        }
    }
    fn says(r: &Row, text: &str) -> bool {
        r.detail.iter().any(|l| l.contains(text))
    }

    #[test]
    fn a_style_row_counts_what_is_worn_and_names_the_half_that_works() {
        use relics::tests::{fight, styles::style};
        let (mut g, h) = fight(&[Kind::Captain]);
        let p = Piece::example(Item::Mail, 1, Item::Cinder);
        for n in 0..=5 {
            style(&mut g, &h, 0, Family::Ruby, n);
            let rows = p.style_rows(None, wearer(&g, true));
            assert_eq!(rows.len(), usize::from(n >= 2), "{n}");
            let Some(r) = rows.first() else { continue };
            let from = ["2 of 3 ruby", "3 of 5 ruby", "4 of 5 ruby", "5 ruby"];
            assert_eq!((r.name, &*r.from), ("Two Beats", from[n - 2]));
            assert_eq!(r.result, Family::Ruby.style().results[usize::from(n == 5)]);
            assert_eq!(says(r, "3 gems, at work. "), n >= 3);
            assert_eq!(says(r, "5 gems, at work. "), n == 5);
            assert!(!r.preview && !says(r, "do not wear"));
            // On the shelf or somebody else's: it says that it does not count.
            let shelf = p.style_rows(None, wearer(&g, false));
            assert!(says(&shelf[0], "You do not wear this piece."));
        }
        // No other colour of the piece, no row.
        let green = Piece::example(Item::Mail, 1, Item::Vine);
        assert!(green.style_rows(None, wearer(&g, true)).is_empty());
        let bare = Piece {
            edition: 0,
            stones: [None; 4],
            slots: 0,
            ..p
        };
        assert!(bare.all_rows(None, wearer(&g, true)).is_empty());
    }

    #[test]
    fn a_gem_in_hand_previews_its_style_and_the_end_of_a_rosary() {
        use relics::tests::{fight, styles::stones};
        let (mut g, h) = fight(&[Kind::Captain]);
        let five = [
            Item::Vine,
            Item::Cinder,
            Item::Mirror,
            Item::Sextant,
            Item::Harvest,
        ];
        // The second socket of a coat is free.
        let coat = |first: Item| {
            let mut p = Piece::example(Item::Mail, 1, first);
            (p.stones, p.slots) = ([Some(first), None, None, None], 2);
            p
        };
        let four = [&five[..3], &[Item::Fletching, Item::Harvest]].concat();
        stones(&mut g, &h, 0, &four);
        let w = wearer(&g, true);
        let green = coat(Item::Vine);
        let names = |rows: &[Row]| rows.iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names(&green.style_rows(None, w)), ["Rosary"]);
        let rows = green.style_rows(Some(Item::Cinder), w);
        assert_eq!(names(&rows), ["Two Beats", "Rosary"]);
        assert!(rows[0].preview && !rows[1].preview);
        assert_eq!(
            (&*rows[0].from, &*rows[1].from),
            ("2 of 3 ruby", "4 of 5 colours")
        );
        assert!(says(&rows[0], "you would wear 3"));
        assert!(says(&rows[1], "You still need a diamond."));
        let rows = green.style_rows(Some(Item::Sextant), w);
        assert!(says(&rows[0], "The gem in your hand would wake it."));
        // A gem of a colour the piece has already is no row of its own.
        let red = coat(Item::Fletching);
        let rows = red.style_rows(Some(Item::Cinder), w);
        assert_eq!(names(&rows), ["Two Beats", "Rosary"]);
        assert!(!rows[0].preview && says(&rows[0], "you would wear 3"));
        // A gem that does not fit adds nothing.
        assert_eq!(names(&red.style_rows(Some(Item::Fletching), w)).len(), 2);
        let full = Piece { slots: 1, ..green };
        assert_eq!(names(&full.style_rows(Some(Item::Cinder), w)), ["Rosary"]);
        // All five work. A third ruby would end it, and then it says so.
        let six = [&five[..], &[Item::Fletching]].concat();
        stones(&mut g, &h, 0, &six);
        let rows = red.style_rows(Some(Item::Cinder), wearer(&g, true));
        assert_eq!(&*rows[1].from, "5 colours");
        assert!(says(&rows[1], "At work.") && says(&rows[0], "to sleep"));
        // Four colours with a third gem of one of them: no Rosary, and why.
        let spoiled = [&four[..], &[Item::Fletching]].concat();
        stones(&mut g, &h, 0, &spoiled);
        let rows = red.style_rows(None, wearer(&g, true));
        assert_eq!(names(&rows), ["Two Beats"]);
        assert!(says(&rows[0], "keep it asleep"));
    }

    #[test]
    fn a_mortal_reads_only_the_half_that_can_work_for_him() {
        use relics::tests::{fight, styles::style};
        let (mut g, h) = fight(&[Kind::Captain]);
        let p = Piece::example(Item::Mail, 1, Item::Harvest);
        for (n, from) in [(2, "2 of 5 bloodstone"), (3, "3 of 5 bloodstone")] {
            style(&mut g, &h, 0, Family::Bloodstone, n);
            let w = Wearer {
                vampire: false,
                ..wearer(&g, true)
            };
            let rows = p.style_rows(None, w);
            assert_eq!(&*rows[0].from, from);
            assert_eq!(rows[0].result, Family::Bloodstone.style().results[1]);
            assert!(!says(&rows[0], "bite") && !says(&rows[0], "at work"));
        }
    }

    #[test]
    fn styles_stand_last_and_never_make_the_list_too_long() {
        use relics::tests::{fight, styles::stones};
        let (mut g, h) = fight(&[Kind::Captain]);
        let two = [
            Item::Vine,
            Item::ThornKing,
            Item::Cinder,
            Item::Fletching,
            Item::Mirror,
            Item::Silence,
            Item::Sextant,
        ];
        stones(&mut g, &h, 0, &two);
        let w = wearer(&g, true);
        let p = coat(&[Item::Vine, Item::Cinder, Item::Mirror]);
        let own = p.trigger_rows(None).len();
        let rows = p.all_rows(None, w);
        assert_eq!(rows.len(), own + STYLES);
        assert_eq!((rows[own].name, rows[own + 1].name), ("Hedge", "Two Beats"));
        assert!(says(&rows[own + 1], "Also  /  "));
        assert!(says(&rows[own + 1], "Also  /  Rosary, 4 of 5 colours"));
        let full = coat(&[Item::Pit, Item::Sacrament, Item::Gale, Item::Hedge]);
        let rows = full.all_rows(None, w);
        assert_eq!(rows.len(), ROWS);
        assert_eq!(
            rows.len(),
            (full.trigger_rows(None).len() + STYLES).min(ROWS)
        );
    }

    #[test]
    fn the_words_of_every_style_fit_their_row() {
        let width = |s: &str| s.chars().count() * 7;
        for style in Family::ALL.map(Family::style).into_iter().chain([ROSARY]) {
            assert!(style.cue.len() <= 32, "{}", style.cue);
            for r in style.results {
                assert!(r.len() <= 59, "{r}");
            }
        }
        for family in Family::ALL {
            let title = format!(
                "{}  /  4 of 5 {}",
                family.style().name,
                family.name().to_lowercase()
            );
            assert!(width(&title) + width(family.style().cue) <= 404, "{title}");
        }
        let title = "Rosary  /  4 of 5 colours";
        assert!(width(title) + width(ROSARY.cue) <= 404);
    }
}
