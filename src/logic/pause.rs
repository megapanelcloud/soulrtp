//! A short wait after a search that ended without a teleport, so that calling one off and
//! asking again does not make the server generate chunks without end.

use std::collections::HashMap;

/// Until when each player waits, in Unix seconds.
#[derive(Debug, Default)]
pub struct Pauses(HashMap<u128, u64>);

impl Pauses {
    /// Makes a player wait; 0 seconds is no wait.
    pub fn start(&mut self, player: u128, now: u64, seconds: u64) {
        self.0.retain(|_, until| *until > now);
        if seconds > 0 {
            self.0.insert(player, now.saturating_add(seconds));
        }
    }

    pub fn left(&self, player: u128, now: u64) -> u64 {
        self.0
            .get(&player)
            .map_or(0, |until| until.saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_runs_out() {
        let mut pauses = Pauses::default();
        pauses.start(1, 100, 10);
        assert_eq!(pauses.left(1, 100), 10);
        assert_eq!(pauses.left(1, 109), 1);
        assert_eq!(pauses.left(1, 110), 0);
        assert_eq!(pauses.left(2, 100), 0);
        pauses.start(2, 200, 0);
        assert_eq!(pauses.left(2, 200), 0);
        assert!(pauses.0.is_empty());
    }
}
