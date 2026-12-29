use super::groove::{Groove, LightName, read_for_room};
use super::profile::{Clock, Kind, Profile};
use super::*;
use serde_json::Value;

fn light(name: &str, groups: &[&str]) -> LightName {
    LightName { name: name.into(), also: vec![], groups: groups.iter().map(|g| g.to_string()).collect() }
}

/// `web/test/expected.mjs` writes down what the web app makes of each groove. The server has to agree.
#[test]
fn same_as_the_web_app() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/expected.json")).unwrap();
    let bedroom = [light("Headboard", &["Bedroom"]), light("Left nightstand", &["Bedroom", "sides"]), light("Right nightstand", &["Bedroom", "sides"])];
    let office = [light("Desk strip", &["Office"]), light("Bulb", &["Office"])];
    let miami = theme::read(include_str!("../../starter/themes/miami.theme"));
    let close = |a: f64, b: &Value| (a - b.as_f64().unwrap_or(f64::NAN)).abs() < 0.02;
    for case in &cases {
        let text = case["text"].as_str().unwrap();
        let place = case["where"].as_str().unwrap();
        let lights: &[LightName] = if place == "office" { &office } else { &bedroom };
        let mut groove = if place == "office" { read_for_room(text, lights) } else { Groove::read(text, lights) };
        if place == "themed" {
            groove.wear(&miami.colors);
        }
        let about = format!("{place}\n{text}");
        assert_eq!(groove.title, case["title"].as_str().unwrap(), "title of {about}");
        assert!(close(groove.tempo, &case["tempo"]), "tempo of {about}");
        assert_eq!(groove.once, case["once"].as_bool().unwrap(), "once in {about}");
        assert_eq!(groove.over, case["over"].as_f64(), "over in {about}");
        assert_eq!(groove.theme.as_deref(), case["theme"].as_str(), "theme of {about}");
        assert!(close(groove.beats(), &case["length"]), "length of {about}");
        assert_eq!(serde_json::to_value(&groove.problems).unwrap(), case["problems"], "problems in {about}");
        for (beat, colors) in case["beats"].as_array().unwrap().iter().zip(case["colors"].as_array().unwrap()) {
            let now = groove.at(beat.as_f64().unwrap(), lights.len());
            for (ours, theirs) in now.iter().zip(colors.as_array().unwrap()) {
                match ours {
                    None => assert!(theirs.is_null(), "beat {beat} of {about}"),
                    Some(shade) => {
                        let numbers = [shade.rgb[0], shade.rgb[1], shade.rgb[2], shade.level].map(f64::from);
                        assert!(numbers.iter().zip(theirs.as_array().unwrap()).all(|(a, b)| close(*a, b)), "beat {beat}: {numbers:?} and {theirs} in {about}");
                    }
                }
            }
        }
    }
    assert!(cases.len() > 100);
}

#[test]
fn knows_when_a_groove_holds_still() {
    let still = "a | red |\na --> everything";
    let lights = [light("Lamp", &[])];
    assert!(!Groove::read(still, &lights).moves());
    for text in ["a | red blue |\na --> lamp", "a | red? |\na --> lamp", "x = red\na | any |\na --> lamp"] {
        assert!(Groove::read(text, &lights).moves(), "{text}");
    }
}

const HOME: &str = "profile Home
place = 41.9, -87.6

# Lights
Headboard = Bluetooth MELK-OA10   5B BE:16:01:00:5B:7A
Left nightstand = bluetooth ELK-BLEDOM be:16:80:00:12:34 # by the door
Right nightstand = Bluetooth ELK-BLEDOM BE:16:80:00:12:35
Floor lamp = LIFX D0:73:D5:01:02:03
Hallway = Home Assistant light.hall_way
Test = Pretend

sides = left & right

fade 2s
bright 60%

# Every day
sunset --> Campfire --> bedroom
30 min before sunrise weekdays --> Sunrise --> bedroom
# 10:30 pm sat & sun --> Aurora --> bedroom -- 1 hour --> off
7 --> warm white 40% --> floor lamp -- 20 min --> back
midnight --> off
";

#[test]
fn reads_a_profile() {
    let home = Profile::read(HOME);
    assert_eq!(home.problems, vec![]);
    assert_eq!(title(HOME, "profile").as_deref(), Some("Home"));
    assert_eq!(home.place, Some((41.9, -87.6)));
    let reach = |i: usize| &home.lights[i].reach;
    assert_eq!((home.lights[0].id.as_str(), reach(0).model.as_str(), reach(0).address.as_str()), ("headboard", "MELK-OA10 5B", "BE:16:01:00:5B:7A"));
    assert_eq!(reach(1).address, "be:16:80:00:12:34");
    assert_eq!((reach(4).kind, reach(4).address.as_str()), (Kind::HomeAssistant, "light.hall_way"));
    assert_eq!(reach(5).kind, Kind::Pretend);
    assert_eq!(home.groups, vec![("sides".into(), vec!["left-nightstand".into(), "right-nightstand".into()])]);
    assert_eq!((home.switches.fade, home.switches.bright), (Some(2.0), Some(0.6)));
}

#[test]
fn reads_a_schedule() {
    let events = Profile::read(HOME).events;
    let brief: Vec<_> = events.iter().map(|e| (e.on, e.clock, e.what.as_str(), e.place.as_str(), e.lasts, e.then_off)).collect();
    assert_eq!(brief, vec![
        (true, Clock::Sunset(0), "Campfire", "bedroom", None, false),
        (true, Clock::Sunrise(-30), "Sunrise", "bedroom", None, false),
        (false, Clock::Time(22 * 60 + 30), "Aurora", "bedroom", Some(3600.0), true),
        (true, Clock::Time(7 * 60), "warm white 40%", "floor lamp", Some(1200.0), false),
        (true, Clock::Time(0), "off", "everything", None, false),
    ]);
    assert_eq!(events[0].days, [true; 7]);
    assert_eq!(events[1].days, [true, true, true, true, true, false, false]);
    assert_eq!(events[2].days, [false, false, false, false, false, true, true]);
    let clock = |text: &str| Profile::read(&format!("{text} --> off")).events.first().map(|e| e.clock);
    assert_eq!(clock("12:15 am"), Some(Clock::Time(15)));
    assert_eq!(clock("noon"), Some(Clock::Time(720)));
    assert_eq!(clock("18:05"), Some(Clock::Time(1085)));
    assert_eq!(clock("6pm"), Some(Clock::Time(1080)));
    assert_eq!(clock("sunset + 1h 30m"), Some(Clock::Sunset(90)));
    assert_eq!(clock("half an hour after sunset"), Some(Clock::Sunset(30)));
    assert_eq!(clock("teatime"), None);
    assert_eq!(clock("25:00"), None);
}

#[test]
fn changes_a_profile_and_leaves_the_rest_alone() {
    let off = profile::switch_line(HOME, "sunset --> Campfire --> bedroom", false);
    assert!(off.contains("\n# sunset --> Campfire --> bedroom\n"));
    assert!(!Profile::read(&off).events[0].on);
    assert_eq!(profile::switch_line(&off, "# sunset --> Campfire --> bedroom", true), HOME);
    assert_eq!(profile::remove_line(HOME, "midnight --> off"), HOME.replace("midnight --> off\n", ""));
    assert_eq!(profile::remove_line(HOME, "not there"), HOME);

    let renamed = profile::rename_light(HOME, "Left nightstand", Some("Window side"));
    assert!(renamed.contains("Window side = bluetooth ELK-BLEDOM be:16:80:00:12:34 # by the door"), "{renamed}");
    let gone = profile::rename_light(HOME, "Right nightstand", None);
    assert!(!gone.contains("12:35"));
    let added = profile::put_light(HOME, "Shelf", &profile::Reach { kind: Kind::Wled, model: String::new(), address: "192.168.1.9".into() });
    assert!(added.contains("Test = Pretend\nShelf = WLED 192.168.1.9\n"), "{added}");
    assert_eq!(profile::put_light(&added, "Shelf", &Profile::read(&added).lights.last().unwrap().reach), added);
    let evening = profile::add_event(HOME, "9 pm --> Tide");
    assert!(evening.ends_with("midnight --> off\n9 pm --> Tide\n"));
    assert!(profile::add_event("profile Home\n", "9 pm --> Tide").ends_with("\n\n# Every day\n9 pm --> Tide\n"));
    assert!(profile::set_place(HOME, 1.5, 2.0).contains("profile Home\nplace = 1.5, 2\n"));
}

#[test]
fn mistakes_in_a_profile_are_explained() {
    let problems = Profile::read("Lamp = LIFX 10.0.0.4\nLamp = Pretend\nsides = lampp & door\nteatime --> off\nwhat").problems;
    let said: Vec<_> = problems.iter().map(|p| (p.line, p.message.as_str(), p.fix.as_deref())).collect();
    assert_eq!(said, vec![
        (1, "There are two lights called “Lamp”.", None),
        (3, "I can’t tell when this should happen.", None),
        (4, "I can’t tell what this line does.", None),
        (2, "There’s no light called “lampp”.", Some("lamp")),
        (2, "There’s no light called “door”.", None),
    ]);
}

#[test]
fn reads_and_changes_a_room() {
    let text = "room Bedroom\nwall Night\n\nbed        at 50 --> Headboard\nnightstand at 24 --> left # mine\nplant      at 23\nlamp at 3 --> \n";
    assert_eq!(room::read(text), room::Room { title: "Bedroom".into(), lights: vec!["Headboard".into(), "left".into()] });
    assert!(room::point(text, "headboard", Some("Bed frame")).contains("bed        at 50 --> Bed frame\n"));
    assert_eq!(room::read(&room::point(text, "Headboard", None)).lights, vec!["left"]);

    let text = include_str!("../../starter/rooms/bedroom.room");
    let seats = room::seats(text);
    assert_eq!(seats.iter().map(|seat| seat.name.as_str()).collect::<Vec<_>>(), ["Bed", "Nightstand on the left", "Nightstand on the right"]);
    let tied = room::seat(text, Some(seats[2].line), "Right");
    assert_eq!(room::seats(&tied)[2].light.as_deref(), Some("Right"));
    assert_eq!(room::read(&room::seat(&tied, None, "Hall")).lights, vec!["Right", "Hall"]);
}

#[test]
fn reads_colors_and_themes() {
    assert_eq!(color::read("warm white 40%").map(|s| (color::hex(s.rgb), s.level)), Some(("#ffd7a3".into(), 0.4)));
    assert_eq!(color::read("#F80").map(|s| color::hex(s.rgb)), Some("#ff8800".into()));
    assert_eq!(color::read("rad"), None);
    let theme = theme::read("theme Mine\nrose = hot pink\n#fff # note\ntael");
    assert_eq!((theme.colors.len(), theme.problems[0].fix.as_deref()), (2, Some("teal")));
    assert_eq!(slug("Friday night!"), "friday-night");
    assert_eq!(profile::seconds("1h 30m"), Some(5400.0));
    assert_eq!(profile::seconds("5"), Some(5.0));
    assert_eq!(profile::seconds("soon"), None);
}
