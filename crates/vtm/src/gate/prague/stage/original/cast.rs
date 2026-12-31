//! Finds the scripts of a room and gives each one the people its scene names.
use super::{hand::Hand, *};
use std::cell::RefCell;
use vtm_game::world::Install;
use vtm_script::events::Stored;
use vtm_script::playback::class::{Class, Method, Steps};

type Classes = Rc<HashMap<String, Vec<u8>>>;

thread_local! {
    static CLASSES: RefCell<Option<Classes>> = const { RefCell::new(None) };
}

/// Every script class of the installed game by its lower-case name.
pub(super) fn classes(install: &Install) -> Classes {
    if let Some(known) = CLASSES.with(|c| c.borrow().clone()) {
        return known;
    }
    let mut all = HashMap::new();
    for (_, m) in install.res.all_archives() {
        if !m.file_name.eq_ignore_ascii_case(b"Codex.nob") {
            continue;
        }
        for (k, e) in m.archive.entries().iter().enumerate() {
            let name = String::from_utf8_lossy(&e.name).to_ascii_lowercase();
            if let Some(name) = name.strip_suffix(".class")
                && let Ok(bytes) = m.archive.member_bytes(k)
            {
                all.entry(name.to_owned()).or_insert(bytes.to_vec());
            }
        }
    }
    let all = Rc::new(all);
    CLASSES.with(|c| *c.borrow_mut() = Some(all.clone()));
    all
}

pub(super) fn machine(h: &Handle, seed: u32) -> Option<Machine> {
    let classes = h.run(|_, install| classes(install))?;
    (!classes.is_empty()).then(|| {
        Machine::new(
            Box::new(move |name| classes.get(&name.to_ascii_lowercase()).cloned()),
            seed,
        )
    })
}

/// Lets the scripts find everybody of the room by name. Whoever is hidden comes last, as a scene
/// may still bring him in.
pub(super) fn call_names(h: &Handle) {
    let names = h.run(|r, install| {
        let mut names = Vec::new();
        for hidden in [false, true] {
            for (k, t) in r.world.things.iter().enumerate() {
                if r.gone[k] == hidden
                    && t.is_living(&install.codex)
                    && let Some(name) = crate::live::thing::cast_id(t)
                {
                    names.push((name, r.guid(k)));
                }
            }
        }
        names
    });
    if let Some(names) = names {
        h.st().sys.thing.cast = names;
    }
}

/// The Java name of a parameter, as the scene loader spells it.
pub(super) fn spelled(kind: &str) -> String {
    match kind {
        "I" | "S" | "J" | "Z" => "int".into(),
        "F" | "D" => "float".into(),
        k => k
            .trim_start_matches('L')
            .trim_end_matches(';')
            .replace('/', "."),
    }
}

/// Makes one script for every thing of the room that has one.
pub(super) fn hire(machine: &mut Machine, hand: &mut Hand<'_>, h: &Handle) -> Vec<Script> {
    let bound = h
        .run(|r, _| {
            r.world
                .things
                .iter()
                .enumerate()
                .filter_map(|(key, t)| {
                    let class = String::from_utf8_lossy(t.class.as_ref()?).into_owned();
                    (!class.is_empty()).then_some((key, class))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut cast: Vec<Script> = Vec::new();
    for (key, class) in bound {
        let Some(wants) = machine.wants(&class) else {
            log::debug!("original: no class {class} for {key}");
            continue;
        };
        let types: Vec<_> = wants.iter().map(|w| spelled(w)).collect();
        let stored = h
            .run(|r, _| crate::game::scene_args(r, key, &types))
            .unwrap_or_default();
        let args = stored
            .into_iter()
            .zip(&types)
            .map(|(value, ty)| match value {
                Stored::Int(v) => Value::Int(v),
                Stored::Float(v) => Value::Float(v),
                Stored::Text(v) => Value::text(&v),
                Stored::Thing(Some(id)) => machine
                    .make(hand, ty, vec![Value::Int(id)])
                    .map_or(Value::Null, Value::Object),
                Stored::Thing(None) => Value::Null,
            })
            .collect();
        hand.script = SCRIPT + cast.len() as i32;
        hand.making = Some(key);
        match machine.make(hand, &class, args) {
            Ok(object) => {
                object.set("guid", Value::Int(hand.script));
                cast.push(Script {
                    key,
                    class: class.into(),
                    object,
                });
            }
            Err(fault) => log::debug!("original: {class} for {key}: {fault:?}"),
        }
    }
    hand.making = None;
    cast
}

/// Scripts that begin a conversation in the middle of an event, with the event and what the
/// event happens to by the script's own name for it.
const EVENTS: [(&str, &str, &str, &str); 6] = [
    ("3_1_Collapse", "CNVT_3_1", "timer", ""),
    ("4_1_AnezkaPray", "CNVT_4_1_Anezka", "clicked", ""),
    ("4_1_AnezkaHeal", "CNVT_4_1_Anezka", "clicked", ""),
    (
        "40_1_MeetVukodlak",
        "FLS2_MeetVuk",
        "entered",
        "_VukodlakRegion",
    ),
    (
        "40_1_MeetVukodlakFight",
        "FLS2_MeetVuk",
        "entered",
        "_VukodlakRegion",
    ),
    (
        "40_1_MeetVukodlakDiablerize",
        "FLS2_MeetVuk",
        "entered",
        "_VukodlakRegion",
    ),
];

/// The event that begins a conversation, when no method of its own does.
pub(super) fn event_of(file: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let (_, class, event, thing) = EVENTS.iter().find(|e| hand::same_file(file, e.0))?;
    Some((class, event, thing))
}

/// The company and the things it carries bring their scripts along into a room.
pub(super) fn guest_of(file: &str) -> Option<&'static str> {
    [
        ("8_2_Fragment", "ItemNodFragment"),
        ("8_2_Wounds", "player_christof"),
        ("28_4_PinkFast", "player_pink"),
    ]
    .iter()
    .find(|(name, _)| hand::same_file(file, name))
    .map(|(_, class)| *class)
}

/// The story marks a click or a trigger would set right before it calls `starter`.
pub(super) fn marks_before(class: &Class, starter: &str) -> Vec<i32> {
    for m in &class.methods {
        let Some(code) = &m.code else { continue };
        let at = |i: usize| code.bytes.get(i).copied().unwrap_or(0);
        let wide = |i: usize| u16::from_be_bytes([at(i), at(i + 1)]);
        let (mut marks, mut last) = (Vec::new(), None);
        for (offset, op) in Steps::of(&code.bytes) {
            match op {
                2..=8 => last = Some(i32::from(op) - 3),
                16 => last = Some(i32::from(at(offset + 1) as i8)),
                17 => last = Some(i32::from(wide(offset + 1) as i16)),
                // Branches and returns part the ways through the method.
                153..=177 | 198..=200 => marks.clear(),
                182..=185 => {
                    let Some(called) = class.member_at(wide(offset + 1)) else {
                        continue;
                    };
                    if &*called.name == "SetChronicleFlag" {
                        marks.extend(last);
                    } else if &*called.name == starter && !marks.is_empty() {
                        return marks;
                    }
                }
                _ => {}
            }
        }
    }
    Vec::new()
}

/// The conversation a method opens, when it is one of the scripts' own starters.
pub(super) fn opens(class: &Class, method: &Method) -> Option<String> {
    let code = method.code.as_ref()?;
    if hand::is_event(&method.name) {
        return None;
    }
    let at = |i: usize| code.bytes.get(i).copied().unwrap_or(0);
    Steps::of(&code.bytes).find_map(|(offset, op)| {
        let index = match op {
            18 => u16::from(at(offset + 1)),
            19 => u16::from_be_bytes([at(offset + 1), at(offset + 2)]),
            _ => return None,
        };
        let text = class.string_at(index)?;
        text.to_ascii_lowercase()
            .ends_with(".nco")
            .then(|| text.to_string())
    })
}
