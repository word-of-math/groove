//! How a groove is written.
//!
//! Three moves, each with its own mark:
//!
//! ```text
//! ember = orange 35%            name a color
//! fire | ember . flame - |      write a pattern, one mark per beat
//! fire --> headboard            connect it to lights
//! ```
//!
//! Marks in a pattern: a color lights up, `.` goes dark, `-` holds, `~` fades toward the next color,
//! `name?` happens about half the time, `any` picks one of the groove's colors, `( )` shares one beat,
//! and `|` is a bar line that's only there for your eyes.
//!
//! An arrow always means "then it goes to":
//!
//! ```text
//! a --> left & right                 both at once
//! a --> left --> head --> right      travels, one beat between stops
//! a --> left -- 2 beats --> right    travels, two beats between stops
//! a x4 --> b --> everything          a four times, then b, on every light
//! ```
//!
//! The web app has the same reader in `web/src/core.js`, so typing shows up at once.
//! `tests/same_as_web.rs` makes sure the two agree.

use super::color::{self, Shade, closest};
use regex_lite::Regex;
use serde::Serialize;
use std::sync::LazyLock;

/// A light a groove can connect to.
#[derive(Clone, Debug, Default)]
pub struct LightName {
    pub name: String,
    /// Other words that mean this light.
    pub also: Vec<String>,
    /// Rooms and groups it belongs to.
    pub groups: Vec<String>,
}

/// Something to fix, in plain words. The rest of the groove still plays.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    /// Counted from 0.
    pub line: usize,
    /// Where it starts and ends on the line, in characters.
    pub from: usize,
    pub to: usize,
    pub message: String,
    pub hint: String,
    /// What to put there instead, if there's a good guess.
    pub fix: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Color(Shade),
    Dark,
    Hold,
    Fade,
    Any,
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub at: f64,
    pub beats: f64,
    pub mark: Mark,
    pub maybe: bool,
}

#[derive(Clone, Debug)]
pub struct Named {
    pub name: String,
    pub shade: Shade,
}

#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub name: String,
    pub cells: Vec<Cell>,
    pub beats: f64,
    seed: f64,
}

#[derive(Clone, Debug)]
pub struct Stop {
    /// Places in the list of lights the groove was read with.
    pub lights: Vec<usize>,
    /// How many beats later than the first stop.
    pub late: f64,
}

#[derive(Clone, Debug)]
pub struct Wire {
    /// Which patterns play one after another, and how many times each.
    pub patterns: Vec<(usize, f64)>,
    pub stops: Vec<Stop>,
    pub beats: f64,
}

#[derive(Clone, Debug)]
pub struct Groove {
    pub title: String,
    /// Beats per minute.
    pub tempo: f64,
    pub once: bool,
    /// How long one play takes, in seconds, for things like a sunrise.
    pub over: Option<f64>,
    pub theme: Option<String>,
    pub colors: Vec<Named>,
    pub patterns: Vec<Pattern>,
    pub wires: Vec<Wire>,
    pub problems: Vec<Problem>,
    /// Every place the arrows point to, in order, without repeats.
    pub words: Vec<String>,
}

const SETTINGS: [&str; 5] = ["tempo", "once", "loop", "over", "theme"];
const EVERY: [&str; 3] = ["everything", "all", "every light"];

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
// Phones like to turn -- into a long dash, so those count as arrows too.
pattern!(ARROW, r"\s*(?:(?:--|—|–)\s+([^->|—–][^>|]*?)\s+(?:--+>|->|—>|–>)|(?:--+>|->|—>|–>|→|⟶)(?:\|([^|]*)\|)?)\s*");
pattern!(HEADER, r"(?i)^groove\s+(.+)$");
pattern!(NOTE, r"(^|\s)#(\s|$)");
pattern!(MARKS, r"\(|\)|\||[^\s()|]+");
pattern!(TIMES, r"(?i)^(.*?)\s*[x×]\s*(\d+)$");
pattern!(NUMBER, r"\d+(?:\.\d+)?");
pattern!(FRACTION, r"(\d+)\s*/\s*(\d+)");
pattern!(OVER, r"over\s+(\d+(?:\.\d+)?)\s*(s|m|h)");
pattern!(PERCENT, r"\s+\d{1,3}\s*%$");
pattern!(SPLIT, r"(?i)\s*(?:&|,|\band\b)\s*");

/// Where a line stops and a note starts: `# like this`, but not `#ff8800`.
pub fn without_note(line: &str) -> &str {
    match NOTE.captures(line) {
        Some(found) => &line[..found.get(1).unwrap().end()],
        None => line,
    }
}

/// The parts of a line between its arrows, each with the words written on the arrow before it.
pub fn split_arrows(line: &str) -> Vec<(String, Option<String>)> {
    let mut parts = Vec::new();
    let mut rest = line;
    let mut label = None;
    while let Some(arrow) = ARROW.captures(rest) {
        let whole = arrow.get(0).unwrap();
        parts.push((rest[..whole.start()].trim().to_string(), label));
        label = arrow.get(1).or(arrow.get(2)).map(|words| words.as_str().trim().to_string());
        rest = &rest[whole.end()..];
    }
    parts.push((rest.trim().to_string(), label));
    parts
}

pub fn has_arrow(line: &str) -> bool {
    ARROW.is_match(line)
}

fn beats_in(label: Option<&str>) -> f64 {
    let Some(text) = label.filter(|text| !text.is_empty()) else { return 1.0 };
    if text.contains("half") {
        return 0.5;
    }
    if let Some(part) = FRACTION.captures(text) {
        return part[1].parse::<f64>().unwrap_or(1.0) / part[2].parse::<f64>().unwrap_or(1.0).max(1.0);
    }
    NUMBER.find(text).and_then(|n| n.as_str().parse().ok()).unwrap_or(1.0)
}

/// A line of a file. Knows how to complain about a part of itself.
pub struct Line<'a> {
    pub number: usize,
    pub raw: &'a str,
}

impl Line<'_> {
    pub fn problem(&self, part: &str, message: impl Into<String>, hint: impl Into<String>) -> Problem {
        let start = self.raw.find(part).map_or(0, |at| self.raw[..at].chars().count());
        Problem { line: self.number, from: start, to: start + part.chars().count(), message: message.into(), hint: hint.into(), fix: None }
    }

    /// The same, with a guess at what was meant. Without one, the hint says what to do.
    pub fn typo(&self, part: &str, message: impl Into<String>, guess: Option<String>, otherwise: &str) -> Problem {
        let hint = guess.as_ref().map_or(otherwise.to_string(), |word| format!("Did you mean {word}?"));
        Problem { fix: guess, ..self.problem(part, message, hint) }
    }
}

impl Groove {
    /// Turn text into colors, patterns and wires.
    pub fn read(text: &str, lights: &[LightName]) -> Groove {
        let mut groove = Groove {
            title: String::new(), tempo: 90.0, once: false, over: None, theme: None,
            colors: vec![], patterns: vec![], wires: vec![], problems: vec![], words: vec![],
        };
        let mut steps: Vec<(Line, &str)> = vec![];
        let mut wires: Vec<Line> = vec![];

        for (number, raw) in text.lines().enumerate() {
            let line = Line { number, raw };
            let body = without_note(raw);
            let words = body.trim();
            if words.is_empty() {
                continue;
            }
            if let Some(header) = HEADER.captures(words).filter(|_| groove.title.is_empty()) {
                groove.title = header[1].to_string();
                continue;
            }
            if has_arrow(body) {
                wires.push(line);
                continue;
            }
            let first = words.split_whitespace().next().unwrap_or("").to_lowercase();
            let after = words[first.len().min(words.len())..].trim_start();
            if SETTINGS.contains(&first.as_str()) && !after.starts_with(['|', ':', '=']) {
                groove.read_setting(words, &line);
                continue;
            }
            let equals = body.find('=');
            let bar = body.find(['|', ':']);
            if let Some(at) = equals.filter(|at| bar.is_none_or(|bar| *at < bar)) {
                groove.read_color(body[..at].trim(), body[at + 1..].trim(), &line);
                continue;
            }
            if let Some(at) = bar.filter(|at| *at > 0) {
                let name = body[..at].trim().to_string();
                let seed = f64::from(name.encode_utf16().fold(7_u32, |sum, c| (sum * 31 + u32::from(c)) % 9973));
                groove.patterns.push(Pattern { name, seed, ..Pattern::default() });
                steps.push((line, &body[at + 1..]));
                continue;
            }
            groove.problems.push(line.problem(words, "I can’t tell what this line does.", "Use = to name a color, | to write a pattern, or --> to connect one to a light."));
        }

        for (i, (line, text)) in steps.iter().enumerate() {
            groove.read_steps(i, text, line);
        }
        for line in &wires {
            groove.read_wire(line, lights);
        }
        groove
    }

    fn read_setting(&mut self, words: &str, line: &Line) {
        let lower = words.to_lowercase();
        if lower.starts_with("tempo") {
            match NUMBER.find(&lower).and_then(|n| n.as_str().parse::<f64>().ok()).filter(|n| *n > 0.0) {
                Some(tempo) => self.tempo = tempo.min(600.0),
                None => self.problems.push(line.problem(words, "Tempo needs a number.", "For example: tempo 90")),
            }
        } else if lower.starts_with("theme") {
            self.theme = Some(words[5..].trim().to_string());
        } else if lower.starts_with("loop") {
            self.once = false;
        } else {
            self.once = true;
            if let Some(over) = OVER.captures(&lower) {
                let unit = match &over[2] { "s" => 1.0, "m" => 60.0, _ => 3600.0 };
                self.over = over[1].parse::<f64>().ok().map(|n| n * unit);
            }
        }
    }

    fn read_color(&mut self, name: &str, value: &str, line: &Line) {
        if let Some(shade) = color::read(value).filter(|_| !value.is_empty()) {
            self.colors.push(Named { name: name.to_string(), shade });
            return;
        }
        let base = PERCENT.replace(value, "").to_lowercase();
        let guess = closest(&base, color::NAMES.iter().map(|(name, _)| *name));
        let message = if value.is_empty() { format!("“{name}” needs a color after the equals sign.") } else { format!("I don’t know the color “{base}”.") };
        // Point at the name alone, so a fix leaves the percent as it was.
        let part = if value.is_empty() { "=" } else { &value[..base.len().min(value.len())] };
        self.problems.push(line.typo(part, message, guess.clone(), "Try a name like orange, or a code like #ff8800."));
        // Keep the name, so one slip doesn't turn into three complaints. Play the guess meanwhile.
        let shade = color::read(&value.to_lowercase().replacen(&base, guess.as_deref().unwrap_or("white"), 1)).unwrap_or(Shade { rgb: [255.0; 3], level: 0.5 });
        self.colors.push(Named { name: name.to_string(), shade });
    }

    /// Split the marks of a pattern into cells, each with a start and a length in beats.
    fn read_steps(&mut self, index: usize, text: &str, line: &Line) {
        let own = |word: &str| self.colors.iter().find(|c| c.name.to_lowercase() == word).map(|c| c.shade);
        let marks: Vec<&str> = MARKS.find_iter(text).map(|m| m.as_str()).collect();
        let mut cells: Vec<Cell> = vec![];
        let mut group: Option<Vec<(Mark, bool)>> = None;
        let mut beat = 0.0;
        let mut problems = vec![];
        let share = |cells: &mut Vec<Cell>, beat: &mut f64, inside: Vec<(Mark, bool)>| {
            let each = 1.0 / inside.len().max(1) as f64;
            let any = !inside.is_empty();
            cells.extend(inside.into_iter().enumerate().map(|(n, (mark, maybe))| Cell { at: *beat + n as f64 * each, beats: each, mark, maybe }));
            *beat += f64::from(u8::from(any));
        };

        let mut i = 0;
        while i < marks.len() {
            let text = marks[i];
            i += 1;
            let (mark, maybe) = match text {
                "|" => continue,
                "(" => { group = Some(vec![]); continue }
                ")" => { share(&mut cells, &mut beat, group.take().unwrap_or_default()); continue }
                _ if text.chars().all(|c| c == '.') => (Mark::Dark, false),
                _ if text.chars().all(|c| "-–—".contains(c)) => (Mark::Hold, false),
                _ if text.chars().all(|c| c == '~') => (Mark::Fade, false),
                _ => {
                    let mut maybe = text.ends_with('?');
                    let mut word = text.strip_suffix('?').unwrap_or(text).to_lowercase();
                    if own(&word).is_none() && !maybe && let Some(next) = marks.get(i) {
                        let both = format!("{word} {}", next.replacen('?', "", 1).to_lowercase());
                        if color::named(&both).is_some() {
                            word = both;
                            maybe = next.ends_with('?');
                            i += 1;
                        }
                    }
                    if word == "any" {
                        (Mark::Any, maybe)
                    } else if let Some(shade) = own(&word).or_else(|| color::read(&word)) {
                        (Mark::Color(shade), maybe)
                    } else {
                        let names: Vec<String> = self.colors.iter().map(|c| c.name.to_lowercase()).collect();
                        let guess = closest(&word, names.iter().map(String::as_str).chain(color::NAMES.iter().map(|(name, _)| *name)));
                        problems.push(line.typo(text, format!("There’s no color called “{word}”."), guess, "Name it first, like ember = orange 35%"));
                        (Mark::Hold, false)
                    }
                }
            };
            match &mut group {
                Some(group) => group.push((mark, maybe)),
                None => {
                    cells.push(Cell { at: beat, beats: 1.0, mark, maybe });
                    beat += 1.0;
                }
            }
        }
        if let Some(inside) = group {
            share(&mut cells, &mut beat, inside);
            problems.push(line.problem("(", "This bracket never closes.", "Add a ) after the last color that shares the beat."));
        }
        self.problems.extend(problems);
        let pattern = &mut self.patterns[index];
        pattern.cells = cells;
        pattern.beats = beat;
    }

    fn read_wire(&mut self, line: &Line, lights: &[LightName]) {
        let mut patterns: Vec<(usize, f64)> = vec![];
        let mut stops: Vec<Stop> = vec![];
        let mut late = 0.0;
        for (part, label) in split_arrows(without_note(line.raw)) {
            if part.is_empty() {
                self.problems.push(line.problem("-->", "This arrow doesn’t go anywhere yet.", "Finish it with a light, like --> headboard"));
                continue;
            }
            let times = TIMES.captures(&part);
            let name = times.as_ref().map_or(part.as_str(), |t| t.get(1).unwrap().as_str()).trim().to_lowercase();
            let found = self.patterns.iter().position(|p| p.name.to_lowercase() == name);
            if let Some(pattern) = found.filter(|_| stops.is_empty()) {
                patterns.push((pattern, times.and_then(|t| t[2].parse().ok()).unwrap_or(1.0)));
                continue;
            }
            if patterns.is_empty() {
                let names: Vec<String> = self.patterns.iter().map(|p| p.name.to_lowercase()).collect();
                let guess = closest(&name, names.iter().map(String::as_str));
                self.problems.push(line.typo(&part, format!("There’s no pattern called “{part}”."), guess, &format!("Write it first, like {part} | red . blue . |")));
                return;
            }
            if !stops.is_empty() {
                late += beats_in(label.as_deref());
            }
            let mut hits: Vec<usize> = vec![];
            for word in SPLIT.split(&part) {
                let lower = word.trim().to_lowercase();
                if !self.words.contains(&lower) && !lower.is_empty() {
                    self.words.push(lower);
                }
                let these = find_lights(word, lights);
                if these.is_empty() {
                    let known: Vec<String> = lights.iter().flat_map(|l| std::iter::once(&l.name).chain(&l.also).chain(&l.groups)).map(|n| n.to_lowercase()).collect();
                    let guess = closest(&word.to_lowercase(), known.iter().map(String::as_str));
                    let list = lights.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ");
                    self.problems.push(line.typo(word, format!("There’s no light called “{word}”."), guess, &format!("Your lights here: {list}.")));
                }
                hits.extend(these.into_iter().filter(|hit| !hits.contains(hit)).collect::<Vec<_>>());
            }
            if !hits.is_empty() {
                stops.push(Stop { lights: hits, late });
            }
        }
        if !patterns.is_empty() && !stops.is_empty() {
            let beats = patterns.iter().map(|(p, times)| self.patterns[*p].beats * times).sum();
            self.wires.push(Wire { patterns, stops, beats });
        }
    }

    /// Swap colors in order: the first for the first, the second for the second. Brightness stays.
    pub fn wear(&mut self, theme: &[Shade]) {
        if theme.is_empty() {
            return;
        }
        let old: Vec<Shade> = self.colors.iter().map(|c| c.shade).collect();
        for (i, color) in self.colors.iter_mut().enumerate() {
            color.shade.rgb = theme[i % theme.len()].rgb;
        }
        for cell in self.patterns.iter_mut().flat_map(|p| &mut p.cells) {
            if let Mark::Color(shade) = &mut cell.mark && let Some(i) = old.iter().position(|one| one == shade) {
                *shade = self.colors[i].shade;
            }
        }
    }

    /// The longest loop, in beats.
    pub fn beats(&self) -> f64 {
        self.wires.iter().map(|w| w.beats).fold(1.0, f64::max)
    }

    /// How many beats go by in a second.
    pub fn pace(&self) -> f64 {
        self.over.map_or(self.tempo / 60.0, |seconds| self.beats() / seconds.max(0.1))
    }

    /// Whether anything ever changes. A groove that holds still doesn't need to be sent again and again.
    pub fn moves(&self) -> bool {
        self.wires.iter().any(|w| w.patterns.len() > 1 || w.stops.iter().any(|s| s.late > 0.0 ) || self.patterns[w.patterns[0].0].cells.len() > 1 || self.patterns[w.patterns[0].0].cells.iter().any(|c| c.mark == Mark::Any || c.maybe))
    }

    /// The color of every connected light at a moment, by its place in the list the groove was read with.
    /// Later lines win, like later notes on a page.
    pub fn at(&self, beat: f64, lights: usize) -> Vec<Option<Shade>> {
        let mut now = vec![None; lights];
        for wire in self.wires.iter().filter(|w| w.beats > 0.0) {
            for stop in &wire.stops {
                let shade = if beat < stop.late { Shade::DARK } else { self.wire_color(wire, beat - stop.late) };
                for light in &stop.lights {
                    now[*light] = Some(shade);
                }
            }
        }
        now
    }

    /// What one wire plays at a moment, before anything arrives late.
    pub fn wire_color(&self, wire: &Wire, beat: f64) -> Shade {
        let round = (beat / wire.beats).floor();
        let mut local = beat - round * wire.beats;
        for (index, times) in &wire.patterns {
            let pattern = &self.patterns[*index];
            let length = pattern.beats * times;
            if local < length {
                return self.pattern_at(pattern, local + round * length);
            }
            local -= length;
        }
        Shade::DARK
    }

    /// The color of a pattern at a moment, counted in beats.
    pub fn pattern_at(&self, pattern: &Pattern, beat: f64) -> Shade {
        let cells = &pattern.cells;
        if pattern.beats == 0.0 || cells.is_empty() {
            return Shade::DARK;
        }
        let round = (beat / pattern.beats).floor();
        let local = beat - round * pattern.beats;
        let index = cells.iter().rposition(|cell| cell.at <= local + 1e-9).unwrap_or(0);
        if cells[index].mark != Mark::Fade {
            return self.settled(pattern, index as i64, round as i64, 0);
        }
        let first = cells[..index].iter().rposition(|c| c.mark != Mark::Fade).map_or(0, |i| i + 1);
        let last = cells[index..].iter().position(|c| c.mark != Mark::Fade).map_or(cells.len() - 1, |i| index + i - 1);
        let (begins, ends) = (cells[first].at, cells[last].at + cells[last].beats);
        let from = self.settled(pattern, first as i64 - 1, round as i64, 0);
        let to = self.settled(pattern, last as i64 + 1, round as i64, 0);
        from.toward(to, ((local - begins) / (ends - begins)) as f32)
    }

    /// What cell number `i` leaves behind once it has started. Holds look back to the one before.
    fn settled(&self, pattern: &Pattern, i: i64, round: i64, depth: usize) -> Shade {
        let count = pattern.cells.len() as i64;
        if count == 0 || depth > pattern.cells.len() {
            return Shade::DARK;
        }
        let index = i.rem_euclid(count);
        let round_here = round + i.div_euclid(count);
        let cell = &pattern.cells[index as usize];
        let skipped = cell.maybe && chance(pattern.seed, round_here, index) < 0.5;
        match &cell.mark {
            Mark::Color(shade) if !skipped => *shade,
            Mark::Dark => Shade::DARK,
            Mark::Any if !skipped && !self.colors.is_empty() => {
                self.colors[(chance(pattern.seed + 5.0, round_here, index) * self.colors.len() as f64) as usize].shade
            }
            // The round stays the one we started in, the same as in the web app.
            _ => self.settled(pattern, i - 1, round, depth + 1),
        }
    }
}

/// The same "random" number every time for the same spot, so every screen shows the same thing.
fn chance(seed: f64, round: i64, index: i64) -> f64 {
    let n = ((seed + 1.0) * 127.1 + round as f64 * 311.7 + index as f64 * 74.7).sin() * 43758.5453;
    n - n.floor()
}

/// The lights a word means: a name, a room or group, "everything", or the start of just one name.
pub fn find_lights(words: &str, lights: &[LightName]) -> Vec<usize> {
    let name = words.trim().to_lowercase();
    if EVERY.contains(&name.as_str()) {
        return (0..lights.len()).collect();
    }
    let is = |other: &String| other.to_lowercase() == name;
    let which = |test: &dyn Fn(&LightName) -> bool| lights.iter().enumerate().filter(|(_, l)| test(l)).map(|(i, _)| i).collect::<Vec<_>>();
    let exact = which(&|l| is(&l.name) || l.also.iter().any(is) || l.groups.iter().any(is));
    if !exact.is_empty() {
        return exact;
    }
    let starts = if name.chars().count() > 1 { which(&|l| l.name.to_lowercase().starts_with(&name)) } else { vec![] };
    if starts.len() == 1 { starts } else { vec![] }
}

/// Read a groove for a particular room. Words that don't match anything there take turns on the
/// lights that are left over, so any groove can play in any room. A word that's nearly the name
/// of a light is a typo, and gets pointed out instead.
pub fn read_for_room(text: &str, lights: &[LightName]) -> Groove {
    let groove = Groove::read(text, lights);
    let names: Vec<String> = lights.iter().flat_map(|light| std::iter::once(&light.name).chain(&light.groups)).map(|name| name.to_lowercase()).collect();
    let lost: Vec<&String> = groove.words.iter().filter(|word| find_lights(word, lights).is_empty() && closest(word, names.iter().map(String::as_str)).is_none()).collect();
    let taken: Vec<usize> = groove.words.iter().flat_map(|word| find_lights(word, lights)).collect();
    let free: Vec<usize> = (0..lights.len()).filter(|i| !taken.contains(i)).collect();
    if lost.is_empty() || free.is_empty() {
        return groove;
    }
    let mut cast = lights.to_vec();
    for i in 0..lost.len().max(free.len()) {
        cast[free[i % free.len()]].also.push(lost[i % lost.len()].clone());
    }
    Groove::read(text, &cast)
}
