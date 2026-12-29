//! Colored terminal output helpers for lithogram_doctor.
//!
//! Colours are emitted when stdout is a terminal and `NO_COLOR` is not set.
//! A `--no-colour` flag forces plain output.

use std::env;
use std::io::{self, Write};

/// Whether ANSI colour codes should be emitted.
pub struct Colour {
    enabled: bool,
}

impl Colour {
    pub fn new(force: bool) -> Self {
        let no_color = env::var("NO_COLOR").is_ok();
        let dumb_term = env::var("TERM").map(|t| t == "dumb").unwrap_or(false);
        Self {
            enabled: force && !no_color && !dumb_term,
        }
    }

    fn code(&self, s: &str) -> String {
        if self.enabled {
            s.to_string()
        } else {
            String::new()
        }
    }

    /// Wrap text in bold.
    pub fn bold(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[1m"), text)
    }

    /// Wrap text in green (success).
    pub fn green(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[32m"), text)
    }

    /// Wrap text in red (failure).
    pub fn red(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[31m"), text)
    }

    /// Wrap text in yellow (warning).
    pub fn yellow(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[33m"), text)
    }

    /// Wrap text in blue (information).
    pub fn blue(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[34m"), text)
    }

    /// Wrap text in muted gray.
    pub fn muted(&self, text: &str) -> String {
        format!("{}{}\x1b[0m", self.code("\x1b[90m"), text)
    }

    /// Write a line to stdout, flushing immediately.
    pub fn writeln(&self, text: &str) {
        let _ = writeln!(io::stdout(), "{text}");
        let _ = io::stdout().flush();
    }

    /// Write text to stdout without a trailing newline, flushing immediately.
    pub fn write(&self, text: &str) {
        let _ = write!(io::stdout(), "{text}");
        let _ = io::stdout().flush();
    }
}

impl Default for Colour {
    fn default() -> Self {
        // Detect if stdout is a terminal
        let is_terminal = atty_check();
        Self {
            enabled: is_terminal,
        }
    }
}

/// Simple terminal detection without the `atty` crate.
fn atty_check() -> bool {
    // If NO_COLOR is set, never use colour.
    if env::var("NO_COLOR").is_ok() {
        return false;
    }
    // If FORCE_COLOR is set, always use colour.
    if env::var("FORCE_COLOR").is_ok() {
        return true;
    }
    // If TERM is "dumb", no colour.
    if env::var("TERM").map(|t| t == "dumb").unwrap_or(false) {
        return false;
    }
    // Otherwise assume colour is OK (most modern terminals support ANSI).
    true
}
