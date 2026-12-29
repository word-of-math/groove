use crate::home::{Ask, Home, Want};
use crate::lang::profile::{Kind, Reach};
use crate::store::{Folder, Store};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A home with a bedroom, a desk and one lamp that isn't in any room, in a folder of its own.
pub struct Fixture {
    pub home: Home,
    pub root: PathBuf,
    pub start: Instant,
}

impl Fixture {
    pub fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("groove-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let start = Instant::now();
        let mut home = Home::open(Store::open(&root).unwrap(), start);
        home.write_file(Folder::Profiles, "home", "profile Home\nHeadboard = Pretend\nLeft nightstand = Pretend\nRight nightstand = Pretend\nDesk strip = Pretend\nHall = Pretend\nsides = left & right\n", start).unwrap();
        home.write_file(Folder::Rooms, "bedroom", "room Bedroom\nbed at 50 --> Headboard\nnightstand at 24 --> Left nightstand\nnightstand at 76 --> Right nightstand\n", start).unwrap();
        home.write_file(Folder::Rooms, "office", "room Office\ndesk at 50 --> Desk strip\n", start).unwrap();
        Fixture { home, root, start }
    }

    fn ask(&mut self, at: f64, what: serde_json::Value) -> Result<crate::home::Done, crate::home::Oops> {
        let now = self.at(at);
        self.home.ask(&serde_json::from_value::<Ask>(what).unwrap(), now)
    }

    fn at(&self, seconds: f64) -> Instant {
        self.start + Duration::from_secs_f64(seconds)
    }

    fn look(&self, light: &str, at: f64) -> Want {
        self.home.look(light, self.at(at))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn rounded(want: Want) -> (bool, [i32; 3], i32, i32) {
    (want.on, want.rgb.map(|n| n.round() as i32), (want.tone * 100.0).round() as i32, (want.level * 100.0).round() as i32)
}

#[test]
fn plays_a_groove_in_a_room() {
    let mut f = Fixture::new("plays");
    let done = f.ask(0.0, json!({ "play": "campfire", "in": "bedroom" })).unwrap();
    assert_eq!((done.place.as_str(), done.groove.as_deref(), done.lights.len()), ("Bedroom", Some("Campfire"), 3));
    // ember, flame?, coal, flame at tempo 80, so a beat is 0.75 seconds.
    assert_eq!(rounded(f.look("headboard", 0.1)), (true, [255, 122, 26], 45, 80));
    assert_eq!(rounded(f.look("headboard", 1.6)), (true, [255, 59, 48], 20, 80));
    assert_eq!(rounded(f.look("left-nightstand", 0.1)), (true, [255, 59, 48], 20, 80));
    assert!(f.look("headboard", 0.1).live);
    assert!(!f.look("desk-strip", 0.1).live, "the office isn't playing");

    // A light that gets its own color sits out until it's asked back.
    f.ask(1.0, json!({ "in": "left", "color": "teal" })).unwrap();
    assert_eq!(rounded(f.look("left-nightstand", 1.0)), (true, [18, 196, 189], 100, 80));
    assert!(f.look("headboard", 1.0).live);
    f.ask(1.0, json!({ "in": "left", "rejoin": true })).unwrap();
    assert!(f.look("left-nightstand", 1.0).live);

    // Pausing holds the picture. Playing again carries on from there.
    f.ask(1.6, json!({ "in": "bedroom", "playing": false })).unwrap();
    assert_eq!(f.look("headboard", 9.0), f.look("headboard", 1.6));
    assert!(!f.look("headboard", 9.0).live);
    f.ask(9.0, json!({ "in": "bedroom", "playing": true })).unwrap();
    assert_eq!(rounded(f.look("headboard", 9.0)).1, [255, 59, 48]);
    assert_eq!(rounded(f.look("headboard", 9.7)).1, [255, 176, 31]);

    f.ask(10.0, json!({ "in": "bedroom", "stop": true })).unwrap();
    assert_eq!(rounded(f.look("headboard", 10.0)), (true, [255, 176, 31], 100, 80));
}

#[test]
fn brightness_of_a_light_and_of_a_room() {
    let mut f = Fixture::new("bright");
    f.ask(0.0, json!({ "in": "left", "bright": 50 })).unwrap();
    assert_eq!(rounded(f.look("left-nightstand", 0.0)).3, 50);
    f.ask(0.0, json!({ "in": "bedroom", "bright": "50%" })).unwrap();
    assert_eq!(rounded(f.look("left-nightstand", 0.0)).3, 25);
    assert_eq!(rounded(f.look("headboard", 0.0)).3, 40);
    f.ask(0.0, json!({ "in": "bedroom", "bright": "+25" })).unwrap();
    assert_eq!(rounded(f.look("headboard", 0.0)).3, 60);
    f.ask(0.0, json!({ "bright": 10 })).unwrap();
    assert_eq!((rounded(f.look("headboard", 0.0)).3, rounded(f.look("hall", 0.0)).3), (8, 10));
    f.ask(0.0, json!({ "in": "hall", "bright": "-50" })).unwrap();
    assert_eq!(rounded(f.look("hall", 0.0)).3, 1, "dimming never turns it off");
}

#[test]
fn on_off_and_colors() {
    let mut f = Fixture::new("onoff");
    f.ask(0.0, json!({ "on": false })).unwrap();
    assert!(!f.look("hall", 0.0).on && !f.look("headboard", 0.0).on);
    f.ask(0.0, json!({ "in": "sides", "color": "blue 30%" })).unwrap();
    assert_eq!(rounded(f.look("right-nightstand", 0.0)), (true, [47, 107, 255], 100, 30));
    assert!(!f.look("headboard", 0.0).on);
    let done = f.ask(0.0, json!({ "in": "headboard & hall", "on": true })).unwrap();
    assert_eq!((done.place.as_str(), done.lights), ("Headboard and Hall", vec!["Headboard".to_string(), "Hall".into()]));
    // Giving a whole room a color ends its groove.
    f.ask(0.0, json!({ "in": "office", "play": "tide" })).unwrap();
    f.ask(0.0, json!({ "in": "office", "color": "red" })).unwrap();
    assert!(!f.home.follows("desk-strip"));
}

#[test]
fn eases_and_goes_back() {
    let mut f = Fixture::new("eases");
    f.ask(0.0, json!({ "in": "hall", "color": "red", "bright": 80 })).unwrap();
    f.ask(10.0, json!({ "in": "hall", "color": "blue", "fade": "4s" })).unwrap();
    assert_eq!(rounded(f.look("hall", 10.0)).1, [255, 59, 48]);
    assert_eq!(rounded(f.look("hall", 12.0)).1, [151, 83, 152]);
    assert!(f.look("hall", 12.0).live && !f.look("hall", 14.1).live);
    assert_eq!(rounded(f.look("hall", 14.1)), (true, [47, 107, 255], 100, 80));

    f.ask(20.0, json!({ "in": "hall", "on": false, "fade": 2 })).unwrap();
    assert_eq!(rounded(f.look("hall", 21.0)), (true, [47, 107, 255], 50, 80));
    assert!(!f.look("hall", 22.1).on);

    // For a while, then back.
    let done = f.ask(30.0, json!({ "in": "hall", "color": "gold", "for": "0.05s" })).unwrap();
    assert!(done.back.is_some());
    assert!(!f.home.tick(f.at(30.0)));
    std::thread::sleep(Duration::from_millis(80));
    assert!(f.home.tick(f.at(31.0)));
    assert!(!f.look("hall", 33.5).on);

    // Changing it in the meantime cancels that.
    f.ask(40.0, json!({ "in": "hall", "color": "gold", "for": 0.05 })).unwrap();
    f.ask(40.0, json!({ "in": "hall", "color": "mint" })).unwrap();
    std::thread::sleep(Duration::from_millis(80));
    assert!(!f.home.tick(f.at(41.0)));
    assert_eq!(rounded(f.look("hall", 41.0)).1, [63, 227, 176]);
}

#[test]
fn plays_once_and_stays_there() {
    let mut f = Fixture::new("once");
    f.ask(0.0, json!({ "in": "office", "play": "sunrise" })).unwrap();
    assert_eq!(rounded(f.look("desk-strip", 0.0)).2, 6);
    assert!(f.look("desk-strip", 600.0).live);
    assert!(!f.home.tick(f.at(600.0)));
    assert!(f.home.tick(f.at(1201.0)));
    assert_eq!(rounded(f.look("desk-strip", 5000.0)), (true, [255, 215, 163], 100, 80));
    assert!(!f.look("desk-strip", 5000.0).live);
}

#[test]
fn themes_for_now_and_switches_from_a_profile() {
    let mut f = Fixture::new("themes");
    f.ask(0.0, json!({ "in": "bedroom", "play": "campfire", "theme": "miami", "as": "guest" })).unwrap();
    f.look("headboard", 0.0);
    assert_eq!(rounded(f.look("headboard", 3.0 + 0.1)), (true, [255, 45, 135], 45, 48));
    assert!(!f.home.store.text(Folder::Grooves, "campfire").unwrap().contains("Miami"));
    f.ask(0.0, json!({ "in": "bedroom", "theme": "" })).unwrap();
    assert_eq!(rounded(f.look("headboard", 3.1)).1, [255, 122, 26]);
}

#[test]
fn mistakes_are_kind() {
    let mut f = Fixture::new("kind");
    let oops = f.ask(0.0, json!({ "in": "bedrom", "on": true })).unwrap_err();
    assert_eq!((oops.message.as_str(), oops.hint.as_str(), oops.fix.as_deref()), ("There’s no light or room called “bedrom”.", "Did you mean bedroom?", Some("bedroom")));
    assert_eq!(f.ask(0.0, json!({ "color": "tael" })).unwrap_err().fix.as_deref(), Some("teal"));
    assert_eq!(f.ask(0.0, json!({ "play": "camp" })).unwrap().groove.as_deref(), Some("Campfire"));
    assert_eq!(f.ask(0.0, json!({ "play": "tide", "in": "left" })).unwrap_err().hint, "Left nightstand is in Bedroom.");
    assert!(f.ask(0.0, json!({ "bright": "loud" })).unwrap_err().hint.contains("1 to 100"));
    for odd in ["slowly", "-5", "inf", "nan", "99999999h"] {
        assert!(f.ask(0.0, json!({ "on": true, "fade": odd })).unwrap_err().hint.contains("--fade 5s"), "{odd}");
        assert!(f.ask(0.0, json!({ "on": true, "for": odd })).unwrap_err().hint.contains("--for 20m"), "{odd}");
    }
    assert!(f.ask(0.0, json!({ "bright": "nan" })).is_err());
}

#[test]
fn adds_renames_and_removes_lights() {
    let mut f = Fixture::new("lights");
    let now = f.start;
    let reach = Reach { kind: Kind::Lifx, model: String::new(), address: "D0:73:D5:01:02:03".into() };
    assert_eq!(f.home.add_light("Hall", &reach, now).unwrap(), "hall-2");
    assert!(f.home.add_light("Again", &reach, now).unwrap_err().message.contains("already here as Hall 2"));
    f.ask(0.0, json!({ "in": "left", "color": "teal 30%" })).unwrap();
    assert_eq!(f.home.rename_light("left-nightstand", "Window side", now).unwrap(), "window-side");
    assert_eq!(rounded(f.look("window-side", 0.0)), (true, [18, 196, 189], 100, 30));
    assert!(f.home.store.text(Folder::Rooms, "bedroom").unwrap().contains("nightstand at 24 --> Window side"));
    assert!(f.home.store.text(Folder::Profiles, "home").unwrap().contains("sides = Window side & right"));
    let line = f.home.profile.groups[0].1.clone();
    assert_eq!(line, vec!["window-side", "right-nightstand"]);
    f.home.remove_light("headboard", now).unwrap();
    assert_eq!(f.home.rooms[0].lights, vec!["window-side", "right-nightstand"]);
    assert!(f.home.light("headboard").is_none());
}

#[test]
fn keeps_and_starts_grooves() {
    let mut f = Fixture::new("keeps");
    let now = f.start;
    f.ask(0.0, json!({ "in": "bedroom", "color": "warm white 40%" })).unwrap();
    f.ask(0.0, json!({ "in": "headboard", "color": "#102030" })).unwrap();
    f.home.keep("Reading", Some("bedroom"), now).unwrap();
    assert_eq!(f.home.store.text(Folder::Grooves, "reading").unwrap(), "groove Reading\n\none = #102030 40%\ntwo = warm white 40%\n\nstill 1 | one |\nstill 2 | two |\n\nstill 1 --> Headboard\nstill 2 --> Left nightstand & Right nightstand\n");
    f.ask(0.0, json!({ "in": "bedroom", "play": "reading" })).unwrap();
    assert_eq!(rounded(f.look("right-nightstand", 3.0)).2, 40);
    assert!(!f.look("headboard", 3.0).live, "a groove that holds still is only sent once");

    f.ask(0.0, json!({ "in": "bedroom", "play": "tide", "theme": "ember" })).unwrap();
    f.home.keep("Warm tide", Some("bedroom"), now).unwrap();
    assert!(f.home.store.text(Folder::Grooves, "warm-tide").unwrap().starts_with("groove Warm tide\ntheme Ember\ntempo 44\n"));

    assert_eq!(f.home.new_groove("Rain", Some("flicker"), now).unwrap(), "rain");
    assert!(f.home.store.text(Folder::Grooves, "rain").unwrap().starts_with("groove Rain\ntempo 140\n"));
    assert_eq!(f.home.new_groove("Rain", None, now).unwrap(), "rain-2");
    let problems = crate::lang::groove::Groove::read(f.home.store.text(Folder::Grooves, "rain-2").unwrap(), &f.home.names(&f.home.rooms[0])).problems;
    assert_eq!(problems, vec![]);
}

#[test]
fn files_are_named_after_their_titles() {
    let mut f = Fixture::new("tidy");
    let now = f.start;
    f.home.change_home(|text| format!("{text}# sunset --> Campfire --> bedroom\n9 pm --> tide\n"), now).unwrap();
    f.ask(0.0, json!({ "in": "bedroom", "play": "campfire" })).unwrap();
    let text = f.home.store.text(Folder::Grooves, "campfire").unwrap().replace("groove Campfire", "groove Bonfire night");
    f.home.write_file(Folder::Grooves, "campfire", &text, now).unwrap();
    assert_eq!(f.home.tidy(Folder::Grooves, "campfire", now).unwrap(), "bonfire-night");
    assert!(f.home.store.text(Folder::Grooves, "campfire").is_none());
    assert!(f.look("headboard", 0.1).live, "it keeps playing under its new name");
    assert!(f.home.store.text(Folder::Profiles, "home").unwrap().contains("# sunset --> Bonfire night --> bedroom\n9 pm --> tide\n"));
    assert_eq!(f.home.tidy(Folder::Grooves, "bonfire-night", now).unwrap(), "bonfire-night");
    let room = f.home.store.text(Folder::Rooms, "office").unwrap().replace("Office", "Studio");
    f.ask(0.0, json!({ "in": "office", "play": "tide" })).unwrap();
    f.home.write_file(Folder::Rooms, "office", &room, now).unwrap();
    assert_eq!(f.home.tidy(Folder::Rooms, "office", now).unwrap(), "studio");
    assert!(f.home.follows("desk-strip"));
}

#[test]
fn a_room_and_a_light_can_share_a_name() {
    let mut f = Fixture::new("share");
    f.home.write_file(Folder::Rooms, "hall", "room Hall\nlamp at 50 --> Desk strip\n", f.start).unwrap();
    assert_eq!(f.ask(0.0, json!({ "in": "hall", "on": true })).unwrap().lights, vec!["Desk strip"]);
    assert_eq!(f.ask(0.0, json!({ "in": "light:hall", "on": true })).unwrap().lights, vec!["Hall"]);
    assert_eq!(f.ask(0.0, json!({ "in": "room:bedroom", "on": true })).unwrap().lights.len(), 3);
}

#[test]
fn remembers_after_a_restart() {
    let mut f = Fixture::new("restart");
    f.ask(0.0, json!({ "in": "hall", "color": "teal", "bright": 30 })).unwrap();
    f.ask(0.0, json!({ "in": "bedroom", "play": "campfire" })).unwrap();
    f.home.save(f.at(1.6));
    let now = Instant::now();
    let again = Home::open(Store::open(&f.root).unwrap(), now);
    assert_eq!(rounded(again.look("hall", now)), (true, [18, 196, 189], 100, 30));
    assert_eq!(rounded(again.look("headboard", now)).1, [255, 59, 48], "it carries on in the middle of the groove");
}

#[test]
fn shows_which_light_it_is() {
    let mut f = Fixture::new("blink");
    f.ask(0.0, json!({ "in": "hall", "on": false })).unwrap();
    f.ask(1.0, json!({ "in": "hall", "blink": true })).unwrap();
    assert_eq!((f.look("hall", 1.1).tone, f.look("hall", 1.5).tone, f.look("hall", 1.9).tone), (1.0, 0.0, 1.0));
    assert!(!f.look("hall", 3.6).on && !f.look("hall", 3.6).live);
}
