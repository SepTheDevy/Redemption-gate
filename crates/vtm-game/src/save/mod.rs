//! Saving and loading a game, on the file codec of `vtm_formats::save`.
//!
//! * [`head`]: the head of a world file (sectors, places, volumes, scene parts) from the level and scene files.
//! * [`accept`]: the writer acceptance rules of save §7.1 checked on a file or a save tree.
//! * [`slots`]: slots 0 … 29, the autosave and dialog titles, the load list.
//! * [`store`]: the save tree ([`store::SaveStore`]) on the game file system or in memory with its open log.
//! * [`write`]: building `!main.nsg` and `location_<i>.nsw` from the engine's state and writing a slot.
//! * [`restore`]: refusing or carrying out a load and restoring the main state and a location's world.
//! * [`model`]: the model part of a thing record.
//! * [`repair`]: the repair of world files the engine wrote before save rev 10.
//! * [`scene`]: the location scene a world file was saved under.
//!
//! The engine provides its world, party, chronicle, quests and script host through the traits of [`write`] and
//! [`restore`]; the location changes are those of `rpg::quest::location`.

pub mod accept;
pub mod head;
pub mod model;
pub mod repair;
pub mod restore;
pub mod scene;
pub mod slots;
pub mod store;
pub mod write;
