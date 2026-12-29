//! A room is a list of things and where they stand. Things that are lights point to one:
//!
//! ```text
//! room Bedroom
//! wall Night
//!
//! bed        at 50 --> headboard
//! nightstand at 24 --> left
//! plant      at 23
//! ```
//!
//! The server only needs to know which lights are in the room. Drawing it, and moving things
//! around, is up to the web app, which reads and writes the same file in `web/src/pieces.js`.

use super::groove::{split_arrows, without_note};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub title: String,
    /// The lights, in the order they're written.
    pub lights: Vec<String>,
}

pub fn read(text: &str) -> Room {
    let mut lights: Vec<String> = vec![];
    for line in text.lines() {
        let mut parts = split_arrows(without_note(line)).into_iter().skip(1);
        if let Some((light, _)) = parts.next().filter(|(light, _)| !light.is_empty())
            && !lights.iter().any(|one| one.eq_ignore_ascii_case(&light))
        {
            lights.push(light);
        }
    }
    Room { title: super::title(text, "room").unwrap_or_default(), lights }
}

/// The same text, with every arrow to one light pointing to another name, or to nothing.
pub fn point(text: &str, from: &str, to: Option<&str>) -> String {
    let lines = text.lines().map(|line| {
        let parts = split_arrows(without_note(line));
        if parts.len() < 2 || !parts[1].0.eq_ignore_ascii_case(from) {
            return line.to_string();
        }
        match to {
            Some(name) => format!("{} --> {name}", line[..line.find(['-', '—', '–', '→']).unwrap_or(line.len())].trim_end()),
            None => parts[0].0.clone(),
        }
    });
    lines.collect::<Vec<_>>().join("\n") + "\n"
}

/// Something in a room that could be a light.
#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    pub line: usize,
    /// "Nightstand on the left"
    pub name: String,
    pub light: Option<String>,
}

const LIGHTS: [&str; 12] = ["bed", "nightstand", "sofa", "desk", "cabinet", "shelf", "floor lamp", "table lamp", "pendant", "led strip", "tv", "monitor"];

/// Everything in a room that could be a light, for the command line. The app draws the same list.
pub fn seats(text: &str) -> Vec<Seat> {
    let things: Vec<(usize, String, f64, Option<String>)> = text.lines().enumerate().filter_map(|(line, raw)| {
        let parts = split_arrows(without_note(raw));
        let (name, rest) = parts.first()?.0.split_once(" at ")?;
        let name = name.trim().to_lowercase();
        let at = rest.split_whitespace().next()?.parse().ok()?;
        LIGHTS.contains(&name.as_str()).then(|| (line, name, at, parts.get(1).map(|(light, _)| light.clone()).filter(|light| !light.is_empty())))
    }).collect();
    things.iter().map(|(line, name, at, light)| {
        let twins: Vec<f64> = things.iter().filter(|(_, other, ..)| other == name).map(|(_, _, at, _)| *at).collect();
        let (first, last) = (twins.iter().copied().fold(f64::MAX, f64::min), twins.iter().copied().fold(f64::MIN, f64::max));
        let side = if twins.len() < 2 { "" } else if *at <= first { " on the left" } else if *at >= last { " on the right" } else { " in the middle" };
        let title = name[..1].to_uppercase() + &name[1..];
        Seat { line: *line, name: format!("{title}{side}"), light: light.clone() }
    }).collect()
}

/// The same text, with a thing tied to a light. Without a line, a new strip goes up on the wall for it.
pub fn seat(text: &str, line: Option<usize>, light: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match line.and_then(|line| lines.get_mut(line)) {
        Some(one) => *one = format!("{} --> {light}", split_arrows(without_note(one))[0].0),
        None => lines.push(format!("led strip at {} up 80 --> {light}", [50, 25, 75][lines.iter().filter(|line| line.starts_with("led strip")).count() % 3])),
    }
    lines.join("\n") + "\n"
}
