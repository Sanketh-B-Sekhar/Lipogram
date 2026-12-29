//! Integration tests for Shakespeare - the native Lipogram compiler.
//!
//! These tests compile Lipogram source to native executables and execute them,
//! verifying output, exit codes, and error messages. They replace the Python
//! reference test suite (test_lipogram.py) and the differential test suite
//! (differential_test.py), providing a Rust-only verification workflow.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use shakespeare::cli::build_file;

/// A test run result: exit code, stdout, and stderr.
#[derive(Debug)]
struct RunResult {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

/// Counter for unique temp directory names.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Create a unique temporary directory for a test.
fn temp_dir() -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = env::temp_dir().join(format!("shakespeare-test-{pid}-{id}"));
    fs::create_dir_all(&dir).expect("failed to create temp test directory");
    dir
}

/// Compile and run a Lipogram program, returning its stdout.
/// Panics if compilation or execution fails.
fn compile_and_run(src: &str) -> String {
    let dir = temp_dir();
    let src_path = dir.join("program.lip");
    let exe_path = dir.join("program");

    fs::write(&src_path, src).unwrap_or_else(|e| panic!("cannot write test source: {e}"));

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap_or_else(|e| panic!("native build failed:\n{src}\n{e}"));

    let output = Command::new(&exe_path)
        .output()
        .unwrap_or_else(|e| panic!("failed to execute: {e}"));

    assert!(
        output.status.success(),
        "program exited with {} for source:\n{src}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Compile and run a Lipogram program, returning (exit_code, stdout, stderr).
/// Does not panic on non-zero exit codes.
fn run_lipogram(src: &str) -> RunResult {
    let dir = temp_dir();
    let src_path = dir.join("program.lip");
    let exe_path = dir.join("program");

    fs::write(&src_path, src).unwrap_or_else(|e| panic!("cannot write test source: {e}"));

    match build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    ) {
        Ok(()) => {}
        Err(e) => {
            return RunResult {
                exit_code: 1,
                stdout: String::new(),
                stderr: format!("build error: {e}"),
            };
        }
    }

    let output = Command::new(&exe_path)
        .output()
        .unwrap_or_else(|e| panic!("failed to execute: {e}"));

    RunResult {
        exit_code: output.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    }
}

/// Compile a Lipogram program and expect a build error.
/// Returns the error message if compilation fails as expected.
fn expect_build_error(src: &str, expected_fragment: &str) {
    let dir = temp_dir();
    let src_path = dir.join("program.lip");
    let exe_path = dir.join("program");

    fs::write(&src_path, src).unwrap_or_else(|e| panic!("cannot write test source: {e}"));

    let result = build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    );

    assert!(
        result.is_err(),
        "expected build error for source:\n{src}\nbut it succeeded"
    );

    let err_msg = result.unwrap_err();
    assert!(
        err_msg.contains(expected_fragment),
        "expected error message to contain '{expected_fragment}', got: {err_msg}"
    );
}

/// Run a Lipogram program and expect a runtime error (non-zero exit code).
/// Checks that stderr contains the expected fragment.
fn expect_runtime_error(src: &str, expected_fragment: &str) {
    let result = run_lipogram(src);
    assert!(
        result.exit_code != 0,
        "expected runtime error for source:\n{src}\nbut it succeeded with stdout: {}",
        result.stdout
    );
    assert!(
        result.stderr.contains(expected_fragment),
        "expected stderr to contain '{expected_fragment}', got: {}",
        result.stderr
    );
}

/// Write multiple files beside the entry source (for module tests).
fn write_files(src: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = temp_dir();
    for (name, content) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).ok();
        }
        fs::write(&path, content).unwrap_or_else(|e| panic!("cannot write {name}: {e}"));
    }
    let src_path = dir.join("main.lip");
    fs::write(&src_path, src).unwrap_or_else(|e| panic!("cannot write main.lip: {e}"));
    dir
}

// ============================================================================
// Variables and assignment
// ============================================================================

#[test]
fn variable_integer_assignment() {
    let output = compile_and_run("x = 5\nprint(x)\n");
    assert_eq!(output, "5");
}

#[test]
fn variable_negative_integer() {
    let output = compile_and_run("score = -50\nprint(score)\n");
    assert_eq!(output, "-50");
}

#[test]
fn variable_decimal_assignment() {
    let output = compile_and_run("height = 1.75\nprint(height)\n");
    assert_eq!(output, "1.75");
}

#[test]
fn variable_string_double_quote() {
    let output = compile_and_run("name = \"Alex\"\nprint(name)\n");
    assert_eq!(output, "Alex");
}

#[test]
fn variable_string_single_quote() {
    let output = compile_and_run("greeting = 'Hello!'\nprint(greeting)\n");
    assert_eq!(output, "Hello!");
}

#[test]
fn variable_boolean_true() {
    let output = compile_and_run("isStudent = true\nprint(isStudent)\n");
    assert_eq!(output, "true");
}

#[test]
fn variable_boolean_false() {
    let output = compile_and_run("isFinished = false\nprint(isFinished)\n");
    assert_eq!(output, "false");
}

// ============================================================================
// Reassignment
// ============================================================================

#[test]
fn reassignment_same_type() {
    let output = compile_and_run("x = 5\nx = 10\nprint(x)\n");
    assert_eq!(output, "10");
}

#[test]
fn type_change_through_reassignment() {
    let output = compile_and_run("x = 5\nx = \"Hello\"\nprint(x)\n");
    assert_eq!(output, "Hello");
}

#[test]
fn mutability() {
    let output = compile_and_run("x = 1\nx = 2\nx = 3\nprint(x)\n");
    assert_eq!(output, "3");
}

// ============================================================================
// Naming styles
// ============================================================================

#[test]
fn naming_camel_case() {
    let output = compile_and_run("playerName = \"Alex\"\nprint(playerName)\n");
    assert_eq!(output, "Alex");
}

#[test]
fn naming_snake_case() {
    let output = compile_and_run("player_score = 100\nprint(player_score)\n");
    assert_eq!(output, "100");
}

#[test]
fn naming_upper_case() {
    let output = compile_and_run("MAXSPEED = 250\nprint(MAXSPEED)\n");
    assert_eq!(output, "250");
}

// ============================================================================
// Types
// ============================================================================

#[test]
fn types_all_four() {
    let output = compile_and_run(
        "age = 18\nheight = 1.75\nisStudent = true\nname = \"Alex\"\nprint(age)\nprint(height)\nprint(isStudent)\nprint(name)\n",
    );
    assert_eq!(output, "18\n1.75\ntrue\nAlex");
}

#[test]
fn types_decimal_literal() {
    let output = compile_and_run("pi = 3.14159\nprint(pi)\n");
    assert_eq!(output, "3.14159");
}

// ============================================================================
// Type conversion
// ============================================================================

#[test]
fn conversion_string_of_int() {
    let output = compile_and_run("x = string(18)\nprint(x)\n");
    assert_eq!(output, "18");
}

#[test]
fn conversion_string_of_decimal() {
    let output = compile_and_run("x = string(1.75)\nprint(x)\n");
    assert_eq!(output, "1.75");
}

#[test]
fn conversion_string_of_bool() {
    let output = compile_and_run("x = string(true)\nprint(x)\n");
    assert_eq!(output, "true");
}

#[test]
fn conversion_integer_truncates() {
    let output = compile_and_run("x = integer(5.9)\nprint(x)\n");
    assert_eq!(output, "5");
}

#[test]
fn conversion_integer_negative_truncates() {
    let output = compile_and_run("x = integer(-5.9)\nprint(x)\n");
    assert_eq!(output, "-5");
}

#[test]
fn conversion_decimal_of_int() {
    let output = compile_and_run("x = decimal(5)\nprint(x)\n");
    assert_eq!(output, "5.0");
}

#[test]
fn conversion_decimal_of_decimal() {
    let output = compile_and_run("x = decimal(1.75)\nprint(x)\n");
    assert_eq!(output, "1.75");
}

// ============================================================================
// Printing
// ============================================================================

#[test]
fn printing_literal_string() {
    let output = compile_and_run("print(\"Hello World\")\n");
    assert_eq!(output, "Hello World");
}

#[test]
fn printing_variable() {
    let output = compile_and_run("name = \"Alex\"\nprint(name)\n");
    assert_eq!(output, "Alex");
}

#[test]
fn printing_integer() {
    let output = compile_and_run("print(5)\n");
    assert_eq!(output, "5");
}

#[test]
fn printing_decimal() {
    let output = compile_and_run("print(1.75)\n");
    assert_eq!(output, "1.75");
}

#[test]
fn printing_boolean() {
    let output = compile_and_run("print(true)\n");
    assert_eq!(output, "true");
}

#[test]
fn printing_newline_appended() {
    let output = compile_and_run("print(\"a\")\nprint(\"b\")\n");
    assert_eq!(output, "a\nb");
}

#[test]
fn printing_multiple_args_with_space() {
    let output = compile_and_run("name = \"Alex\"\nage = 18\nprint(name, age)\n");
    assert_eq!(output, "Alex 18");
}

#[test]
fn printing_multiple_args_no_space() {
    let output = compile_and_run("name = \"Alex\"\nage = 18\nprint(name,age)\n");
    assert_eq!(output, "Alex18");
}

#[test]
fn printing_text_and_variable() {
    let output = compile_and_run("name = \"Alex\"\nprint(\"Hello\", name)\n");
    assert_eq!(output, "Hello Alex");
}

#[test]
fn printing_three_args() {
    let output = compile_and_run("a = \"X\"\nb = 2\nc = true\nprint(a, b, c)\n");
    assert_eq!(output, "X 2 true");
}

// ============================================================================
// Undefined variable
// ============================================================================

#[test]
fn undefined_variable_raises() {
    expect_runtime_error("print(foo)\n", "Undefined variable");
}

// ============================================================================
// Arithmetic
// ============================================================================

#[test]
fn arithmetic_addition() {
    let output = compile_and_run("a = 10 + 5\nprint(a)\n");
    assert_eq!(output, "15");
}

#[test]
fn arithmetic_subtraction() {
    let output = compile_and_run("a = 10 - 5\nprint(a)\n");
    assert_eq!(output, "5");
}

#[test]
fn arithmetic_multiplication() {
    let output = compile_and_run("a = 10 * 5\nprint(a)\n");
    assert_eq!(output, "50");
}

#[test]
fn arithmetic_division_decimal() {
    let output = compile_and_run("result = 10 / 2\nprint(result)\n");
    assert_eq!(output, "5.0");
}

#[test]
fn arithmetic_modulo() {
    let output = compile_and_run("e = 10 % 3\nprint(e)\n");
    assert_eq!(output, "1");
}

#[test]
fn arithmetic_exponentiation() {
    let output = compile_and_run("f = 2 ** 3\nprint(f)\n");
    assert_eq!(output, "8");
}

#[test]
fn arithmetic_precedence() {
    let output = compile_and_run("result = 5 + 3 * 2\nprint(result)\n");
    assert_eq!(output, "11");
}

#[test]
fn arithmetic_parentheses() {
    let output = compile_and_run("result = (10 + 5) * 2\nprint(result)\n");
    assert_eq!(output, "30");
}

#[test]
fn arithmetic_unary_minus() {
    let output = compile_and_run("x = -10\nprint(x)\n");
    assert_eq!(output, "-10");
}

#[test]
fn arithmetic_negative_decimal_literal() {
    let output = compile_and_run("temperature = -2.5\nprint(temperature)\n");
    assert_eq!(output, "-2.5");
}

#[test]
fn arithmetic_with_variables() {
    let output = compile_and_run("a = 10\nb = 3\nc = a + b\nprint(c)\n");
    assert_eq!(output, "13");
}

#[test]
fn arithmetic_division_always_decimal() {
    let output = compile_and_run("result = 7 / 2\nprint(result)\n");
    assert_eq!(output, "3.5");
}

#[test]
fn arithmetic_add_int_and_decimal() {
    let output = compile_and_run("x = 1 + 2.5\nprint(x)\n");
    assert_eq!(output, "3.5");
}

// ============================================================================
// Comparisons
// ============================================================================

#[test]
fn comparison_eq() {
    let output = compile_and_run("print(10 == 5)\n");
    assert_eq!(output, "false");
}

#[test]
fn comparison_ne() {
    let output = compile_and_run("print(10 != 5)\n");
    assert_eq!(output, "true");
}

#[test]
fn comparison_gt() {
    let output = compile_and_run("print(10 > 5)\n");
    assert_eq!(output, "true");
}

#[test]
fn comparison_lt() {
    let output = compile_and_run("print(10 < 5)\n");
    assert_eq!(output, "false");
}

#[test]
fn comparison_ge() {
    let output = compile_and_run("print(10 >= 10)\n");
    assert_eq!(output, "true");
}

#[test]
fn comparison_le() {
    let output = compile_and_run("print(5 <= 10)\n");
    assert_eq!(output, "true");
}

#[test]
fn comparison_prints_lowercase() {
    let output = compile_and_run("print(5 == 5)\nprint(5 == 3)\n");
    assert_eq!(output, "true\nfalse");
}

// ============================================================================
// Logical operators
// ============================================================================

#[test]
fn logical_and() {
    let output = compile_and_run("print(true and false)\n");
    assert_eq!(output, "false");
}

#[test]
fn logical_or() {
    let output = compile_and_run("print(false or true)\n");
    assert_eq!(output, "true");
}

#[test]
fn logical_not() {
    let output = compile_and_run("print(not true)\n");
    assert_eq!(output, "false");
}

#[test]
fn logical_precedence() {
    let output = compile_and_run("print(true or false and false)\n");
    assert_eq!(output, "true");
}

#[test]
fn logical_not_before_and() {
    let output = compile_and_run("print(not false and true)\n");
    assert_eq!(output, "true");
}

// ============================================================================
// If statements
// ============================================================================

#[test]
fn if_true() {
    let output = compile_and_run("age = 18\nif age >= 18:\n    print(\"Adult\")\n");
    assert_eq!(output, "Adult");
}

#[test]
fn if_false_no_output() {
    let output = compile_and_run("age = 10\nif age >= 18:\n    print(\"Adult\")\n");
    assert_eq!(output, "");
}

#[test]
fn if_else() {
    let output = compile_and_run(
        "age = 10\nif age >= 18:\n    print(\"Adult\")\nelse:\n    print(\"Minor\")\n",
    );
    assert_eq!(output, "Minor");
}

#[test]
fn elif() {
    let output = compile_and_run("age = 13\nif age >= 18:\n    print(\"Adult\")\nelif age >= 13:\n    print(\"Teenager\")\nelse:\n    print(\"Child\")\n");
    assert_eq!(output, "Teenager");
}

#[test]
fn elif_chain() {
    let output = compile_and_run("age = 7\nif age >= 18:\n    print(\"Adult\")\nelif age >= 13:\n    print(\"Teenager\")\nelse:\n    print(\"Child\")\n");
    assert_eq!(output, "Child");
}

#[test]
fn nested_if() {
    let output = compile_and_run("age = 22\nif age >= 18:\n    if age >= 21:\n        print(\"Adult\")\n    else:\n        print(\"Young adult\")\n");
    assert_eq!(output, "Adult");
}

// ============================================================================
// While loops
// ============================================================================

#[test]
fn while_basic() {
    let output =
        compile_and_run("count = 0\nwhile count < 3:\n    print(count)\n    count = count + 1\n");
    assert_eq!(output, "0\n1\n2");
}

// ============================================================================
// For loops and range
// ============================================================================

#[test]
fn range_one_arg() {
    let output = compile_and_run("for i in range(3):\n    print(i)\n");
    assert_eq!(output, "0\n1\n2");
}

#[test]
fn range_two_args() {
    let output = compile_and_run("for i in range(2, 6):\n    print(i)\n");
    assert_eq!(output, "2\n3\n4\n5");
}

#[test]
fn range_three_args() {
    let output = compile_and_run("for i in range(0, 10, 2):\n    print(i)\n");
    assert_eq!(output, "0\n2\n4\n6\n8");
}

#[test]
fn range_negative_step() {
    let output = compile_and_run("for i in range(5, 0, -1):\n    print(i)\n");
    assert_eq!(output, "5\n4\n3\n2\n1");
}

#[test]
fn for_variable_used() {
    let output =
        compile_and_run("total = 0\nfor i in range(3):\n    total = total + i\nprint(total)\n");
    assert_eq!(output, "3");
}

// ============================================================================
// Break and continue
// ============================================================================

#[test]
fn break_basic() {
    let output =
        compile_and_run("for i in range(10):\n    if i == 5:\n        break\n    print(i)\n");
    assert_eq!(output, "0\n1\n2\n3\n4");
}

#[test]
fn continue_basic() {
    let output =
        compile_and_run("for i in range(5):\n    if i == 2:\n        continue\n    print(i)\n");
    assert_eq!(output, "0\n1\n3\n4");
}

#[test]
fn break_in_while() {
    let output = compile_and_run(
        "count = 0\nwhile count < 10:\n    if count == 3:\n        break\n    print(count)\n    count = count + 1\n",
    );
    assert_eq!(output, "0\n1\n2");
}

#[test]
fn nested_break_breaks_inner() {
    let output = compile_and_run(
        "for i in range(3):\n    for j in range(3):\n        if j == 1:\n            break\n        print(j)\n",
    );
    assert_eq!(output, "0\n0\n0");
}

#[test]
fn break_outside_loop_raises() {
    expect_runtime_error("break\n", "break outside loop");
}

#[test]
fn continue_outside_loop_raises() {
    expect_runtime_error("continue\n", "continue outside loop");
}

// ============================================================================
// Errors
// ============================================================================

#[test]
fn error_undefined_variable() {
    expect_runtime_error("print(foo)\n", "Undefined variable");
}

#[test]
fn error_syntax_unexpected_char() {
    expect_build_error("x = @\n", "Unexpected character");
}

#[test]
fn error_boolean_in_arithmetic() {
    expect_runtime_error("print(true + 1)\n", "booleans in arithmetic");
}

#[test]
fn error_type_mismatch_add() {
    expect_runtime_error("print(5 + \"a\")\n", "Arithmetic requires numeric");
}

#[test]
fn error_range_step_zero() {
    expect_runtime_error(
        "for i in range(5, 0, 0):\n    print(i)\n",
        "step must not be zero",
    );
}

// ============================================================================
// None and bool
// ============================================================================

#[test]
fn none_literal() {
    let output = compile_and_run("x = none\nprint(x)\n");
    assert_eq!(output, "none");
}

#[test]
fn bool_of_int() {
    let output = compile_and_run("print(bool(1))\nprint(bool(0))\n");
    assert_eq!(output, "true\nfalse");
}

#[test]
fn bool_of_string() {
    let output = compile_and_run("print(bool(\"Hello\"))\nprint(bool(\"\"))\n");
    assert_eq!(output, "true\nfalse");
}

#[test]
fn bool_of_list() {
    let output = compile_and_run("print(bool([]))\nprint(bool([1, 2]))\n");
    assert_eq!(output, "false\ntrue");
}

#[test]
fn string_of_none() {
    let output = compile_and_run("x = string(none)\nprint(x)\n");
    assert_eq!(output, "none");
}

// ============================================================================
// Functions
// ============================================================================

#[test]
fn function_call() {
    let output =
        compile_and_run("func greet(name):\n    print(\"Hello\", name)\ngreet(\"Alex\")\n");
    assert_eq!(output, "Hello Alex");
}

#[test]
fn function_with_return() {
    let output = compile_and_run("func add(a, b):\n    return a + b\nx = add(5, 3)\nprint(x)\n");
    assert_eq!(output, "8");
}

#[test]
fn function_default_arg() {
    let output = compile_and_run(
        "func greet(name, greeting = \"Hello\"):\n    print(greeting, name)\ngreet(\"Alex\")\ngreet(\"Sam\", \"Welcome\")\n",
    );
    assert_eq!(output, "Hello Alex\nWelcome Sam");
}

#[test]
fn function_recursion_factorial() {
    let output = compile_and_run(
        "func factorial(n):\n    if n <= 1:\n        return 1\n    return n * factorial(n - 1)\nprint(factorial(5))\n",
    );
    assert_eq!(output, "120");
}

#[test]
fn function_no_return_none() {
    let output = compile_and_run("func proc(x):\n    print(x)\nr = proc(5)\nprint(r)\n");
    assert_eq!(output, "5\nnone");
}

#[test]
fn function_arg_count() {
    expect_runtime_error("func add(a, b):\n    return a + b\nadd(1)\n", "arguments");
}

// ============================================================================
// Scope
// ============================================================================

#[test]
fn scope_global_modifies_module() {
    let output = compile_and_run(
        "score = 10\nfunc increase():\n    global score\n    score = score + 5\nincrease()\nprint(score)\n",
    );
    assert_eq!(output, "15");
}

#[test]
fn scope_function_reads_global() {
    let output =
        compile_and_run("base = 10\nfunc add_base(x):\n    return x + base\nprint(add_base(5))\n");
    assert_eq!(output, "15");
}

#[test]
fn scope_local_shadows_global() {
    let output = compile_and_run("x = 1\nfunc f():\n    x = 2\n    print(x)\nf()\nprint(x)\n");
    assert_eq!(output, "2\n1");
}

// ============================================================================
// Strings
// ============================================================================

#[test]
fn string_interpolation_variable() {
    let output = compile_and_run("name = \"Alex\"\nprint(\"Hi ${name}\")\n");
    assert_eq!(output, "Hi Alex");
}

#[test]
fn string_interpolation_expression() {
    let output = compile_and_run("age = 18\nprint(\"Next ${age + 1}\")\n");
    assert_eq!(output, "Next 19");
}

#[test]
fn string_interpolation_multiple() {
    let output = compile_and_run("a = \"X\"\nb = \"Y\"\nprint(\"${a}${b}\")\n");
    assert_eq!(output, "XY");
}

#[test]
fn string_no_interpolation() {
    let output = compile_and_run("print(\"plain\")\n");
    assert_eq!(output, "plain");
}

#[test]
fn string_methods() {
    let output = compile_and_run("text = \"Lipogram\"\nprint(text.upper())\nprint(text.lower())\n");
    assert_eq!(output, "LIPOGRAM\nlipogram");
}

#[test]
fn string_indexing_slicing() {
    let output = compile_and_run("text = \"Lipogram\"\nprint(text[0])\nprint(text[-1])\nprint(text[0:4])\nprint(text[::-1])\n");
    assert_eq!(output, "L\nm\nLipo\nmargopiL");
}

#[test]
fn string_concat_repeat() {
    let output = compile_and_run("print(\"A\" + \"B\")\nprint(\"x\" * 3)\n");
    assert_eq!(output, "AB\nxxx");
}

#[test]
fn string_len() {
    let output = compile_and_run("print(len(\"abc\"))\n");
    assert_eq!(output, "3");
}

// ============================================================================
// Lists
// ============================================================================

#[test]
fn list_literal_and_len() {
    let output = compile_and_run("x = [1, 2, 3]\nprint(x)\nprint(len(x))\n");
    assert_eq!(output, "[1, 2, 3]\n3");
}

#[test]
fn list_empty() {
    let output = compile_and_run("x = []\nprint(x)\nprint(len(x))\n");
    assert_eq!(output, "[]\n0");
}

#[test]
fn list_indexing() {
    let output = compile_and_run("x = [10, 20, 30]\nprint(x[0])\nprint(x[1])\nprint(x[2])\n");
    assert_eq!(output, "10\n20\n30");
}

#[test]
fn list_negative_indexing() {
    let output = compile_and_run("x = [10, 20, 30]\nprint(x[-1])\nprint(x[-2])\nprint(x[-3])\n");
    assert_eq!(output, "30\n20\n10");
}

#[test]
fn list_slicing() {
    let output = compile_and_run(
        "x = [0, 1, 2, 3, 4]\nprint(x[1:4])\nprint(x[::2])\nprint(x[::-1])\nprint(x[4:0:-2])\n",
    );
    assert_eq!(output, "[1, 2, 3]\n[0, 2, 4]\n[4, 3, 2, 1, 0]\n[4, 2]");
}

#[test]
fn list_item_assign() {
    let output = compile_and_run("x = [1, 2, 3]\nx[0] = 9\nx[-1] = 7\nprint(x)\n");
    assert_eq!(output, "[9, 2, 7]");
}

#[test]
fn list_slice_assign() {
    let output =
        compile_and_run("x = [1, 2, 3, 4]\nx[1:3] = [9]\nprint(x)\nx[1:1] = [7, 8]\nprint(x)\n");
    assert_eq!(output, "[1, 9, 4]\n[1, 7, 8, 9, 4]");
}

#[test]
fn list_nested() {
    let output =
        compile_and_run("x = [[1, 2], [3, 4]]\nprint(x)\nprint(x[0][0])\nprint(x[1][1])\n");
    assert_eq!(output, "[[1, 2], [3, 4]]\n1\n4");
}

#[test]
fn list_eq() {
    let output = compile_and_run(
        "print([1, 2, 3] == [1, 2, 3])\nprint([1, 2, 3] == [1, 2, 4])\nprint([1, [2, 3]] == [1, [2, 3]])\n",
    );
    assert_eq!(output, "true\nfalse\ntrue");
}

#[test]
fn list_add_mul() {
    let output = compile_and_run("print([1, 2] + [3])\nprint([1, 2] * 2)\nprint(2 * [1])\n");
    assert_eq!(output, "[1, 2, 3]\n[1, 2, 1, 2]\n[1, 1]");
}

#[test]
fn list_list_methods() {
    let output = compile_and_run(
        "x = [1, 2]\nx.append(3)\nx.insert(0, 0)\nx.extend([4, 5])\nprint(x)\nprint(x.pop())\nprint(x.pop(0))\nprint(x)\nx.remove(2)\nprint(x)\nx.reverse()\nprint(x)\nprint(x.index(4))\nprint(x.count(1))\n",
    );
    assert_eq!(
        output,
        "[0, 1, 2, 3, 4, 5]\n5\n0\n[1, 2, 3, 4]\n[1, 3, 4]\n[4, 3, 1]\n0\n1"
    );
}

#[test]
fn list_pop_empty() {
    expect_runtime_error("x = []\nx.pop()\n", "pop from empty list");
}

#[test]
fn list_remove_missing() {
    expect_runtime_error("x = [1]\nx.remove(2)\n", "x not in list");
}

#[test]
fn list_index_missing() {
    expect_runtime_error("x = [1]\nprint(x.index(2))\n", "value is not in list");
}

#[test]
fn list_method_missing() {
    expect_runtime_error("x = [1]\nx.nope()\n", "Object has no method 'nope'");
}

// ============================================================================
// Tuples
// ============================================================================

#[test]
fn tuple_literal() {
    let output =
        compile_and_run("t = (10, 20, 30)\nprint(t)\nprint(len(t))\nprint(t[0])\nprint(t[-1])\n");
    assert_eq!(output, "(10, 20, 30)\n3\n10\n30");
}

#[test]
fn tuple_slice() {
    let output = compile_and_run("t = (1, 2, 3, 4)\nprint(t[1:3])\nprint(t[::-1])\n");
    assert_eq!(output, "(2, 3)\n(4, 3, 2, 1)");
}

#[test]
fn tuple_eq() {
    let output = compile_and_run(
        "print((1, 2) == (1, 2))\nprint((1, 2) == (1, 3))\nprint((1, 2) == [1, 2])\n",
    );
    assert_eq!(output, "true\nfalse\nfalse");
}

#[test]
fn tuple_ops() {
    let output = compile_and_run("print((1, 2) + (3,))\nprint((1, 2) * 2)\n");
    assert_eq!(output, "(1, 2, 3)\n(1, 2, 1, 2)");
}

#[test]
fn tuple_methods() {
    let output = compile_and_run("t = (1, 2, 1, 3)\nprint(t.count(1))\nprint(t.index(3))\n");
    assert_eq!(output, "2\n3");
}

#[test]
fn tuple_item_assign_error() {
    expect_runtime_error("t = (1, 2)\nt[0] = 3\n", "does not support item assignment");
}

#[test]
fn tuple_immutable_append_error() {
    expect_runtime_error("t = (1, 2)\nt.append(3)\n", "Object has no method 'append'");
}

// ============================================================================
// Dicts
// ============================================================================

#[test]
fn dict_literal() {
    let output = compile_and_run("d = {\"a\": 1, \"b\": 2}\nprint(d)\nprint(len(d))\n");
    assert_eq!(output, "{'a': 1, 'b': 2}\n2");
}

#[test]
fn dict_empty() {
    let output = compile_and_run("d = {}\nprint(d)\nprint(len(d))\n");
    assert_eq!(output, "{}\n0");
}

#[test]
fn dict_indexing() {
    let output = compile_and_run(
        "d = {\"a\": 1, \"b\": 2}\nprint(d[\"a\"])\nd[\"c\"] = 3\nd[\"a\"] = 9\nprint(d[\"a\"])\nprint(d[\"c\"])\nprint(d)\n",
    );
    assert_eq!(output, "1\n9\n3\n{'a': 9, 'b': 2, 'c': 3}");
}

#[test]
fn dict_missing() {
    expect_runtime_error("d = {\"a\": 1}\nprint(d[\"b\"])\n", "Key not found");
}

#[test]
fn dict_methods() {
    let output = compile_and_run(
        "d = {\"a\": 1, \"b\": 2}\nprint(d.get(\"a\"))\nprint(d.get(\"z\"))\nprint(d.get(\"z\", 99))\nprint(d.pop(\"b\"))\nprint(d)\nprint(d.pop(\"zz\", 7))\nprint(d.setdefault(\"x\", 5))\nprint(d.setdefault(\"x\", 6))\nprint(d)\n",
    );
    assert_eq!(
        output,
        "1\nnone\n99\n2\n{'a': 1}\n7\n5\n5\n{'a': 1, 'x': 5}"
    );
}

// ============================================================================
// Sets
// ============================================================================

#[test]
fn set_len_membership() {
    let output = compile_and_run("s = {1, 2, 2, 3}\nprint(len(s))\nprint(1 in s)\nprint(9 in s)\n");
    assert_eq!(output, "3\ntrue\nfalse");
}

#[test]
fn set_eq() {
    let output = compile_and_run("print({1, 2, 3} == {3, 2, 1})\nprint({1, 2} == {1, 2, 3})\n");
    assert_eq!(output, "true\nfalse");
}

#[test]
fn set_methods() {
    let output = compile_and_run(
        "s = {1, 2}\ns.add(3)\ns.add(3)\nprint(len(s))\ns.discard(9)\ns.remove(2)\nprint(len(s))\nprint(1 in s)\n",
    );
    // After add(3) x2: {1,2,3}, len=3. After discard(9): {1,2,3}. After remove(2): {1,3}, len=2.
    assert_eq!(output, "3\n2\ntrue");
}

#[test]
fn set_set_ops() {
    let output = compile_and_run(
        "a = {1, 2, 3}\nb = {2, 3, 4}\nprint(len(a.union(b)))\nprint(a.intersection(b) == {2, 3})\nprint(a.difference(b) == {1})\nprint(a.symmetric_difference(b) == {1, 4})\nprint(a.issubset({1, 2, 3, 4}))\nprint(a.issuperset({1, 2}))\n",
    );
    assert_eq!(output, "4\ntrue\ntrue\ntrue\ntrue\ntrue");
}

#[test]
fn set_update_self() {
    let output = compile_and_run("s = {1, 2}\ns.update(s)\nprint(len(s))\n");
    assert_eq!(output, "2");
}

#[test]
fn set_copy_clear() {
    let output = compile_and_run(
        "a = {1, 2}\nb = a.copy()\nb.add(3)\nprint(len(a))\nprint(len(b))\na.clear()\nprint(len(a))\n",
    );
    assert_eq!(output, "2\n3\n0");
}

#[test]
fn set_remove_missing() {
    expect_runtime_error("s = {1}\ns.remove(2)\n", "set element not found");
}

#[test]
fn set_pop_empty() {
    expect_runtime_error("s = {1}\ns.pop()\ns.pop()\n", "pop from an empty set");
}

#[test]
fn set_add_unhashable() {
    expect_runtime_error("s = {1}\ns.add([2])\n", "unhashable type");
}

// ============================================================================
// Control flow (if/elif/else, while, for)
// ============================================================================

#[test]
fn control_flow_if_true() {
    let output = compile_and_run("if true:\n    print(\"yes\")\nelse:\n    print(\"no\")\n");
    assert_eq!(output, "yes");
}

#[test]
fn control_flow_if_false() {
    let output = compile_and_run("if false:\n    print(\"yes\")\nelse:\n    print(\"no\")\n");
    assert_eq!(output, "no");
}

#[test]
fn control_flow_elif_chain() {
    let output = compile_and_run(
        "x = 2\nif x == 1:\n    print(\"one\")\nelif x == 2:\n    print(\"two\")\nelif x == 3:\n    print(\"three\")\nelse:\n    print(\"other\")\n",
    );
    assert_eq!(output, "two");
}

#[test]
fn control_flow_while_loop() {
    let output = compile_and_run(
        "count = 0\nwhile count < 3:\n    print(count)\n    count = count + 1\nprint(count)\n",
    );
    assert_eq!(output, "0\n1\n2\n3");
}

#[test]
fn control_flow_while_false() {
    let output = compile_and_run("while false:\n    print(\"never\")\nprint(\"done\")\n");
    assert_eq!(output, "done");
}

#[test]
fn control_flow_for_basic() {
    let output = compile_and_run("for i in range(3):\n    print(i)\nprint(i)\n");
    assert_eq!(output, "0\n1\n2\n2");
}

#[test]
fn control_flow_for_start_stop() {
    let output = compile_and_run("for i in range(2, 5):\n    print(i)\n");
    assert_eq!(output, "2\n3\n4");
}

// ============================================================================
// Functions - additional cases from differential tests
// ============================================================================

#[test]
fn func_no_return() {
    let output = compile_and_run("func nothing():\n    x = 1\nprint(nothing())\n");
    assert_eq!(output, "none");
}

#[test]
fn func_bare_return() {
    let output = compile_and_run("func nothing():\n    return\nprint(nothing())\n");
    assert_eq!(output, "none");
}

#[test]
fn func_mutual_recursion() {
    let output = compile_and_run(
        "func even(n):\n    if n == 0:\n        return true\n    return odd(n - 1)\nfunc odd(n):\n    if n == 0:\n        return false\n    return even(n - 1)\nprint(even(10))\nprint(odd(7))\n",
    );
    assert_eq!(output, "true\ntrue");
}

#[test]
fn func_early_return() {
    let output = compile_and_run(
        "func classify(n):\n    if n > 0:\n        return \"pos\"\n    elif n < 0:\n        return \"neg\"\n    else:\n        return \"zero\"\nprint(classify(1))\nprint(classify(-1))\nprint(classify(0))\n",
    );
    assert_eq!(output, "pos\nneg\nzero");
}

#[test]
fn func_return_in_loop() {
    let output = compile_and_run(
        "func find(n):\n    for i in range(10):\n        if i == n:\n            return i\n    return -1\nprint(find(4))\nprint(find(20))\n",
    );
    assert_eq!(output, "4\n-1");
}

#[test]
fn func_default_caller_env() {
    let output = compile_and_run(
        "func f(x = y):\n    return x\nfunc g():\n    y = 42\n    return f()\nprint(g())\n",
    );
    assert_eq!(output, "42");
}

#[test]
fn func_default_runtime() {
    let output =
        compile_and_run("x = 7\nfunc f(a = x):\n    return a\nprint(f())\nx = 9\nprint(f())\n");
    assert_eq!(output, "7\n9");
}

#[test]
fn func_arg_count_low() {
    expect_runtime_error(
        "func f(a, b):\n    return a + b\nprint(f(1))\n",
        "arguments",
    );
}

#[test]
fn func_arg_count_high() {
    expect_runtime_error("func f(a):\n    return a\nprint(f(1, 2))\n", "arguments");
}

#[test]
fn func_mutate_arg() {
    let output = compile_and_run(
        "func add_item(x):\n    x.append(9)\n    return x\na = [1, 2]\nprint(add_item(a))\nprint(a)\n",
    );
    assert_eq!(output, "[1, 2, 9]\n[1, 2, 9]");
}

#[test]
fn func_reassign_arg() {
    let output = compile_and_run(
        "func replace(x):\n    x = [9]\n    return x\na = [1, 2]\nprint(replace(a))\nprint(a)\n",
    );
    assert_eq!(output, "[9]\n[1, 2]");
}

#[test]
fn func_ret_local() {
    let output = compile_and_run("func f():\n    x = [1, 2, 3]\n    return x\nprint(f())\n");
    assert_eq!(output, "[1, 2, 3]");
}

#[test]
fn func_ret_mutated_param() {
    let output = compile_and_run("func f(x):\n    x[0] = 99\n    return x\nprint(f([1, 2]))\n");
    assert_eq!(output, "[99, 2]");
}

#[test]
fn func_string_ret() {
    let output = compile_and_run("func rev(s):\n    return s[::-1]\nprint(rev(\"abc\"))\n");
    assert_eq!(output, "cba");
}

// ============================================================================
// Global scope
// ============================================================================

#[test]
fn global_read() {
    let output = compile_and_run("x = 10\nfunc f(y):\n    return x + y\nprint(f(5))\n");
    assert_eq!(output, "15");
}

#[test]
fn global_mutate() {
    let output = compile_and_run(
        "x = 1\nfunc inc():\n    global x\n    x = x + 1\ninc()\ninc()\nprint(x)\n",
    );
    assert_eq!(output, "3");
}

#[test]
fn global_forward() {
    let output = compile_and_run("func f():\n    return X\nX = 5\nprint(f())\n");
    assert_eq!(output, "5");
}

#[test]
fn global_param_shadow() {
    let output = compile_and_run("x = 10\nfunc f(x):\n    return x + 1\nprint(f(2))\nprint(x)\n");
    assert_eq!(output, "3\n10");
}

#[test]
fn local_read_before_assign_global() {
    let output = compile_and_run(
        "x = 10\nfunc f():\n    print(x)\n    x = 20\n    print(x)\nf()\nprint(x)\n",
    );
    assert_eq!(output, "10\n20\n10");
}

// ============================================================================
// Modules
// ============================================================================

#[test]
fn module_import() {
    let dir = write_files(
        "import helper\nprint(helper.add(2, 3))\nprint(helper.PI)\n",
        &[(
            "helper.lipo",
            "PI = 3.5\nfunc add(a, b):\n    return a + b\n",
        )],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "5\n3.5");
}

#[test]
fn module_from_import() {
    let dir = write_files(
        "from helper import add, PI\nprint(add(4, 5))\nprint(PI)\n",
        &[(
            "helper.lipo",
            "PI = 2.5\nfunc add(a, b):\n    return a + b\n",
        )],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "9\n2.5");
}

#[test]
fn module_alias() {
    let dir = write_files(
        "import helper as h\nfrom helper import add as plus\nprint(h.add(1, 2))\nprint(plus(3, 4))\n",
        &[("helper.lipo", "func add(a, b):\n    return a + b\n")],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "3\n7");
}

#[test]
fn module_nested_import() {
    let dir = write_files(
        "import outer\nprint(outer.run(3))\n",
        &[
            (
                "outer.lipo",
                "import helper\nfunc run(x):\n    return helper.double(x)\n",
            ),
            ("helper.lipo", "func double(x):\n    return x * 2\n"),
        ],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "6");
}

#[test]
fn module_circular() {
    let dir = write_files(
        "import a\nprint(a.value())\n",
        &[
            ("a.lipo", "import b\nX = 1\nfunc value():\n    return X\n"),
            ("b.lipo", "import a\nY = 2\nfunc get_x():\n    return a.X\n"),
        ],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "1");
}

#[test]
fn module_cache_identity() {
    let dir = write_files(
        "import helper\nimport helper\nprint(helper.n)\nprint(helper.inc())\nprint(helper.inc())\n",
        &[(
            "helper.lipo",
            "n = 0\nfunc inc():\n    global n\n    n = n + 1\n    return n\n",
        )],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "0\n1\n2");
}

#[test]
fn module_missing() {
    expect_build_error("import nope\n", "Module not found: nope");
}

#[test]
fn module_missing_attr() {
    let dir = write_files(
        "import helper\nprint(helper.nope)\n",
        &[("helper.lipo", "PI = 3.14\n")],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    let result = build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    );
    assert!(
        result.is_err(),
        "expected build error for missing module attribute"
    );
    let err_msg = result.unwrap_err();
    assert!(
        err_msg.contains("has no attribute"),
        "expected 'has no attribute' in error, got: {err_msg}"
    );
}

#[test]
fn module_function_recursion() {
    let dir = write_files(
        "from helper import fact\nprint(fact(6))\n",
        &[(
            "helper.lipo",
            "func fact(n):\n    if n <= 1:\n        return 1\n    return n * fact(n - 1)\n",
        )],
    );
    let src_path = dir.join("main.lip");
    let exe_path = dir.join("program");

    build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .unwrap();

    let output = Command::new(&exe_path).current_dir(&dir).output().unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "720");
}

// ============================================================================
// Conversions / builtins
// ============================================================================

#[test]
fn conversion_integer_all() {
    let output = compile_and_run(
        "print(integer(\"42\"))\nprint(integer(true))\nprint(integer(false))\nprint(integer(3.9))\nprint(integer(-3.9))\n",
    );
    assert_eq!(output, "42\n1\n0\n3\n-3");
}

#[test]
fn conversion_decimal_all() {
    let output = compile_and_run(
        "print(decimal(3))\nprint(decimal(true))\nprint(decimal(\"2.5\"))\nprint(decimal(2.5))\n",
    );
    assert_eq!(output, "3.0\n1.0\n2.5\n2.5");
}

#[test]
fn conversion_string_all() {
    let output = compile_and_run(
        "print(string(42))\nprint(string(true))\nprint(string(false))\nprint(string(none))\nprint(string(2.5))\nprint(string([1, 2]))\n",
    );
    assert_eq!(output, "42\ntrue\nfalse\nnone\n2.5\n[1, 2]");
}

#[test]
fn conversion_bool_all() {
    let output = compile_and_run(
        "print(bool(0))\nprint(bool(0.0))\nprint(bool(\"\"))\nprint(bool(\"false\"))\nprint(bool(none))\nprint(bool([1]))\nprint(bool({\"a\": 1}))\n",
    );
    assert_eq!(output, "false\nfalse\nfalse\ntrue\nfalse\ntrue\ntrue");
}

#[test]
fn conversion_integer_error() {
    expect_runtime_error("print(integer(\"abc\"))\n", "invalid literal");
}

#[test]
fn conversion_decimal_error() {
    expect_runtime_error("print(decimal(\"abc\"))\n", "could not convert");
}

#[test]
fn len_types() {
    let output = compile_and_run(
        "print(len(\"abc\"))\nprint(len([1, 2]))\nprint(len((1, 2, 3)))\nprint(len({\"a\": 1}))\nprint(len({1, 2}))\n",
    );
    assert_eq!(output, "3\n2\n3\n1\n2");
}

#[test]
fn len_error() {
    expect_runtime_error("print(len(5))\n", "has no len()");
}

#[test]
fn range_1arg() {
    let output = compile_and_run("print(range(4))\n");
    assert_eq!(output, "[0, 1, 2, 3]");
}

#[test]
fn range_2arg() {
    let output = compile_and_run("print(range(2, 5))\n");
    assert_eq!(output, "[2, 3, 4]");
}

#[test]
fn range_3arg() {
    let output = compile_and_run("print(range(1, 8, 2))\n");
    assert_eq!(output, "[1, 3, 5, 7]");
}

#[test]
fn diff_range_negative_step() {
    let output = compile_and_run("print(range(5, 0, -2))\n");
    assert_eq!(output, "[5, 3, 1]");
}

#[test]
fn diff_range_empty() {
    let output = compile_and_run("print(range(5, 2))\nprint(range(2, 5, -1))\n");
    assert_eq!(output, "[]\n[]");
}

#[test]
fn diff_range_arg_count() {
    expect_build_error("print(range(1, 2, 3, 4))\n", "takes 1 to 3 arguments");
}

// ============================================================================
// Differential test cases not yet covered above
// ============================================================================

#[test]
fn diff_int_div_negative() {
    let output = compile_and_run("print(-7 / 2)\nprint(7 / -2)\n");
    assert_eq!(output, "-3.5\n-3.5");
}

#[test]
fn diff_int_mod() {
    let output = compile_and_run("print(-10 % 3)\nprint(10 % -3)\nprint(-10 % -3)\nprint(7 % 3)\n");
    assert_eq!(output, "2\n-2\n-1\n1");
}

#[test]
fn diff_int_pow_op() {
    let output = compile_and_run("print(2 ** 10)\nprint(2 ** 0)\nprint((-2) ** 3)\n");
    assert_eq!(output, "1024\n1\n-8");
}

#[test]
fn diff_int_pow_negative_exp() {
    let output = compile_and_run("print(2 ** -1)\n");
    assert_eq!(output, "0.5");
}

#[test]
fn diff_decimal_arith() {
    let output =
        compile_and_run("print(1.5 + 2.5)\nprint(5.5 - 2.0)\nprint(2.5 * 4)\nprint(7.5 / 2.5)\n");
    assert_eq!(output, "4.0\n3.5\n10.0\n3.0");
}

#[test]
fn diff_mixed_numeric() {
    let output = compile_and_run("print(1 + 1.5)\nprint(2.5 * 2)\nprint(3 / 2)\n");
    assert_eq!(output, "2.5\n5.0\n1.5");
}

#[test]
fn diff_decimal_mod() {
    let output = compile_and_run("print(5.5 % 2)\nprint(-5.5 % 2)\n");
    assert_eq!(output, "1.5\n0.5");
}

#[test]
fn diff_decimal_pow() {
    let output = compile_and_run("print(2.0 ** 3)\nprint(9 ** 0.5)\n");
    assert_eq!(output, "8.0\n3.0");
}

#[test]
fn diff_div_precision() {
    let output = compile_and_run("print(1 / 3)\nprint(2 / 3)\nprint(10 / 2)\n");
    assert_eq!(output, "0.3333333333333333\n0.6666666666666666\n5.0");
}

#[test]
fn diff_negative_zero() {
    let output = compile_and_run("print(-0.0)\n");
    assert_eq!(output, "-0.0");
}

#[test]
fn diff_division_zero() {
    expect_runtime_error("print(10 / 0)\n", "division by zero");
}

#[test]
fn diff_mod_zero() {
    expect_runtime_error("print(10 % 0)\n", "division by zero");
}

#[test]
fn diff_bool_arith_error() {
    expect_runtime_error("print(true + 1)\n", "booleans in arithmetic");
}

#[test]
fn diff_bool_mul_error() {
    expect_runtime_error("print(true * 2)\n", "booleans in arithmetic");
}

#[test]
fn diff_bool_neg_error() {
    expect_runtime_error("print(-true)\n", "boolean");
}

#[test]
fn diff_string_sub_error() {
    expect_runtime_error("print(\"a\" - \"b\")\n", "Arithmetic requires numeric");
}

#[test]
fn diff_string_decimal_error() {
    expect_runtime_error("print(\"a\" * 2.0)\n", "Arithmetic requires numeric");
}

#[test]
fn diff_int_eq() {
    let output = compile_and_run("print(5 == 5)\nprint(5 != 5)\n");
    assert_eq!(output, "true\nfalse");
}

#[test]
fn diff_int_order() {
    let output =
        compile_and_run("print(3 < 5)\nprint(5 < 3)\nprint(5 > 3)\nprint(3 <= 3)\nprint(3 >= 5)\n");
    assert_eq!(output, "true\nfalse\ntrue\ntrue\nfalse");
}

#[test]
fn diff_decimal_order() {
    let output = compile_and_run("print(1.5 < 2.5)\nprint(2.5 >= 2.5)\n");
    assert_eq!(output, "true\ntrue");
}

#[test]
fn diff_mixed_eq() {
    let output = compile_and_run("print(1 == 1.0)\nprint(1.0 == 1)\nprint(true == 1)\nprint(true == 1.0)\nprint(2 == true)\nprint(false == 0)\n");
    assert_eq!(output, "true\ntrue\ntrue\ntrue\nfalse\ntrue");
}

#[test]
fn diff_mixed_order_error() {
    expect_runtime_error(
        "print(1 < 1.5)\n",
        "Cannot compare values of different types",
    );
}

#[test]
fn diff_bool_order_error() {
    expect_runtime_error("print(true < 2)\n", "Cannot compare booleans");
}

#[test]
fn diff_string_order() {
    let output =
        compile_and_run("print(\"a\" < \"b\")\nprint(\"b\" <= \"a\")\nprint(\"abc\" > \"ab\")\n");
    assert_eq!(output, "true\nfalse\ntrue");
}

#[test]
fn diff_identity() {
    let output = compile_and_run("print(none is none)\nprint(true is true)\nprint(1 is 1)\n");
    assert_eq!(output, "true\ntrue\ntrue");
}

#[test]
fn diff_bool_logic() {
    let output = compile_and_run(
        "print(true and false)\nprint(false or true)\nprint(not true)\nprint(not false)\n",
    );
    assert_eq!(output, "false\ntrue\nfalse\ntrue");
}

#[test]
fn diff_truthiness() {
    let output = compile_and_run(
        "print(bool(0))\nprint(bool(1))\nprint(bool(\"\"))\nprint(bool(\"x\"))\nprint(bool([]))\nprint(bool([0]))\nprint(bool({}))\nprint(bool({\"a\": 1}))\nprint(bool(none))\n",
    );
    assert_eq!(
        output,
        "false\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse"
    );
}

#[test]
fn diff_logic_truthiness() {
    let output =
        compile_and_run("print(0 or \"\")\nprint(1 and \"x\")\nprint(not [])\nprint(not [1])\n");
    assert_eq!(output, "false\ntrue\ntrue\nfalse");
}

#[test]
fn diff_logic_eager() {
    let output = compile_and_run(
        "x = 0\nfunc bump():\n    global x\n    x = x + 1\n    return true\nprint(false and bump())\nprint(x)\n",
    );
    assert_eq!(output, "false\n1");
}

#[test]
fn diff_in_ops() {
    let output = compile_and_run(
        "print(\"ell\" in \"hello\")\nprint(\"x\" in \"hello\")\nprint(1 in [1, 2])\nprint(\"a\" in {\"a\": 1})\nprint(1 in {1, 2})\nprint(3 in (1, 2))\n",
    );
    assert_eq!(output, "true\nfalse\ntrue\ntrue\ntrue\nfalse");
}

#[test]
fn diff_in_error() {
    expect_runtime_error("print(1 in 5)\n", "not iterable");
}

#[test]
fn diff_str_empty() {
    let output = compile_and_run("print(\"\")\nprint(len(\"\"))\n");
    assert_eq!(output, "0");
}

#[test]
fn diff_str_concat() {
    let output = compile_and_run("print(\"Hello \" + \"World\")\nprint(\"a\" + \"b\" + \"c\")\n");
    assert_eq!(output, "Hello World\nabc");
}

#[test]
fn diff_str_len() {
    let output = compile_and_run("print(len(\"hello\"))\nprint(len(\"héllo\"))\n");
    assert_eq!(output, "5\n5");
}

#[test]
fn diff_str_index() {
    let output = compile_and_run("s = \"hello\"\nprint(s[0])\nprint(s[-1])\nprint(s[4])\n");
    assert_eq!(output, "h\no\no");
}

#[test]
fn diff_str_index_error() {
    expect_runtime_error("s = \"abc\"\nprint(s[3])\n", "string index out of range");
}

#[test]
fn diff_str_slice() {
    let output = compile_and_run("s = \"hello\"\nprint(s[1:4])\nprint(s[0:2])\nprint(s[2:3])\n");
    assert_eq!(output, "ell\nhe\nl");
}

#[test]
fn diff_str_slice_step() {
    let output =
        compile_and_run("s = \"abcdef\"\nprint(s[::2])\nprint(s[::-2])\nprint(s[4:1:-1])\n");
    assert_eq!(output, "ace\nfdb\nedc");
}

#[test]
fn diff_str_reverse_slice() {
    let output = compile_and_run("s = \"Lipogram\"\nprint(s[::-1])\n");
    assert_eq!(output, "margopiL");
}

#[test]
fn diff_str_methods() {
    let output = compile_and_run("s = \" Hello World \"\nprint(s.lower())\nprint(s.upper())\nprint(s.strip())\nprint(s.lstrip())\nprint(s.rstrip())\nprint(\"xyx\".strip(\"x\"))\n");
    assert_eq!(
        output,
        "hello world \n HELLO WORLD \nHello World\nHello World \n Hello World\ny"
    );
}

#[test]
fn diff_str_split() {
    let output = compile_and_run(
        "print(\"a-b-c\".split(\"-\"))\nprint(\"a b  c\".split())\nprint(\"a,b,c\".split(\",\", 1))\nprint(\"a b c\".split(\" \", 1))\nprint(\"a--b\".rsplit(\"-\", 1))\n",
    );
    assert_eq!(
        output,
        "['a', 'b', 'c']\n['a', 'b', 'c']\n['a', 'b,c']\n['a', 'b c']\n['a-', 'b']"
    );
}

#[test]
fn diff_str_join() {
    let output = compile_and_run("print(\"-\".join([\"a\", \"b\", \"c\"]))\n");
    assert_eq!(output, "a-b-c");
}

#[test]
fn diff_str_affix() {
    let output = compile_and_run("print(\"abc\".startswith(\"ab\"))\nprint(\"abc\".endswith(\"bc\"))\nprint(\"abc\".startswith(\"b\"))\n");
    assert_eq!(output, "true\ntrue\nfalse");
}

#[test]
fn diff_str_find() {
    let output = compile_and_run(
        "print(\"banana\".find(\"na\"))\nprint(\"banana\".find(\"z\"))\nprint(\"banana\".rfind(\"na\"))\nprint(\"banana\".count(\"an\"))\n",
    );
    assert_eq!(output, "2\n-1\n4\n2");
}

#[test]
fn diff_str_index_method() {
    let output = compile_and_run("print(\"banana\".index(\"na\"))\n");
    assert_eq!(output, "2");
}

#[test]
fn diff_str_index_method_error() {
    expect_runtime_error("print(\"banana\".index(\"z\"))\n", "substring not found");
}

#[test]
fn diff_str_replace() {
    let output = compile_and_run(
        "print(\"abc\".replace(\"b\", \"XX\"))\nprint(\"aaaa\".replace(\"a\", \"b\", 2))\n",
    );
    assert_eq!(output, "aXXc\nbbaa");
}

#[test]
fn diff_str_case0() {
    let output = compile_and_run(
        "s = \"hello\"\nprint(s.capitalize())\nprint(s.title())\nprint(s.swapcase())\nprint(\"ABC\".swapcase())\n",
    );
    assert_eq!(output, "Hello\nHello\nHELLO\nabc");
}

#[test]
fn diff_str_pad() {
    let output = compile_and_run(
        "print(\"hi\".center(6, \"*\"))\nprint(\"hi\".ljust(5, \".\"))\nprint(\"hi\".rjust(5, \".\"))\nprint(\"42\".zfill(5))\nprint(\"-42\".zfill(5))\n",
    );
    assert_eq!(output, "**hi**\nhi...\n...hi\n00042\n-0042");
}

#[test]
fn diff_str_predicates() {
    let output = compile_and_run(
        "print(\"123\".isdigit())\nprint(\"abc\".isalpha())\nprint(\"a1\".isalnum())\nprint(\" \\t\".isspace())\nprint(\"abc\".islower())\nprint(\"ABC\".isupper())\n",
    );
    assert_eq!(output, "true\ntrue\ntrue\ntrue\ntrue\ntrue");
}

#[test]
fn diff_str_mul() {
    let output = compile_and_run("print(\"ab\" * 3)\nprint(3 * \"ab\")\nprint(\"x\" * 0)\n");
    assert_eq!(output, "ababab\nababab");
}

#[test]
fn diff_str_comma_print() {
    let output = compile_and_run(
        "print(\"a\", \"b\")\nprint(\"a\",\"b\")\nprint(\"a\", \"b\", \"c\")\nprint(1, 2)\n",
    );
    assert_eq!(output, "a b\nab\na b c\n1 2");
}

#[test]
fn diff_str_interp() {
    let output = compile_and_run(
        "name = \"Alex\"\nage = 18\nprint(\"Name is ${name}\")\nprint(\"Age next year: ${age + 1}\")\nprint(\"${name}:${age}\")\n",
    );
    assert_eq!(output, "Name is Alex\nAge next year: 19\nAlex:18");
}

#[test]
fn diff_str_interp_container() {
    let output = compile_and_run("x = [1, 2]\nprint(\"list=${x}\")\n");
    assert_eq!(output, "list=[1, 2]");
}

#[test]
fn diff_str_interp_bool_none() {
    let output = compile_and_run("print(\"${true} ${false} ${none}\")\n");
    assert_eq!(output, "true false none");
}

#[test]
fn diff_str_eq() {
    let output = compile_and_run("print(\"abc\" == \"abc\")\nprint(\"abc\" != \"abd\")\n");
    assert_eq!(output, "true\ntrue");
}

#[test]
fn diff_list_lit_print() {
    let output = compile_and_run("x = [1, 2, 3]\nprint(x)\nprint(len(x))\n");
    assert_eq!(output, "[1, 2, 3]\n3");
}

#[test]
fn diff_list_empty() {
    let output = compile_and_run("x = []\nprint(x)\nprint(len(x))\n");
    assert_eq!(output, "[]\n0");
}

#[test]
fn diff_list_index() {
    let output =
        compile_and_run("x = [10, 20, 30]\nprint(x[0])\nprint(x[1])\nprint(x[-1])\nprint(x[-3])\n");
    assert_eq!(output, "10\n20\n30\n10");
}

#[test]
fn diff_list_index_error() {
    expect_runtime_error("x = [1]\nprint(x[2])\n", "list index out of range");
}

#[test]
fn diff_list_slice() {
    let output = compile_and_run(
        "x = [0, 1, 2, 3, 4]\nprint(x[1:4])\nprint(x[::2])\nprint(x[::-1])\nprint(x[4:0:-2])\n",
    );
    assert_eq!(output, "[1, 2, 3]\n[0, 2, 4]\n[4, 3, 2, 1, 0]\n[4, 2]");
}

#[test]
fn diff_list_slice_step_zero() {
    expect_runtime_error(
        "x = [1, 2, 3]\nprint(x[::0])\n",
        "slice step cannot be zero",
    );
}

#[test]
fn diff_list_item_assign() {
    let output = compile_and_run("x = [1, 2, 3]\nx[0] = 9\nx[-1] = 7\nprint(x)\n");
    assert_eq!(output, "[9, 2, 7]");
}

#[test]
fn diff_list_slice_assign() {
    let output =
        compile_and_run("x = [1, 2, 3, 4]\nx[1:3] = [9]\nprint(x)\nx[1:1] = [7, 8]\nprint(x)\n");
    assert_eq!(output, "[1, 9, 4]\n[1, 7, 8, 9, 4]");
}

#[test]
fn diff_list_slice_assign_extended() {
    let output = compile_and_run("x = [1, 2, 3, 4]\nx[::2] = [10, 20]\nprint(x)\n");
    assert_eq!(output, "[10, 2, 20, 4]");
}

#[test]
fn diff_list_slice_assign_error() {
    expect_runtime_error("x = [1, 2, 3, 4]\nx[::2] = [1]\n", "attempt to assign");
}

#[test]
fn diff_list_nested() {
    let output =
        compile_and_run("x = [[1, 2], [3, 4]]\nprint(x)\nprint(x[0][0])\nprint(x[1][1])\n");
    assert_eq!(output, "[[1, 2], [3, 4]]\n1\n4");
}

#[test]
fn diff_list_strings() {
    let output = compile_and_run("x = [\"a\", \"b\", \"c\"]\nprint(x)\nprint(x[1])\n");
    assert_eq!(output, "['a', 'b', 'c']\nb");
}

#[test]
fn diff_list_nested_types() {
    let output = compile_and_run("x = [true, none, [1], {\"a\": 1}]\nprint(x)\n");
    assert_eq!(output, "[True, None, [1], {'a': 1}]");
}

#[test]
fn diff_list_add_mul() {
    let output = compile_and_run("print([1, 2] + [3])\nprint([1, 2] * 2)\nprint(2 * [1])\n");
    assert_eq!(output, "[1, 2, 3]\n[1, 2, 1, 2]\n[1, 1]");
}

#[test]
fn diff_list_aliasing() {
    let output = compile_and_run(
        "a = [1, 2]\nb = a\nb.append(3)\nprint(a)\nprint(a is b)\nprint(a == b)\nc = [1, 2, 3]\nprint(a is c)\nprint(a == c)\n",
    );
    assert_eq!(output, "[1, 2, 3]\ntrue\ntrue\nfalse\ntrue");
}

#[test]
fn diff_list_append_self() {
    let output = compile_and_run("x = [1]\nx.append(x)\nprint(x)\nprint(x == x)\n");
    assert_eq!(output, "[1, [...]]\ntrue");
}

#[test]
fn diff_list_clear_copy() {
    let output = compile_and_run(
        "x = [1, 2]\ny = x.copy()\ny.append(3)\nprint(x)\nprint(y)\nx.clear()\nprint(x)\nprint(y)\n",
    );
    assert_eq!(output, "[1, 2]\n[1, 2, 3]\n[]\n[1, 2, 3]");
}

#[test]
fn diff_list_sort() {
    let output = compile_and_run(
        "x = [3, 1, 2]\nx.sort()\nprint(x)\ny = [\"b\", \"a\", \"c\"]\ny.sort()\nprint(y)\n",
    );
    assert_eq!(output, "[1, 2, 3]\n['a', 'b', 'c']");
}

#[test]
fn diff_list_sort_stability() {
    let output = compile_and_run("x = [3, 1, 3, 2, 1]\nx.sort()\nprint(x)\n");
    assert_eq!(output, "[1, 1, 2, 3, 3]");
}

#[test]
fn diff_tuple_lit() {
    let output =
        compile_and_run("t = (10, 20, 30)\nprint(t)\nprint(len(t))\nprint(t[0])\nprint(t[-1])\n");
    assert_eq!(output, "(10, 20, 30)\n3\n10\n30");
}

#[test]
fn diff_tuple_slice() {
    let output = compile_and_run("t = (1, 2, 3, 4)\nprint(t[1:3])\nprint(t[::-1])\n");
    assert_eq!(output, "(2, 3)\n(4, 3, 2, 1)");
}

#[test]
fn diff_tuple_eq() {
    let output = compile_and_run(
        "print((1, 2) == (1, 2))\nprint((1, 2) == (1, 3))\nprint((1, 2) == [1, 2])\n",
    );
    assert_eq!(output, "true\nfalse\nfalse");
}

#[test]
fn diff_tuple_ops() {
    let output = compile_and_run("print((1, 2) + (3,))\nprint((1, 2) * 2)\n");
    assert_eq!(output, "(1, 2, 3)\n(1, 2, 1, 2)");
}

#[test]
fn diff_tuple_methods() {
    let output = compile_and_run("t = (1, 2, 1, 3)\nprint(t.count(1))\nprint(t.index(3))\n");
    assert_eq!(output, "2\n3");
}

#[test]
fn diff_tuple_index_missing() {
    expect_runtime_error("t = (1, 2)\nprint(t.index(9))\n", "not in tuple");
}

#[test]
fn diff_dict_lit() {
    let output = compile_and_run("d = {\"a\": 1, \"b\": 2}\nprint(d)\nprint(len(d))\n");
    assert_eq!(output, "{'a': 1, 'b': 2}\n2");
}

#[test]
fn diff_dict_empty() {
    let output = compile_and_run("d = {}\nprint(d)\nprint(len(d))\n");
    assert_eq!(output, "{}\n0");
}

#[test]
fn diff_dict_indexing() {
    let output = compile_and_run(
        "d = {\"a\": 1, \"b\": 2}\nprint(d[\"a\"])\nd[\"c\"] = 3\nd[\"a\"] = 9\nprint(d[\"a\"])\nprint(d[\"c\"])\nprint(d)\n",
    );
    assert_eq!(output, "1\n9\n3\n{'a': 9, 'b': 2, 'c': 3}");
}

#[test]
fn diff_dict_int_keys() {
    let output = compile_and_run("d = {1: \"one\", 2: \"two\"}\nprint(d[1])\nprint(d)\n");
    assert_eq!(output, "one\n{1: 'one', 2: 'two'}");
}

#[test]
fn diff_dict_eq() {
    let output = compile_and_run(
        "print({\"a\": 1} == {\"a\": 1})\nprint({\"a\": 1} == {\"b\": 1})\nprint({\"a\": [1]} == {\"a\": [1]})\n",
    );
    assert_eq!(output, "true\nfalse\ntrue");
}

#[test]
fn diff_dict_popitem_order() {
    let output = compile_and_run("d = {\"a\": 1, \"b\": 2}\nprint(d.popitem())\nprint(d)\n");
    assert_eq!(output, "('b', 2)\n{'a': 1}");
}

#[test]
fn diff_dict_bool_int_key() {
    let output = compile_and_run("d = {1: \"a\"}\nd[true] = \"b\"\nprint(len(d))\nprint(d[1])\n");
    assert_eq!(output, "1\nb");
}

#[test]
fn diff_dict_unhashable_key() {
    expect_runtime_error("d = {}\nd[[1]] = 2\n", "unhashable type");
}

#[test]
fn diff_conv_integer() {
    let output = compile_and_run(
        "print(integer(\"42\"))\nprint(integer(true))\nprint(integer(false))\nprint(integer(3.9))\nprint(integer(-3.9))\n",
    );
    assert_eq!(output, "42\n1\n0\n3\n-3");
}

#[test]
fn diff_conv_decimal() {
    let output = compile_and_run(
        "print(decimal(3))\nprint(decimal(true))\nprint(decimal(\"2.5\"))\nprint(decimal(2.5))\n",
    );
    assert_eq!(output, "3.0\n1.0\n2.5\n2.5");
}

#[test]
fn diff_conv_string() {
    let output = compile_and_run(
        "print(string(42))\nprint(string(true))\nprint(string(false))\nprint(string(none))\nprint(string(2.5))\nprint(string([1, 2]))\n",
    );
    assert_eq!(output, "42\ntrue\nfalse\nnone\n2.5\n[1, 2]");
}

#[test]
fn diff_conv_bool() {
    let output = compile_and_run(
        "print(bool(0))\nprint(bool(0.0))\nprint(bool(\"\"))\nprint(bool(\"false\"))\nprint(bool(none))\nprint(bool([1]))\nprint(bool({\"a\": 1}))\n",
    );
    assert_eq!(output, "false\nfalse\nfalse\ntrue\nfalse\ntrue\ntrue");
}

#[test]
fn diff_conv_integer_error() {
    expect_runtime_error("print(integer(\"abc\"))\n", "invalid literal");
}

#[test]
fn diff_conv_decimal_error() {
    expect_runtime_error("print(decimal(\"abc\"))\n", "could not convert");
}

#[test]
fn diff_len_types() {
    let output = compile_and_run(
        "print(len(\"abc\"))\nprint(len([1, 2]))\nprint(len((1, 2, 3)))\nprint(len({\"a\": 1}))\nprint(len({1, 2}))\n",
    );
    assert_eq!(output, "3\n2\n3\n1\n2");
}

#[test]
fn diff_len_error() {
    expect_runtime_error("print(len(5))\n", "has no len()");
}

#[test]
fn diff_range_1arg() {
    let output = compile_and_run("print(range(4))\n");
    assert_eq!(output, "[0, 1, 2, 3]");
}

#[test]
fn diff_range_2arg() {
    let output = compile_and_run("print(range(2, 5))\n");
    assert_eq!(output, "[2, 3, 4]");
}

#[test]
fn diff_range_3arg() {
    let output = compile_and_run("print(range(1, 8, 2))\n");
    assert_eq!(output, "[1, 3, 5, 7]");
}

// ============================================================================
// Extension tests
// ============================================================================

#[test]
fn ext_pow_builtin() {
    let output = compile_and_run("print(pow(2, 10))\nprint(pow(9, 0.5))\nprint(pow(2, -1))\n");
    assert_eq!(output, "1024\n3.0\n0.5");
}

#[test]
fn ext_pow_builtin_error() {
    expect_runtime_error(
        "print(pow(2, 10, 3))\n",
        "pow() takes exactly two arguments",
    );
}

#[test]
fn ext_string_escapes() {
    let output = compile_and_run(
        "print(\"a\\nb\\tc\")\nprint(\"quote:\\\" backslash:\\\\\")\nprint(len(\"\\n\"))\n",
    );
    assert_eq!(output, "a\nb\tc\nquote:\" backslash:\\\n1");
}

#[test]
fn ext_slice_omitted_low() {
    let output = compile_and_run("x = [0, 1, 2, 3, 4]\nprint(x[2:])\nprint(x[:2])\nprint(x[:])\nprint(x[-2:])\nprint(x[:-2])\n");
    assert_eq!(
        output,
        "[2, 3, 4]\n[0, 1]\n[0, 1, 2, 3, 4]\n[3, 4]\n[0, 1, 2]"
    );
}

#[test]
fn ext_string_slice_omitted() {
    let output = compile_and_run(
        "s = \"abcdef\"\nprint(s[2:])\nprint(s[:2])\nprint(s[:])\nprint(s[-2:])\nprint(s[:-2])\n",
    );
    assert_eq!(output, "cdef\nab\nabcdef\nef\nabcd");
}

#[test]
fn ext_not_in() {
    let output = compile_and_run(
        "print(3 not in [1, 2])\nprint(\"a\" not in \"bc\")\nprint(\"a\" not in {\"b\": 1})\n",
    );
    assert_eq!(output, "true\ntrue\ntrue");
}

#[test]
fn ext_for_over_list() {
    let output = compile_and_run("for x in [1, 2, 3]:\n    print(x)\n");
    assert_eq!(output, "1\n2\n3");
}

#[test]
fn ext_for_over_string() {
    let output = compile_and_run("for c in \"abc\":\n    print(c)\n");
    assert_eq!(output, "a\nb\nc");
}

#[test]
fn ext_for_over_tuple() {
    let output = compile_and_run("for x in (4, 5):\n    print(x)\n");
    assert_eq!(output, "4\n5");
}

#[test]
fn ext_tuple_empty_single() {
    let output = compile_and_run("print(())\nprint((3,))\nprint(len((3,)))\n");
    assert_eq!(output, "()\n(3,)\n1");
}

#[test]
fn ext_tuple_trailing_comma() {
    let output = compile_and_run("print((1, 2,))\n");
    assert_eq!(output, "(1, 2)");
}

#[test]
fn ext_set_deterministic_print() {
    let output = compile_and_run("print({3, 1, 2})\nprint({1, 2, 3, 2})\n");
    assert_eq!(output, "{3, 1, 2}\n{1, 2, 3}");
}

#[test]
fn ext_set_print_empty() {
    let output = compile_and_run("s = {1}\ns.remove(1)\nprint(s)\n");
    assert_eq!(output, "set()");
}

#[test]
fn ext_range_float_values() {
    let output = compile_and_run("print(range(1.0, 3.0))\nprint(range(0.0, 1.0, 0.25))\n");
    assert_eq!(output, "[1.0, 2.0]\n[0.0, 0.25, 0.5, 0.75]");
}

// ============================================================================
// Deferred features - must be rejected with clear diagnostics
// ============================================================================

#[test]
fn deferred_try_except() {
    expect_build_error(
        "try:\n    print(\"x\")\nexcept:\n    print(\"y\")\n",
        "try/except/finally is not supported",
    );
}

#[test]
fn deferred_try_finally() {
    expect_build_error(
        "try:\n    print(\"x\")\nfinally:\n    print(\"y\")\n",
        "try/except/finally is not supported",
    );
}

#[test]
fn deferred_raise() {
    expect_build_error("raise ValueError(\"bad\")\n", "raise is not supported");
}

#[test]
fn deferred_nonlocal() {
    expect_build_error(
        "func outer():\n    x = 1\n    func inner():\n        nonlocal x\n        x = 2\n",
        "nested function definitions are not supported",
    );
}

#[test]
fn deferred_nested_function() {
    expect_build_error(
        "func outer():\n    func inner():\n        return 1\n    return inner()\nprint(outer())\n",
        "nested function definitions are not supported",
    );
}

#[test]
fn deferred_first_class_function() {
    expect_build_error(
        "func add(a, b):\n    return a + b\nf = add\nprint(f(1, 2))\n",
        "first-class functions are not supported",
    );
}

// ============================================================================
// Unreachable after return - deliberate design difference
// Shakespeare rejects unreachable code after return to prevent invalid LLVM IR
// ============================================================================

#[test]
fn unreachable_after_return() {
    expect_build_error(
        "func f():\n    return 1\n    print(\"x\")\nprint(f())\n",
        "unreachable statement after terminator",
    );
}
