//! The commands, typed at a real server. Without a terminal around, they answer in plain words.

mod help;

use help::Groove;
use std::process::Command;

struct Shell<'a>(&'a Groove);

impl Shell<'_> {
    fn run(&self, words: &str) -> (bool, String) {
        self.with(words, &[])
    }

    fn with(&self, words: &str, settings: &[(&str, &str)]) -> (bool, String) {
        // Quotes keep words together, like in a shell.
        let args: Vec<String> = words.split('"').enumerate().flat_map(|(i, part)| if i % 2 == 1 { vec![part.to_string()] } else { part.split_whitespace().map(str::to_string).collect() }).collect();
        let done = Command::new(env!("CARGO_BIN_EXE_groove")).args(args).env("GROOVE_URL", format!("127.0.0.1:{}", self.0.port)).env("TZ", "America/Chicago").envs(settings.iter().copied()).output().unwrap();
        let said = String::from_utf8(done.stdout).unwrap() + &String::from_utf8(done.stderr).unwrap();
        assert!(!said.contains('\x1b') || settings.iter().any(|(name, _)| *name == "CLICOLOR_FORCE"), "colors belong in terminals only");
        (done.status.success(), said.trim().to_string())
    }

    fn says(&self, words: &str) -> String {
        let (ok, said) = self.run(words);
        assert!(ok, "groove {words}: {said}");
        said
    }

    fn refuses(&self, words: &str) -> String {
        let (ok, said) = self.run(words);
        assert!(!ok, "groove {words} should not work: {said}");
        said
    }
}

fn home(name: &str) -> Groove {
    let profile = "profile Home\nHeadboard = Pretend a:1\nLeft nightstand = Pretend a:2\nRight nightstand = Pretend a:3\nHall lamp = Pretend a:4\nsides = left & right\n";
    let room = "room Bedroom\nbed at 50 --> Headboard\nnightstand at 24 --> Left nightstand\nnightstand at 76 --> Right nightstand\n";
    let living = "room Living room\nfloor lamp at 50 --> Hall lamp\n";
    let mut files = vec![("home.profile", profile), ("rooms/bedroom.room", room), ("rooms/living-room.room", living), ("guest.profile", include_str!("../starter/guest.profile"))];
    files.extend([("grooves/tide.groove", include_str!("../starter/grooves/tide.groove")), ("grooves/friday-night.groove", include_str!("../starter/grooves/friday-night.groove")), ("themes/miami.theme", include_str!("../starter/themes/miami.theme"))]);
    Groove::start(name, &files, &[("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere"), ("TZ", "America/Chicago")])
}

#[test]
fn every_day() {
    let groove = home("cli-day");
    let shell = Shell(&groove);
    assert_eq!(shell.says("off"), "Everything is off.");
    assert_eq!(shell.says("on bedroom"), "Bedroom is on.");
    assert_eq!(shell.says("color left teal"), "Left nightstand is teal  # # # # # #");
    assert_eq!(shell.says("color living room warm white 40%"), "Living room is warm white 40%  # # # # # #");
    assert_eq!(groove.light("hall-lamp")["level"], 40.0);
    assert_eq!(shell.says("color #ff8800 --in sides --fade 3s"), "sides is easing into #ff8800  # # # # # #");
    assert_eq!(shell.says("dim left 40"), "Left nightstand is at 40%.");
    assert_eq!(shell.says("dim +10 left"), "Left nightstand is brighter.");
    assert_eq!(groove.light("left-nightstand")["level"], 50.0);
    assert_eq!(shell.says("off left & right"), "Left nightstand and Right nightstand are off.");
    assert!(shell.says("off living --for 20m").starts_with("Living room is off. It goes back at "));
    assert_eq!(shell.says("play friday night bedroom"), "Playing Friday night in bedroom.");
    assert_eq!(shell.says("play tide --in bedroom --theme miami --as guest"), "Playing Tide in bedroom.");
    let room = &groove.get("/api/home")["live"]["rooms"][0];
    assert_eq!((room["groove"].as_str(), room["theme"].as_str(), room["volume"].as_f64()), (Some("tide"), Some("miami"), Some(60.0)));
    assert_eq!(shell.says("pause"), "Paused. groove play goes on where it was.");
    assert_eq!(shell.says("play"), "Everything is playing again.");
    assert_eq!(shell.says("save my evening --in bedroom"), "Saved as My evening. groove play my-evening");
    assert!(groove.file("grooves/my-evening.groove").contains("theme Miami"));
    assert_eq!(shell.says("stop"), "Everything is back to plain colors.");
    let status = shell.says("");
    assert!(status.contains("Bedroom") && status.contains("Hall lamp") && status.contains("Pretend"), "{status}");
    assert!(shell.says("list").contains("Friday night"));
}

#[test]
fn it_understands_without_a_command() {
    let groove = home("cli-guess");
    let shell = Shell(&groove);
    assert_eq!(shell.says("tide"), "Playing Tide everywhere.");
    assert_eq!(shell.says("left teal"), "Left nightstand is teal  # # # # # #");
    assert_eq!(shell.says("bedroom off"), "Bedroom is off.");
    assert_eq!(shell.says("living room 30"), "Living room is at 30%.");
    assert_eq!(shell.says("hot pink"), "Everything is hot pink  # # # # # #");
}

#[test]
fn mistakes_come_with_a_way_out() {
    let groove = home("cli-oops");
    let shell = Shell(&groove);
    assert_eq!(shell.refuses("pley tide"), "I don’t know “pley”.\n  Did you mean groove play?");
    assert_eq!(shell.refuses("color left tael"), "There’s no color called “tael”.\n  Did you mean teal?");
    assert_eq!(shell.refuses("off bedrom"), "There’s no light or room called “bedrom”.\n  Did you mean bedroom?");
    assert_eq!(shell.refuses("on --brigth 40"), "There’s no switch called --brigth.\n  Did you mean --bright?");
    assert_eq!(shell.refuses("on --bright"), "--bright needs something after it.\n  For example: --bright 40");
    assert_eq!(shell.refuses("play tidy"), "There’s no groove called “tidy”.\n  Did you mean tide?");
    let (ok, said) = shell.with("on", &[("GROOVE_URL", "127.0.0.1:9")]);
    assert!(!ok && said.contains("isn’t answering at http://127.0.0.1:9") && said.contains("export GROOVE_URL="), "{said}");
}

#[test]
fn writing_from_the_shell() {
    let groove = home("cli-write");
    let shell = Shell(&groove);
    assert_eq!(shell.says("new rain"), "Made Rain. groove edit rain");
    assert_eq!(shell.says("check rain"), "✓ rain.groove is fine.");
    // An editor that changes the file and closes.
    let editor = groove.root.join("editor.sh");
    std::fs::write(&editor, "#!/bin/sh\nprintf 'groove Heavy rain\\nwet = bleu\\ndrip | wet . |\\ndrip --> headboard\\n' > \"$1\"\nsleep 0.5\n").unwrap();
    Command::new("chmod").arg("+x").arg(&editor).status().unwrap();
    let (ok, said) = shell.with("edit rain", &[("EDITOR", editor.to_str().unwrap())]);
    assert!(ok && said.contains("heavy-rain.groove has one thing to fix.") && said.contains("I don’t know the color “bleu”.") && said.contains("Did you mean blue?"), "{said}");
    assert!(groove.file("grooves/heavy-rain.groove").starts_with("groove Heavy rain") && groove.file("grooves/rain.groove").is_empty());
    assert_eq!(groove.get("/api/home")["live"]["rooms"][0]["groove"], "heavy-rain");
    assert!(shell.says("check").contains("heavy-rain.groove has one thing to fix."));
    assert_eq!(shell.says("name left \"Window side\""), "Left nightstand is now Window side.");
    assert!(groove.file("rooms/bedroom.room").contains("--> Window side"));
    assert_eq!(shell.says("remove window"), "Window side is out. Its own app can have it again.");
    assert_eq!(shell.refuses("blink window"), "There’s no light or room called “window”.\n  There’s Bedroom, Living room, sides, Headboard, Right nightstand, Hall lamp.");
    assert!(shell.says("--json").starts_with("{\"edition\""));
    let (_, colorful) = shell.with("", &[("CLICOLOR_FORCE", "1"), ("COLORTERM", "truecolor")]);
    assert!(colorful.contains("\x1b[38;2;"));
}
