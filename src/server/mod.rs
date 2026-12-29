//! `groove serve`: the web app, the API behind it, and everyone who looks after the lights.

mod api;
mod mqtt;
pub mod schedule;
mod sun;

use crate::home::Home;
use crate::lights::{self, bluetooth::Radio};
use crate::store::Store;
use jiff::Zoned;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// What everyone on the server shares.
pub struct Shared {
    home: Mutex<Home>,
    /// Counts up at every change, which wakes whoever is waiting for one.
    changes: watch::Sender<u64>,
    unsaved: AtomicBool,
    closing: AtomicBool,
    pub radio: Radio,
}

impl Shared {
    pub fn new(home: Home) -> Shared {
        Shared { home: Mutex::new(home), changes: watch::Sender::new(0), unsaved: AtomicBool::new(false), closing: AtomicBool::new(false), radio: Radio::default() }
    }

    /// Look at the home.
    pub fn home<T>(&self, see: impl FnOnce(&mut Home, Instant) -> T) -> T {
        see(&mut self.home.lock().unwrap_or_else(PoisonError::into_inner), Instant::now())
    }

    /// Change something, and let everyone know.
    pub fn change<T>(&self, change: impl FnOnce(&mut Home, Instant) -> T) -> T {
        let result = self.home(change);
        self.unsaved.store(true, Ordering::Relaxed);
        self.changes.send_modify(|count| *count += 1);
        result
    }

    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    pub fn closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    fn save(&self) {
        if self.unsaved.swap(false, Ordering::Relaxed) {
            self.home(|home, now| home.save(now));
        }
    }
}

/// Where the files live: `GROOVE_HOME`, or a folder in yours.
pub fn folder() -> PathBuf {
    std::env::var("GROOVE_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or(".".into())).join(".groove"))
}

pub fn port() -> u16 {
    std::env::var("GROOVE_PORT").ok().and_then(|port| port.parse().ok()).unwrap_or(1970)
}

pub fn run() -> Result<(), String> {
    let folder = folder();
    let store = Store::open(&folder).map_err(|problem| format!("Groove can’t use its folder, {}: {problem}", folder.display()))?;
    let shared = Arc::new(Shared::new(Home::open(store, Instant::now())));
    tokio::runtime::Runtime::new().map_err(|problem| problem.to_string())?.block_on(serve(shared, folder))
}

async fn serve(shared: Arc<Shared>, folder: PathBuf) -> Result<(), String> {
    let address = format!("{}:{}", std::env::var("GROOVE_LISTEN").unwrap_or("0.0.0.0".into()), port());
    let listener = tokio::net::TcpListener::bind(&address).await.map_err(|problem| format!("Groove can’t open port {}: {problem}. Set GROOVE_PORT to use another.", port()))?;
    println!("Groove is on at http://localhost:{}, with its files in {}", port(), folder.display());

    let tending = tokio::spawn(lights::tend_all(shared.clone()));
    let keeping = tokio::spawn(keep_house(shared.clone()));
    let linking = mqtt::wanted().then(|| tokio::spawn(mqtt::link(shared.clone())));
    let stop = {
        let shared = shared.clone();
        async move {
            wait_for_the_end().await;
            println!("Closing up");
            shared.closing.store(true, Ordering::Relaxed);
            shared.changes.send_modify(|count| *count += 1);
        }
    };
    let served = axum::serve(listener, api::routes(shared.clone())).with_graceful_shutdown(stop).await;
    let _ = tending.await;
    if let Some(linking) = linking {
        let _ = tokio::time::timeout(Duration::from_secs(2), linking).await;
    }
    keeping.abort();
    shared.unsaved.store(true, Ordering::Relaxed);
    shared.save();
    served.map_err(|problem| problem.to_string())
}

async fn wait_for_the_end() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut terminate) => tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        },
        Err(_) => drop(tokio::signal::ctrl_c().await),
    }
}

/// The small things that need doing all the time: the schedule, timers, edited files and saving.
async fn keep_house(shared: Arc<Shared>) {
    let mut last = Zoned::now();
    // Home Assistant knows where the house is, if there's a link and nobody wrote it down.
    if shared.home(|home, _| home.profile.place.is_none()) && let Some((latitude, longitude)) = lights::hass::place().await {
        let round = |n: f64| (n * 100.0).round() / 100.0;
        let _ = shared.change(|home, now| home.change_home(|text| crate::lang::profile::set_place(text, round(latitude), round(longitude)), now));
    }
    let mut beat = 0_u64;
    loop {
        beat += 1;
        tokio::time::sleep(Duration::from_millis(250)).await;
        if shared.home(|home, now| home.tick(now)) {
            shared.change(|_, _| ());
        }
        if !beat.is_multiple_of(4) {
            continue;
        }
        if shared.home(|home, _| home.store.refresh()) {
            shared.change(|home, now| home.reload(now));
        }
        let now = Zoned::now();
        // After a long gap, such as a laptop waking up, old plans stay in the past.
        let from = if now.duration_since(&last).as_secs() > 300 { now.clone() } else { last };
        let due = shared.home(|home, _| schedule::due(&home.profile, &from, &now).into_iter().cloned().collect::<Vec<_>>());
        for event in due {
            match shared.change(|home, now| home.ask(&schedule::ask(&event), now)) {
                Ok(done) => println!("On schedule: {} in {}", event.what, done.place),
                Err(oops) => println!("On schedule, but: {} {}", oops.message, oops.hint),
            }
        }
        last = now;
        shared.save();
    }
}
