//! How ELK lights talk: Lotus Lantern, Magic Lantern, duoCo Strip and friends.
//!
//! They all listen on the same Bluetooth characteristic and take short messages, usually nine
//! bytes, starting with `7e` and ending with `ef`. The third byte says what the message is about:
//! `01` brightness, `04` power, `05` color.
//!
//! Capital letters below are filled in when a message is sent: `R G B` is the color, `N` the
//! brightness from 1 to 100, and `H M S D` the time and the day of the week. A comma means "send
//! these one after the other".
//!
//! The bytes were worked out by two open-source projects: github.com/dave-code-ruiz/elkbledom (MIT)
//! and github.com/rnodern/uantii-hex-ble.

use crate::home::Want;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Commands {
    /// Some lights ignore everything until they're greeted, once after every connection.
    pub hello: &'static str,
    on: &'static str,
    off: &'static str,
    color: &'static str,
    brightness: &'static str,
    /// How long the light needs between messages.
    pub gap: Duration,
}

const ELK: Commands = Commands {
    hello: "",
    on: "7e 00 04 f0 00 01 ff 00 ef",
    off: "7e 00 04 00 00 00 ff 00 ef",
    color: "7e 00 05 03 R G B 00 ef",
    brightness: "7e 00 01 N ff 00 ff 00 ef",
    gap: Duration::from_millis(100),
};

/// Models disagree on the "on" byte, so this general set sends both versions.
const MELK: Commands = Commands {
    hello: "7e 07 83, 7e 04 04",
    on: "7e 00 04 01 00 00 00 00 ef, 7e 04 04 f0 00 01 ff 00 ef",
    brightness: "7e 04 01 N ff 00 ff 00 ef",
    ..ELK
};

const MELK_OA10: Commands = Commands {
    on: "7e 04 04 f0 00 01 ff 00 ef",
    off: "7e 04 04 00 00 00 ff 00 ef",
    brightness: "7e 04 01 N 01 ff ff 00 ef",
    ..MELK
};

const BLEDOB: Commands = Commands {
    on: "7e 07 04 ff 00 01 02 01 ef",
    off: "7e 07 04 00 00 00 02 01 ef",
    color: "7e 07 05 03 R G B 0a ef",
    brightness: "7e 04 01 N 01 ff 02 01 ef",
    ..ELK
};

/// Every model that does something its own way. The longest name that fits wins.
const MODELS: &[(&str, Commands)] = &[
    ("ELK", ELK),
    ("ELK-BLEDOB", BLEDOB),
    ("ELK-BLEDOM0E", BLEDOB),
    ("ELK-BLEDDM", Commands {
        on: "7e 04 04 f0 00 01 ff 00 ef",
        off: "7e 04 04 00 00 00 ff 00 ef",
        brightness: "7e 04 01 N ff 00 ff 00 ef",
        gap: Duration::from_millis(300),
        ..ELK
    }),
    ("ELK-BTC", Commands { color: "7e 00 05 03 R G B 0a ef", brightness: "7e 00 01 N 00 00 00 00 ef", ..ELK }),
    ("ELK-BULB", Commands { on: "7e 00 04 01 00 00 00 00 ef", brightness: "7e 04 01 N ff 00 ff 00 ef", ..ELK }),
    ("ELK-BULB2", Commands { off: "7e 00 04 01 00 00 00 00 ef", brightness: "7e 04 01 N ff 00 ff 00 ef", ..ELK }),
    ("ELK-LAMPL", Commands { on: "7e 00 04 01 00 00 00 00 ef", brightness: "7e 04 01 N ff 00 ff 00 ef", ..ELK }),
    ("MELK", MELK),
    ("MELK-OA10", MELK_OA10),
    ("MELK-OA21", MELK_OA10),
    ("MELK-OC10", MELK_OA10),
    ("MELK-OF10", MELK_OA10),
    ("MELK-OG10", Commands { on: "7e 07 04 ff 00 01 02 01 ef", off: "7e 07 04 00 00 00 02 00 ef", ..MELK }),
    ("MELK-OF21", Commands {
        hello: "7e 06 83 H M S D 00 ef, 7e 07 37 ff ff ff 00 ff ef",
        on: "7e 07 04 ff 00 01 02 01 ef",
        off: "7e 07 04 00 00 00 02 01 ef",
        color: "7e 07 05 03 R G B 10 ef",
        brightness: "7e 04 01 N 01 ff 02 01 ef",
        ..MELK
    }),
];

/// Whether a Bluetooth name belongs to a light that talks this way.
pub fn is_one(bluetooth_name: &str) -> bool {
    let name = bluetooth_name.to_uppercase();
    name.starts_with("ELK") || name.starts_with("MELK")
}

/// The messages for a Bluetooth name, so `MELK-OA10   5B` is a MELK-OA10. Anything unknown is
/// treated as a plain ELK light.
pub fn commands(bluetooth_name: &str) -> Commands {
    let name = bluetooth_name.to_uppercase();
    MODELS.iter().filter(|(model, _)| name.starts_with(model)).max_by_key(|(model, _)| model.len()).map_or(ELK, |(_, commands)| *commands)
}

fn fill(template: &str, values: &[(&str, u8)]) -> Vec<Vec<u8>> {
    template.split(',').map(str::trim).filter(|message| !message.is_empty()).map(|message| {
        message.split(' ').map(|part| {
            let value = values.iter().find(|(name, _)| *name == part).map(|(_, value)| *value);
            value.or_else(|| u8::from_str_radix(part, 16).ok()).unwrap_or(0)
        }).collect()
    }).collect()
}

/// An LED puts out light in step with its number. A screen doesn't: half the number is about a
/// fifth of the light. Without this, orange comes out yellow and pastels come out white.
fn as_led(rgb: [f32; 3], tone: f32) -> [u8; 3] {
    let top = rgb.iter().fold(1.0_f32, |a, b| a.max(*b));
    rgb.map(|n| (top * (n / top).powf(2.2) * tone).round() as u8)
}

/// What one light has been told, and what it still needs to hear.
#[derive(Debug)]
pub struct Elk {
    pub commands: Commands,
    said: Option<Said>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Said {
    on: bool,
    color: [u8; 3],
    level: u8,
}

impl Elk {
    pub fn new(bluetooth_name: &str) -> Elk {
        Elk { commands: commands(bluetooth_name), said: None }
    }

    pub fn hello(&self) -> Vec<Vec<u8>> {
        let now = jiff::Zoned::now();
        let time = [("H", now.hour() as u8), ("M", now.minute() as u8), ("S", now.second() as u8), ("D", now.weekday().to_monday_one_offset() as u8)];
        fill(self.commands.hello, &time)
    }

    /// The messages that turn how it looks into how it should look. Usually none or one.
    pub fn messages(&mut self, want: &Want) -> Vec<Vec<u8>> {
        let commands = &self.commands;
        let color = as_led(want.rgb, want.tone);
        let next = Said { on: want.on, color, level: (want.level * 100.0).round().clamp(1.0, 100.0) as u8 };
        let set_color = || fill(commands.color, &[("R", color[0]), ("G", color[1]), ("B", color[2])]);
        let set_level = || fill(commands.brightness, &[("N", next.level)]);
        let messages = match self.said {
            _ if !next.on && self.said.is_some_and(|said| !said.on) => return vec![],
            _ if !next.on => fill(commands.off, &[]),
            // Freshly on: say everything, because it may have forgotten.
            None | Some(Said { on: false, .. }) => [fill(commands.on, &[]), set_level(), set_color()].concat(),
            Some(said) => {
                let level = if said.level == next.level { vec![] } else { set_level() };
                let color = if said.color == next.color { vec![] } else { set_color() };
                [level, color].concat()
            }
        };
        self.said = Some(next);
        messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// `tests/elk.json` is the table from github.com/dave-code-ruiz/elkbledom.
    #[test]
    fn same_bytes_as_the_reference() {
        let models: Vec<Value> = serde_json::from_str(include_str!("../../tests/elk.json")).unwrap();
        let numbers = [("r", 11), ("g", 22), ("b", 33), ("i", 44)];
        for model in &models {
            let name = model["name"].as_str().unwrap();
            let theirs = |what: &str| -> Vec<u8> {
                model["commands"][what].as_array().unwrap().iter().map(|part| match part.as_str() {
                    Some(letter) => numbers.iter().find(|(name, _)| *name == letter).unwrap().1,
                    None => part.as_u64().unwrap() as u8,
                }).collect()
            };
            let ours = commands(name);
            let values = [("R", 11), ("G", 22), ("B", 33), ("N", 44)];
            assert!(fill(ours.on, &values).contains(&theirs("turn_on")), "on for {name}");
            assert_eq!(fill(ours.off, &values), vec![theirs("turn_off")], "off for {name}");
            assert_eq!(fill(ours.color, &values), vec![theirs("color")], "color for {name}");
            assert_eq!(fill(ours.brightness, &values), vec![theirs("brightness")], "brightness for {name}");
        }
        assert_eq!(models.len(), 15);
    }

    fn hex(messages: Vec<Vec<u8>>) -> Vec<String> {
        messages.iter().map(|m| m.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")).collect()
    }

    #[test]
    fn only_says_what_changed() {
        let mut light = Elk::new("ELK-BLEDOM   ");
        let want = Want { on: true, rgb: [255.0, 122.0, 26.0], tone: 1.0, level: 0.85, live: true };
        assert_eq!(hex(light.messages(&want)), ["7e 00 04 f0 00 01 ff 00 ef", "7e 00 01 55 ff 00 ff 00 ef", "7e 00 05 03 ff 32 02 00 ef"]);
        assert!(light.messages(&want).is_empty());
        assert_eq!(hex(light.messages(&Want { tone: 0.5, ..want })), ["7e 00 05 03 80 19 01 00 ef"]);
        assert_eq!(hex(light.messages(&Want { tone: 0.5, level: 0.004, ..want })), ["7e 00 01 01 ff 00 ff 00 ef"]);
        assert_eq!(hex(light.messages(&Want { on: false, ..want })), ["7e 00 04 00 00 00 ff 00 ef"]);
        assert!(light.messages(&Want { on: false, tone: 0.1, ..want }).is_empty(), "no point in changing a light that's off");
        assert_eq!(light.messages(&want).len(), 3);
    }

    #[test]
    fn greets_the_ones_that_need_it() {
        assert_eq!(hex(Elk::new("MELK-OA10   5B").hello()), ["7e 07 83", "7e 04 04"]);
        assert!(Elk::new("ELK-BLEDOM").hello().is_empty());
        let timed = Elk::new("MELK-OF21 AB").hello();
        assert!(timed[0].len() == 9 && timed[0][3] < 24 && (1..=7).contains(&timed[0][6]));
        assert!(is_one("melk-oa10") && !is_one("LEDnetWF"));
    }

    #[test]
    fn colors_look_like_they_do_on_a_screen() {
        assert_eq!(as_led([255.0, 255.0, 255.0], 1.0), [255, 255, 255]);
        assert_eq!(as_led([255.0, 0.0, 0.0], 0.5), [128, 0, 0]);
        let [red, green, blue] = as_led([255.0, 165.0, 133.0], 1.0);
        assert!(red == 255 && (90..110).contains(&green) && (50..70).contains(&blue), "peach is peach, not white");
    }
}
