//! Small ordered maps in records and operation logs. Most fields have one
//! witness. Keep just the entries, without a tree node per field. The wire
//! representation is still a map in ascending tag order.
use super::*;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Flat<V>(Vec<(String, V)>);

impl Flat<Value> {
    pub(super) fn from_object(object: &serde_json::Map<String, Value>) -> Self {
        let mut entries: Vec<_> = object.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Self(entries)
    }
}

impl<V> Flat<V> {
    pub(super) fn with_capacity(size: usize) -> Self {
        Self(Vec::with_capacity(size))
    }

    pub(super) fn single(key: String, value: V) -> Self {
        Self(vec![(key, value)])
    }

    fn position(&self, key: &str) -> std::result::Result<usize, usize> {
        self.0.binary_search_by(|(k, _)| k.as_str().cmp(key))
    }

    pub(super) fn get(&self, key: &str) -> Option<&V> {
        self.position(key).ok().map(|i| &self.0[i].1)
    }

    pub(super) fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    pub(super) fn insert(&mut self, key: String, value: V) {
        match self.position(&key) {
            Ok(i) => self.0[i].1 = value,
            Err(i) => {
                // Vec grows to at least four pairs on the first insertion.
                if self.0.len() < 2 {
                    self.0.reserve_exact(1);
                }
                self.0.insert(i, (key, value));
            }
        }
    }

    pub(super) fn remove(&mut self, key: &str) {
        if let Ok(i) = self.position(key) {
            self.0.remove(i);
        }
    }

    pub(super) fn retain(&mut self, f: impl Fn(&String, &V) -> bool) {
        self.0.retain(|(k, v)| f(k, v));
    }

    pub(super) fn keys(&self) -> impl DoubleEndedIterator<Item = &String> {
        self.0.iter().map(|(k, _)| k)
    }

    pub(super) fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.0.iter().map(|(_, v)| v)
    }
}

impl<V> std::ops::Deref for Flat<V> {
    type Target = [(String, V)];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'a, V> IntoIterator for &'a Flat<V> {
    type Item = &'a (String, V);
    type IntoIter = std::slice::Iter<'a, (String, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<V: Serialize> Serialize for Flat<V> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (k, v)))
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for Flat<V> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let map = BTreeMap::<String, V>::deserialize(d)?;
        Ok(Self(map.into_iter().collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_keep_wire_order_and_replacement_semantics() {
        let mut old = BTreeMap::new();
        let mut new = Flat::default();
        for i in (0..512).rev().chain(80..123) {
            let key = format!("op{}", (i * 47) % 512);
            let value = json!(old.len());
            old.insert(key.clone(), value.clone());
            new.insert(key, value);
        }
        for (k, v) in &old {
            assert_eq!(new.get(k), Some(v));
        }
        old.remove("op234");
        new.remove("op234");
        old.retain(|k, _| k.ends_with('0'));
        new.retain(|k, _| k.ends_with('0'));
        assert_eq!(
            serde_json::to_vec(&new).unwrap(),
            serde_json::to_vec(&old).unwrap()
        );
        let unsorted: Flat<Value> = serde_json::from_str(r#"{"b":1,"a":2}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&unsorted).unwrap(),
            r#"{"a":2,"b":1}"#
        );
    }
}
