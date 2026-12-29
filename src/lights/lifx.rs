//! LIFX lights, over the local network. The messages are described at lan.developer.lifx.com.

use super::{Heard, Trouble};
use crate::home::{Found, Want};
use crate::lang::color::{self, Shade};
use crate::lang::profile::{Kind, Reach};
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout_at};

const PORT: u16 = 56700;
const GET_SERVICE: u16 = 2;
const STATE_SERVICE: u16 = 3;
const ACKNOWLEDGE: u16 = 45;
const GET_COLOR: u16 = 101;
const SET_COLOR: u16 = 102;
const LIGHT_STATE: u16 = 107;
const SET_POWER: u16 = 117;

/// A bulb's own number, which is also its Wi-Fi address.
type Serial = [u8; 6];

/// The header is 36 bytes. Without a serial, every bulb that hears it answers.
fn message(kind: u16, serial: Option<Serial>, sequence: u8, answer: bool, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(36 + body.len());
    out.extend((36 + body.len() as u16).to_le_bytes());
    out.extend((1024 | 1 << 12 | if serial.is_none() { 1 << 13 } else { 0 } as u16).to_le_bytes());
    out.extend(0x6772_6f6f_u32.to_le_bytes());
    out.extend(serial.unwrap_or_default());
    out.extend([0; 8]);
    out.extend([if answer { 2 } else { 0 }, sequence]);
    out.extend([0; 8]);
    out.extend(kind.to_le_bytes());
    out.extend([0; 2]);
    out.extend(body);
    out
}

/// The kind, the serial, the sequence number and the rest.
fn open(packet: &[u8]) -> Option<(u16, Serial, u8, &[u8])> {
    let header = packet.get(..36)?;
    Some((u16::from_le_bytes([header[32], header[33]]), header[8..14].try_into().ok()?, header[23], &packet[36..]))
}

fn write_serial(serial: Serial) -> String {
    serial.map(|byte| format!("{byte:02X}")).join(":")
}

fn read_serial(text: &str) -> Option<Serial> {
    let bytes: Vec<u8> = text.split(':').filter_map(|part| u8::from_str_radix(part, 16).ok()).collect();
    bytes.try_into().ok()
}

/// Hue, saturation, brightness and warmth, the way LIFX counts them.
fn hsbk(want: &Want) -> [u16; 4] {
    let full = |part: f32| (part.clamp(0.0, 1.0) * 65535.0).round() as u16;
    let bright = full(want.tone * want.level);
    // Whites use the white LEDs, which are nicer and brighter than mixing one.
    if let Some(kelvin) = kelvin_of(want.rgb) {
        return [0, 0, bright, kelvin];
    }
    let [r, g, b] = want.rgb;
    let (top, low) = (r.max(g).max(b), r.min(g).min(b));
    let spread = top - low;
    let hue = if spread == 0.0 { 0.0 } else if top == r { ((g - b) / spread).rem_euclid(6.0) } else if top == g { (b - r) / spread + 2.0 } else { (r - g) / spread + 4.0 };
    [full(hue / 6.0), full(if top == 0.0 { 0.0 } else { spread / top }), bright, 3500]
}

/// The warmth of a color, if it's a white.
fn kelvin_of(rgb: [f32; 3]) -> Option<u16> {
    if rgb == [255.0; 3] {
        return Some(4500);
    }
    (1500..=9000).step_by(100).find(|kelvin| {
        let white = color::read(&format!("{kelvin}K")).map_or([0.0; 3], |shade| shade.rgb);
        white.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 4.0)
    }).or_else(|| [("warm white", 2700), ("cool white", 5500)].into_iter().find(|(name, _)| color::named(name).is_some_and(|white| white.rgb == rgb)).map(|(_, kelvin)| kelvin))
}

fn shade_of([hue, saturation, bright, kelvin]: [u16; 4]) -> Shade {
    let level = f32::from(bright) / 65535.0;
    if saturation < 700 {
        return Shade { level, ..color::read(&format!("{kelvin}K")).unwrap_or(Shade::new(0xffffff)) };
    }
    let (hue, saturation) = (f32::from(hue) / 65535.0 * 6.0, f32::from(saturation) / 65535.0);
    let part = |offset: f32| {
        let k = (offset + hue) % 6.0;
        255.0 * (1.0 - saturation * k.min(4.0 - k).clamp(0.0, 1.0))
    };
    Shade { rgb: [part(5.0), part(3.0), part(1.0)], level }
}

/// What a bulb says about itself: its color, whether it's on, and its name.
fn read_state(body: &[u8]) -> Option<(Heard, String)> {
    let number = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
    let shade = shade_of([number(0)?, number(2)?, number(4)?, number(6)?]);
    let name = String::from_utf8_lossy(body.get(12..44)?).trim_end_matches('\0').trim().to_string();
    Some((Heard { on: number(10)? > 0, shade }, name))
}

async fn socket() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

/// Everywhere a question for all bulbs should go: each network this machine is on.
fn everyone() -> Vec<SocketAddr> {
    let networks = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter_map(|one| match one.addr {
        if_addrs::IfAddr::V4(v4) => v4.broadcast,
        if_addrs::IfAddr::V6(_) => None,
    });
    let mut all: Vec<Ipv4Addr> = std::iter::once(Ipv4Addr::BROADCAST).chain(networks).collect();
    all.sort();
    all.dedup();
    all.into_iter().map(|ip| SocketAddr::from((ip, PORT))).collect()
}

/// The serial of a bulb whose address is known.
async fn serial_at(socket: &UdpSocket, ip: IpAddr) -> Option<Serial> {
    let mut packet = [0; 256];
    for _ in 0..4 {
        let _ = socket.send_to(&message(GET_SERVICE, None, 0, true, &[]), (ip, PORT)).await;
        let until = Instant::now() + Duration::from_millis(500);
        while let Ok(Ok((length, from))) = timeout_at(until, socket.recv_from(&mut packet)).await {
            if let Some((STATE_SERVICE, serial, ..)) = open(&packet[..length]) && from.ip() == ip {
                return Some(serial);
            }
        }
    }
    None
}

/// Ask who's there, and collect the answers for a while.
async fn roll_call(socket: &UdpSocket, only: Option<Serial>, long: Duration) -> HashMap<Serial, IpAddr> {
    let mut found = HashMap::new();
    let until = Instant::now() + long;
    let mut packet = [0; 256];
    while Instant::now() < until {
        for to in everyone() {
            let _ = socket.send_to(&message(GET_SERVICE, None, 0, true, &[]), to).await;
        }
        let pause = (Instant::now() + Duration::from_millis(700)).min(until);
        while let Ok(Ok((length, from))) = timeout_at(pause, socket.recv_from(&mut packet)).await {
            if let Some((STATE_SERVICE, serial, ..)) = open(&packet[..length]) {
                found.insert(serial, from.ip());
                if only == Some(serial) {
                    return found;
                }
            }
        }
    }
    found
}

pub async fn look() -> Vec<Found> {
    let Ok(socket) = socket().await else { return vec![] };
    let mut lights = vec![];
    for (serial, ip) in roll_call(&socket, None, Duration::from_secs(3)).await {
        let mut light = Lifx { socket: match self::socket().await { Ok(socket) => socket, Err(_) => continue }, to: SocketAddr::from((ip, PORT)), serial, sequence: 0, said: None };
        let name = light.state().await.map(|(_, name)| name).filter(|name| !name.is_empty()).unwrap_or("LIFX light".into());
        lights.push(Found { says: format!("LIFX, {ip}"), name, reach: Reach { kind: Kind::Lifx, model: String::new(), address: write_serial(serial) } });
    }
    lights
}

pub struct Lifx {
    socket: UdpSocket,
    to: SocketAddr,
    serial: Serial,
    sequence: u8,
    said: Option<(bool, [u16; 4])>,
}

impl Lifx {
    /// By its serial, wherever it is on the network, or by a fixed address.
    pub async fn connect(address: &str) -> Result<Lifx, Trouble> {
        let socket = socket().await.map_err(|problem| Trouble::everywhere(format!("Groove can’t use the network: {problem}")))?;
        let gone = || Trouble::here("It doesn’t answer. Is its switch on?");
        let (serial, ip) = if let Ok(ip) = address.parse::<IpAddr>() {
            (serial_at(&socket, ip).await.ok_or_else(gone)?, ip)
        } else {
            let serial = read_serial(address).ok_or_else(|| Trouble::here("That isn’t a LIFX address. It should look like D0:73:D5:01:02:03."))?;
            (serial, *roll_call(&socket, Some(serial), Duration::from_secs(4)).await.get(&serial).ok_or_else(gone)?)
        };
        let mut light = Lifx { socket, to: SocketAddr::from((ip, PORT)), serial, sequence: 0, said: None };
        light.state().await.ok_or_else(gone)?;
        Ok(light)
    }

    /// Send something and wait for the answer, trying a few times because Wi-Fi loses things.
    async fn ask(&mut self, kind: u16, body: &[u8], answer: u16) -> Option<Vec<u8>> {
        let mut packet = [0; 256];
        for _ in 0..4 {
            self.sequence = self.sequence.wrapping_add(1);
            let _ = self.socket.send_to(&message(kind, Some(self.serial), self.sequence, true, body), self.to).await;
            let until = Instant::now() + Duration::from_millis(350);
            while let Ok(Ok((length, _))) = timeout_at(until, self.socket.recv_from(&mut packet)).await {
                if let Some((kind, _, sequence, rest)) = open(&packet[..length]) && kind == answer && sequence == self.sequence {
                    return Some(rest.to_vec());
                }
            }
        }
        None
    }

    async fn state(&mut self) -> Option<(Heard, String)> {
        read_state(&self.ask(GET_COLOR, &[], LIGHT_STATE).await?)
    }

    pub async fn hear(&mut self) -> Result<Heard, Trouble> {
        self.state().await.map(|(heard, _)| heard).ok_or_else(|| Trouble::here("It stopped answering. Is its switch on?"))
    }

    pub async fn show(&mut self, want: &Want) -> Result<(), Trouble> {
        let color = hsbk(want);
        let before = self.said;
        if before == Some((want.on, color)) || (!want.on && before.is_some_and(|(on, _)| !on)) {
            return Ok(());
        }
        let ease: u32 = if want.live { 120 } else { 250 };
        let color_body = [&[0][..], &color.map(u16::to_le_bytes).concat(), &ease.to_le_bytes()].concat();
        let power_body = [&(if want.on { 65535_u16 } else { 0 }).to_le_bytes()[..], &ease.to_le_bytes()].concat();
        let flips = before.is_none_or(|(on, _)| on != want.on);
        if want.live && !flips {
            // Another one follows in a moment, so there's no need to make sure of this one.
            let _ = self.socket.send_to(&message(SET_COLOR, Some(self.serial), self.sequence, false, &color_body), self.to).await;
        } else {
            let lost = || Trouble::here("It stopped answering. Is its switch on?");
            if want.on {
                self.ask(SET_COLOR, &color_body, ACKNOWLEDGE).await.ok_or_else(lost)?;
            }
            if flips {
                self.ask(SET_POWER, &power_body, ACKNOWLEDGE).await.ok_or_else(lost)?;
            }
        }
        self.said = Some((want.on, color));
        Ok(())
    }

    /// Whoever else is changing the light, the next thing we say has to be said in full.
    pub fn forget(&mut self) {
        self.said = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(text: &str, tone: f32, level: f32) -> Want {
        Want { on: true, rgb: color::read(text).unwrap().rgb, tone, level, live: false }
    }

    #[test]
    fn colors_survive_the_trip() {
        for name in ["orange", "teal", "violet", "hot pink", "lime", "blue", "red"] {
            let shade = shade_of(hsbk(&want(name, 1.0, 0.5)));
            let first = color::read(name).unwrap().rgb;
            let top = first.iter().fold(0.0_f32, |a, b| a.max(*b));
            assert!(shade.rgb.iter().zip(first).all(|(a, b)| (a - b * 255.0 / top).abs() < 1.5), "{name}: {:?}", shade.rgb);
            assert!((shade.level - 0.5).abs() < 0.001);
        }
        assert_eq!(hsbk(&want("2700K", 0.5, 0.5)), [0, 0, 16384, 2700]);
        assert_eq!(hsbk(&want("warm white", 1.0, 1.0)), [0, 0, 65535, 2700]);
    }

    #[test]
    fn messages_match_the_documentation() {
        // The example from LIFX's own page: every light green, taking one second.
        let body = [0, 0x55, 0x55, 0xff, 0xff, 0xff, 0xff, 0xac, 0x0d, 0, 4, 0, 0];
        let theirs = [0x31, 0, 0, 0x34, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x66, 0, 0, 0, 0, 0x55, 0x55, 0xff, 0xff, 0xff, 0xff, 0xac, 0x0d, 0, 4, 0, 0];
        let mut ours = message(SET_COLOR, None, 0, false, &body);
        ours[4..8].fill(0);
        assert_eq!(ours, theirs);
        assert_eq!(read_serial("D0:73:D5:01:02:03").map(write_serial).as_deref(), Some("D0:73:D5:01:02:03"));
        assert_eq!(read_serial("nope"), None);
    }
}
