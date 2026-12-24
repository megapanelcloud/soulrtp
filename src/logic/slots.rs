//! Only so many places are searched at once; the rest wait their turn.

use std::collections::VecDeque;

#[derive(Debug)]
pub struct Slots<T> {
    running: usize,
    waiting: VecDeque<T>,
}

impl<T> Default for Slots<T> {
    fn default() -> Slots<T> {
        Slots {
            running: 0,
            waiting: VecDeque::new(),
        }
    }
}

impl<T> Slots<T> {
    /// Takes a slot for `job` and hands it back, or keeps it until one is free.
    pub fn enter(&mut self, job: T, limit: usize) -> Option<T> {
        if self.running < limit {
            self.running += 1;
            Some(job)
        } else {
            self.waiting.push_back(job);
            None
        }
    }

    /// Takes a slot only if one is free and nothing waits: for work that can be left out.
    pub fn enter_idle(&mut self, limit: usize) -> bool {
        let free = self.running < limit && self.waiting.is_empty();
        if free {
            self.running += 1;
        }
        free
    }

    /// Frees a slot; the job that takes it over is handed back.
    pub fn leave(&mut self, limit: usize) -> Option<T> {
        self.running = self.running.saturating_sub(1);
        if self.running >= limit {
            return None;
        }
        let next = self.waiting.pop_front()?;
        self.running += 1;
        Some(next)
    }

    pub fn running(&self) -> usize {
        self.running
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_wait_for_a_free_slot_in_order() {
        let mut slots = Slots::default();
        assert_eq!(slots.enter('a', 1), Some('a'));
        assert_eq!(slots.enter('b', 1), None);
        assert_eq!(slots.enter('c', 1), None);
        assert!(!slots.enter_idle(1));
        assert_eq!((slots.running(), slots.waiting()), (1, 2));
        assert_eq!(slots.leave(1), Some('b'));
        assert_eq!(slots.leave(1), Some('c'));
        assert_eq!(slots.leave(1), None);
        assert_eq!(slots.running(), 0);
        assert!(slots.enter_idle(1));
    }

    #[test]
    fn a_lowered_limit_lets_the_running_ones_finish() {
        let mut slots = Slots::default();
        assert_eq!(slots.enter(1, 2), Some(1));
        assert_eq!(slots.enter(2, 2), Some(2));
        assert_eq!(slots.enter(3, 2), None);
        assert_eq!(slots.leave(1), None);
        assert_eq!(slots.leave(1), Some(3));
    }
}
