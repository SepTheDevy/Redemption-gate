//! The window of the item card: the picture with its great numbers on top, the
//! properties, curse, powers and sockets in a part that scrolls.
use super::{
    card::{Card, Shown, Socket, Trait},
    deeds::TAKE_OUT,
    item_tip::compare,
    *,
};
use crate::gate::ui::{
    carry::{Load, Verdict},
    look::{
        BAR, Button, Foot, Head, Item as Look, Paint, Size, blend, hue::*, inner, lean, plain,
        sign::Sign, strong, stud::Stud, top,
    },
    spot::{Button as Press, List as Rows, Rect, Track, Traits},
    tip::Row,
};

const PICTURE: f32 = 128.;
const HEADING: f32 = 28.;
/// The row of a property and of a socket.
const TRAIT: f32 = 50.;
const SOCKET: f32 = 78.;
const STONE: f32 = 62.;
const LINE: f32 = 26.;
/// Width of the five ranks of a property.
const RANKS: f32 = 96.;

/// One piece of the part that scrolls.
enum Block<'s> {
    Gap(f32),
    Heading(&'static str),
    Trait(&'s Trait),
    Words(&'s str, u32),
    Power(&'s str, &'s str),
    Socket(u16, &'s Socket),
    Change(&'s Row),
}
/// Parts below one heading, and nothing at all without any.
fn group<'s>(out: &mut Vec<Block<'s>>, name: &'static str, all: Vec<Block<'s>>) {
    if !all.is_empty() {
        out.push(Block::Heading(name));
        out.extend(all);
        out.push(Block::Gap(16.));
    }
}
fn power((name, does): &(String, String)) -> Block<'_> {
    Block::Power(name, does)
}
impl Shown {
    /// The height of a window of this width that holds it all. Letters are not
    /// measured here, so a line counts as a little shorter than it is.
    pub(super) fn height(&self, wide: f32) -> f32 {
        let lines = |s: &str, most: f32| {
            let each = ((wide - 42.) / 8.6).max(1.);
            (s.chars().count() as f32 / each).ceil().min(most) * 24.
        };
        let block = |b: Block| match b {
            Block::Gap(h) => h,
            Block::Heading(_) => HEADING + 4.,
            Block::Trait(_) => TRAIT,
            Block::Words(s, _) => lines(s, 4.) + 12.,
            Block::Power(name, does) => lines(name, 2.) + lines(does, 6.) + 14.,
            Block::Socket(..) => SOCKET,
            Block::Change(_) => LINE,
        };
        let text = |s: &str| if s.is_empty() { 0. } else { lines(s, 4.) + 10. };
        let parts: f32 = self.blocks().into_iter().map(block).sum();
        // The bars, the margins and the picture stand around it.
        130. + PICTURE + 14. + text(&self.does) + text(self.lore) + parts
    }
    /// Everything below the description, in the order of the card.
    fn blocks(&self) -> Vec<Block<'_>> {
        let out = &mut Vec::new();
        if let Some(roll) = &self.roll {
            out.push(Block::Words(roll, IVORY));
            out.push(Block::Gap(8.));
        }
        let changes = self.changes.iter().map(Block::Change);
        group(
            out,
            if self.removing {
                "If removed"
            } else {
                "If equipped"
            },
            changes.collect(),
        );
        let mut own = Vec::new();
        if !self.traits.is_empty() {
            own.extend(self.idle.map(|why| Block::Words(why, AMBER)));
            if let Some(attack) = &self.attack {
                own.push(Block::Words(attack, IVORY));
            }
            own.extend(self.traits.iter().map(Block::Trait));
            own.push(Block::Words(kinds::LIMITS, LABEL));
            if self.traits.iter().any(|t| t.rank < 5) {
                own.push(Block::Words("Matching dots add across active items. Five dots give one bonus every round the condition holds.", LABEL));
            }
        }
        group(out, "Properties", own);
        group(out, "Curse", self.curse.iter().map(power).collect());
        group(out, "Powers", self.powers.iter().map(power).collect());
        let mut sockets: Vec<Block> = Vec::new();
        for (n, s) in (0..).zip(&self.sockets) {
            sockets.push(Block::Socket(n, s));
            sockets.extend(s.trigger.iter().map(power));
        }
        sockets.extend(self.links.iter().map(|l| Block::Words(l, MINT)));
        group(out, "Sockets", sockets);
        group(
            out,
            "Gem sets",
            self.sets.iter().map(|s| Block::Words(s, IVORY)).collect(),
        );
        out.pop();
        std::mem::take(out)
    }
}

/// The jewel in the hand and what it would change.
struct Stone {
    gem: Item,
    does: String,
    change: Option<Row>,
}

impl Gate {
    /// The open item card. Draws nothing while it is closed.
    pub(in crate::gate) fn items_card(&self, p: &mut Paint<'_, '_>) {
        let Some(card) = &self.items.card else { return };
        let s = &card.shown;
        let right = match s.price {
            Some(n) => format!("{}, worth {n}", s.weight),
            None => s.weight.clone(),
        };
        let right = match &s.origin {
            Some(origin) => format!("{origin} · {right}"),
            None => right,
        };
        let head = Head {
            title: &s.name,
            sub: &s.kind,
            foot: Foot {
                keys: &[("T", "Close")],
                right: &right,
            },
            ..Head::default()
        };
        p.window(Win::Examine, &head, |p, body| {
            let ([x, y, w, _], mut rest) = top(body, PICTURE + 14.);
            let look = Look::new(s.icon, s.tone);
            p.thing([x, y, PICTURE, PICTURE], &look, Default::default());
            self.card_head(p, [x + PICTURE + 22., y, w - PICTURE - 22., PICTURE], s);
            for (text, ink) in [
                (s.does.as_str(), plain(16., LABEL)),
                (s.lore, lean(16., 0xffb7b4c3)),
            ] {
                let high = p.lines([rest[0], rest[1], rest[2]], text, 4, ink);
                let used = if high > 0. { high + 10. } else { 0. };
                rest = top(rest, used).1;
            }
            self.card_parts(p, rest, card);
        });
    }
    /// In whose hands it is, and the great numbers in equal columns.
    fn card_head(&self, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, s: &Shown) {
        let mut left = x;
        if let Some(who) = s.owner {
            self.small_face(p, [x, y + 1., 26., 26.], who);
            left += 34.;
        }
        p.say([left, y, x + w - left, 28.], &s.place, strong(16., IVORY));
        if s.big.is_empty() {
            return;
        }
        p.hair_line(x, y + 41., w);
        p.hair_line(x, y + h - 1., w);
        let wide = w / s.big.len() as f32;
        for (n, (value, label)) in s.big.iter().enumerate() {
            let at = x + n as f32 * wide;
            let room = [at + 3., y + 47., wide - 6., 42.];
            p.say(room, value, strong(34., IVORY).center());
            let under = [at + 3., y + 90., wide - 6., 24.];
            p.say(under, label, plain(16., LABEL).center());
        }
    }
    fn card_parts(&self, p: &mut Paint<'_, '_>, r: Rect, card: &Card) {
        let blocks = card.shown.blocks();
        let stone = self.stone_in_hand(p.ui, card);
        // The bar stands in the margin of the window.
        let w = r[2] - if r[3] > 0. { 4. } else { 0. };
        let full: f32 = blocks.iter().map(|b| tall(p, b, w)).sum();
        let room = if full > r[3] + 0.5 {
            r[2] + BAR - 4.
        } else {
            r[2]
        };
        let track = Track::Page(Win::Examine);
        p.scroll(
            track,
            [r[0], r[1], room, r[3]],
            full,
            |p, at, [from, to]| {
                let mut y = at[1];
                for b in &blocks {
                    let high = tall(p, b, w);
                    if y < to && y + high > from {
                        self.block(p, [at[0], y, w, high], b, card, stone.as_ref());
                    }
                    y += high;
                }
            },
        );
    }
    fn stone_in_hand(&self, ui: &Ui, card: &Card) -> Option<Stone> {
        let carry = ui.carry.as_ref()?;
        let (Load::Items(_), &[spot::Key::Kind(gem)]) = (carry.load, &ui.picked.keys[..]) else {
            return None;
        };
        let (_, mark) = card.piece().filter(|_| gem.is_stone())?;
        let family = gem.cut().map_or("Gem", |c| c.family.name());
        let f = self.items.fitting.as_ref()?;
        let tried = f.with_gem(self, mark, gem);
        let tried = tried.map(|t| super::item_tip::levelled(self, f, t));
        let change = tried.and_then(|t| t.changes().next().map(compare));
        Some(Stone {
            gem,
            does: format!("{family}. {}", gem.note()),
            change,
        })
    }
    fn block(
        &self,
        p: &mut Paint<'_, '_>,
        r: Rect,
        b: &Block<'_>,
        card: &Card,
        stone: Option<&Stone>,
    ) {
        let [x, y, w, h] = r;
        match b {
            Block::Gap(_) => {}
            Block::Heading(name) => p.heading([x, y, w, HEADING], name),
            Block::Trait(t) => {
                use vtm_game::rpg::dark_ages::Contribution::*;
                for n in 0..5 {
                    let stud = if n < t.rank {
                        Stud::Action
                    } else {
                        Stud::Hollow
                    };
                    let at = [x + f32::from(n) * 15., y + h / 2. - 7., 14., 14.];
                    p.c.stud(stud, at);
                }
                let left = x + RANKS + 2.;
                let long = w - RANKS - 4.;
                let gain = format!("{} {}", t.name, t.gain);
                let ink = match t.contribution {
                    Some(Counts) | None => IVORY,
                    _ => LABEL,
                };
                p.say([left, y + 2., long, 23.], &gain, strong(17., ink));
                p.say([left, y + 24., long, 22.], t.often, plain(15., LABEL));
                if let Some(effect) = t.contribution {
                    let (note, tint) = match effect {
                        Counts => ("Counts on this roll", MINT),
                        AtLimit => ("Already at +2", AMBER),
                        OffRound => ("Off this round", LABEL),
                        Condition => ("Condition unmet", LABEL),
                    };
                    p.say([left, y + 24., long, 22.], note, plain(15., tint).right());
                }
                p.fill([x, y + h - 1., w, 1.], 0x6057546a);
            }
            Block::Words(text, tint) => {
                p.lines([x, y + 8., w], text, 4, plain(16., *tint));
            }
            Block::Power(name, does) => {
                let ink = strong(16., IVORY);
                let end = p.lines([x, y + 8., w], name, 2, ink);
                p.lines([x, y + 10. + end, w], does, 6, plain(16., SILVER));
            }
            Block::Change(row) => {
                if let Row::Compare {
                    label,
                    now,
                    then,
                    better,
                } = row
                {
                    // The arrow describes an improvement. Make the direction
                    // explicit for rolls where a smaller number is better.
                    let label = match label.as_str() {
                        "Hit difficulty" => "Hit difficulty (lower is better)",
                        "Soak difficulty" => "Soak difficulty (lower is better)",
                        other => other,
                    };
                    p.compare([x, y + 4., w, LINE - 4.], label, now, then, *better);
                }
            }
            Block::Socket(n, socket) => self.socket(p, r, *n, socket, card, stone),
        }
    }
    fn socket(
        &self,
        p: &mut Paint<'_, '_>,
        [x, y, w, h]: Rect,
        n: u16,
        socket: &Socket,
        card: &Card,
        stone: Option<&Stone>,
    ) {
        let id = Id::Row(Rows::Sockets, n.into());
        let own = card.piece().is_some();
        let traits = match own {
            true => Traits::TIP | Traits::TAKES | Traits::MENU,
            false => Traits::TIP,
        };
        p.put([x, y + 4., w, h - 8.], id, traits);
        let hot = p.feel(id).hot;
        let says = p.ui.carry.as_ref().and_then(|c| match c.load {
            Load::Items(g) => self.items_verdict(c.load, &p.ui.picked, id).map(|v| (g, v)),
            _ => None,
        });
        let fits = matches!(says, Some((_, Verdict::Yes(_)))) && socket.gem.is_none();
        let over = p.ui.carry.as_ref().and_then(|c| c.over.as_ref());
        let here = fits && over.is_some_and(|o| o.0 == id);
        let shown = stone.filter(|_| here);
        let gem = shown.map(|s| s.gem).or(socket.gem);
        let middle = [x + STONE / 2. + 2., y + h / 2.];
        let tint = if here || fits {
            MINT
        } else {
            blend(SILVER, IVORY, hot)
        };
        round_place(
            p,
            middle,
            gem,
            if gem.is_some() || fits { tint } else { RIM },
        );
        let left = x + STONE + 18.;
        let mut right = x + w;
        if let Some(Row::Compare {
            label,
            now,
            then,
            better,
        }) = shown.and_then(|s| s.change.as_ref())
        {
            p.compare([right - 190., y, 190., h], label, now, then, *better);
            right -= 204.;
        } else if socket.gem.is_some() && own {
            let why = self.may_rework().err();
            let out = Button::new(Id::Button(Press::Other(TAKE_OUT + n)), "Take out");
            let out = out.size(Size::Middle).off(why.as_deref());
            right = p.button_left_of([right, y + h / 2. - 18.], out) - 14.;
        }
        let (name, does, ink) = match shown {
            Some(s) => (s.gem.name(), s.does.as_str(), MINT),
            None => (
                socket.name.as_str(),
                socket.does.as_str(),
                if socket.gem.is_some() { IVORY } else { LABEL },
            ),
        };
        let quiet = plain(16., LABEL);
        let under = p.tall(does, right - left, quiet).min(2. * p.lead(quiet));
        let from = y + (h - under - 22.) / 2.;
        p.say([left, from, right - left, 22.], name, strong(16., ink));
        p.lines([left, from + 22., right - left], does, 2, quiet);
    }
}
/// A socket: a round place with a jewel in it.
fn round_place(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], gem: Option<Item>, edge: u32) {
    let r = [x - STONE / 2., y - STONE / 2., STONE, STONE];
    let (area, u) = (p.c.area(r), p.c.unit());
    let round = area[3] / 2.;
    let f = p.c.frame();
    f.rounded(area, round, 0xff05040a, 0., 0);
    f.rounded(area, round, 0xff14121b, 2. * u, edge);
    match gem {
        Some(gem) => p.c.icon(gem.icon(), inner(r, 10.), 1.),
        None => p.c.sign(Sign::Gem, inner(r, 20.), 0xff5b5968),
    }
}

/// Height of one block for a width.
fn tall(p: &Paint<'_, '_>, b: &Block<'_>, w: f32) -> f32 {
    let lines = |text: &str, most: f32| {
        let ink = plain(16., SILVER);
        p.tall(text, w, ink).min(most * p.lead(ink))
    };
    match b {
        Block::Gap(h) => *h,
        Block::Heading(_) => HEADING + 4.,
        Block::Trait(_) => TRAIT,
        Block::Words(text, _) => lines(text, 4.) + 12.,
        Block::Power(name, does) => {
            let head = p.tall(name, w, strong(16., IVORY));
            head.min(2. * p.lead(strong(16., IVORY))) + lines(does, 6.) + 14.
        }
        Block::Socket(..) => SOCKET,
        Block::Change(_) => LINE,
    }
}
