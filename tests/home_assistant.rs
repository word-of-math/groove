//! The link to Home Assistant, over a real MQTT broker. Skipped where mosquitto isn't installed.

mod help;

use help::{Groove, eventually};
use rumqttc::{Client, Event, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Broker {
    port: u16,
    program: Child,
}

impl Broker {
    fn start() -> Option<Broker> {
        let port = std::net::TcpListener::bind("127.0.0.1:0").ok()?.local_addr().ok()?.port();
        Broker::on(port)
    }

    fn on(port: u16) -> Option<Broker> {
        let settings = std::env::temp_dir().join(format!("groove-mosquitto-{port}.conf"));
        std::fs::write(&settings, format!("listener {port} 127.0.0.1\nallow_anonymous true\n")).ok()?;
        let program = Command::new("mosquitto").arg("-c").arg(&settings).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Some(Broker { port, program })
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

/// Listens to everything, like Home Assistant would.
struct House {
    client: Client,
    heard: Arc<Mutex<HashMap<String, String>>>,
}

impl House {
    fn new(port: u16) -> House {
        let mut options = MqttOptions::new("house", "127.0.0.1", port);
        options.set_max_packet_size(256 * 1024, 256 * 1024);
        let (client, mut connection) = Client::new(options, 50);
        client.subscribe("#", QoS::AtLeastOnce).unwrap();
        let heard = Arc::new(Mutex::new(HashMap::new()));
        let mine = heard.clone();
        std::thread::spawn(move || {
            for event in connection.iter() {
                match event {
                    Ok(Event::Incoming(Packet::Publish(message))) => {
                        mine.lock().unwrap().insert(message.topic.clone(), String::from_utf8_lossy(&message.payload).to_string());
                    }
                    Err(_) => return,
                    _ => {}
                }
            }
        });
        House { client, heard }
    }

    fn text(&self, topic: &str) -> String {
        self.heard.lock().unwrap().get(topic).cloned().unwrap_or_default()
    }

    fn json(&self, topic: &str) -> Value {
        serde_json::from_str(&self.text(topic)).unwrap_or_default()
    }

    fn say(&self, topic: &str, what: Value) {
        self.client.publish(topic, QoS::AtLeastOnce, false, what.to_string()).unwrap();
    }
}

#[test]
fn lights_and_rooms_show_up_and_listen() {
    let Some(broker) = Broker::start() else {
        println!("mosquitto isn't here, so this isn't tested");
        return;
    };
    let house = House::new(broker.port);
    let files = [
        ("home.profile", "profile Home\nHeadboard = Pretend a:1\nLeft nightstand = Pretend a:2\n"),
        ("rooms/bedroom.room", "room Bedroom\nbed at 50 --> Headboard\nnightstand at 24 --> left\n"),
        ("grooves/tide.groove", include_str!("../starter/grooves/tide.groove")),
        ("grooves/campfire.groove", include_str!("../starter/grooves/campfire.groove")),
    ];
    let address = format!("127.0.0.1:{}", broker.port);
    let groove = Groove::start("mqtt", &files, &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere"), ("MQTT_HOST", &address)]);
    eventually("everything to be announced", || house.text("groove/status") == "online" && !house.text("groove/light/headboard").is_empty() && !house.text("groove/room/bedroom").is_empty());
    let light = house.json("homeassistant/light/groove_light_headboard/config");
    assert_eq!((light["schema"].as_str(), light["command_topic"].as_str(), light["device"]["name"].as_str(), light["device"]["suggested_area"].as_str()), (Some("json"), Some("groove/light/headboard/set"), Some("Headboard"), Some("Bedroom")));
    let room = house.json("homeassistant/light/groove_room_bedroom/config");
    assert_eq!((room["device"]["name"].as_str(), &room["effect_list"]), (Some("Bedroom groove"), &json!(["No groove", "Campfire", "Tide"])));
    eventually("the light to be there", || house.text("groove/light/headboard/there") == "online");
    assert_eq!(house.json("groove/light/headboard"), json!({ "state": "ON", "brightness": 80.0, "color_mode": "rgb", "color": { "r": 255, "g": 176, "b": 31 } }));

    // An automation starts a groove, dims it, and picks a color for one light.
    house.say("groove/room/bedroom/set", json!({ "state": "ON", "effect": "Tide", "brightness": 50 }));
    eventually("Tide at 50%", || { let room = groove.get("/api/home")["live"]["rooms"][0].clone(); room["groove"] == "tide" && room["volume"] == 50.0 });
    eventually("it to be told back", || house.json("groove/room/bedroom")["effect"] == "Tide");
    house.say("groove/light/headboard/set", json!({ "state": "ON", "color": { "r": 0, "g": 0, "b": 255 }, "transition": 0.5 }));
    eventually("blue", || groove.light("headboard")["color"] == "#0000ff" && groove.light("headboard")["byHand"] == true);
    house.say("groove/room/bedroom/set", json!({ "state": "ON", "effect": "No groove" }));
    eventually("the end of Tide", || groove.get("/api/home")["live"]["rooms"][0]["groove"].is_null());
    house.say("groove/light/headboard/set", json!({ "state": "OFF" }));
    eventually("off", || house.json("groove/light/headboard")["state"] == "OFF" && groove.light("headboard")["on"] == false);

    // New grooves show up as effects, and lights that are taken out disappear.
    groove.write("/api/files/grooves/rain", "groove Rain\na | blue . |\na --> everything\n");
    eventually("Rain among the effects", || house.text("homeassistant/light/groove_room_bedroom/config").contains("Rain"));
    groove.delete("/api/lights/headboard");
    eventually("the headboard to be gone", || house.text("homeassistant/light/groove_light_headboard/config").is_empty() && house.text("groove/light/headboard").is_empty());
    assert_eq!(groove.get("/api/home")["live"]["mqtt"], "linked");

    // The broker restarts, and everything is told again.
    let port = broker.port;
    drop(broker);
    eventually("it to notice", || groove.get("/api/home")["live"]["mqtt"] == "away");
    let _broker = Broker::on(port).unwrap();
    let house = House::new(port);
    eventually("everything again", || house.text("groove/status") == "online" && !house.text("homeassistant/light/groove_room_bedroom/config").is_empty());
    groove.stop();
    eventually("a goodbye", || house.text("groove/status") == "offline");
}
