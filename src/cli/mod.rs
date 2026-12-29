//! The command line. It only talks to the server, so it works from any machine that can reach it.

mod ask;
mod help;
mod paint;
mod player;

use crate::lang::groove::{Groove, LightName, read_for_room};
use crate::lang::{color, room, theme, title};
use ask::{Choice, line, pick};
use paint::{Rgb, bad, bold, command, dim, good, number, pad, strip, typed};
use serde_json::{Map, Value, json};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

/// What went wrong, in plain words, with something to do about it.
pub struct Oops {
    message: String,
    hint: String,
}

type Result<T = ()> = std::result::Result<T, Oops>;

fn oops<T>(message: impl Into<String>, hint: impl Into<String>) -> Result<T> {
    Err(Oops { message: message.into(), hint: hint.into() })
}

impl From<std::io::Error> for Oops {
    fn from(problem: std::io::Error) -> Oops {
        Oops { message: format!("That didn’t work: {problem}."), hint: String::new() }
    }
}

/* ---------- Talking to the server ---------- */

fn address() -> String {
    std::env::var("GROOVE_URL").ok().filter(|url| !url.is_empty()).map_or(format!("http://localhost:{}", crate::server::port()), |url| {
        let url = url.trim_end_matches('/').to_string();
        if url.contains("://") { url } else { format!("http://{url}") }
    })
}

/// Send something, and get back what the server says. A refusal comes with a reason.
fn send(method: &str, path: &str, body: Option<Value>) -> Result<Value> {
    let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).http_status_as_error(false).timeout_global(Some(Duration::from_secs(20))).build().into();
    let url = format!("{}/api/{path}", address());
    // Files go as they are, everything else as JSON.
    let (kind, text) = match body {
        None => ("text/plain", String::new()),
        Some(Value::String(text)) => ("text/plain", text),
        Some(body) => ("application/json", body.to_string()),
    };
    let answer = match method {
        "GET" => agent.get(&url).call(),
        "PUT" => agent.put(&url).header("content-type", kind).send(&text),
        "DELETE" => agent.delete(&url).call(),
        _ => agent.post(&url).header("content-type", kind).send(&text),
    };
    let Ok(mut answer) = answer else {
        return oops(format!("Groove’s server isn’t answering at {}.", address()), "Is it running? If it’s on another machine, say which one: export GROOVE_URL=http://myserver:1970");
    };
    let ok = answer.status().is_success();
    let said: Value = answer.body_mut().read_json().unwrap_or(json!({ "message": format!("Something is answering at {}, but it isn’t Groove.", address()) }));
    if ok && said["message"].is_null() {
        return Ok(said);
    }
    oops(said["message"].as_str().unwrap_or("The server couldn’t do that."), said["hint"].as_str().unwrap_or_default())
}

/// Everything the server knows, with a few shortcuts to it.
pub struct Home {
    all: Value,
}

impl Home {
    pub fn get() -> Result<Home> {
        Ok(Home { all: send("GET", "home", None)? })
    }

    fn list(&self, part: &str, name: &str) -> &[Value] {
        self.all[part][name].as_array().map_or(&[], Vec::as_slice)
    }

    fn lights(&self) -> &[Value] { self.list("live", "lights") }

    fn rooms(&self) -> &[Value] { self.list("live", "rooms") }

    fn file(&self, folder: &str, id: &str) -> Option<&str> {
        self.list("files", folder).iter().find(|one| one["id"] == id)?["text"].as_str()
    }

    fn light(&self, id: &Value) -> Option<&Value> {
        self.lights().iter().find(|light| light["id"] == *id)
    }

    /// The lights of a room with every word a groove can use for them.
    fn names(&self, room: &Value) -> Vec<LightName> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        room["lights"].as_array().into_iter().flatten().filter_map(|id| self.light(id)).map(|light| {
            let groups = self.list("files", "groups").iter().filter(|group| group[1].as_array().is_some_and(|ids| ids.contains(&light["id"]))).map(|group| text(&group[0]));
            LightName { name: text(&light["name"]), also: vec![], groups: std::iter::once(text(&room["name"])).chain(groups).collect() }
        }).collect()
    }

    /// Titles and file names of one kind of file.
    fn titles(&self, folder: &str, kind: &str) -> Vec<(String, String)> {
        self.list("files", folder).iter().filter_map(|one| {
            let id = one["id"].as_str()?;
            Some((title(one["text"].as_str()?, kind).unwrap_or(id.to_string()), id.to_string()))
        }).collect()
    }

    /// The file behind a title, a file name or the start of one.
    fn find(&self, folder: &str, kind: &str, word: &str) -> Option<String> {
        let wanted = word.trim().to_lowercase();
        let all = self.titles(folder, kind);
        let exact = all.iter().find(|(title, id)| title.to_lowercase() == wanted || *id == wanted || *id == crate::lang::slug(&wanted));
        let mut starts = all.iter().filter(|(title, id)| !wanted.is_empty() && (title.to_lowercase().starts_with(&wanted) || id.starts_with(&wanted)));
        exact.or_else(|| starts.next().filter(|_| starts.next().is_none())).map(|(_, id)| id.clone())
    }

    fn is_place(&self, word: &str) -> bool {
        let wanted = word.trim().to_lowercase();
        let known = self.lights().iter().chain(self.rooms()).filter_map(|one| one["name"].as_str().map(str::to_lowercase));
        let groups = self.list("files", "groups").iter().filter_map(|group| group[0].as_str().map(str::to_lowercase));
        ["everything", "all", "everywhere"].contains(&wanted.as_str()) || known.chain(groups).any(|name| name == wanted || (wanted.len() > 1 && name.starts_with(&wanted)))
    }
}

fn rgb_of(hex: &Value) -> Rgb {
    color::read(hex.as_str().unwrap_or("#ffffff")).map_or([255; 3], |shade| shade.rgb.map(|n| n.round() as u8))
}

/* ---------- Reading a command ---------- */

#[derive(Default)]
struct Command {
    words: Vec<String>,
    /// The switches, ready to send along.
    ask: Map<String, Value>,
    json: bool,
}

fn read(args: impl Iterator<Item = String>) -> Result<Command> {
    let mut command = Command::default();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let Some(switch) = arg.strip_prefix("--").filter(|switch| !switch.is_empty()) else {
            command.words.push(arg);
            continue;
        };
        if switch == "help" || switch == "version" {
            command.words.insert(0, switch.into());
            continue;
        }
        if switch == "json" {
            command.json = true;
            continue;
        }
        let (name, value) = switch.split_once('=').map_or((switch, None), |(name, value)| (name, Some(value.to_string())));
        let name = match name { "brightness" | "level" => "bright", "room" => "in", "profile" => "as", other => other };
        let known: Vec<&str> = help::SWITCHES.iter().map(|(name, ..)| *name).collect();
        if !known.contains(&name) {
            let guess = color::closest(name, known.iter().copied());
            return oops(format!("There’s no switch called --{name}."), guess.map_or("groove help shows all of them.".into(), |name| format!("Did you mean --{name}?")));
        }
        let Some(value) = value.or_else(|| args.next_if(|next| !next.starts_with("--"))) else {
            let example = help::SWITCHES.iter().find(|(one, ..)| *one == name).map_or("", |(_, value, _)| value);
            return oops(format!("--{name} needs something after it."), format!("For example: --{name} {example}"));
        };
        command.ask.insert(name.into(), json!(value));
    }
    Ok(command)
}

impl Command {
    /// Switches from `home.profile` fill in whatever wasn't said, unless another profile was named.
    fn ask(&self, more: Value) -> Value {
        let mut ask = self.ask.clone();
        ask.entry("as").or_insert(json!("home"));
        if let Value::Object(more) = more {
            ask.extend(more.into_iter().filter(|(_, value)| !value.is_null()));
        }
        Value::Object(ask)
    }

    fn rest(&self) -> String {
        self.words[1..].join(" ")
    }
}

/// Run a command. What it returns is what the shell sees.
pub fn run(args: impl Iterator<Item = String>) -> ExitCode {
    match read(args).and_then(|command| start(&command)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(oops) => {
            eprintln!("  {}", bad(&oops.message));
            if !oops.hint.is_empty() {
                eprintln!("  {}", dim(&oops.hint));
            }
            ExitCode::FAILURE
        }
    }
}

fn start(given: &Command) -> Result {
    let Some(first) = given.words.first() else { return status(given) };
    let word = first.to_lowercase();
    match help::find(&word).map(|topic| topic.name) {
        Some("on") => tell(given, json!({ "on": true })),
        Some("off") => tell(given, json!({ "on": false })),
        Some("color") => paint_it(given),
        Some("dim") => dim_it(given),
        Some("play") => play(given),
        Some("stop") if word == "pause" => tell(given, json!({ "playing": false })),
        Some("stop") => tell(given, json!({ "stop": true })),
        Some("save") => save(given),
        Some("list") => list(given),
        Some("new") => new(given),
        Some("edit") => edit(given),
        Some("check") => check(given),
        Some("add") => add(),
        Some("name") => rename(given),
        Some("blink") => tell(given, json!({ "blink": true })),
        Some("remove") => remove(given),
        Some("help") => help_with(given),
        Some("version") => {
            println!("groove {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => guess(given),
    }
}

fn help_with(given: &Command) -> Result {
    match given.words.get(1) {
        None => help::all(),
        Some(word) => match help::find(&word.to_lowercase()) {
            Some(topic) => help::one(topic),
            None => return not_a_command(word),
        },
    }
    Ok(())
}

fn not_a_command(word: &str) -> Result {
    let guess = color::closest(&word.to_lowercase(), help::TOPICS.iter().flat_map(|topic| std::iter::once(&topic.name).chain(topic.also)).copied().filter(|name| !name.starts_with('-')));
    oops(format!("I don’t know “{word}”."), guess.map_or("groove help shows what I can do.".into(), |name| format!("Did you mean groove {name}?")))
}

/// Without a command, it may still be clear what someone wants: `groove tide`, `groove left teal`.
fn guess(given: &Command) -> Result {
    let home = Home::get()?;
    let all = given.words.join(" ");
    let with = |command: &str, words: &[String]| Command { words: std::iter::once(command.to_string()).chain(words.iter().cloned()).collect(), ask: given.ask.clone(), json: given.json };
    if home.find("grooves", "groove", &all).is_some() {
        return play(&with("play", &given.words));
    }
    for split in (1..=given.words.len()).rev() {
        let (place, rest) = given.words.split_at(split);
        if !home.is_place(&place.join(" ")) {
            continue;
        }
        let last = rest.join(" ");
        return match last.to_lowercase().as_str() {
            "" => status(given),
            "on" | "off" => start(&with(&last, place)),
            _ if color::read(&last).is_some() => paint_it(&with("color", &given.words)),
            _ if last.trim_end_matches('%').parse::<f32>().is_ok() => dim_it(&with("dim", &given.words)),
            _ => not_a_command(&last),
        };
    }
    if color::read(&all).is_some() {
        return paint_it(&with("color", &given.words));
    }
    not_a_command(&given.words[0])
}

/* ---------- Every day ---------- */

/// Do something to a place, and say what came of it.
fn tell(given: &Command, what: Value) -> Result {
    let place = Some(given.rest()).filter(|place| !place.is_empty());
    let mut ask = given.ask(what.clone());
    if let (Some(place), Value::Object(ask)) = (place, &mut ask) {
        ask.insert("in".into(), json!(place));
    }
    let done = send("POST", "ask", Some(ask.clone()))?;
    if given.json {
        println!("{done}");
        return Ok(());
    }
    let place = done["place"].as_str().unwrap_or_default();
    let several = done["lights"].as_array().map_or(0, Vec::len) > 1 && place != "Everything" && place.contains(" and ");
    let are = if several { "are" } else { "is" };
    let slow = done["fade"].as_f64().unwrap_or(0.0) > 0.0;
    let first = if let Some(color) = ask["color"].as_str() {
        let rgb = color::read(color).map_or([255; 3], |shade| shade.rgb.map(|n| n.round() as u8));
        format!("{place} {are} {}{color}  {}", if slow { "easing into " } else { "" }, strip(rgb, 1.0, 6))
    } else if what["on"] == json!(true) {
        format!("{place} {are} {}on.", if slow { "easing " } else { "" })
    } else if what["on"] == json!(false) {
        format!("{place} {are} {}off.", if slow { "fading " } else { "" })
    } else if what["blink"] == json!(true) {
        format!("{place} {are} blinking.")
    } else if what["stop"] == json!(true) {
        format!("{place} {are} back to plain colors.")
    } else if what["playing"] == json!(false) {
        format!("Paused. {} goes on where it was.", command("groove play"))
    } else if let Some(bright) = ask["bright"].as_str() {
        format!("{place} {are} {}{}.", if slow { "easing " } else { "" }, if bright.starts_with('+') { "brighter".into() } else if bright.starts_with('-') { "dimmer".into() } else { format!("at {}", number(&format!("{}%", bright.trim_end_matches('%')))) })
    } else {
        format!("{place} {are} playing again.")
    };
    match done["back"].as_str() {
        Some(time) => println!("  {first} {}", dim(&format!("It goes back at {time}."))),
        None => println!("  {first}"),
    }
    Ok(())
}

/// `color left teal`, `color living room warm white 40%`, or just `color teal`.
fn paint_it(given: &Command) -> Result {
    let words = &given.words[1..];
    if words.is_empty() {
        return oops("Which color?", "For example: groove color left teal");
    }
    let split = (0..words.len()).find(|i| color::read(&words[*i..].join(" ")).is_some()).unwrap_or(words.len() - 1);
    let place = Command { words: std::iter::once("color".into()).chain(words[..split].iter().cloned()).collect(), ask: given.ask.clone(), json: given.json };
    tell(&place, json!({ "color": words[split..].join(" ") }))
}

/// `dim 40`, `dim left +10` or `dim bedroom 25%`.
fn dim_it(given: &Command) -> Result {
    let words = &given.words[1..];
    let Some(at) = words.iter().position(|word| word.trim_end_matches('%').parse::<f32>().is_ok()) else {
        return oops("How bright?", "For example: groove dim 40, or groove dim left +10");
    };
    let place = Command { words: given.words.iter().enumerate().filter(|(i, _)| *i != at + 1).map(|(_, word)| word.clone()).collect(), ask: given.ask.clone(), json: given.json };
    tell(&place, json!({ "bright": words[at] }))
}

fn play(given: &Command) -> Result {
    let home = Home::get()?;
    let mut words = given.words[1..].to_vec();
    let mut place = given.ask.get("in").cloned();
    let titles = home.titles("grooves", "groove");
    let groove = if words.is_empty() {
        // Something that's only paused goes on.
        if home.rooms().iter().any(|room| !room["groove"].is_null() && room["playing"] == false) {
            return tell(&Command { words: vec!["play".into()], ask: given.ask.clone(), json: given.json }, json!({ "playing": true }));
        }
        if !paint::live() {
            return oops("Which groove?", format!("There’s {}.", titles.iter().map(|(title, _)| title.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let choices: Vec<Choice> = home.list("files", "grooves").iter().zip(&titles).map(|(file, (title, _))| Choice::new(title, swatches_of(file["text"].as_str().unwrap_or_default()))).collect();
        match pick("What should it play?", "up and down to choose, enter to play", || choices.clone())? {
            Some(i) => titles[i].1.clone(),
            None => return Ok(()),
        }
    } else {
        // "play tide bedroom" says where at the end.
        while words.len() > 1 && home.find("grooves", "groove", &words.join(" ")).is_none() && place.is_none() {
            let split = (1..words.len()).find(|i| home.is_place(&words[*i..].join(" ")) && home.find("grooves", "groove", &words[..*i].join(" ")).is_some());
            let Some(split) = split else { break };
            place = Some(json!(words[split..].join(" ")));
            words.truncate(split);
        }
        words.join(" ")
    };
    let done = send("POST", "ask", Some(given.ask(json!({ "play": groove, "in": place }))))?;
    if given.json {
        println!("{done}");
        return Ok(());
    }
    let title = done["groove"].as_str().unwrap_or(&groove).to_string();
    if !paint::live() || given.ask.contains_key("for") {
        let back = done["back"].as_str().map_or(String::new(), |time| dim(&format!(" until {time}")));
        let place = match done["place"].as_str() { None | Some("Everything") => "everywhere".to_string(), Some(place) => format!("in {}", place.to_lowercase()) };
        println!("  Playing {} {place}{back}.", good(&title));
        return Ok(());
    }
    player::watch(done["place"].as_str().unwrap_or_default())
}

/// A groove's own colors, as little squares.
fn swatches_of(text: &str) -> String {
    let groove = Groove::read(text, &[]);
    let colors: Vec<Rgb> = groove.colors.iter().map(|one| one.shade.rgb.map(|n| n.round() as u8)).collect();
    paint::swatch(&colors[..colors.len().min(5)])
}

fn save(given: &Command) -> Result {
    let name = given.rest();
    if name.is_empty() {
        return oops("What should it be called?", "For example: groove save reading");
    }
    let name = name[..1].to_uppercase() + &name[1..];
    let made = send("POST", "keep", Some(json!({ "name": name, "in": given.ask.get("in") })))?;
    println!("  Saved as {}. {}", good(&name), typed(&format!("groove play {}", made["id"].as_str().unwrap_or(&name))));
    Ok(())
}

fn greeting() -> &'static str {
    match jiff::Zoned::now().hour() { 5..=11 => "Good morning.", 12..=17 => "Good afternoon.", 18..=22 => "Good evening.", _ => "Hello, night owl." }
}

fn status(given: &Command) -> Result {
    let home = Home::get()?;
    if given.json {
        println!("{}", home.all["live"]);
        return Ok(());
    }
    let lit = home.lights().iter().filter(|light| light["on"] == true).count();
    let count = match (lit, home.lights().len()) {
        (_, 0) => "No lights yet.".to_string(),
        (0, _) => "Everything is off.".into(),
        (lit, all) if lit == all => match all { 1 => "Your light is on.".into(), 2 => "Both lights are on.".into(), _ => format!("All {all} lights are on.") },
        (1, all) => format!("1 of your {all} lights is on."),
        (lit, all) => format!("{lit} of your {all} lights are on."),
    };
    let wide = crossterm::terminal::size().map_or(80, |(wide, _)| wide);
    println!();
    if wide < 52 || !std::io::stdout().is_terminal() {
        println!("  {}  {} {}", bold("Groove"), greeting(), dim(&count));
    } else {
        let beside = [String::new(), bold(greeting()), dim(&count), String::new(), String::new()];
        for (i, line) in paint::logo().iter().enumerate() {
            println!("  {line}   {}", if wide >= 82 { &beside[i] } else { "" });
        }
        if wide < 82 {
            println!("\n  {} {}", bold(greeting()), dim(&count));
        }
    }
    println!();
    if home.lights().is_empty() {
        println!("  {} {} {}\n", dim("Find some with"), typed("groove add"), dim(&format!("or in the app: {}", address())));
        return Ok(());
    }
    let longest = home.lights().iter().filter_map(|light| light["name"].as_str()).map(|name| name.chars().count()).max().unwrap_or(0).max(12);
    let squares = if wide >= 70 { 12 } else { 6 };
    let show = |light: &Value| {
        let on = light["on"] == true;
        let level = light["now"]["level"].as_f64().unwrap_or(0.0) as f32 / 100.0;
        let how = if light["ok"] == true { dim(light["kind"].as_str().unwrap_or_default()) } else if light["note"] == "" { dim("connecting") } else { bad("out of reach") };
        let percent = if on { number(&pad(&format!("{}%", light["level"].as_f64().unwrap_or(0.0)), 6)) } else { dim(&pad("off", 6)) };
        println!("  {}{}  {percent}{how}", pad(light["name"].as_str().unwrap_or_default(), longest + 2), strip(rgb_of(&light["now"]["color"]), if on { level.max(0.02) } else { 0.0 }, squares));
    };
    for room in home.rooms() {
        let lights: Vec<&Value> = room["lights"].as_array().into_iter().flatten().filter_map(|id| home.light(id)).collect();
        if lights.is_empty() {
            continue;
        }
        let playing = room["title"].as_str().map_or(String::new(), |title| format!("{}{}", dim(if room["playing"] == true { "playing " } else { "paused at " }), good(title)));
        println!("  {}{playing}", bold(&pad(room["name"].as_str().unwrap_or_default(), longest + 2)));
        lights.into_iter().for_each(show);
        println!();
    }
    let loose: Vec<&Value> = home.lights().iter().filter(|light| light["room"].is_null()).collect();
    if !loose.is_empty() {
        println!("  {}", bold("Not in a room"));
        loose.into_iter().for_each(show);
        println!();
    }
    for says in home.all["live"]["trouble"].as_object().into_iter().flatten().filter_map(|(_, says)| says.as_str()) {
        println!("  {}\n", bad(says));
    }
    println!("  {} {}   {}   {}\n", dim("Try "), typed("groove play tide"), dim("or"), typed("groove help"));
    Ok(())
}

fn list(given: &Command) -> Result {
    let home = Home::get()?;
    if given.json {
        println!("{}", home.all["files"]);
        return Ok(());
    }
    let playing: Vec<&Value> = home.rooms().iter().filter(|room| room["playing"] == true).map(|room| &room["groove"]).collect();
    println!("\n  {}", bold("Grooves"));
    for (file, (title, id)) in home.list("files", "grooves").iter().zip(home.titles("grooves", "groove")) {
        let text = file["text"].as_str().unwrap_or_default();
        let groove = Groove::read(text, &[]);
        let speed = groove.over.map_or(format!("tempo {}", groove.tempo), |over| format!("once, {} min", (over / 60.0).round()));
        println!("    {}{}{}{}", pad(&title, 18), pad(&swatches_of(text), 12), dim(&pad(&speed, 14)), if playing.contains(&&json!(id)) { good("playing") } else { String::new() });
    }
    println!("\n  {}", bold("Themes"));
    for (file, (title, _)) in home.list("files", "themes").iter().zip(home.titles("themes", "theme")) {
        let colors: Vec<Rgb> = theme::read(file["text"].as_str().unwrap_or_default()).colors.iter().map(|shade| shade.rgb.map(|n| n.round() as u8)).collect();
        println!("    {}{}", pad(&title, 18), paint::swatch(&colors));
    }
    println!();
    Ok(())
}

/* ---------- Writing ---------- */

fn new(given: &Command) -> Result {
    let home = Home::get()?;
    let name = given.rest();
    let name = if name.is_empty() && paint::live() { line("What’s it called?", "My groove")? } else { name };
    let name = if name.is_empty() { "My groove".to_string() } else { name[..1].to_uppercase() + &name[1..] };
    let templates = home.list("files", "templates");
    let mut choices: Vec<Choice> = templates.iter().map(|file| {
        let text = file["text"].as_str().unwrap_or_default();
        let (name, says) = text.lines().next().and_then(|line| line.trim_start_matches('#').split_once(':')).unwrap_or((file["id"].as_str().unwrap_or_default(), ""));
        Choice::new(name.trim(), format!("{}  {}", pad(&swatches_of(text), 6), says.trim()))
    }).collect();
    choices.push(Choice::new("Blank", format!("{}  start from almost nothing", " ".repeat(6))));
    let picked = if paint::live() { pick("What should it feel like?", "up and down to choose, enter to write it", || choices.clone())? } else { Some(choices.len() - 1) };
    let Some(picked) = picked else { return Ok(()) };
    let made = send("POST", "grooves", Some(json!({ "name": name, "template": templates.get(picked).map(|file| file["id"].clone()) })))?;
    let id = made["id"].as_str().unwrap_or_default().to_string();
    if !paint::live() {
        println!("  Made {}. {}", good(&name), typed(&format!("groove edit {id}")));
        return Ok(());
    }
    // Hear it while writing it.
    let _ = send("POST", "ask", Some(given.ask(json!({ "play": id }))));
    open_editor("grooves", "groove", &id)
}

/// The folder, ending and file name of anything that can be written.
fn anything(home: &Home, word: &str) -> Option<(&'static str, &'static str, String)> {
    [("grooves", "groove"), ("themes", "theme"), ("profiles", "profile"), ("rooms", "room"), ("templates", "groove")].into_iter().find_map(|(folder, kind)| {
        let word = word.strip_suffix(&format!(".{kind}")).unwrap_or(word);
        home.find(folder, kind, word).map(|id| (folder, kind, id))
    })
}

fn edit(given: &Command) -> Result {
    let home = Home::get()?;
    let word = given.rest();
    let Some((folder, kind, id)) = anything(&home, if word.is_empty() { "home" } else { &word }) else {
        let known: Vec<String> = home.titles("grooves", "groove").into_iter().map(|(title, _)| title.to_lowercase()).collect();
        let guess = color::closest(&word.to_lowercase(), known.iter().map(String::as_str));
        return oops(format!("There’s nothing called “{word}”."), guess.map_or(format!("Start it with: groove new {word}"), |name| format!("Did you mean {name}? Or start it with: groove new {word}")));
    };
    if kind == "groove" && folder == "grooves" && !home.lights().is_empty() {
        let _ = send("POST", "ask", Some(given.ask(json!({ "play": id }))));
    }
    open_editor(folder, kind, &id)
}

/// Your own editor on a copy of the file. Every time you save, it goes to the server and plays.
fn open_editor(folder: &str, kind: &str, id: &str) -> Result {
    let home = Home::get()?;
    let text = home.file(folder, id).unwrap_or_default().to_string();
    let named = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    let there = |name: &&str| std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|path| path.join(name).is_file()));
    let Some(editor) = named("VISUAL").or_else(|| named("EDITOR")).or_else(|| ["nano", "nvim", "vim", "vi"].iter().find(|name| there(name)).map(|name| name.to_string())) else {
        return oops("I can’t find a text editor here.", format!("Set EDITOR to the one you like, or write it in the app: {}/grooves/{id}", address()));
    };
    let desk = std::env::temp_dir().join(format!("groove-{}", std::process::id()));
    std::fs::create_dir_all(&desk)?;
    let copy: PathBuf = desk.join(format!("{id}.{kind}"));
    std::fs::write(&copy, &text)?;
    let mut words = editor.split_whitespace();
    let mut child = std::process::Command::new(words.next().unwrap_or("vi")).args(words).arg(&copy).spawn().map_err(|_| Oops { message: format!("“{editor}” won’t start."), hint: "Set EDITOR to a text editor that’s installed.".into() })?;
    let stamp = |path: &PathBuf| std::fs::metadata(path).and_then(|about| about.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let (mut last, mut sent) = (stamp(&copy), text);
    let mut trouble = None;
    loop {
        let ended = child.try_wait()?.is_some();
        if ended || stamp(&copy) != last {
            last = stamp(&copy);
            let now = std::fs::read_to_string(&copy).unwrap_or(sent.clone());
            if now != sent && !now.trim().is_empty() {
                trouble = send("PUT", &format!("files/{folder}/{id}"), Some(json!(now))).err();
                sent = now;
            }
        }
        if ended {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let _ = std::fs::remove_dir_all(&desk);
    if let Some(oops) = trouble {
        return Err(oops);
    }
    let id = send("POST", &format!("files/{folder}/{id}/tidy"), None)?["id"].as_str().unwrap_or(id).to_string();
    look_over(&Home::get()?, folder, kind, &id, true)
}

/// The problems in a file, found with the same reader as everywhere else.
fn problems_in(home: &Home, folder: &str, id: &str) -> Vec<crate::lang::groove::Problem> {
    let text = home.file(folder, id).unwrap_or_default();
    match folder {
        "themes" => theme::read(text).problems,
        "profiles" => crate::lang::profile::Profile::read(text).problems,
        "grooves" => {
            // In the room where it plays, or else the first one with lights.
            let rooms = home.rooms();
            let room = rooms.iter().find(|room| room["groove"] == id).or_else(|| rooms.iter().find(|room| room["lights"].as_array().is_some_and(|lights| !lights.is_empty())));
            room.map_or(vec![], |room| read_for_room(text, &home.names(room)).problems)
        }
        _ => vec![],
    }
}

fn check(given: &Command) -> Result {
    let home = Home::get()?;
    let word = given.rest();
    if !word.is_empty() {
        let Some((folder, kind, id)) = anything(&home, &word) else { return oops(format!("There’s nothing called “{word}”."), "groove list shows what there is.") };
        return look_over(&home, folder, kind, &id, false);
    }
    let mut fine = 0;
    for (folder, kind) in [("grooves", "groove"), ("themes", "theme"), ("profiles", "profile")] {
        for (_, id) in home.titles(folder, kind) {
            if problems_in(&home, folder, &id).is_empty() { fine += 1 } else { look_over(&home, folder, kind, &id, false)? }
        }
    }
    println!("  {} {}", good("✓"), if fine == 1 { "1 file is fine.".into() } else { format!("{fine} files are fine.") });
    Ok(())
}

/// Show what's wrong with a file, one thing at a time, and offer to fix it.
fn look_over(home: &Home, folder: &str, kind: &str, id: &str, quiet: bool) -> Result {
    let problems = problems_in(home, folder, id);
    let Some(problem) = problems.first() else {
        println!("  {} {id}.{kind} {}", good("✓"), if quiet { "is saved." } else { "is fine." });
        return Ok(());
    };
    let text = home.file(folder, id).unwrap_or_default();
    println!("\n  {id}.{kind} has {} to fix.\n", if problems.len() == 1 { "one thing".into() } else { format!("{} things", problems.len()) });
    let raw = text.lines().nth(problem.line).unwrap_or_default();
    let part = |from: usize, to: usize| raw.chars().skip(from).take(to.saturating_sub(from)).collect::<String>();
    let at = format!("{}", problem.line + 1);
    println!("  {}  {}{}{}", dim(&at), part(0, problem.from), bad(&part(problem.from, problem.to)), part(problem.to, usize::MAX));
    println!("  {}  {}", " ".repeat(at.len()), problem.message);
    match &problem.fix {
        Some(fix) => println!("  {}  {}{}{}", " ".repeat(at.len()), dim("Did you mean "), good(fix), dim("?")),
        None => println!("  {}  {}", " ".repeat(at.len()), dim(&problem.hint)),
    }
    if !paint::live() {
        println!();
        return Ok(());
    }
    let mut choices = vec![Choice::new("Open it", ""), Choice::new("Leave it", "")];
    if let Some(fix) = &problem.fix {
        choices.insert(0, Choice::new("Fix it", format!("change it to {fix}")));
    }
    let picked = pick("What now?", "up and down to choose, enter to do it", || choices.clone())?;
    match picked.map(|i| choices[i].name.as_str()) {
        Some("Fix it") => {
            let fix = problem.fix.clone().unwrap_or_default();
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            lines[problem.line] = format!("{}{fix}{}", part(0, problem.from), part(problem.to, usize::MAX));
            send("PUT", &format!("files/{folder}/{id}"), Some(json!(lines.join("\n") + "\n")))?;
            look_over(&Home::get()?, folder, kind, id, false)
        }
        Some("Open it") => open_editor(folder, kind, id),
        _ => Ok(()),
    }
}

/* ---------- Lights ---------- */

fn add() -> Result {
    send("POST", "look", None)?;
    let near = |home: &Home| home.list("live", "nearby").to_vec();
    if !paint::live() {
        std::thread::sleep(Duration::from_secs(9));
        for one in near(&Home::get()?) {
            println!("{}\t{}\t{} {} {}", one["name"].as_str().unwrap_or_default(), one["says"].as_str().unwrap_or_default(), one["kind"].as_str().unwrap_or_default(), one["model"].as_str().unwrap_or_default(), one["address"].as_str().unwrap_or_default());
        }
        return Ok(());
    }
    let mut found: Vec<Value> = vec![];
    let picked = pick("Looking around. Which one do you want to add?", "enter to add it, esc to stop. Missing one? Close its app on your phone.", || {
        if let Ok(home) = Home::get() {
            found = near(&home);
        }
        found.iter().map(|one| Choice::new(one["name"].as_str().unwrap_or_default(), one["says"].as_str().unwrap_or_default())).collect()
    })?;
    let Some(one) = picked.and_then(|i| found.get(i).cloned()) else { return Ok(()) };
    let part = |name: &str| one[name].as_str().unwrap_or_default().to_string();
    let reach = [part("kind"), part("model"), part("address")].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let made = send("POST", "lights", Some(json!({ "name": part("name"), "reach": reach })))?;
    let mut id = made["id"].as_str().unwrap_or_default().to_string();
    println!("  {}", dim("Watch for the light that’s blinking."));
    let suggested = Home::get()?.light(&json!(id)).and_then(|light| light["name"].as_str().map(str::to_string)).unwrap_or(part("name"));
    let name = line("What should it be called?", &suggested)?;
    if name != suggested {
        id = send("PUT", &format!("lights/{id}"), Some(json!({ "name": name })))?["id"].as_str().unwrap_or(&id).to_string();
    }
    sit(&id)?;
    let short = name.split_whitespace().next().unwrap_or("it").to_lowercase();
    println!("\n  {} is ready.  {} {}\n", good(&name), dim("Try"), typed(&format!("groove color {short} teal")));
    Ok(())
}

/// Say which thing in which room a light is.
fn sit(id: &str) -> Result {
    let home = Home::get()?;
    let name = home.light(&json!(id)).and_then(|light| light["name"].as_str()).unwrap_or(id).to_string();
    let mut seats: Vec<(Choice, String, Option<usize>)> = vec![];
    for one in home.rooms() {
        let (room_id, title) = (one["id"].as_str().unwrap_or_default().to_string(), one["name"].as_str().unwrap_or_default());
        for seat in room::seats(home.file("rooms", &room_id).unwrap_or_default()).into_iter().filter(|seat| seat.light.is_none()) {
            seats.push((Choice::new(seat.name, title), room_id.clone(), Some(seat.line)));
        }
        seats.push((Choice::new("Something else", title), room_id, None));
    }
    let mut choices: Vec<Choice> = seats.iter().map(|(choice, ..)| choice.clone()).collect();
    choices.push(Choice::new("Not in a room yet", ""));
    if let Some((_, room_id, line)) = pick("Which one is it?", "up and down to choose, enter to pick", || choices.clone())?.and_then(|i| seats.get(i)) {
        let text = room::seat(home.file("rooms", room_id).unwrap_or_default(), *line, &name);
        send("PUT", &format!("files/rooms/{room_id}"), Some(json!(text)))?;
    }
    Ok(())
}

/// The light some words mean. The server knows best, so ask it to do nothing to it.
fn one_light(words: &str) -> Result<(String, String)> {
    let home = Home::get()?;
    let wanted = words.trim().to_lowercase();
    let name = |light: &Value| light["name"].as_str().unwrap_or_default().to_string();
    let exact = home.lights().iter().find(|light| name(light).to_lowercase() == wanted || light["id"] == wanted.as_str());
    let mut starts = home.lights().iter().filter(|light| !wanted.is_empty() && name(light).to_lowercase().starts_with(&wanted));
    if let Some(light) = exact.or_else(|| starts.next().filter(|_| starts.next().is_none())) {
        return Ok((light["id"].as_str().unwrap_or_default().to_string(), name(light)));
    }
    let known: Vec<String> = home.lights().iter().map(|light| name(light).to_lowercase()).collect();
    let guess = color::closest(&wanted, known.iter().map(String::as_str));
    oops(if wanted.is_empty() { "Which light?".into() } else { format!("There’s no light called “{words}”.") }, guess.map_or(format!("There’s {}.", known.join(", ")), |name| format!("Did you mean {name}?")))
}

fn rename(given: &Command) -> Result {
    let Some((new, old)) = given.words[1..].split_last().filter(|(_, old)| !old.is_empty()) else {
        return oops("What should it be called?", "For example: groove name left \"Window side\"");
    };
    let (id, name) = one_light(&old.join(" "))?;
    send("PUT", &format!("lights/{id}"), Some(json!({ "name": new })))?;
    println!("  {name} is now {}.", good(new));
    Ok(())
}

fn remove(given: &Command) -> Result {
    let (id, name) = one_light(&given.rest())?;
    if paint::live() {
        let choices = [Choice::new("Keep it", ""), Choice::new("Take it out", "the light itself stays as it is")];
        if pick(&format!("Take {name} out of Groove?"), "up and down to choose, enter to do it", || choices.to_vec())? != Some(1) {
            return Ok(());
        }
    }
    send("DELETE", &format!("lights/{id}"), None)?;
    println!("  {name} is out. {}", dim("Its own app can have it again."));
    Ok(())
}

/// A word that looks like a button, for the player.
fn key_hint(key: &str, says: &str) -> String {
    format!("{} {}", bold(&command(key)), dim(says))
}
