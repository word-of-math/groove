//! Asking other machines for things over HTTP.

use serde_json::Value;
use std::time::Duration;
use ureq::Agent;

/// For things on the local network, so it never goes through a proxy and never waits long.
pub fn agent(patience: Duration) -> Agent {
    Agent::config_builder().timeout_global(Some(patience)).proxy(None).build().into()
}

/// Send JSON if there is some, and read what comes back. Runs on the side, so nothing else waits.
pub async fn json(address: String, token: Option<String>, body: Option<Value>) -> Result<Value, ureq::Error> {
    let ask = move || {
        let agent = agent(Duration::from_secs(4));
        let secret = token.map(|token| format!("Bearer {token}"));
        let mut answer = match &body {
            Some(body) => {
                let ask = agent.post(&address);
                if let Some(secret) = &secret { ask.header("Authorization", secret) } else { ask }.send_json(body)?
            }
            None => {
                let ask = agent.get(&address);
                if let Some(secret) = &secret { ask.header("Authorization", secret) } else { ask }.call()?
            }
        };
        answer.body_mut().with_config().limit(20 * 1024 * 1024).read_json()
    };
    tokio::task::spawn_blocking(ask).await.unwrap_or(Err(ureq::Error::ConnectionFailed))
}
