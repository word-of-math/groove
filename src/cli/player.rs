//! The live player: what each line of a groove plays, the wires, and the lights at the end of them.

use super::ask::{Canvas, Raw, key};
use super::paint::{self, Rgb, UNLIT, bold, colored, dim, good, mix, number, pad, typed};
use super::{Home, Result, key_hint, open_editor, send, title};
use crate::lang::color::Shade;
use crate::lang::groove::{Groove, read_for_room};
use crate::lang::theme;
use crossterm::event::KeyCode;
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Behind the picture of a pattern.
const BOARD: Rgb = [39, 44, 64];
const WHITE: Rgb = [255; 3];

/// Asks the server how things are, on the side, so the picture never waits for an answer.
fn news() -> (Sender<()>, Receiver<(Home, Instant)>) {
    let (ask, asked) = channel();
    let (tell, told) = channel();
    std::thread::spawn(move || {
        loop {
            if let Ok(home) = Home::get() && tell.send((home, Instant::now())).is_err() {
                return;
            }
            // Once a second, or right away after a key.
            if asked.recv_timeout(Duration::from_secs(1)) == Err(std::sync::mpsc::RecvTimeoutError::Disconnected) {
                return;
            }
        }
    });
    (ask, told)
}

struct Show {
    room: Value,
    groove: Groove,
    lights: Vec<String>,
    /// Where the groove was when the server said so.
    heard: Instant,
}

impl Show {
    fn new(home: &Home, place: &str, heard: Instant) -> Option<Show> {
        let playing = |room: &&Value| !room["groove"].is_null();
        let room = home.rooms().iter().find(|room| room["name"] == place && playing(room)).or_else(|| home.rooms().iter().find(playing))?;
        let names = home.names(room);
        let mut groove = read_for_room(home.file("grooves", room["groove"].as_str()?)?, &names);
        let theme = room["theme"].as_str().map(str::to_string).or(groove.theme.clone());
        if let Some(text) = theme.and_then(|word| home.find("themes", "theme", &word)).and_then(|id| home.file("themes", &id).map(str::to_string)) {
            groove.wear(&theme::read(&text).colors);
        }
        Some(Show { room: room.clone(), groove, lights: names.into_iter().map(|light| light.name).collect(), heard })
    }

    fn beat(&self) -> f64 {
        let passed = if self.room["playing"] == true { self.heard.elapsed().as_secs_f64() * self.groove.pace() } else { 0.0 };
        let beat = self.room["beat"].as_f64().unwrap_or(0.0) + passed;
        if self.groove.once { beat.min(self.groove.beats() - 0.001) } else { beat }
    }

    fn draw(&self, theme: Option<&str>) -> Vec<String> {
        let beat = self.beat();
        let (wide, tall) = crossterm::terminal::size().map_or((80, 24), |(wide, tall)| (usize::from(wide), usize::from(tall)));
        let label = |i: usize| self.groove.wires[i].patterns.iter().map(|(p, times)| if *times == 1.0 { self.groove.patterns[*p].name.clone() } else { format!("{} x{times}", self.groove.patterns[*p].name) }).collect::<Vec<_>>().join(", ");
        let labels: Vec<String> = (0..self.groove.wires.len()).map(label).collect();
        let first = labels.iter().map(|label| label.chars().count()).max().unwrap_or(0).min(18) + 2;
        let names = self.lights.iter().map(|name| name.chars().count()).max().unwrap_or(0) + 2;
        let picture = wide.saturating_sub(2 + first + 9 + names + 14).clamp(12, 48);
        let lamps = self.groove.at(beat, self.lights.len());

        let mut about = format!("{}, tempo {}", self.room["name"].as_str().unwrap_or_default().to_lowercase(), number(&format!("{}", self.groove.tempo)));
        if let Some(over) = self.groove.over {
            about = format!("{}, once over {}", self.room["name"].as_str().unwrap_or_default().to_lowercase(), number(&format!("{} min", (over / 60.0).round())));
        }
        if let Some(theme) = theme {
            about += &format!(", wearing {theme}");
        }
        if self.room["playing"] != true {
            about += if self.groove.once && beat >= self.groove.beats() - 0.01 { ", done" } else { ", paused" };
        }
        let mut lines = vec![String::new(), format!("  {}   {}", bold(&self.groove.title), dim(&about)), String::new()];

        let mut blocks = vec![];
        for (i, wire) in self.groove.wires.iter().enumerate() {
            let ends: Vec<(usize, f64)> = wire.stops.iter().flat_map(|stop| stop.lights.iter().map(|light| (*light, stop.late))).collect();
            // Room to breathe between the lights, unless the window is small.
            let roomy = self.groove.wires.iter().map(|wire| wire.stops.iter().map(|stop| stop.lights.len()).sum::<usize>() * 2 + 2).sum::<usize>() + 6 < tall;
            let step = if roomy { 2 } else { 1 };
            let rows = 3.max((ends.len().max(1) - 1) * step + 1);
            let (top, middle) = ((rows - 3) / 2, (rows - 3) / 2 + 1);
            let start = (rows - ((ends.len().max(1) - 1) * step + 1)) / 2;
            let last = start + (ends.len().max(1) - 1) * step;
            let columns: Vec<(Shade, bool)> = (0..picture).map(|x| {
                let here = (x as f64 + 0.5) / picture as f64 * wire.beats;
                let head = (beat % wire.beats.max(0.01)) / wire.beats.max(0.01) * picture as f64;
                (self.groove.wire_color(wire, here), head as usize == x)
            }).collect();
            let color = shade_of(self.groove.wire_color(wire, beat));
            blocks.push((0..rows).map(|row| {
                let name = if row == middle { bold(&labels[i].chars().take(first - 2).collect::<String>()) } else { String::new() };
                let bars = if (top..top + 3).contains(&row) { bars(&columns, row - top) } else { " ".repeat(picture) };
                let end = (row >= start && (row - start).is_multiple_of(step)).then(|| ends.get((row - start) / step)).flatten();
                // From the picture along the middle, up and down a trunk, and out to each light.
                let trunk = if ends.len() < 2 { if row == middle { "─" } else { " " } } else {
                    match (row == start, row == last, row == middle, end.is_some()) {
                        (true, _, false, _) => "╭",
                        (_, true, false, _) => "╰",
                        (true, _, true, _) => "┬",
                        (_, true, true, _) => "┴",
                        (_, _, true, true) => "┼",
                        (_, _, true, false) => "┤",
                        (_, _, false, true) => "├",
                        _ if row > start && row < last => "│",
                        _ => " ",
                    }
                };
                let wires = format!("{}{trunk}{}", if row == middle { " ──" } else { "   " }, if end.is_some() || (ends.len() < 2 && row == middle) { "───" } else { "   " });
                let light = end.map_or(String::new(), |(light, _)| {
                    let shade = lamps[*light].unwrap_or(Shade::DARK);
                    format!("{}{}", pad(&self.lights[*light], names), colored(&["▄"; 7].join(" "), shade_of(shade)))
                });
                format!("  {}{bars}{} {light}", pad(&name, first), colored(&wires, color))
            }).collect::<Vec<_>>());
        }
        if blocks.is_empty() {
            lines.push(format!("  {}", dim("Nothing in this groove is connected to a light yet.")));
        }
        for (i, block) in blocks.into_iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
            }
            lines.extend(block);
        }
        let hints = [("space", if self.room["playing"] == true { "pause" } else { "play" }), ("up down", "tempo"), ("t", "theme"), ("e", "edit"), ("q", "quit, it keeps playing")];
        lines.extend([String::new(), format!("  {}", hints.iter().map(|(key, says)| key_hint(key, says)).collect::<Vec<_>>().join("   "))]);
        lines
    }
}

/// A light's color as it looks from across the room: dim ones fade into the unlit gray.
fn shade_of(shade: Shade) -> Rgb {
    let rgb = shade.rgb.map(|n| n.round() as u8);
    mix(UNLIT, rgb, if shade.level <= 0.0 { 0.0 } else { 0.3 + 0.7 * shade.level })
}

/// One of the three lines of the picture. A column is as tall as its color is bright.
fn bars(columns: &[(Shade, bool)], line: usize) -> String {
    columns.iter().map(|(shade, head)| {
        let tall = if shade.level <= 0.0 { 0 } else { ((shade.level * 6.0).round() as usize).max(1) };
        let half = |row: usize| {
            let lit = 6 - row <= tall;
            let color = if lit { shade.rgb.map(|n| n.round() as u8) } else { BOARD };
            (lit || paint::has_color()).then(|| if *head { mix(color, WHITE, 0.55) } else { color })
        };
        paint::half(half(line * 2), half(line * 2 + 1))
    }).collect()
}

pub fn watch(place: &str) -> Result {
    let (ask, told) = news();
    let mut home: Option<Home> = None;
    let mut show = None;
    let mut canvas = Canvas::default();
    let mut raw = Some(Raw::new()?);
    let mut themes: Vec<(String, String)> = vec![];
    loop {
        while let Ok((new, heard)) = told.try_recv() {
            themes = new.titles("themes", "theme");
            show = Show::new(&new, place, heard);
            if show.is_none() {
                drop(raw.take());
                println!("  {}", dim("Nothing is playing anymore."));
                return Ok(());
            }
            home = Some(new);
        }
        let Some(now) = &show else {
            key(Duration::from_millis(30))?;
            continue;
        };
        let room = now.room["id"].as_str().unwrap_or_default().to_string();
        let groove = now.room["groove"].as_str().unwrap_or_default().to_string();
        let wearing = now.room["theme"].as_str().and_then(|id| themes.iter().find(|(_, one)| one == id)).map(|(title, _)| title.clone()).or(now.groove.theme.clone());
        canvas.draw(&now.draw(wearing.as_deref()))?;
        let tempo = |by: f64| -> Result {
            if now.groove.over.is_some() {
                return Ok(());
            }
            let text = home.as_ref().and_then(|home| home.file("grooves", &groove)).unwrap_or_default();
            let tempo = (now.groove.tempo + by).clamp(5.0, 400.0);
            send("PUT", &format!("files/grooves/{groove}"), Some(json!(set_line(text, "tempo", &tempo.to_string())))).map(|_| ())
        };
        let place = json!(format!("room:{room}"));
        match key(Duration::from_millis(80))? {
            Some(KeyCode::Char(' ')) => drop(send("POST", "ask", Some(json!({ "in": place, "playing": now.room["playing"] != true })))?),
            Some(KeyCode::Up | KeyCode::Char('k')) => tempo(5.0)?,
            Some(KeyCode::Down | KeyCode::Char('j')) => tempo(-5.0)?,
            Some(KeyCode::Char('t')) => {
                // Round and round: every theme, and then its own colors.
                let next = now.room["theme"].as_str().map_or(Some(0), |id| themes.iter().position(|(_, one)| one == id).map(|i| i + 1)).and_then(|i| themes.get(i)).map_or("", |(_, id)| id);
                send("POST", "ask", Some(json!({ "in": place, "theme": next })))?;
            }
            Some(KeyCode::Char('e')) => {
                drop(raw.take());
                open_editor("grooves", "groove", &groove)?;
                raw = Some(Raw::new()?);
                canvas = Canvas::default();
            }
            Some(KeyCode::Esc | KeyCode::Char('q')) => {
                drop(raw.take());
                let name = &now.groove.title;
                println!("  {} keeps playing. {}\n", good(if name.is_empty() { &groove } else { name }), typed("groove stop"));
                return Ok(());
            }
            _ => continue,
        }
        let _ = ask.send(());
    }
}

/// Change a line such as `tempo 80`, or put it right under the title.
fn set_line(text: &str, word: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match lines.iter().position(|line| line.trim_start().to_lowercase().split_whitespace().next() == Some(word) && !line.contains(['|', '=', ':'])) {
        Some(at) => lines[at] = format!("{word} {value}"),
        None => lines.insert(usize::from(title(text, "groove").is_some()), format!("{word} {value}")),
    }
    lines.join("\n") + "\n"
}
