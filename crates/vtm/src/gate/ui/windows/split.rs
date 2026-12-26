//! What the chosen number of a stack means at its place.
use super::*;
use crate::gate::ui::{
    flow::{Order, Part},
    look::sign::Sign,
    menu::{Does, Line},
};

impl Gate {
    /// The answer to "How many?" from the menu. With Shift+drag the target is
    /// known already and `put` gets the number.
    pub(super) fn divide(&mut self, h: &Handle, ui: &mut Ui, n: u16) -> Result<(), String> {
        let picked = ui.picked.clone();
        let (Some(grid), [key]) = (picked.grid, &picked.keys[..]) else {
            return Err("Pick one stack.".into());
        };
        let cell = self.items_cell(grid, *key);
        let cell = cell.ok_or("That is no longer there.")?;
        // Beside a merchant the number of an own thing sells it.
        if self
            .items
            .list(grid)
            .is_some_and(|l| l.deal.win == Win::Trade)
            && matches!(grid, Grid::Bag(_))
        {
            return self.put(h, ui, grid, &picked, drops::Goal::Sell, Some(n));
        }
        if !matches!(grid, Grid::Bag(_) | Grid::Worn(_)) {
            let goal = self.taking(grid)?;
            return self.put(h, ui, grid, &picked, goal, Some(n));
        }
        let title = cell.item.counted(n);
        let rows = self.part_rows(grid, &cell, n);
        ui.show_menu(None, title, rows);
        Ok(())
    }
    /// A part of a stack stays apart only in other hands, so the second step
    /// asks where it goes.
    fn part_rows(&self, grid: Grid, cell: &Cell, n: u16) -> Vec<Line> {
        let mut part = cell.clone();
        part.n = n;
        let row = |text: &str, sign, to: Part, goal: Result<drops::Goal, &'static str>| {
            let verb = Order::Items(Verb::Part(n, to));
            let line = Line::new(text, Does::Order(verb)).sign(sign);
            let why = match goal {
                Ok(goal) => self.word_of(goal, grid, std::slice::from_ref(&part)).err(),
                Err(why) => Some(why.into()),
            };
            match why {
                Some(why) => line.off(why.trim_end_matches('.')),
                None => line,
            }
        };
        let mut rows = Vec::new();
        for p in self.campaign.people() {
            if matches!(grid, Grid::Bag(own) | Grid::Worn(own) if own == p) {
                continue;
            }
            let text = format!("Give to {}", p.name());
            let mut line = row(&text, Sign::Give, Part::Give(p), self.hand(grid, p));
            line.who = Some(p);
            rows.push(line);
        }
        let store = self.goal_of(grid, Grid::Storage);
        rows.push(row("To storage", Sign::Chest, Part::Store, store));
        let floor = drops::Goal::Hold(Holder::Ground(self.hero().at));
        rows.push(row("Drop", Sign::Down, Part::Drop, Ok(floor)));
        if self.story.shop.is_some() {
            let sell = Ok(drops::Goal::Sell);
            rows.push(row("Sell", Sign::Coin, Part::Sell, sell));
        }
        rows
    }
}
