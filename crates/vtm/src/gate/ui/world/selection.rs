//! Ctrl and a drag from open ground pick a marching group. A short press
//! still means the ground under it. A press on a figure goes straight to
//! that figure, including Ctrl's forced strike.
use super::*;
use crate::gate::ui::{
    gesture::{Kind as TouchKind, SLOP, Touch},
    look::{Paint, hue, strong},
    spot::{Id, Point, Rect, apart, within},
};

pub(in crate::gate::ui) struct Selection {
    start: Point,
    room: u64,
    lead: Person,
    click: Pointed,
}

fn bounds([x, y]: Point, [a, b]: Point) -> Rect {
    [a.min(x), b.min(y), (a - x).abs(), (b - y).abs()]
}

impl Gate {
    pub(in crate::gate::ui) fn start_selection(&mut self, h: &Handle, t: Touch) -> bool {
        if !matches!(t.kind, TouchKind::Click(_))
            || t.id != Id::World
            || !t.mods.ctrl
            || t.mods.shift
            || t.mods.alt
            || !self.new_screen()
            || self.team() < 2
            || self.panel != Panel::World
            || self.armed.is_some()
            || self.hud.world.power.is_some()
            || self.hud.world.chain.is_some()
            || self.queue.waiting()
            || self.order_block().is_some()
        {
            return false;
        }
        self.hud.world.by_key = None;
        let click = self.pointed(h, self.hud.old_units(t.at));
        if click.on.is_some() {
            return false;
        }
        self.hud.world.follow = None;
        self.hud.world.selection = Some(Selection {
            start: t.at,
            room: self.map.serial,
            lead: self.campaign.party.lead,
            click,
        });
        true
    }

    /// Project the same chest points for both preview and release. Keep
    /// identities, since choosing a new leader changes the unit indices.
    fn in_box(&self, area: Rect) -> Vec<(Person, Point)> {
        let scale = self.layout().scale;
        self.units
            .iter()
            .take(self.team())
            .enumerate()
            .filter_map(|(i, u)| {
                if !u.alive() || self.left_outside(i) {
                    return None;
                }
                let mut at = u.at;
                at[2] += u.kind.height() * 0.5;
                let (x, y) = self.hud.views.spot(at)?;
                let here = [x * scale, y * scale];
                within(area, here).then_some((u.person?, here))
            })
            .collect()
    }

    pub(in crate::gate::ui) fn finish_selection(&mut self, h: &Handle, end: Point) {
        let Some(s) = self.hud.world.selection.take() else {
            return;
        };
        if self.panel != Panel::World
            || s.room != self.map.serial
            || s.lead != self.campaign.party.lead
            || self.order_block().is_some()
            || self.ui.menu.is_some()
            || self.ui.ask.is_some()
        {
            return;
        }
        if apart(s.start, end) <= SLOP * self.ui.unit.scale {
            if self.ui.hit(end).id == Id::World {
                self.press(
                    h,
                    s.click,
                    Held {
                        force: true,
                        ..Held::default()
                    },
                );
                self.hud.world.follow = None;
            }
            return;
        }
        let selected = self.in_box(bounds(s.start, end));
        let Some(&(first, _)) = selected.first() else {
            self.note = "No party member inside the box.".into();
            return;
        };
        if self.stop_player(h) {
            return;
        }
        self.halt_followers(h);
        self.formation_held = true;
        if let Some(i) = self.campaign.party.index(first).filter(|&i| i != HERO) {
            self.hud.anchor.get_or_insert(self.units[HERO].at);
            self.take_control(i);
            self.campaign.one_purse();
        }
        // A lone scout can return to the whole party with one click. A
        // subset detaches everyone outside it, using the existing save flags.
        let party = &mut self.campaign.party;
        party.waiting = selected.len() == 1;
        for m in &mut party.others {
            m.waiting = !party.waiting && !selected.iter().any(|&(p, _)| p == m.person);
        }
        self.note = if party.waiting {
            format!("{} scouts alone.", first.name())
        } else {
            format!("{} leads a group of {}.", first.name(), selected.len())
        };
        self.save(false);
    }
}

/// This layer has no input spots of its own. Real windows and the HUD cover it.
pub(in crate::gate::ui) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let Some(s) = &g.hud.world.selection else {
        return;
    };
    let end = p.ui.gesture.at;
    if apart(s.start, end) <= SLOP * p.ui.unit.scale {
        return;
    }
    let area = bounds(s.start, end);
    let r = p.ui.unit.design_rect(area);
    let members = g.in_box(area);
    let color = if members.is_empty() {
        hue::SILVER
    } else {
        hue::MINT
    };
    p.fill(r, 0x30612132);
    p.around(r, 0., 1., hue::NIGHT);
    p.border(r, color);
    for (name, at) in members {
        let [x, y] = p.ui.unit.design(at);
        let ink = strong(13., hue::IVORY).center().dark();
        let w = p.wide(name.name(), ink) + 18.;
        let tag = [x - w / 2., y - 11., w, 22.];
        p.fill(tag, 0xe1220e19);
        p.border(tag, color);
        p.say(tag, name.name(), ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{party::Partner, ui::gesture::Mods};

    fn party(four: bool) -> (Gate, Handle) {
        let mut c = Campaign::with_wilhem();
        if four {
            c.party.others.extend([Partner::serena(), Partner::erik()]);
        }
        let mut g = Gate::new(0, c, None);
        g.hud.new_screen = true;
        g.map = nav::Map::practice_floor();
        for i in 0..g.team() {
            let sheet = g.campaign.sheet(i);
            let at = [0., (i as f32 - 1.5) * 130., 0.];
            let mut u = Unit::new(10 + i as i32, 54 + i, Kind::Christof, at, 0);
            u.person = Some(sheet.party.lead);
            u.f = Gate::equipped_fighter(&sheet, i as u8);
            g.units.push(u);
        }
        g.display.pixels = (1920, 1080);
        let size = g.layout().size;
        g.hud.views.look_from([-600., 0., 500.], [0., 0., 0.], size);
        (g, Handle(crate::live::Live::new(Default::default())))
    }

    fn begin(g: &mut Gate, h: &Handle, at: Point) -> bool {
        g.start_selection(
            h,
            Touch {
                kind: TouchKind::Click(1),
                id: Id::World,
                at,
                mods: Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            },
        )
    }

    #[test]
    fn a_pair_keeps_its_identities_after_the_first_takes_control() {
        let (mut g, h) = party(true);
        let all = g.in_box([0., 0., 1920., 1080.]);
        assert_eq!(all.len(), 4);
        let [a, y] = all[1].1;
        let b = all[2].1[0];
        let start = [a + 20., y + 20.];
        assert!(begin(&mut g, &h, start));
        g.finish_selection(&h, [b - 20., y - 20.]);
        let party = &g.campaign.party;
        assert_eq!(party.lead, Person::Wilhem);
        assert!(!party.waiting);
        for m in &party.others {
            assert_eq!(m.waiting, m.person != Person::Serena, "{:?}", m.person);
        }
        assert!(g.formation_held);
        assert!(g.walk.is_none());
    }

    #[test]
    fn a_real_campaign_saves_the_new_leader_with_the_shared_purse() {
        let (mut g, h) = party(false);
        g.campaign.bag.add(Item::Silver, 2);
        let saved = g.snapshot();
        assert!(saved.valid());
        let coins = saved.bag.count(Item::Silver) + saved.party.others[0].bag.count(Item::Silver);
        let [x, y] = g.in_box([0., 0., 1920., 1080.])[1].1;
        assert!(begin(&mut g, &h, [x - 30., y - 30.]));
        g.finish_selection(&h, [x + 30., y + 30.]);
        assert_eq!(g.checkpoint.party.lead, Person::Wilhem);
        assert!(g.checkpoint.party.waiting);
        assert_eq!(g.checkpoint.bag.count(Item::Silver), coins);
        assert_eq!(g.checkpoint.party.others[0].bag.count(Item::Silver), 0);
    }

    #[test]
    fn empty_boxes_and_turn_changes_never_move_or_relink_anyone() {
        let (mut g, h) = party(false);
        g.campaign.party.others[0].waiting = true;
        assert!(begin(&mut g, &h, [25., 25.]));
        g.finish_selection(&h, [50., 50.]);
        assert!(g.campaign.party.others[0].waiting);
        assert!(begin(&mut g, &h, [0., 0.]));
        g.phase = Phase::Player;
        g.finish_selection(&h, [1920., 1080.]);
        assert!(g.campaign.party.others[0].waiting);
        assert!(!begin(&mut g, &h, [0., 0.]));
        assert!(g.walk.is_none());
    }
}
