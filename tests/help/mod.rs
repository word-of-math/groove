//! Starts the real program with everything around it pretended, and talks to it like the app does.
#![allow(dead_code)]

use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

pub struct Groove {
    pub port: u16,
    pub root: PathBuf,
    program: Child,
}

impl Groove {
    /// Every test gets its own port and folder.
    pub fn start(name: &str, files: &[(&str, &str)], settings: &[(&str, &str)]) -> Groove {
        let root = std::env::temp_dir().join(format!("groove-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        Groove::open(root, settings)
    }

    pub fn open(root: PathBuf, settings: &[(&str, &str)]) -> Groove {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let program = Command::new(env!("CARGO_BIN_EXE_groove"))
            .arg("serve")
            .env("GROOVE_HOME", &root)
            .env("GROOVE_PORT", port.to_string())
            .env("GROOVE_LISTEN", "127.0.0.1")
            .env_remove("HA_URL")
            .envs(settings.iter().copied())
            .spawn()
            .unwrap();
        let groove = Groove { port, root, program };
        eventually("the server to start", || groove.try_get("/api/home").is_some());
        groove
    }

    /// Ask it to stop, the way Docker does, and keep its folder.
    pub fn stop(mut self) -> PathBuf {
        Command::new("kill").arg(self.program.id().to_string()).status().unwrap();
        let ended = Instant::now();
        while self.program.try_wait().unwrap().is_none() {
            assert!(ended.elapsed() < Duration::from_secs(8), "it didn't stop when asked");
            std::thread::sleep(Duration::from_millis(20));
        }
        self.root.clone()
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder().proxy(None).http_status_as_error(false).timeout_global(Some(Duration::from_secs(10))).build().into()
    }

    pub fn try_get(&self, path: &str) -> Option<Value> {
        Groove::agent().get(self.url(path)).call().ok()?.body_mut().read_json().ok()
    }

    pub fn get(&self, path: &str) -> Value {
        self.try_get(path).unwrap_or_else(|| panic!("no answer from {path}"))
    }

    pub fn post(&self, path: &str, body: Value) -> Value {
        Groove::agent().post(self.url(path)).send_json(body).unwrap().body_mut().read_json().unwrap()
    }

    pub fn put(&self, path: &str, body: Value) -> Value {
        Groove::agent().put(self.url(path)).send_json(body).unwrap().body_mut().read_json().unwrap()
    }

    pub fn write(&self, path: &str, text: &str) -> Value {
        Groove::agent().put(self.url(path)).send(text).unwrap().body_mut().read_json().unwrap()
    }

    pub fn delete(&self, path: &str) -> Value {
        Groove::agent().delete(self.url(path)).call().unwrap().body_mut().read_json().unwrap()
    }

    pub fn ask(&self, what: Value) -> Value {
        let done = self.post("/api/ask", what.clone());
        assert!(done["message"].is_null(), "{what} was refused: {done}");
        done
    }

    pub fn light(&self, id: &str) -> Value {
        self.get("/api/home")["live"]["lights"].as_array().unwrap().iter().find(|light| light["id"] == id).cloned().unwrap_or(json!(null))
    }

    pub fn file(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap_or_default()
    }
}

impl Drop for Groove {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

pub fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    within(Duration::from_secs(20), what, &mut check);
}

pub fn within(long: Duration, what: &str, check: &mut dyn FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < long, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}
