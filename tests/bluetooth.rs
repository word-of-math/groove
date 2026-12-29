//! The real server, talking to a pretend BlueZ with pretend lights that behave like the real ones:
//! a MELK ignores everything until it's greeted and goes dark when it is, a light that's taken
//! doesn't show up for anyone else, and messages that come too fast are noticed.

mod help;

use help::{Groove, eventually, within};
use serde_json::json;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::{Connection, ObjectServer, OwnedVariant, connection, fdo, interface};

#[derive(Default)]
struct Light {
    name: &'static str,
    address: &'static str,
    /// Whether it can be heard at all.
    there: bool,
    connected: bool,
    greeted: bool,
    on: bool,
    color: [u8; 3],
    level: u8,
    heard: Vec<(Instant, Vec<u8>)>,
    too_fast: usize,
    connections: usize,
}

type World = Arc<Mutex<Vec<Light>>>;

impl Light {
    fn path(&self) -> String {
        format!("/org/bluez/hci0/dev_{}", self.address.replace(':', "_"))
    }

    /// What the light does with a message, as far as we know.
    fn hear(&mut self, message: Vec<u8>) {
        let now = Instant::now();
        if self.heard.last().is_some_and(|(before, _)| now.duration_since(*before) < Duration::from_millis(90)) {
            self.too_fast += 1;
        }
        self.heard.push((now, message.clone()));
        if self.name.starts_with("MELK") {
            match message[..] {
                [0x7e, 0x07, 0x83] => self.greeted = true,
                [0x7e, 0x04, 0x04] => self.on = false,
                _ => {}
            }
            if !self.greeted {
                return;
            }
        }
        if message.len() != 9 || message[0] != 0x7e || message[8] != 0xef {
            return;
        }
        match message[2] {
            1 => self.level = message[3],
            4 => self.on = message[3] != 0,
            5 => self.color = [message[4], message[5], message[6]],
            other => panic!("nobody taught it to send {other}"),
        }
    }
}

struct Adapter(World);

#[interface(name = "org.bluez.Adapter1")]
impl Adapter {
    async fn set_discovery_filter(&self, filter: HashMap<String, OwnedVariant>) {
        assert!(filter.contains_key("Transport"));
    }

    async fn start_discovery(&self, #[zbus(object_server)] server: &ObjectServer) {
        let there: Vec<(usize, String)> = self.0.lock().unwrap().iter().enumerate().filter(|(_, light)| light.there && !light.connected).map(|(i, light)| (i, light.path())).collect();
        for (i, path) in there {
            let _ = server.at(path, Device(self.0.clone(), i)).await;
        }
    }

    async fn stop_discovery(&self) {}

    #[zbus(property)]
    async fn powered(&self) -> bool {
        true
    }
}

struct Device(World, usize);

impl Device {
    fn light<T>(&self, see: impl FnOnce(&mut Light) -> T) -> T {
        see(&mut self.0.lock().unwrap()[self.1])
    }
}

#[interface(name = "org.bluez.Device1")]
impl Device {
    async fn connect(&self, #[zbus(object_server)] server: &ObjectServer) -> fdo::Result<()> {
        tokio::time::sleep(Duration::from_millis(80)).await;
        let path = self.light(|light| {
            if !light.there {
                return None;
            }
            light.connected = true;
            light.connections += 1;
            light.greeted = false;
            Some(light.path())
        });
        let Some(path) = path else { return Err(fdo::Error::Failed("le-connection-abort-by-local".into())) };
        let _ = server.at(format!("{path}/service0001/char0002"), Characteristic(self.0.clone(), self.1, "0000fff4-0000-1000-8000-00805f9b34fb")).await;
        let _ = server.at(format!("{path}/service0001/char0004"), Characteristic(self.0.clone(), self.1, "0000fff3-0000-1000-8000-00805f9b34fb")).await;
        Ok(())
    }

    async fn disconnect(&self) {
        self.light(|light| light.connected = false);
    }

    #[zbus(property)]
    async fn name(&self) -> String {
        self.light(|light| light.name.to_string())
    }

    #[zbus(property)]
    async fn address(&self) -> String {
        self.light(|light| light.address.to_string())
    }

    #[zbus(property, name = "RSSI")]
    async fn rssi(&self) -> i16 {
        -60
    }

    #[zbus(property)]
    async fn connected(&self) -> bool {
        self.light(|light| light.connected)
    }

    #[zbus(property)]
    async fn services_resolved(&self) -> bool {
        self.light(|light| light.connected)
    }
}

struct Characteristic(World, usize, &'static str);

#[interface(name = "org.bluez.GattCharacteristic1")]
impl Characteristic {
    async fn write_value(&self, value: Vec<u8>, options: HashMap<String, OwnedVariant>) -> fdo::Result<()> {
        assert_eq!(self.2, "0000fff3-0000-1000-8000-00805f9b34fb", "that isn't where it listens");
        assert_eq!(<&str>::try_from(&options["type"]).unwrap(), "command");
        let mut lights = self.0.lock().unwrap();
        let light = &mut lights[self.1];
        if !light.connected {
            return Err(fdo::Error::Failed("Not connected".into()));
        }
        light.hear(value);
        Ok(())
    }

    #[zbus(property, name = "UUID")]
    async fn uuid(&self) -> String {
        self.2.into()
    }
}

/// A message bus of our own, with a pretend BlueZ on it.
struct Bluetooth {
    lights: World,
    address: String,
    bus: Child,
    runtime: tokio::runtime::Runtime,
    service: Option<Connection>,
}

impl Bluetooth {
    fn new(lights: Vec<Light>) -> Bluetooth {
        let mut bus = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(Stdio::piped()).spawn().expect("the tests need dbus-daemon");
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_string();
        let lights: World = Arc::new(Mutex::new(lights));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let service = runtime.block_on(async {
            connection::Builder::address(address.as_str())
                .name("org.bluez")
                .serve_at("/", fdo::ObjectManager)
                .serve_at("/org/bluez/hci0", Adapter(lights.clone()))
                .build()
                .await
                .unwrap()
        });
        Bluetooth { lights, address, bus, runtime, service: Some(service) }
    }

    fn see<T>(&self, i: usize, see: impl FnOnce(&mut Light) -> T) -> T {
        see(&mut self.lights.lock().unwrap()[i])
    }

    /// Pull the plug on a light.
    fn drop_light(&self, i: usize) {
        let path = self.see(i, |light| {
            (light.connected, light.there) = (false, false);
            light.path()
        });
        self.runtime.block_on(async {
            let server = self.service.as_ref().unwrap().object_server();
            let device = server.interface::<_, Device>(path.as_str()).await.unwrap();
            device.get().await.connected_changed(device.signal_emitter()).await.unwrap();
            let _ = server.remove::<Device, _>(path).await;
        });
    }
}

impl Drop for Bluetooth {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

fn bedroom() -> Vec<Light> {
    vec![
        Light { name: "MELK-OA10   5B", address: "BE:16:01:00:5B:7A", there: true, on: true, ..Light::default() },
        Light { name: "ELK-BLEDOM   ", address: "BE:16:80:00:12:34", there: true, on: true, ..Light::default() },
        Light { name: "ELK-BLEDOM   ", address: "BE:16:80:00:12:35", there: true, on: true, ..Light::default() },
    ]
}

const PROFILE: &str = "profile Home\nHeadboard = Bluetooth MELK-OA10 5B BE:16:01:00:5B:7A\nLeft nightstand = Bluetooth ELK-BLEDOM BE:16:80:00:12:34\nRight nightstand = Bluetooth ELK-BLEDOM BE:16:80:00:12:35\n";
const ROOM: &str = "room Bedroom\nbed at 50 --> Headboard\nnightstand at 24 --> left\nnightstand at 76 --> right\n";

#[test]
fn finds_adds_and_controls_lights() {
    let bluetooth = Bluetooth::new(bedroom());
    let groove = Groove::start("add", &[], &[("DBUS_SYSTEM_BUS_ADDRESS", &bluetooth.address)]);
    groove.post("/api/look", json!({}));
    eventually("three lights to be found", || groove.get("/api/home")["live"]["nearby"].as_array().unwrap().len() == 3);
    let found = groove.get("/api/home")["live"]["nearby"].clone();
    let headboard = found.as_array().unwrap().iter().find(|one| one["address"] == "BE:16:01:00:5B:7A").unwrap();
    assert_eq!((headboard["kind"].as_str(), headboard["says"].as_str()), (Some("Bluetooth"), Some("MELK-OA10   5B, strong signal")));

    let added = groove.post("/api/lights", json!({ "name": "Headboard", "reach": "Bluetooth MELK-OA10 5B BE:16:01:00:5B:7A" }));
    assert_eq!(added["id"], "headboard");
    assert!(groove.file("home.profile").contains("\nHeadboard = Bluetooth MELK-OA10 5B BE:16:01:00:5B:7A\n"));
    // It doesn't have to wait for the search to end.
    within(Duration::from_secs(5), "the headboard to connect", &mut || groove.light("headboard")["ok"] == true);
    // Greeted first, then it blinks to say which one it is, then it looks the way the app says it does.
    eventually("a blink", || bluetooth.see(0, |light| {
        let colors: Vec<&[u8]> = light.heard.iter().filter(|(_, message)| message.len() == 9 && message[2] == 5).map(|(_, message)| &message[4..7]).collect();
        colors.windows(3).any(|three| three == [&[255, 255, 255][..], &[0, 0, 0], &[255, 255, 255]])
    }));
    eventually("the first look", || bluetooth.see(0, |light| light.greeted && light.on && light.color == [255, 113, 2] && light.level == 80));
    bluetooth.see(0, |light| {
        assert_eq!(light.heard[0].1, [0x7e, 0x07, 0x83]);
        assert_eq!(light.heard[1].1, [0x7e, 0x04, 0x04]);
        assert!(light.heard[1].0.duration_since(light.heard[0].0) > Duration::from_millis(900), "it needs a moment");
    });

    groove.ask(json!({ "in": "headboard", "color": "red", "bright": 30 }));
    eventually("red at 30%", || bluetooth.see(0, |light| light.level == 30 && light.color == [255, 10, 6]));
    groove.ask(json!({ "in": "headboard", "on": false }));
    eventually("off", || bluetooth.see(0, |light| !light.on));
    assert_eq!(bluetooth.see(0, |light| light.too_fast), 0);

    // Taking it out hangs up, so the phone app can have it back.
    groove.delete("/api/lights/headboard");
    eventually("the line to close", || bluetooth.see(0, |light| !light.connected));
    assert!(!groove.file("home.profile").contains("Headboard"));
}

#[test]
fn plays_on_three_lights_and_survives_trouble() {
    let bluetooth = Bluetooth::new(bedroom());
    let settings = [("DBUS_SYSTEM_BUS_ADDRESS", bluetooth.address.as_str())];
    let groove = Groove::start("play", &[("home.profile", PROFILE), ("rooms/bedroom.room", ROOM), ("grooves/campfire.groove", include_str!("../starter/grooves/campfire.groove"))], &settings);
    let ok = |id: &str| groove.light(id)["ok"] == true;
    within(Duration::from_secs(60), "all three to connect", &mut || ok("headboard") && ok("left-nightstand") && ok("right-nightstand"));
    // The nightstands keep the look they had. Only the headboard had to be woken up.
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!((bluetooth.see(1, |light| light.heard.len()), bluetooth.see(2, |light| light.heard.len())), (0, 0));

    groove.ask(json!({ "in": "bedroom", "play": "campfire" }));
    std::thread::sleep(Duration::from_secs(4));
    for i in 0..3 {
        bluetooth.see(i, |light| {
            let colors: Vec<&Vec<u8>> = light.heard.iter().map(|(_, message)| message).filter(|message| message.len() == 9 && message[2] == 5).collect();
            assert!(colors.len() >= 4, "light {i} only got {} colors", colors.len());
            assert_eq!(light.too_fast, 0, "light {i} got messages too fast");
            assert_eq!(light.level, 80);
        });
    }
    // The nightstands fade, so they get a stream of colors, about ten a second.
    assert!(bluetooth.see(1, |light| light.heard.len()) > 20);

    // One loses power. The others don't notice, and it comes back by itself.
    bluetooth.drop_light(1);
    eventually("it to be missed", || groove.light("left-nightstand")["ok"] == false);
    let before = bluetooth.see(2, |light| light.heard.len());
    std::thread::sleep(Duration::from_secs(2));
    assert!(bluetooth.see(2, |light| light.heard.len()) > before + 8, "the other one stopped");
    assert!(groove.light("left-nightstand")["note"].as_str().unwrap().contains(|c: char| c.is_alphabetic()));
    bluetooth.see(1, |light| light.there = true);
    within(Duration::from_secs(60), "it to come back", &mut || ok("left-nightstand") && bluetooth.see(1, |light| light.connections == 2 && light.on && light.level == 80));

    // Turned off while its connection is down, it goes off as soon as it's back.
    bluetooth.drop_light(1);
    eventually("it to be missed again", || groove.light("left-nightstand")["ok"] == false);
    groove.ask(json!({ "in": "left", "on": false }));
    bluetooth.see(1, |light| light.there = true);
    within(Duration::from_secs(60), "it to go off", &mut || ok("left-nightstand") && bluetooth.see(1, |light| light.connected && !light.on));
    groove.ask(json!({ "in": "left", "on": true }));

    // A new name doesn't cut the line.
    groove.put("/api/lights/headboard", json!({ "name": "Bed frame" }));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(bluetooth.see(0, |light| (light.connections, light.connected)), (1, true));
    assert_eq!(groove.light("bed-frame")["ok"], true);
    assert!(groove.file("rooms/bedroom.room").contains("--> Bed frame"));

    // Stopping the server lets go of every light, and starting it again carries on with the groove.
    let root = groove.stop();
    assert!((0..3).all(|i| bluetooth.see(i, |light| !light.connected)), "someone is still on the line");
    let again = Groove::open(root, &settings);
    within(Duration::from_secs(60), "the groove to go on", &mut || (0..3).all(|i| bluetooth.see(i, |light| light.connected && light.heard.last().is_some_and(|(at, _)| at.elapsed() < Duration::from_millis(900)))));
    assert_eq!(again.get("/api/home")["live"]["rooms"][0]["groove"], "campfire");
}

#[test]
fn notices_when_bluetooth_itself_goes_away() {
    let mut bluetooth = Bluetooth::new(bedroom());
    let groove = Groove::start("away", &[("home.profile", PROFILE)], &[("DBUS_SYSTEM_BUS_ADDRESS", &bluetooth.address)]);
    within(Duration::from_secs(60), "all three to connect", &mut || ["headboard", "left-nightstand", "right-nightstand"].iter().all(|id| groove.light(id)["ok"] == true));
    // Nobody hangs up properly when the service crashes.
    let service = bluetooth.service.take();
    bluetooth.runtime.block_on(async { drop(service) });
    groove.ask(json!({ "on": true }));
    eventually("an explanation", || groove.get("/api/home")["live"]["trouble"]["Bluetooth"].as_str().unwrap_or_default().contains("sudo"));
    assert_eq!(groove.light("headboard")["ok"], false);
}

#[test]
fn says_whats_wrong_with_bluetooth() {
    let groove = Groove::start("nobus", &[("home.profile", PROFILE)], &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere")]);
    let trouble = || groove.get("/api/home")["live"]["trouble"]["Bluetooth"].as_str().unwrap_or_default().to_string();
    eventually("an explanation", || trouble().contains("/run/dbus"));

    let empty = Bluetooth::new(vec![]);
    empty.runtime.block_on(async { empty.service.as_ref().unwrap().object_server().remove::<Adapter, _>("/org/bluez/hci0").await.unwrap() });
    let groove = Groove::start("noadapter", &[("home.profile", PROFILE)], &[("DBUS_SYSTEM_BUS_ADDRESS", &empty.address)]);
    eventually("the missing adapter", || groove.get("/api/home")["live"]["trouble"]["Bluetooth"].as_str().unwrap_or_default().contains("no Bluetooth adapter"));

    let mut quiet = Bluetooth::new(vec![]);
    quiet.service.take();
    let groove = Groove::start("nobluez", &[("home.profile", PROFILE)], &[("DBUS_SYSTEM_BUS_ADDRESS", &quiet.address)]);
    eventually("the missing service", || groove.get("/api/home")["live"]["trouble"]["Bluetooth"].as_str().unwrap_or_default().contains("apt install bluez"));
}
