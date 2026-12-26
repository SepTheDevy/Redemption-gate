//! What is noticed by looking once per frame instead of being told: windows
//! that opened however they were opened, a move taken in hand, another hero,
//! the lock of the bar, and whose turn it is. Whatever the game changed by
//! itself, without a key or a button in the same frame, stays unheard.
use super::{
    super::{
        super::{Gate, Panel, Person, Phase, SiteKind, vitae::Power},
        older,
        window::{BAG, LOG, Win},
    },
    CALM, Sound,
};
use vtm_game::rpg::dark_ages::Attack;

/// A sound for everything in a picture that can change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// One bit for every kind of window, with those of the old screens.
    wins: u16,
    hero: Option<Person>,
    armed: Option<Attack>,
    power: Option<Power>,
    locked: bool,
    explores: bool,
    /// The round, its how many-th turn and who acts, while it is the turn of
    /// the player. After an ambush he has two in one round.
    turn: Option<(u32, usize, usize)>,
    /// The place all this belongs to.
    place: u64,
}

/// The kinds a window counts as. A tooltip that was pinned is none.
fn bit(win: Win) -> u16 {
    1 << match win {
        Win::Character => 0,
        Win::Party => 1,
        Win::Trade => 2,
        Win::Journal => 3,
        Win::Map => 4,
        Win::Loot => 5,
        Win::Storage => 6,
        Win::Examine => 7,
        Win::Foe(_) => 8,
        Win::Settings => 9,
        Win::Saves => 10,
        Win::Help => 11,
        Win::Pause => 12,
        Win::End => 13,
        Win::Tip(_) => return 0,
    }
}

impl Gate {
    fn seen(&self, last: Seen) -> (Seen, impl Iterator<Item = (Win, u8)>) {
        let new = self.ui.windows.drawn().iter();
        let new = new.filter(|w| w.dies.is_none()).map(|w| (w.win, w.page));
        let shop = self.story.shop.is_some().then_some((Win::Trade, 0));
        let all = new.chain(older::twin(self.panel)).chain(shop);
        let fight = !matches!(self.phase, Phase::Explore | Phase::Defeat);
        let turn = (self.phase == Phase::Player).then(|| (self.round, self.turn, self.current()));
        let now = Seen {
            wins: all.clone().fold(0, |bits, (win, _)| bits | bit(win)),
            hero: Some(self.campaign.party.lead),
            armed: self.armed,
            power: self.hud.world.power,
            locked: self.settings.locked,
            explores: self.phase == Phase::Explore,
            turn: turn.or(last.turn.filter(|_| fight)),
            place: self.map.serial,
        };
        (now, all.filter(move |w| bit(w.0) & !last.wins != 0))
    }
    /// Asks for the sounds of what changed since the last frame.
    pub(super) fn watch_sounds(&mut self) {
        let last = self.ui.sounds.seen;
        let (now, opened) = self.seen(last);
        let (key, mouse) = (self.ui.sounds.key, self.ui.sounds.mouse);
        let hand = key || mouse;
        let window = opened
            .filter_map(|(win, page)| self.window_sound(win, page, key, hand))
            .next();
        let tick = self.ui.wire.now;
        let s = &mut self.ui.sounds;
        s.seen = now;
        if s.from.is_none() || now.place != last.place {
            s.from = Some(tick + CALM);
            return;
        }
        if let Some(window) = window {
            s.hear(window);
        }
        if key && !mouse && last.wins & !now.wins != 0 {
            s.hear(Sound::Shut);
        }
        let taken = now.armed.is_some() && now.armed != last.armed
            || now.power.is_some() && now.power != last.power;
        if hand && taken {
            s.hear(Sound::InHand);
        }
        if hand && now.locked != last.locked {
            s.hear(Sound::Bolt);
        }
        if hand && now.explores && last.explores && now.hero != last.hero {
            s.hear(Sound::Hero);
        }
        if now.turn.is_some() && now.turn != last.turn {
            s.hear(Sound::YourTurn);
        }
    }
    /// How a window opens. What lies in the world opens after a walk, so its
    /// windows need no hand in the same frame.
    fn window_sound(&self, win: Win, page: u8, key: bool, hand: bool) -> Option<Sound> {
        Some(match win {
            Win::Trade => Sound::Coins,
            Win::Loot if self.at_a_chest() => Sound::Chest,
            Win::Loot => Sound::Many,
            Win::Storage => Sound::Chest,
            Win::Character if hand && page == BAG => Sound::Bag,
            Win::Journal if hand && page == LOG => Sound::Scroll,
            Win::Journal if hand => Sound::Book,
            Win::Map if hand => Sound::Scroll,
            // The button that opened it has spoken already.
            _ if key => Sound::Press,
            _ => return None,
        })
    }
    fn at_a_chest(&self) -> bool {
        let chest = |k: usize| {
            let s = self.sites.get(k);
            s.is_some_and(|s| s.kind == SiteKind::Loot && s.container)
        };
        match self.panel {
            Panel::Loot(k) => chest(k),
            _ => (0..self.sites.len()).any(|k| chest(k) && self.within_reach(self.sites[k].at)),
        }
    }
}
