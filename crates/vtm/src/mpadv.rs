//! What the menu advancement screen shows for a new multiplayer character (`mp screens` §4.5 step 3: the
//! advancement screen of `party` §5 opened in the menus, with no party): the character pane's texts of
//! `party` §6.3 taken from the character's record. The screen's "+" buttons and its reset are not built
//! (VERIFICATION Q2641): OK or ENTER closes it.

use vtm_game::rpg::party::advance::STAT_BUTTONS;
use vtm_game::rpg::party::cost::stat;
use vtm_game::rpg::party::pane::{ATTRIBUTES, whole};
use vtm_game::rpg::party::rank::{ActorType, rank_of, title_key};
use vtm_game::ui::mp::PaneText;

use crate::mp::MpState;

/// The character pane's text colour.
const WHITE: [u8; 3] = vtm_game::ui::text::DEFAULT_TEXT;

fn put(v: &mut Vec<PaneText>, element: &str, text: Vec<u8>) {
    v.push(PaneText {
        pane: "characterPane.nui".to_string(),
        element: element.to_string(),
        lines: Some(vec![(text, WHITE)]),
        shown: None,
        bar: None,
    });
}

fn shown(v: &mut Vec<PaneText>, element: &str, on: bool) {
    v.push(PaneText {
        pane: "characterPane.nui".to_string(),
        element: element.to_string(),
        lines: None,
        shown: Some(on),
        bar: None,
    });
}

fn bar(v: &mut Vec<PaneText>, element: &str, value: f32, max: f32) {
    v.push(PaneText {
        pane: "characterPane.nui".to_string(),
        element: element.to_string(),
        lines: None,
        shown: None,
        bar: Some((value, max)),
    });
}

/// The character pane's texts for the loaded character.
pub(crate) fn texts(mp: &mut MpState) -> Vec<PaneText> {
    let Some(c) = mp.character().cloned() else {
        return Vec::new();
    };
    let a = c.actor().clone();
    let p = c.player().clone();
    let ty = ActorType::from_value(i32::from(a.actor_type));
    let human = ty == ActorType::Human;
    let cur = |s: i32| a.stats[s as usize];
    let base = |s: i32| a.base_stats[s as usize];
    let mut v = Vec::new();
    // The name box shows the text of the record's description key (O `scn_advance_open`: "Lily").
    let name = mp.text_of(c.record.description.text());
    put(&mut v, "charName", name);
    let clan = match (c.clan(), human) {
        (Some(k), false) => mp.text_of(&k.to_ascii_uppercase()),
        _ => Vec::new(),
    };
    put(&mut v, "charClan", clan);
    let rank = rank_of(ty, p.experience_total);
    let status = title_key(ty, rank)
        .filter(|k| !k.is_empty())
        .map(|k| mp.text_of(k.as_bytes()))
        .unwrap_or_default();
    put(&mut v, "charStatus", status);
    let generation = match ty {
        ActorType::Vampire => whole(cur(stat::GENERATION)).into_bytes(),
        ActorType::Human => mp.text_of(b"UI_GENERAL_HUMAN"),
        ActorType::Ghoul => mp.text_of(b"UI_GENERAL_GHOUL"),
        ActorType::Monster => Vec::new(),
    };
    put(&mut v, "charGeneration", generation);
    put(
        &mut v,
        "charExperience",
        p.experience_total.to_string().into_bytes(),
    );
    put(
        &mut v,
        "charEarnedExp",
        p.experience_available.to_string().into_bytes(),
    );
    put(&mut v, "charMaxHealth", whole(a.max_health).into_bytes());
    put(&mut v, "charHealth", whole(a.health).into_bytes());
    let (pool, value) = if human {
        (cur(stat::MANAPOOL), cur(stat::MANA))
    } else {
        (cur(stat::BLOODPOOL), cur(stat::BLOOD))
    };
    put(&mut v, "charMaxBlood", whole(pool).into_bytes());
    put(&mut v, "charBlood", whole(value).into_bytes());
    let fz = if human {
        cur(stat::FAITH)
    } else {
        cur(stat::FRENZY)
    };
    put(&mut v, "charMaxFrenzy", b"100".to_vec());
    put(&mut v, "charFrenzy", whole(fz).into_bytes());
    put(&mut v, "charMaxHumanity", b"100".to_vec());
    put(
        &mut v,
        "charHumanity",
        whole(cur(stat::HUMANITY)).into_bytes(),
    );
    // The bars and the elements a human shows instead of a Kindred's.
    bar(&mut v, "charHealthBar", a.health, a.max_health);
    if human {
        bar(&mut v, "charManaBar", value, pool);
        bar(&mut v, "charFaithBar", fz, 100.0);
    } else {
        bar(&mut v, "charBloodBar", value, pool);
        bar(&mut v, "charFrenzyBar", fz, 100.0);
    }
    for (e, on) in [
        ("charBloodBar", !human),
        ("charManaBar", human),
        ("charManaLabel", human),
        ("charFrenzyBar", !human),
        ("charFaithBar", human),
        ("charFaithLabel", human),
    ] {
        shown(&mut v, e, on);
    }
    bar(&mut v, "charHumanityBar", cur(stat::HUMANITY), 100.0);
    // §5.2: the "+" buttons of the stats the player can raise (faith only for a human).
    for (e, s) in STAT_BUTTONS {
        if s != stat::FAITH || human {
            shown(&mut v, e, true);
        }
    }
    for (n, s) in ATTRIBUTES {
        put(&mut v, &format!("charBase{n}"), whole(base(s)).into_bytes());
        put(&mut v, &format!("char{n}"), whole(cur(s)).into_bytes());
    }
    for (i, n) in ["Bash", "Lethal", "Aggravated"].iter().enumerate() {
        put(
            &mut v,
            &format!("charBase{n}"),
            whole(a.base_soak.get(i).copied().unwrap_or(0.0)).into_bytes(),
        );
        put(
            &mut v,
            &format!("char{n}"),
            whole(a.soak.get(i).copied().unwrap_or(0.0)).into_bytes(),
        );
    }
    v
}

/// The discipline groups Create gave the loaded character (`mp files` §2.4: the clan's groups, every group for a
/// clan with advantage bit 0x1), newest first, by their display names: the groups whose first
/// discipline the character has at −1.
pub(crate) fn new_groups(mp: &mut MpState) -> Vec<Vec<u8>> {
    let Some(c) = mp.character().cloned() else {
        return Vec::new();
    };
    let Some(install) = mp.install_rc() else {
        return Vec::new();
    };
    let Some(clan) = c.clan().and_then(|k| install.tables.clans.get(k)) else {
        return Vec::new();
    };
    let groups: Vec<Vec<u8>> = if clan.advantages & 0x1 != 0 {
        install
            .tables
            .groups
            .groups
            .iter()
            .filter(|g| g.flags & vtm_game::mp::character::GROUP_FLAG_EXCLUDED == 0)
            .map(|g| g.name.clone())
            .collect()
    } else {
        clan.groups.iter().flatten().cloned().collect()
    };
    let offered = |g: &[u8]| {
        install
            .tables
            .disciplines
            .disciplines
            .iter()
            .find(|d| d.group.eq_ignore_ascii_case(g))
            .is_some_and(|d| {
                c.actor()
                    .disciplines
                    .iter()
                    .any(|x| x.level == -1 && x.name.text().eq_ignore_ascii_case(&d.name))
            })
    };
    let given: Vec<Vec<u8>> = groups.into_iter().filter(|g| offered(g)).collect();
    given.into_iter().rev().map(|g| mp.text_of(&g)).collect()
}
