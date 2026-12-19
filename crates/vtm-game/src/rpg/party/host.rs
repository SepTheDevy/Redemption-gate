//! What the party system needs from the engine. The engine integration (m6-int-scn)
//! implements [`PartyHost`] over the actor record, stats, disciplines, sound, message log, camera and panes; the tests
//! use fakes. Every method takes `&self` (a call may re-enter the scripts; state lives behind interior mutability).

use vtm_script::bridge::Guid;

pub use crate::services::actor::Layer;

/// A discipline instance of an actor: name (lower case) and level −1..4.
pub type DisciplineLevel = (String, i32);

/// The end screens the party rules request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndScreen {
    /// Every member is dead: `RPG_ENDGAME_PARTYDEAD` with the hint `RPG_ENDGAME_PRESSESC`; the game waits for ESCAPE.
    PartyDead,
    /// A member's humanity reached 0: `RPG_ENDGAME_HUMANITYLOST` naming these members.
    HumanityLost(Vec<Guid>),
}

/// What the party system asks of the engine.
pub trait PartyHost {
    // ---- actor record (natives_actor §3)

    /// Whether the thing is a player character (`THING_TYPE_PLAYER`).
    fn is_player(&self, a: Guid) -> bool;
    /// The `ACTOR_TYPE_*` value.
    fn actor_type(&self, a: Guid) -> i32;
    /// The second actor flag word.
    fn flags2(&self, a: Guid) -> i32;
    fn set_flags2(&self, a: Guid, word: i32);
    /// Whether the actor carries `THING_AF_DEAD`.
    fn is_dead(&self, a: Guid) -> bool;
    /// `THING_AF_PARTY` is set or cleared.
    fn set_party_flag(&self, a: Guid, on: bool);
    /// The player's display name.
    fn name(&self, a: Guid) -> String;
    /// The clan name (lower case), `None` without a clan.
    fn clan(&self, a: Guid) -> Option<String>;

    // ---- stats and health (natives_actor §4)

    /// Stat 0..18, base or current.
    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32;
    /// Store a stat value unchanged (no limits, no per-stat rules).
    fn store_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32);
    /// The current value of the stat follows its base through the active effects (§5.4: "the current value follows
    /// through the effects"; §4.2 rev 11: "recomputed from the base and the active effects").
    fn recompute_stat(&self, a: Guid, stat: i32);
    /// The character's maximum of a stat.
    fn stat_maximum(&self, a: Guid, stat: i32) -> f32;
    fn health(&self, a: Guid) -> f32;
    fn max_health(&self, a: Guid) -> f32;
    fn store_max_health(&self, a: Guid, m: f32);
    /// Heal as `HealActor` does (natives_actor).
    fn heal(&self, a: Guid, amount: f32);

    // ---- disciplines (natives_actor §7, `disciplines` §2.1)

    /// The actor's discipline instances in its own order.
    fn disciplines(&self, a: Guid) -> Vec<DisciplineLevel>;
    /// Set a level −1..4 as the engine's own level setting does: the instance is added if missing and, with a level
    /// other than −1, the next discipline of its group is added at −1 when missing.
    fn set_discipline_level(&self, a: Guid, name: &str, level: i32);
    /// The actor's instances become exactly these (instances not listed are removed; §5.7), with no selected
    /// discipline.
    fn restore_disciplines(&self, a: Guid, instances: &[DisciplineLevel]);

    // ---- feedback

    /// A UI sound event of `ui.nag` (`NEWRANK`, `CHARACTERCHANGE`, `BUTTONDEPRESS`): one 2D voice.
    fn ui_sound(&self, event: &str);
    /// The actor plays a foley event of its own set (`vox_*`) when it can bark.
    fn bark(&self, a: Guid, event: &str);
    /// A message-box line: the string-table text of `key` with `%s` filled with `arg` (yellow for
    /// `RPG_NEWRANKGAINED`).
    fn message(&self, key: &str, arg: &str);
    /// The message box is emptied.
    fn clear_messages(&self);
    /// A uniform draw in [0, 1) for the chance rules.
    fn chance(&self) -> f64;
    /// Whether the actor is not moving and can act now: its next-action time reached, not barred from control, not
    /// busy.
    fn idle(&self, a: Guid) -> bool;
    /// Whether the actor can bark (`natives actor` §4.3: not in a conversation, no spoken line of it playing, the
    /// game in play or map mode; §2.4 rev 9, the last condition of the `vox_newplayer` draw).
    fn can_bark(&self, a: Guid) -> bool;

    // ---- the rest of the game

    /// The player became the current player: the camera follows it; the character, inventory, discipline and
    /// status-bar panes show it; the cursor resets; its model flashes the selection shell; a walk target shows its
    /// marker (natives_misc §3.1).
    fn current_changed(&self, p: Guid);
    /// The party portraits (and their follow check boxes and stance buttons) are refreshed.
    fn portraits_changed(&self);
    /// The party AI learns of a new member.
    fn member_joined(&self, p: Guid);
    /// The character pane (and the discipline pane) shows new values of this player when it shows it.
    fn refresh_panes(&self, p: Guid);
    /// The character pane is filled for `p`, open or closed: a rank-up of
    /// `p`, the death of the current player `p` (before the next member takes over). The engine's own events (the
    /// location start, a change of the controlled character, the opening, the advancement screen, two natives) fill
    /// it on their side.
    fn fill_character_pane(&self, _p: Guid) {}
    /// The member stops its action and walk and, unless its brain is frenzied, mesmerised, dazed, afraid, a pet or
    /// dominated, loses its AI target: the regroup button, both mouse
    /// buttons.
    fn stop_member(&self, p: Guid);
    /// An end screen is requested.
    fn end_screen(&self, screen: EndScreen);

    // ---- the advancement screen

    /// The panes `characterPane`, `disciplinePane`, `statusBarADV` open (their visibility groups act, menus §2.2)
    /// and show `p`; the status bar shows `p`'s portrait.
    fn advancement_shown(&self, p: Guid);
    /// The three panes and an open `descSmall` close; the status bar shows the current player again.
    fn advancement_closed(&self);
    /// OK closed the screen for player `p`, which it showed from `start` (`messages rpg` §6.2, §6.4: a network
    /// game's client sends the changed disciplines and the sheet). Nothing in single player.
    fn advancement_ok(&self, p: Guid, start: &super::advance::StartState) {
        let _ = (p, start);
    }
    /// The rollover text of a discipline (the first line of its hover text; its name in the shots).
    fn discipline_rollover(&self, name: &str) -> String;
    /// The string-table text of a key (`UI_ADVANCEMENT_STATCOST`, `UI_ADVANCEMENT_DISCCOST`, `RPG_STAT_*`, a
    /// discipline's `game.ndd` name, titles, …): strings §4, case-insensitive, an unknown key gives itself.
    fn text(&self, key: &str) -> String;
}
