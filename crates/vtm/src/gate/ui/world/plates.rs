//! What stands over the heads: name and health of the one that matters, and in
//! a fight the small signs of all: what they are about to do, whom they are
//! after, and what keeps them from it.
use super::{
    super::{
        look::{Named, Paint, hue::*, sign::Sign, strong},
        screen::turns::sign,
        spot::{Id, Point, Rect, Spot, Spots, Surface, Traits},
        tip::{Row, Tip, Tone},
        view::bits::{Life, who},
    },
    tags::{Boxed, HIGH, What, Wish, sheet},
    *,
};

/// Pieces of a row.
const SIDE: f32 = 20.;
const FACE: f32 = 24.;
const STEP: f32 = 4.;
/// Low enough that it touches the plate it belongs to.
const PLATE: f32 = 41.;

/// Something that hinders somebody, told by its own shape and by a word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Plight {
    pub sign: Sign,
    pub word: &'static str,
    pub text: &'static str,
    /// The picture of the badge on cards and tiles.
    pub icon: &'static str,
    pub lasts: Lasts,
}

impl Gate {
    /// What hinders this one right now, the worst first.
    pub(in crate::gate) fn plights(&self, i: usize) -> Vec<Plight> {
        let c = &self.units[i].condition;
        let held = self.bound(i) || i < self.team() && self.rules_of(i).grip.is_some();
        let howl = self.units[i].kind == Kind::Resident(Resident::Vozhd);
        let ritual = self.units[i].kind == Kind::Resident(Resident::Virstania);
        [
            (
                c.calling.is_some(),
                Sign::Clock,
                if ritual {
                    "Calling a gargoyle"
                } else if howl {
                    "Calling a hellhound"
                } else {
                    "Calling for help"
                },
                if ritual {
                    "Before she acts, wound her from behind or land a wound on her arm or hand."
                } else if howl {
                    "Round two. Hold the Vozhd or lure it over 13 m from the hound."
                } else {
                    "A guard may join on round two. Hold, daze or knock down the caller."
                },
                "",
            ),
            (
                held,
                Sign::Link,
                "Held",
                "In a grapple. It has to break free before it can walk.",
                "brassKnucklesIcon",
            ),
            (
                c.grounded(self.round),
                Sign::Prone,
                "On the ground",
                "Getting up costs the next action.",
                "vigorMortisIcon",
            ),
            (
                c.unbalanced_in(self.round),
                Sign::Tilt,
                "Off balance",
                "+1 difficulty to attack and defend this round.",
                "",
            ),
            (
                self.round > 0 && c.dazed >= self.round,
                Sign::Daze,
                "Dazed",
                "Loses an action and cannot defend.",
                "",
            ),
            (
                c.blinded > 0,
                Sign::Blind,
                "Blinded",
                "2 more dice for attacks against it. Cannot shoot.",
                "FlashIcon",
            ),
            (
                c.crippled > 0,
                Sign::Leg,
                "Limping",
                "+2 difficulty to dodge, kick, sweep and tackle.",
                "quarterstaffIcon",
            ),
        ]
        .into_iter()
        .filter(|p| p.0)
        .map(|(_, sign, word, text, icon)| Plight {
            sign,
            word,
            text,
            icon,
            lasts: match sign {
                Sign::Blind | Sign::Leg => Lasts::Healed,
                _ => Lasts::Unsaid,
            },
        })
        .collect()
    }
    /// Who strikes whom, while the hero is asked how to answer.
    pub(in crate::gate) fn threat(&self) -> Option<(usize, usize)> {
        let who = self.current();
        (self.phase == Phase::React && who != HERO && who < self.units.len()).then_some((who, HERO))
    }
    /// The member a foe is after.
    pub(in crate::gate) fn after_whom(&self, i: usize) -> Option<usize> {
        if i < self.team() || self.units[i].acted {
            return None;
        }
        let hero = self.duty(i)?.hero?;
        self.units[..self.team()]
            .iter()
            .position(|u| u.alive() && u.person == Some(hero))
    }
}

/// Name and health, or only the name.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Head {
    None,
    Name,
    Plate,
}
pub(super) struct Figure {
    pub i: usize,
    head: Head,
    name: String,
    under: String,
    life: f32,
    loss: f32,
    intent: Option<(Sign, u32)>,
    prey: Option<usize>,
    /// Which moves of the turn that is put together go to this one.
    chosen: Vec<u8>,
    plights: Vec<Plight>,
    note: Option<(String, u32)>,
    /// The key for attacks is held and this one can be attacked.
    fair: bool,
    hot: bool,
}
impl Figure {
    fn tone(&self, g: &Gate) -> Tone {
        if self.i < g.team() {
            Tone::Friend
        } else {
            Tone::Foe
        }
    }
    /// Its lowest part is a box with a point, no plate.
    pub(super) fn boxed(&self, p: &Paint<'_, '_>) -> bool {
        self.head == Head::Name || self.row(p) > 0.
    }
    /// How wide the row of signs is. Zero: there is none.
    fn row(&self, p: &Paint<'_, '_>) -> f32 {
        let mut all = 0.;
        let mut add = |w: f32| all += w + STEP;
        self.chosen.iter().for_each(|_| add(SIDE));
        if self.fair {
            add(SIDE);
        }
        if self.intent.is_some() {
            add(SIDE);
        }
        if self.prey.is_some() {
            add(FACE);
        }
        self.plights.iter().for_each(|_| add(SIDE));
        if let Some((text, ink)) = &self.note {
            add(p.wide(text, strong(15., *ink)) + 2.);
        }
        if all > 0. { all + 6. } else { 0. }
    }
    fn size(&self, p: &Paint<'_, '_>, tone: Tone) -> [f32; 2] {
        let row = self.row(p);
        let line = 24. * p.c.text_size().max(1.);
        let (wide, high) = match self.head {
            Head::None => (0., 0.),
            Head::Name => (p.wide(&self.name, strong(16., tone.color())) + 22., HIGH),
            Head::Plate => {
                let long = p.wide(&self.name, strong(16., tone.color()));
                let under = p.wide(&self.under, super::super::look::plain(15., LABEL));
                let more = if self.under.is_empty() { 0. } else { line - 3. };
                (
                    (long.max(under) + 26.).clamp(120., 300.).ceil(),
                    PLATE - 24. + line + more,
                )
            }
        };
        [wide.max(row), high + if row > 0. { HIGH } else { 0. }]
    }
    /// Draws it and gives back the row of signs.
    pub(super) fn draw(
        &self,
        g: &Gate,
        p: &mut Paint<'_, '_>,
        r: Rect,
        head: Point,
    ) -> Option<Rect> {
        let [x, y, w, h] = r;
        let row = self.row(p);
        let middle = x + w / 2.;
        let tone = self.tone(g);
        let line = match (self.hot, tone) {
            (true, _) => IVORY,
            (_, Tone::Foe) => 0xffa02a42,
            _ => 0xff7f8fae,
        };
        let high = if row > 0. { h - HIGH } else { h };
        let below = (row > 0.).then_some([middle - row / 2., y + h - HIGH, row, HIGH]);
        if let Some(r) = below {
            sheet(p, r, head, line);
            self.signs(g, p, r);
        }
        match self.head {
            Head::None => {}
            Head::Name => {
                let r = [x, y, w, high];
                sheet(p, r, if row > 0. { [middle, y] } else { head }, line);
                p.say(r, &self.name, strong(16., tone.color()).center());
            }
            Head::Plate => {
                let who = Named {
                    name: &self.name,
                    under: &self.under,
                    tone,
                    health: Some(self.life),
                    loss: self.loss,
                };
                p.name_plate([middle, y + high], &who, 1.);
            }
        }
        below
    }
    fn signs(&self, g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
        let mut at = x + 5.;
        let mut next = |w: f32| {
            let r = [at, y + (h - w) / 2., w, w];
            at += w + STEP;
            r
        };
        for n in &self.chosen {
            let r = next(SIDE);
            p.fill(r, 0xff8a1a33);
            p.border(r, IVORY);
            p.say(r, &n.to_string(), strong(15., IVORY).center());
        }
        if self.fair {
            p.c.sign(Sign::Blade, next(SIDE), RED);
        }
        if let Some((sign, ink)) = self.intent {
            p.c.sign(sign, next(SIDE), ink);
        }
        if let Some(u) = self.prey.and_then(|t| g.units.get(t)) {
            let r = next(FACE);
            p.fill(r, 0xff12141b);
            let face = r.map(|v| v.round() as i32);
            if !p.c.bust(u.portrait(), face, false) {
                p.c.sign(Sign::Person, r, SILVER);
            }
            p.border(r, 0xff7f8fae);
        }
        for t in &self.plights {
            p.c.sign(t.sign, next(SIDE), AMBER);
        }
        if let Some((text, ink)) = &self.note {
            p.say([at, y, x + w - 4. - at, h], text, strong(15., *ink));
        }
    }
}

/// Everybody over whose head something has to be said.
pub(super) fn figures(g: &Gate, p: &Paint<'_, '_>) -> Vec<Boxed> {
    let aim = g.hud.world.aim.as_deref();
    let hot = aim.and_then(|a| match a.on {
        Target::Foe(i) | Target::Friend(i) => Some(i),
        _ => None,
    });
    let marked = g.marked_foe();
    let mut all = Vec::new();
    for (i, u) in g.units.iter().enumerate() {
        let own = i < g.team();
        let seen = own || g.hud.views.visible.get(i) == Some(&true) && !u.unseen();
        if !u.alive() || !seen || g.left_outside(i) {
            continue;
        }
        let mut top = u.at;
        top[2] += u.kind.height();
        let Some(head) = g.head_on_screen(p, top, u.at) else {
            continue;
        };
        let hot = hot == Some(i);
        // Whoever strikes the hero has to be seen while he answers.
        let strikes = g.phase == Phase::React && g.current() == i;
        let shown = hot && i != HERO || marked == Some(i) || strikes;
        let f = figure_of(g, i, aim.filter(|_| hot), shown, hot);
        let size = f.size(p, f.tone(g));
        if size[1] > 0. {
            all.push(Boxed {
                rank: match (hot, marked == Some(i)) {
                    (true, _) => 0,
                    (_, true) => 1,
                    _ if own => 4,
                    _ => 3,
                },
                wish: Wish {
                    head,
                    size,
                    must: marked == Some(i) && g.phase != Phase::Explore,
                },
                // Only names that were asked for catch the pointer. A plate would
                // take the place of the figures behind it.
                does: g.names_on().then_some(()).and_then(|()| press(g, i)),
                what: What::Figure(Box::new(f)),
            });
        }
        if let Some(said) = said(g, p, i, head) {
            all.push(said);
        }
    }
    all
}

/// What a press on a figure means.
pub(super) fn press(g: &Gate, i: usize) -> Option<Action> {
    match g.units[i].person {
        Some(person) if i < g.team() => (i != HERO).then_some(Action::Focus(person)),
        _ => Some(Action::Target(i)),
    }
}

fn figure_of(g: &Gate, i: usize, aim: Option<&Aim>, shown: bool, hot: bool) -> Figure {
    let u = &g.units[i];
    let life = Life::of(u);
    let own = i < g.team();
    let part = |n: u8| f32::from(n) / f32::from(life.most.max(1));
    let name = match g.same_name(i) {
        Some(n) => format!("{} {n}", u.name()),
        None => u.name().into(),
    };
    let fight = g.phase != Phase::Explore;
    let plights = if fight { g.plights(i) } else { Vec::new() };
    let words: Vec<_> = plights.iter().map(|p| p.word.to_lowercase()).collect();
    let mut under = words.join(", ");
    if let Some(c) = under.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    let note = if own && g.hunted(i) {
        Some(("In danger".into(), RED))
    } else if u.condition.earth > 0 {
        Some((format!("Earth {}", u.condition.earth), 0xffcfbaff))
    } else {
        None
    };
    Figure {
        i,
        head: match () {
            () if shown => Head::Plate,
            () if g.names_on() && i != HERO => Head::Name,
            () => Head::None,
        },
        name,
        under: if shown { under } else { String::new() },
        life: part(life.left),
        // What a usual hit takes away.
        loss: aim
            .and_then(|a| a.harm)
            .map_or(0., |h| part(h.usual.min(life.left))),
        intent: g.stance(i).map(|s| (sign(s), s.colour())),
        prey: g.after_whom(i),
        chosen: (g.hud.world.chain.as_ref()).map_or(Vec::new(), |c| c.numbers(i)),
        plights,
        note,
        fair: !own && g.keys.ctrl() && matches!(g.phase, Phase::Explore | Phase::Player),
        hot,
    }
}

/// What the leader calls out, until its own turn has passed.
fn said(g: &Gate, p: &Paint<'_, '_>, i: usize, head: Point) -> Option<Boxed> {
    let (_, line) = g.order_given().filter(|o| o.0 == i)?;
    if g.units[i].acted {
        return None;
    }
    let line = format!("\"{line}\"");
    let wide = p.wide(&line, super::super::look::lean(17., IVORY)) + 22.;
    Some(Boxed {
        rank: 2,
        wish: Wish {
            head,
            size: [wide.min(420.), 30.],
            must: false,
        },
        does: None,
        what: What::Said(line),
    })
}

/// Puts the spots with the tooltips over the rows. A press still means the
/// figure. `rows` are real pixels.
pub(in crate::gate) fn cover(g: &Gate, spots: &mut Spots, rows: &[(Rect, usize)]) {
    for &(rect, i) in rows {
        spots.list.push(Spot {
            rect,
            id: Id::Act(press(g, i).unwrap_or(Action::Target(i))),
            act: None,
            traits: Traits::TIP | Traits::MENU,
            wheel: None,
            off: None,
            on: Surface::World,
            key: None,
        });
    }
}

/// Whose signs a spot in the world belongs to.
pub(in crate::gate) fn figure(g: &Gate, id: Id) -> Option<usize> {
    match id {
        Id::Act(Action::Target(i)) => Some(i),
        Id::Act(Action::Focus(p)) => g.campaign.party.index(p),
        _ => None,
    }
}

/// What the signs over a head mean, in words.
pub(in crate::gate) fn tip(g: &Gate, i: usize) -> Option<Tip> {
    let u = g.units.get(i).filter(|u| u.alive())?;
    let own = i < g.team();
    let mut rows = Vec::new();
    rows.extend(super::super::view::turns::plan(g, i, g.stance(i)).map(Row::Text));
    if let Some(t) = g.after_whom(i) {
        rows.push(Row::Key("After".into(), g.units[t].name().into()));
    }
    for p in g.plights(i) {
        rows.push(Row::Text(format!("{}. {}", p.word, p.lasts.after(p.text))));
    }
    let tone = if own { Tone::Friend } else { Tone::Foe };
    (!rows.is_empty()).then(|| Tip {
        rows,
        ..who(u.name().into(), tone, "")
    })
}
