//! A JSON object: text keys with values.
//!
//! With the feature `preserve_order`, the entries stay in the order in which their
//! keys were first added, as the real crate's `IndexMap` keeps them. Without it they
//! are kept sorted by key, as its `BTreeMap` keeps them.
//!
//! The entries are one `Vec`. A look-up compares keys one by one with
//! `preserve_order`, and halves the range without it.

use crate::value::Value;
use std::fmt;

/// A JSON object. Only `Map<String, Value>` has methods, as in the real crate.
pub struct Map<K, V> {
    entries: Vec<(K, V)>,
}

/// Where `key` is, as `Ok`, or else where a new entry for it goes, as `Err`.
#[cfg(feature = "preserve_order")]
fn search(entries: &[(String, Value)], key: &str) -> Result<usize, usize> {
    for (index, entry) in entries.iter().enumerate() {
        if entry.0.as_str() == key {
            return Ok(index);
        }
    }
    Err(entries.len())
}

/// Where `key` is, as `Ok`, or else where a new entry for it goes, as `Err`.
#[cfg(not(feature = "preserve_order"))]
fn search(entries: &[(String, Value)], key: &str) -> Result<usize, usize> {
    let mut low = 0;
    let mut high = entries.len();
    while low < high {
        let middle = low + (high - low) / 2;
        match entries[middle].0.as_str().cmp(key) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return Ok(middle),
        }
    }
    Err(low)
}

/// Takes an entry out as the real crate's `remove` does: with `preserve_order`,
/// the last entry moves into its place.
#[cfg(feature = "preserve_order")]
fn take_entry(entries: &mut Vec<(String, Value)>, index: usize) -> (String, Value) {
    entries.swap_remove(index)
}

/// Takes an entry out. The rest stay sorted.
#[cfg(not(feature = "preserve_order"))]
fn take_entry(entries: &mut Vec<(String, Value)>, index: usize) -> (String, Value) {
    entries.remove(index)
}

impl Map<String, Value> {
    /// An empty object.
    pub fn new() -> Self {
        Map {
            entries: Vec::new(),
        }
    }

    /// An empty object with room for `capacity` entries.
    pub fn with_capacity(capacity: usize) -> Self {
        Map {
            entries: Vec::with_capacity(capacity),
        }
    }

    /// Removes every entry.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The value of `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match search(&self.entries, key) {
            Ok(index) => Some(&self.entries[index].1),
            Err(_) => None,
        }
    }

    /// Whether there is an entry for `key`.
    pub fn contains_key(&self, key: &str) -> bool {
        search(&self.entries, key).is_ok()
    }

    /// The value of `key`, to change it.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        match search(&self.entries, key) {
            Ok(index) => Some(&mut self.entries[index].1),
            Err(_) => None,
        }
    }

    /// The entry of `key`.
    pub fn get_key_value(&self, key: &str) -> Option<(&String, &Value)> {
        match search(&self.entries, key) {
            Ok(index) => {
                let entry = &self.entries[index];
                Some((&entry.0, &entry.1))
            }
            Err(_) => None,
        }
    }

    /// Sets the value of a key, and gives back the value that it had.
    ///
    /// A key that is already there keeps its place.
    pub fn insert(&mut self, k: String, v: Value) -> Option<Value> {
        match search(&self.entries, &k) {
            Ok(index) => Some(std::mem::replace(&mut self.entries[index].1, v)),
            Err(index) => {
                self.entries.insert(index, (k, v));
                None
            }
        }
    }

    /// Puts an entry at `index`, moving it there if the key is already in the
    /// object, and gives back the value that the key had.
    ///
    /// Panics if `index` is past the end, as the real crate does.
    #[cfg(feature = "preserve_order")]
    pub fn shift_insert(&mut self, index: usize, k: String, v: Value) -> Option<Value> {
        match search(&self.entries, &k) {
            Ok(old_index) => {
                if index >= self.entries.len() {
                    panic!("index out of bounds");
                }
                let old = self.entries.remove(old_index);
                self.entries.insert(index, (old.0, v));
                Some(old.1)
            }
            Err(_) => {
                if index > self.entries.len() {
                    panic!("index out of bounds");
                }
                self.entries.insert(index, (k, v));
                None
            }
        }
    }

    /// Removes a key, and gives back its value.
    ///
    /// Copied from the real crate: with `preserve_order` this is [`Map::swap_remove`],
    /// so the last entry moves into the place of the removed one. To keep the order
    /// of the rest, call [`Map::shift_remove`].
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        match self.remove_entry(key) {
            Some(entry) => Some(entry.1),
            None => None,
        }
    }

    /// Removes a key, and gives back its entry. Moves the last entry as
    /// [`Map::remove`] does.
    pub fn remove_entry(&mut self, key: &str) -> Option<(String, Value)> {
        match search(&self.entries, key) {
            Ok(index) => Some(take_entry(&mut self.entries, index)),
            Err(_) => None,
        }
    }

    /// Removes a key, and moves the last entry into its place.
    #[cfg(feature = "preserve_order")]
    pub fn swap_remove(&mut self, key: &str) -> Option<Value> {
        self.remove(key)
    }

    /// Removes a key, moves the last entry into its place, and gives back the
    /// removed entry.
    #[cfg(feature = "preserve_order")]
    pub fn swap_remove_entry(&mut self, key: &str) -> Option<(String, Value)> {
        self.remove_entry(key)
    }

    /// Removes a key, and keeps the other entries in their order.
    #[cfg(feature = "preserve_order")]
    pub fn shift_remove(&mut self, key: &str) -> Option<Value> {
        match self.shift_remove_entry(key) {
            Some(entry) => Some(entry.1),
            None => None,
        }
    }

    /// Removes a key, keeps the other entries in their order, and gives back the
    /// removed entry.
    #[cfg(feature = "preserve_order")]
    pub fn shift_remove_entry(&mut self, key: &str) -> Option<(String, Value)> {
        match search(&self.entries, key) {
            Ok(index) => Some(self.entries.remove(index)),
            Err(_) => None,
        }
    }

    /// Moves every entry of `other` into this object, and leaves `other` empty.
    /// A key that both have keeps its place here, and gets the value of `other`.
    pub fn append(&mut self, other: &mut Self) {
        let moved = std::mem::take(&mut other.entries);
        for entry in moved {
            self.insert(entry.0, entry.1);
        }
    }

    /// The place of a key in the object, to read, fill or change.
    pub fn entry<S>(&mut self, key: S) -> Entry<'_>
    where
        S: Into<String>,
    {
        let key: String = key.into();
        match search(&self.entries, &key) {
            Ok(index) => Entry::Occupied(OccupiedEntry { map: self, index }),
            Err(index) => Entry::Vacant(VacantEntry {
                map: self,
                key,
                index,
            }),
        }
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there is no entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries in order.
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            inner: self.entries.iter(),
        }
    }

    /// The entries in order, with their values to change.
    pub fn iter_mut(&mut self) -> IterMut<'_> {
        IterMut {
            inner: self.entries.iter_mut(),
        }
    }

    /// The keys in order.
    pub fn keys(&self) -> Keys<'_> {
        Keys {
            inner: self.entries.iter(),
        }
    }

    /// The values in the order of their keys.
    pub fn values(&self) -> Values<'_> {
        Values {
            inner: self.entries.iter(),
        }
    }

    /// The values in the order of their keys, to change.
    pub fn values_mut(&mut self) -> ValuesMut<'_> {
        ValuesMut {
            inner: self.entries.iter_mut(),
        }
    }

    /// The values in the order of their keys, by value.
    pub fn into_values(self) -> IntoValues {
        IntoValues {
            inner: self.entries.into_iter(),
        }
    }

    /// Keeps the entries for which `keep` answers true, in their order.
    pub fn retain<F>(&mut self, mut keep: F)
    where
        F: FnMut(&String, &mut Value) -> bool,
    {
        let old = std::mem::take(&mut self.entries);
        for entry in old {
            let key = entry.0;
            let mut value = entry.1;
            if keep(&key, &mut value) {
                self.entries.push((key, value));
            }
        }
    }

    /// Puts the entries in the order of their keys. Without `preserve_order`
    /// they already are.
    pub fn sort_keys(&mut self) {
        self.entries
            .sort_by(|a: &(String, Value), b: &(String, Value)| a.0.as_str().cmp(b.0.as_str()));
    }

    /// The entry at a place in the order, for the printer.
    pub(crate) fn entry_at(&self, index: usize) -> Option<(&String, &Value)> {
        match self.entries.get(index) {
            Some(entry) => Some((&entry.0, &entry.1)),
            None => None,
        }
    }
}

impl Default for Map<String, Value> {
    fn default() -> Self {
        Map::new()
    }
}

impl Clone for Map<String, Value> {
    fn clone(&self) -> Self {
        Map {
            entries: self.entries.clone(),
        }
    }
}

// Copied from the real crate: two objects are equal if they have the same keys
// with equal values, in whatever order.
impl PartialEq for Map<String, Value> {
    fn eq(&self, other: &Self) -> bool {
        if self.entries.len() != other.entries.len() {
            return false;
        }
        for (index, entry) in self.entries.iter().enumerate() {
            // Most often both are in the same order, so look at the same place first.
            let theirs = match other.entries.get(index) {
                Some(candidate) if candidate.0 == entry.0 => Some(&candidate.1),
                _ => other.get(&entry.0),
            };
            match theirs {
                Some(value) => {
                    if *value != entry.1 {
                        return false;
                    }
                }
                None => return false,
            }
        }
        true
    }
}

impl Eq for Map<String, Value> {}

impl fmt::Debug for Map<String, Value> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// `object["key"]`. Panics if the key is missing, as the real crate does.
impl<'a> std::ops::Index<&'a str> for Map<String, Value> {
    type Output = Value;

    fn index(&self, key: &'a str) -> &Value {
        match self.get(key) {
            Some(value) => value,
            None => panic!("no entry found for key"),
        }
    }
}

impl<'a> std::ops::IndexMut<&'a str> for Map<String, Value> {
    fn index_mut(&mut self, key: &'a str) -> &mut Value {
        match self.get_mut(key) {
            Some(value) => value,
            None => panic!("no entry found for key"),
        }
    }
}

/// `object[&key]` for a `String` key.
impl<'a> std::ops::Index<&'a String> for Map<String, Value> {
    type Output = Value;

    fn index(&self, key: &'a String) -> &Value {
        match self.get(key.as_str()) {
            Some(value) => value,
            None => panic!("no entry found for key"),
        }
    }
}

impl<'a> std::ops::IndexMut<&'a String> for Map<String, Value> {
    fn index_mut(&mut self, key: &'a String) -> &mut Value {
        match self.get_mut(key.as_str()) {
            Some(value) => value,
            None => panic!("no entry found for key"),
        }
    }
}

impl FromIterator<(String, Value)> for Map<String, Value> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (String, Value)>,
    {
        let mut map = Map::new();
        for entry in iter {
            map.insert(entry.0, entry.1);
        }
        map
    }
}

impl Extend<(String, Value)> for Map<String, Value> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (String, Value)>,
    {
        for entry in iter {
            self.insert(entry.0, entry.1);
        }
    }
}

/// The place of a key in an object: [`Map::entry`] gives it.
pub enum Entry<'a> {
    /// The key is not in the object.
    Vacant(VacantEntry<'a>),
    /// The key is in the object.
    Occupied(OccupiedEntry<'a>),
}

/// The place where a missing key would go.
pub struct VacantEntry<'a> {
    map: &'a mut Map<String, Value>,
    key: String,
    index: usize,
}

/// The place of a key that is in the object.
pub struct OccupiedEntry<'a> {
    map: &'a mut Map<String, Value>,
    index: usize,
}

impl<'a> Entry<'a> {
    /// The key.
    pub fn key(&self) -> &String {
        match self {
            Entry::Vacant(entry) => entry.key(),
            Entry::Occupied(entry) => entry.key(),
        }
    }

    /// The value of the key, after adding `default` if the key was missing.
    pub fn or_insert(self, default: Value) -> &'a mut Value {
        match self {
            Entry::Vacant(entry) => entry.insert(default),
            Entry::Occupied(entry) => entry.into_mut(),
        }
    }

    /// The value of the key, after adding what `default` gives if the key was
    /// missing.
    pub fn or_insert_with<F>(self, default: F) -> &'a mut Value
    where
        F: FnOnce() -> Value,
    {
        match self {
            Entry::Vacant(entry) => entry.insert(default()),
            Entry::Occupied(entry) => entry.into_mut(),
        }
    }

    /// Changes the value if the key is there.
    pub fn and_modify<F>(self, change: F) -> Self
    where
        F: FnOnce(&mut Value),
    {
        match self {
            Entry::Occupied(mut entry) => {
                change(entry.get_mut());
                Entry::Occupied(entry)
            }
            Entry::Vacant(entry) => Entry::Vacant(entry),
        }
    }
}

impl<'a> VacantEntry<'a> {
    /// The key that is missing.
    pub fn key(&self) -> &String {
        &self.key
    }

    /// Adds the key with this value.
    pub fn insert(self, value: Value) -> &'a mut Value {
        let map = self.map;
        let index = self.index;
        map.entries.insert(index, (self.key, value));
        &mut map.entries[index].1
    }
}

impl<'a> OccupiedEntry<'a> {
    /// The key.
    pub fn key(&self) -> &String {
        &self.map.entries[self.index].0
    }

    /// The value.
    pub fn get(&self) -> &Value {
        &self.map.entries[self.index].1
    }

    /// The value, to change.
    pub fn get_mut(&mut self) -> &mut Value {
        &mut self.map.entries[self.index].1
    }

    /// The value, to change, for as long as the object is borrowed.
    pub fn into_mut(self) -> &'a mut Value {
        let map = self.map;
        &mut map.entries[self.index].1
    }

    /// Sets the value, and gives back the old one.
    pub fn insert(&mut self, value: Value) -> Value {
        std::mem::replace(&mut self.map.entries[self.index].1, value)
    }

    /// Removes the entry, as [`Map::remove`] does, and gives back its value.
    pub fn remove(self) -> Value {
        let map = self.map;
        take_entry(&mut map.entries, self.index).1
    }

    /// Removes the entry, and moves the last entry into its place.
    #[cfg(feature = "preserve_order")]
    pub fn swap_remove(self) -> Value {
        let map = self.map;
        map.entries.swap_remove(self.index).1
    }

    /// Removes the entry, and keeps the others in their order.
    #[cfg(feature = "preserve_order")]
    pub fn shift_remove(self) -> Value {
        let map = self.map;
        map.entries.remove(self.index).1
    }
}

impl<'a> IntoIterator for &'a Map<String, Value> {
    type Item = (&'a String, &'a Value);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        Iter {
            inner: self.entries.iter(),
        }
    }
}

impl<'a> IntoIterator for &'a mut Map<String, Value> {
    type Item = (&'a String, &'a mut Value);
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> IterMut<'a> {
        IterMut {
            inner: self.entries.iter_mut(),
        }
    }
}

impl IntoIterator for Map<String, Value> {
    type Item = (String, Value);
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        IntoIter {
            inner: self.entries.into_iter(),
        }
    }
}

// Each iterator below wraps the standard one of the `Vec`, and has only `next`
// and `next_back`.

/// The entries of an object.
pub struct Iter<'a> {
    inner: std::slice::Iter<'a, (String, Value)>,
}

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a String, &'a Value);

    fn next(&mut self) -> Option<(&'a String, &'a Value)> {
        match self.inner.next() {
            Some(entry) => Some((&entry.0, &entry.1)),
            None => None,
        }
    }
}

impl<'a> DoubleEndedIterator for Iter<'a> {
    fn next_back(&mut self) -> Option<(&'a String, &'a Value)> {
        match self.inner.next_back() {
            Some(entry) => Some((&entry.0, &entry.1)),
            None => None,
        }
    }
}

/// The entries of an object, with their values to change.
pub struct IterMut<'a> {
    inner: std::slice::IterMut<'a, (String, Value)>,
}

impl<'a> Iterator for IterMut<'a> {
    type Item = (&'a String, &'a mut Value);

    fn next(&mut self) -> Option<(&'a String, &'a mut Value)> {
        match self.inner.next() {
            Some(entry) => Some((&entry.0, &mut entry.1)),
            None => None,
        }
    }
}

impl<'a> DoubleEndedIterator for IterMut<'a> {
    fn next_back(&mut self) -> Option<(&'a String, &'a mut Value)> {
        match self.inner.next_back() {
            Some(entry) => Some((&entry.0, &mut entry.1)),
            None => None,
        }
    }
}

/// The entries of an object, by value.
pub struct IntoIter {
    inner: std::vec::IntoIter<(String, Value)>,
}

impl Iterator for IntoIter {
    type Item = (String, Value);

    fn next(&mut self) -> Option<(String, Value)> {
        self.inner.next()
    }
}

impl DoubleEndedIterator for IntoIter {
    fn next_back(&mut self) -> Option<(String, Value)> {
        self.inner.next_back()
    }
}

/// The keys of an object.
pub struct Keys<'a> {
    inner: std::slice::Iter<'a, (String, Value)>,
}

impl<'a> Iterator for Keys<'a> {
    type Item = &'a String;

    fn next(&mut self) -> Option<&'a String> {
        match self.inner.next() {
            Some(entry) => Some(&entry.0),
            None => None,
        }
    }
}

impl<'a> DoubleEndedIterator for Keys<'a> {
    fn next_back(&mut self) -> Option<&'a String> {
        match self.inner.next_back() {
            Some(entry) => Some(&entry.0),
            None => None,
        }
    }
}

/// The values of an object.
pub struct Values<'a> {
    inner: std::slice::Iter<'a, (String, Value)>,
}

impl<'a> Iterator for Values<'a> {
    type Item = &'a Value;

    fn next(&mut self) -> Option<&'a Value> {
        match self.inner.next() {
            Some(entry) => Some(&entry.1),
            None => None,
        }
    }
}

impl<'a> DoubleEndedIterator for Values<'a> {
    fn next_back(&mut self) -> Option<&'a Value> {
        match self.inner.next_back() {
            Some(entry) => Some(&entry.1),
            None => None,
        }
    }
}

/// The values of an object, to change.
pub struct ValuesMut<'a> {
    inner: std::slice::IterMut<'a, (String, Value)>,
}

impl<'a> Iterator for ValuesMut<'a> {
    type Item = &'a mut Value;

    fn next(&mut self) -> Option<&'a mut Value> {
        match self.inner.next() {
            Some(entry) => Some(&mut entry.1),
            None => None,
        }
    }
}

impl<'a> DoubleEndedIterator for ValuesMut<'a> {
    fn next_back(&mut self) -> Option<&'a mut Value> {
        match self.inner.next_back() {
            Some(entry) => Some(&mut entry.1),
            None => None,
        }
    }
}

/// The values of an object, by value.
pub struct IntoValues {
    inner: std::vec::IntoIter<(String, Value)>,
}

impl Iterator for IntoValues {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        match self.inner.next() {
            Some(entry) => Some(entry.1),
            None => None,
        }
    }
}

impl DoubleEndedIterator for IntoValues {
    fn next_back(&mut self) -> Option<Value> {
        match self.inner.next_back() {
            Some(entry) => Some(entry.1),
            None => None,
        }
    }
}
