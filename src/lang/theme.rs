//! A theme is a list of colors to put on any groove:
//!
//! ```text
//! theme Miami
//!
//! hot pink
//! teal
//! peach
//! violet
//! ```

use super::color::{self, Shade, closest};
use super::groove::{Line, Problem, without_note};

#[derive(Clone, Debug, Default)]
pub struct Theme {
    pub colors: Vec<Shade>,
    pub problems: Vec<Problem>,
}

pub fn read(text: &str) -> Theme {
    let mut theme = Theme::default();
    for (number, raw) in text.lines().enumerate() {
        let words = without_note(raw).trim();
        if words.is_empty() || words.to_lowercase().starts_with("theme ") {
            continue;
        }
        // Giving a color a name of its own is fine too: rose = hot pink
        let value = words.split_once('=').map_or(words, |(_, value)| value.trim());
        match color::read(value) {
            Some(shade) => theme.colors.push(shade),
            None => {
                let lower = value.to_lowercase();
                let guess = closest(&lower, color::NAMES.iter().map(|(name, _)| *name));
                let line = Line { number, raw };
                theme.problems.push(line.typo(value, format!("I don’t know the color “{lower}”."), guess, "Try a name like orange, or a code like #ff8800."));
            }
        }
    }
    theme
}
