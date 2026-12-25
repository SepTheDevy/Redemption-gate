//! Keep a live card independent of the frame that drew its source control.
use super::*;

const GRACE_MS: u32 = 1000;
#[derive(Clone, Copy, PartialEq)]
struct Scope {
    panel: Panel,
    size: Box2,
    shop: bool,
    split: bool,
    item: Option<Item>,
}

pub(in crate::gate) struct Hover {
    scope: Scope,
    action: Action,
    tip: Tooltip,
    expanded: Option<Tooltip>,
    entered: bool,
    pub frame: TipFrame,
    remaining: u32,
}

impl Hover {
    pub fn elapse(&mut self, dt: u32) {
        self.remaining = self.remaining.saturating_sub(dt);
    }
    fn enter(&mut self) {
        self.entered = true;
        if let Some(full) = self.expanded.take() {
            self.tip = full;
        }
        self.remaining = GRACE_MS;
    }

    // The thin gutter between a history row and its card can itself be
    // part of another row. Do not select that row on the way across.
    fn in_gap(&self, p: Point) -> bool {
        let [l, t, w, h] = self.tip.source;
        let [x, y, a, b] = self.frame.rect;
        let (cx, cy) = p;
        let between = |u: i32, v: i32, n: i32| (0..=18).contains(&(v - u)) && (u..v).contains(&n);
        ((l..l + w).contains(&cx)
            && (x..x + a).contains(&cx)
            && (between(t + h, y, cy) || between(y + b, t, cy)))
            || ((t..t + h).contains(&cy)
                && (y..y + b).contains(&cy)
                && (between(l + w, x, cx) || between(x + a, l, cx)))
    }
}

impl Hud {
    pub fn clear_hover(&mut self) {
        self.hover = None;
        self.last_tip = None;
    }
    // Only fixed HUD controls reserve a card here. A world label that
    // moves away from its own tooltip would flicker under the pointer.
    pub fn power_card(&self) -> Option<Box2> {
        self.hover
            .as_ref()
            .filter(|h| matches!(h.action, Action::Blood(_)))
            .map(|h| h.frame.rect)
    }
    pub fn over_card(&self, p: Point) -> bool {
        self.hover.as_ref().is_some_and(|h| inside(h.frame.rect, p))
    }
    pub fn over_pin(&self, p: Point) -> bool {
        self.pinned.is_some() && inside(self.pinned_frame.rect, p)
    }
    pub fn card_input(&mut self, p: Point, kind: MouseEventKind) -> bool {
        if self.over_card(p) {
            if let Some(card) = self.hover.as_mut() {
                card.enter();
                if let MouseEventKind::Wheel(v) = kind {
                    card.frame.scroll(v);
                }
            }
            return true;
        }
        if self.over_pin(p)
            && let MouseEventKind::Wheel(v) = kind
        {
            self.pinned_frame.scroll(v);
            return true;
        }
        if matches!(
            kind,
            MouseEventKind::Button(_, true) | MouseEventKind::Wheel(_)
        ) {
            self.clear_hover();
        }
        false
    }
}

impl Gate {
    fn prepare_card(
        &self,
        action: Action,
        mut tip: Tooltip,
        more: bool,
        overflow: Option<&str>,
    ) -> Tooltip {
        if let Some(peek) = &mut tip.peek {
            if more {
                peek.expand();
            }
        } else {
            self.finish_tip(action, &mut tip, more);
            if let Some(text) = overflow
                && !tip.title.contains(text)
                && !tip.lines.iter().any(|s| s.contains(text))
            {
                tip.lines.insert(0, text.to_owned());
            }
        }
        tip
    }

    pub(super) fn paint_tooltips(&mut self, c: &mut Canvas) {
        let scope = Scope {
            panel: self.panel,
            size: c.whole(),
            shop: self.story.shop.is_some(),
            split: self.hud.split.is_some(),
            item: self.hud.details,
        };
        let pinned = self.hud.pinned.as_ref().filter(|_| !scope.shop).map(|t| {
            let key = self.keys.name(Bind::Examine);
            c.draw_tip(t, &mut self.hud.pinned_frame, Some(&key), None, None);
            let r = self.hud.pinned_frame.rect;
            c.zone(r, Action::Cancel);
            r
        });
        if self.hud.moving.is_some()
            || self.hud.resize.is_some()
            || self.hud.drag.is_some()
            || self.hud.spinning
            || pinned.is_some_and(|r| inside(r, c.cursor))
        {
            self.hud.clear_hover();
            return;
        }
        let mut current = self.hud.hover.take().filter(|h| h.scope == scope);
        let on_card = current
            .as_ref()
            .is_some_and(|h| inside(h.frame.rect, c.cursor));
        self.hud.last_tip = None;
        if let Some(h) = current.as_mut().filter(|_| on_card) {
            h.enter();
            self.hud.last_tip = Some((Action::Block, h.tip.clone()));
        } else if !current.as_ref().is_some_and(|h| h.in_gap(c.cursor)) {
            let source = c.tip.take().or_else(|| {
                c.overflow.as_ref().map(|(r, text)| Tooltip {
                    source: *r,
                    title: "Details".into(),
                    lines: vec![text.clone()],
                    badge: None,
                    accent: AMBER,
                    more: None,
                    peek: None,
                })
            });
            if let Some(raw) = source {
                let action = c.action().unwrap_or(Action::Block);
                let overflow = c.overflow.as_ref().map(|(_, text)| text.as_str());
                let prior = current.filter(|h| {
                    h.action == action
                        && h.tip.source == raw.source
                        && h.tip.title == raw.title
                        && match (&h.tip.peek, &raw.peek) {
                            (Some(a), Some(b)) => a.same_focus(b),
                            (None, None) => true,
                            _ => false,
                        }
                });
                let entered = prior.as_ref().is_some_and(|h| h.entered);
                let more = self.hud.labels || entered;
                let expanded =
                    (!more).then(|| self.prepare_card(action, raw.clone(), true, overflow));
                let tip = self.prepare_card(action, raw, more, overflow);
                self.hud.last_tip = Some((action, tip.clone()));
                let mut frame = prior.map(|h| h.frame).unwrap_or_default();
                // A card above a lower portrait covers the portrait above it.
                // Keep both the portraits and their order buttons clickable.
                let [sx, sy, sw, sh] = tip.source;
                if self.panel == Panel::World
                    && self.team() > 1
                    && sx < 160
                    && matches!(
                        action,
                        Action::Focus(_)
                            | Action::Link(_)
                            | Action::Regroup
                            | Action::Group
                            | Action::Open(Panel::Inventory)
                            | Action::Tab(bar::POWERS)
                    )
                {
                    frame.dock = Some([
                        (sx + sw + 8).max(if sy < 212 { 164 } else { 114 }),
                        sy.min(sy + sh - 28),
                        276,
                        95,
                    ]);
                }
                // Reserve the paper doll for comparison. A card following the
                // cursor in a full pack otherwise intercepts the next item or
                // page click even after the player changes rows.
                if self.panel == Panel::Inventory
                    && scope.item.is_none()
                    && !scope.shop
                    && !scope.split
                    && pinned.is_none()
                    && matches!(action, Action::Item(_) | Action::Slot(_))
                {
                    let (dx, dy) = self.layout().center();
                    frame.dock = Some([dx + 330, dy + 151, 262, 356]);
                }
                // A map marker can be only a few pixels from the next one.
                // Keep the entire chart free for the next destination.
                if self.panel == Panel::Map && matches!(action, Action::Site(_)) {
                    let (dx, dy) = self.layout().center();
                    frame.dock = Some(if self.campaign.city() {
                        // The right side in town is a clickable list of exits.
                        [dx + 807, dy + 114, 365, 88]
                    } else {
                        [dx + 807, dy + 398, 365, 136]
                    });
                }
                current = Some(Hover {
                    entered,
                    scope,
                    action,
                    tip,
                    expanded,
                    frame,
                    remaining: GRACE_MS,
                });
            }
        }
        if let Some(mut h) = current.filter(|h| h.remaining > 0) {
            let tray = match self.panel {
                Panel::World | Panel::Targeting(..) | Panel::Planner | Panel::Maneuvers(_)
                    if !scope.shop =>
                {
                    // The action strip (including Break free) lives above
                    // the tray, including on a follow-up or defense. A lingering
                    // card from the previous action must never cover its button.
                    let reserve = if self.panel == Panel::World {
                        // Keep the reason for a failed cast readable above the action strip.
                        if matches!(h.action, Action::Blood(_)) {
                            61
                        } else {
                            34
                        }
                    } else {
                        0
                    };
                    Some(self.dock_top() + self.layout().dy - reserve)
                }
                _ => None,
            };
            c.draw_tip(&h.tip, &mut h.frame, None, tray, pinned);
            self.hud.hover = Some(h);
        }
    }
}
