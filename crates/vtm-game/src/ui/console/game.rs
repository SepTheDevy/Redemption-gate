//! What the console's commands ask of the running game.
//!
//! [`ConsoleGame`] is a narrow view of the game for the command interpreter: the message log (`natives codex`
//! §17), the party and the controlled character, things and templates,
//! the running chronicle and the engine settings of §7. The
//! engine implements it over its services (`crate::services`); the party's experience award is called through
//! [`ConsoleGame::award_experience`] here, not through the party system directly, since the console keeps the sign
//! of the value. Requests with no result for the console are [`Effect`]s; the game carries each out as the
//! named spec section says.
//!
//! Every thing argument is an existing thing id (`Guid`, never 0).

use vtm_script::bridge::Guid;

/// Engine settings a command reads back after (or instead of) changing them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setting {
    /// Whether head models are drawn (`heads`), 1 or 0.
    Heads,
    /// Whether particles are drawn (`particles`), 1 or 0.
    Particles,
    /// Whether prelit model lighting is on (`prelights`), 1 or 0.
    Prelights,
    /// The model level-of-detail factor (`modellod`).
    LodFactor,
    /// Shadow-casting lights per object (`numshadows`).
    NumShadows,
    /// Lights per thing (`thinglights`).
    ThingLights,
    /// The sound cache size in bytes (`soundcache`).
    SoundCache,
    /// How many locations stay loaded (`maxopenedlocs`).
    MaxOpenedLocations,
    /// The shadow type in force (`shadow`, rev 3: read back by `shadow` without an argument).
    ShadowType,
    /// The shadow parameters 0..3 in force (`shadow`).
    ShadowParam(u8),
}

/// Switches of §7 that only print their new state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    /// `ai`: on = the AI master pause bit is cleared (natives_codex §14).
    Ai,
    /// `combatmessages`: combat lines in the log.
    CombatMessages,
    /// `freeammo`, `idkfa`: ranged weapons use no ammunition.
    FreeAmmo,
    /// `freecasting` (rev 5): two game-wide switches: casts cost nothing and player characters' requirement test is
    /// skipped.
    FreeCasting,
    /// `noitemstatchecks`: items need no minimum stats.
    NoItemStatChecks,
    /// `lightblobs`: light blobs under things; off sets value 4 of the render settings' `detailFlags`.
    LightBlobs,
    /// `sky`: sky rendering; off sets value 8 of `detailFlags`.
    Sky,
    /// `vertexlight`: vertex lighting; on sets value 1 of `detailFlags`.
    VertexLight,
    /// `framerate`: the frame-rate line.
    FrameRate,
    /// `heads`: drawing of head models.
    Heads,
    /// `particles`: particle drawing.
    Particles,
    /// `prelights`: prelit model lighting.
    Prelights,
}

/// Which stream `playambient` / `playmusic` start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamKind {
    Ambient,
    Music,
}

/// The three lines of `getcls`: the running chronicle, the location the user is in and its scene.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClsInfo {
    /// The chronicle's name (`AutoChronicle` in the developer start).
    pub chronicle: Vec<u8>,
    /// The chronicle's title, `None` when it has none (printed `-`).
    pub chronicle_title: Option<Vec<u8>>,
    /// The world (level) file of the location.
    pub world_file: Vec<u8>,
    /// The location's name.
    pub location: Vec<u8>,
    /// The scene file of the location.
    pub scene_file: Vec<u8>,
    /// The scene's title, `None` when it has none (printed `-`).
    pub scene_title: Option<Vec<u8>>,
}

/// The scene totals of `totals`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub xp: i64,
    pub money: i64,
    pub items: i64,
}

/// Why `emit` failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitError {
    /// No template `testemitter`: `Could not find base test emitter template.`
    NoTemplate,
    /// The template has no particle: `Could not find particle in test emitter template.`
    NoParticle,
}

/// A request of a command that gives the console no result. Each is carried out at once as the cited
/// spec says; the console has already checked what §5 / §7 make it check (a controlled character, the argument).
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `advance a b`: the chronicle's script instances receive `advance(a, b)` (contract §9).
    Advance(i32, i32),
    /// `addalldisciplines`: every discipline of every group set to this **stored** level (rev 5, Q246: the level
    /// setting of `disciplines` §2.1), 0 … 4.
    AddAllDisciplines(Guid, i32),
    /// `advancement`: open the advancement screen for the player.
    OpenAdvancement(Guid),
    /// `advancement <slot>`: on a network game's host the advancement of that client
    /// slot's player on its side; otherwise as `advancement` for the player (the argument is not read).
    NetAdvancement(i32, Guid),
    /// `ambientvolume` (rev 5, Q254): as `SetAmbientVolume(n)` without its limit of 100, n read as an unsigned number.
    AmbientVolume(i32),
    /// `aura`: the aura text of the game's player character (the thing the game treats as the player, not necessarily
    /// the controlled character; rev 3).
    AuraText(Vec<u8>),
    /// `camtest` with three integers: a test cinematic shot between the thing and the first other actor of its world.
    CameraTest(Guid, [i32; 3]),
    /// `damageme`: the thing takes this damage of this damage type from itself.
    DamageSelf(Guid, f32, i32),
    /// `diseaseme` / `poisonme`: start the effect (`ef_disease` / `ef_poison`) for seconds at level.
    StartEffect(Guid, &'static str, f32, i32),
    /// `dropcash` (rev 5, Q252): a money item of this amount (as given, 0 or negative included) next to the game's
    /// player character, by the inventory pane's money drop without taking money; the thing is the console's
    /// [`ConsoleGame::party_current_member`] (rev 6, Q401).
    DropCash(Guid, i32),
    /// `embraceme`: the actor type becomes this value (natives_actor `SetActorType`).
    SetActorType(Guid, i32),
    /// `enemycount`: per-template counts of the scene's hostile actors written to the file.
    DumpEnemyCounts(Vec<u8>),
    /// `endgame`: as `EndGame()` (natives_seq §6.4).
    EndGame,
    /// `fog`: mode, r, g, b, near, far.
    Fog([f32; 6]),
    /// `freeze`: true freezes the thing's animation, false resumes it.
    Freeze(Guid, bool),
    /// `frenzyme`: effect `ef_increasefrenzy` (value 100) unless the thing is mesmerized.
    Frenzy(Guid),
    /// `gamma`: the display gamma.
    Gamma(f32),
    /// `hands`: the thing's fist model on (true) or off.
    Hands(Guid, bool),
    /// `jump`: as `Jump(location, entry)` (natives_seq §6.1) on a known location index.
    Jump(i32, i32),
    /// `killme`: the thing is killed by itself.
    Kill(Guid),
    /// `loadpath` (true) / `savepath` (false): a camera path file under `Paths`.
    CameraPath(bool, Vec<u8>),
    /// `maxfps`: frame-rate cap in ms per frame, `None` = no cap (`Some(0)`: a 0 ms cap, the same as none).
    FrameCap(Option<i32>),
    /// `musicvolume` (rev 5, Q254): exactly `SetMusicVolume(n)`.
    MusicVolume(i32),
    /// `pack`: repack the thing's inventory.
    Pack(Guid),
    /// `pause` (true) / `resume` (false): the game's paused state.
    Paused(bool),
    /// `read`: the reading screen for the text name (as `ExecuteText`, natives_codex §9.1).
    Read(Guid, Vec<u8>),
    /// `revive` (rev 5, Q247): for a party player the standing end notice is removed, then `ReviveActor(1, 1)`.
    Revive(Guid),
    /// `roomtype`: the 3D-audio room type (below 26; no audible effect, `mixer` §9).
    RoomType(i32),
    /// `say`: play the sound at the thing.
    Say(Guid, Vec<u8>),
    /// `scaleme`: scale the model to (x, y, z) over the duration in ms.
    Scale(Guid, f32, [f32; 3]),
    /// `setdetect` (rev 5, Q253): the detection level 0 … 255, until the next recompute of effect type 20.
    SetDetect(Guid, i32),
    /// `sethide`: the hiding level 0 … 255, until the next recompute of effect type 19.
    SetHide(Guid, i32),
    /// `setsoak` (rev 5, Q248): the current soak (index 0 … 9, value) as `SetActorSoak`; the base is not changed.
    SetSoak(Guid, i32, f32),
    /// `shadow`: the shadow type 0..5 and its four parameters; afterwards [`Setting::ShadowType`] and
    /// [`Setting::ShadowParam`] read them back.
    Shadow(i32, [f32; 4]),
    /// `shapeshift`: shape-shift into the template, `None` ends the shape-shift.
    ShapeShift(Guid, Option<Vec<u8>>),
    /// `shell` (rev 5, Q249): `SetShell(material, 0, 1, 1, 0, 1)` on the model, `None` as `EndShell()`.
    Shell(Guid, Option<Vec<u8>>),
    /// `speed`: every party member gets `ef_speedcheat` at level n − 1; 0 removes it.
    SpeedCheat(i32),
    /// `stakeme`: stake the thing, or remove the stake when staked.
    Stake(Guid),
    /// `statustest`: the status bar's storyteller form.
    StatusTest,
    /// `stcmd` (rev 3): the storyteller callback with the command name (at most 27 bytes), an integer and four reals
    /// in the typed order (values not read: 0), to every thing of the thing's world whose script has the callback,
    /// then to every chronicle script that has it. No shipped class declares it.
    Storyteller {
        thing: Guid,
        name: Vec<u8>,
        int: i32,
        reals: [f32; 4],
    },
    /// `stcmd2`: a storyteller command with its text, from the thing's world.
    StorytellerText(Guid, Vec<u8>),
    /// `stopambient` / `stopmusic`.
    StopStream(StreamKind),
    /// `team`: the thing's team.
    SetTeam(Guid, i32),
    /// `throwgib`: throw a gib of the template from the thing.
    ThrowGib(Guid, Vec<u8>),
    /// `timescale`: as `SetTimeScale` (natives_codex §16.1).
    TimeScale(f32),
    /// `totals` with a file name: the report file.
    TotalsReport(Vec<u8>),
    /// `vault`: as `Vault` for the player (natives_seq §6.4).
    Vault(Guid),
    /// `zclip`: the world camera's far clip distance.
    ZClip(f32),
    /// A §7 switch (`Switch`) turned on or off.
    Switch(Switch, bool),
    /// A §7 setting changed to this value.
    Set(Setting, f64),
}

/// The game as the console's commands see it.
pub trait ConsoleGame {
    // --- the message log (natives_codex §17.1, §17.2)

    /// Add a line to the message log in its default colour (240, 240, 240); the text is final (the `%` rule is
    /// already applied where §4.4 asks for it).
    fn print(&mut self, line: &[u8]);
    /// Remove every line of the log and reset its scrolling (`CodexConsole.Clear`).
    fn clear_log(&mut self);
    /// The clipboard's text, `None` without one (`echo *PASTE`).
    fn clipboard_text(&self) -> Option<Vec<u8>>;

    // --- party, controlled character, things (natives_misc §3.1, natives_thing §1–§4)

    /// The controlled character (the current player), `None` without one.
    fn controlled(&self) -> Option<Guid>;
    /// The first party member in slot order, `None` without one.
    fn first_party_member(&self) -> Option<Guid>;
    /// The party's current member (`console` rev 6 §7 `aura`, Q401: the member the party's last selection made
    /// the controlled character; the game's player character of `aura` and `dropcash`), `None` without one.
    fn party_current_member(&self) -> Option<Guid> {
        self.controlled()
    }
    /// Whether a thing with this id exists.
    fn thing_exists(&self, thing: Guid) -> bool;
    /// `Codex.THING_TYPE_*` of the thing (actor 0, player 7).
    fn thing_type(&self, thing: Guid) -> i32;
    /// The display name (the dump's `name`).
    fn display_name(&self, thing: Guid) -> Vec<u8>;
    /// The template name as the dump writes it (`tmpl`).
    fn template_name(&self, thing: Guid) -> Vec<u8>;
    /// The position.
    fn position(&self, thing: Guid) -> [f32; 3];
    /// The sector number (the dump's `sector`), `None` in no sector.
    fn sector(&self, thing: Guid) -> Option<i32>;
    /// The standing polygon as (sector number, index in that sector's surface list), `None`
    /// without one.
    fn standing_polygon(&self, thing: Guid) -> Option<(i32, i32)>;
    /// Set (true) or clear `THING_AF_INVUL` of the thing.
    fn set_invulnerable(&mut self, thing: Guid, on: bool);
    /// Award experience to the player as natives_misc §3.2 describes for an award, with the sign kept (a negative
    /// value lowers available and total experience).
    fn award_experience(&mut self, player: Guid, xp: i32);
    /// `mp save` §7: `None` unless this program hosts a network game in play; then the player of slot `slot`
    /// (its thing and slot name), `Some(None)` when the slot (0 … 7) is free or holds no player or is outside the
    /// slots.
    fn net_slot_player(&self, _slot: i64) -> Option<Option<(Guid, Vec<u8>)>> {
        None
    }
    /// `mp save` §7: only the player's experience to spend grows by `xp` (the total unchanged, no rank change,
    /// nothing sent).
    fn add_experience_to_spend(&mut self, _player: Guid, _xp: i32) {}
    /// The thing's money (the dump's `money` record).
    fn money(&self, thing: Guid) -> i32;
    /// Set the thing's money.
    fn set_money(&mut self, thing: Guid, money: i32);

    // --- templates

    /// Whether a template of this name exists (ASCII case ignored).
    fn template_exists(&self, name: &[u8]) -> bool;
    /// Create a thing of the template exactly as `SpawnThing` does with `at` as receiver; 0 when creation failed.
    fn spawn_at(&mut self, at: Guid, template: &[u8]) -> Guid;

    // --- the running chronicle (natives_seq §3, §4)

    /// Chronicle flag `bit` (0 … 1024; 1024 is a bit of its own, §11 item 4).
    fn chronicle_flag(&self, bit: usize) -> bool;
    /// Set or clear chronicle flag `bit` (0 … 1024).
    fn set_chronicle_flag(&mut self, bit: usize, on: bool);
    /// Number of locations of the running chronicle.
    fn num_locations(&self) -> i32;
    /// The location's name as `GetLocationName` gives it (0 ≤ loc < number of locations).
    fn location_name(&self, loc: i32) -> Vec<u8>;
    /// `ChangeScene` on a known location (natives_seq §4.4): its scene file becomes `scene` (at most 31 bytes).
    fn change_scene(&mut self, loc: i32, scene: &[u8]);
    /// `ChangeChronicle(file)` (natives_seq §6.2) when a chronicle file of that name exists: `true`; else `false`
    /// and nothing happens.
    fn change_chronicle(&mut self, file: &[u8]) -> bool;
    /// The `getcls` description of the location the user is in.
    fn cls_info(&self) -> ClsInfo;

    // --- §7 commands with a result

    /// `adddiscipline`: add the discipline (by name) to the thing (or take the instance it has) and set it to the
    /// stored level 1 (rev 5, Q246; the message's "level 2" counts from 1); its name, `None` when not added.
    fn add_discipline(&mut self, thing: Guid, name: &[u8]) -> Option<Vec<u8>>;
    /// `castdiscipline`: cast the thing's discipline; its name, `None` when the thing does not have it.
    fn cast_discipline(&mut self, thing: Guid, name: &[u8]) -> Option<Vec<u8>>;
    /// `autoswitchtest`: wield the first carried weapon that is not the wielded one; `None` when there is none, else
    /// whether the switch succeeded.
    fn switch_weapon(&mut self, thing: Guid) -> Option<bool>;
    /// `emit`: create template `testemitter` at the thing, with the particle name when given.
    fn emit(&mut self, thing: Guid, particle: Option<&[u8]>) -> Result<(), EmitError>;
    /// `playambient` / `playmusic`: start the stream; `false` when it could not be loaded.
    fn play_stream(&mut self, kind: StreamKind, name: &[u8]) -> bool;
    /// The text of a string-table key.
    fn string_text(&self, key: &[u8]) -> Vec<u8>;
    /// The thing's team and original team (`team`).
    fn team(&self, thing: Guid) -> (i32, i32);
    /// The scene totals (`totals`).
    fn totals(&self) -> Totals;
    /// A setting's value now.
    fn setting(&self, setting: Setting) -> f64;
    /// Carry out a request.
    fn apply(&mut self, effect: Effect);
}
