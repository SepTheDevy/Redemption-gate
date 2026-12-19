//! The character pane's values: what each element of `characterPane.nui` shows for
//! a player. The UI writes them into the pane (`ui` module); the values other systems own (clan text and icon, the
//! wielded weapon's damage, soaks) come in [`PaneInputs`].

use vtm_script::bridge::Guid;

use super::cost::stat;
use super::host::{Layer, PartyHost};
use super::rank::ActorType;
use super::system::PartySystem;

/// What one element shows.
#[derive(Clone, Debug, PartialEq)]
pub enum PaneValue {
    Text(String),
    /// A bar from 0 to `max`.
    Bar {
        value: f32,
        max: f32,
    },
    /// The element is shown or hidden.
    Shown(bool),
    /// One of the seven soak slices 0..6.
    Slice(u8),
    /// An image array element shows this image (by name, without extension).
    Image(String),
}

/// What the damage field follows of a character's weapon: the wielded template (`None` for the
/// default weapon), the damage and the damage type of its current attack mode.
pub type WeaponState = (Option<String>, f32, Option<u32>);

/// The character pane's damage field (`charDamage`, `charDamageIcon`; §6.3 rev 7). It is written when the pane is
/// filled for a player (that player's own weapon) and whenever the **controlled** character's weapon changes (taking a
/// weapon, `OverrideActorWeapon` and its cancel), whatever player the pane shows; a weapon change of any other
/// character, the shown one included, leaves it as it was until the pane is filled again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageField {
    filled_for: Option<Guid>,
    shown: (f32, Option<u32>),
    controlled: Option<(Guid, WeaponState)>,
}

impl DamageField {
    /// The pane closed: the next opening fills it again.
    pub fn reset(&mut self) {
        *self = DamageField::default();
    }

    /// The pane is filled again for the player it shows (§5.5: refreshed after a purchase; §5.7: a reset shows the
    /// restored values): the next update writes that player's own weapon, replacing a value the controlled
    /// character's weapon change wrote. The controlled character's last weapon state is kept.
    pub fn refill(&mut self) {
        self.filled_for = None;
    }

    /// One frame with the pane open showing `player`, whose own weapon gives `own`; `controlled` is the controlled
    /// character and `state` its weapon state now. Returns the damage and damage type the field shows.
    pub fn update(
        &mut self,
        player: Guid,
        own: (f32, Option<u32>),
        controlled: Guid,
        state: Option<WeaponState>,
    ) -> (f32, Option<u32>) {
        if self.filled_for != Some(player) {
            self.filled_for = Some(player);
            self.shown = own;
        }
        if let Some(now) = state {
            if let Some((who, before)) = &self.controlled
                && *who == controlled
                && *before != now
            {
                self.shown = (now.1, now.2);
            }
            self.controlled = Some((controlled, now));
        }
        self.shown
    }
}

/// The values of other systems the pane shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaneInputs {
    /// The clan's display name and icon; `None` without a clan.
    pub clan: Option<(String, String)>,
    /// The damage of the current attack mode of the wielded weapon (0 without any weapon) and its damage type.
    pub damage: f32,
    pub damage_type: Option<u32>,
    /// Base and current soak against normal, lethal and aggravated damage.
    pub soak_base: [f32; 3],
    pub soak: [f32; 3],
    /// The current soak against electric, fire, sun, faith and cold damage (types 3 .. 7).
    pub soak_percent: [f32; 5],
}

/// Numbers are shown as whole numbers truncated toward zero.
pub fn whole(v: f32) -> String {
    format!("{}", v.trunc() as i64)
}

/// The slice of a soak value: k = ⌊c × s × 7⌋ limited to 0 .. 6, where c = min(max(p, 0), 100) and s
/// the single-precision value nearest to 0.01, the product taken exactly (in double precision, exact for these
/// operands to well below one unit of the floor's step).
pub fn soak_slice(p: f32) -> u8 {
    let c = f64::from(p.clamp(0.0, 100.0));
    let k = (c * f64::from(0.01f32) * 7.0).floor();
    k.clamp(0.0, 6.0) as u8
}

/// The damage-type images of `charDamageIcon`, by damage type 0 … 7; types 8 (poison) and 9 (disease)
/// have none (the image shown before stays).
pub const DAMAGE_ICONS: [&str; 8] = [
    "bashIcon",
    "lethalIcon",
    "aggravatedIcon",
    "electricIcon",
    "fireIcon",
    "sunIcon",
    "holyIcon",
    "iceIcon",
];

/// The image of a damage type (`None` for types without one).
pub fn damage_icon(damage_type: u32) -> Option<&'static str> {
    DAMAGE_ICONS.get(damage_type as usize).copied()
}

/// The nine attributes with their element suffixes (`charBase<Stat>`, `char<Stat>`).
pub const ATTRIBUTES: [(&str, i32); 9] = [
    ("Strength", stat::STRENGTH),
    ("Dexterity", stat::DEXTERITY),
    ("Stamina", stat::STAMINA),
    ("Perception", stat::PERCEPTION),
    ("Intelligence", stat::INTELLIGENCE),
    ("Wits", stat::WITS),
    ("Charisma", stat::CHARISMA),
    ("Manipulation", stat::MANIPULATION),
    ("Appearance", stat::APPEARANCE),
];

/// String keys of the generation field.
pub const UI_GENERAL_HUMAN: &str = "UI_GENERAL_HUMAN";
pub const UI_GENERAL_GHOUL: &str = "UI_GENERAL_GHOUL";

impl<H: PartyHost> PartySystem<H> {
    /// The character pane's elements and values for player `p`.
    pub fn character_pane(&self, p: Guid, inputs: &PaneInputs) -> Vec<(String, PaneValue)> {
        let h = &self.host;
        let ty = ActorType::from_value(h.actor_type(p));
        let cur = |s: i32| h.stat(p, Layer::Current, s);
        let mut v: Vec<(String, PaneValue)> = Vec::new();
        let mut put = |e: &str, x: PaneValue| v.push((e.to_string(), x));
        let text = |s: String| PaneValue::Text(s);
        put("charName", text(h.name(p)));
        let human = ty == ActorType::Human;
        match (&inputs.clan, human) {
            // Rev 8 §6.3: filling for a clan member writes the name and selects the clan's image but never shows the
            // box again once a filling for a human or clanless player has hidden it (while the pane exists).
            (Some((name, _)), false) => {
                put("charClan", text(name.clone()));
            }
            _ => {
                put("charClan", text(String::new()));
                put("charClanBox", PaneValue::Shown(false));
            }
        }
        put(
            "charStatus",
            text(
                self.title_key(p)
                    .filter(|k| !k.is_empty())
                    .map(|k| h.text(k))
                    .unwrap_or_default(),
            ),
        );
        put(
            "charGeneration",
            text(match ty {
                ActorType::Vampire => whole(cur(stat::GENERATION)),
                ActorType::Human => h.text(UI_GENERAL_HUMAN),
                ActorType::Ghoul => h.text(UI_GENERAL_GHOUL),
                ActorType::Monster => String::new(),
            }),
        );
        let e = self.experience(p);
        put("charExperience", text(e.total.to_string()));
        put("charEarnedExp", text(e.available.to_string()));
        let (hp, hp_max) = (h.health(p), h.max_health(p));
        put("charMaxHealth", text(whole(hp_max)));
        put("charHealth", text(whole(hp)));
        put(
            "charHealthBar",
            PaneValue::Bar {
                value: hp,
                max: hp_max,
            },
        );
        let (pool, value) = if human {
            (cur(stat::MANAPOOL), cur(stat::MANA))
        } else {
            (cur(stat::BLOODPOOL), cur(stat::BLOOD))
        };
        put("charMaxBlood", text(whole(pool)));
        put("charBlood", text(whole(value)));
        let bar = PaneValue::Bar { value, max: pool };
        put(
            "charBloodBar",
            if human {
                PaneValue::Shown(false)
            } else {
                bar.clone()
            },
        );
        put(
            "charManaBar",
            if human { bar } else { PaneValue::Shown(false) },
        );
        put("charManaLabel", PaneValue::Shown(human));
        let fz = if human {
            cur(stat::FAITH)
        } else {
            cur(stat::FRENZY)
        };
        put("charMaxFrenzy", text("100".into()));
        put("charFrenzy", text(whole(fz)));
        let bar = PaneValue::Bar {
            value: fz,
            max: 100.0,
        };
        put(
            "charFrenzyBar",
            if human {
                PaneValue::Shown(false)
            } else {
                bar.clone()
            },
        );
        put(
            "charFaithBar",
            if human { bar } else { PaneValue::Shown(false) },
        );
        put("charFaithLabel", PaneValue::Shown(human));
        let hu = cur(stat::HUMANITY);
        put("charMaxHumanity", text("100".into()));
        put("charHumanity", text(whole(hu)));
        put(
            "charHumanityBar",
            PaneValue::Bar {
                value: hu,
                max: 100.0,
            },
        );
        for (n, s) in ATTRIBUTES {
            put(
                &format!("charBase{n}"),
                text(whole(h.stat(p, Layer::Base, s))),
            );
            put(&format!("char{n}"), text(whole(cur(s))));
        }
        put("charDamage", text(whole(inputs.damage)));
        if let Some(i) = damage_icon(inputs.damage_type.unwrap_or(0)) {
            put("charDamageIcon", PaneValue::Image(i.to_owned()));
        }
        for (i, n) in ["Bash", "Lethal", "Aggravated"].iter().enumerate() {
            put(&format!("charBase{n}"), text(whole(inputs.soak_base[i])));
            put(&format!("char{n}"), text(whole(inputs.soak[i])));
        }
        for (i, n) in ["Electric", "Fire", "Sun", "Holy", "Ice"]
            .iter()
            .enumerate()
        {
            let pc = inputs.soak_percent[i];
            put(&format!("charSoak{n}Value"), text(whole(pc)));
            put(&format!("charSoak{n}"), PaneValue::Slice(soak_slice(pc)));
        }
        v
    }
}
