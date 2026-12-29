//! Bluetooth, by way of BlueZ, the service Linux uses for it.

use super::Trouble;
use super::elk;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep, timeout};
use zbus::fdo::{ManagedObjects, ObjectManagerProxy};
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const CHARACTERISTIC: &str = "org.bluez.GattCharacteristic1";
/// Where ELK lights listen.
const LISTENS: &str = "0000fff3-0000-1000-8000-00805f9b34fb";

#[derive(Default)]
pub struct Radio {
    bus: Mutex<Option<Connection>>,
    /// Looking and connecting get in each other's way, so they take turns.
    turn: Mutex<()>,
    /// How many new lights are waiting for theirs. Someone is standing there watching for a blink.
    hurry: AtomicUsize,
}

/// A light someone can hear right now.
#[derive(Clone, Debug)]
pub struct Near {
    path: OwnedObjectPath,
    pub address: String,
    pub name: String,
    /// How loud it is. Missing if it hasn't been heard lately.
    pub signal: Option<i16>,
}

/// An open connection to one light.
pub struct Line {
    write: Proxy<'static>,
    device: Proxy<'static>,
    path: OwnedObjectPath,
}

/// Turn what BlueZ says into something that can be acted on.
fn explain(problem: &zbus::Error) -> Trouble {
    let text = problem.to_string();
    let any = |words: &[&str]| words.iter().any(|word| text.contains(word));
    if any(&["ServiceUnknown", "NameHasNoOwner", "not provided by any"]) {
        Trouble::everywhere("Bluetooth isn’t set up on the server. Install it there with: sudo apt install bluez")
    } else if any(&["AccessDenied", "AppArmor"]) {
        Trouble::everywhere("The server won’t let Groove use Bluetooth. In Docker, keep the security_opt line from compose.yaml.")
    } else if any(&["Spawn", "systemd1", "Activation", "activate", "TimedOut", "NoReply"]) {
        Trouble::everywhere("Bluetooth isn’t running on the server. Start it there with: sudo systemctl enable --now bluetooth")
    } else {
        Trouble::here(format!("Bluetooth said: {text}"))
    }
}

fn property<'a, T: TryFrom<&'a OwnedVariant>>(of: &'a HashMap<String, OwnedVariant>, name: &str) -> Option<T> {
    of.get(name).and_then(|value| T::try_from(value).ok())
}

fn words(of: &HashMap<String, OwnedVariant>, name: &str) -> Option<String> {
    property::<&str>(of, name).map(str::to_string)
}

impl Radio {
    async fn bus(&self) -> Result<Connection, Trouble> {
        let mut bus = self.bus.lock().await;
        if let Some(bus) = bus.as_ref() {
            return Ok(bus.clone());
        }
        let fresh = Connection::system().await.map_err(|_| Trouble::everywhere("Groove can’t reach the server’s Bluetooth. In Docker, keep the /run/dbus line from compose.yaml."))?;
        *bus = Some(fresh.clone());
        Ok(fresh)
    }

    async fn objects(&self) -> Result<(Connection, ManagedObjects), Trouble> {
        let bus = self.bus().await?;
        let ask = async {
            let manager = ObjectManagerProxy::builder(&bus).destination(BLUEZ).path("/").build().await?;
            Ok::<_, zbus::Error>(manager.get_managed_objects().await?)
        };
        match ask.await {
            Ok(objects) => Ok((bus, objects)),
            Err(problem) => {
                // The bus may have restarted, so start over next time.
                *self.bus.lock().await = None;
                Err(explain(&problem))
            }
        }
    }

    /// The Bluetooth adapter, switched on.
    async fn adapter(&self) -> Result<(Connection, OwnedObjectPath), Trouble> {
        let (bus, objects) = self.objects().await?;
        let chosen = std::env::var("BLUETOOTH_ADAPTER").unwrap_or_default();
        let mut adapters: Vec<_> = objects.iter().filter(|(path, about)| about.contains_key(ADAPTER) && path.as_str().ends_with(&chosen)).collect();
        adapters.sort_by_key(|(path, _)| path.as_str().to_string());
        let Some((path, about)) = adapters.first() else {
            return Err(Trouble::everywhere("The server has no Bluetooth adapter. A small USB one works."));
        };
        if property::<bool>(&about[ADAPTER], "Powered") == Some(false) {
            let adapter = proxy(&bus, path, ADAPTER).await?;
            if adapter.set_property("Powered", true).await.is_err() {
                return Err(Trouble::everywhere("Bluetooth is switched off on the server. Turn it on there with: rfkill unblock bluetooth"));
            }
        }
        Ok((bus, (*path).clone()))
    }

    /// Every ELK light BlueZ knows about.
    async fn lights(&self) -> Result<Vec<Near>, Trouble> {
        let (_, objects) = self.objects().await?;
        Ok(objects.into_iter().filter_map(|(path, about)| {
            let device = about.get(DEVICE)?;
            let name = words(device, "Name").or_else(|| words(device, "Alias"))?;
            elk::is_one(&name).then_some(Near { path, address: words(device, "Address")?, name, signal: property(device, "RSSI") })
        }).collect())
    }

    /// Listen for a while and report the lights heard so far, over and over. Ends early when a light
    /// that was just added wants to connect.
    pub async fn look(&self, long: Duration, mut heard: impl FnMut(Vec<Near>)) -> Result<(), Trouble> {
        let _turn = self.turn.lock().await;
        let adapter = self.start_listening().await?;
        let until = Instant::now() + long;
        while Instant::now() < until && self.hurry.load(Ordering::Relaxed) == 0 {
            sleep(Duration::from_millis(500)).await;
            heard(self.lights().await?.into_iter().filter(|light| light.signal.is_some()).collect());
        }
        let _ = adapter.call_method("StopDiscovery", &()).await;
        Ok(())
    }

    async fn start_listening(&self) -> Result<Proxy<'static>, Trouble> {
        let (bus, path) = self.adapter().await?;
        let adapter = proxy(&bus, &path, ADAPTER).await?;
        // Only low-energy devices. Older versions may not know this, and that's fine.
        let filter = HashMap::from([("Transport", Variant::from("le"))]);
        let _ = adapter.call_method("SetDiscoveryFilter", &(filter,)).await;
        match adapter.call_method("StartDiscovery", &()).await {
            Err(problem) if !problem.to_string().contains("InProgress") => Err(explain(&problem)),
            _ => Ok(adapter),
        }
    }

    /// Find a light by its address, or by the words in its name, and open a line to it.
    pub async fn connect(&self, name: &str, address: &str, new: bool) -> Result<Line, Trouble> {
        self.hurry.fetch_add(usize::from(new), Ordering::Relaxed);
        let _turn = self.turn.lock().await;
        self.hurry.fetch_sub(usize::from(new), Ordering::Relaxed);
        let (bus, _) = self.adapter().await?;
        let is_it = |light: &Near| {
            if address.is_empty() { name.split_whitespace().all(|word| light.name.to_uppercase().contains(&word.to_uppercase())) } else { light.address.eq_ignore_ascii_case(address) }
        };
        let mut found = self.lights().await?.into_iter().find(is_it);
        if found.is_none() {
            let adapter = self.start_listening().await?;
            for _ in 0..20 {
                sleep(Duration::from_millis(500)).await;
                found = self.lights().await?.into_iter().find(is_it);
                if found.is_some() {
                    break;
                }
            }
            // Connecting works better once the radio stops listening for others.
            let _ = adapter.call_method("StopDiscovery", &()).await;
        }
        let Some(light) = found else {
            return Err(Trouble::here("Out of reach. Is it plugged in, and is its phone app closed?"));
        };

        let device = proxy(&bus, &light.path, DEVICE).await?;
        match timeout(Duration::from_secs(25), device.call_method("Connect", &())).await {
            Ok(Ok(_)) => {}
            Ok(Err(problem)) if problem.to_string().contains("AlreadyConnected") => {}
            _ => {
                let _ = device.call_method("Disconnect", &()).await;
                return Err(Trouble::here("It doesn’t answer. Is its phone app closed? A light only listens to one thing at a time."));
            }
        }
        let ready = async {
            while !matches!(uncached(&bus, &light.path, "ServicesResolved").await, Ok(true)) {
                sleep(Duration::from_millis(100)).await;
            }
        };
        let resolved = timeout(Duration::from_secs(15), ready).await.is_ok();
        let (_, objects) = self.objects().await?;
        let listens = objects.iter().find(|(path, about)| {
            path.as_str().starts_with(&format!("{}/", light.path.as_str()))
                && about.get(CHARACTERISTIC).and_then(|one| words(one, "UUID")).is_some_and(|id| id.eq_ignore_ascii_case(LISTENS))
        });
        let Some((path, _)) = listens.filter(|_| resolved) else {
            let _ = device.call_method("Disconnect", &()).await;
            return Err(Trouble::here("It connected, but it doesn’t talk like an ELK light."));
        };
        Ok(Line { write: proxy(&bus, path, CHARACTERISTIC).await?, device, path: light.path.clone() })
    }
}

async fn proxy(bus: &Connection, path: &OwnedObjectPath, interface: &'static str) -> Result<Proxy<'static>, Trouble> {
    Proxy::new(bus, BLUEZ, path.clone(), interface).await.map_err(|problem| explain(&problem))
}

/// A yes-or-no property of a device, asked fresh.
async fn uncached(bus: &Connection, path: &OwnedObjectPath, name: &str) -> zbus::Result<bool> {
    let reply = bus.call_method(Some(BLUEZ), path, Some("org.freedesktop.DBus.Properties"), "Get", &(DEVICE, name)).await?;
    let value: OwnedVariant = reply.body().deserialize()?;
    bool::try_from(value)
}

impl Line {
    pub async fn say(&self, message: &[u8]) -> Result<(), Trouble> {
        // "command" means don't wait for an answer, which these lights never give.
        let how = HashMap::from([("type", Variant::from("command"))]);
        match timeout(Duration::from_secs(5), self.write.call_method("WriteValue", &(message, how))).await {
            Ok(Ok(_)) => Ok(()),
            _ => Err(Trouble::here("The connection dropped.")),
        }
    }

    /// Whether the line is still open. If Bluetooth itself was restarted, nobody else would say so.
    pub async fn check(&self) -> Result<(), Trouble> {
        match timeout(Duration::from_secs(5), uncached(self.device.connection(), &self.path, "Connected")).await {
            Ok(Ok(true)) => Ok(()),
            _ => Err(Trouble::here("The connection dropped.")),
        }
    }

    /// Waits until the light is gone.
    pub async fn gone(&self) {
        let mut changes = self.device.receive_property_changed::<bool>("Connected").await;
        while let Some(change) = changes.next().await {
            if matches!(change.get().await, Ok(false)) {
                return;
            }
        }
    }

    /// Hang up, so a phone app can have the light.
    pub async fn close(&self) {
        let _ = timeout(Duration::from_secs(3), self.device.call_method("Disconnect", &())).await;
    }
}
