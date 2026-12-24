//! Texts for players, in their own language (`lang/`), and for the console in English.

use soulshale_plugin::{Component, Player, TextColor, Uuid, translations};

use crate::config::Style;
use crate::core::{Core, lock};

/// Keys below this are shown as errors.
const ERRORS: &str = "error.";
const PREFIX: &str = "RTP » ";

/// The configured colours.
#[derive(Clone, Copy)]
pub struct Colors {
    pub primary: TextColor,
    pub text: TextColor,
    pub value: TextColor,
    pub error: TextColor,
}

impl Colors {
    pub fn of(style: &Style) -> Colors {
        let color = |name: &str, fallback| {
            TextColor::named(name)
                .or_else(|| TextColor::parse(name))
                .unwrap_or(fallback)
        };
        Colors {
            primary: color(&style.primary, TextColor::GOLD),
            text: color(&style.text, TextColor::GRAY),
            value: color(&style.value, TextColor::WHITE),
            error: color(&style.error, TextColor::RED),
        }
    }

    /// The color of a message key.
    fn of_key(self, key: &str) -> TextColor {
        if key.starts_with(ERRORS) {
            self.error
        } else {
            self.text
        }
    }
}

/// A translatable text with its arguments in the value color.
pub fn text(key: &str, args: &[&str], color: TextColor, value: TextColor) -> Component {
    let args = args.iter().map(|a| Component::text(*a).color(value));
    Component::translatable(format!("soulrtp.{key}"))
        .color(color)
        .args(args)
}

/// A chat line with the plugin's prefix.
pub fn line(core: &Core, key: &str, args: &[&str]) -> Component {
    let colors = Colors::of(&core.settings().style);
    Component::text(PREFIX).color(colors.primary).append(text(
        key,
        args,
        colors.of_key(key),
        colors.value,
    ))
}

/// An indented line below a headline, without the prefix.
pub fn detail(core: &Core, to: Option<Uuid>, key: &str, args: &[&str]) {
    let colors = Colors::of(&core.settings().style);
    match to {
        Some(player) => {
            let line = Component::text("  ").append(text(key, args, colors.text, colors.value));
            drop(Player::new(player).send(line));
        }
        None => soulshale_plugin::info!("  {}", plain(core, None, key, args)),
    }
}

/// Sends a message to a player, or writes it to the console; from any thread. A player who left
/// gets nothing.
pub fn tell(core: &Core, to: Option<Uuid>, key: &str, args: &[&str]) {
    match to {
        Some(player) => drop(Player::new(player).send(line(core, key, args))),
        None => soulshale_plugin::info!("{}", plain(core, None, key, args)),
    }
}

/// The words of a message in a player's language, for item names and the console.
pub fn plain(core: &Core, player: Option<Uuid>, key: &str, args: &[&str]) -> String {
    let locale = player.and_then(|p| lock(&core.locales).get(&p.to_u128()).cloned());
    let full = format!("soulrtp.{key}");
    let pattern = translations::pattern(&full, locale.as_deref().unwrap_or("en_us"))
        .or_else(|_| translations::pattern(&full, "en_us"))
        .unwrap_or(full);
    fill(&pattern, args)
}

/// `%s` and `%1$s` filled in, as the client would.
pub fn fill(pattern: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = pattern;
    while let Some(at) = rest.find('%') {
        out.push_str(rest.get(..at).unwrap_or_default());
        rest = rest.get(at + 1..).unwrap_or_default();
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('s') {
            out.push_str(args.get(next).copied().unwrap_or_default());
            next += 1;
            rest = after;
        } else if let Some((number, after)) = rest.split_once("$s") {
            let index = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            out.push_str(index.and_then(|i| args.get(i)).copied().unwrap_or_default());
            rest = after;
        } else {
            out.push('%');
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn patterns_are_filled() {
        assert_eq!(fill("%s pays %s 100%%", &["a", "b"]), "a pays b 100%");
        assert_eq!(fill("%2$s before %1$s", &["a", "b"]), "b before a");
        // What an argument holds is not filled again.
        assert_eq!(fill("%s and %s", &["%s", "x"]), "%s and x");
        assert_eq!(fill("100 % sure", &[]), "100 % sure");
    }

    fn keys(file: &str) -> BTreeSet<String> {
        file.lines()
            .filter_map(|l| l.trim().strip_prefix('"')?.split_once('"'))
            .map(|(key, _)| key.to_owned())
            .collect()
    }

    #[test]
    fn every_language_has_every_key() {
        let english = keys(include_str!("../lang/en_us.json"));
        assert_eq!(english, keys(include_str!("../lang/de.json")));
        assert!(english.iter().all(|k| k.starts_with("soulrtp.")));
    }

    #[test]
    fn every_key_the_code_names_exists() {
        let english = keys(include_str!("../lang/en_us.json"));
        let mut sources = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut missing = BTreeSet::new();
        while let Some(path) = sources.pop() {
            if path.is_dir() {
                sources.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            for prefix in [
                "error.",
                "menu.",
                "teleport.",
                "help.",
                "info.",
                "admin.",
                "sign.",
            ] {
                for (at, _) in code.match_indices(&format!("\"{prefix}")) {
                    let word = code[at + 1..].split('"').next().unwrap();
                    let is_key = !word.ends_with('.') && !word.contains(['{', ' ']);
                    if is_key && !english.contains(&format!("soulrtp.{word}")) {
                        missing.insert(word.to_owned());
                    }
                }
            }
        }
        assert_eq!(missing, BTreeSet::new());
    }
}
