//! Durations and amounts as players read them.

/// `1d 2h 3m 4s`, without the parts that are zero.
pub fn duration(seconds: u64) -> String {
    let parts = [
        (seconds / 86_400, "d"),
        (seconds / 3600 % 24, "h"),
        (seconds / 60 % 60, "min"),
        (seconds % 60, "s"),
    ];
    let text: Vec<String> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect();
    if text.is_empty() {
        "0 s".to_owned()
    } else {
        text.join(" ")
    }
}

/// A price without needless zeros, for servers whose economy cannot format one.
pub fn amount(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_name_their_parts() {
        assert_eq!(duration(0), "0 s");
        assert_eq!(duration(61), "1 min 1 s");
        assert_eq!(duration(90_000), "1 d 1 h");
    }

    #[test]
    fn amounts_drop_needless_zeros() {
        assert_eq!(amount(50.0), "50");
        assert_eq!(amount(2.5), "2.5");
        assert_eq!(amount(100.0), "100");
        assert_eq!(amount(0.25), "0.25");
    }
}
