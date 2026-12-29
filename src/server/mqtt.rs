//! The link to Home Assistant. Set `MQTT_HOST` to use it, and `MQTT_USER` and `MQTT_PASSWORD` if
//! your broker asks for them.
//!
//! Every light and every room shows up there by itself. A room's grooves are its effects, so an
//! automation can say "turn on Bedroom groove with the effect Campfire".

use super::Shared;
use crate::home::Ask;
use rumqttc::{AsyncClient, Event, EventLoop, LastWill, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const STATUS: &str = "groove/status";
const ABOUT: &str = "groove/about";
const NOTHING: &str = "No groove";

fn set(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

pub fn wanted() -> bool {
    set("MQTT_HOST").is_some()
}

fn dial() -> Option<(AsyncClient, EventLoop)> {
    let host = set("MQTT_HOST")?;
    let host = host.trim_start_matches("mqtt://");
    let (host, port) = host.rsplit_once(':').and_then(|(host, port)| Some((host, port.parse().ok()?))).unwrap_or((host, 1883));
    let mut options = MqttOptions::new(format!("groove-{}", std::process::id()), host, port);
    options.set_keep_alive(Duration::from_secs(30)).set_last_will(LastWill::new(STATUS, "offline", QoS::AtLeastOnce, true));
    options.set_max_packet_size(256 * 1024, 256 * 1024);
    if let Some(user) = set("MQTT_USER") {
        options.set_credentials(user, set("MQTT_PASSWORD").unwrap_or_default());
    }
    Some(AsyncClient::new(options, 200))
}

/// Home Assistant only takes plain letters, numbers and dashes in these names.
fn plain(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_string() } else { format!("_{:x}", c as u32) }).collect()
}

/// Everything Home Assistant should know right now: a topic, and what it says.
fn everything(shared: &Shared) -> HashMap<String, String> {
    let live = shared.home(|home, now| home.live(now));
    let list = |name: &str| live[name].as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let grooves: Vec<String> = std::iter::once(NOTHING.to_string()).chain(shared.home(|home, _| home.titles())).collect();
    let mut say = HashMap::from([(ABOUT.to_string(), json!({ "groove": true }).to_string())]);
    let lamp = |id: &str, kind: &str, device: Value| {
        let topic = format!("groove/{kind}/{id}");
        json!({
            "schema": "json", "name": null, "unique_id": format!("groove_{kind}_{id}"), "object_id": format!("groove_{}", plain(id).replace('-', "_")),
            "state_topic": topic, "command_topic": format!("{topic}/set"), "json_attributes_topic": ABOUT,
            "brightness": true, "brightness_scale": 100, "supported_color_modes": ["rgb"], "flash": true, "transition": true,
            "availability_mode": "all", "device": device, "origin": { "name": "Groove", "sw_version": env!("CARGO_PKG_VERSION") },
        })
    };
    let state = |on: bool, level: &Value, color: &Value| {
        let [r, g, b] = crate::lang::color::read(color.as_str().unwrap_or("#ffffff")).map_or([255.0; 3], |shade| shade.rgb).map(|n| n.round() as u8);
        json!({ "state": if on { "ON" } else { "OFF" }, "brightness": level, "color_mode": "rgb", "color": { "r": r, "g": g, "b": b } })
    };
    for light in list("lights") {
        let id = text(&light["id"]);
        let place = list("rooms").into_iter().find(|room| room["id"] == light["room"]).map(|room| text(&room["name"]));
        let mut about = lamp(&id, "light", json!({ "identifiers": [format!("groove_light_{id}")], "name": light["name"], "manufacturer": "Groove", "model": format!("{} {}", text(&light["kind"]), text(&light["model"])).trim(), "suggested_area": place }));
        about["availability"] = json!([{ "topic": STATUS }, { "topic": format!("groove/light/{id}/there") }]);
        say.insert(format!("homeassistant/light/groove_light_{}/config", plain(&id)), about.to_string());
        say.insert(format!("groove/light/{id}/there"), if light["ok"] == true { "online" } else { "offline" }.into());
        say.insert(format!("groove/light/{id}"), state(light["on"] == true, &light["level"], &light["color"]).to_string());
    }
    for room in list("rooms") {
        let id = text(&room["id"]);
        let lights: Vec<Value> = list("lights").into_iter().filter(|light| light["room"] == room["id"]).collect();
        let Some(first) = lights.first() else { continue };
        let mut about = lamp(&id, "room", json!({ "identifiers": [format!("groove_room_{id}")], "name": format!("{} groove", text(&room["name"])), "manufacturer": "Groove", "model": "Room", "suggested_area": room["name"] }));
        about["availability"] = json!([{ "topic": STATUS }]);
        (about["effect"], about["effect_list"]) = (json!(true), json!(grooves));
        about["object_id"] = json!(format!("groove_room_{}", plain(&id).replace('-', "_")));
        say.insert(format!("homeassistant/light/groove_room_{}/config", plain(&id)), about.to_string());
        let mut now = state(lights.iter().any(|light| light["on"] == true), &room["volume"], &first["color"]);
        now["effect"] = if room["groove"].is_null() { json!(NOTHING) } else { room["title"].clone() };
        say.insert(format!("groove/room/{id}"), now.to_string());
    }
    say
}

/// What Home Assistant asks for, as something to ask the home for.
fn ask(topic: &str, payload: &Value) -> Option<Ask> {
    let mut parts = topic.split('/').skip(1);
    let (kind, id) = (parts.next()?, parts.next()?);
    let mut ask = Ask { place: Some(format!("{kind}:{id}")), fade: payload.get("transition").cloned(), bright: payload.get("brightness").cloned(), ..Ask::default() };
    if payload["state"] == "OFF" {
        return Some(Ask { on: Some(false), bright: None, ..ask });
    }
    let part = |name: &str| payload["color"][name].as_u64().map(|n| n.min(255));
    if let (Some(r), Some(g), Some(b)) = (part("r"), part("g"), part("b")) {
        ask.color = Some(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    match payload["effect"].as_str() {
        Some(NOTHING) => ask.stop = true,
        Some(groove) => ask.play = Some(groove.to_string()),
        None => {}
    }
    ask.blink = payload.get("flash").is_some();
    ask.on = (!ask.stop && !ask.blink).then_some(true);
    Some(ask)
}

pub async fn link(shared: Arc<Shared>) {
    let Some((client, mut events)) = dial() else { return };
    let saying = tokio::spawn(keep_saying(shared.clone(), client.clone()));
    let mut linked = None;
    while !shared.closing() {
        let news = tokio::time::timeout(Duration::from_secs(1), events.poll()).await;
        match news {
            Ok(Ok(Event::Incoming(Packet::ConnAck(_)))) => {
                println!("Home Assistant: linked");
                linked = Some(true);
                let _ = client.subscribe("groove/+/+/set", QoS::AtLeastOnce).await;
                let _ = client.publish(STATUS, QoS::AtLeastOnce, true, "online").await;
                shared.change(|home, _| home.mqtt = Some(true));
            }
            Ok(Ok(Event::Incoming(Packet::Publish(message)))) => {
                let payload: Value = serde_json::from_slice(&message.payload).unwrap_or_default();
                if let Some(ask) = ask(&message.topic, &payload) && let Err(oops) = shared.change(|home, now| home.ask(&ask, now)) {
                    println!("Home Assistant asked for something odd. {} {}", oops.message, oops.hint);
                }
            }
            Ok(Err(problem)) => {
                if linked != Some(false) {
                    println!("Home Assistant: the MQTT broker doesn't answer. {problem}");
                    linked = Some(false);
                    shared.change(|home, _| home.mqtt = Some(false));
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            _ => {}
        }
    }
    saying.abort();
    let _ = client.publish(STATUS, QoS::AtLeastOnce, true, "offline").await;
    for _ in 0..4 {
        let _ = tokio::time::timeout(Duration::from_millis(100), events.poll()).await;
    }
}

/// Tell Home Assistant about every change, and only once.
async fn keep_saying(shared: Arc<Shared>, client: AsyncClient) {
    let mut said: HashMap<String, String> = HashMap::new();
    let mut changes = shared.changes();
    let mut linked = false;
    loop {
        // Say it all again after the line was down.
        let now = shared.home(|home, _| home.mqtt == Some(true));
        if now && !linked {
            said.clear();
        }
        linked = now;
        if linked {
            let all = everything(&shared);
            // Something that's gone gets an empty message, which takes it out of Home Assistant too.
            for topic in said.keys().filter(|topic| !all.contains_key(*topic)) {
                let _ = client.publish(topic, QoS::AtLeastOnce, true, "").await;
            }
            for (topic, text) in all.iter().filter(|(topic, text)| said.get(*topic) != Some(*text)) {
                let _ = client.publish(topic, QoS::AtLeastOnce, true, text.as_str()).await;
            }
            said = all;
        }
        if changes.changed().await.is_err() {
            return;
        }
        // A slider changes a lot. Home Assistant writes everything down, so go easy on it.
        tokio::time::sleep(Duration::from_millis(300)).await;
        changes.borrow_and_update();
    }
}
