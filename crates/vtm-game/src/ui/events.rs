//! What one UI frame produces: pane events of the `ui` stream, sound requests,
//! music and requests to the rest of the game (new game, save, load, quit, console commands, ...).

/// `open` / `close` of a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PaneOp {
    Open,
    Close,
}

impl PaneOp {
    /// The `op` field of the `ui` stream.
    pub fn as_str(self) -> &'static str {
        match self {
            PaneOp::Open => "open",
            PaneOp::Close => "close",
        }
    }
}

/// The UI foley events the UI requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiSound {
    ButtonDepress,
    ButtonRelease,
    VolumeTest,
    /// A new discipline group.
    NewDiscipline,
}

impl UiSound {
    /// The `ui.nag` event name.
    pub fn event(self) -> &'static str {
        match self {
            UiSound::ButtonDepress => "BUTTONDEPRESS",
            UiSound::ButtonRelease => "BUTTONRELEASE",
            UiSound::VolumeTest => "VOLUMETEST",
            UiSound::NewDiscipline => "NEWDISCIPLINE",
        }
    }

    /// The sound the shipped `ui.nag` maps the event to.
    pub fn file(self) -> &'static str {
        match self {
            UiSound::ButtonDepress => "ui_buttonpress.wav",
            UiSound::ButtonRelease => "ui_buttonrelease.wav",
            UiSound::VolumeTest => "ui_chime.wav",
            // O `mp_screens_640x480` t 231: `ui_newdiscipline.wav`, volume 0.25.
            UiSound::NewDiscipline => "ui_newdiscipline.wav",
        }
    }

    /// Volume of the shipped mapping; every request is one 2D voice, loops 1, pan 0.
    pub fn volume(self) -> f32 {
        0.25
    }
}

/// Something the UI asks of the rest of the game. The UI has already done its own part (panes opened or closed).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// `mmQuitButton`: the program ends.
    Quit,
    /// `spNewButton` (directly or after the autosave warning): a new game starts.
    NewGame,
    /// `emQuitButton`: the running game ends; the main menu opens when the request is carried out at the end of the
    /// frame.
    EndGame,
    /// The input box OK of the save flow: save into `slot` with `title` (already cut to 119 characters).
    SaveGame { slot: u32, title: Vec<u8> },
    /// `spLoadLoadButton` / ENTER with a selected line.
    LoadGame { slot: u32 },
    /// A line for the message log (string-table key, e.g. `SPLOADSAVE_GAMESAVED`).
    MessageLog(String),
    /// ESCAPE gameplay key while a conversation runs: the conversation is aborted.
    AbortConversation,
    /// SPACE gameplay key while a conversation runs: the conversation is skipped.
    SkipConversation,
    /// A press on line `n` of the conversation pane's answer list `convResponse`.
    PickAnswer(usize),
    /// The console's Enter: run the line as a console command.
    ConsoleCommand(Vec<u8>),
    /// ESCAPE while the advancement screen is open: the advanced player goes back to its starting state
    /// and the screen stays open.
    AdvancementReset,
    /// ENTER while the advancement screen is open: as a click on `ADVokButton`.
    AdvancementOk,
    /// A party gameplay key in a running game; the party requests its own sounds.
    PartyKey(PartyKey),
    /// A client of a network game: the host placed the client's own player: the lobby
    /// screen has closed and the location's scene begins.
    NetEnter,
    /// A client of a network game leaves it for the lobby (`menus` §10.3.1 `emQuitButton`, `mp screens`
    /// §5.8): the running location is left and the lobby opens again in room mode. The session itself was left (or
    /// lost) before.
    NetLeave,
}

/// The party gameplay keys (default bindings, `party` §2.4–§2.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyKey {
    /// TAB: the next member becomes current.
    NextMember,
    /// G: the current player's follow flag toggles.
    Follow,
    /// A, N, E: the stance of every member (0 offensive, 1 neutral, 2 defensive).
    Stance(u8),
    /// F6, F7: the member of slot 0 or 1 becomes current.
    Slot(u8),
    /// R: the regroup button's press (Shift + R clears the follow flags, `party` §2.5 rev 5).
    Regroup { shift: bool },
    /// `1` … `6`: quick-cast key k selects quick slot k − 1 of the controlled member (`disciplines` §3.1,
    /// `hud` §4.2).
    Discipline(u8),
    /// F1 … F5: use the item of belt cell 0 … 4 of the controlled member.
    QuickUse(u8),
}

/// One output of a UI frame.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    /// A pane changed its open state; `pane` is the lowercased layout file stem.
    Pane {
        op: PaneOp,
        pane: String,
    },
    /// A UI sound request.
    Sound(UiSound),
    /// Play this music as the game's music stream, replacing the current one. The name is the layout's
    /// `music` value (lowercased, e.g. `redemptiontheme`); `mp3 use` §3 maps it to the file.
    Music(String),
    Request(Request),
    /// A pane whose fade-out ended in this frame is opened again in it: the `close`
    /// event of that fade's end, already handed out in this frame, is taken back (the stream has the `open` alone).
    FadeCloseUndone {
        pane: String,
    },
}

/// Receiver of the UI's sound requests (the sound system: voices and allocation are `mixer`'s, §8.3).
pub trait UiSoundSink {
    fn ui_sound(&mut self, sound: UiSound);
    fn music(&mut self, name: &str);
}

/// Hands the sound and music requests of a frame's events to a sink, in emission order.
pub fn forward_sounds(events: &[UiEvent], sink: &mut dyn UiSoundSink) {
    for e in events {
        match e {
            UiEvent::Sound(s) => sink.ui_sound(*s),
            UiEvent::Music(m) => sink.music(m),
            _ => {}
        }
    }
}
