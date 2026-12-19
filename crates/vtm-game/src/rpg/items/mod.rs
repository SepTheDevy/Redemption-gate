//! Items, inventories, containers, treasure and shops.
//!
//! * [`data`]: the item properties of a template, the item flags, item types and worn slots, and
//!   [`ItemData`], the tables the items read (templates, `game.ntt`, `effects.ned`);
//! * [`rng`]: the shared treasure generator; [`treasure`]: rolling one item of a class;
//! * [`grid`], [`inventory`]: grids and the placement rule, items, places and inventories;
//! * [`world`]: [`ItemWorld`], the system: taking items, removing, equipping, using, money,
//!   containers, treasure, the inventory pane's clicks, the dump's `inv`;
//! * [`price`]: worth and prices; [`shop`]: shops, stock, buying, selling, restocking and the
//!   dump's `shop` record; [`trade`]: the trade screen;
//! * [`host`]: [`ItemHost`], what the system needs from the engine (m6-int-scn implements it; tests use fakes);
//! * [`rollover`]: the item rollover lines of the description panes;
//! * [`saved`]: the shops and inventory items of a save;
//! * [`worn`]: the pictures of the worn slots;
//! * [`services`]: the natives' service traits (`ItemSystem`, `ActorItems`, `Items`, `Shops`) on [`ItemWorld`].

pub mod data;
pub mod grid;
pub mod host;
pub mod inventory;
pub mod price;
pub mod rng;
pub mod rollover;
pub mod saved;
pub mod services;
pub mod shop;
pub mod trade;
pub mod treasure;
pub mod world;
pub mod worn;

pub use data::{ItemData, ItemEffect, ItemTemplate, Loc, flag};
pub use host::{Foley, ItemHost, Reach, WorldPlace};
pub use inventory::{Inventory, Item, Place};
pub use rng::TreasureRng;
pub use saved::Restored;
pub use shop::{BuyError, Shop, ShopRecord, StockRecord};
pub use trade::{Selection, Trade, TradeLine, TradeView};
pub use treasure::{Rolled, roll};
pub use world::{InvEntry, ItemWorld, SwitchTry, Target};
pub use worn::WornPictures;
