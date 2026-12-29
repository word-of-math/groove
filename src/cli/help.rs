//! What it can do, in as few words as possible.

use super::paint::{bold, command, dim, number, pad, switch};

pub struct Topic {
    pub name: &'static str,
    /// Other words people might try.
    pub also: &'static [&'static str],
    group: &'static str,
    example: &'static str,
    says: &'static str,
    more: &'static [&'static str],
}

const fn topic(name: &'static str, also: &'static [&'static str], group: &'static str, example: &'static str, says: &'static str, more: &'static [&'static str]) -> Topic {
    Topic { name, also, group, example, says, more }
}

pub const TOPICS: &[Topic] = &[
    topic("on", &["start"], "Every day", "groove on bedroom", "a light, a room or everything", &["groove on", "groove on left --bright 40", "groove on bedroom --fade 5s"]),
    topic("off", &[], "Every day", "groove off bedroom", "the same, but dark", &["groove off", "groove off left & right", "groove off bedroom --for 20m"]),
    topic("color", &["colour", "set"], "Every day", "groove color left teal", "a name, #ff8800 or 2700K", &["groove color left teal", "groove color bedroom warm white 40%", "groove color #ff8800 --fade 5s"]),
    topic("dim", &["bright", "brightness", "level"], "Every day", "groove dim 40", "or +10 and -10", &["groove dim 40", "groove dim left +10", "groove dim -10 --in bedroom"]),
    topic("play", &[], "Every day", "groove play tide", "start a groove", &["groove play", "groove play tide --in bedroom", "groove play campfire --theme miami --for 1h"]),
    topic("stop", &["pause"], "Every day", "groove stop", "back to plain colors", &["groove stop", "groove stop bedroom"]),
    topic("save", &["keep"], "Every day", "groove save reading", "keep what’s on right now", &["groove save reading", "groove save reading --in bedroom"]),
    topic("list", &["ls", "grooves", "themes"], "Every day", "groove list", "every groove and theme", &["groove list"]),
    topic("new", &["create", "write"], "Writing", "groove new rain", "start from a template", &["groove new", "groove new rain"]),
    topic("edit", &["open"], "Writing", "groove edit rain", "plays every time you save", &["groove edit rain", "groove edit miami", "groove edit home"]),
    topic("check", &["lint", "test"], "Writing", "groove check rain", "find mistakes first", &["groove check", "groove check rain"]),
    topic("add", &["find", "scan", "search"], "Lights", "groove add", "look for lights nearby", &["groove add"]),
    topic("name", &["rename"], "Lights", "groove name left \"Lamp\"", "call it something better", &["groove name left \"Window side\""]),
    topic("blink", &["identify", "flash"], "Lights", "groove blink left", "which one is it?", &["groove blink left"]),
    topic("remove", &["rm", "delete", "forget"], "Lights", "groove remove left", "take a light out", &["groove remove left"]),
    topic("help", &["-h", "--help", "?"], "", "groove help play", "more about one of these", &["groove help", "groove help play"]),
    topic("serve", &["server"], "", "groove serve", "run the server itself", &["groove serve"]),
    topic("version", &["-v", "--version"], "", "groove version", "which one this is", &["groove version"]),
];

pub const SWITCHES: &[(&str, &str, &str)] = &[
    ("in", "bedroom", "only that room"),
    ("bright", "40", "how bright"),
    ("fade", "5s", "ease into it"),
    ("for", "20m", "then go back to how it was"),
    ("theme", "miami", "same rhythm, other colors"),
    ("as", "guest", "use the switches from a profile"),
    ("json", "", "for scripts"),
];

pub fn all() {
    for group in ["Every day", "Writing", "Lights"] {
        println!("\n  {}", bold(group));
        for one in TOPICS.iter().filter(|one| one.group == group) {
            println!("    {}{}{}", command(&pad(one.name, 11)), pad(one.example, 28), dim(one.says));
        }
    }
    println!("\n  {}", bold("Add any of these to any command"));
    for (name, value, says) in SWITCHES {
        println!("    {} {}{}", switch(&format!("--{name}")), number(&pad(value, 17 - name.len())), dim(says));
    }
    println!("\n  {} groove help play   {} groove serve", dim("More about one of these:"), dim("The server:"));
    println!("  {} http://localhost:1970 {} GROOVE_URL {}\n", dim("Commands go to"), dim("or wherever"), dim("points."));
}

pub fn one(topic: &Topic) {
    println!("\n  {}  {}\n", bold(topic.name), topic.says);
    for example in topic.more {
        println!("    {}", super::paint::typed(example));
    }
    if !topic.also.is_empty() {
        println!("\n  {}", dim(&format!("Also: {}", topic.also.join(", "))));
    }
    println!();
}

pub fn find(word: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|topic| topic.name == word || topic.also.contains(&word))
}
