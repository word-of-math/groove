//! Colors, the way people write them: `orange 35%`, `#ff8800`, `2700K`, `warm white`.

use regex_lite::Regex;
use std::sync::LazyLock;

/// A color and how bright it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    /// Red, green and blue, 0 to 255, as they'd look on a screen.
    pub rgb: [f32; 3],
    /// 0 is dark, 1 is full.
    pub level: f32,
}

impl Shade {
    pub const DARK: Shade = Shade { rgb: [255.0, 255.0, 255.0], level: 0.0 };

    pub fn new(hex: u32) -> Shade {
        Shade { rgb: [(hex >> 16) as f32, (hex >> 8 & 255) as f32, (hex & 255) as f32], level: 1.0 }
    }

    /// Part way from this color to another. Fading from or to dark keeps the color.
    pub fn toward(self, other: Shade, part: f32) -> Shade {
        let from = if self.level == 0.0 { Shade { rgb: other.rgb, level: 0.0 } } else { self };
        let to = if other.level == 0.0 { Shade { rgb: self.rgb, level: 0.0 } } else { other };
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Shade { rgb: std::array::from_fn(|i| mix(from.rgb[i], to.rgb[i])), level: mix(from.level, to.level) }
    }
}

pub const NAMES: &[(&str, u32)] = &[
    ("red", 0xff3b30), ("orange", 0xff7a1a), ("gold", 0xffb01f), ("yellow", 0xffd91a), ("lime", 0xa5e01b),
    ("green", 0x2fcf5b), ("mint", 0x3fe3b0), ("teal", 0x12c4bd), ("cyan", 0x22cfee), ("sky", 0x4db3ff),
    ("sky blue", 0x4db3ff), ("blue", 0x2f6bff), ("indigo", 0x5a4bff), ("violet", 0x8b5cf6), ("purple", 0xa04bff),
    ("magenta", 0xe03bff), ("pink", 0xff5fa8), ("hot pink", 0xff2d87), ("coral", 0xff6f5e), ("peach", 0xffa585),
    ("white", 0xffffff), ("warm white", 0xffd7a3), ("cool white", 0xdce9ff), ("candle", 0xff9b3f),
];

pub fn named(word: &str) -> Option<Shade> {
    NAMES.iter().find(|(name, _)| *name == word).map(|(_, hex)| Shade::new(*hex))
}

pub fn hex(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(|n| n.round().clamp(0.0, 255.0) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A name, a code or a warmth, with an optional percent for how bright.
pub fn read(text: &str) -> Option<Shade> {
    static PARTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)(?:\s+(\d{1,3})\s*%)?$").unwrap());
    let text = text.trim().to_lowercase();
    let parts = PARTS.captures(&text)?;
    let level = parts.get(2).map_or(1.0, |n| n.as_str().parse::<f32>().unwrap_or(100.0).min(100.0) / 100.0);
    let name = parts.get(1)?.as_str().trim();
    let shade = |hex: u32| Some(Shade { level, ..Shade::new(hex) });

    if let Some(code) = name.strip_prefix('#') {
        let full: String = if code.len() == 3 { code.chars().flat_map(|c| [c, c]).collect() } else { code.into() };
        return if full.len() == 6 { shade(u32::from_str_radix(&full, 16).ok()?) } else { None };
    }
    if let Some(kelvin) = name.strip_suffix('k').and_then(|n| n.trim().parse::<f32>().ok()).filter(|n| (1000.0..=99999.0).contains(n)) {
        let cool = ((kelvin - 1800.0) / 4700.0).clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * cool;
        return Some(Shade { rgb: [mix(255.0, 220.0), mix(155.0, 233.0), mix(63.0, 255.0)], level });
    }
    named(name).map(|found| Shade { level, ..found })
}

/// The known word that's most like this one, if any is close. For "did you mean".
pub fn closest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<String> {
    if word.is_empty() {
        return None;
    }
    let near = |name: &str| if name.starts_with(word) || word.starts_with(name) { 1 } else { slips(word, name) };
    let (name, distance) = known.into_iter().map(|name| (name, near(name))).min_by_key(|(_, distance)| *distance)?;
    (distance <= (word.chars().count() / 3).max(1)).then(|| name.to_string())
}

/// How many slips turn one word into another: a letter missing, added, wrong, or two swapped.
fn slips(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut before = vec![];
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut next = vec![i];
        for j in 1..=b.len() {
            next.push((next[j - 1] + 1).min(row[j] + 1).min(row[j - 1] + usize::from(a[i - 1] != b[j - 1])));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                next[j] = next[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut row, next);
    }
    row[b.len()]
}
