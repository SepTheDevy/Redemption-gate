//! PC controls, including two editable shortcuts per command. Physical scan
//! codes make the on-screen defaults work across keyboard layouts.
use super::{canvas::*, *};
use serde::{Deserialize, Serialize};
const SHIFT: u16 = 256;
const CTRL: u16 = 512;
const ALT: u16 = 1024;
const PAGE: usize = 10;
#[allow(dead_code)] // the settings window draws it
mod book;
mod gestures;
pub(super) mod kinds;
mod saved;
#[allow(unused_imports)] // the window of the settings draws them
pub(super) use book::{Clash, Gap, Gesture, Kept, Line, Press, Settle};
use gestures::GESTURES;
use saved::Profile;
pub(super) use saved::Set;

/// The new key set. Where the sets of before differ, `saved` says so.
/// The last column is the set that follows the first Mines release.
macro_rules! bind {
    ($($id:ident: ($section:literal,$name:literal,$primary:literal,$alt:literal,$old:literal)),+ $(,)?)=>{
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        pub(super) enum Bind {$($id),+}
        impl Bind {
            pub const ALL:&[Self]=&[$(Self::$id),+];
            fn info(self)->(&'static str,&'static str,&'static str,&'static str,&'static str) {
                match self {$(Self::$id=>($section,$name,$primary,$alt,$old)),+}
            }
        }
    };
}
bind! {
    Camera:("Camera","Toggle tactical view","O","","F6"),
    Forward:("Camera","Pan forward","W","UP","UP"),
    Backward:("Camera","Pan back","S","DOWN","DOWN"),
    Left:("Camera","Pan left","A","LEFT","LEFT"),
    Right:("Camera","Pan right","D","RIGHT","RIGHT"),
    RotateLeft:("Camera","Rotate left","Q","DELETE","DELETE"),
    RotateRight:("Camera","Rotate right","E","END","END"),
    ZoomIn:("Camera","Zoom in","PRIOR","","PRIOR"),
    ZoomOut:("Camera","Zoom out","NEXT","","NEXT"),
    Home:("Camera","Center on the leader","HOME","","HOME"),
    Highlight:("World","Highlight characters","GRAVE","","GRAVE"),
    Labels:("World","Hold for items and details","LMENU","RMENU","LMENU"),
    Cones:("World","Show sneak cones","LSHIFT","RSHIFT","LSHIFT"),
    Prepare:("World","Prepare main attack","LCONTROL","RCONTROL","LCONTROL"),
    Sneak:("World","Hide or reveal","C","","SHIFT+C"),
    Tackle:("World","Tackle","V","","SHIFT+V"),
    Throw:("World","Throw dagger or spear","X","","SHIFT+X"),
    Swap:("World","Toggle melee / ranged","F","","SHIFT+F"),
    Dual:("World","Toggle off-hand dagger","R","","SHIFT+R"),
    Sheathe:("World","Sheathe / draw weapon","U","","U"),
    End:("World","End turn / take all / hurry foes","SPACE","","SPACE"),
    Step:("World","Toggle exploration turns","SHIFT+SPACE","","SHIFT+SPACE"),
    Party:("World","Link or detach follow camera","G","","SHIFT+G"),
    Sheet:("Panels","Character","N","","SHIFT+N"),
    Inventory:("Panels","Bag","I","","I"),
    PartyView:("Panels","Party","TAB","","SHIFT+TAB"),
    Skills:("Panels","Moves","SHIFT+K","","K"),
    Powers:("Panels","Powers","K","B","SHIFT+B"),
    Reactions:("Panels","Defenses","L","","SHIFT+L"),
    PlanRound:("Panels","Combine moves","CTRL+K","","SHIFT+K"),
    Journal:("Panels","Journal","J","","J"),
    Map:("Panels","Map","M","","M"),
    Resolve:("Panels","Willpower and resources","P","","SHIFT+P"),
    History:("Panels","Log","SHIFT+L","","L"),
    Camp:("Panels","Storage","SHIFT+I","","SHIFT+I"),
    Keys:("Panels","Controls","F11","","F11"),
    QuickSave:("Interface","Quicksave","F5","","F5"),
    QuickLoad:("Interface","Quickload","F8","F9","F9"),
    Examine:("Interface","Examine / pin tooltip","T","","N"),
    Focus:("Interface","Back to the active person","SHIFT+F1","","SHIFT+HOME"),
    Person1:("Party","First person","F1","","SHIFT+F1"),
    Person2:("Party","Second person","F2","","SHIFT+F2"),
    Person3:("Party","Third person","F3","","SHIFT+F3"),
    Person4:("Party","Fourth person","F4","","SHIFT+F4"),
    Belt1:("Interface","Use the first belt item","SHIFT+F2","","F2"),
    Belt2:("Interface","Use the second belt item","SHIFT+F3","","F3"),
    Belt3:("Interface","Use the third belt item","SHIFT+F4","","F4"),
    Previous:("Interface","Previous foe","LBRACKET","","LBRACKET"),
    Next:("Interface","Next foe","RBRACKET","","TAB"),
    HideUi:("Interface","Toggle interface","F10","","F10"),
    Slot1:("Hotbar","Slot 1    Strike","1","NUMPAD1","A"),
    Slot2:("Hotbar","Slot 2    Head strike","2","NUMPAD2","H"),
    Slot3:("Hotbar","Slot 3    Great blow","3","NUMPAD3","G"),
    Slot4:("Hotbar","Slot 4    Bow","4","NUMPAD4","B"),
    Slot5:("Hotbar","Slot 5    Holy water","5","NUMPAD5","V"),
    Slot6:("Hotbar","Slot 6    Stake","6","NUMPAD6","T"),
    Slot7:("Hotbar","Slot 7    Parry","7","NUMPAD7","P"),
    Slot8:("Hotbar","Slot 8    Dodge","8","NUMPAD8","D"),
    Slot9:("Hotbar","Slot 9    Scout or approach","9","NUMPAD9","W"),
    Slot10:("Hotbar","Slot 10   Next foe","0","NUMPAD0","0"),
    Slot11:("Hotbar","Slot 11   Heal","MINUS","","Q"),
    Slot12:("Hotbar","Slot 12   Interact","EQUALS","","F"),
    Slot13:("Hotbar","Slot 13","","",""),
    Slot14:("Hotbar","Slot 14","","",""),
    Undo:("Hotbar","Undo the last change of the bar","CTRL+Z","","CTRL+Z"),
    Interact:("World","Interact","Z","",""),
    Scout:("World","Scout or approach","Y","",""),
    Heal:("World","Heal","SHIFT+H","",""),
    Hurry:("World","Hurry foes","H","","SHIFT+H"),
    Supplies:("Mines","Find supplies","SHIFT+O","","O"),
    Route:("Mines","Follow the objective","CTRL+J","","CTRL+J"),
    Recent:("Panels","Toggle recent rolls","CTRL+H","","CTRL+H"),
    Torch:("Mines","Torch","SHIFT+X","","X"),
    Antidote:("Mines","Cure fever","SHIFT+Z","","Z"),
    Aim:("Mines","Take aim","SHIFT+A","","Y"),
    Run:("Mines","Full run","SHIFT+S","","S"),
    Delay:("Mines","Delay turn","SHIFT+E","","E"),
    Retry:("Mines","Retry checkpoint","CTRL+R","","R"),
    Help:("Mines","Help","F12","","F1"),
    Block:("Mines","Full block","SHIFT+D","","SHIFT+D"),
    Proceed:("Mines","Use primary / follow-up","ENTER","NUMPADENTER","ENTER"),
    Multi:("Mines","Parry and strike","SHIFT+1","","SHIFT+1"),
    Riposte:("Mines","Parry and riposte","SHIFT+2","","SHIFT+2"),
    Hail:("Mines","Hail of two arrows","SHIFT+4","","SHIFT+4"),
    Spend:("Mines","Willpower success","SHIFT+W","","SHIFT+W"),
    Pain:("Mines","Ignore wound penalties","CTRL+P","","CTRL+P"),
    Fullscreen:("Display","Toggle fullscreen","ALT+ENTER","ALT+NUMPADENTER","ALT+ENTER"),
    Borderless:("Display","Toggle borderless","ALT+SHIFT+ENTER","ALT+SHIFT+NUMPADENTER","ALT+SHIFT+ENTER"),
    LightLab:("Display","World lighting","F7","","F7"),
    AddRow:("Display","Add hotbar row","CTRL+EQUALS","","CTRL+EQUALS"),
    LessRow:("Display","Remove hotbar row","CTRL+MINUS","","CTRL+MINUS"),
    Lock:("Display","Lock or edit hotbar","CTRL+L","","CTRL+L"),
    CycleBar:("Display","Next hotbar tab","CTRL+TAB","","CTRL+TAB"),
    Bigger:("Display","Enlarge icons and tabs","CTRL+UP","","CTRL+UP"),
    Smaller:("Display","Shrink icons and tabs","CTRL+DOWN","","CTRL+DOWN"),
    TiltUp:("Camera","Tilt up","SHIFT+PRIOR","","SHIFT+PRIOR"),
    TiltDown:("Camera","Tilt down","SHIFT+NEXT","","SHIFT+NEXT"),
    WalkKeys:("World","WASD walks or pans","CTRL+W","","CTRL+W"),
    Formation:("Party","Next formation","CTRL+G","","CTRL+G"),
}
fn code(name: &str) -> u16 {
    name.split('+')
        .map(|s| match s {
            "SHIFT" => SHIFT,
            "ALT" => ALT,
            "CTRL" => CTRL,
            "" => 0,
            _ => u16::from(Dik::from_key_name(s).expect("known default binding").0),
        })
        .fold(0, |v, n| v | n)
}
fn label(c: u16) -> String {
    if c == 0 {
        return String::new();
    }
    let mut name = String::new();
    if c & CTRL != 0 {
        name.push_str("Ctrl+");
    }
    if c & ALT != 0 {
        name.push_str("Alt+");
    }
    if c & SHIFT != 0 {
        name.push_str("Shift+");
    }
    if let Some(sign) = Dik(c as u8).sign() {
        name.push(sign);
        return name;
    }
    let key = match Dik(c as u8) {
        Dik::SPACE => "Space",
        Dik::RETURN => "Enter",
        Dik::TAB => "Tab",
        Dik::LCONTROL => "Ctrl",
        Dik::RCONTROL => "R Ctrl",
        Dik::LSHIFT => "Shift",
        Dik::RSHIFT => "R Shift",
        Dik::LMENU => "Alt",
        Dik::RMENU => "R Alt",
        Dik::PRIOR => "PgUp",
        Dik::NEXT => "PgDn",
        Dik::HOME => "Home",
        Dik::UP => "Up",
        Dik::DOWN => "Down",
        Dik::LEFT => "Left",
        Dik::RIGHT => "Right",
        Dik::DELETE => "Del",
        Dik::END => "End",
        Dik::NUMPADENTER => "Num Enter",
        Dik::BACK => "Backspace",
        Dik::CAPITAL => "Caps Lock",
        Dik::NUMLOCK => "Num Lock",
        k => k.name().unwrap_or("?"),
    };
    if let Some(n) = key.strip_prefix("NUMPAD") {
        name.push_str("Num ");
        name.push_str(n);
    } else if (key.len() > 3 || key == "UP") && !key.contains(|c: char| c.is_ascii_lowercase()) {
        // "PAUSE" is how the file calls it. On a key stands "Pause".
        name.push_str(&key[..1]);
        name.push_str(&key[1..].to_ascii_lowercase());
    } else {
        name.push_str(key);
    }
    name
}
/// How many places of the bar a key can press, the upper row.
pub(super) const PLACES: usize = 14;
/// Commands that have a key and no function yet. They do nothing and stay
/// off the list of keys.
/// Hurry waits for the enemy turn to read it.
pub(super) const WAITING: &[Bind] = &[Bind::Hurry];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Reaction {
    #[default]
    Ask,
    Parry,
    Dodge,
    Block,
}
/// What happens when a foe attacks and nothing else stops the fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Habit {
    Ask,
    Auto(Reaction),
    Never,
}
impl Reaction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask before each attack",
            Self::Parry => "Auto parry",
            Self::Dodge => "Auto dodge",
            Self::Block => "Auto block",
        }
    }
    pub fn defense(self) -> Option<Defense> {
        match self {
            Self::Ask => None,
            Self::Parry => Some(Defense::Parry(0)),
            Self::Dodge => Some(Defense::Dodge(0)),
            Self::Block => Some(Defense::Block(0)),
        }
    }
}
impl Bind {
    /// Stable portrait order in the world and on every character page.
    pub(in crate::gate) const PEOPLE: [Self; 4] =
        [Self::Person1, Self::Person2, Self::Person3, Self::Person4];

    pub fn slot(self) -> Option<usize> {
        (self as usize)
            .checked_sub(Self::Slot1 as usize)
            .filter(|&n| n < 12)
    }
    /// The place on the new bar this command presses, 0 to 13.
    pub fn place(self) -> Option<usize> {
        (self as usize)
            .checked_sub(Self::Slot1 as usize)
            .filter(|&n| n < PLACES)
    }
    pub fn numbered(n: usize) -> Self {
        Self::ALL[Self::Slot1 as usize + n]
    }
}
#[derive(Default)]
pub(super) struct Keys {
    profile: Profile,
    bindings: Vec<[u16; 2]>,
    pub query: String,
    pub mouse: bool,
    pub editing: bool,
    pub listen: Option<(Bind, usize)>,
    pub offset: usize,
    pub msg: String,
    pub modifiers: u16,
    /// A text field has the keyboard, so held keys mean nothing to the game.
    pub quiet: bool,
    /// Keys the interface has used. Held on, they mean nothing to the game.
    pub taken: Vec<Dik>,
    /// Set by the new screen. The number keys then press the places of the new
    /// bar; until then they drive the old one.
    pub places: bool,
}
impl Keys {
    pub fn primary(&self, b: Bind) -> u16 {
        self.bindings[b as usize][0]
    }
    pub fn reaction(&self) -> Reaction {
        self.profile.reaction
    }
    /// The old screen knows no Never, so it only counts on the new one.
    pub fn habit(&self) -> Habit {
        match self.profile.reaction {
            _ if self.places && self.profile.never => Habit::Never,
            Reaction::Ask => Habit::Ask,
            r => Habit::Auto(r),
        }
    }
    pub fn next_habit(&self) -> Habit {
        match self.habit() {
            Habit::Ask if self.profile.usual == Reaction::Ask => Habit::Auto(Reaction::Dodge),
            Habit::Ask => Habit::Auto(self.profile.usual),
            Habit::Auto(_) => Habit::Never,
            Habit::Never => Habit::Ask,
        }
    }
    fn set_habit(&mut self, habit: Habit) {
        self.profile.never = habit == Habit::Never;
        self.profile.reaction = match habit {
            Habit::Auto(r) => r,
            _ => Reaction::Ask,
        };
        if self.profile.reaction != Reaction::Ask {
            self.profile.usual = self.profile.reaction;
        }
        self.profile.kinds = [None; 4];
    }
    pub fn override_plan(&self, b: Bind) -> Option<Plan> {
        if self.places_live() {
            return None;
        }
        self.profile.hotbar[b.slot()?]
    }
    /// The letters of the Mines set are fixed attacks and stay so.
    pub fn places_live(&self) -> bool {
        self.places && self.profile.set != Set::Mines
    }
    /// The key printed on a place of the new bar, 0 to 27.
    #[allow(dead_code)] // the new screen prints it
    pub fn place_key(&self, n: usize) -> String {
        if n < PLACES && self.places_live() {
            self.raw_name(Bind::numbered(n))
        } else {
            String::new()
        }
    }
    /// Hints ask for the old slots. Once those are places, the command that
    /// took over the job is meant.
    fn stand_in(&self, b: Bind) -> Bind {
        match b {
            Bind::Slot9 if self.places_live() => Bind::Scout,
            Bind::Slot10 if self.places_live() => Bind::Next,
            Bind::Slot11 if self.places_live() => Bind::Heal,
            Bind::Slot12 if self.places_live() => Bind::Interact,
            _ => b,
        }
    }
    /// What the player had tied to the twelve number keys of the old bar.
    pub fn old_slots(&self) -> [Option<Plan>; 12] {
        self.profile.hotbar
    }
    pub fn description(&self, b: Bind) -> String {
        if let Some(n) = b.place().filter(|_| self.places_live()) {
            return format!("Place {}", n + 1);
        }
        if let Some(Plan::Series(series)) = self.override_plan(b) {
            format!("Slot {}    {}", b.slot().unwrap() + 1, series.name())
        } else if let Some((_, name, _, _)) = self.override_plan(b).and_then(maneuvers::entry) {
            format!("Slot {}    {name}", b.slot().unwrap() + 1)
        } else if let Some(name) = book::plain(b).filter(|_| self.places) {
            name.to_owned()
        } else {
            b.info().1.to_owned()
        }
    }
    pub fn name(&self, b: Bind) -> String {
        self.raw_name(self.stand_in(b))
    }
    fn raw_name(&self, b: Bind) -> String {
        let pair = self.bindings[b as usize];
        label(if pair[0] == 0 { pair[1] } else { pair[0] })
    }
    /// The key that shows details, to name in a hint. None once it is cleared.
    pub fn details(&self) -> Option<String> {
        Some(self.name(Bind::Labels)).filter(|key| !key.is_empty())
    }
    // Hotbar hints refer to the actual command, even when its original slot
    // was replaced or unbound. The hotbar itself still shows the physical key.
    pub fn hint(&self, b: Bind) -> String {
        let b = self.stand_in(b);
        if self.places_live() && b.place().is_some() {
            return "Click".into();
        }
        let s = self.name(b);
        if self.override_plan(b).is_none() && !s.is_empty() {
            return s;
        }
        let equivalent = match b {
            Bind::Slot1 => Plan::Single(Attack::Strike),
            Bind::Slot4 => Plan::Single(Attack::Shot),
            Bind::Slot7 => Plan::Guard(Defense::Parry(0)),
            Bind::Slot8 => Plan::Guard(Defense::Dodge(0)),
            Bind::Slot11 => Plan::Salve,
            _ => return "Click".into(),
        };
        (0..12)
            .map(Bind::numbered)
            .find(|&slot| {
                self.override_plan(slot) == Some(equivalent) && !self.name(slot).is_empty()
            })
            .map_or_else(|| "Menu".into(), |slot| self.name(slot))
    }
    pub fn lookup(&self, k: Dik) -> Option<Bind> {
        let c = self.chord(k);
        self.bindings
            .iter()
            .position(|v| v.contains(&c))
            .map(|n| Bind::ALL[n])
            // Alt expands the tooltip. Keep it held while pinning unless
            // someone explicitly assigned that combination to another key.
            .or_else(|| {
                (self.alt() && self.bindings[Bind::Examine as usize].contains(&(c & !ALT)))
                    .then_some(Bind::Examine)
            })
    }
    pub fn down(&self, i: &Input, b: Bind) -> bool {
        self.held_binding(i, b, |_| true)
    }

    fn held_binding(&self, i: &Input, b: Bind, allow: impl Fn(Dik) -> bool) -> bool {
        self.bindings[b as usize].iter().any(|&v| {
            let key = Dik(v as u8);
            v != 0
                && allow(key)
                && !self.quiet
                && !self.taken.contains(&key)
                && i.key_down(key)
                && (self.chord(key) == v
                    || (v < 256 && matches!(b, Bind::Labels | Bind::Cones | Bind::Prepare)))
        })
    }
    /// Directions follow the player's bindings, including modifiers and
    /// conflict resolution. Arrows always pan, even with direct walking on.
    pub fn directions(&self, input: &Input, walking: bool, for_hero: bool) -> [f32; 2] {
        let held = |b| {
            f32::from(self.held_binding(input, b, |key| {
                let arrow = matches!(key, Dik::UP | Dik::DOWN | Dik::LEFT | Dik::RIGHT);
                (walking && !arrow) == for_hero
            }))
        };
        [
            held(Bind::Forward) - held(Bind::Backward),
            held(Bind::Right) - held(Bind::Left),
        ]
    }
    /// Wait for a fresh press after a movement was interrupted.
    pub fn release_directions(&mut self, input: &Input) {
        for b in [Bind::Forward, Bind::Backward, Bind::Left, Bind::Right] {
            for &v in &self.bindings[b as usize] {
                let key = Dik(v as u8);
                if v != 0
                    && !matches!(key, Dik::UP | Dik::DOWN | Dik::LEFT | Dik::RIGHT)
                    && input.key_down(key)
                    && !self.taken.contains(&key)
                {
                    self.taken.push(key);
                }
            }
        }
    }

    pub fn walk_bound(&self) -> bool {
        [Bind::Forward, Bind::Backward, Bind::Left, Bind::Right]
            .into_iter()
            .all(|b| {
                self.bindings[b as usize].iter().any(|&v| {
                    v != 0 && !matches!(Dik(v as u8), Dik::UP | Dik::DOWN | Dik::LEFT | Dik::RIGHT)
                })
            })
    }

    pub fn shifted(&self) -> bool {
        self.modifiers & SHIFT != 0
    }
    pub fn ctrl(&self) -> bool {
        self.modifiers & CTRL != 0
    }
    pub fn alt(&self) -> bool {
        self.modifiers & ALT != 0
    }
    pub fn update_modifier(&mut self, k: Dik, down: bool) {
        let n = match k {
            Dik::LSHIFT | Dik::RSHIFT => SHIFT,
            Dik::LCONTROL | Dik::RCONTROL => CTRL,
            Dik::LMENU | Dik::RMENU => ALT,
            _ => return,
        };
        if down {
            self.modifiers |= n;
        } else {
            self.modifiers &= !n;
        }
    }
    fn chord(&self, k: Dik) -> u16 {
        let mut value = self.modifiers;
        match k {
            Dik::LSHIFT | Dik::RSHIFT => value &= !SHIFT,
            Dik::LCONTROL | Dik::RCONTROL => value &= !CTRL,
            Dik::LMENU | Dik::RMENU => value &= !ALT,
            _ => {}
        }
        value | u16::from(k.0)
    }
    fn filtered(&self) -> Vec<Bind> {
        let query = self.query.to_ascii_lowercase();
        Bind::ALL
            .iter()
            .copied()
            .filter(|&b| {
                let section = b.info().0;
                let name = self.description(b);
                let [a, z] = self.bindings[b as usize];
                !WAITING.contains(&b)
                    && format!("{section} {name} {} {}", label(a), label(z))
                        .to_ascii_lowercase()
                        .contains(&query)
            })
            .collect()
    }
    // The list and CONTROLS.md name the default key for details. Show the one
    // that is set, or leave the sentence out when there is none.
    fn effect(&self, text: &str) -> String {
        match (text.split_once(" Hold Alt for "), self.details()) {
            (Some((start, what)), Some(key)) => format!("{start} Hold {key} for {what}"),
            (Some((start, _)), None) => start.into(),
            (None, _) => text.into(),
        }
    }
    pub fn gestures(&self) -> impl Iterator<Item = (&'static str, &'static str, String)> + '_ {
        let query = self.query.to_ascii_lowercase();
        GESTURES
            .iter()
            .map(|&(section, action, effect)| (section, action, self.effect(effect)))
            .filter(move |(section, action, effect)| {
                query.is_empty()
                    || format!("{section} {action} {effect}")
                        .to_ascii_lowercase()
                        .contains(&query)
            })
    }
    pub fn scroll(&mut self, n: i32) {
        let count = if self.mouse {
            self.gestures().count()
        } else {
            self.filtered().len()
        };
        self.offset = (self.offset as i32 + n).clamp(0, count.saturating_sub(PAGE) as i32) as usize;
    }
}

impl Gate {
    pub(super) fn set_slot(&mut self, n: usize, p: Option<Plan>) {
        self.keys.profile.hotbar[n] = p;
        self.keys.persist(self.saves.as_deref());
        self.hud.assigning = None;
        self.hud.bar_message = if p.is_some() {
            format!(
                "Assigned {} to {}.",
                self.keys.description(Bind::numbered(n)),
                self.keys.name(Bind::numbered(n))
            )
        } else {
            format!("Restored {}.", self.keys.description(Bind::numbered(n)))
        };
    }
    pub(super) fn preset(&mut self, set: Set) {
        self.keys.choose(set);
        self.keys.msg = format!("{} selected. Click a shortcut to change it.", set.label());
        self.keys.persist(self.saves.as_deref());
    }
    /// From now on attacks are answered like this.
    pub(super) fn choose_habit(&mut self, habit: Habit) {
        self.keys.set_habit(habit);
        self.keys.persist(self.saves.as_deref());
        self.message(match habit {
            Habit::Ask => "Defense: ask before each attack.".into(),
            Habit::Never => "Defense: never. Attacks are taken without a question.".into(),
            Habit::Auto(r) => format!("Defense by itself: {}.", r.label().to_lowercase()),
        });
    }
    pub(super) fn cycle_reaction(&mut self) {
        if self.keys.places {
            return self.choose_habit(self.keys.next_habit());
        }
        self.keys.profile.reaction = match self.keys.reaction() {
            Reaction::Ask => Reaction::Parry,
            Reaction::Parry => Reaction::Dodge,
            Reaction::Dodge => Reaction::Block,
            Reaction::Block => Reaction::Ask,
        };
        self.keys.persist(self.saves.as_deref());
        self.message(format!(
            "Defensive maneuvers   /   {}",
            self.keys.reaction().label()
        ));
    }
    pub(super) fn listen(&mut self, b: Bind, col: usize) {
        self.keys.listen = Some((b, col));
        self.keys.editing = false;
        self.keys.msg = "Press a key or combination. Backspace clears it. Esc cancels.".into();
    }
    pub(super) fn capture_key(&mut self, k: Dik, down: bool) {
        let Some((b, col)) = self.keys.listen else {
            return;
        };
        let modifier = matches!(
            k,
            Dik::LCONTROL | Dik::RCONTROL | Dik::LMENU | Dik::RMENU | Dik::LSHIFT | Dik::RSHIFT
        );
        if down == modifier {
            return;
        }
        self.keys.listen = None;
        if k == Dik::ESCAPE {
            self.keys.msg = "Binding cancelled.".into();
            return;
        }
        let key = if k == Dik::BACK {
            0
        } else {
            self.keys.chord(k)
        };
        if book::reserved(k, key) {
            self.keys.msg = "This shortcut is reserved by the system.".into();
            return;
        }
        let moved = self
            .keys
            .bindings
            .iter()
            .position(|v| key != 0 && v.contains(&key))
            .map(|n| Bind::ALL[n]);
        self.keys.assign(b, col, key);
        self.keys.msg = if let Some(prev) = moved
            && prev != b
        {
            format!(
                "{} moved from {} to {}.",
                label(key),
                prev.info().1,
                b.info().1
            )
        } else if key == 0 {
            "Binding cleared.".into()
        } else {
            format!("{} is now {}.", b.info().1, label(key))
        };
        self.keys.persist(self.saves.as_deref());
    }
    pub(super) fn key_panel(&self, c: &mut Canvas) {
        let k = &self.keys;
        c.panel([105, 32, 1070, 656]);
        c.txt(139, 85, "Keyboard and mouse", SILVER, DISPLAY);
        c.button(
            [431, 55, 205, 40],
            if k.mouse {
                "Keyboard shortcuts"
            } else {
                "Mouse gestures"
            },
            Action::Gestures,
            k.mouse,
        );
        for (i, set) in Set::ALL.into_iter().enumerate() {
            c.button(
                [646 + 152 * i as i32, 55, 146, 40],
                set.label(),
                Action::Preset(set),
                k.profile.set == set,
            );
        }
        c.button([1107, 55, 43, 40], "x", Action::Close, false);
        c.line((137, 109), (1145, 109), EDGE);
        let search = [139, 124, 449, 35];
        let hot = c.zone(search, Action::Search);
        c.rect(search, INK);
        c.border(search, if k.editing || hot { SILVER } else { EDGE });
        let find = if k.editing {
            format!("{}|", k.query)
        } else if k.query.is_empty() {
            if k.mouse {
                "Search gestures..."
            } else {
                "Search actions or keys..."
            }
            .into()
        } else {
            k.query.clone()
        };
        c.txt(154, 147, &find, if k.editing { IVORY } else { DIM }, BODY);
        c.button([594, 124, 72, 35], "Clear", Action::ClearKeys, false);
        let len = if k.mouse {
            c.txt(698, 148, "Mouse gestures", SILVER, BODY);
            for (i, (section, gesture, effect)) in
                k.gestures().skip(k.offset).take(PAGE).enumerate()
            {
                let y = 172 + 38 * i as i32;
                if i % 2 == 0 {
                    c.rect([137, y, 1008, 38], 0xff242126);
                }
                c.txt(152, y + 24, section, DIM, BODY);
                c.txt(279, y + 24, gesture, SILVER, BODY);
                c.txt(595, y + 24, &c.fit(&effect, BODY, 535), IVORY, BODY);
            }
            k.gestures().count()
        } else {
            c.center(804, 148, "Primary", SILVER, BODY);
            c.center(1019, 148, "Secondary", SILVER, BODY);
            let list = k.filtered();
            for (i, &b) in list.iter().skip(k.offset).take(PAGE).enumerate() {
                let section = b.info().0;
                let name = k.description(b);
                let y = 172 + 38 * i as i32;
                if i % 2 == 0 {
                    c.rect([137, y, 1008, 38], 0xff242126);
                }
                c.txt(152, y + 24, section, DIM, BODY);
                c.txt(279, y + 24, &name, IVORY, BODY);
                for col in 0..2 {
                    let v = k.bindings[b as usize][col];
                    let listen = k.listen == Some((b, col));
                    let text = if listen {
                        "Press a key...".to_owned()
                    } else if v == 0 {
                        "-".to_owned()
                    } else {
                        label(v)
                    };
                    c.button(
                        [703 + 215 * col as i32, y + 2, 202, 34],
                        &text,
                        Action::Rebind(b, col),
                        listen,
                    );
                }
            }
            list.len()
        };
        if len == 0 {
            c.center(640, 341, "No matches", DIM, TITLE);
        }
        let count = format!(
            "{} - {}   /   {len} {}",
            (k.offset + 1).min(len),
            (k.offset + PAGE).min(len),
            if k.mouse { "gestures" } else { "commands" }
        );
        c.button([142, 565, 125, 35], "Previous", Action::Scroll(-10), false);
        c.center(640, 588, &count, DIM, BODY);
        c.button([1014, 565, 125, 35], "Next", Action::Scroll(10), false);
        let tip = if k.mouse {
            "Mouse gestures are fixed. Choose Keyboard shortcuts to change individual keys."
        } else if k.msg.is_empty() {
            "Click a shortcut to rebind it. Selecting a preset restores all of its defaults."
        } else {
            &k.msg
        };
        c.center(640, 628, &c.fit(tip, BODY, 1000), MINT, BODY);
        c.center(640,656,"Click to interact    /    Right-click to inspect or cancel    /    Wheel to zoom    /    Middle drag to orbit    /    Esc to close",SILVER,BODY);
    }
    /// The people of the company in an order that does not change when the
    /// player takes control of another one.
    pub(super) fn members(&self) -> Vec<Person> {
        let party = &self.campaign.party;
        let mut all = vec![party.lead];
        all.extend(party.others.iter().map(|m| m.person));
        all.sort();
        all
    }
    fn member_key(&self, n: usize) -> Option<Action> {
        let person = *self.members().get(n)?;
        Some(if person == self.campaign.party.lead {
            Action::Recenter
        } else {
            Action::Focus(person)
        })
    }
    pub(super) fn bound_key(&self, k: Dik) -> Option<Action> {
        use Bind::*;
        if k == Dik::ESCAPE {
            return Some(Action::Close);
        }
        let b = self.keys.lookup(k)?;
        if let Fullscreen | Borderless = b {
            let mode = if b == Fullscreen {
                Mode::Fullscreen
            } else {
                Mode::Borderless
            };
            return Some(Action::Screen(if self.settings.mode == mode {
                Mode::Windowed
            } else {
                mode
            }));
        }
        let panel = match b {
            Sheet | PartyView => Some(Panel::Sheet),
            Inventory => Some(Panel::Inventory),
            Skills => Some(Panel::Maneuvers(if self.phase == Phase::React {
                1
            } else {
                0
            })),
            Reactions => Some(Panel::Maneuvers(1)),
            PlanRound => Some(Panel::Planner),
            Powers => Some(Panel::Maneuvers(3)),
            Resolve => Some(Panel::Maneuvers(4)),
            Journal => Some(Panel::Journal),
            Map => Some(Panel::Map),
            History => Some(Panel::Log),
            Camp => Some(Panel::Camp),
            Keys | Help => Some(Panel::Keys),
            _ => None,
        };
        if let Some(panel) = panel {
            return Some(Action::Open(panel));
        }
        if self.panel == Panel::World
            && let Some(p) = self.keys.override_plan(b)
        {
            return Some(Action::Plan(p));
        }
        let a = match b {
            QuickSave => Action::Save,
            QuickLoad => Action::Load,
            Examine => Action::Examine,
            Retry => Action::Restart,
            Proceed | End if self.phase == Phase::Defeat => Action::Restart,
            Proceed | End if self.panel == Panel::Victory => Action::Close,
            Proceed if self.panel == Panel::Planner => Action::Compose(planner::Edit::Declare),
            Proceed if matches!(self.panel, Panel::Targeting(..)) => Action::ConfirmAttack,
            Previous if matches!(self.panel, Panel::Targeting(..)) => Action::Previous,
            Next if matches!(self.panel, Panel::Targeting(..)) => Action::Next,
            Previous if self.panel == Panel::Planner => Action::Compose(planner::Edit::Target(-1)),
            Next if self.panel == Panel::Planner => Action::Compose(planner::Edit::Target(1)),
            Proceed | End | Slot12 | Interact if matches!(self.panel, Panel::Loot(_)) => {
                Action::Take(None)
            }
            Left if matches!(self.panel, Panel::Inventory | Panel::Examine(_)) => {
                Action::Rotate(-20)
            }
            Right if matches!(self.panel, Panel::Inventory | Panel::Examine(_)) => {
                Action::Rotate(20)
            }
            LightLab if matches!(self.panel, Panel::World | Panel::Menu) => {
                Action::Light(lighting::Edit::Open)
            }
            _ if self.panel != Panel::World => return None,
            _ if WAITING.contains(&b) => return None,
            b if self.keys.places_live() && b.place().is_some() => {
                Action::Bar(ui::hotbar::Edit::Press(b.place()?))
            }
            Person1 => return self.member_key(0),
            Person2 => return self.member_key(1),
            Person3 => return self.member_key(2),
            Person4 => return self.member_key(3),
            AddRow => Action::Adjust(Adjust::Rows(1)),
            LessRow => Action::Adjust(Adjust::Rows(-1)),
            Bigger => Action::Adjust(Adjust::Scale(1)),
            Smaller => Action::Adjust(Adjust::Scale(-1)),
            Lock => Action::Adjust(Adjust::Lock),
            CycleBar => Action::Tab(bar::next_tab(self.settings.tab)),
            Camera => Action::Tactical,
            Home | Focus => Action::Recenter,
            Highlight => Action::Highlight,
            Sneak => Action::Plan(Plan::Hide),
            Tackle => Action::Select(Attack::Tackle),
            Throw
                if self.can_open(Attack::Throw)
                    || self.target.is_some_and(|i| self.possible(Attack::Throw, i)) =>
            {
                Action::Select(Attack::Throw)
            }
            Throw => Action::Open(Panel::Maneuvers(2)),
            Swap => Action::Plan(Plan::Swap),
            Dual => Action::Plan(Plan::Dual),
            Sheathe => Action::Plan(Plan::Sheathe),
            Step => Action::ToggleTurns,
            End => Action::End,
            Party => Action::Group,
            WalkKeys => Action::WalkKeys,
            Formation => Action::Formation(self.settings.taste.formation.next()),
            Belt1 => Action::Item(self.campaign.belt[0]),
            Belt2 => Action::Item(self.campaign.belt[1]),
            Belt3 => Action::Item(self.campaign.belt[2]),
            Next | Slot10 => Action::Next,
            Previous => Action::Previous,
            HideUi => Action::HideUi,
            Undo if self.keys.places => Action::Bar(ui::hotbar::Edit::Undo),
            Slot1 => Action::Attack(Attack::Strike),
            Slot2 => Action::Attack(Attack::Head),
            Slot3 => Action::Attack(Attack::Great),
            Slot4 => Action::Attack(Attack::Shot),
            Slot5 => Action::Attack(Attack::Water),
            Slot6 => Action::Attack(Attack::Stake),
            Slot7 => Action::Defend(Defense::Parry(0)),
            Slot8 => Action::Defend(Defense::Dodge(0)),
            Slot9 | Scout => Action::Guide,
            Slot11 | Heal => Action::Heal,
            Slot12 | Interact => Action::Interact,
            Supplies => Action::Supplies,
            Route => Action::Route,
            Recent => Action::ToggleLog,
            Torch => Action::Item(Item::Torch),
            Antidote => Action::Item(Item::Remedy),
            Aim => Action::Aim,
            Run => Action::Sprint,
            Delay => Action::Delay,
            Block => Action::Defend(Defense::Block(0)),
            Proceed if self.phase == Phase::Player && !self.hero().acted => Action::QuickAttack,
            // A nervous second press belongs to the blow, not to the turn.
            Proceed if self.phase == Phase::Resolve => Action::QuickAttack,
            Proceed => Action::End,
            Multi => Action::Plan(Plan::Pair(Defense::Parry(0), Attack::Strike)),
            Riposte => Action::Plan(Plan::Pair(Defense::Parry(0), Attack::Riposte)),
            Hail => Action::Plan(Plan::Hail(2)),
            Spend => Action::Plan(Plan::Will),
            Pain => Action::Plan(Plan::Pain),
            _ => return None,
        };
        Some(a)
    }
}
#[cfg(test)]
mod tests;
