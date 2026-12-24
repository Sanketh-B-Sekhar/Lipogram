//! Optimisation pipeline (constant folding, DCE, inlining, etc.).
//! Stub for Stage 1.

use crate::ir::IrModule;

pub struct Optimiser;

impl Optimiser {
    pub fn new() -> Self {
        Self
    }

    pub fn optimise(&self, _module: &mut IrModule) {
        // TODO: implement optimisation passes
    }
}
