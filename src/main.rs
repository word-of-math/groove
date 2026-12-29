//! Groove: smart lights that play patterns you write by hand.
//!
//! `groove serve` is the server. Everything else is a command that talks to it.

mod cli;
mod home;
#[cfg(test)]
mod home_tests;
mod lang;
mod lights;
mod server;
mod store;
mod web;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    if !args.peek().is_some_and(|word| ["serve", "server"].contains(&word.as_str())) {
        return cli::run(args);
    }
    match server::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
