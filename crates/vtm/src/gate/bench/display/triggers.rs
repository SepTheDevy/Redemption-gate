//! The bench shows the actual rule for the selected copy and the proposed cut.
//! Previews have no path to either inventory mutation or the combat dice.
use super::*;
use inventory::gems::Echo;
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
        if matches!(self.cue, Cue::Touch | Cue::Cut | Cue::Crush | Cue::Finish) {
            lines.push("Crushes, holds and holy water do not count.".into());
        }
        lines.push("Once per fight. One trigger per wearer each round.".into());
        lines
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
            Gift::Step => "Skip the next multiple action penalty",
            Gift::Knell => "Party gets +3d on its next Shambling Hordes",
            Gift::Duelist => "Second attack, then -2 initiative next round",
            Gift::Hammerfall => "Next hit breaks armour at half the usual cost",
            Gift::Ash => "Vampires and ghouls: next lethal hit aggravated. -2 initiative",
            Gift::Borrow => "Steal 2 initiative from the attacker next round",
            Gift::Vendetta => "Foe's next defence fails. Halves your next move",
            Gift::Gifted => "Ally with least Willpower regains 1",
            Gift::Hound => "Gain 1 success against a wounded foe",
            Gift::Scarlet => "Drain 1 blood from this foe if able",
            g => g.effect(),
        }
    }
}

impl Piece {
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
    from: &'static str,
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
            from: gem.map_or(r.kind(), Item::name),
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
    /// The gem's own effect. Its group is the charge it shares with others.
    fn answer(gem: Item) -> Option<Self> {
        let echo = gem.cut()?.echo;
        let (from, cue, result) = (echo.limit(), echo.cue(), echo.result());
        (echo != Echo::None).then(|| Self {
            name: gem.name(),
            from,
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
            from,
            cue: card.cue,
            result: card.result,
            colour: item.tint(),
            link: false,
            preview: false,
            detail: vec![
                format!("{from}  /  {}", card.cue),
                card.rule.into(),
                card.price.into(),
            ],
        })
    }
    fn previewed(mut self) -> Self {
        self.preview = true;
        self.from = "Preview";
        self.detail
            .insert(0, "Preview only. Fit the gem to activate it.".into());
        self
    }
}
impl Piece {
    /// What this piece can set off, from top to bottom: the rule of a named
    /// relic, its own technique, the link and what each gem adds. The gem in
    /// hand follows as a preview.
    fn trigger_rows(self, trial: Option<Item>) -> Vec<Row> {
        let mut rows = Row::relic(self.item).into_iter().collect::<Vec<_>>();
        for (gem, r) in self.rules() {
            rows.push(Row::rule(gem, r));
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
/// The box of row `k` of `n` and the baselines of its two lines. Six rows have
/// room at full height. More of them close up, so that none slips under the
/// buttons below.
fn place(k: usize, n: usize) -> (Box2, i32, i32) {
    let pitch = (301 / n as i32).min(49);
    let (y, h) = (265 + k as i32 * pitch, pitch - 3);
    let spare = h - 27;
    (
        [418, y, 431, h],
        y + 12 + spare / 3,
        y + h - 3 - spare * 5 / 19,
    )
}

impl Gate {
    pub(super) fn trigger_list(&self, c: &mut Canvas, p: Piece) {
        let rows = p.trigger_rows(self.hud.bench.gem);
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
            let font = if c.width(BODY, row.cue) <= 228 {
                BODY
            } else {
                SMALL
            };
            let room = 404 - c.width(font, row.cue).min(228);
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
                &c.fit(row.cue, font, 228),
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
    use inventory::gems::Echo;

    /// Body armour with these gems that also has a technique of its own.
    fn coat(gems: &[Item]) -> Piece {
        (1..)
            .map(|mark| {
                let mut p = Piece::example(Item::Mail, mark, gems[0]);
                p.slots = 4;
                for (socket, gem) in p.stones.iter_mut().zip(gems) {
                    *socket = Some(*gem);
                }
                p
            })
            .find(|p| p.inscription().is_some())
            .unwrap()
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
                for text in [r.cue, r.result, r.from] {
                    assert!(r.detail.iter().any(|l| l.contains(text)), "{text}");
                }
                assert!(!r.link && !r.preview);
            }
        }
        let rows = coat(&[Item::Sacrament]).trigger_rows(None);
        let mend = rows.iter().find(|r| r.name == "Last sacrament").unwrap();
        assert_eq!(
            (mend.cue, mend.result, mend.from),
            ("Kill", "Heal one level of ordinary wounds", "Recovery")
        );
    }

    /// The game font is not at hand here. Seven pixels for every letter and
    /// space is a cautious guess for the texts of one line.
    #[test]
    fn a_named_relic_opens_the_list_with_its_own_rule() {
        let width = |s: &str| s.chars().count() * 7;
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
        let full = coat(&[Item::Pit, Item::Sacrament, Item::Gale, Item::Hedge]);
        assert!(full.bond().is_some());
        let most = full.trigger_rows(None).len();
        assert_eq!(most, 10);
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
}
