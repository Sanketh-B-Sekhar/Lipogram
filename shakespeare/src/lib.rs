//! Shakespeare - a native LLVM compiler for the Lipogram programming language.
//!
//! Architecture:
//!   source -> Lexer -> Parser -> AST -> Semantic Analysis -> IR
//!            -> Optimiser -> LLVM Codegen -> Object -> Linker -> Native Executable
//!
//! All testing is done via Rust/Cargo. See tests/ directory for integration
//! and benchmark tests.

pub mod ast;
pub mod cli;
pub mod codegen;
pub mod diagnostics;
pub mod lexer;
pub mod modules;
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
    use crate::codegen::Codegen;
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
    fn codegen_integer_division_uses_runtime() {
        let ir = generate_ir("x = 10 / 4\n");
        assert!(
            ir.contains("lip_div"),
            "IR should call lip_div for int division (enables zero-divisor check):\n{ir}"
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
    // Regression tests for Phase 9.1 correctness fixes
    // -----------------------------------------------------------------------

    // Lexer: infix minus should not be treated as a negative number
    #[test]
    fn lexer_infix_minus_is_binary_operator() {
        let kinds = tokenize("x = 10-3\n");
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, crate::lexer::TokenKind::Minus)),
            "10-3 should tokenize Int(10), Minus, Int(3): {:?}",
            kinds
        );
        // The two Int tokens should be at positions 2 and 4 (with Minus at 3)
        let int_positions: Vec<usize> = kinds
            .iter()
            .enumerate()
            .filter_map(|(i, k)| match k {
                crate::lexer::TokenKind::Int(_) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(int_positions, vec![2, 4]);
        // Verify there's a Minus between them
        assert!(matches!(kinds[3], crate::lexer::TokenKind::Minus));
    }

    // Lexer: unary negative number still works at expression start
    #[test]
    fn lexer_unary_negative_still_works() {
        let kinds = tokenize("x = -5\n");
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, crate::lexer::TokenKind::Int(-5))),
            "x = -5 should tokenize Int(-5): {:?}",
            kinds
        );
    }

    // Lexer: negative number after operator still works
    #[test]
    fn lexer_negative_after_operator() {
        let kinds = tokenize("x = 10+-3\n");
        let ints: Vec<(usize, i64)> = kinds
            .iter()
            .enumerate()
            .filter_map(|(i, k)| match k {
                crate::lexer::TokenKind::Int(v) => Some((i, *v)),
                _ => None,
            })
            .collect();
        assert_eq!(ints, vec![(2, 10), (4, -3)]);
    }

    // Codegen: division routes through runtime for zero-divisor check
    #[test]
    fn codegen_division_uses_runtime() {
        let ir = generate_ir("x = 10 / 4\n");
        assert!(
            ir.contains("lip_div"),
            "Division should call lip_div runtime: {ir}"
        );
    }

    // Codegen: modulo routes through runtime
    #[test]
    fn codegen_modulo_uses_runtime() {
        let ir = generate_ir("x = 10 % 3\n");
        assert!(
            ir.contains("lip_mod"),
            "Modulo should call lip_mod runtime: {ir}"
        );
    }

    // Semantic: top-level return is rejected
    #[test]
    fn semantic_top_level_return_rejected() {
        let mut lexer = Lexer::new("return 42\n");
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        let errors = analyze(&program).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains("return")),
            "Top-level return should error: {:?}",
            errors
        );
    }

    // Semantic: return inside function is accepted
    #[test]
    fn semantic_return_in_function_accepted() {
        let src = "func f():\n    return 1\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        assert!(analyze(&program).is_ok());
    }

    // Codegen: unreachable code after return is rejected
    #[test]
    fn codegen_unreachable_after_return_rejected() {
        let src = "func f():\n    return 1\n    print(2)\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        let result = codegen.finish(&program);
        assert!(
            result.is_err(),
            "Codegen should reject unreachable code after return"
        );
    }

    // Codegen: break outside loop is rejected
    #[test]
    fn codegen_break_outside_loop_rejected() {
        let src = "break\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        let result = codegen.finish(&program);
        assert!(result.is_err(), "Codegen should reject break outside loop");
    }

    // Codegen: break inside loop is accepted
    #[test]
    fn codegen_break_inside_loop_accepted() {
        let src = "for i in range(3):\n    break\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        let result = codegen.finish(&program);
        assert!(
            result.is_ok(),
            "Break inside loop should codegen: {result:?}"
        );
    }

    // -----------------------------------------------------------------------
    // Regression tests for Phase 9.2 memory safety and native pipeline fixes
    // -----------------------------------------------------------------------

    // Codegen: print statements release temporary Values
    #[test]
    fn codegen_print_releases_temp_values() {
        let ir = generate_ir("print(\"hello\")\n");
        assert!(
            ir.contains("lip_release"),
            "Print should release temporary Values: {ir}"
        );
    }

    // Codegen: variable reassignment releases old value
    #[test]
    fn codegen_reassignment_releases_old_value() {
        let ir = generate_ir("x = 1\nx = 2\n");
        assert!(
            ir.contains("lip_release"),
            "Reassignment should release old value: {ir}"
        );
    }

    // Codegen: if condition releases temporary Value
    #[test]
    fn codegen_if_condition_releases_temp() {
        let ir = generate_ir("if true:\n    print(1)\n");
        assert!(
            ir.contains("lip_release"),
            "If condition should release temporary Value: {ir}"
        );
    }

    // Codegen: while condition releases temporary Value
    #[test]
    fn codegen_while_condition_releases_temp() {
        let ir = generate_ir("x = 0\nwhile x < 3:\n    x = x + 1\n");
        assert!(
            ir.contains("lip_release"),
            "While condition should release temporary Value: {ir}"
        );
    }

    // Codegen: for loop releases temporary Values
    #[test]
    fn codegen_for_loop_releases_temps() {
        let ir = generate_ir("for i in range(3):\n    print(i)\n");
        assert!(
            ir.contains("lip_release"),
            "For loop should release temporary Values: {ir}"
        );
    }

    // Codegen: string constants use @ prefix (LLVM global)
    #[test]
    fn codegen_string_uses_at_prefix() {
        let ir = generate_ir("x = \"hello\"\n");
        assert!(
            ir.contains("@str1 = private constant"),
            "String constant should use @ prefix: {ir}"
        );
        assert!(
            !ir.contains(".str1 = private constant"),
            "String constant should not use . prefix: {ir}"
        );
    }

    // -----------------------------------------------------------------------
    // Codegen: string concatenation calls lip_add
    #[test]
    fn codegen_string_concat_calls_lip_add() {
        let ir = generate_ir("a = \"a\"\nb = \"b\"\nprint(a + b)\n");
        assert!(
            ir.contains("lip_add"),
            "String concatenation should call lip_add: {ir}"
        );
        assert!(
            ir.contains("lip_release_from_struct"),
            "String concat result should release owned string: {ir}"
        );
    }

    // Codegen: scope cleanup releases variables at function exit
    #[test]
    fn codegen_scope_cleanup_releases_variables() {
        let ir = generate_ir(
            "func f():
    x = 1
    y = 2
    return x\n",
        );
        assert!(
            ir.contains("lip_release"),
            "Function scope cleanup should release variables: {ir}"
        );
    }

    // Codegen: scope cleanup releases owned strings at function exit
    #[test]
    fn codegen_scope_cleanup_releases_owned_strings() {
        let ir = generate_ir("func f():\n    s = \"a\" + \"b\"\n    return s\n");
        assert!(
            ir.contains("lip_release_from_struct"),
            "Function scope cleanup should release owned strings: {ir}"
        );
    }

    // -----------------------------------------------------------------------
    // Phase 9.3 regression/stress tests: scope-exit memory cleanup,
    // control-flow termination, and break/continue safety
    // -----------------------------------------------------------------------

    // Codegen: break inside loop releases owned locals before exiting
    #[test]
    fn codegen_break_releases_owned_locals() {
        let ir = generate_ir(
            "func f():\n    s = \"a\" + \"b\"\n    for i in range(3):\n        break\n    return s\n",
        );
        assert!(
            ir.contains("lip_release_from_struct"),
            "Break inside loop should release owned locals: {ir}"
        );
    }

    // Codegen: continue inside loop releases owned locals before next iteration
    #[test]
    fn codegen_continue_releases_owned_locals() {
        let ir = generate_ir(
            "func f():\n    s = \"a\" + \"b\"\n    for i in range(3):\n        continue\n    return s\n",
        );
        assert!(
            ir.contains("lip_release_from_struct"),
            "Continue inside loop should release owned locals: {ir}"
        );
    }

    // Codegen: continue outside loop is rejected
    #[test]
    fn codegen_continue_outside_loop_rejected() {
        let src = "continue\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        let result = codegen.finish(&program);
        assert!(
            result.is_err(),
            "Codegen should reject continue outside loop"
        );
    }

    // Codegen: multiple owned locals all released at function exit
    #[test]
    fn codegen_multiple_owned_locals_released() {
        let ir = generate_ir(
            "func f():\n    s1 = \"a\" + \"b\"\n    s2 = \"c\" + \"d\"\n    return s1\n",
        );
        let count = ir.matches("lip_release_from_struct").count();
        assert!(
            count >= 2,
            "Multiple owned locals should all be released at function exit (got {count}): {ir}"
        );
    }

    // Codegen: nested string concatenation releases intermediate owned strings
    #[test]
    fn codegen_nested_string_concat_releases() {
        let ir = generate_ir("func f():\n    x = \"a\" + \"b\" + \"c\"\n    return x\n");
        assert!(
            ir.contains("lip_release_from_struct"),
            "Nested string concatenation should release intermediate owned strings: {ir}"
        );
    }

    // Codegen: break/continue inside nested loops both work
    #[test]
    fn codegen_nested_break_continue_accepted() {
        let src = "for i in range(3):\n    for j in range(3):\n        break\n";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        let program = parser.parse().unwrap();
        analyze(&program).unwrap();
        let codegen = Codegen::new("main");
        let result = codegen.finish(&program);
        assert!(
            result.is_ok(),
            "Break inside nested loops should codegen: {result:?}"
        );
    }

    // Integration tests (conditional on LLVM tools)
    // -----------------------------------------------------------------------

    fn compile_and_run(src: &str) -> String {
        use std::fs;
        use std::process::Command;
        use std::sync::atomic::{AtomicU64, Ordering};

        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_dir =
            std::env::temp_dir().join(format!("shakespeare-test-{}-{id}", std::process::id()));
        fs::create_dir_all(&tmp_dir).unwrap_or_else(|e| {
            panic!(
                "cannot create test temp directory {}: {e}",
                tmp_dir.display()
            )
        });
        let src_path = tmp_dir.join("program.lip");
        let exe_path = tmp_dir.join("program");
        fs::write(&src_path, src)
            .unwrap_or_else(|e| panic!("cannot write test source {}: {e}", src_path.display()));

        if let Err(err) =
            crate::cli::build_file(&src_path.to_string_lossy(), &exe_path.to_string_lossy())
        {
            let _ = fs::remove_dir_all(&tmp_dir);
            panic!("native build failed for source:\n{src}\n{err}");
        }

        let run_output = Command::new(&exe_path)
            .output()
            .unwrap_or_else(|e| panic!("failed to execute {}: {e}", exe_path.display()));
        let _ = fs::remove_dir_all(&tmp_dir);
        assert!(
            run_output.status.success(),
            "compiled program exited with {} for source:\n{src}\nstderr: {}",
            run_output.status,
            String::from_utf8_lossy(&run_output.stderr)
        );
        String::from_utf8_lossy(&run_output.stdout)
            .trim()
            .to_string()
    }

    #[test]
    fn integration_integer_addition() {
        let output = compile_and_run("x = 10 + 5\nprint(x)\n");
        assert_eq!(output, "15");
    }

    #[test]
    fn integration_decimal_arithmetic() {
        let output = compile_and_run("x = 3.14\nprint(x)\n");
        assert_eq!(output, "3.14");
    }

    #[test]
    fn integration_mixed_arithmetic() {
        let output = compile_and_run("x = 10\nx = 3.5\ny = x + 2\nprint(y)\n");
        assert_eq!(output, "5.5");
    }

    #[test]
    fn integration_factorial() {
        let output = compile_and_run(
            "func fact(n):\n    if n <= 1:\n        return 1\n    return n * fact(n - 1)\nprint(fact(5))\n",
        );
        assert_eq!(output, "120");
    }

    #[test]
    fn integration_type_changing_reassignment() {
        let output = compile_and_run("x = 10\nx = 3.5\ny = x + 2\nprint(y)\n");
        assert_eq!(output, "5.5");
    }

    #[test]
    fn integration_while_loop() {
        let output = compile_and_run(
            "count = 0\nwhile count < 3:\n    print(count)\n    count = count + 1\n",
        );
        assert_eq!(output, "0\n1\n2");
    }

    #[test]
    fn integration_for_loop() {
        let output = compile_and_run("for i in range(3):\n    print(i)\n");
        assert_eq!(output, "0\n1\n2");
    }

    #[test]
    fn integration_if_else() {
        let output = compile_and_run("if true:\n    print(\"yes\")\nelse:\n    print(\"no\")\n");
        assert_eq!(output, "yes");
    }

    // -----------------------------------------------------------------------
    // Collection regression tests
    // -----------------------------------------------------------------------

    #[test]
    fn integration_list_literal_and_len() {
        let output = compile_and_run("x = [1, 2, 3]\nprint(len(x))\n");
        assert_eq!(output, "3");
    }

    #[test]
    fn integration_list_indexing() {
        let output = compile_and_run("x = [10, 20, 30]\nprint(x[0])\nprint(x[1])\nprint(x[2])\n");
        assert_eq!(output, "10\n20\n30");
    }

    #[test]
    fn integration_list_negative_indexing() {
        let output =
            compile_and_run("x = [10, 20, 30]\nprint(x[-1])\nprint(x[-2])\nprint(x[-3])\n");
        assert_eq!(output, "30\n20\n10");
    }

    #[test]
    fn integration_list_slicing() {
        let output = compile_and_run("x = [1, 2, 3, 4, 5]\nprint(len(x[1:4]))\n");
        assert_eq!(output, "3");
    }

    #[test]
    fn integration_empty_list() {
        let output = compile_and_run("x = []\nprint(len(x))\n");
        assert_eq!(output, "0");
    }

    #[test]
    fn integration_nested_list() {
        let output = compile_and_run(
            "x = [[1, 2], [3, 4]]\nprint(x[0][0])\nprint(x[1][1])\nprint(len(x))\n",
        );
        assert_eq!(output, "1\n4\n2");
    }

    #[test]
    fn integration_dict_literal_and_len() {
        let output = compile_and_run("d = {\"a\": 1, \"b\": 2}\nprint(len(d))\n");
        assert_eq!(output, "2");
    }

    #[test]
    fn integration_dict_indexing() {
        let output =
            compile_and_run("d = {\"a\": 1, \"b\": 2}\nprint(d[\"a\"])\nprint(d[\"b\"])\n");
        assert_eq!(output, "1\n2");
    }

    #[test]
    fn integration_empty_dict() {
        let output = compile_and_run("d = {}\nprint(len(d))\n");
        assert_eq!(output, "0");
    }

    #[test]
    fn integration_set_literal_and_len() {
        let output = compile_and_run("s = {1, 2, 3}\nprint(len(s))\n");
        assert_eq!(output, "3");
    }

    #[test]
    fn integration_empty_set() {
        let output = compile_and_run("s = {}\nprint(len(s))\n");
        assert_eq!(output, "0");
    }

    #[test]
    fn integration_tuple_literal_and_len() {
        let output = compile_and_run("t = (10, 20, 30)\nprint(len(t))\n");
        assert_eq!(output, "3");
    }

    #[test]
    fn integration_tuple_indexing() {
        let output = compile_and_run("t = (10, 20, 30)\nprint(t[0])\nprint(t[1])\nprint(t[2])\n");
        assert_eq!(output, "10\n20\n30");
    }

    #[test]
    fn integration_string_indexing() {
        let output = compile_and_run("s = \"hello\"\nprint(s[0])\nprint(s[1])\nprint(s[4])\n");
        assert_eq!(output, "h\ne\no");
    }

    #[test]
    fn integration_string_slicing() {
        let output = compile_and_run("s = \"hello\"\nprint(s[1:4])\n");
        assert_eq!(output, "ell");
    }

    #[test]
    fn integration_string_concat() {
        let output = compile_and_run("print(\"Hello \" + \"World\")\n");
        assert_eq!(output, "Hello World");
    }

    #[test]
    fn integration_string_len() {
        let output = compile_and_run("print(len(\"hello\"))\n");
        assert_eq!(output, "5");
    }

    #[test]
    fn integration_collection_reassignment() {
        let output = compile_and_run("x = [1, 2]\nx = [3, 4, 5]\nprint(len(x))\nprint(x[0])\n");
        assert_eq!(output, "3\n3");
    }
}
