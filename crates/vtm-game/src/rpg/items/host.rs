//! What the item system needs from the rest of the game: things in the world, actor
//! state, sounds and the screen, the script callbacks, store files and the clock. The engine implements it
//! (m6-int-scn); tests use fakes.
//!
//! Every method takes `&self`. The system never holds its own state borrowed across a call of this trait, so any
//! method may call back into the system (a script callback's natives, a thing's construction).

use vtm_formats::ent::stores::Store;
use vtm_script::bridge::{Guid, InstanceId};

use super::data::{ItemEffect, Loc};

/// The item foley events the items raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Foley {
    Pickup,
    Wear,
    Remove,
    Use,
    Drop,
    Activate,
}

impl Foley {
    /// The event word of the foley set.
    pub fn word(self) -> &'static str {
        match self {
            Foley::Pickup => "pickup",
            Foley::Wear => "wear",
            Foley::Remove => "remove",
            Foley::Use => "use",
            Foley::Drop => "drop",
            Foley::Activate => "activate",
        }
    }
}

/// Where a thing put into the world goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldPlace {
    /// At the other thing's position and orientation, in the sector containing that position (`SpawnTreasure`,
    /// `RemoveItemFromInventory`).
    At,
    /// The drop placement of items rev 10 §7: next to the giver (a container, the character dropping money, a
    /// killed actor) by the `SpawnThingNear` rule with distance 0 and **without** its overlap test (natives_thing §4.1
    /// flag 8): d = 1.1 × (r giver + r item) along the first candidate with a floor point, facing along it; the
    /// giver's own place with `THING_FLAG_NOSCATTER` or when no candidate has a floor point (O `contents_place.tsv`:
    /// the `axerusty` 77 ahead of a chest, the `rags` of a NOSCATTER barrel at its place, the dropped `goldbag` 70.4
    /// ahead of the player, a chest's `rags` 68.2 ahead of it on a spot a barrel occupies).
    Near,
}

/// How a pick-up action starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The item is within reach: it is taken now.
    Now,
    /// The approach started; the engine calls [`super::ItemWorld::take`] on arrival.
    Approach,
    /// The action did not start.
    Fails,
}

/// The engine side of the item system.
pub trait ItemHost {
    /// A network game's client: the use of a potion, consumable or note of its own player
    /// goes to the host as a request instead; true when it was sent (nothing is used here). False in single player.
    fn net_request_use(&self, _actor: Guid, _item: Guid) -> bool {
        false
    }
    /// A network game's client: the trade screen of a shop the host opened sends a buy
    /// (kind 0, the offer number), a sale (1, the item) or its close (2) to the host instead; true when it was sent
    /// (a buy or sale then waits for the host's answer). False in single player.
    fn net_trade(&self, _kind: u8, _value: u32) -> bool {
        false
    }
    /// A network game's client: a money drop of its own player goes to the host as
    /// `0x1d`; true when it was sent (the amount then comes off the money here, no item is made). False in single
    /// player.
    fn net_drop_money(&self, _amount: u32) -> bool {
        false
    }
    /// A network game's client: taking a worn item of its own player off goes to the host
    /// as `0x14` {actor, item, place}; true when it was sent (nothing is taken off here). False in single player.
    fn net_take_off(&self, _actor: Guid, _item: Guid, _slot: super::data::Loc) -> bool {
        false
    }

    // ---- things

    /// Create an item thing of the template outside every world; `None` when it cannot be made. The system registers
    /// the new item itself.
    fn spawn_item(&self, template: &[u8]) -> Option<Guid>;
    /// Put a thing into the current location's world (at `at`, or beside the actor `at`); false when the placement
    /// fails.
    fn put_in_world(&self, thing: Guid, at: Guid, place: WorldPlace) -> bool;
    /// The item stops being a world thing (it was taken into an inventory or a hand).
    fn take_from_world(&self, item: Guid);
    /// Delete a thing without its destroy template.
    fn delete_thing(&self, thing: Guid);
    /// Destroy a thing: its destroy template, if any, spawns (`DestroyActorHeldItem`).
    fn destroy_thing(&self, thing: Guid);
    /// Remove a thing as `CodexThing.Remove` does.
    fn remove_thing(&self, thing: Guid);
    /// Whether the id names a live thing.
    fn thing_exists(&self, thing: Guid) -> bool;
    /// The template name of a live thing.
    fn thing_template(&self, thing: Guid) -> Option<Vec<u8>>;
    /// Whether the loose item lies in the actor's world (no owner, not in a container).
    fn loose_in_world_of(&self, item: Guid, actor: Guid) -> bool;
    /// Start a pick-up action.
    fn pickup_action(&self, actor: Guid, item: Guid, flags: i32) -> Reach;

    // ---- actors

    /// An actor stat (`ACTOR_STAT_*`, current value).
    fn stat(&self, actor: Guid, stat: i32) -> f32;
    fn health(&self, actor: Guid) -> f32;
    /// The actor kind (template id 138): 0 vampire, 1 ghoul, 2 human.
    fn actor_kind(&self, actor: Guid) -> i32;
    /// Whether the actor is a player character (restrictions apply, §4.3).
    fn is_player_character(&self, actor: Guid) -> bool;
    /// The controlled character (the local player), 0 when none.
    fn controlled(&self) -> Guid;
    /// The console's cheat mode (restrictions are not checked).
    fn cheat_mode(&self) -> bool {
        false
    }
    fn shape_changed(&self, actor: Guid) -> bool {
        let _ = actor;
        false
    }
    fn is_dead(&self, actor: Guid) -> bool {
        let _ = actor;
        false
    }
    /// An action is running (the inventory pane refuses to take items, §11).
    fn busy(&self, actor: Guid) -> bool {
        let _ = actor;
        false
    }
    /// Whether the weapon's current attack mode can be used in the hand (combat).
    fn weapon_usable_in_hand(&self, item: Guid) -> bool {
        let _ = item;
        false
    }
    /// A temporary weapon becomes the actor's wielded weapon (`Some(item)`), or the remembered
    /// weapon is wielded again (`None`).
    fn wield_temporary(&self, actor: Guid, item: Option<Guid>) {
        let _ = (actor, item);
    }
    /// Puts a thing into the world at a point (a drop on the floor, §3.5), in the sector that contains the point
    /// (searched from the sector of `near`), with no rotation (rev 9). False when the point is in no sector.
    fn put_at_point(&self, thing: Guid, near: Guid, point: [f32; 3]) -> bool {
        let _ = (thing, near, point);
        false
    }

    // ---- sound and screen

    /// Raise an item foley event of `item`'s set, played at the thing `at`.
    fn item_foley(&self, item: Guid, event: Foley, at: Guid);
    /// Raise a foley event of a thing's own set (`activate` of a container).
    fn thing_foley(&self, thing: Guid, event: Foley);
    /// The draw u of the money-gain bark chance from the shared C-library generator (`neutral dump` rev 19
    /// §6.7 "Family", `items money gain bark chance`); `None` without a generator (no draw).
    fn money_bark_draw(&self) -> Option<f64> {
        None
    }
    /// Raise an actor's voice event (`vox_inventoryfull`).
    fn actor_voice(&self, actor: Guid, event: &str);
    /// Whether the actor can bark (`natives actor` §4.3 "Can bark": not in a conversation, no spoken line playing,
    /// the game in play or map mode).
    fn can_bark(&self, _actor: Guid) -> bool {
        true
    }
    /// The UI sound event `NEGATIVE` and the negative cursor flash.
    fn negative(&self);
    /// A UI sound event of `ui.nag` without a source thing, 2-D: the purchase and sale
    /// sounds of §10 rev 23.
    fn ui_event(&self, _event: &str) {}
    /// Add a line to the message log.
    fn log_message(&self, text: &[u8]);
    /// The string-table text of a key.
    fn text(&self, key: &[u8]) -> Vec<u8>;
    /// The modern-day setting (message keys ending `MD` instead of `DA`).
    fn modern_setting(&self) -> bool {
        false
    }
    /// The money item template of the setting, made when no list of money-drop templates is
    /// configured.
    fn money_template(&self) -> Vec<u8> {
        b"GoldBag".to_vec()
    }
    /// The configured list of money-drop templates of a running chronicle; empty in single play.
    fn money_templates(&self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// The one C-library draw u that picks a money template from a configured list (§3.5 rev 19, family
    /// `combat §12 drop template`); `None` without a generator.
    fn money_template_draw(&self) -> Option<f64> {
        None
    }
    /// Whether the inventory pane is open.
    fn inventory_pane_open(&self) -> bool;
    /// The gameplay option "backpack auto-load".
    fn backpack_autoload(&self) -> bool {
        false
    }
    /// The cursor shows a new held item (or none) for the controlled character.
    fn cursor_changed(&self, item: Option<Guid>) {
        let _ = item;
    }
    /// Refresh the item's hover text (natives_misc §8: a flag change naming `ITEM_FLAG_IDENTIFIED`).
    fn refresh_hover(&self, item: Guid) {
        let _ = item;
    }

    // ---- equipment and effects

    /// A worn item starts or stops being the actor's weapon (model, blade trail), shield, armour or utility item.
    fn worn_changed(&self, actor: Guid, item: Guid, slot: Loc, worn: bool);
    /// Start the item's effects on the actor ("used" mode for a use, §5; worn mode for wearing, §4.1).
    fn start_item_effects(&self, actor: Guid, item: Guid, effects: &[ItemEffect], used: bool);
    /// End the worn item's effects on the actor.
    fn end_item_effects(&self, actor: Guid, item: Guid);
    /// A weapon override starts (`Some(weapon)`) or ends (`None`): the wielded model, the armour taken off or worn
    /// again, the fist meshes, `THING_AF2_WEAPONOVERRIDE`.
    fn weapon_override(
        &self,
        actor: Guid,
        weapon: Option<Guid>,
        armour_off: bool,
        fist_meshes: bool,
    );

    // ---- scripts (these may re-enter the system)

    /// The scripts' pick-up callback; false refuses.
    fn may_pick_up(&self, actor: Guid, item: Guid) -> bool {
        let _ = (actor, item);
        true
    }
    /// The can-use callbacks of the item and the actor; false refuses.
    fn may_use(&self, actor: Guid, item: Guid) -> bool {
        let _ = (actor, item);
        true
    }
    /// The used callback; false refuses.
    fn used(&self, actor: Guid, item: Guid) -> bool {
        let _ = (actor, item);
        true
    }
    /// The scripts may refuse taking a worn item off.
    fn may_take_off(&self, actor: Guid, item: Guid) -> bool {
        let _ = (actor, item);
        true
    }
    /// The worn callbacks of the item and the actor.
    fn worn_callback(&self, actor: Guid, item: Guid, worn: bool) {
        let _ = (actor, item, worn);
    }
    /// Show a note's episode text in the reading screen.
    fn show_note(&self, reader: Guid, note: &[u8]) -> bool;
    /// The container's script gets its killed callback with the opener.
    fn container_killed(&self, container: Guid, opener: Guid) {
        let _ = (container, opener);
    }
    /// A broken container without a destroy template plays its break animation.
    fn container_break_animation(&self, container: Guid) {
        let _ = container;
    }
    /// `buysellquery(0, item)` to the shop owner; false refuses the sale.
    fn buysell_query(&self, owner: InstanceId, item: Guid) -> bool {
        let _ = (owner, item);
        true
    }
    /// `buysellended(aborted)` to the shop owner.
    fn buysell_ended(&self, owner: InstanceId, aborted: bool);

    // ---- shops

    /// A store file; `None` when missing.
    fn store_file(&self, name: &[u8]) -> Option<Store>;
    /// The local wall-clock time within the hour in ms.
    fn local_ms_in_hour(&self) -> u32;
    /// Open the trade screen: close every open pane, then open the trade and inventory panes.
    fn open_trade_screen(&self);
    /// Close the trade and inventory panes.
    fn close_trade_screen(&self);
}
