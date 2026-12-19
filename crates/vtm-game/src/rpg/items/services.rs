//! The item system behind the script natives' service traits: `CodexItem` ([`misc::ItemSystem`], natives_misc §8),
//! the inventory natives of `CodexActor` ([`actor::ActorItems`], natives_actor §9.3), `SpawnTreasure`
//! ([`thing::Items`], natives_thing §4.2) and the shop natives of `Codex` ([`codex::Shops`], natives_codex §8).
//! `CodexWorld.CreateTreasure` is [`ItemWorld::create_treasure`], called by the engine's `Worlds` service.

use vtm_script::bridge::{Guid, InstanceId};

use super::data::ItemData;
use super::host::ItemHost;
use super::world::ItemWorld;
use crate::services::{actor, codex, misc, thing};

impl<D: ItemData, H: ItemHost> misc::ItemSystem for ItemWorld<D, H> {
    fn item_flags(&self, item: Guid) -> i32 {
        self.flags(item) as i32
    }

    fn set_item_flags(&self, item: Guid, flags: i32) {
        self.set_flags(item, flags as u32);
    }

    fn item_hover_refresh(&self, item: Guid) {
        self.host.refresh_hover(item);
    }

    fn inventory_step(&self, item: Guid, step: misc::InventoryStep) -> Guid {
        self.list_step(item, step == misc::InventoryStep::Next)
    }

    fn remove_from_inventory(&self, item: Guid) -> Guid {
        ItemWorld::remove_from_inventory(self, item)
    }
}

impl<D: ItemData, H: ItemHost> actor::ActorItems for ItemWorld<D, H> {
    fn pickup(&self, a: Guid, item: Guid, flags: i32) -> bool {
        ItemWorld::pickup(self, a, item, flags)
    }

    fn add_to_inventory(&self, a: Guid, item: Guid) -> bool {
        ItemWorld::add_to_inventory(self, a, item)
    }

    fn first_inventory_item(&self, a: Guid) -> Guid {
        self.inventory(a).first().copied().unwrap_or(0)
    }

    fn held_item(&self, a: Guid) -> Guid {
        self.hand(a).unwrap_or(0)
    }

    fn destroy_held_item(&self, a: Guid) {
        ItemWorld::destroy_held_item(self, a);
    }

    fn override_weapon(
        &self,
        a: Guid,
        template: &str,
        armour_off: bool,
        fist_meshes: bool,
    ) -> bool {
        ItemWorld::override_weapon(self, a, template, armour_off, fist_meshes)
    }

    fn cancel_weapon_override(&self, a: Guid) {
        ItemWorld::cancel_weapon_override(self, a);
    }
}

impl<D: ItemData, H: ItemHost> thing::Items for ItemWorld<D, H> {
    fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid {
        ItemWorld::spawn_treasure(self, at, class, force)
    }
}

impl<D: ItemData, H: ItemHost> codex::Shops for ItemWorld<D, H> {
    fn add(&self, shop: codex::ShopRequest) -> bool {
        self.add_shop(&shop)
    }

    fn execute(&self, owner: InstanceId, keeper: Guid, flags: i32) -> bool {
        self.open_trade(owner, keeper, flags)
    }

    fn refill_all(&self) {
        ItemWorld::refill_all(self);
    }
}
