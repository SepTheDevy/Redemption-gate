//! A choice uses its own deterministic draws. Browsing a choice or a shop
//! cannot spend a combat roll, influence another cache or duplicate a mark.
use super::*;
use crate::gate::inventory::forge::Quality;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::gate) enum Offer {
    Ready,
    Bargain,
    Open,
}

impl Campaign {
    /// Also used for the master's shelf and the Curio shop. Their pieces
    /// arrive without a stone. Only a trophy comes with a stone fitted.
    pub(in crate::gate) fn offered_piece(
        &self,
        site: &str,
        want: Offer,
        first: Option<Item>,
        beside: &[Piece],
    ) -> Option<Piece> {
        let region = District::from_scene(site);
        let seed = source(self.loot_seed, site);
        let used = |p: &Piece| {
            beside
                .iter()
                .any(|q| q.mark == p.mark || q.item.slot() == p.item.slot())
                || self
                    .live_pieces()
                    .chain(self.away_pieces())
                    .any(|q| q.mark == p.mark)
        };
        let mut fallback = None;
        for n in 0..20_000 {
            let roll = mix(seed ^ n);
            let item = first
                .filter(|_| n == 0)
                .unwrap_or_else(|| region.equipment(roll));
            let piece = Piece::roll(item, region, roll);
            if piece.curse.is_some() || used(&piece) {
                continue;
            }
            let rare = !matches!(piece.quality, Quality::Common | Quality::Fine);
            let matched = match want {
                Offer::Bargain if region != District::Mines => rare && piece.bargain().is_some(),
                Offer::Ready | Offer::Bargain => rare && piece.bargain().is_none(),
                Offer::Open => {
                    piece.quality != Quality::Common
                        && piece.slots >= 2
                        && piece.slots == item.capacity()
                        && piece.bargain().is_none()
                }
            };
            if matched {
                return Some(piece);
            }
            if fallback.is_none_or(|p: Piece| p.quality as u8 <= piece.quality as u8) {
                fallback = Some(piece);
            }
        }
        fallback
    }

    pub(in crate::gate) fn regional_stone(
        &self,
        site: &str,
        colour: Option<Family>,
        host: Option<Item>,
    ) -> Option<Item> {
        let region = District::from_scene(site);
        let seed = source(self.loot_seed, site);
        let first = colour.map_or_else(|| (mix(seed ^ 99) % 5) as usize, |f| f as usize);
        for offset in 0..5 {
            let family = Family::ALL[(first + offset) % 5];
            let mut possible = family_pool(region.modern(), region.tier(), family);
            if let Some(item) = host {
                possible.retain(|i| i.cut().is_some_and(|c| c.fits(item)));
            }
            if !possible.is_empty() {
                return Some(possible[(mix(seed ^ 55) % possible.len() as u64) as usize]);
            }
        }
        None
    }

    pub(in crate::gate) fn trophy(&self, key: usize) -> Option<Vec<Piece>> {
        let site = self.loot_site("trophy", key);
        let first = District::from_scene(&site).equipment(source(self.loot_seed, &site));
        let mut pieces = Vec::with_capacity(3);
        for (name, want) in [
            ("ready", Offer::Ready),
            ("price", Offer::Bargain),
            ("open", Offer::Open),
        ] {
            let path = format!("{site}/{name}");
            let mut piece = self.offered_piece(
                &path,
                want,
                (want == Offer::Ready).then_some(first),
                &pieces,
            )?;
            if want == Offer::Open && piece.slots > 0 {
                piece.stones[0] = self.regional_stone(&path, None, Some(piece.item));
            }
            pieces.push(piece);
        }
        Some(pieces)
    }
}
