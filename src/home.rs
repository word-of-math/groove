//! Everything the server knows: the files, which lights are on, what's playing where, and what
//! each light should look like right now. Nothing here talks to a light or a browser.

use crate::lang::color::{self, Shade, closest};
use crate::lang::groove::{Groove, LightName, read_for_room};
use crate::lang::profile::{self, Event, Light, Profile, Reach, Switches};
use crate::lang::{room, slug, theme, title};
use crate::store::{Folder, Store, write_whole};
use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// How one light is set.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lamp {
    pub on: bool,
    #[serde(serialize_with = "write_color", deserialize_with = "read_color")]
    pub color: Shade,
    /// 0.01 to 1.
    pub level: f32,
    /// Someone picked a color for it, so it sits out the groove.
    pub by_hand: bool,
    #[serde(skip)]
    fade: Option<Fade>,
    #[serde(skip)]
    blink: Option<Instant>,
}

fn write_color<S: Serializer>(shade: &Shade, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_str(&color::hex(shade.rgb))
}

fn read_color<'a, D: Deserializer<'a>>(from: D) -> Result<Shade, D::Error> {
    Ok(color::read(&String::deserialize(from)?).unwrap_or(Shade::new(0xffb01f)))
}

impl Default for Lamp {
    fn default() -> Lamp {
        Lamp { on: true, color: Shade::new(0xffb01f), level: 0.8, by_hand: false, fade: None, blink: None }
    }
}

/// Easing from one look into another.
#[derive(Clone, Copy, Debug)]
struct Fade {
    from: Want,
    since: Instant,
    seconds: f32,
}

/// What's playing in a room.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Play {
    pub groove: Option<String>,
    /// A theme for this time only.
    pub theme: Option<String>,
    pub on: bool,
    /// Brightness of the whole room, 0 to 1.
    pub volume: f32,
    /// Where it was at `since`.
    beat: f64,
    #[serde(skip, default = "Instant::now")]
    since: Instant,
    #[serde(skip)]
    read: Option<Groove>,
}

impl Play {
    fn new(now: Instant) -> Play {
        Play { groove: None, theme: None, on: false, volume: 1.0, beat: 0.0, since: now, read: None }
    }

    /// Where it is now, in beats. Something that plays once stops at its end.
    fn beat_at(&self, now: Instant) -> f64 {
        let Some(groove) = &self.read else { return self.beat };
        let passed = if self.on { now.saturating_duration_since(self.since).as_secs_f64() * groove.pace() } else { 0.0 };
        let beat = self.beat + passed;
        if groove.once { beat.min(groove.beats() - 0.001) } else { beat }
    }

    fn ended(&self, now: Instant) -> bool {
        self.read.as_ref().is_some_and(|groove| groove.once && self.beat_at(now) >= groove.beats() - 0.0011)
    }

    /// Start counting from here, so a new tempo doesn't make it jump.
    fn settle(&mut self, now: Instant) {
        self.beat = self.beat_at(now);
        self.since = now;
    }
}

/// A room and the lights in it.
#[derive(Clone, Debug)]
pub struct Place {
    pub id: String,
    pub title: String,
    pub lights: Vec<String>,
}

/// What a light should look like at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub on: bool,
    /// 0 to 255.
    pub rgb: [f32; 3],
    /// How strong the color is right now, 0 to 1. Grooves change this all the time.
    pub tone: f32,
    /// How bright the light is set, 0 to 1. This only changes when someone changes it.
    pub level: f32,
    /// It will look different in a moment, so ask again soon.
    pub live: bool,
}

impl Want {
    fn shade(self) -> Shade {
        Shade { rgb: self.rgb, level: if self.on { self.tone * self.level } else { 0.0 } }
    }
}

/// How the connection to a light is going.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Link {
    pub ok: bool,
    /// What's wrong, in plain words. Empty while it's still trying for the first time.
    pub note: String,
}

/// A light that's around but hasn't been added.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub name: String,
    #[serde(flatten)]
    pub reach: Reach,
    /// Something helpful, like how strong the signal is.
    pub says: String,
}

/// One thing to do. Buttons, commands, the schedule and Home Assistant all ask the same way.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    /// A light, a room, a group or everything.
    #[serde(rename = "in")]
    pub place: Option<String>,
    pub on: Option<bool>,
    pub color: Option<String>,
    /// 40, or "+10" and "-10".
    pub bright: Option<Value>,
    /// A groove to start.
    pub play: Option<String>,
    /// Pause and carry on.
    pub playing: Option<bool>,
    /// End the groove. The lights go back to their own colors.
    pub stop: bool,
    /// Another set of colors, for this time only. Empty takes it off.
    pub theme: Option<String>,
    /// Let a light that was set by hand join the groove again.
    pub rejoin: bool,
    /// Flash, to see which one it is.
    pub blink: bool,
    /// Seconds, or words like "5s".
    pub fade: Option<Value>,
    /// Go back to how it was after this long.
    #[serde(rename = "for")]
    pub lasts: Option<Value>,
    /// Which profile's switches fill in what's missing.
    #[serde(rename = "as")]
    pub profile: Option<String>,
    /// After `for`, go dark instead of going back.
    #[serde(skip)]
    pub then_off: bool,
}

/// What came of it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Done {
    /// The place as people call it, such as "Living room".
    pub place: String,
    pub lights: Vec<String>,
    pub groove: Option<String>,
    pub fade: f64,
    /// When it goes back to how it was, in milliseconds since 1970.
    pub back: Option<i64>,
}

/// Something that can't be done, in plain words.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Oops {
    pub message: String,
    pub hint: String,
    pub fix: Option<String>,
}

pub fn oops<T>(message: impl Into<String>, hint: impl Into<String>) -> Result<T, Oops> {
    Err(Oops { message: message.into(), hint: hint.into(), fix: None })
}

fn unknown<T>(what: &str, word: &str, known: Vec<String>) -> Result<T, Oops> {
    let lower: Vec<String> = known.iter().map(|name| name.to_lowercase()).collect();
    let fix = closest(&word.trim().to_lowercase(), lower.iter().map(String::as_str));
    let hint = match &fix {
        Some(name) => format!("Did you mean {name}?"),
        None if known.is_empty() => String::new(),
        None => format!("There’s {}.", known.join(", ")),
    };
    Err(Oops { message: format!("There’s no {what} called “{}”.", word.trim()), hint, fix })
}

/// What to put back when `for` runs out.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Later {
    at: Timestamp,
    lamps: BTreeMap<String, Lamp>,
    plays: BTreeMap<String, Play>,
}

/// What's kept between restarts.
#[derive(Serialize, Deserialize)]
struct State {
    saved: Timestamp,
    lamps: BTreeMap<String, Lamp>,
    plays: BTreeMap<String, Play>,
    #[serde(default)]
    later: Vec<Later>,
}

pub struct Home {
    pub store: Store,
    pub profile: Profile,
    pub rooms: Vec<Place>,
    lamps: BTreeMap<String, Lamp>,
    plays: BTreeMap<String, Play>,
    later: Vec<Later>,
    links: HashMap<String, Link>,
    /// New lights that will blink as soon as they're connected.
    greet: Vec<String>,
    pub nearby: Vec<Found>,
    pub looking: bool,
    /// What kinds of lights can't be reached at all, and why.
    pub trouble: BTreeMap<&'static str, String>,
    /// Whether the link to Home Assistant is up. Nothing if there isn't supposed to be one.
    pub mqtt: Option<bool>,
    /// Counts up when a file changes, so browsers only get them again when they need to.
    pub edition: u64,
}

impl Home {
    pub fn open(store: Store, now: Instant) -> Home {
        let state: Option<State> = std::fs::read_to_string(store.state()).ok().and_then(|text| serde_json::from_str(&text).ok());
        let mut home = Home {
            store, profile: Profile::default(), rooms: vec![], lamps: BTreeMap::new(), plays: BTreeMap::new(), later: vec![],
            links: HashMap::new(), greet: vec![], nearby: vec![], looking: false, trouble: BTreeMap::new(), mqtt: None, edition: 0,
        };
        let away = state.as_ref().map_or(0.0, |state| Timestamp::now().duration_since(state.saved).as_secs_f64().max(0.0));
        if let Some(state) = state {
            (home.lamps, home.plays, home.later) = (state.lamps, state.plays, state.later);
        }
        home.reload(now);
        // Whatever was playing kept going while the server was away.
        for play in home.plays.values_mut().filter(|play| play.on) {
            play.beat += away * play.read.as_ref().map_or(0.0, Groove::pace);
        }
        home
    }

    pub fn save(&self, now: Instant) {
        let mut plays = self.plays.clone();
        plays.values_mut().for_each(|play| play.settle(now));
        let state = State { saved: Timestamp::now(), lamps: self.lamps.clone(), plays, later: self.later.clone() };
        if let Ok(text) = serde_json::to_string_pretty(&state) && let Err(problem) = write_whole(&self.store.state(), &text) {
            eprintln!("Couldn't save what's on: {problem}");
        }
    }

    /// Read every file again and carry on from where things were.
    pub fn reload(&mut self, now: Instant) {
        self.edition += 1;
        self.profile = Profile::read(self.store.text(Folder::Profiles, "home").unwrap_or_default());
        self.rooms = self.store.list(Folder::Rooms).map(|(id, text)| {
            let room = room::read(text);
            let mut lights: Vec<String> = vec![];
            for light in room.lights.iter().filter_map(|word| self.profile.find(word)) {
                if !lights.contains(&light) {
                    lights.push(light);
                }
            }
            Place { id: id.to_string(), title: if room.title.is_empty() { id.to_string() } else { room.title }, lights }
        }).collect();

        let known = |id: &String| self.profile.lights.iter().any(|light| &light.id == id);
        self.lamps.retain(|id, _| known(id));
        self.links.retain(|id, _| known(id));
        for light in &self.profile.lights {
            self.lamps.entry(light.id.clone()).or_default();
        }
        self.plays.retain(|id, _| self.rooms.iter().any(|room| &room.id == id));
        for room in &self.rooms {
            let mut play = self.plays.remove(&room.id).unwrap_or_else(|| Play::new(now));
            play.settle(now);
            play.read = play.groove.as_ref().and_then(|id| self.read(id, play.theme.as_deref(), room));
            if play.read.is_none() {
                (play.groove, play.on) = (None, false);
            }
            self.plays.insert(room.id.clone(), play);
        }
    }

    /// The lights of a room, with every word a groove can use for them.
    pub fn names(&self, room: &Place) -> Vec<LightName> {
        room.lights.iter().filter_map(|id| self.profile.lights.iter().find(|light| &light.id == id)).map(|light| {
            let groups = self.profile.groups.iter().filter(|(_, ids)| ids.contains(&light.id)).map(|(name, _)| name.clone());
            LightName { name: light.name.clone(), also: vec![], groups: std::iter::once(room.title.clone()).chain(groups).collect() }
        }).collect()
    }

    /// A groove as it plays in one room, wearing its theme.
    fn read(&self, id: &str, theme: Option<&str>, room: &Place) -> Option<Groove> {
        let mut groove = read_for_room(self.store.text(Folder::Grooves, id)?, &self.names(room));
        let name = theme.map(str::to_string).or(groove.theme.clone());
        if let Some(text) = name.and_then(|name| self.find_file(Folder::Themes, &name).ok()).and_then(|id| self.store.text(Folder::Themes, &id)) {
            groove.wear(&theme::read(text).colors);
        }
        Some(groove)
    }

    /// A groove or theme by its title, its file name, or the start of either.
    pub fn find_file(&self, folder: Folder, word: &str) -> Result<String, Oops> {
        let wanted = word.trim().to_lowercase();
        let kind = folder.ending();
        let all: Vec<(String, String)> = self.store.list(folder).map(|(id, text)| (id.to_string(), title(text, kind).unwrap_or(id.to_string()))).collect();
        let exact = all.iter().find(|(id, title)| title.to_lowercase() == wanted || *id == wanted || *id == slug(&wanted));
        let mut starts = all.iter().filter(|(id, title)| !wanted.is_empty() && (title.to_lowercase().starts_with(&wanted) || id.starts_with(&wanted)));
        match exact.or_else(|| starts.next().filter(|_| starts.next().is_none())) {
            Some((id, _)) => Ok(id.clone()),
            None => unknown(kind, word, all.into_iter().map(|(_, title)| title).collect()),
        }
    }

    pub fn light(&self, id: &str) -> Option<&Light> {
        self.profile.lights.iter().find(|light| light.id == id)
    }

    fn name_of(&self, id: &str) -> String {
        self.light(id).map_or(id.to_string(), |light| light.name.clone())
    }

    fn room_of(&self, light: &str) -> Option<&Place> {
        self.rooms.iter().find(|room| room.lights.iter().any(|id| id == light))
    }

    /// The lights and whole rooms that some words mean.
    fn place(&self, words: Option<&str>) -> Result<(String, Vec<String>, Vec<String>), Oops> {
        let words = words.unwrap_or("everything").trim();
        if ["everything", "all", "everywhere", "every light", ""].contains(&words.to_lowercase().as_str()) {
            let lights = self.profile.lights.iter().map(|light| light.id.clone()).collect();
            return Ok(("Everything".into(), lights, self.rooms.iter().map(|room| room.id.clone()).collect()));
        }
        // The app knows exactly which one it means, even when a room and a light share a name.
        if let Some(room) = words.strip_prefix("room:").and_then(|id| self.rooms.iter().find(|room| room.id == id)) {
            return Ok((room.title.clone(), room.lights.clone(), vec![room.id.clone()]));
        }
        if let Some(light) = words.strip_prefix("light:").and_then(|id| self.light(id)) {
            return Ok((light.name.clone(), vec![light.id.clone()], vec![]));
        }
        // Every name there is, with what it stands for. Rooms come first.
        let rooms = self.rooms.iter().map(|room| (room.title.clone(), room.id.clone(), room.lights.clone(), Some(room.id.clone())));
        let groups = self.profile.groups.iter().map(|(name, ids)| (name.clone(), slug(name), ids.clone(), None));
        let lights = self.profile.lights.iter().map(|light| (light.name.clone(), light.id.clone(), vec![light.id.clone()], None));
        let all: Vec<_> = rooms.chain(groups).chain(lights).collect();
        let find = |word: &str| {
            let lower = word.trim().to_lowercase();
            let exact = all.iter().find(|(name, id, ..)| name.to_lowercase() == lower || *id == lower);
            let mut starts = all.iter().filter(|(name, ..)| !lower.is_empty() && name.to_lowercase().starts_with(&lower));
            exact.or_else(|| starts.next().filter(|_| starts.next().is_none()))
        };
        if let Some((name, _, lights, room)) = find(words) {
            return Ok((name.clone(), lights.clone(), room.iter().cloned().collect()));
        }
        let parts: Vec<&str> = words.split(['&', ',']).flat_map(|part| part.split(" and ")).filter(|part| !part.trim().is_empty()).collect();
        let (mut names, mut lights, mut rooms) = (vec![], vec![], vec![]);
        for part in &parts {
            let Some((name, _, ids, room)) = find(part) else {
                return unknown("light or room", part, all.iter().map(|(name, ..)| name.clone()).collect());
            };
            names.push(name.clone());
            lights.extend(ids.iter().filter(|id| !lights.contains(*id)).cloned().collect::<Vec<_>>());
            rooms.extend(room.clone());
        }
        Ok((names.join(" and "), lights, rooms))
    }

    /* ---------- Asking for something ---------- */

    pub fn ask(&mut self, ask: &Ask, now: Instant) -> Result<Done, Oops> {
        let switches = match &ask.profile {
            Some(name) => {
                let id = self.find_file(Folder::Profiles, name)?;
                Profile::read(self.store.text(Folder::Profiles, &id).unwrap_or_default()).switches
            }
            None => Switches::default(),
        };
        let words = ask.place.clone().or(switches.place);
        let (label, lights, rooms) = self.place(words.as_deref())?;
        if lights.is_empty() {
            return oops(if self.profile.lights.is_empty() { "There are no lights yet.".to_string() } else { format!("{label} has no lights yet.") }, "Add one with groove add, or in the app.");
        }
        let fade = length(ask.fade.as_ref(), "fade")?.or(switches.fade).unwrap_or(0.0);
        let lasts = length(ask.lasts.as_ref(), "for")?;
        // Changing brightness is the whole point of dim, so a profile only sets it for other things.
        let bright = match &ask.bright {
            Some(value) => Some(brightness(value)?),
            None if ask.on != Some(false) && (ask.play.is_some() || ask.color.is_some() || ask.on.is_some()) => switches.bright.map(Bright::To),
            None => None,
        };
        let color = match &ask.color {
            Some(text) => match color::read(text) {
                Some(shade) => Some((shade, text.contains('%'))),
                None => return unknown("color", text, color::NAMES.iter().map(|(name, _)| name.to_string()).take(8).collect()),
            },
            None => None,
        };
        let groove = ask.play.as_deref().map(|name| self.find_file(Folder::Grooves, name)).transpose()?;
        let theme = match ask.theme.as_deref().or(switches.theme.as_deref().filter(|_| groove.is_some())) {
            Some("") => Some(None),
            Some(name) => Some(Some(self.find_file(Folder::Themes, name)?)),
            None => None,
        };
        if rooms.is_empty() && (groove.is_some() || ask.stop || ask.playing.is_some() || ask.theme.is_some()) {
            let hint = self.room_of(&lights[0]).map_or("Put it in a room first, in the app.".to_string(), |room| format!("{label} is in {}.", room.title));
            return oops("Grooves play in a whole room.", hint);
        }

        // Everything checks out. Remember how it is now, in case it should go back or ease over.
        let before: HashMap<String, Want> = lights.iter().map(|id| (id.clone(), self.look(id, now))).collect();
        let mut undo = Later { at: Timestamp::now(), lamps: BTreeMap::new(), plays: BTreeMap::new() };
        for id in &lights {
            let mut lamp = self.lamps[id].clone();
            if ask.then_off {
                lamp.on = false;
            }
            undo.lamps.insert(id.clone(), lamp);
        }
        for id in &rooms {
            let mut play = self.plays[id].clone();
            play.settle(now);
            undo.plays.insert(id.clone(), play);
        }
        // Whatever was going to change these lights later doesn't get to anymore.
        for later in &mut self.later {
            later.lamps.retain(|id, _| !lights.contains(id));
            later.plays.retain(|id, _| !rooms.contains(id));
        }
        self.later.retain(|later| !later.lamps.is_empty());

        for id in &rooms {
            let Some(play) = self.plays.get_mut(id) else { continue };
            if ask.stop {
                (play.groove, play.theme, play.read, play.on) = (None, None, None, false);
            }
            if let Some(groove) = &groove {
                (play.groove, play.theme, play.on, play.beat, play.since) = (Some(groove.clone()), None, true, 0.0, now);
            }
            if let Some(theme) = &theme {
                play.theme = theme.clone();
            }
            if let Some(on) = ask.playing.filter(|_| play.groove.is_some()) {
                if on && play.ended(now) {
                    (play.beat, play.since) = (0.0, now);
                }
                play.settle(now);
                play.on = on;
            }
            if let Some(bright) = &bright {
                play.volume = bright.change(play.volume);
            }
        }
        for id in &lights {
            // A room's brightness is its own slider. A single light has one too.
            let in_these_rooms = self.room_of(id).is_some_and(|room| rooms.contains(&room.id));
            let Some(lamp) = self.lamps.get_mut(id) else { continue };
            if ask.on.is_some() || groove.is_some() || color.is_some() {
                lamp.on = ask.on.unwrap_or(true);
            }
            if let Some((shade, says_how_bright)) = color {
                lamp.color = Shade { level: 1.0, ..shade };
                lamp.by_hand = true;
                if says_how_bright {
                    lamp.level = shade.level.max(0.01);
                }
            }
            if let Some(bright) = bright.as_ref().filter(|_| !in_these_rooms) {
                lamp.level = bright.change(lamp.level);
                lamp.on = ask.on.unwrap_or(true);
            }
            if groove.is_some() || ask.rejoin {
                lamp.by_hand = false;
            }
            if ask.blink {
                lamp.blink = Some(now);
            }
        }
        if groove.is_some() || theme.is_some() {
            self.reload(now);
        }
        // If every light in a room was given its own color, the groove has nobody left to play for.
        if color.is_some() {
            for room in &self.rooms {
                if room.lights.iter().all(|id| self.lamps[id].by_hand) && let Some(play) = self.plays.get_mut(&room.id) {
                    (play.groove, play.theme, play.read, play.on) = (None, None, None, false);
                }
            }
        }
        // With nothing playing, there's no groove to sit out.
        for room in &self.rooms {
            if self.plays[&room.id].groove.is_none() {
                room.lights.iter().for_each(|id| self.lamps.get_mut(id).into_iter().for_each(|lamp| lamp.by_hand = false));
            }
        }
        for id in &lights {
            if let Some(lamp) = self.lamps.get_mut(id) {
                lamp.fade = (fade > 0.0).then(|| Fade { from: before[id], since: now, seconds: fade as f32 });
            }
        }
        if let Some(lasts) = lasts {
            undo.at = Timestamp::now() + std::time::Duration::from_secs_f64(lasts);
            self.later.push(undo.clone());
        }
        Ok(Done {
            place: label,
            lights: lights.iter().map(|id| self.name_of(id)).collect(),
            groove: rooms.first().and_then(|id| self.title_of(self.plays[id].groove.as_deref()?)),
            fade,
            back: lasts.map(|_| undo.at.as_millisecond()),
        })
    }

    pub fn title_of(&self, groove: &str) -> Option<String> {
        self.store.text(Folder::Grooves, groove).map(|text| title(text, "groove").unwrap_or(groove.to_string()))
    }

    /// What every groove is called.
    pub fn titles(&self) -> Vec<String> {
        self.store.list(Folder::Grooves).map(|(id, text)| title(text, "groove").unwrap_or(id.to_string())).collect()
    }

    /// Put back what was only for a while, and stop what has ended. Says whether anything changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let time = Timestamp::now();
        let (due, waiting): (Vec<Later>, Vec<Later>) = std::mem::take(&mut self.later).into_iter().partition(|later| later.at <= time);
        self.later = waiting;
        let mut changed = !due.is_empty();
        for later in due {
            for (id, mut lamp) in later.lamps {
                if self.lamps.contains_key(&id) {
                    // Two seconds, so going back doesn't startle anyone.
                    lamp.fade = Some(Fade { from: self.look(&id, now), since: now, seconds: 2.0 });
                    self.lamps.insert(id, lamp);
                }
            }
            for (id, mut play) in later.plays {
                play.since = now;
                self.plays.insert(id, play);
            }
            self.reload(now);
        }
        for play in self.plays.values_mut().filter(|play| play.on) {
            if play.ended(now) {
                play.settle(now);
                play.on = false;
                changed = true;
            }
        }
        changed
    }

    /* ---------- What a light looks like ---------- */

    pub fn look(&self, id: &str, now: Instant) -> Want {
        let Some(lamp) = self.lamps.get(id) else { return Want { on: false, rgb: [255.0; 3], tone: 1.0, level: 1.0, live: false } };
        if let Some(seconds) = lamp.blink.map(|since| now.saturating_duration_since(since).as_secs_f32()).filter(|s| *s < 2.4) {
            let bright = ((seconds / 0.4) as u32).is_multiple_of(2);
            return Want { on: true, rgb: [255.0; 3], tone: f32::from(u8::from(bright)), level: 1.0, live: true };
        }
        let room = self.room_of(id);
        let play = room.and_then(|room| self.plays.get(&room.id));
        let level = lamp.level * play.map_or(1.0, |play| play.volume);
        let from_groove = room.zip(play).filter(|_| !lamp.by_hand).and_then(|(room, play)| {
            let (groove, place) = (play.read.as_ref()?, room.lights.iter().position(|one| one == id)?);
            let shade = groove.at(play.beat_at(now), room.lights.len())[place]?;
            Some((shade, play.on && groove.moves() && !play.ended(now)))
        });
        // The brightness of the light is another blink away.
        let blinking = lamp.blink.is_some_and(|since| now.saturating_duration_since(since).as_secs_f32() < 2.5);
        let (shade, live) = from_groove.unwrap_or((lamp.color, false));
        let want = Want { on: lamp.on, rgb: shade.rgb, tone: shade.level, level, live: (live && lamp.on) || blinking };
        let Some(fade) = lamp.fade else { return want };
        let part = now.saturating_duration_since(fade.since).as_secs_f32() / fade.seconds;
        if part >= 1.0 {
            return want;
        }
        // Keep the brightness setting still and ease with the color alone, which is one message instead of two.
        let level = if want.on { want.level.max(if fade.from.on { fade.from.level } else { 0.0 }) } else { fade.from.level }.max(0.01);
        let mixed = fade.from.shade().toward(want.shade(), part);
        Want { on: want.on || fade.from.on, rgb: mixed.rgb, tone: (mixed.level / level).min(1.0), level, live: true }
    }

    /// Whether a groove is choosing this light's color right now.
    pub fn follows(&self, id: &str) -> bool {
        let playing = self.room_of(id).and_then(|room| self.plays.get(&room.id)).is_some_and(|play| play.groove.is_some());
        playing && self.lamps.get(id).is_some_and(|lamp| !lamp.by_hand)
    }

    /// A light said how it looks. Someone used another app, or a switch on the wall.
    pub fn overhear(&mut self, id: &str, on: bool, shade: Shade) {
        let follows = self.follows(id);
        let volume = self.room_of(id).and_then(|room| self.plays.get(&room.id)).map_or(1.0, |play| play.volume);
        let Some(lamp) = self.lamps.get_mut(id) else { return };
        lamp.on = on;
        lamp.fade = None;
        // While a groove is paused on it, only the switch counts.
        if on && !follows {
            lamp.color = Shade { level: 1.0, ..shade };
            lamp.level = (shade.level / volume).clamp(0.01, 1.0);
        }
    }

    pub fn link(&self, id: &str) -> Option<&Link> {
        self.links.get(id)
    }

    /// Whether a light was only just added, and hasn't been connected yet.
    pub fn is_new(&self, id: &str) -> bool {
        self.greet.iter().any(|one| one == id)
    }

    /// The connection to a light came up or went down. A new light says hello by blinking.
    pub fn set_link(&mut self, id: &str, link: Link, now: Instant) {
        if link.ok && self.is_new(id) {
            self.greet.retain(|one| one != id);
            self.lamps.entry(id.to_string()).or_default().blink = Some(now);
        }
        self.links.insert(id.to_string(), link);
    }

    /* ---------- Changing the files ---------- */

    fn put(&mut self, folder: Folder, id: &str, text: &str, now: Instant) -> Result<(), Oops> {
        match self.store.put(folder, id, text) {
            Ok(()) => {
                self.reload(now);
                Ok(())
            }
            Err(problem) => oops("The file couldn’t be saved.", format!("{problem}. Check that Groove may write to its folder.")),
        }
    }

    pub fn write_file(&mut self, folder: Folder, id: &str, text: &str, now: Instant) -> Result<(), Oops> {
        self.put(folder, id, text, now)
    }

    pub fn remove_file(&mut self, folder: Folder, id: &str, now: Instant) -> Result<(), Oops> {
        if self.store.remove(folder, id).is_err() {
            return oops("The file couldn’t be removed.", "Check that Groove may write to its folder.");
        }
        self.reload(now);
        Ok(())
    }

    /// Whether everything a line of the schedule mentions is really there.
    pub fn can_do(&self, event: &Event) -> Result<(), Oops> {
        let (label, lights, rooms) = self.place(Some(&event.place))?;
        let simple = ["on", "off"].contains(&event.what.to_lowercase().as_str()) || profile::is_color(&event.what);
        if !simple {
            self.find_file(Folder::Grooves, &event.what)?;
            if rooms.is_empty() && !lights.is_empty() {
                return oops("Grooves play in a whole room.", format!("{label} is only part of one."));
            }
        }
        Ok(())
    }

    pub fn change_home(&mut self, change: impl Fn(&str) -> String, now: Instant) -> Result<(), Oops> {
        let text = change(self.store.text(Folder::Profiles, "home").unwrap_or("profile Home\n"));
        self.put(Folder::Profiles, "home", &text, now)
    }

    /// A name for a light that no other has. Two things with one name can't be told apart in a file.
    fn free_light_name(&self, name: &str) -> String {
        let clean = name.replace(['=', '|', '#', '&', ',', '>', '<'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let base = if slug(&clean).is_empty() { "Light".to_string() } else { clean };
        let taken = |name: &String| self.profile.lights.iter().any(|light| light.id == slug(name)) || self.rooms.iter().any(|room| room.title.eq_ignore_ascii_case(name));
        std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} {n}"))).find(|name| !taken(name)).unwrap_or(base)
    }

    pub fn add_light(&mut self, name: &str, reach: &Reach, now: Instant) -> Result<String, Oops> {
        if let Some(light) = self.profile.lights.iter().find(|light| light.reach.kind == reach.kind && !reach.address.is_empty() && light.reach.address.eq_ignore_ascii_case(&reach.address)) {
            return oops(format!("That one is already here as {}.", light.name), "");
        }
        let name = self.free_light_name(name);
        self.change_home(|text| profile::put_light(text, &name, reach), now)?;
        self.nearby.retain(|found| !(found.reach.kind == reach.kind && found.reach.address.eq_ignore_ascii_case(&reach.address)));
        self.greet.push(slug(&name));
        Ok(slug(&name))
    }

    /// Give a light another name, here and in every room and schedule that mentions it.
    pub fn rename_light(&mut self, id: &str, name: &str, now: Instant) -> Result<String, Oops> {
        let old = self.name_of(id);
        let new = if slug(name) == id { name.trim().to_string() } else { self.free_light_name(name) };
        let id_now = slug(&new);
        let lamp = self.lamps.get(id).cloned().unwrap_or_default();
        let link = self.links.get(id).cloned().unwrap_or_default();
        self.point_rooms(id, Some(&new))?;
        self.change_home(|text| profile::rename_light(text, &old, Some(&new)), now)?;
        self.lamps.insert(id_now.clone(), lamp);
        self.links.insert(id_now.clone(), link);
        self.greet.iter_mut().filter(|one| *one == id).for_each(|one| *one = id_now.clone());
        Ok(id_now)
    }

    pub fn remove_light(&mut self, id: &str, now: Instant) -> Result<(), Oops> {
        let name = self.name_of(id);
        self.point_rooms(id, None)?;
        self.change_home(|text| profile::rename_light(text, &name, None), now)
    }

    fn point_rooms(&mut self, id: &str, to: Option<&str>) -> Result<(), Oops> {
        let texts: Vec<(String, String)> = self.store.list(Folder::Rooms).map(|(room, text)| (room.to_string(), text.to_string())).collect();
        for (room, text) in texts {
            for word in room::read(&text).lights.iter().filter(|word| self.profile.find(word).as_deref() == Some(id)) {
                if self.store.put(Folder::Rooms, &room, &room::point(&text, word, to)).is_err() {
                    return oops("The room couldn’t be saved.", "Check that Groove may write to its folder.");
                }
            }
        }
        Ok(())
    }

    /// Start a groove from a template, or from nothing.
    pub fn new_groove(&mut self, name: &str, template: Option<&str>, now: Instant) -> Result<String, Oops> {
        let name = if name.trim().is_empty() { "My groove" } else { name.trim() };
        let body = match template {
            Some(word) => {
                let id = self.find_file(Folder::Templates, word).or_else(|_| self.find_file(Folder::Grooves, word))?;
                let text = self.store.text(Folder::Templates, &id).or(self.store.text(Folder::Grooves, &id)).unwrap_or_default();
                text.lines().skip_while(|line| line.starts_with('#') || line.trim().is_empty()).skip(1).collect::<Vec<_>>().join("\n")
            }
            None => "tempo 90\n\n# = names a color, | writes a pattern, --> connects it\n\nsun = gold 80%\n\nglow | sun - . - |\n\nglow --> everything".into(),
        };
        let id = self.store.free_name(Folder::Grooves, name);
        self.put(Folder::Grooves, &id, &format!("groove {name}\n{body}\n"), now)?;
        Ok(id)
    }

    /// Name a file after its title again, once someone has finished changing it.
    pub fn tidy(&mut self, folder: Folder, id: &str, now: Instant) -> Result<String, Oops> {
        let Some(text) = self.store.text(folder, id).map(str::to_string) else { return Ok(id.to_string()) };
        let title = title(&text, folder.ending()).unwrap_or(id.to_string());
        let base = slug(&title);
        // The second "Rain" is `rain-2`, and that's fine.
        let fits = id == base || id.strip_prefix(&format!("{base}-")).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()));
        if fits || base.is_empty() || (folder == Folder::Profiles && id == "home") {
            return Ok(id.to_string());
        }
        let new = self.store.free_name(folder, &title);
        if self.store.put(folder, &new, &text).is_err() || self.store.erase(folder, id).is_err() {
            return oops("The file couldn’t be renamed.", "Check that Groove may write to its folder.");
        }
        match folder {
            Folder::Grooves => {
                self.plays.values_mut().filter(|play| play.groove.as_deref() == Some(id)).for_each(|play| play.groove = Some(new.clone()));
                self.change_home(|text| profile::rename_groove(text, id, &title), now)?;
            }
            Folder::Rooms => {
                if let Some(play) = self.plays.remove(id) {
                    self.plays.insert(new.clone(), play);
                }
                self.reload(now);
            }
            _ => self.reload(now),
        }
        Ok(new)
    }

    /// Keep what's on right now as a new groove.
    pub fn keep(&mut self, name: &str, place: Option<&str>, now: Instant) -> Result<String, Oops> {
        let (label, lights, rooms) = self.place(place)?;
        let id = self.store.free_name(Folder::Grooves, name);
        let playing = rooms.iter().find_map(|room| self.plays.get(room).filter(|play| play.groove.is_some()));
        // A groove that's playing is kept as it is, with the theme it's wearing.
        if let Some(play) = playing.filter(|_| lights.iter().all(|id| !self.lamps[id].by_hand)) {
            let text = self.store.text(Folder::Grooves, play.groove.as_deref().unwrap_or_default()).unwrap_or_default();
            let theme = play.theme.as_ref().and_then(|theme| title(self.store.text(Folder::Themes, theme)?, "theme"));
            let rest = text.lines().skip(1).filter(|line| theme.is_none() || !line.trim_start().to_lowercase().starts_with("theme "));
            let mut lines = vec![format!("groove {name}")];
            lines.extend(theme.iter().map(|theme| format!("theme {theme}")));
            lines.extend(rest.map(str::to_string));
            self.put(Folder::Grooves, &id, &(lines.join("\n") + "\n"), now)?;
            return Ok(id);
        }
        // Otherwise it's one color for each light. Lights that look the same share it.
        let mut looks: Vec<(String, u32, Vec<String>)> = vec![];
        for light in lights.iter().filter(|id| self.lamps[*id].on) {
            let shade = self.look(light, now).shade();
            let (hex, percent) = (color::hex(shade.rgb), (shade.level * 100.0).round() as u32);
            match looks.iter_mut().find(|(one, level, _)| *one == hex && *level == percent) {
                Some((_, _, names)) => names.push(self.name_of(light)),
                None => looks.push((hex, percent, vec![self.name_of(light)])),
            }
        }
        if looks.is_empty() {
            return oops(format!("{label} is dark, so there’s nothing to keep."), "Turn something on first.");
        }
        let named = |hex: &str| color::NAMES.iter().find(|(_, code)| format!("#{code:06x}") == hex).map_or(hex.to_string(), |(name, _)| name.to_string());
        let word = |i: usize| ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"].get(i).map_or(format!("c{}", i + 1), |word| word.to_string());
        let mut text = format!("groove {name}\n\n");
        looks.iter().enumerate().for_each(|(i, (hex, level, _))| text += &format!("{} = {} {level}%\n", word(i), named(hex)));
        text += "\n";
        looks.iter().enumerate().for_each(|(i, _)| text += &format!("still {} | {} |\n", i + 1, word(i)));
        text += "\n";
        looks.iter().enumerate().for_each(|(i, (_, _, names))| text += &format!("still {} --> {}\n", i + 1, names.join(" & ")));
        self.put(Folder::Grooves, &id, &text, now)?;
        Ok(id)
    }

    /* ---------- What browsers and commands get to see ---------- */

    /// What's on right now. This changes all the time.
    pub fn live(&self, now: Instant) -> Value {
        let lights: Vec<Value> = self.profile.lights.iter().map(|light| {
            let lamp = &self.lamps[&light.id];
            let link = self.links.get(&light.id).cloned().unwrap_or_default();
            let shade = self.look(&light.id, now).shade();
            let since = |at: Instant| now.saturating_duration_since(at).as_secs_f32();
            let fade = lamp.fade.filter(|fade| since(fade.since) < fade.seconds).map(|fade| {
                let from = fade.from.shade();
                json!({ "color": color::hex(from.rgb), "level": from.level, "passed": since(fade.since), "seconds": fade.seconds })
            });
            json!({
                "id": light.id, "name": light.name, "kind": light.reach.kind, "model": light.reach.model, "address": light.reach.address,
                "room": self.room_of(&light.id).map(|room| &room.id), "ok": link.ok, "note": link.note,
                "on": lamp.on, "level": (lamp.level * 100.0).round(), "color": color::hex(lamp.color.rgb), "byHand": lamp.by_hand,
                "now": { "color": color::hex(shade.rgb), "level": (shade.level * 100.0).round() }, "fade": fade, "blink": lamp.blink.map(since).filter(|passed| *passed < 2.4),
            })
        }).collect();
        let rooms: Vec<Value> = self.rooms.iter().map(|room| {
            let play = &self.plays[&room.id];
            json!({
                "id": room.id, "name": room.title, "lights": room.lights, "groove": play.groove, "title": play.groove.as_deref().and_then(|id| self.title_of(id)),
                "theme": play.theme, "playing": play.on, "beat": play.beat_at(now), "tempo": play.read.as_ref().map(|groove| groove.tempo), "volume": (play.volume * 100.0).round(),
            })
        }).collect();
        json!({ "lights": lights, "rooms": rooms, "nearby": self.nearby, "looking": self.looking, "trouble": self.trouble, "mqtt": self.mqtt.map(|up| if up { "linked" } else { "away" }), "edition": self.edition })
    }

    /// The text files. Browsers read them with the same reader as the server.
    pub fn files(&self) -> Value {
        let list = |folder: Folder| self.store.list(folder).map(|(id, text)| json!({ "id": id, "text": text })).collect::<Vec<_>>();
        json!({
            "edition": self.edition,
            "grooves": list(Folder::Grooves), "themes": list(Folder::Themes), "rooms": list(Folder::Rooms), "templates": list(Folder::Templates), "profiles": list(Folder::Profiles),
            "groups": self.profile.groups, "place": self.profile.place, "problems": self.profile.problems,
        })
    }
}

enum Bright {
    To(f32),
    By(f32),
}

impl Bright {
    fn change(&self, level: f32) -> f32 {
        match self { Bright::To(to) => *to, Bright::By(by) => level + by }.clamp(0.01, 1.0)
    }
}

/// 40, "40", "40%", "+10" or "-10".
fn brightness(value: &Value) -> Result<Bright, Oops> {
    let text = value.as_str().map_or(value.to_string(), str::to_string);
    let text = text.trim().trim_end_matches('%').trim();
    match text.parse::<f32>().ok().filter(|number| number.is_finite()) {
        Some(number) if text.starts_with(['+', '-']) => Ok(Bright::By(number / 100.0)),
        Some(number) => Ok(Bright::To(number / 100.0)),
        None => oops(format!("“{text}” isn’t a brightness."), "Use a number from 1 to 100, or +10 and -10."),
    }
}

fn length(value: Option<&Value>, switch: &str) -> Result<Option<f64>, Oops> {
    let Some(value) = value.filter(|value| !value.is_null()) else { return Ok(None) };
    let text = value.as_str().map_or(value.to_string(), str::to_string);
    match profile::seconds(&text).filter(|seconds| *seconds <= 366.0 * 86400.0) {
        Some(seconds) => Ok(Some(seconds)),
        None => oops(format!("I can’t tell how long “{text}” is."), format!("For example: --{switch} 5s, --{switch} 20m or --{switch} 1h")),
    }
}
