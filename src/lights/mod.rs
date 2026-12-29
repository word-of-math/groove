//! Keeping every light looking the way it should.
//!
//! Each light has someone tending it. They connect, ask the home what the light should look like,
//! say whatever is new, and ask again: right away while something moves, or when something changes.
//! Nothing ever queues up, so a light never falls behind.

pub mod bluetooth;
pub mod elk;
pub mod hass;
pub mod lifx;
pub mod wled;

use crate::home::{Link, Want};
use crate::lang::color::Shade;
use crate::lang::profile::{Kind, Light, Reach};
use crate::server::Shared;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::sleep;

/// Why a light can't be used, in plain words.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    /// It's not just this light: nothing of its kind works.
    pub everywhere: bool,
    pub says: String,
}

impl Trouble {
    pub fn here(says: impl Into<String>) -> Trouble {
        Trouble { everywhere: false, says: says.into() }
    }

    pub fn everywhere(says: impl Into<String>) -> Trouble {
        Trouble { everywhere: true, says: says.into() }
    }
}

/// What a light says it looks like, for the ones that can tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub on: bool,
    pub shade: Shade,
}

/// An open connection to a light of any kind.
enum Driver {
    Elk { line: bluetooth::Line, talk: elk::Elk },
    Lifx(lifx::Lifx),
    Wled(wled::Wled),
    Hass(hass::Hass),
    Pretend,
}

impl Driver {
    async fn connect(shared: &Shared, reach: &Reach, new: bool) -> Result<Driver, Trouble> {
        match reach.kind {
            Kind::Bluetooth => {
                let line = shared.radio.connect(&reach.model, &reach.address, new).await?;
                let talk = elk::Elk::new(&reach.model);
                for message in talk.hello() {
                    line.say(&message).await?;
                    // They need a moment to wake up.
                    sleep(Duration::from_secs(1)).await;
                }
                Ok(Driver::Elk { line, talk })
            }
            Kind::Lifx => lifx::Lifx::connect(&reach.address).await.map(Driver::Lifx),
            Kind::Wled => wled::Wled::connect(&reach.address).await.map(Driver::Wled),
            Kind::HomeAssistant => hass::Hass::connect(&reach.address).await.map(Driver::Hass),
            Kind::Pretend => Ok(Driver::Pretend),
        }
    }

    async fn show(&mut self, want: &Want) -> Result<(), Trouble> {
        match self {
            Driver::Elk { line, talk } => {
                for message in talk.messages(want) {
                    line.say(&message).await?;
                    sleep(talk.commands.gap).await;
                }
                Ok(())
            }
            Driver::Lifx(light) => light.show(want).await,
            Driver::Wled(light) => light.show(want).await,
            Driver::Hass(light) => light.show(want).await,
            Driver::Pretend => Ok(()),
        }
    }

    /// How long to wait before showing the next moment of something that moves.
    fn pause(&self) -> Duration {
        Duration::from_millis(match self {
            // Sending already takes this one's time.
            Driver::Elk { .. } => 10,
            Driver::Lifx(_) => 100,
            Driver::Wled(_) => 40,
            Driver::Hass(_) => 500,
            Driver::Pretend => 100,
        })
    }

    /// What the light looks like, if it can tell. Someone may have used another app.
    async fn hear(&mut self) -> Result<Option<Heard>, Trouble> {
        match self {
            Driver::Lifx(light) => light.hear().await.map(Some),
            Driver::Wled(light) => light.hear().await.map(Some),
            Driver::Hass(light) => light.hear().await.map(Some),
            // It can't say how it looks, but at least whether it's still there.
            Driver::Elk { line, .. } => line.check().await.map(|()| None),
            Driver::Pretend => Ok(None),
        }
    }

    fn forget(&mut self) {
        match self {
            Driver::Lifx(light) => light.forget(),
            Driver::Wled(light) => light.forget(),
            Driver::Hass(light) => light.forget(),
            Driver::Elk { .. } | Driver::Pretend => {}
        }
    }

    /// Waits until the connection drops. Lights without one never do.
    async fn gone(&self) {
        match self {
            Driver::Elk { line, .. } => line.gone().await,
            _ => std::future::pending().await,
        }
    }

    /// A plain ELK light keeps its look when it connects, and it can't say what that look is.
    /// It's left alone until there's something new to show.
    fn keeps_its_look(&self) -> bool {
        matches!(self, Driver::Elk { talk, .. } if talk.commands.hello.is_empty())
    }
}

/// Which light someone is tending. Going by how it's reached, so a new name doesn't cut the line.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Post {
    reach: Reach,
    /// Lights without an address can only be told apart by name.
    id: Option<String>,
}

impl Post {
    fn of(light: &Light) -> Post {
        Post { reach: light.reach.clone(), id: light.reach.address.is_empty().then(|| light.id.clone()) }
    }
}

/// Look after one light for as long as it's part of the home.
async fn tend(shared: Arc<Shared>, post: Post) {
    let mut patience = 0;
    // What the light looks like, as far as anyone knows. This outlives a dropped connection, so
    // whatever was asked for in the meantime still happens.
    let mut shown = shared.look(&post);
    while let Some(id) = shared.id_at(&post) {
        let kind = post.reach.kind;
        let trouble = match Driver::connect(&shared, &post.reach, shared.home(|home, _| home.is_new(&id))).await {
            Ok(mut driver) => {
                patience = 0;
                let end = keep_showing(&shared, &post, &mut driver, &mut shown).await;
                if let Driver::Elk { line, .. } = &driver {
                    line.close().await;
                }
                match end {
                    Err(trouble) => trouble,
                    Ok(()) => return,
                }
            }
            Err(trouble) => trouble,
        };
        let Some(id) = shared.id_at(&post) else { return };
        shared.note(&id, kind, Some(&trouble));
        // Try again soon at first, then once a minute. Being asked for something new is a good reason to try now.
        patience = (patience + 1).min(6);
        let mut changes = shared.changes();
        let before = shared.look(&post);
        let wait = sleep(Duration::from_secs([2, 5, 10, 20, 40, 60][patience - 1]));
        tokio::pin!(wait);
        loop {
            tokio::select! {
                () = &mut wait => break,
                _ = changes.changed() => {
                    let now = shared.look(&post);
                    if now.is_none_or(|now| !now.live) && now != before {
                        break;
                    }
                }
            }
        }
    }
}

/// Runs until something goes wrong, or until the light is taken out of the home.
async fn keep_showing(shared: &Shared, post: &Post, driver: &mut Driver, shown: &mut Option<Want>) -> Result<(), Trouble> {
    let dropped = || Trouble::here("The connection dropped.");
    let mut changes = shared.changes();

    // Lights that can tell start from how they really look, unless there's something new to show.
    let mut heard = driver.hear().await?;
    if let (Some(heard), Some(id)) = (heard, shared.id_at(post)) && shared.look(post) == *shown && !shared.home(|home, _| home.follows(&id)) {
        shared.change(|home, _| home.overhear(&id, heard.on, heard.shade));
    }
    // From here on it counts as connected, and a new one starts blinking.
    if let Some(id) = shared.id_at(post) {
        shared.note(&id, post.reach.kind, None);
    }
    if driver.keeps_its_look() {
        while shared.look(post).is_some_and(|now| !now.live && Some(now) == *shown) {
            tokio::select! {
                _ = changes.changed() => {}
                () = driver.gone() => return Err(dropped()),
            }
        }
    }
    while let Some(want) = shared.look(post) {
        driver.show(&want).await?;
        *shown = Some(want);
        if want.live {
            heard = None;
            tokio::select! {
                () = sleep(driver.pause()) => {}
                () = driver.gone() => return Err(dropped()),
            }
            continue;
        }
        // Something may have changed while this was being sent.
        while shared.look(post) == Some(want) {
            tokio::select! {
                _ = changes.changed() => if shared.look(post) != Some(want) { heard = None; },
                () = driver.gone() => return Err(dropped()),
                // Nothing to do, so listen for changes made elsewhere: a wall switch, a voice, another app.
                // The first time is sooner, to hear how our own change came out.
                () = sleep(Duration::from_millis(if heard.is_none() { 1500 } else { 5000 })) => {
                    let now = driver.hear().await?;
                    if let (Some(before), Some(now), Some(id)) = (heard, now, shared.id_at(post)) && differs(&before, &now) && shared.look(post) == Some(want) {
                        shared.change(|home, _| home.overhear(&id, now.on, now.shade));
                        driver.forget();
                    }
                    heard = now;
                }
            }
        }
    }
    Ok(())
}

fn differs(a: &Heard, b: &Heard) -> bool {
    let colors = a.shade.rgb.iter().zip(b.shade.rgb).any(|(a, b)| (a - b).abs() > 6.0);
    a.on != b.on || (b.on && (colors || (a.shade.level - b.shade.level).abs() > 0.02))
}

/// Give every light someone to tend it. They leave by themselves when their light is taken out.
pub async fn tend_all(shared: Arc<Shared>) {
    let mut tended: HashMap<Post, JoinHandle<()>> = HashMap::new();
    let mut changes = shared.changes();
    while !shared.closing() {
        tended.retain(|_, task| !task.is_finished());
        for post in shared.home(|home, _| home.profile.lights.iter().map(Post::of).collect::<Vec<_>>()) {
            tended.entry(post.clone()).or_insert_with(|| tokio::spawn(tend(shared.clone(), post)));
        }
        let _ = changes.changed().await;
    }
    // Hang up on everyone, so phone apps can have the lights while Groove is away.
    for (_, task) in tended {
        let _ = tokio::time::timeout(Duration::from_secs(4), task).await;
    }
}

/// Look around for lights that aren't part of the home yet.
pub async fn look_around(shared: Arc<Shared>) {
    let add = |found: Vec<crate::home::Found>| {
        shared.change(|home, _| {
            for one in found {
                let same = |reach: &Reach| reach.kind == one.reach.kind && reach.address.eq_ignore_ascii_case(&one.reach.address);
                if home.profile.lights.iter().any(|light| same(&light.reach)) {
                    continue;
                }
                match home.nearby.iter_mut().find(|other| same(&other.reach)) {
                    Some(before) => *before = one,
                    None => home.nearby.push(one),
                }
            }
        });
    };
    let bluetooth = async {
        let heard = |lights: Vec<bluetooth::Near>| {
            add(lights.into_iter().map(|light| {
                let strength = match light.signal.unwrap_or(-100) { -65.. => "strong signal", -80.. => "good signal", _ => "weak signal" };
                let name = light.name.trim().to_string();
                let friendly = if name.to_uppercase().starts_with("MELK") { "LED light" } else { "LED strip" };
                crate::home::Found { name: friendly.into(), says: format!("{name}, {strength}"), reach: Reach { kind: Kind::Bluetooth, model: name, address: light.address } }
            }).collect());
        };
        // Nothing can be found without it, so whatever went wrong is worth knowing.
        let result = shared.radio.look(Duration::from_secs(12), heard).await;
        shared.trouble(Kind::Bluetooth, result.err().map(|trouble| Trouble::everywhere(trouble.says)));
    };
    let wifi = async { add(lifx::look().await) };
    let wled = async { add(wled::look().await) };
    let hass = async {
        if hass::link().is_some() {
            match hass::look().await {
                Ok(found) => {
                    add(found);
                    shared.trouble(Kind::HomeAssistant, None);
                }
                Err(trouble) => shared.trouble(Kind::HomeAssistant, Some(trouble)),
            }
        }
    };
    let pretend = async {
        if std::env::var("GROOVE_PRETEND").is_ok_and(|value| !value.is_empty()) {
            add((1..=3).map(|n| crate::home::Found { name: format!("Pretend light {n}"), says: "Only here to try things out".into(), reach: Reach { kind: Kind::Pretend, model: String::new(), address: format!("pretend:{n}") } }).collect());
        }
    };
    tokio::join!(bluetooth, wifi, wled, hass, pretend);
    shared.change(|home, _| home.looking = false);
}

impl Shared {
    fn id_at(&self, post: &Post) -> Option<String> {
        if self.closing() {
            return None;
        }
        self.home(|home, _| home.profile.lights.iter().find(|light| &Post::of(light) == post).map(|light| light.id.clone()))
    }

    /// What the light someone is tending should look like. Nothing if it's no longer theirs.
    fn look(&self, post: &Post) -> Option<Want> {
        let id = self.id_at(post)?;
        Some(self.home(|home, now| home.look(&id, now)))
    }

    /// Remember how the connection to a light is going, and say so in the log when that changes.
    fn note(&self, id: &str, kind: Kind, trouble: Option<&Trouble>) {
        let link = Link { ok: trouble.is_none(), note: trouble.map_or(String::new(), |trouble| trouble.says.clone()) };
        let before = self.home(|home, _| home.link(id).cloned());
        if before.as_ref() == Some(&link) {
            return;
        }
        let name = self.home(|home, _| home.light(id).map_or(id.to_string(), |light| light.name.clone()));
        println!("{name}: {}", trouble.map_or("connected", |trouble| trouble.says.as_str()));
        self.change(|home, now| home.set_link(id, link, now));
        if trouble.is_none_or(|trouble| trouble.everywhere) {
            self.trouble(kind, trouble.cloned());
        }
    }

    fn trouble(&self, kind: Kind, trouble: Option<Trouble>) {
        let says = trouble.filter(|trouble| trouble.everywhere).map(|trouble| trouble.says);
        if self.home(|home, _| home.trouble.get(kind.word()).cloned()) != says {
            self.change(|home, _| match says {
                Some(says) => { home.trouble.insert(kind.word(), says); }
                None => { home.trouble.remove(kind.word()); }
            });
        }
    }
}
