//! The one saved setting, in `%APPDATA%\OvergrownCursor\settings.txt`.

use std::path::PathBuf;
use std::{env, fs};

pub const DELAYS: [u64; 5] = [15, 30, 60, 120, 300];
const DEFAULT_DELAY: u64 = 60;
const KEY: &str = "delay_seconds";

pub struct Settings {
    pub delay_seconds: u64,
}

impl Settings {
    pub fn load() -> Self {
        let text = path().and_then(|p| fs::read_to_string(p).ok());
        Self::parse(&text.unwrap_or_default())
    }

    /// Unknown lines are ignored, and a bad value means the default.
    fn parse(text: &str) -> Self {
        let delay = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == KEY)
            .and_then(|(_, value)| value.trim().parse().ok())
            .filter(|seconds| (1..=86_400).contains(seconds));
        Self {
            delay_seconds: delay.unwrap_or(DEFAULT_DELAY),
        }
    }

    /// A failed save only means that the choice lasts until exit.
    pub fn save(&self) {
        if let Some(path) = path() {
            if let Some(folder) = path.parent() {
                let _ = fs::create_dir_all(folder);
            }
            let _ = fs::write(path, format!("{KEY}={}\n", self.delay_seconds));
        }
    }
}

fn path() -> Option<PathBuf> {
    let folder = PathBuf::from(env::var_os("APPDATA")?);
    Some(folder.join("OvergrownCursor").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_good_values_and_survives_bad_ones() {
        let delay = |text| Settings::parse(text).delay_seconds;
        assert_eq!(delay("delay_seconds=15\n"), 15);
        assert_eq!(delay("other=1\r\n delay_seconds = 300 \r\n"), 300);
        for bad in [
            "",
            "delay_seconds=",
            "delay_seconds=-5",
            "delay_seconds=0",
            "\u{0}\u{1}",
        ] {
            assert_eq!(delay(bad), DEFAULT_DELAY, "{bad:?}");
        }
        assert!(DELAYS.contains(&DEFAULT_DELAY));
    }
}
