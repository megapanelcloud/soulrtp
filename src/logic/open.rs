//! What was begun for players and is not finished, such as a paid teleport on its way. An entry
//! can be taken only once, so what follows from it (a refund) happens exactly once.

use std::collections::HashMap;

/// At most one entry per player, told apart by its ticket.
#[derive(Debug)]
pub struct Open<T>(HashMap<u128, (u64, T)>);

impl<T> Default for Open<T> {
    fn default() -> Open<T> {
        Open(HashMap::new())
    }
}

impl<T> Open<T> {
    pub fn insert(&mut self, player: u128, ticket: u64, entry: T) {
        self.0.insert(player, (ticket, entry));
    }

    fn holds(&self, player: u128, ticket: u64) -> bool {
        self.0.get(&player).is_some_and(|(held, _)| *held == ticket)
    }

    /// The entry of this ticket, which nobody else gets after this.
    pub fn take(&mut self, player: u128, ticket: u64) -> Option<T> {
        if !self.holds(player, ticket) {
            return None;
        }
        self.take_player(player)
    }

    /// Whatever is open for a player.
    pub fn take_player(&mut self, player: u128) -> Option<T> {
        self.0.remove(&player).map(|(_, entry)| entry)
    }

    /// Everything, at shutdown.
    pub fn drain(&mut self) -> Vec<T> {
        self.0.drain().map(|(_, (_, entry))| entry).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_taken_once() {
        let mut open = Open::default();
        open.insert(1, 7, "a");
        open.insert(2, 8, "b");
        assert!(open.holds(1, 7));
        assert_eq!(open.take(1, 6), None);
        assert_eq!(open.take(1, 7), Some("a"));
        assert_eq!(open.take(1, 7), None);
        assert_eq!(open.take_player(1), None);
        assert_eq!(open.drain(), ["b"]);
        assert_eq!(open.take_player(2), None);
    }
}
