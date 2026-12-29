//! Lights that Home Assistant already controls, such as Hue. Set `HA_URL` and `HA_TOKEN` to use them.

use super::{Heard, Trouble};
use crate::home::{Found, Want};
use crate::lang::color::Shade;
use crate::lang::profile::{Kind, Reach};
use crate::web;
use serde_json::{Value, json};

/// Where Home Assistant is, and the token that opens it.
pub fn link() -> Option<(String, String)> {
    let set = |name: &str| std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    Some((set("HA_URL")?.trim_end_matches('/').to_string(), set("HA_TOKEN")?))
}

async fn ask(path: &str, body: Option<Value>) -> Result<Value, Trouble> {
    let (address, token) = link().ok_or_else(|| Trouble::everywhere("Home Assistant isn’t linked. Set HA_URL and HA_TOKEN in the .env file."))?;
    web::json(format!("{address}/api/{path}"), Some(token), body).await.map_err(|problem| match problem {
        ureq::Error::StatusCode(401 | 403) => Trouble::everywhere("Home Assistant didn’t accept the token in HA_TOKEN."),
        ureq::Error::StatusCode(404) => Trouble::here("Home Assistant doesn’t know this light anymore."),
        ureq::Error::StatusCode(_) => Trouble::here("Home Assistant couldn’t do that."),
        _ => Trouble::everywhere("Home Assistant doesn’t answer. Check HA_URL in the .env file."),
    })
}

fn is_ours(entity: &str, about: &Value) -> bool {
    // Lights that Groove gave to Home Assistant shouldn't come back around.
    entity.starts_with("light.") && about["attributes"]["groove"].is_null()
}

pub async fn look() -> Result<Vec<Found>, Trouble> {
    let states = ask("states", None).await?;
    Ok(states.as_array().into_iter().flatten().filter_map(|about| {
        let entity = about["entity_id"].as_str().filter(|entity| is_ours(entity, about))?;
        let name = about["attributes"]["friendly_name"].as_str().unwrap_or(entity).to_string();
        Some(Found { name, says: format!("Home Assistant, {entity}"), reach: Reach { kind: Kind::HomeAssistant, model: String::new(), address: entity.into() } })
    }).collect())
}

/// Where the house is, as Home Assistant knows it.
pub async fn place() -> Option<(f64, f64)> {
    let about = ask("config", None).await.ok()?;
    Some((about["latitude"].as_f64()?, about["longitude"].as_f64()?))
}

pub struct Hass {
    entity: String,
    said: Option<(bool, [u8; 3], u8)>,
}

impl Hass {
    pub async fn connect(entity: &str) -> Result<Hass, Trouble> {
        let mut light = Hass { entity: entity.into(), said: None };
        light.hear().await?;
        Ok(light)
    }

    pub async fn hear(&mut self) -> Result<Heard, Trouble> {
        let about = ask(&format!("states/{}", self.entity), None).await?;
        if about["state"] == "unavailable" {
            return Err(Trouble::here("Home Assistant can’t reach it right now."));
        }
        let color = |i: usize| about["attributes"]["rgb_color"][i].as_f64().map_or([255.0, 215.0, 163.0][i], |n| n as f32);
        let level = about["attributes"]["brightness"].as_f64().unwrap_or(255.0) as f32 / 255.0;
        Ok(Heard { on: about["state"] == "on", shade: Shade { rgb: [color(0), color(1), color(2)], level } })
    }

    pub async fn show(&mut self, want: &Want) -> Result<(), Trouble> {
        let level = (want.level * want.tone * 100.0).round() as u8;
        let on = want.on && level > 0;
        let next = (on, want.rgb.map(|n| n.round() as u8), level);
        if self.said == Some(next) || (!on && self.said.is_some_and(|(on, ..)| !on)) {
            return Ok(());
        }
        let ease = if want.live { 0.5 } else { 0.3 };
        if on {
            ask("services/light/turn_on", Some(json!({ "entity_id": self.entity, "rgb_color": next.1, "brightness_pct": level, "transition": ease }))).await?;
        } else {
            ask("services/light/turn_off", Some(json!({ "entity_id": self.entity, "transition": ease }))).await?;
        }
        self.said = Some(next);
        Ok(())
    }

    pub fn forget(&mut self) {
        self.said = None;
    }
}
