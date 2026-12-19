use serde_json::Value;
use std::collections::BTreeMap;
use vtm_formats::ent::{SumValue, Summary};
/// A summary as the JSON map of a `loaded` record.
pub fn summary_json(s: &Summary) -> BTreeMap<String, Value> {
    s.fields
        .iter()
        .map(|(k, v)| {
            let v = match v {
                SumValue::Null => Value::Null,
                SumValue::Int(n) => Value::from(*n),
                SumValue::Str(s) => Value::from(s.as_str()),
                SumValue::Strs(v) => {
                    Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect())
                }
                SumValue::Ints(v) => Value::Array(v.iter().map(|n| Value::from(*n)).collect()),
            };
            (k.clone(), v)
        })
        .collect()
}
