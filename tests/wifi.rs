//! The real server, with a pretend LIFX bulb, WLED strip and Home Assistant on this machine.

mod help;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use help::{Groove, eventually};
use serde_json::{Value, json};
use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/* ---------- LIFX ---------- */

#[derive(Default)]
struct Bulb {
    power: u16,
    hsbk: [u16; 4],
    colors: usize,
    /// Lose the next few packets, because Wi-Fi does.
    deaf: usize,
}

const SERIAL: [u8; 6] = [0xd0, 0x73, 0xd5, 1, 2, 3];

fn bulb() -> Arc<Mutex<Bulb>> {
    let bulb = Arc::new(Mutex::new(Bulb { power: 65535, hsbk: [0, 0, 32768, 2700], ..Bulb::default() }));
    let mine = bulb.clone();
    let socket = UdpSocket::bind("0.0.0.0:56700").expect("port 56700 is taken");
    std::thread::spawn(move || {
        let mut packet = [0; 300];
        while let Ok((length, from)) = socket.recv_from(&mut packet) {
            let packet = &packet[..length];
            let kind = u16::from_le_bytes([packet[32], packet[33]]);
            let to_me = packet[8..14] == SERIAL || packet[8..14] == [0; 6];
            let mut bulb = mine.lock().unwrap();
            if !to_me || length < 36 {
                continue;
            }
            if bulb.deaf > 0 {
                bulb.deaf -= 1;
                continue;
            }
            let number = |at: usize| u16::from_le_bytes([packet[36 + at], packet[37 + at]]);
            let answer = |kind: u16, body: &[u8]| {
                let mut out = packet[..36].to_vec();
                out[..2].copy_from_slice(&(36 + body.len() as u16).to_le_bytes());
                out[8..14].copy_from_slice(&SERIAL);
                out[32..34].copy_from_slice(&kind.to_le_bytes());
                out.extend(body);
                socket.send_to(&out, from).unwrap();
            };
            match kind {
                2 => answer(3, &[1, 0x7c, 0xdd, 0, 0]),
                101 => {
                    let mut body: Vec<u8> = bulb.hsbk.iter().flat_map(|n| n.to_le_bytes()).collect();
                    body.extend([0, 0]);
                    body.extend(bulb.power.to_le_bytes());
                    body.extend(b"Floor lamp");
                    body.resize(52, 0);
                    answer(107, &body);
                }
                102 => {
                    bulb.hsbk = std::array::from_fn(|i| number(1 + i * 2));
                    bulb.colors += 1;
                }
                117 => bulb.power = number(0),
                other => panic!("nobody taught it to ask {other}"),
            }
            if packet[22] & 2 != 0 {
                answer(45, &[]);
            }
        }
    });
    bulb
}

#[test]
fn a_lifx_bulb() {
    let bulb = bulb();
    let groove = Groove::start("lifx", &[], &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere")]);
    groove.post("/api/look", json!({}));
    let nearby = || groove.get("/api/home")["live"]["nearby"].as_array().unwrap().iter().find(|one| one["kind"] == "LIFX").cloned();
    eventually("the bulb to be found", || nearby().is_some());
    let found = nearby().unwrap();
    assert_eq!((found["name"].as_str(), found["address"].as_str()), (Some("Floor lamp"), Some("D0:73:D5:01:02:03")));

    groove.post("/api/lights", json!({ "name": "Floor lamp", "reach": "LIFX D0:73:D5:01:02:03" }));
    eventually("it to connect", || groove.light("floor-lamp")["ok"] == true);
    // It keeps looking the way it did.
    eventually("the blinking to end", || {
        let bulb = bulb.lock().unwrap();
        bulb.hsbk == [0, 0, 32768, 2700] && bulb.colors > 3
    });
    assert_eq!(groove.light("floor-lamp")["level"], 50.0);

    bulb.lock().unwrap().deaf = 2;
    groove.ask(json!({ "in": "floor lamp", "color": "blue 25%" }));
    eventually("blue, even with two packets lost", || bulb.lock().unwrap().hsbk == [40539, 53456, 16384, 3500]);
    groove.ask(json!({ "in": "floor lamp", "on": false }));
    eventually("off", || bulb.lock().unwrap().power == 0);

    // Someone uses the LIFX app a little later.
    std::thread::sleep(Duration::from_secs(2));
    {
        let mut bulb = bulb.lock().unwrap();
        (bulb.power, bulb.hsbk) = (65535, [21845, 65535, 65535, 3500]);
    }
    eventually("the app's change to show up", || {
        let light = groove.light("floor-lamp");
        light["on"] == true && light["color"] == "#00ff00" && light["level"] == 100.0
    });
    assert_eq!(bulb.lock().unwrap().hsbk, [21845, 65535, 65535, 3500], "Groove didn't fight back");

    // A fade is many small steps.
    let before = bulb.lock().unwrap().colors;
    groove.ask(json!({ "in": "floor lamp", "color": "red", "fade": "1s" }));
    std::thread::sleep(Duration::from_millis(1400));
    let steps = bulb.lock().unwrap().colors - before;
    assert!((6..14).contains(&steps), "{steps} steps");
    eventually("red at the end", || bulb.lock().unwrap().hsbk[2] == 65535 && bulb.lock().unwrap().hsbk[0] < 1200);

    // One on another network goes by its address there.
    groove.delete("/api/lights/floor-lamp");
    groove.write("/api/files/profiles/home", "Far lamp = LIFX 127.0.0.1\n");
    eventually("it to be found by address", || groove.light("far-lamp")["ok"] == true);
    groove.ask(json!({ "in": "far lamp", "color": "2700K 50%" }));
    eventually("a warm white", || bulb.lock().unwrap().hsbk == [0, 0, 32768, 2700]);
}

/* ---------- WLED and Home Assistant ---------- */

#[derive(Default)]
struct Machine {
    state: Mutex<Value>,
    calls: Mutex<Vec<(Instant, Value)>>,
}

type Pretend = Arc<Machine>;

/// Starts a small web server on the side and gives back its address.
fn serve(routes: Router) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async { axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), routes).await.unwrap() });
    });
    address
}

#[test]
fn a_wled_strip() {
    let strip = Pretend::default();
    *strip.state.lock().unwrap() = json!({ "on": true, "bri": 128, "seg": [{ "col": [[255, 0, 0]] }] });
    let realtime = UdpSocket::bind("127.0.0.1:21324").unwrap();
    let address = serve(Router::new()
        .route("/json/info", get(|| async { Json(json!({ "name": "Desk strip", "leds": { "count": 60 } })) }))
        .route("/json/state", get(|State(strip): State<Pretend>| async move { Json(strip.state.lock().unwrap().clone()) }).post(|State(strip): State<Pretend>, Json(new): Json<Value>| async move {
            let mut state = strip.state.lock().unwrap();
            (state["on"], state["bri"]) = (new["on"].clone(), new["bri"].clone());
            if !new["seg"].is_null() {
                state["seg"] = json!([{ "col": new["seg"]["col"] }]);
            }
            strip.calls.lock().unwrap().push((Instant::now(), new));
            Json(json!({ "success": true }))
        }))
        .with_state(strip.clone()));
    let files = [("home.profile", format!("Desk = WLED {address}\n")), ("rooms/office.room", "room Office\ndesk at 50 --> Desk\n".into()), ("grooves/tide.groove", include_str!("../starter/grooves/tide.groove").into())];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    let groove = Groove::start("wled", &files, &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere")]);
    eventually("it to connect", || groove.light("desk")["ok"] == true && groove.light("desk")["color"] == "#ff0000");
    assert_eq!(groove.light("desk")["level"], 50.0);
    groove.ask(json!({ "in": "desk", "color": "teal", "bright": 40 }));
    eventually("teal", || *strip.state.lock().unwrap() == json!({ "on": true, "bri": 102, "seg": [{ "col": [[18, 196, 189]] }] }));

    let before = strip.calls.lock().unwrap().len();
    groove.ask(json!({ "in": "office", "play": "tide" }));
    realtime.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut packet = [0; 1500];
    let started = Instant::now();
    let mut frames = 0;
    while started.elapsed() < Duration::from_secs(1) {
        let length = realtime.recv(&mut packet).unwrap();
        assert_eq!((length, &packet[..4]), (4 + 60 * 3, &[4, 2, 0, 0][..]));
        frames += 1;
    }
    assert!((12..30).contains(&frames), "{frames} frames in a second");
    assert!(strip.calls.lock().unwrap().len() <= before + 1, "colors don't go through the slow door");
    groove.ask(json!({ "in": "office", "stop": true }));
    eventually("its own color again", || strip.calls.lock().unwrap().last().unwrap().1["seg"]["col"] == json!([[18, 196, 189]]));
}

#[test]
fn lights_from_home_assistant() {
    let house = Pretend::default();
    *house.state.lock().unwrap() = json!({ "entity_id": "light.hall", "state": "off", "attributes": { "friendly_name": "Hall", "supported_color_modes": ["hs"] } });
    let service = |what: &'static str| move |State(house): State<Pretend>, Json(new): Json<Value>| async move {
        let mut state = house.state.lock().unwrap();
        state["state"] = json!(what);
        if !new["rgb_color"].is_null() {
            state["attributes"]["rgb_color"] = new["rgb_color"].clone();
            state["attributes"]["brightness"] = json!((new["brightness_pct"].as_f64().unwrap() * 2.55).round());
        }
        house.calls.lock().unwrap().push((Instant::now(), new));
        Json(json!([]))
    };
    let address = serve(Router::new()
        .route("/api/config", get(|| async { Json(json!({ "latitude": 41.8781, "longitude": -87.6298 })) }))
        .route("/api/states", get(|State(house): State<Pretend>| async move { Json(json!([house.state.lock().unwrap().clone(), { "entity_id": "switch.fan", "state": "on", "attributes": {} }, { "entity_id": "light.bedroom_groove", "state": "on", "attributes": { "groove": true } }])) }))
        .route("/api/states/light.hall", get(|State(house): State<Pretend>| async move { Json(house.state.lock().unwrap().clone()) }))
        .route("/api/services/light/turn_on", post(service("on")))
        .route("/api/services/light/turn_off", post(service("off")))
        .with_state(house.clone()));
    let url = format!("http://{address}/");
    let groove = Groove::start("hass", &[], &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere"), ("HA_URL", &url), ("HA_TOKEN", "secret")]);
    // It knows where the house is, which the schedule needs for sunset.
    eventually("the place to be written down", || groove.file("home.profile").contains("place = 41.88, -87.63"));
    groove.post("/api/look", json!({}));
    let from_house = || groove.get("/api/home")["live"]["nearby"].as_array().unwrap().iter().filter(|one| one["kind"] == "Home Assistant").cloned().collect::<Vec<_>>();
    eventually("its light to be found", || from_house().len() == 1);
    assert_eq!(from_house()[0]["name"], "Hall");
    groove.post("/api/lights", json!({ "name": "Hall", "reach": "Home Assistant light.hall" }));
    eventually("it to connect", || groove.light("hall")["ok"] == true);
    eventually("the blinking to end, and the light to be off like before", || house.calls.lock().unwrap().len() > 2 && house.state.lock().unwrap()["state"] == "off" && groove.light("hall")["on"] == false);
    groove.ask(json!({ "in": "hall", "color": "orange 60%" }));
    eventually("orange", || house.calls.lock().unwrap().last().unwrap().1 == json!({ "entity_id": "light.hall", "rgb_color": [255, 122, 26], "brightness_pct": 60, "transition": 0.3 }));
}
