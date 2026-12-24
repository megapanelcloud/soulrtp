//! The only module that reads and writes files.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use soulshale_plugin::data_dir;

use crate::config::Settings;
use crate::logic::records::Records;

const RECORDS: &str = "players.txt";

fn folder() -> Result<PathBuf, String> {
    data_dir().map_err(|e| e.to_string())
}

pub fn read_config() -> Result<Settings, String> {
    let text = std::fs::read_to_string(folder()?.join("config.toml")).map_err(|e| e.to_string())?;
    Settings::parse(&text)
}

/// The players' records and the lines that could not be read; a damaged file is kept beside it.
pub fn read_records() -> Result<(Records, Vec<usize>), String> {
    read(&folder()?.join(RECORDS)).map_err(|e| format!("{RECORDS}: {e}"))
}

fn read(path: &Path) -> io::Result<(Records, Vec<usize>)> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let (records, damaged) = Records::read(&text);
    if !damaged.is_empty() {
        std::fs::copy(path, path.with_extension("damaged"))?;
    }
    Ok((records, damaged))
}

/// Writes of one file happen one after the other.
static WRITING: Mutex<()> = Mutex::new(());

/// Replaces the records file; a crash leaves the old or the new one.
pub fn write_records(text: &str) -> Result<(), String> {
    let _order = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    write(&folder()?.join(RECORDS), text).map_err(|e| format!("{RECORDS}: {e}"))
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    let next = path.with_extension("tmp");
    let mut file = std::fs::File::create(&next)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&next, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::records::Use;

    #[test]
    fn records_are_written_and_read() {
        let dir = std::env::temp_dir().join(format!("soulrtp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(RECORDS);
        assert_eq!(read(&path).unwrap().0, Records::default());
        let mut records = Records::default();
        records.record(
            7,
            "",
            "",
            Use {
                now: 10,
                cooldown: 5,
                counted: None,
            },
        );
        write(&path, &records.write()).unwrap();
        assert_eq!(read(&path).unwrap().0, records);
        std::fs::write(&path, "nonsense\n").unwrap();
        assert_eq!(read(&path).unwrap().1, [1]);
        assert!(path.with_extension("damaged").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
