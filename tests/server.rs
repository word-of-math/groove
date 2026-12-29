//! The web side of the server: who may change things, what it serves, and how news travels.

mod help;

use help::{Groove, eventually};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::channel;
use std::time::Duration;

const NO_BLUETOOTH: (&str, &str) = ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere");

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().proxy(None).http_status_as_error(false).build().into()
}

#[test]
fn other_websites_cant_change_anything() {
    let groove = Groove::start("origin", &[], &[NO_BLUETOOTH]);
    let url = format!("http://127.0.0.1:{}/api/files/grooves/evil", groove.port);
    let put = |origin: &str| agent().put(&url).header("origin", origin).send("groove Evil\n").unwrap().status().as_u16();
    assert_eq!(put("https://example.com"), 403);
    assert!(groove.file("grooves/evil.groove").is_empty());
    assert_eq!(put(&format!("http://127.0.0.1:{}", groove.port)), 200);
    // Behind a proxy that keeps the original name in a header.
    let proxied = agent().put(&url).header("origin", "https://groove.example.net").header("x-forwarded-host", "groove.example.net").send("groove Fine\n").unwrap();
    assert_eq!(proxied.status().as_u16(), 200);
}

#[test]
fn files_stay_in_their_folder() {
    let groove = Groove::start("paths", &[], &[NO_BLUETOOTH]);
    for path in ["grooves/..%2F..%2Fetc", "grooves/.hidden", "nothing/tide", "grooves/a%20b"] {
        assert_eq!(groove.write(&format!("/api/files/{path}"), "oops")["message"], "There’s no such file.", "{path}");
    }
    assert_eq!(groove.delete("/api/files/profiles/home")["message"], "home.profile has to stay.");
    assert_eq!(groove.get("/api/files/grooves/missing")["message"], "There’s no groove called “missing”.");
    assert_eq!(groove.get("/api/elsewhere")["message"], "There’s nothing here.");
}

#[test]
fn serves_the_app() {
    let groove = Groove::start("pages", &[], &[NO_BLUETOOTH]);
    let get = |path: &str| agent().get(format!("http://127.0.0.1:{}{path}", groove.port)).call().unwrap();
    for path in ["/", "/grooves/tide", "/rooms/bedroom/arrange"] {
        assert!(get(path).body_mut().read_to_string().unwrap().contains("<title>Groove</title>"), "{path}");
    }
    let page = get("/src/app.js");
    assert_eq!(page.headers()["content-type"], "text/javascript; charset=utf-8");
    let tag = page.headers()["etag"].clone();
    let again = agent().get(format!("http://127.0.0.1:{}/src/app.js", groove.port)).header("if-none-match", tag).call().unwrap();
    assert_eq!(again.status().as_u16(), 304);
    assert_eq!(get("/src/nothing.js").status().as_u16(), 404);
    // Every file the page asks for is really there.
    let page = get("/").body_mut().read_to_string().unwrap() + &get("/app.css").body_mut().read_to_string().unwrap();
    for path in page.split(['"', '(', ')']).filter(|part| part.starts_with('/') && part.contains('.')) {
        assert_eq!(get(path).status().as_u16(), 200, "{path}");
    }
}

#[test]
fn news_comes_right_away_and_only_once() {
    let groove = Groove::start("news", &[("home.profile", "Lamp = Pretend a:1\n")], &[NO_BLUETOOTH]);
    let (tell, told) = channel::<Value>();
    let url = format!("http://127.0.0.1:{}/api/events", groove.port);
    std::thread::spawn(move || {
        let answer = agent().get(url).call().unwrap();
        assert_eq!(answer.headers()["x-accel-buffering"], "no");
        let reader: Box<dyn Read> = Box::new(answer.into_body().into_reader());
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if let Some(data) = line.strip_prefix("data: ") && tell.send(serde_json::from_str(data).unwrap()).is_err() {
                return;
            }
        }
    });
    let next = || told.recv_timeout(Duration::from_secs(3));
    assert!(next().unwrap()["files"]["grooves"].is_array());
    eventually("quiet", || told.recv_timeout(Duration::from_millis(400)).is_err());
    groove.ask(json!({ "in": "lamp", "color": "teal" }));
    let news = next().unwrap();
    assert_eq!((news["live"]["lights"][0]["color"].as_str(), news["files"].is_null()), (Some("#12c4bd"), true), "files only come along when they change");
    // Twenty changes in a row arrive as a few, and the last one is right.
    (1..=20).for_each(|n| drop(groove.ask(json!({ "in": "lamp", "bright": n }))));
    let mut heard = vec![];
    while let Ok(news) = told.recv_timeout(Duration::from_millis(500)) {
        heard.push(news["live"]["lights"][0]["level"].as_f64().unwrap());
    }
    assert!(heard.len() < 15 && heard.last() == Some(&20.0), "{heard:?}");
    groove.write("/api/files/grooves/new", "groove New\n");
    assert!(next().unwrap()["files"]["grooves"].is_array());
}
