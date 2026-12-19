//! The developer console: opening and closing, the input line, history, TAB completion and
//! the command interpreter.
//!
//! [`Console`] keeps the state of the console for the whole run of the program: whether it is open, the text of its edit field `consoleEdit`, the history and the
//! commands' own state. The engine routes to it:
//!
//! * the GRAVE gameplay key ([`Console::open_key`], §2): the pane `console.nui` opens in the frame of the key press
//!   (no sound; the pane is a dialog, menus §10.7);
//! * every typed character while the pane is open ([`Console::type_char`], §3): first the edit field's handling,
//!   then the console's reaction to Enter, ESCAPE, the GRAVE character, `[`, `]` and TAB;
//! * `CodexConsole.Execute` ([`Console::execute`], natives_codex §17.4).
//!
//! Every effect of a line is through [`ConsoleGame`] (`game`): the command's output lines go to the message log, its
//! requests to the game. The UI's pane hooks (`UiHost::console_recall`, `UiHost::console_complete`) can be served by
//! [`Console::recall`] and [`commands::complete`].

pub mod commands;
pub mod framerate;
pub mod game;
pub mod history;
pub mod line;

pub use commands::{NAMES, complete, lookup};
pub use game::{ClsInfo, ConsoleGame, Effect, EmitError, Setting, StreamKind, Switch, Totals};
pub use history::History;
pub use line::{Split, split};

use super::text::{CharEffect, Edit};
use commands::CommandState;

/// The result of interpreting a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A known command ran.
    Known,
    /// Unknown word: `Unrecognized command` was printed.
    Unknown,
    /// Empty line: nothing ran.
    Empty,
}

/// What a typed character did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharResult {
    /// The console is not open: the character is not the console's.
    NotOpen,
    /// The field handled it (and the console reacted, for `[`, `]`, TAB); the pane stays open.
    Edited,
    /// Enter: the line ran and the pane closed in this frame.
    Ran(Outcome),
    /// ESCAPE or the GRAVE character: the line was cleared and the pane closed, nothing ran.
    Closed,
}

/// The developer console.
#[derive(Clone, Debug)]
pub struct Console {
    open: bool,
    field: Edit,
    history: History,
    state: CommandState,
}

impl Default for Console {
    fn default() -> Self {
        Console::new()
    }
}

impl Console {
    /// The console is enabled with or without `-console`.
    pub fn new() -> Console {
        Console {
            open: false,
            field: Edit {
                has_enter: true,
                ..Edit::default()
            },
            history: History::new(),
            state: CommandState::default(),
        }
    }

    /// Whether the pane is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The text of the edit field.
    pub fn field(&self) -> &[u8] {
        &self.field.text
    }

    /// The history.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The GRAVE gameplay key while a game runs and no other pane takes the key: opens the pane. Whether it
    /// opened now.
    pub fn open_key(&mut self) -> bool {
        if self.open {
            return false;
        }
        self.open = true;
        true
    }

    /// Close the pane with the field cleared (ESCAPE, the GRAVE character; also when the UI closes it otherwise).
    pub fn close(&mut self) {
        self.field.text.clear();
        self.open = false;
    }

    /// A typed character while the pane is open: the field's handling (`clipboard` for Ctrl+V), then the
    /// console's reaction.
    pub fn type_char<G: ConsoleGame + ?Sized>(
        &mut self,
        c: u32,
        clipboard: Option<&[u8]>,
        game: &mut G,
    ) -> CharResult {
        if !self.open {
            return CharResult::NotOpen;
        }
        let effect = self.field.char(c, clipboard);
        match c {
            13 if effect == CharEffect::Enter => {
                let line = std::mem::take(&mut self.field.text);
                CharResult::Ran(self.execute_line(&line, game))
            }
            27 | 96 => {
                self.close();
                CharResult::Closed
            }
            91 | 93 => {
                if let Some(l) = self.recall(c as u8) {
                    self.field.text = l;
                }
                CharResult::Edited
            }
            9 => {
                if let Some(name) = complete(&self.field.text) {
                    let mut t = name.as_bytes().to_vec();
                    t.push(b' ');
                    self.field.text = t;
                }
                CharResult::Edited
            }
            _ => CharResult::Edited,
        }
    }

    /// `[` (91) or `]` (93): step the history selection and give the line to show; `None` with an empty
    /// history (the field then keeps the typed bracket) or for another character.
    pub fn recall(&mut self, ch: u8) -> Option<Vec<u8>> {
        match ch {
            b'[' => self.history.older().map(<[u8]>::to_vec),
            b']' => self.history.newer().map(<[u8]>::to_vec),
            _ => None,
        }
    }

    /// `CodexConsole.Execute(line)` (natives_codex §17.4): as a typed and confirmed line. `false` for an empty line
    /// and an unknown command, `true` for a known one.
    pub fn execute<G: ConsoleGame + ?Sized>(&mut self, line: &[u8], game: &mut G) -> bool {
        self.execute_line(line, game) == Outcome::Known
    }

    /// Enter: the line enters the history, the pane closes, the field is empty, then the line is interpreted.
    fn execute_line<G: ConsoleGame + ?Sized>(&mut self, line: &[u8], game: &mut G) -> Outcome {
        self.history.enter(line);
        self.close();
        self.interpret(line, game)
    }

    /// Interpret a line without touching history or pane.
    pub fn interpret<G: ConsoleGame + ?Sized>(&mut self, line: &[u8], game: &mut G) -> Outcome {
        match split(line) {
            Split::Empty => Outcome::Empty,
            Split::Command { word, argument } => match lookup(word) {
                Some(name) => {
                    commands::run(name, argument, &mut self.state, game);
                    Outcome::Known
                }
                None => {
                    game.print(b"Unrecognized command");
                    Outcome::Unknown
                }
            },
        }
    }
}
