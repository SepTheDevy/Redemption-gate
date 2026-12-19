//! The shipped tables the party rules read: discipline groups and their cost
//! (`game.ndg`), disciplines with `xpc` and stat requirements (`game.ndd`), clans with their groups, weakness bits and
//! per-stat values (`game.ncd`). Names are kept in lower case and looked up without regard to ASCII case.

use std::collections::HashMap;

use vtm_formats::ent::Tables;

use super::cost::{self, StatLimit, stat};

/// One discipline of `game.ndd` as the advancement screen needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct DisciplineInfo {
    pub name: String,
    /// The group name, lower case.
    pub group: String,
    /// `xpc`.
    pub xpc: u32,
    /// The group's `xpCost`; 0 when the group is unknown.
    pub group_cost: u32,
    /// The first discipline of its group in `game.ndd` order.
    pub first_in_group: bool,
    /// Stat requirements (stat, value): a value above 0 is a minimum of the current stat, any other value v′ means
    /// "stat ≤ −v′".
    pub requirements: Vec<(i32, f32)>,
}

/// One clan of `game.ncd`.
#[derive(Clone, Debug, PartialEq)]
pub struct ClanInfo {
    pub name: String,
    /// The clan's three discipline groups (lower case; missing ones left out).
    pub groups: Vec<String>,
    pub advantages: u32,
    pub weaknesses: u32,
    /// Per-stat values in `ACTOR_STAT_*` order; −1 = none.
    pub stats: [f32; stat::COUNT],
}

/// The tables of the party rules.
#[derive(Clone, Debug, Default)]
pub struct PartyData {
    disciplines: Vec<DisciplineInfo>,
    /// The groups in `game.ndg` order (lower case).
    groups: Vec<String>,
    index: HashMap<String, usize>,
    clans: HashMap<String, ClanInfo>,
}

fn lower(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_ascii_lowercase()
}

impl PartyData {
    /// From the start-up tables.
    pub fn from_tables(t: &Tables) -> PartyData {
        let mut d = PartyData::default();
        for g in &t.groups.groups {
            d.add_group(&lower(&g.name));
        }
        for x in &t.disciplines.disciplines {
            let group = lower(&x.group);
            let group_cost = t.groups.get(&x.group).map_or(0, |g| g.xp_cost);
            d.add_discipline(
                &lower(&x.name),
                &group,
                x.xp_cost,
                group_cost,
                x.requirements.iter().map(|r| (r.stat, r.value)).collect(),
            );
        }
        for c in &t.clans.clans {
            d.add_clan(ClanInfo {
                name: lower(&c.name),
                groups: c.groups.iter().flatten().map(|g| lower(g)).collect(),
                advantages: c.advantages,
                weaknesses: c.weaknesses,
                stats: c.stats,
            });
        }
        d
    }

    /// Adds a discipline after the ones already known (`game.ndd` order); the first of its group is marked.
    pub fn add_discipline(
        &mut self,
        name: &str,
        group: &str,
        xpc: u32,
        group_cost: u32,
        requirements: Vec<(i32, f32)>,
    ) {
        let name = name.to_ascii_lowercase();
        let group = group.to_ascii_lowercase();
        let first_in_group = !self.disciplines.iter().any(|x| x.group == group);
        self.index.insert(name.clone(), self.disciplines.len());
        self.disciplines.push(DisciplineInfo {
            name,
            group,
            xpc,
            group_cost,
            first_in_group,
            requirements,
        });
    }

    /// Adds a group after the ones already known (`game.ndg` order).
    pub fn add_group(&mut self, name: &str) {
        let n = name.to_ascii_lowercase();
        if !self.groups.contains(&n) {
            self.groups.push(n);
        }
    }

    /// The groups in `game.ndg` order; groups no `game.ndg` entry was added for follow in the order of their first
    /// discipline.
    pub fn group_order(&self) -> Vec<String> {
        let mut v = self.groups.clone();
        for d in &self.disciplines {
            if !v.contains(&d.group) {
                v.push(d.group.clone());
            }
        }
        v
    }

    pub fn add_clan(&mut self, c: ClanInfo) {
        self.clans.insert(c.name.clone(), c);
    }

    pub fn discipline(&self, name: &str) -> Option<&DisciplineInfo> {
        self.index
            .get(&name.to_ascii_lowercase())
            .map(|&i| &self.disciplines[i])
    }

    /// Every discipline in `game.ndd` order.
    pub fn disciplines(&self) -> &[DisciplineInfo] {
        &self.disciplines
    }

    /// The discipline after `name` in its group (`game.ndd` order), if any.
    pub fn next_in_group(&self, name: &str) -> Option<&DisciplineInfo> {
        let i = *self.index.get(&name.to_ascii_lowercase())?;
        let g = &self.disciplines[i].group;
        self.disciplines[i + 1..].iter().find(|x| &x.group == g)
    }

    pub fn clan(&self, name: &str) -> Option<&ClanInfo> {
        self.clans.get(&name.to_ascii_lowercase())
    }

    /// The limit of raising a stat for a character maximum and a clan.
    pub fn stat_limit(&self, clan: Option<&str>, stat: i32, maximum: f32) -> StatLimit {
        let c = clan.and_then(|n| self.clan(n));
        StatLimit {
            maximum,
            clan_value: c
                .and_then(|c| c.stats.get(stat as usize).copied())
                .unwrap_or(-1.0),
            weaknesses: c.map_or(0, |c| c.weaknesses),
        }
    }

    /// The multiplier m of a discipline for a clan.
    pub fn multiplier(&self, clan: Option<&str>, discipline: &DisciplineInfo) -> f64 {
        cost::multiplier(
            clan.and_then(|n| self.clan(n))
                .map(|c| (c.weaknesses, c.groups.contains(&discipline.group))),
        )
    }
}
