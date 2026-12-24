//! Module resolution and loading (Lipogram .lipo and native modules).
//! Stub for Stage 1.

use crate::diagnostics::Diagnostic;

pub struct ModuleLoader;

impl ModuleLoader {
    pub fn new() -> Self {
        Self
    }

    pub fn load(&self, _name: &str) -> Result<(), Diagnostic> {
        Err(Diagnostic::error(
            "module loading not yet implemented".to_string(),
            crate::diagnostics::Location::unknown(),
        ))
    }
}

pub type Result<T, E> = std::result::Result<T, E>;
