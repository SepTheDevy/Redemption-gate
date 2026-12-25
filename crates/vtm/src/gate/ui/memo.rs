//! Answers a window needs in every frame but that seldom change: ways across
//! the floor, lists, odds. Each is kept with the key of what it was made from
//! and made again when the key is another one.
use std::{
    any::Any,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

#[derive(Default)]
pub(in crate::gate) struct Memo {
    kept: HashMap<&'static str, (u64, Rc<dyn Any>)>,
    /// How often something had to be made, for the tests and the cost table.
    pub made: u32,
}

impl Memo {
    /// The answer of this name for this key.
    pub fn get<T: 'static>(
        &mut self,
        name: &'static str,
        key: impl Hash,
        make: impl FnOnce() -> T,
    ) -> Rc<T> {
        let key = sum(key);
        if let Some((old, value)) = self.kept.get(name)
            && *old == key
            && let Ok(value) = value.clone().downcast::<T>()
        {
            return value;
        }
        self.made += 1;
        let value = Rc::new(make());
        self.kept.insert(name, (key, value.clone()));
        value
    }
}

/// A key as one number.
pub(in crate::gate) fn sum(key: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}
/// A list as part of a key.
pub(in crate::gate) fn sum_all(items: impl Iterator<Item = impl Hash>) -> u64 {
    let mut hasher = DefaultHasher::new();
    items.for_each(|item| item.hash(&mut hasher));
    hasher.finish()
}
/// A place as part of a key.
pub(in crate::gate) fn bits<const N: usize>(at: [f32; N]) -> [u32; N] {
    at.map(f32::to_bits)
}

#[test]
fn an_answer_is_kept_until_its_key_changes() {
    let mut memo = Memo::default();
    for (key, made) in [(1, 1), (1, 1), (2, 2), (1, 3)] {
        assert_eq!(*memo.get("double", key, || key * 2), key * 2);
        assert_eq!(memo.made, made);
    }
    assert_eq!(*memo.get("other", 1, || "text"), "text");
    assert_eq!((*memo.get("double", 1, || 0), memo.made), (2, 4));
}
