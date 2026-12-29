//! Inventory and camp share the same dense save layout. Never pad a
//! truncated current array unless its length is a known historical format.
use super::Item;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
pub type Counts = [u16; Item::ALL.len()];

pub fn empty() -> Counts {
    [0; Item::ALL.len()]
}
pub fn serialize<S: Serializer>(counts: &Counts, serializer: S) -> Result<S::Ok, S::Error> {
    counts.as_slice().serialize(serializer)
}
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Counts, D::Error> {
    let mut items = Vec::<u16>::deserialize(deserializer)?;
    if matches!(items.len(), 22 | 46 | 48 | 49 | 50 | 65 | 66 | 175 | 183) {
        items.resize(Item::ALL.len(), 0);
    }
    items
        .try_into()
        .map_err(|_| D::Error::custom("Unknown inventory layout"))
}
