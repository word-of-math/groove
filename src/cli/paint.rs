//! Colors, little squares and the logo.
//!
//! Plain words use the terminal's own sixteen colors, so they fit whatever theme you like. Only
//! lights show their real colors, as close as the terminal can get.

use std::io::IsTerminal;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
enum Depth {
    /// Not a terminal, or `NO_COLOR` is set.
    None,
    Some,
    Every,
}

fn depth() -> Depth {
    static DEPTH: OnceLock<Depth> = OnceLock::new();
    *DEPTH.get_or_init(|| {
        let set = |name: &str| std::env::var(name).unwrap_or_default().to_lowercase();
        if !set("NO_COLOR").is_empty() || (!std::io::stdout().is_terminal() && set("CLICOLOR_FORCE").is_empty()) || set("TERM") == "dumb" {
            return Depth::None;
        }
        let every = ["truecolor", "24bit"].contains(&set("COLORTERM").as_str())
            || ["kitty", "ghostty", "alacritty", "wezterm", "direct", "foot", "rio"].iter().any(|name| set("TERM").contains(name))
            || ["iterm", "wezterm", "vscode", "ghostty", "rio", "zed"].iter().any(|name| set("TERM_PROGRAM").contains(name));
        if every { Depth::Every } else { Depth::Some }
    })
}

/// Whether someone is looking at this in a real terminal.
pub fn live() -> bool {
    std::io::stdout().is_terminal() && std::io::stdin().is_terminal()
}

pub fn has_color() -> bool {
    depth() != Depth::None
}

fn wrap(text: &str, code: &str) -> String {
    if depth() == Depth::None || text.is_empty() {
        return text.to_string();
    }
    // Something colored inside ends its own color, so pick this one up again after it.
    format!("\x1b[{code}m{}\x1b[0m", text.replace("\x1b[0m", &format!("\x1b[0m\x1b[{code}m")))
}

pub fn bold(text: &str) -> String { wrap(text, "1") }
pub fn dim(text: &str) -> String { wrap(text, "38;5;245") }
pub fn command(text: &str) -> String { wrap(text, "36") }
pub fn switch(text: &str) -> String { wrap(text, "35") }
pub fn number(text: &str) -> String { wrap(text, "33") }
pub fn good(text: &str) -> String { wrap(text, "32") }
pub fn bad(text: &str) -> String { wrap(text, "31") }

pub type Rgb = [u8; 3];

/// A color the terminal understands, for letters (38) or behind them (48).
fn code([r, g, b]: Rgb, place: u8) -> String {
    if depth() == Depth::Every {
        return format!("{place};2;{r};{g};{b}");
    }
    // The closest of the 216 colors every terminal has, or one of its grays.
    let step = |n: u8| if n < 48 { 0 } else if n < 115 { 1 } else { (u16::from(n) - 35) / 40 };
    let shown = |step: u16| if step == 0 { 0 } else { 55 + 40 * i32::from(step) };
    let steps = [step(r), step(g), step(b)];
    let gray = ((i32::from(r) + i32::from(g) + i32::from(b)) / 3 - 3).clamp(0, 239) / 10;
    let off = |other: [i32; 3]| [r, g, b].iter().zip(other).map(|(a, b)| (i32::from(*a) - b).pow(2)).sum::<i32>();
    if off([8 + gray * 10; 3]) < off(steps.map(shown)) {
        return format!("{place};5;{}", 232 + gray.min(23));
    }
    format!("{place};5;{}", 16 + 36 * steps[0] + 6 * steps[1] + steps[2])
}

pub fn colored(text: &str, rgb: Rgb) -> String {
    wrap(text, &code(rgb, 38))
}

/// Two half squares in one character: one color above, one below. Nothing means see-through.
pub fn half(top: Option<Rgb>, bottom: Option<Rgb>) -> String {
    match (top, bottom) {
        (None, None) => " ".into(),
        (Some(top), None) => colored("▀", top),
        (None, Some(bottom)) => colored("▄", bottom),
        (Some(top), Some(bottom)) if top == bottom => colored("█", top),
        (Some(top), Some(bottom)) => if depth() == Depth::None { "█".into() } else { wrap("▀", &format!("{};{}", code(top, 38), code(bottom, 48))) },
    }
}

pub const UNLIT: Rgb = [70, 77, 108];

pub fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * part.clamp(0.0, 1.0)).round() as u8)
}

/// A strip of little squares, as many lit as the light is bright.
pub fn strip(rgb: Rgb, level: f32, total: usize) -> String {
    let lit = if level <= 0.0 { 0 } else { ((level * total as f32).round() as usize).clamp(1, total) };
    let squares = |many: usize, mark: &str| std::iter::repeat_n(mark, many).collect::<Vec<_>>().join(" ");
    if depth() == Depth::None {
        return format!("{}{}{}", squares(lit, "#"), if lit > 0 && lit < total { " " } else { "" }, squares(total - lit, "."));
    }
    let gap = if lit > 0 && lit < total { " " } else { "" };
    format!("{}{gap}{}", colored(&squares(lit, "▄"), rgb), colored(&squares(total - lit, "▄"), UNLIT))
}

pub fn swatch(colors: &[Rgb]) -> String {
    if depth() == Depth::None { String::new() } else { colors.iter().map(|rgb| colored("▄▄", *rgb)).collect() }
}

/// The letters of the name, as squares. Two rows make one line of text.
const LETTERS: [(char, [&str; 10]); 5] = [
    ('g', [".######", "#######", "##...##", "##...##", "##...##", "#######", ".######", ".....##", "#######", "######."]),
    ('r', ["##.###", "######", "###...", "##....", "##....", "##....", "##....", "", "", ""]),
    ('o', [".#####.", "#######", "##...##", "##...##", "##...##", "#######", ".#####.", "", "", ""]),
    ('v', ["##...##", "##...##", "##...##", "##...##", "###.###", ".#####.", "..###..", "", "", ""]),
    ('e', [".#####.", "#######", "##...##", "#######", "##.....", "#######", ".######", "", "", ""]),
];

/// Warm to cool, like an evening.
const SWEEP: [Rgb; 6] = [[255, 106, 61], [255, 171, 46], [255, 211, 77], [255, 95, 168], [166, 107, 255], [77, 141, 255]];

/// The logo, five lines tall and 46 characters wide.
pub fn logo() -> Vec<String> {
    let word: Vec<&[&str; 10]> = "groove".chars().filter_map(|c| LETTERS.iter().find(|(letter, _)| *letter == c).map(|(_, rows)| rows)).collect();
    let row = |y: usize| -> Vec<bool> {
        word.iter().flat_map(|rows| {
            let width = rows.iter().map(|row| row.len()).max().unwrap_or(0);
            let mut cells: Vec<bool> = rows[y].chars().map(|c| c == '#').collect();
            cells.resize(width + 1, false);
            cells
        }).collect()
    };
    (0..5).map(|line| {
        let (top, bottom) = (row(line * 2), row(line * 2 + 1));
        let last = (top.len() - 2) as f32;
        let mut text = String::new();
        for x in 0..top.len() {
            let place = (x as f32 / last).min(0.9999) * (SWEEP.len() - 1) as f32;
            let color = mix(SWEEP[place as usize], SWEEP[place as usize + 1], place.fract());
            text += &half(top[x].then_some(color), bottom[x].then_some(color));
        }
        text
    }).collect()
}

/// How wide some text looks, without the color codes in it.
pub fn width(text: &str) -> usize {
    let mut wide = 0;
    let mut inside = false;
    for c in text.chars() {
        match c {
            '\x1b' => inside = true,
            'm' if inside => inside = false,
            _ if inside => {}
            _ => wide += 1,
        }
    }
    wide
}

pub fn pad(text: &str, wide: usize) -> String {
    format!("{text}{}", " ".repeat(wide.saturating_sub(width(text))))
}

/// A command the way it's typed, with its parts in their colors.
pub fn typed(text: &str) -> String {
    let words: Vec<&str> = text.split(' ').collect();
    words.iter().enumerate().map(|(i, word)| {
        if i == 0 { bold(word) } else if word.starts_with("--") { switch(word) } else if words[i - 1].starts_with("--") { number(word) } else if i == 1 { command(word) } else { word.to_string() }
    }).collect::<Vec<_>>().join(" ")
}
