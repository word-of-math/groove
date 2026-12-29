//! Everything the web app and the command line can ask for. The read-me lists the useful ones.

use super::{Shared, schedule};
use crate::home::{Ask, Oops, oops};
use crate::lang::profile::{self, Reach};
use crate::lights;
use crate::store::{Folder, is_name};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures_util::stream;
use jiff::Zoned;
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

type Home = State<Arc<Shared>>;

impl IntoResponse for Oops {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(self)).into_response()
    }
}

pub fn routes(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/api/home", get(home))
        .route("/api/events", get(events))
        .route("/api/ask", post(ask))
        .route("/api/keep", post(keep))
        .route("/api/grooves", post(new_groove))
        .route("/api/files/{folder}/{id}", get(read_file).put(write_file).delete(remove_file))
        .route("/api/files/{folder}/{id}/tidy", post(tidy))
        .route("/api/look", post(look))
        .route("/api/lights", post(add_light))
        .route("/api/lights/{id}", put(rename_light).delete(remove_light))
        .route("/api/schedule", post(add_event).put(switch_event).delete(remove_event))
        .route("/api/place", put(set_place))
        .fallback(page)
        .layer(middleware::from_fn(only_from_here))
        .with_state(shared)
}

/// Other websites don't get to change anything here, even in a browser that can reach this server.
async fn only_from_here(request: Request, next: Next) -> Response {
    let ours = {
        let named = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
        let from = named("origin").split_once("://").map_or("", |(_, host)| host);
        named("origin").is_empty() || from == named("host") || from == named("x-forwarded-host") || named("sec-fetch-site") == "same-origin"
    };
    if request.method() == Method::GET || ours {
        return next.run(request).await;
    }
    (StatusCode::FORBIDDEN, Json(json!({ "message": "Another website can’t change this.", "hint": "", "fix": null }))).into_response()
}

/* ---------- Looking ---------- */

fn everything(shared: &Shared, edition: Option<u64>) -> (Value, u64) {
    shared.home(|home, now| {
        let mut live = home.live(now);
        if let Value::Object(live) = &mut live {
            live.insert("schedule".into(), schedule::show(&home.profile, &Zoned::now()));
            live.insert("hass".into(), json!(lights::hass::link().is_some()));
        }
        let mut all = json!({ "live": live });
        if edition != Some(home.edition) && let Value::Object(all) = &mut all {
            all.insert("files".into(), home.files());
        }
        (all, home.edition)
    })
}

async fn home(State(shared): Home) -> Json<Value> {
    Json(everything(&shared, None).0)
}

/// Sends what's on right away, and again whenever it changes. Files only come along when they're new.
async fn events(State(shared): Home) -> impl IntoResponse {
    let changes = shared.changes();
    let stream = stream::unfold((shared, changes, None), |(shared, mut changes, edition)| async move {
        if edition.is_some() {
            changes.changed().await.ok()?;
            // A slider makes a lot of changes. A few times a second is plenty to follow it.
            tokio::time::sleep(Duration::from_millis(70)).await;
            changes.borrow_and_update();
        }
        if shared.closing() {
            return None;
        }
        let (all, edition) = everything(&shared, edition);
        let event = Event::default().json_data(all).unwrap_or_default();
        Some((Ok::<_, Infallible>(event), (shared, changes, Some(edition))))
    });
    let told = Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)));
    // The header asks a proxy in between, such as nginx, to pass things on right away.
    ([("x-accel-buffering", "no")], told)
}

/* ---------- Doing ---------- */

async fn ask(State(shared): Home, Json(ask): Json<Ask>) -> Result<Json<Value>, Oops> {
    let done = shared.change(|home, now| home.ask(&ask, now))?;
    let back = done.back.and_then(|at| jiff::Timestamp::from_millisecond(at).ok()).map(|at| schedule::clock_words(&at.to_zoned(jiff::tz::TimeZone::system())));
    let mut done = json!(done);
    done["back"] = json!(back);
    Ok(Json(done))
}

#[derive(Deserialize)]
struct Keep {
    name: String,
    #[serde(rename = "in")]
    place: Option<String>,
}

async fn keep(State(shared): Home, Json(keep): Json<Keep>) -> Result<Json<Value>, Oops> {
    let id = shared.change(|home, now| home.keep(&keep.name, keep.place.as_deref(), now))?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct NewGroove {
    #[serde(default)]
    name: String,
    template: Option<String>,
}

async fn new_groove(State(shared): Home, Json(new): Json<NewGroove>) -> Result<Json<Value>, Oops> {
    let id = shared.change(|home, now| home.new_groove(&new.name, new.template.as_deref(), now))?;
    Ok(Json(json!({ "id": id })))
}

/* ---------- Files ---------- */

fn named(folder: &str, id: &str) -> Result<Folder, Oops> {
    match Folder::find(folder).filter(|_| is_name(id)) {
        Some(folder) => Ok(folder),
        None => oops("There’s no such file.", "Names use letters, numbers and dashes."),
    }
}

async fn read_file(State(shared): Home, Path((folder, id)): Path<(String, String)>) -> Result<Response, Oops> {
    let kind = named(&folder, &id)?;
    match shared.home(|home, _| home.store.text(kind, &id).map(str::to_string)) {
        Some(text) => Ok(text.into_response()),
        None => Ok((StatusCode::NOT_FOUND, Json(json!({ "message": format!("There’s no {} called “{id}”.", kind.ending()), "hint": "", "fix": null }))).into_response()),
    }
}

async fn write_file(State(shared): Home, Path((folder, id)): Path<(String, String)>, text: String) -> Result<Json<Value>, Oops> {
    let kind = named(&folder, &id)?;
    if text.len() > 200_000 {
        return oops("That’s too long for a file here.", "");
    }
    shared.change(|home, now| home.write_file(kind, &id, &text, now))?;
    Ok(Json(json!({ "id": id })))
}

async fn remove_file(State(shared): Home, Path((folder, id)): Path<(String, String)>) -> Result<Json<Value>, Oops> {
    let kind = named(&folder, &id)?;
    if kind == Folder::Profiles && id == "home" {
        return oops("home.profile has to stay.", "It says which lights there are.");
    }
    shared.change(|home, now| home.remove_file(kind, &id, now))?;
    Ok(Json(json!({ "id": id })))
}

async fn tidy(State(shared): Home, Path((folder, id)): Path<(String, String)>) -> Result<Json<Value>, Oops> {
    let kind = named(&folder, &id)?;
    let id = shared.change(|home, now| home.tidy(kind, &id, now))?;
    Ok(Json(json!({ "id": id })))
}

/* ---------- Lights ---------- */

async fn look(State(shared): Home) -> Json<Value> {
    let already = shared.change(|home, _| std::mem::replace(&mut home.looking, true));
    if !already {
        shared.change(|home, _| home.nearby.clear());
        tokio::spawn(lights::look_around(shared.clone()));
    }
    Json(json!({ "looking": true }))
}

#[derive(Deserialize)]
struct NewLight {
    name: String,
    /// How to reach it, as written in a profile: `LIFX D0:73:D5:01:02:03`.
    reach: String,
}

async fn add_light(State(shared): Home, Json(new): Json<NewLight>) -> Result<Json<Value>, Oops> {
    let Some(reach) = Reach::read(&new.reach) else {
        return oops("I can’t tell how to reach that light.", "For example: LIFX D0:73:D5:01:02:03");
    };
    let id = shared.change(|home, now| home.add_light(&new.name, &reach, now))?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn rename_light(State(shared): Home, Path(id): Path<String>, Json(new): Json<Name>) -> Result<Json<Value>, Oops> {
    let id = shared.change(|home, now| if home.light(&id).is_none() { oops("That light is gone.", "") } else { home.rename_light(&id, &new.name, now) })?;
    Ok(Json(json!({ "id": id })))
}

async fn remove_light(State(shared): Home, Path(id): Path<String>) -> Result<Json<Value>, Oops> {
    shared.change(|home, now| home.remove_light(&id, now))?;
    Ok(Json(json!({ "id": id })))
}

/* ---------- The schedule ---------- */

#[derive(Deserialize)]
struct Line {
    text: String,
}

async fn add_event(State(shared): Home, Json(new): Json<Line>) -> Result<Json<Value>, Oops> {
    let read = profile::Profile::read(&new.text);
    if read.events.len() != 1 || new.text.contains('\n') {
        return oops("I can’t tell when this should happen.", "For example: 6:45 weekdays --> Sunrise --> bedroom");
    }
    shared.change(|home, now| {
        home.can_do(&read.events[0])?;
        home.change_home(|text| profile::add_event(text, &new.text), now)
    })?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct Switch {
    text: String,
    on: bool,
}

/// Lines go by their words. If they aren't there anymore, someone else was faster.
fn change_event(shared: &Shared, text: &str, change: impl Fn(&str) -> String) -> Result<Json<Value>, Oops> {
    shared.change(|home, now| {
        if !home.profile.events.iter().any(|event| event.text == text) {
            return oops("The schedule has changed in the meantime.", "Have another look and try again.");
        }
        home.change_home(change, now)
    })?;
    Ok(Json(json!({})))
}

async fn switch_event(State(shared): Home, Json(new): Json<Switch>) -> Result<Json<Value>, Oops> {
    change_event(&shared, &new.text, |text| profile::switch_line(text, &new.text, new.on))
}

async fn remove_event(State(shared): Home, Json(old): Json<Line>) -> Result<Json<Value>, Oops> {
    change_event(&shared, &old.text, |text| profile::remove_line(text, &old.text))
}

#[derive(Deserialize)]
struct Spot {
    latitude: f64,
    longitude: f64,
}

async fn set_place(State(shared): Home, Json(spot): Json<Spot>) -> Result<Json<Value>, Oops> {
    if spot.latitude.abs() > 90.0 || spot.longitude.abs() > 180.0 {
        return oops("That isn’t a place on Earth.", "Latitude first, then longitude: 41.9, -87.6");
    }
    shared.change(|home, now| home.change_home(|text| profile::set_place(text, spot.latitude, spot.longitude), now))?;
    Ok(Json(json!({})))
}

/* ---------- The web app itself ---------- */

macro_rules! pages {
    ($($path:literal $kind:literal),* $(,)?) => { &[$(($path, $kind, include_bytes!(concat!("../../web/", $path)))),*] };
}

const PAGES: &[(&str, &str, &[u8])] = pages![
    "index.html" "text/html; charset=utf-8",
    "app.css" "text/css; charset=utf-8",
    "app.webmanifest" "application/manifest+json",
    "icon.svg" "image/svg+xml",
    "icon-180.png" "image/png",
    "icon-512.png" "image/png",
    "fonts/onest.woff2" "font/woff2",
    "fonts/jetbrains-mono.woff2" "font/woff2",
    "vendor/preact.js" "text/javascript; charset=utf-8",
    "src/app.js" "text/javascript; charset=utf-8",
    "src/core.js" "text/javascript; charset=utf-8",
    "src/draw.js" "text/javascript; charset=utf-8",
    "src/edit.js" "text/javascript; charset=utf-8",
    "src/home.js" "text/javascript; charset=utf-8",
    "src/lights.js" "text/javascript; charset=utf-8",
    "src/parts.js" "text/javascript; charset=utf-8",
    "src/pieces.js" "text/javascript; charset=utf-8",
    "src/room.js" "text/javascript; charset=utf-8",
    "src/schedule.js" "text/javascript; charset=utf-8",
    "src/server.js" "text/javascript; charset=utf-8",
];

async fn page(method: Method, headers: HeaderMap, request: Request) -> Response {
    let path = request.uri().path().trim_start_matches('/');
    if method != Method::GET || path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, Json(json!({ "message": "There’s nothing here.", "hint": "", "fix": null }))).into_response();
    }
    // Every screen has its own address, and they're all the same page.
    let name = if path.contains('.') { path } else { "index.html" };
    let Some((_, kind, bytes)) = PAGES.iter().find(|(page, ..)| *page == name) else {
        return (StatusCode::NOT_FOUND, "There’s nothing here.").into_response();
    };
    // While working on the web app, GROOVE_WEB can point at its folder to skip rebuilding.
    let fresh = std::env::var("GROOVE_WEB").ok().and_then(|folder| std::fs::read(std::path::Path::new(&folder).join(name)).ok());
    let bytes = fresh.unwrap_or(bytes.to_vec());
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let tag = format!("\"{:x}\"", hash.finish());
    if headers.get(header::IF_NONE_MATCH).is_some_and(|known| known.as_bytes() == tag.as_bytes()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    ([(header::CONTENT_TYPE, *kind), (header::CACHE_CONTROL, "no-cache"), (header::ETAG, tag.as_str())], bytes).into_response()
}
