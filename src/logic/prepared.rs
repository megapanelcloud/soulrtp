//! Places found ahead of time, per world and region, so a teleport has one at once.

use std::collections::{HashMap, VecDeque};

use super::region::Region;

/// What a place was found for. A change of any of it makes another list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub world: String,
    pub region: Region,
    pub min_y: i32,
    pub max_y: i32,
    pub cave: bool,
}

/// A block column a place was found in; it is looked at again before it is used.
pub type Column = (i64, i64);

#[derive(Debug, Default)]
pub struct Prepared {
    places: HashMap<Key, VecDeque<Column>>,
    /// The keys in the order they were first asked for.
    wanted: Vec<Key>,
}

/// Regions beyond this are not filled ahead of time.
const MOST_REGIONS: usize = 64;

impl Prepared {
    /// Notes that places for this key are asked for.
    pub fn want(&mut self, key: &Key) {
        if self.wanted.len() < MOST_REGIONS && !self.wanted.contains(key) {
            self.wanted.push(key.clone());
        }
    }

    pub fn take(&mut self, key: &Key) -> Option<Column> {
        self.places.get_mut(key)?.pop_front()
    }

    /// Keeps a place, unless the list is full.
    pub fn put(&mut self, key: &Key, column: Column, limit: usize) {
        self.want(key);
        if !self.wanted.contains(key) {
            return;
        }
        let list = self.places.entry(key.clone()).or_default();
        if list.len() < limit && !list.contains(&column) {
            list.push_back(column);
        }
    }

    /// The next key with room for a place.
    pub fn short(&self, limit: usize) -> Option<Key> {
        self.wanted
            .iter()
            .min_by_key(|key| self.count(key))
            .filter(|key| self.count(key) < limit)
            .cloned()
    }

    /// Puts a key behind the others after it could not be filled.
    pub fn give_up(&mut self, key: &Key) {
        self.wanted.retain(|k| k != key);
    }

    pub fn count(&self, key: &Key) -> usize {
        self.places.get(key).map_or(0, VecDeque::len)
    }

    pub fn clear(&mut self) {
        self.places.clear();
        self.wanted.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::area::Rules;

    fn key(world: &str) -> Key {
        Key {
            world: world.to_owned(),
            region: Rules::default().region(0.0, 0.0, 1000.0),
            min_y: 0,
            max_y: 100,
            cave: false,
        }
    }

    #[test]
    fn the_emptiest_region_is_filled_first() {
        let mut prepared = Prepared::default();
        assert_eq!(prepared.short(2), None);
        prepared.want(&key("a"));
        prepared.want(&key("b"));
        prepared.put(&key("a"), (1, 1), 2);
        assert_eq!(prepared.short(2), Some(key("b")));
        prepared.put(&key("b"), (1, 1), 2);
        prepared.put(&key("b"), (2, 2), 2);
        assert_eq!(prepared.short(2), Some(key("a")));
        prepared.put(&key("a"), (2, 2), 2);
        prepared.put(&key("a"), (3, 3), 2);
        assert_eq!(prepared.count(&key("a")), 2);
        assert_eq!(prepared.short(2), None);
        assert_eq!(prepared.short(0), None);
    }

    #[test]
    fn places_come_out_in_order_and_only_once() {
        let mut prepared = Prepared::default();
        prepared.put(&key("a"), (1, 1), 3);
        prepared.put(&key("a"), (1, 1), 3);
        prepared.put(&key("a"), (2, 2), 3);
        assert_eq!(prepared.take(&key("a")), Some((1, 1)));
        assert_eq!(prepared.take(&key("a")), Some((2, 2)));
        assert_eq!(prepared.take(&key("a")), None);
        prepared.give_up(&key("a"));
        assert_eq!(prepared.short(3), None);
    }
}
