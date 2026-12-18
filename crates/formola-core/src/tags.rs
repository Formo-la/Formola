//! Sorted candidate tags. Most fields have one candidate. Allocate only
//! those entries instead of a tree node per field. Storage stays a map.
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{MapAccess, Visitor},
    ser::SerializeMap,
};
use serde_json::Value;
use std::fmt;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Tags(Vec<(String, Value)>);

impl Tags {
    pub(super) fn single(tag: String, value: Value) -> Self {
        Self(vec![(tag, value)])
    }

    fn position(&self, tag: &str) -> Result<usize, usize> {
        self.0.binary_search_by(|(key, _)| key.as_str().cmp(tag))
    }

    pub(super) fn insert(&mut self, tag: String, value: Value) {
        match self.position(&tag) {
            Ok(index) => self.0[index].1 = value,
            Err(index) => {
                if self.0.capacity() == 0 {
                    self.0.reserve_exact(1);
                }
                self.0.insert(index, (tag, value));
            }
        }
    }

    pub(super) fn get(&self, tag: &str) -> Option<&Value> {
        self.position(tag).ok().map(|index| &self.0[index].1)
    }

    pub(super) fn contains_key(&self, tag: &str) -> bool {
        self.position(tag).is_ok()
    }

    pub(super) fn remove(&mut self, tag: &str) {
        if let Ok(index) = self.position(tag) {
            self.0.remove(index);
        }
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&String, &Value) -> bool) {
        self.0.retain(|(key, value)| keep(key, value));
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = (&String, &Value)> {
        self.0.iter().map(|(key, value)| (key, value))
    }

    pub(super) fn keys(&self) -> impl DoubleEndedIterator<Item = &String> {
        self.0.iter().map(|(key, _)| key)
    }

    pub(super) fn values(&self) -> impl DoubleEndedIterator<Item = &Value> {
        self.0.iter().map(|(_, value)| value)
    }
}

impl Serialize for Tags {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (key, value) in self.iter() {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Tags {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TagMap;
        impl<'de> Visitor<'de> for TagMap {
            type Value = Tags;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map of candidate operation IDs")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Tags, M::Error> {
                let mut tags = Tags::default();
                while let Some((tag, value)) = map.next_entry()? {
                    tags.insert(tag, value);
                }
                Ok(tags)
            }
        }
        deserializer.deserialize_map(TagMap)
    }
}
