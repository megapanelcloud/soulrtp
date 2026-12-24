//! What each player used: cooldowns, the usage limit and counts, kept as text lines.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The scope of cooldowns and limits that count for all worlds together.
pub const EVERYWHERE: &str = "";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Unix seconds from which the next teleport is allowed.
    pub ready_at: u64,
    /// Teleports ever.
    pub total: u64,
    /// Unix seconds of the recent teleports the limit counts.
    pub recent: Vec<u64>,
}

/// Why the usage limit holds a player back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limited {
    /// Seconds until the next use.
    For(u64),
    /// The lifetime limit is used up.
    ForEver,
}

#[derive(Clone, Copy, Debug)]
pub struct Limit {
    /// Teleports per window; 0 is no limit.
    pub uses: u64,
    /// Seconds; 0 counts for the whole life.
    pub window: u64,
}

impl Usage {
    pub fn cooldown_left(&self, now: u64) -> u64 {
        self.ready_at.saturating_sub(now)
    }

    pub fn limited(&self, limit: Limit, now: u64) -> Option<Limited> {
        if limit.uses == 0 {
            return None;
        }
        if limit.window == 0 {
            return (self.total >= limit.uses).then_some(Limited::ForEver);
        }
        let cutoff = now.saturating_sub(limit.window);
        let mut current: Vec<u64> = self
            .recent
            .iter()
            .copied()
            .filter(|&at| at > cutoff)
            .collect();
        current.sort_unstable();
        // Enough of the oldest uses must run out to be below the limit again.
        let over = u64::try_from(current.len()).ok()?.checked_sub(limit.uses)?;
        let oldest = current.get(usize::try_from(over).ok()?)?;
        Some(Limited::For(
            (oldest + limit.window).saturating_sub(now).max(1),
        ))
    }

    /// Uses left in the current window; `None` without a limit.
    pub fn left(&self, limit: Limit, now: u64) -> Option<u64> {
        if limit.uses == 0 {
            return None;
        }
        let used = if limit.window == 0 {
            self.total
        } else {
            let cutoff = now.saturating_sub(limit.window);
            self.recent.iter().filter(|&&at| at > cutoff).count() as u64
        };
        Some(limit.uses.saturating_sub(used))
    }
}

/// What a successful teleport adds.
#[derive(Clone, Copy, Debug)]
pub struct Use {
    pub now: u64,
    /// Seconds of cooldown that start now; 0 starts none.
    pub cooldown: u64,
    /// The limit's window when this teleport counts for it.
    pub counted: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Records(BTreeMap<(u128, String), Usage>);

impl Records {
    pub fn get(&self, player: u128, scope: &str) -> Usage {
        self.0
            .get(&(player, scope.to_owned()))
            .cloned()
            .unwrap_or_default()
    }

    /// Books a teleport: the cooldown under `cooldown_scope`, the limit under `limit_scope`.
    pub fn record(&mut self, player: u128, cooldown_scope: &str, limit_scope: &str, used: Use) {
        if used.cooldown > 0 {
            let usage = self
                .0
                .entry((player, cooldown_scope.to_owned()))
                .or_default();
            usage.ready_at = used.now.saturating_add(used.cooldown);
        }
        let usage = self.0.entry((player, limit_scope.to_owned())).or_default();
        usage.total += 1;
        if let Some(window) = used.counted {
            let cutoff = used.now.saturating_sub(window);
            usage.recent.retain(|&at| at > cutoff);
            if window > 0 {
                usage.recent.push(used.now);
            }
        }
    }

    /// Forgets the usage limit of a player, in one scope or all. The cooldown stays.
    pub fn reset_limit(&mut self, player: u128, scope: Option<&str>) -> bool {
        let mut found = false;
        for ((owner, name), usage) in &mut self.0 {
            if *owner == player && scope.is_none_or(|s| s == name) {
                found |= usage.total > 0 || !usage.recent.is_empty();
                usage.total = 0;
                usage.recent.clear();
            }
        }
        found
    }

    /// Teleports of one player, over all scopes.
    pub fn uses(&self, player: u128) -> u64 {
        self.0
            .range((player, String::new())..)
            .take_while(|((owner, _), _)| *owner == player)
            .map(|(_, usage)| usage.total)
            .sum()
    }

    pub fn total(&self) -> u64 {
        self.0.values().map(|usage| usage.total).sum()
    }

    /// One line per player and scope: `uuid|scope|ready_at|total|time,time`.
    pub fn write(&self) -> String {
        let mut text = String::new();
        for ((player, scope), usage) in &self.0 {
            let recent: Vec<String> = usage.recent.iter().map(u64::to_string).collect();
            // Writing into a String cannot fail.
            let _ = writeln!(
                text,
                "{player:032x}|{scope}|{}|{}|{}",
                usage.ready_at,
                usage.total,
                recent.join(",")
            );
        }
        text
    }

    /// The records of a file and the numbers of the lines that could not be read.
    pub fn read(text: &str) -> (Records, Vec<usize>) {
        let mut records = Records::default();
        let mut damaged = Vec::new();
        for (number, line) in text.lines().enumerate() {
            match parse(line) {
                Some((key, usage)) => drop(records.0.insert(key, usage)),
                None => damaged.push(number + 1),
            }
        }
        (records, damaged)
    }
}

fn parse(line: &str) -> Option<((u128, String), Usage)> {
    let mut fields = line.split('|');
    let player = u128::from_str_radix(fields.next()?, 16).ok()?;
    let scope = fields.next()?.to_owned();
    let ready_at = fields.next()?.parse().ok()?;
    let total = fields.next()?.parse().ok()?;
    let recent = fields
        .next()?
        .split(',')
        .filter(|at| !at.is_empty())
        .map(str::parse)
        .collect::<Result<Vec<u64>, _>>()
        .ok()?;
    fields.next().is_none().then_some((
        (player, scope),
        Usage {
            ready_at,
            total,
            recent,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOURLY: Limit = Limit {
        uses: 2,
        window: 3600,
    };

    fn used(now: u64) -> Use {
        Use {
            now,
            cooldown: 60,
            counted: Some(3600),
        }
    }

    #[test]
    fn a_cooldown_runs_down() {
        let mut records = Records::default();
        records.record(1, EVERYWHERE, EVERYWHERE, used(1000));
        let usage = records.get(1, EVERYWHERE);
        assert_eq!(usage.cooldown_left(1000), 60);
        assert_eq!(usage.cooldown_left(1059), 1);
        assert_eq!(usage.cooldown_left(1060), 0);
    }

    #[test]
    fn a_limit_frees_the_oldest_use_first() {
        let mut records = Records::default();
        records.record(1, EVERYWHERE, EVERYWHERE, used(1000));
        assert_eq!(records.get(1, EVERYWHERE).limited(HOURLY, 1001), None);
        assert_eq!(records.get(1, EVERYWHERE).left(HOURLY, 1001), Some(1));
        records.record(1, EVERYWHERE, EVERYWHERE, used(2000));
        let usage = records.get(1, EVERYWHERE);
        assert_eq!(usage.limited(HOURLY, 2000), Some(Limited::For(2600)));
        assert_eq!(usage.limited(HOURLY, 4600), None);
        let lowered = Limit { uses: 1, ..HOURLY };
        assert_eq!(usage.limited(lowered, 2000), Some(Limited::For(3600)));
    }

    #[test]
    fn a_window_of_zero_is_a_lifetime_limit() {
        let lifetime = Limit { uses: 1, window: 0 };
        let mut records = Records::default();
        let once = Use {
            counted: Some(0),
            ..used(5)
        };
        records.record(1, EVERYWHERE, EVERYWHERE, once);
        let usage = records.get(1, EVERYWHERE);
        assert_eq!(usage.limited(lifetime, u64::MAX), Some(Limited::ForEver));
        assert!(usage.recent.is_empty());
    }

    #[test]
    fn resetting_keeps_the_cooldown() {
        let mut records = Records::default();
        records.record(1, "world", "world", used(1000));
        records.record(1, "world_nether", "world_nether", used(1000));
        records.record(2, "world", "world", used(1000));
        assert_eq!(records.uses(1), 2);
        assert!(records.reset_limit(1, Some("world")));
        assert_eq!(records.uses(1), 1);
        assert_eq!(records.get(1, "world").cooldown_left(1000), 60);
        assert!(records.reset_limit(1, None));
        assert!(!records.reset_limit(1, None));
        assert_eq!(records.total(), 1);
    }

    #[test]
    fn records_survive_being_written() {
        let mut records = Records::default();
        records.record(u128::MAX, EVERYWHERE, "world", used(1000));
        let (read, damaged) = Records::read(&records.write());
        assert_eq!(read, records);
        assert!(damaged.is_empty());
        let (_, damaged) = Records::read("junk\n1|a|b|c|\n");
        assert_eq!(damaged, [1, 2]);
    }
}
