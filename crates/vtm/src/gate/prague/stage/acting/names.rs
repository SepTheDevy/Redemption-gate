//! Which words mean somebody who is in the room. The company, everybody who
//! speaks in this talk, and the people whose trade or name their model shows.
use super::*;

/// Who can be meant by a name must stand this near.
const NEAR: f32 = 900.;

/// Names of the company that are not simply their first name.
fn company(p: Person) -> &'static [&'static str] {
    match p {
        Person::Christof => &["christof", "chris", "crusader", "romuald", "squire"],
        Person::Wilhem => &["wilhem"],
        Person::Serena => &["serena"],
        Person::Erik => &["erik"],
        Person::Pink => &["pink"],
        Person::Lily => &["lily"],
        Person::Samuel => &["samuel"],
    }
}

/// How others call the speakers whose script name is not enough.
fn script(name: &str) -> Vec<String> {
    let known: &[&str] = match name {
        "Ecat" => &["ecaterina"],
        "Orsi" => &["orsi", "count orsi"],
        "Al" => &["al", "big al"],
        "George" => &["george", "thorne"],
        "DevNull" => &["dev", "dev null"],
        "Leo" => &["leopold", "father leopold"],
        "Luther" => &["luther", "luther black"],
        "Underprince" => &["underprince", "prince"],
        "Brandl" => &["brandl", "prince brandl", "rudolf"],
        "Vukodlak" => &["vukodlak"],
        "Fred" => &["fred", "varney"],
        _ => &[],
    };
    if !known.is_empty() {
        return known.iter().map(|s| (*s).to_owned()).collect();
    }
    // The nameless have a number or a faction in the script.
    const NOBODY: &[&str] = &[
        "Society",
        "Rev",
        "StJohn",
        "Prost",
        "Ped",
        "Prague",
        "DA",
        "MD",
        "Setite",
        "Interpol",
        "Homeless",
        "Mugger",
        "Cappadocian",
        "Teutonic",
        "Ventrue",
        "Stranger",
        "Nun",
    ];
    if name.is_empty() || NOBODY.iter().any(|n| name.starts_with(n)) {
        return vec![];
    }
    vec![name.to_ascii_lowercase()]
}

/// The start of a model's file name, and what people with it are called.
const MODELS: &[(&str, &[&str])] = &[
    (
        "bartender",
        &["barkeep", "barkeeper", "bartender", "innkeeper"],
    ),
    ("countorsi", &["orsi", "count orsi"]),
    ("allesandro", &["alessandro", "allesandro"]),
    ("anezka", &["anezka"]),
    ("ecaterina", &["ecaterina"]),
    ("cosmas", &["cosmas"]),
    ("garinol", &["garinol"]),
    ("josef", &["josef"]),
    ("libussa", &["libussa"]),
    ("lucretia", &["lucretia"]),
    ("lutherblack", &["luther", "luther black"]),
    ("mendel", &["mendel"]),
    ("otto", &["otto"]),
    ("sumner", &["sumner"]),
    ("teta", &["teta"]),
    ("zil", &["zil"]),
    ("kazi", &["kazi"]),
    ("unorna", &["unorna"]),
    ("virstania", &["virstania"]),
    ("alexandra", &["alexandra"]),
    ("fatherleopold", &["leopold", "father leopold"]),
    (
        "archbishop",
        &["archbishop", "geza", "excellency", "your excellency"],
    ),
    ("vukodlak", &["vukodlak"]),
    ("nun", &["sister", "nun"]),
    ("knightstjohn", &["knight", "knights"]),
    ("teutonicknight", &["knight", "knights"]),
    ("rudolfguard", &["guards"]),
    ("praguesmithy", &["smith", "blacksmith"]),
    ("viennasmithy", &["smith", "blacksmith"]),
    ("civ02beggar", &["beggar"]),
    ("dancer", &["dancer"]),
    ("gargoyle", &["gargoyle"]),
];

/// The name of a model without its folder and extension, in lower case.
pub(super) fn stem(model: &[u8]) -> String {
    let file = model
        .rsplit(|b| matches!(b, b'/' | b'\\'))
        .next()
        .unwrap_or(model);
    let name = file.split(|&b| b == b'.').next().unwrap_or(file);
    String::from_utf8_lossy(name).to_ascii_lowercase()
}

fn called(stem: &str) -> &'static [&'static str] {
    MODELS
        .iter()
        .find(|(m, _)| stem.starts_with(m))
        .map_or(&[], |m| m.1)
}

impl Gate {
    /// Everybody a word of this talk can mean, the nearest first for each name.
    pub(super) fn who_is_called(&self, h: &Handle, talk: &Talk, from: usize) -> Vec<(String, u32)> {
        let mut out: Vec<(String, u32)> = vec![];
        let mut add = |name: &str, key: usize| {
            if !out.iter().any(|n| n.0 == name) {
                out.push((name.to_owned(), key as u32));
            }
        };
        let team = self.team();
        for u in self.units[..team].iter().filter(|u| u.alive()) {
            for name in u.person.map_or(&[][..], company) {
                add(name, u.key);
            }
        }
        let here = |r: &crate::game::Running, k: usize| {
            !r.gone[k]
                && r.world.things[k].model.is_some()
                && distance(r.world.things[k].position, r.world.things[from].position) < NEAR
        };
        for speaker in talk.voices() {
            let key = self.voice(talk.cue, &speaker).0;
            if h.run(|r, _| here(r, key)).unwrap_or(false) {
                for name in script(&speaker) {
                    add(&name, key);
                }
            }
        }
        h.run(|r, _| {
            let me = r.world.things[from].position;
            let mut near = (0..r.world.things.len())
                .filter(|&k| k != from && r.world.things[k].thing_type == 0 && here(r, k))
                .filter(|&k| !self.units.iter().any(|u| u.key == k && !u.alive()))
                .map(|k| (distance(r.world.things[k].position, me), k))
                .collect::<Vec<_>>();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, k) in near {
                let model = r.world.things[k].model.as_deref().unwrap_or_default();
                for name in called(&stem(model)) {
                    add(name, k);
                }
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_belongs_to_a_person_and_not_to_a_number_of_the_script() {
        assert_eq!(script("Ecat"), ["ecaterina"]);
        assert_eq!(script("Garinol"), ["garinol"]);
        assert!(script("DevNull").contains(&"dev".to_owned()));
        for nobody in ["StJohn3", "Rev1", "MDBart1", "Society2", ""] {
            assert!(script(nobody).is_empty(), "{nobody}");
        }
    }

    #[test]
    fn a_model_shows_a_trade() {
        assert_eq!(stem(b"Models\\People\\Bartender.nod"), "bartender");
        assert!(called(&stem(b"bartender_F.nod")).contains(&"barkeep"));
        assert!(called("wolf").is_empty());
        assert!(called(&stem(b"NunHead.nod")).contains(&"sister"));
    }
}
