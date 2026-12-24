//! Intermediate representation between AST and LLVM.
//! Stub for Stage 1.

#[derive(Debug, Clone)]
pub struct IrModule {
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone)]
pub struct IrFunction {
    pub name: String,
    pub body: Vec<IrInstruction>,
}

#[derive(Debug, Clone)]
pub enum IrInstruction {
    // placeholder
    Nop,
}
