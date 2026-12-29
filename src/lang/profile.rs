//! `home.profile` says which lights there are, how they group together, and what happens when:
//!
//! ```text
//! profile Home
//! place = 41.9, -87.6
//!
//! Headboard       = Bluetooth MELK-OA10 BE:16:01:00:5B:7A
//! Left nightstand = Bluetooth ELK-BLEDOM BE:16:80:00:12:34
//! Floor lamp      = LIFX D0:73:D5:01:02:03
//!
//! sides = left & right
//!
//! sunset        --> Campfire --> bedroom
//! 6:45 weekdays --> Sunrise  --> bedroom
//! 11 pm         --> off
//! ```
//!
//! Other profiles hold switches for `--as`, such as `bright 60` or `fade 3s`.

use super::color::{self, closest};
use super::groove::{Line, Problem, has_arrow, split_arrows, without_note};
use regex_lite::Regex;
use serde::Serialize;
use std::sync::LazyLock;

/// The ways a light can be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum Kind {
    Bluetooth,
    #[serde(rename = "LIFX")]
    Lifx,
    #[serde(rename = "WLED")]
    Wled,
    #[serde(rename = "Home Assistant")]
    HomeAssistant,
    /// A light that isn't there, for trying things out.
    Pretend,
}

impl Kind {
    pub const ALL: [(Kind, &str); 5] = [
        (Kind::Bluetooth, "Bluetooth"), (Kind::Lifx, "LIFX"), (Kind::Wled, "WLED"),
        (Kind::HomeAssistant, "Home Assistant"), (Kind::Pretend, "Pretend"),
    ];

    pub fn word(self) -> &'static str {
        Kind::ALL.iter().find(|(kind, _)| *kind == self).map_or("", |(_, word)| word)
    }
}

/// How to reach a light.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Reach {
    pub kind: Kind,
    /// What it calls itself, such as `ELK-BLEDOM`.
    pub model: String,
    /// A Bluetooth or Wi-Fi address, or an entity in Home Assistant.
    pub address: String,
}

impl Reach {
    /// From words such as `LIFX D0:73:D5:01:02:03`.
    pub fn read(value: &str) -> Option<Reach> {
        let (kind, word) = Kind::ALL.into_iter().find(|(_, word)| {
            value.len() >= word.len() && value.is_char_boundary(word.len()) && value[..word.len()].eq_ignore_ascii_case(word)
                && value[word.len()..].chars().next().is_none_or(char::is_whitespace)
        })?;
        let mut model: Vec<&str> = value[word.len()..].split_whitespace().collect();
        let address = if model.last().is_some_and(|last| last.contains([':', '.'])) { model.pop().unwrap_or("") } else { "" };
        Some(Reach { kind, model: model.join(" "), address: address.to_string() })
    }

    pub fn write(&self) -> String {
        [self.kind.word(), &self.model, &self.address].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Light {
    pub id: String,
    pub name: String,
    pub reach: Reach,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Clock {
    /// Minutes after midnight.
    Time(i32),
    /// Minutes after sunrise. Before is negative.
    Sunrise(i32),
    Sunset(i32),
}

/// One line of the schedule.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub line: usize,
    /// The whole line, as it's written.
    pub text: String,
    /// Lines that start with `# ` are switched off.
    pub on: bool,
    pub clock: Clock,
    /// Monday first.
    pub days: [bool; 7],
    /// A groove, a color, `on` or `off`.
    pub what: String,
    pub place: String,
    /// Seconds until it goes back to how it was, or off.
    pub lasts: Option<f64>,
    /// Whether it ends dark instead of going back.
    pub then_off: bool,
}

/// Switches a profile sets for you.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switches {
    pub place: Option<String>,
    pub bright: Option<f32>,
    pub fade: Option<f64>,
    pub theme: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    /// Latitude and longitude, for sunrise and sunset.
    pub place: Option<(f64, f64)>,
    pub lights: Vec<Light>,
    pub groups: Vec<(String, Vec<String>)>,
    pub events: Vec<Event>,
    pub switches: Switches,
    pub problems: Vec<Problem>,
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
pattern!(TIME, r"^(\d{1,2})(?::(\d{2}))?\s*(am|pm|a\.m\.|p\.m\.)?(?:\s+|$)");
pattern!(SPAN, r"(\d+(?:\.\d+)?)\s*(seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h)\b");
pattern!(SPLIT, r"(?i)\s*(?:&|,|\band\b)\s*");

/// "20 min", "1h 30m", "5s" or "half an hour", in seconds.
pub fn seconds(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    if text.contains("half an hour") {
        return Some(1800.0);
    }
    if let Ok(plain) = text.parse::<f64>() {
        return Some(plain).filter(|plain| plain.is_finite() && *plain >= 0.0);
    }
    let text = text.replace("an hour", "1 hour").replace("a minute", "1 minute");
    let parts: Vec<f64> = SPAN.captures_iter(&text).filter_map(|part| {
        let unit = match &part[2][..1] { "s" => 1.0, "m" => 60.0, _ => 3600.0 };
        Some(part[1].parse::<f64>().ok()? * unit)
    }).collect();
    (!parts.is_empty()).then(|| parts.iter().sum())
}

/// "sunset", "30 min before sunrise", "6:45 weekdays", "10:30 pm sat & sun".
fn when(text: &str) -> Option<(Clock, [bool; 7])> {
    const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let text = text.trim().to_lowercase().replace("noon", "12:00 pm").replace("midnight", "12:00 am");
    let sun = [("sunrise", false), ("sunset", true), ("dawn", false), ("dusk", true)].into_iter().find(|(word, _)| text.contains(word));
    let (clock, rest) = if let Some((word, evening)) = sun {
        let (before, after) = text.split_once(word)?;
        let words = format!("{before} {after}");
        let offset = seconds(before).or_else(|| seconds(after.trim().strip_prefix(['+', '-', '–'])?)).unwrap_or(0.0) / 60.0;
        let earlier = before.contains("before") || after.trim().starts_with(['-', '–']);
        let minutes = if earlier { -offset } else { offset }.round() as i32;
        (if evening { Clock::Sunset(minutes) } else { Clock::Sunrise(minutes) }, words)
    } else {
        let parts = TIME.captures(&text)?;
        let (hour, minute): (i32, i32) = (parts[1].parse().ok()?, parts.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?);
        let hour = match parts.get(3).map(|half| half.as_str().as_bytes()[0]) {
            Some(b'p') if hour < 12 => hour + 12,
            Some(b'a') if hour == 12 => 0,
            _ => hour,
        };
        if hour > 23 || minute > 59 {
            return None;
        }
        (Clock::Time(hour * 60 + minute), text[parts.get(0)?.end()..].to_string())
    };
    let mut days = [false; 7];
    for word in rest.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty()) {
        match word {
            "weekdays" | "weekday" => (0..5).for_each(|i| days[i] = true),
            "weekends" | "weekend" => (5..7).for_each(|i| days[i] = true),
            "every" | "day" | "daily" => days = [true; 7],
            _ => {
                if let Some(i) = DAYS.iter().position(|day| word.starts_with(day)) {
                    days[i] = true;
                } else if !["before", "after", "on", "and", "min", "mins", "minute", "minutes", "hour", "hours", "hr", "hrs", "h", "m", "a", "an", "half"].contains(&word) {
                    return None;
                }
            }
        }
    }
    Some((clock, if days == [false; 7] { [true; 7] } else { days }))
}

fn event(line: usize, raw: &str, words: &str, on: bool) -> Option<Event> {
    let parts = split_arrows(words);
    let (clock, days) = when(&parts.first()?.0)?;
    let what = parts.get(1).filter(|part| !part.0.is_empty())?.0.clone();
    let place = parts.get(2).map_or("everything".to_string(), |part| part.0.clone());
    let last = parts.get(3);
    Some(Event {
        line, text: raw.to_string(), on, clock, days, what, place,
        lasts: last.and_then(|(_, label)| seconds(label.as_deref()?)),
        then_off: last.is_some_and(|(word, _)| word.eq_ignore_ascii_case("off")),
    })
}

impl Profile {
    pub fn read(text: &str) -> Profile {
        let mut profile = Profile::default();
        let mut groups = vec![];
        for (number, raw) in text.lines().enumerate() {
            let line = Line { number, raw };
            let words = without_note(raw).trim();
            if words.is_empty() {
                // A switched-off line of the schedule is a note that would work without its mark.
                let note = raw.trim().trim_start_matches('#').trim();
                profile.events.extend(has_arrow(note).then(|| event(number, raw, note, false)).flatten());
                continue;
            }
            if has_arrow(words) {
                match event(number, raw, words, true) {
                    Some(event) => profile.events.push(event),
                    None => profile.problems.push(line.problem(words, "I can’t tell when this should happen.", "For example: 6:45 weekdays --> Sunrise --> bedroom")),
                }
                continue;
            }
            let Some((name, value)) = words.split_once('=').map(|(name, value)| (name.trim(), value.trim())) else {
                profile.read_switch(words, &line);
                continue;
            };
            if name.eq_ignore_ascii_case("place") {
                let numbers: Vec<f64> = value.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                match numbers[..] {
                    [lat, long] if lat.abs() <= 90.0 && long.abs() <= 180.0 => profile.place = Some((lat, long)),
                    _ => profile.problems.push(line.problem(value, "I can’t find that place.", "Use latitude and longitude, like place = 41.9, -87.6")),
                }
            } else if let Some(reach) = Reach::read(value) {
                let id = super::slug(name);
                if id.is_empty() || profile.lights.iter().any(|light| light.id == id) {
                    profile.problems.push(line.problem(name, format!("There are two lights called “{name}”."), "Give one of them another name."));
                } else {
                    profile.lights.push(Light { id, name: name.to_string(), reach });
                }
            } else {
                groups.push((line, name.to_string(), value.to_string()));
            }
        }
        for (line, name, value) in groups {
            let mut ids: Vec<String> = vec![];
            for word in SPLIT.split(&value) {
                match profile.find(word) {
                    Some(id) => ids.push(id),
                    None => {
                        let known: Vec<String> = profile.lights.iter().map(|l| l.name.to_lowercase()).collect();
                        let guess = closest(&word.to_lowercase(), known.iter().map(String::as_str));
                        profile.problems.push(line.typo(word, format!("There’s no light called “{word}”."), guess, "A light needs a way to reach it, like Lamp = LIFX D0:73:D5:01:02:03"));
                    }
                }
            }
            profile.groups.push((name, ids));
        }
        profile
    }

    fn read_switch(&mut self, words: &str, line: &Line) {
        let (word, value) = words.split_once(char::is_whitespace).map_or((words, ""), |(word, value)| (word, value.trim()));
        match word.to_lowercase().trim_start_matches("--") {
            "profile" => {}
            "in" => self.switches.place = Some(value.to_string()),
            "theme" => self.switches.theme = Some(value.to_string()),
            "bright" => self.switches.bright = value.trim_end_matches('%').trim().parse::<f32>().ok().map(|n| (n / 100.0).clamp(0.0, 1.0)),
            "fade" => self.switches.fade = seconds(value),
            _ => self.problems.push(line.problem(words, "I can’t tell what this line does.", "Use = to name a light, or --> to say what happens when.")),
        }
    }

    /// The light a word means: its name, or the start of just one name.
    pub fn find(&self, word: &str) -> Option<String> {
        let word = word.trim().to_lowercase();
        let exact = self.lights.iter().find(|light| light.name.to_lowercase() == word || light.id == word);
        let mut starts = self.lights.iter().filter(|light| word.chars().count() > 1 && light.name.to_lowercase().starts_with(&word));
        exact.or_else(|| starts.next().filter(|_| starts.next().is_none())).map(|light| light.id.clone())
    }
}

/// What an event sets off, so a color isn't mistaken for a groove.
pub fn is_color(what: &str) -> bool {
    color::read(what).is_some()
}

/* ---------- Changing the file without disturbing what's around it ---------- */

fn join(lines: Vec<String>) -> String {
    lines.join("\n") + "\n"
}

/// Switch a line of the schedule on or off by taking its `# ` away or putting it back.
/// Lines are found by their words, because numbers shift when something else changes.
pub fn switch_line(text: &str, wanted: &str, on: bool) -> String {
    let at = text.lines().position(|line| line == wanted);
    join(text.lines().enumerate().map(|(i, line)| {
        if Some(i) != at {
            return line.to_string();
        }
        let bare = line.trim_start().trim_start_matches('#').trim_start();
        if on { bare.to_string() } else { format!("# {bare}") }
    }).collect())
}

pub fn remove_line(text: &str, wanted: &str) -> String {
    let at = text.lines().position(|line| line == wanted);
    join(text.lines().enumerate().filter(|(i, _)| Some(*i) != at).map(|(_, line)| line.to_string()).collect())
}

/// Put a line after the last one of its kind, or at the end.
fn add_line(text: &str, line: String, like: impl Fn(&str) -> bool, heading: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let title = lines.iter().position(|l| l.trim() == heading);
    match lines.iter().rposition(|l| like(l)).or(title) {
        Some(at) => lines.insert(at + 1, line),
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.extend([heading.to_string(), line]);
        }
    }
    join(lines)
}

fn light_name(line: &str) -> Option<&str> {
    let (name, value) = without_note(line).split_once('=')?;
    Reach::read(value.trim()).map(|_| name.trim())
}

/// Add a light, or change how one is reached.
pub fn put_light(text: &str, name: &str, reach: &Reach) -> String {
    let new = format!("{name} = {}", reach.write());
    if text.lines().any(|line| light_name(line).is_some_and(|one| super::slug(one) == super::slug(name))) {
        return join(text.lines().map(|line| if light_name(line).is_some_and(|one| super::slug(one) == super::slug(name)) { new.clone() } else { line.to_string() }).collect());
    }
    add_line(text, new, |line| light_name(line).is_some(), "# Lights")
}

/// Rename a light everywhere in the file, or take it out.
pub fn rename_light(text: &str, from: &str, to: Option<&str>) -> String {
    // Lines can use the start of a name too, so ask the profile what each word means.
    let (before, id) = (Profile::read(text), super::slug(from));
    let same = |word: &str| before.find(word).as_ref() == Some(&id);
    let swap = |words: &str| SPLIT.split(words).filter_map(|word| if same(word) { to.map(str::to_string) } else { Some(word.trim().to_string()) }).collect::<Vec<_>>().join(" & ");
    join(text.lines().filter_map(|line| {
        if light_name(line).is_some_and(|name| super::slug(name) == id) {
            return to.map(|name| format!("{name} = {}", line.split_once('=').map_or("", |(_, value)| value.trim())));
        }
        let mentions = |words: &str| SPLIT.split(words).any(same);
        if let Some((name, value)) = without_note(line).split_once('=').filter(|(_, value)| mentions(value)) {
            let left = swap(value);
            return (!left.is_empty()).then(|| format!("{} = {left}", name.trim()));
        }
        if let (Some(to), true) = (to, has_arrow(line)) {
            let parts = split_arrows(line);
            if parts.get(2).is_some_and(|(place, _)| mentions(place)) {
                return Some(line.replacen(&parts[2].0, to, 1));
            }
        }
        Some(line.to_string())
    }).collect())
}

/// When a groove gets another title, the schedule should still find it.
pub fn rename_groove(text: &str, id: &str, title: &str) -> String {
    let events = Profile::read(text).events;
    join(text.lines().enumerate().map(|(i, line)| match events.iter().find(|event| event.line == i && super::slug(&event.what) == id) {
        Some(event) => line.replacen(&event.what, title, 1),
        None => line.to_string(),
    }).collect())
}

pub fn add_event(text: &str, line: &str) -> String {
    let is_event = |line: &str| {
        let bare = line.trim().trim_start_matches('#').trim();
        has_arrow(bare) && event(0, bare, bare, true).is_some()
    };
    add_line(text, line.trim().to_string(), is_event, "# Every day")
}

pub fn set_place(text: &str, latitude: f64, longitude: f64) -> String {
    let new = format!("place = {latitude}, {longitude}");
    let is_place = |line: &str| line.split_once('=').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("place"));
    if text.lines().any(is_place) {
        return join(text.lines().map(|line| if is_place(line) { new.clone() } else { line.to_string() }).collect());
    }
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let at = lines.iter().position(|line| line.to_lowercase().starts_with("profile ")).map_or(0, |i| i + 1);
    lines.insert(at, new);
    join(lines)
}
