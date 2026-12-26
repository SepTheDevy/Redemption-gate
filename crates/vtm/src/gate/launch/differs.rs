//! Names the fields in which two saved turns differ, so that a failed check
//! says what to look for.
use serde_json::Value;

const SHOWN: usize = 6;

pub(super) fn turns(want: &[u8], got: &[u8]) -> String {
    let read = |b: &[u8]| serde_json::from_slice::<Value>(b).ok();
    differs(&read(want).unwrap_or_default(), read(got).as_ref())
}

pub(super) fn named<T: serde::Serialize>(want: &T, got: &T) -> String {
    let read = |v: &T| serde_json::to_value(v).ok();
    differs(&read(want).unwrap_or_default(), read(got).as_ref())
}

pub(in crate::gate) fn differs(want: &Value, got: Option<&Value>) -> String {
    let mut out = Vec::new();
    walk("", want, got.unwrap_or(&Value::Null), &mut out);
    let rest = out.len().saturating_sub(SHOWN);
    out.truncate(SHOWN);
    if rest > 0 {
        out.push(format!("{rest} more"));
    }
    out.join(", ")
}

fn walk(at: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys = x.keys().chain(y.keys()).collect::<Vec<_>>();
            keys.sort_unstable();
            keys.dedup();
            for k in keys {
                let field = |m: &serde_json::Map<String, Value>| m.get(k).cloned();
                let (p, q) = (field(x), field(y));
                walk(
                    &format!("{at}/{k}"),
                    &p.unwrap_or(Value::Null),
                    &q.unwrap_or(Value::Null),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                walk(&format!("{at}/{i}"), p, q, out);
            }
        }
        _ if a == b => (),
        _ => {
            let short = |v: &Value| v.to_string().chars().take(60).collect::<String>();
            out.push(format!("{at} {} became {}", short(a), short(b)));
        }
    }
}

#[test]
fn a_changed_field_is_named_with_both_values() {
    let same = br#"{"a":[1,{"b":2}],"c":"x"}"#;
    assert_eq!(turns(same, same), "");
    let other = br#"{"a":[1,{"b":3}]}"#;
    assert_eq!(
        turns(same, other),
        "/a/1/b 2 became 3, /c \"x\" became null"
    );
}
