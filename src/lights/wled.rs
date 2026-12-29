//! WLED lights: kno.wled.ge. Settings go over its JSON API. While a groove plays, colors go over
//! its realtime port, which it takes far more often.

use super::{Heard, Trouble};
use crate::home::{Found, Want};
use crate::lang::color::Shade;
use crate::lang::profile::{Kind, Reach};
use crate::web;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout_at};

const REALTIME: u16 = 21324;

/// "Who here is a WLED?", as asked over multicast DNS.
fn question() -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in ["_wled", "_tcp", "local"] {
        out.push(part.len() as u8);
        out.extend(part.as_bytes());
    }
    // The end of the name, then "pointers, please, straight back to me".
    out.extend([0, 0, 12, 0x80, 1]);
    out
}

pub async fn look() -> Vec<Found> {
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await else { return vec![] };
    let mut there: HashSet<IpAddr> = HashSet::new();
    let mut packet = [0; 1500];
    for _ in 0..3 {
        let _ = socket.send_to(&question(), (Ipv4Addr::new(224, 0, 0, 251), 5353)).await;
        let until = Instant::now() + Duration::from_secs(1);
        while let Ok(Ok((length, from))) = timeout_at(until, socket.recv_from(&mut packet)).await {
            if packet[..length].windows(5).any(|part| part == b"_wled") {
                there.insert(from.ip());
            }
        }
    }
    let mut lights = vec![];
    for ip in there {
        if let Ok(about) = web::json(format!("http://{ip}/json/info"), None, None).await {
            let name = about["name"].as_str().filter(|name| !name.is_empty()).unwrap_or("WLED").to_string();
            lights.push(Found { says: format!("WLED, {ip}"), name, reach: Reach { kind: Kind::Wled, model: String::new(), address: ip.to_string() } });
        }
    }
    lights
}

pub struct Wled {
    address: String,
    socket: UdpSocket,
    /// How many LEDs it has.
    count: usize,
    said: Option<(bool, u8, Option<[u8; 3]>)>,
}

impl Wled {
    pub async fn connect(address: &str) -> Result<Wled, Trouble> {
        let about = web::json(format!("http://{address}/json/info"), None, None).await.map_err(|_| Trouble::here("It doesn’t answer. Is it switched on?"))?;
        let count = about["leds"]["count"].as_u64().unwrap_or(1) as usize;
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.map_err(|problem| Trouble::everywhere(format!("Groove can’t use the network: {problem}")))?;
        Ok(Wled { address: address.into(), socket, count, said: None })
    }

    async fn set(&self, state: Value) -> Result<(), Trouble> {
        web::json(format!("http://{}/json/state", self.address), None, Some(state)).await.map(|_| ()).map_err(|_| Trouble::here("It stopped answering. Is it switched on?"))
    }

    pub async fn hear(&mut self) -> Result<Heard, Trouble> {
        let state = web::json(format!("http://{}/json/state", self.address), None, None).await.map_err(|_| Trouble::here("It stopped answering. Is it switched on?"))?;
        let color = |i: usize| state["seg"][0]["col"][0][i].as_f64().unwrap_or(255.0) as f32;
        Ok(Heard { on: state["on"].as_bool().unwrap_or(false), shade: Shade { rgb: [color(0), color(1), color(2)], level: state["bri"].as_f64().unwrap_or(255.0) as f32 / 255.0 } })
    }

    pub async fn show(&mut self, want: &Want) -> Result<(), Trouble> {
        let color = want.rgb.map(|n| (n * want.tone).round().clamp(0.0, 255.0) as u8);
        let level = (want.level * 255.0).round().clamp(1.0, 255.0) as u8;
        // While colors stream in, WLED's own color doesn't matter.
        let steady = (!want.live && want.on).then_some(color);
        let next = (want.on, level, steady);
        let settled = self.said.is_some_and(|(on, bright, shown)| on == want.on && (!on || (bright == level && (want.live || shown == steady))));
        if !settled {
            let mut state = json!({ "on": want.on, "bri": level, "transition": if want.live { 0 } else { 3 }, "live": false });
            if let (Some([r, g, b]), Value::Object(state)) = (steady, &mut state) {
                state.insert("seg".into(), json!({ "fx": 0, "col": [[r, g, b]] }));
            }
            self.set(state).await?;
            self.said = Some(next);
        }
        if want.live && want.on {
            // Every LED in one color. Two seconds after the last of these, WLED goes back to normal.
            for start in (0..self.count).step_by(480) {
                let many = (self.count - start).min(480);
                let mut packet = vec![4, 2, (start >> 8) as u8, start as u8];
                (0..many).for_each(|_| packet.extend(color));
                let to = format!("{}:{REALTIME}", self.address.split(':').next().unwrap_or_default());
                let _ = self.socket.send_to(&packet, to).await;
            }
        }
        Ok(())
    }

    pub fn forget(&mut self) {
        self.said = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_right_question() {
        let question = question();
        assert_eq!(question.len(), 12 + 6 + 5 + 6 + 1 + 4);
        assert!(question.windows(6).any(|part| part == b"\x05_wled"));
    }
}
