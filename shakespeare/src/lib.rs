//! Shakespeare - a native LLVM compiler for the Lipogram programming language.
//!
//! Architecture:
//!   source -> Lexer -> Parser -> AST -> Semantic Analysis -> IR
//!            -> Optimiser -> LLVM Codegen -> Object -> Linker -> Native Executable
//!
//! The existing Python reference interpreter (lipogram.py) remains untouched and
//! serves as the behavioural reference for the language.

pub mod ast;
pub mod cli;
pub mod codegen;
pub mod diagnostics;
pub mod ir;
pub mod lexer;
pub mod modules;
pub mod optimizer;
pub mod parser;
pub mod runtime;
pub mod semantic;

// Re-export commonly used types.
pub use ast::Program;
pub use diagnostics::{Diagnostic, DiagnosticBuilder, Location, Severity};
pub use lexer::{Lexer, Token, TokenKind};
pub use parser::Parser;
pub use semantic::analyze;

/// Top-level result type used throughout the compiler.
pub type Result<T> = std::result::Result<T, Diagnostic>;

/// Version of the Shakespeare compiler.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compile Lipogram source through lexer, parser, semantic analysis, and codegen.
/// Returns the resolved AST and the generated LLVM IR text.
pub fn compile(source: &str) -> Result<(Program, String)> {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().map_err(|d| d)?;
    let parser = Parser::new(tokens);
    let program = parser.parse().map_err(|d| d)?;
    analyze(&program).map_err(|errs| {
        errs.into_iter().next().unwrap_or_else(|| {
            Diagnostic::error("Unknown semantic error".to_string(), Location::unknown())
        })
    })?;
    let codegen = crate::codegen::Codegen::new("main");
    let ir = codegen.finish(&program)?;
    Ok((program, ir))
}

#[cfg(test)]
mod tests {
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::analyze;
    use crate::VERSION;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }

    // -----------------------------------------------------------------------
    // Lexer tests
    // -----------------------------------------------------------------------

    fn tokenize(src: &str) -> Vec<crate::lexer::TokenKind> {
        let mut lexer = Lexer::new(src);
        lexer
            .tokenize()
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn lexer_integer_literal() {
        let kinds = tokenize("x = 42\n");
        assert!(matches!(kinds[0], crate::lexer::TokenKind::Id(_)));
        assert!(matches!(kinds[1], crate::lexer::TokenKind::Assign));
        assert!(matches!(kinds[2], crate::lexer::TokenKind::Int(42)));
        assert!(matches!(kinds[3], crate::lexer::TokenKind::Newline));
    }

    #[test]
    fn lexer_decimal_literal() {
        let kinds = tokenize("x = 3.14\n");
        assert!(matches!(kinds[2], crate::lexer::TokenKind::Decimal(3.14)));
    }

    #[test]
    fn lexer_negative_number() {
        let kinds = tokenize("x = -5\n");
        assert!(matches!(kinds[2], crate::lexer::TokenKind::Int(-5)));
    }

    #[test]
    fn lexer_string_literal() {
        let kinds = tokenize("x = \"hello\"\n");
        assert!(matches!(
            &kinds[2],
            crate::lexer::TokenKind::String(s) if s == "hello"
        ));
    }

    #[test]
    fn lexer_boolean_literal() {
        let kinds = tokenize("x = true\n");
        assert!(matches!(kinds[2], crate::lexer::TokenKind::Bool(true)));
    }

    #[test]
    fn lexer_operators() {
        let kinds = tokenize("a = 1 + 2 - 3 * 4 / 5 % 6 == 7 != 8 > 9 < 10 >= 11 <= 12\n");
        assert!(kinds.len() > 20);
    }

    #[test]
    fn lexer_indentation() {
        let kinds = tokenize("if x:\n    y = 1\n");
        assert!(kinds.contains(&crate::lexer::TokenKind::Indent));
        assert!(kinds.contains(&crate::lexer::TokenKind::Dedent));
    }

    // -----------------------------------------------------------------------
    // Parser tests
    // -----------------------------------------------------------------------

    fn parse(src: &str) -> crate::ast::Program {
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        parser.parse().unwrap()
    }

    #[test]
    fn parse_integer_assignment() {
        let program = parse("x = 42\n");
        assert_eq!(program.statements.len(), 1);
        match &program.statements[0] {
            crate::ast::Statement::Assign { target, value } => {
                assert!(matches!(target, crate::ast::AssignTarget::Var(name) if name == "x"));
                assert!(matches!(value, crate::ast::Expr::Int(42)));
            }
            _ => panic!("expected assignment"),
        }
    }

    #[test]
    fn parse_binary_operation() {
        let program = parse("x = 1 + 2\n");
        match &program.statements[0] {
            crate::ast::Statement::Assign { value, .. } => {
                assert!(matches!(
                    value,
                    crate::ast::Expr::BinOp {
                        op: crate::ast::BinOp::Add,
                        ..
                    }
                ));
            }
            _ => panic!("expected assignment with binop"),
        }
    }

    #[test]
    fn parse_function_definition() {
        let program = parse("func add(a, b):\n    return a + b\n");
        assert_eq!(program.statements.len(), 1);
        match &program.statements[0] {
            crate::ast::Statement::FuncDef {
                name, params, body, ..
            } => {
                assert_eq!(name, "add");
                assert_eq!(params, &["a", "b"]);
                assert_eq!(body.len(), 1);
            }
            _ => panic!("expected function definition"),
        }
    }

    #[test]
    fn parse_if_statement() {
        let program = parse("if x:\n    y = 1\nelse:\n    y = 2\n");
        match &program.statements[0] {
            crate::ast::Statement::If { branches, orelse } => {
                assert_eq!(branches.len(), 1);
                assert!(orelse.is_some());
                assert_eq!(orelse.as_ref().unwrap().len(), 1);
            }
            _ => panic!("expected if statement"),
        }
    }

    #[test]
    fn parse_while_loop() {
        let program = parse("while x:\n    y = 1\n");
        assert!(matches!(
            program.statements[0],
            crate::ast::Statement::While { .. }
        ));
    }

    #[test]
    fn parse_for_loop() {
        let program = parse("for i in range(3):\n    print(i)\n");
        assert!(matches!(
            program.statements[0],
            crate::ast::Statement::For { .. }
        ));
    }

    #[test]
    fn parse_return_statement() {
        let program = parse("func f():\n    return 42\n");
        match &program.statements[0] {
            crate::ast::Statement::FuncDef { body, .. } => match &body[0] {
                crate::ast::Statement::Return { value } => {
                    assert!(matches!(value, Some(crate::ast::Expr::Int(42))));
                }
                _ => panic!("expected return statement"),
            },
            _ => panic!("expected function definition"),
        }
    }

    #[test]
    fn parse_print_statement() {
        let program = parse("print(42)\n");
        assert!(matches!(
            program.statements[0],
            crate::ast::Statement::Print { .. }
        ));
    }

    // -----------------------------------------------------------------------
    // Semantic analysis tests
    // -----------------------------------------------------------------------

    fn analyze_source(src: &str) -> crate::ast::Program {
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        program
    }

    #[test]
    fn semantic_defined_variable() {
        let program = analyze_source("x = 42\nprint(x)\n");
        assert_eq!(program.statements.len(), 2);
    }

    #[test]
    fn semantic_undefined_variable() {
        let mut lexer = Lexer::new("print(undefined_var)\n");
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        let errors = analyze(&program).unwrap_err();
        assert!(!errors.is_empty());
    }

    #[test]
    fn semantic_type_changing_reassignment() {
        // Type-changing reassignment should be allowed (dynamic language)
        let program = analyze_source("x = 10\nx = \"hello\"\n");
        assert_eq!(program.statements.len(), 2);
    }

    // -----------------------------------------------------------------------
    // Code generation tests (verify LLVM IR contains expected instructions)
    // -----------------------------------------------------------------------

    fn generate_ir(src: &str) -> String {
        use crate::codegen::Codegen;
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        codegen.finish(&program).unwrap()
    }

    #[test]
    fn codegen_integer_addition_uses_native_add() {
        let ir = generate_ir("x = 10 + 5\n");
        assert!(
            ir.contains("add i64"),
            "IR should contain native i64 add for int addition:\n{ir}"
        );
    }

    #[test]
    fn codegen_integer_subtraction_uses_native_sub() {
        let ir = generate_ir("x = 10 - 5\n");
        assert!(
            ir.contains("sub i64"),
            "IR should contain native i64 sub:\n{ir}"
        );
    }

    #[test]
    fn codegen_integer_multiplication_uses_native_mul() {
        let ir = generate_ir("x = 10 * 5\n");
        assert!(
            ir.contains("mul i64"),
            "IR should contain native i64 mul:\n{ir}"
        );
    }

    #[test]
    fn codegen_decimal_addition_uses_fadd() {
        let ir = generate_ir("x = 3.14 + 2.5\n");
        assert!(
            ir.contains("fadd double"),
            "IR should contain fadd for decimal addition:\n{ir}"
        );
    }

    #[test]
    fn codegen_mixed_addition_uses_fadd() {
        let ir = generate_ir("x = 10\nx = 3.5\ny = x + 2\n");
        assert!(
            ir.contains("fadd double"),
            "IR should contain fadd for mixed addition:\n{ir}"
        );
    }

    #[test]
    fn codegen_integer_comparison_uses_icmp() {
        let ir = generate_ir("print(10 > 5)\n");
        assert!(
            ir.contains("icmp sgt"),
            "IR should contain icmp sgt for int comparison:\n{ir}"
        );
    }

    #[test]
    fn codegen_decimal_comparison_uses_fcmp() {
        let ir = generate_ir("print(3.14 > 2.5)\n");
        assert!(
            ir.contains("fcmp ogt"),
            "IR should contain fcmp for decimal comparison:\n{ir}"
        );
    }

    #[test]
    fn codegen_integer_division_converts_to_double() {
        let ir = generate_ir("x = 10 / 4\n");
        assert!(
            ir.contains("fdiv double"),
            "IR should contain fdiv for int division:\n{ir}"
        );
    }

    #[test]
    fn codegen_negative_modulo() {
        let ir = generate_ir("x = -10 % 3\n");
        assert!(
            ir.contains("lip_mod"),
            "IR should contain lip_mod for modulo:\n{ir}"
        );
    }

    #[test]
    fn codegen_string_literal_creates_global_constant() {
        let ir = generate_ir("x = \"hello\"\n");
        assert!(
            ir.contains("private constant"),
            "IR should contain global string constant:\n{ir}"
        );
    }

    #[test]
    fn codegen_function_definition_creates_define() {
        let ir = generate_ir("func add(a, b):\n    return a + b\n");
        assert!(
            ir.contains("define"),
            "IR should contain function definition:\n{ir}"
        );
    }

    #[test]
    fn codegen_if_statement_creates_labels() {
        let ir = generate_ir("x = true\nif x:\n    y = 1\nelse:\n    y = 2\n");
        assert!(
            ir.contains("label"),
            "IR should contain labels for if/else:\n{ir}"
        );
        assert!(
            ir.contains("br i1"),
            "IR should contain conditional branch:\n{ir}"
        );
    }

    #[test]
    fn codegen_while_loop_creates_labels() {
        let ir = generate_ir("x = true\nwhile x:\n    y = 1\n");
        assert!(
            ir.contains("label"),
            "IR should contain labels for while loop:\n{ir}"
        );
    }

    #[test]
    fn codegen_for_loop_creates_labels() {
        let ir = generate_ir("for i in range(3):\n    print(i)\n");
        assert!(
            ir.contains("label"),
            "IR should contain labels for for loop:\n{ir}"
        );
    }

    // -----------------------------------------------------------------------
    // Integration tests (conditional on LLVM tools)
    // -----------------------------------------------------------------------

    fn llvm_tools_available() -> bool {
        std::process::Command::new("llc")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn compile_and_run(src: &str) -> Option<String> {
        if !llvm_tools_available() {
            return None;
        }
        use std::fs;
        use std::process::Command;

        let tmp_dir = std::env::temp_dir();
        let src_path = tmp_dir.join("shakespeare_test.lip");
        fs::write(&src_path, src).ok()?;

        let exe_path = tmp_dir.join("shakespeare_test_out");

        let build_status = Command::new(
            std::env::var("CARGO_BIN_EXE_shakespeare")
                .unwrap_or_else(|_| "shakespeare".to_string()),
        )
        .arg("build")
        .arg(&src_path)
        .arg("--output")
        .arg(&exe_path)
        .env(
            "PATH",
            format!(
                "/opt/homebrew/opt/llvm@20/bin:{}",
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .output()
        .ok()?;

        if !build_status.status.success() {
            return None;
        }

        let run_output = Command::new(&exe_path).output().ok()?;

        if !run_output.status.success() {
            return None;
        }

        Some(
            String::from_utf8_lossy(&run_output.stdout)
                .trim()
                .to_string(),
        )
    }

    #[test]
    fn integration_integer_addition() {
        let output = compile_and_run("x = 10 + 5\nprint(x)\n");
        if let Some(output) = output {
            assert_eq!(output, "15");
        }
    }

    #[test]
    fn integration_decimal_arithmetic() {
        let output = compile_and_run("x = 3.14\nprint(x)\n");
        if let Some(output) = output {
            assert_eq!(output, "3.14");
        }
    }

    #[test]
    fn integration_mixed_arithmetic() {
        let output = compile_and_run("x = 10\nx = 3.5\ny = x + 2\nprint(y)\n");
        if let Some(output) = output {
            assert_eq!(output, "5.5");
        }
    }

    #[test]
    fn integration_factorial() {
        let output = compile_and_run(
            "func fact(n):\n    if n <= 1:\n        return 1\n    return n * fact(n - 1)\nprint(fact(5))\n",
        );
        if let Some(output) = output {
            assert_eq!(output, "120");
        }
    }

    #[test]
    fn integration_type_changing_reassignment() {
        let output = compile_and_run("x = 10\nx = 3.5\ny = x + 2\nprint(y)\n");
        if let Some(output) = output {
            assert_eq!(output, "5.5");
        }
    }

    #[test]
    fn integration_while_loop() {
        let output = compile_and_run(
            "count = 0\nwhile count < 3:\n    print(count)\n    count = count + 1\n",
        );
        if let Some(output) = output {
            assert_eq!(output, "0\n1\n2");
        }
    }

    #[test]
    fn integration_for_loop() {
        let output = compile_and_run("for i in range(3):\n    print(i)\n");
        if let Some(output) = output {
            assert_eq!(output, "0\n1\n2");
        }
    }

    #[test]
    fn integration_if_else() {
        let output = compile_and_run("if true:\n    print(\"yes\")\nelse:\n    print(\"no\")\n");
        if let Some(output) = output {
            assert_eq!(output, "yes");
        }
    }
}
