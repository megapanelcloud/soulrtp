//! What a teleport sign says, and the JSON its lines are written as.

/// Where a sign sends whoever clicks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignCommand {
    Here,
    World { world: String, biomes: Vec<String> },
    Biomes(Vec<String>),
    Location(String),
}

/// The lines below the title, read as the words of `/rtp`.
pub fn parse(text: &str) -> Option<SignCommand> {
    let mut words = text
        .split([' ', ','])
        .filter(|w| !w.is_empty())
        .map(str::to_owned);
    let Some(first) = words.next() else {
        return Some(SignCommand::Here);
    };
    let command = match first.to_ascii_lowercase().as_str() {
        "rtp" | "/rtp" => SignCommand::Here,
        "world" => SignCommand::World {
            world: words.next()?,
            biomes: words.by_ref().collect(),
        },
        "biome" => {
            let biomes: Vec<String> = words.by_ref().collect();
            if biomes.is_empty() {
                return None;
            }
            SignCommand::Biomes(biomes)
        }
        "location" => SignCommand::Location(words.next()?),
        _ => return None,
    };
    words.next().is_none().then_some(command)
}

/// A string as JSON.
pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_say_what_the_command_says() {
        assert_eq!(parse(""), Some(SignCommand::Here));
        assert_eq!(parse("rtp"), Some(SignCommand::Here));
        assert_eq!(
            parse("world world_nether"),
            Some(SignCommand::World {
                world: "world_nether".to_owned(),
                biomes: Vec::new()
            })
        );
        assert_eq!(
            parse("biome plains, forest"),
            Some(SignCommand::Biomes(vec![
                "plains".to_owned(),
                "forest".to_owned()
            ]))
        );
        assert_eq!(
            parse("location spawn"),
            Some(SignCommand::Location("spawn".to_owned()))
        );
        for wrong in ["world", "biome", "location", "location a b", "fly"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }
}
