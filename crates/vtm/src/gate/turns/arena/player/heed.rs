//! What a player makes of a boss's rule: rings to break, marked ground to
//! leave and a guard to walk around.
use super::*;
use boss::Omen;

impl Mind<'_> {
    fn knows(&self) -> bool {
        self.chance(Ask::Heed, self.t.heeds)
    }

    /// Ground that a boss is about to strike.
    pub(super) fn marked(&self, p: Pos) -> bool {
        self.knows() && self.g.omens().any(|(_, o)| o.covers(p))
    }

    /// No blow of this hero can count against that boss right now.
    pub(super) fn useless(&self, i: usize) -> bool {
        self.knows() && self.g.shut_out(HERO, i)
    }

    /// With their last master gone, the risen dead crumble too.
    pub(super) fn bound_dead(&self, i: usize) -> f32 {
        match self.g.binds(i) {
            0 => 0.,
            n if self.knows() => (0.3 * n as f32).min(1.2),
            _ => 0.,
        }
    }

    /// The usual blow, or the one that gets past a boss's guard.
    pub(super) fn plain(&self, i: usize) -> Attack {
        let (g, k) = (self.g, self.g.primary());
        let better = g.past_guard(HERO, i, k) < g.past_guard(HERO, i, Attack::Head);
        if better && g.possible(Attack::Head, i) && self.knows() {
            Attack::Head
        } else {
            k
        }
    }

    pub(super) fn heed(&self) -> Option<Input> {
        let g = self.g;
        if !g.movable() || g.remaining < 0.5 * METRE || self.me.walks >= turn::WALKS {
            return None;
        }
        self.ring()
            .or_else(|| self.leave())
            .or_else(|| self.behind())
    }

    pub(super) fn walk_length(&self, to: Pos) -> Option<f32> {
        let (g, at) = (self.g, self.g.hero().at);
        let tree = self.paths.get_or_init(|| g.map.tree(at));
        let route = g.map.route(tree, at, to)?;
        // The ground preview shortens the route at a held doorway. If
        // already there, choose another action instead of clicking a ward
        // behind the blocker and forcing the test driver to rescue the turn.
        if let Some((_, short)) = g.barred(at, &route, Goal::Ground)
            && short.last().is_none_or(|&b| distance(at, b) < 0.25)
        {
            return None;
        }
        Some(nav::length(at, &route))
    }

    /// The nearest ring of a boss who hides behind them.
    fn ring(&self) -> Option<Input> {
        if !self.knows() {
            return None;
        }
        let g = self.g;
        g.units[g.team()..]
            .iter()
            .filter(|u| u.alive() && u.engaged)
            .flat_map(|u| u.condition.boss.wards.iter())
            .filter(|w| !self.marked(**w))
            .filter_map(|&w| Some((self.walk_length(w)?, w)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|r| Input::Walk(r.1))
    }

    /// Out of the marked ground by the shortest way, best with the foe still
    /// in reach. A killing word is better answered with a blow.
    fn leave(&self) -> Option<Input> {
        let g = self.g;
        let at = g.hero().at;
        if !self.marked(at) {
            return None;
        }
        let k = g.primary();
        let handy = |i: usize| {
            self.in_reach(i, k)
                || self
                    .path(i)
                    .is_some_and(|d| d - g.reach(HERO) <= g.remaining)
        };
        if !self.badly_hurt()
            && g.omens()
                .any(|(i, o)| o.omen == Omen::Word && o.covers(at) && handy(i))
        {
            return None;
        }
        let foe = self.mark().map(|i| g.units[i].at);
        (0..60u8)
            .filter_map(|n| {
                let turn = f32::from(n % 12) * std::f32::consts::TAU / 12.;
                let far = (1.2 * f32::from(n / 12) + 1.2) * METRE;
                let p = [at[0] + far * turn.cos(), at[1] + far * turn.sin(), at[2]];
                let p = g.map.locate(p).1;
                if g.omens().any(|(_, o)| o.covers(p)) {
                    return None;
                }
                let walk = self.walk_length(p).filter(|&w| w <= g.remaining)?;
                let off = foe.is_none_or(|f| distance(p, f) > g.reach(HERO));
                Some((off, walk, p))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|best| Input::Walk(best.2))
    }

    /// Around a boss whose guard only covers the front.
    fn behind(&self) -> Option<Input> {
        let g = self.g;
        let i = self.mark()?;
        if !g.fronted(HERO, i) || g.primary().ranged() || !self.knows() {
            return None;
        }
        let u = &g.units[i];
        let [x, y] = u.condition.facing;
        let reach = 0.85 * g.reach(HERO);
        [180f32, 140., -140., 100., -100.]
            .into_iter()
            .filter_map(|way| {
                let (s, c) = way.to_radians().sin_cos();
                let p = [
                    u.at[0] + (x * c - y * s) * reach,
                    u.at[1] + (x * s + y * c) * reach,
                    u.at[2],
                ];
                let p = g.map.locate(p).1;
                let open = u.condition.flank(p, u.at) > 0
                    && distance(p, u.at) <= g.reach(HERO)
                    && !self.marked(p);
                let walk = self.walk_length(p).filter(|w| open && *w <= g.remaining)?;
                Some((walk, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|best| Input::Walk(best.1))
    }
}
