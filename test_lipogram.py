import unittest
import os
import sys
import tempfile
import shutil
from lipogram import run_source


def run(src, source_dir=""):
    interp = run_source(src, source_dir=source_dir)
    return interp


class TestVariableCreation(unittest.TestCase):
    def test_integer_assignment(self):
        interp = run("x = 5\n")
        self.assertEqual(interp.env["x"], 5)

    def test_negative_integer(self):
        interp = run("score = -50\n")
        self.assertEqual(interp.env["score"], -50)

    def test_decimal_assignment(self):
        interp = run("height = 1.75\n")
        self.assertEqual(interp.env["height"], 1.75)

    def test_string_double_quote(self):
        interp = run('name = "Alex"\n')
        self.assertEqual(interp.env["name"], "Alex")

    def test_string_single_quote(self):
        interp = run("greeting = 'Hello!'\n")
        self.assertEqual(interp.env["greeting"], "Hello!")

    def test_boolean_true(self):
        interp = run("isStudent = true\n")
        self.assertEqual(interp.env["isStudent"], True)

    def test_boolean_false(self):
        interp = run("isFinished = false\n")
        self.assertEqual(interp.env["isFinished"], False)


class TestReassignment(unittest.TestCase):
    def test_reassignment_same_type(self):
        interp = run("x = 5\nx = 10\n")
        self.assertEqual(interp.env["x"], 10)

    def test_type_change_through_reassignment(self):
        interp = run('x = 5\nx = "Hello"\n')
        self.assertEqual(interp.env["x"], "Hello")

    def test_mutability(self):
        interp = run("x = 1\nx = 2\nx = 3\n")
        self.assertEqual(interp.env["x"], 3)


class TestNamingStyles(unittest.TestCase):
    def test_camel_case(self):
        interp = run('playerName = "Alex"\n')
        self.assertEqual(interp.env["playerName"], "Alex")

    def test_snake_case(self):
        interp = run("player_score = 100\n")
        self.assertEqual(interp.env["player_score"], 100)

    def test_upper_case(self):
        interp = run("MAXSPEED = 250\n")
        self.assertEqual(interp.env["MAXSPEED"], 250)


class TestTypes(unittest.TestCase):
    def test_all_four_types(self):
        interp = run("age = 18\nheight = 1.75\nisStudent = true\nname = \"Alex\"\n")
        self.assertEqual(interp.env["age"], 18)
        self.assertEqual(interp.env["height"], 1.75)
        self.assertEqual(interp.env["isStudent"], True)
        self.assertEqual(interp.env["name"], "Alex")

    def test_both_quote_styles_same_type(self):
        d = run('a = "x"\nb = \'x\'\n')
        self.assertEqual(d.env["a"], d.env["b"])
        self.assertIsInstance(d.env["a"], str)
        self.assertIsInstance(d.env["b"], str)

    def test_decimal_literal(self):
        interp = run("pi = 3.14159\n")
        self.assertAlmostEqual(interp.env["pi"], 3.14159)


class TestTypeConversion(unittest.TestCase):
    def test_string_of_int(self):
        interp = run("x = string(18)\n")
        self.assertEqual(interp.env["x"], "18")

    def test_string_of_decimal(self):
        interp = run("x = string(1.75)\n")
        self.assertEqual(interp.env["x"], "1.75")

    def test_string_of_bool(self):
        interp = run("x = string(true)\n")
        self.assertEqual(interp.env["x"], "true")

    def test_integer_truncates(self):
        interp = run("x = integer(5.9)\n")
        self.assertEqual(interp.env["x"], 5)

    def test_integer_negative_truncates(self):
        interp = run("x = integer(-5.9)\n")
        self.assertEqual(interp.env["x"], -5)

    def test_decimal_of_int(self):
        interp = run("x = decimal(5)\n")
        self.assertEqual(interp.env["x"], 5.0)

    def test_decimal_of_decimal(self):
        interp = run("x = decimal(1.75)\n")
        self.assertEqual(interp.env["x"], 1.75)

    def test_conversion_can_be_printed(self):
        interp = run("print(string(18))\n")
        self.assertEqual(interp.output, ["18"])


class TestPrinting(unittest.TestCase):
    def test_print_literal_string(self):
        interp = run('print("Hello World")\n')
        self.assertEqual(interp.output, ["Hello World"])

    def test_print_variable(self):
        interp = run('name = "Alex"\nprint(name)\n')
        self.assertEqual(interp.output, ["Alex"])

    def test_print_integer(self):
        interp = run("print(5)\n")
        self.assertEqual(interp.output, ["5"])

    def test_print_decimal(self):
        interp = run("print(1.75)\n")
        self.assertEqual(interp.output, ["1.75"])

    def test_print_boolean(self):
        interp = run("print(true)\n")
        self.assertEqual(interp.output, ["true"])

    def test_print_newline_appended(self):
        interp = run('print("a")\nprint("b")\n')
        self.assertEqual(interp.output, ["a", "b"])

    def test_print_multiple_args_with_space(self):
        interp = run('name = "Alex"\nage = 18\nprint(name, age)\n')
        self.assertEqual(interp.output, ["Alex 18"])

    def test_print_multiple_args_no_space(self):
        interp = run('name = "Alex"\nage = 18\nprint(name,age)\n')
        self.assertEqual(interp.output, ["Alex18"])

    def test_print_text_and_variable(self):
        interp = run('name = "Alex"\nprint("Hello", name)\n')
        self.assertEqual(interp.output, ["Hello Alex"])

    def test_print_three_args(self):
        interp = run('a = "X"\nb = 2\nc = true\nprint(a, b, c)\n')
        self.assertEqual(interp.output, ["X 2 true"])


class TestUndefinedVariable(unittest.TestCase):
    def test_undefined_variable_raises(self):
        with self.assertRaises(RuntimeError) as ctx:
            run("print(foo)\n")
        self.assertIn("foo", str(ctx.exception))


class TestArithmetic(unittest.TestCase):
    def test_addition(self):
        interp = run("a = 10 + 5\n")
        self.assertEqual(interp.env["a"], 15)

    def test_subtraction(self):
        interp = run("a = 10 - 5\n")
        self.assertEqual(interp.env["a"], 5)

    def test_multiplication(self):
        interp = run("a = 10 * 5\n")
        self.assertEqual(interp.env["a"], 50)

    def test_division_decimal(self):
        interp = run("result = 10 / 2\n")
        self.assertEqual(interp.env["result"], 5.0)

    def test_modulo(self):
        interp = run("e = 10 % 3\n")
        self.assertEqual(interp.env["e"], 1)

    def test_exponentiation(self):
        interp = run("f = 2 ** 3\n")
        self.assertEqual(interp.env["f"], 8)

    def test_precedence(self):
        interp = run("result = 5 + 3 * 2\n")
        self.assertEqual(interp.env["result"], 11)

    def test_parentheses(self):
        interp = run("result = (10 + 5) * 2\n")
        self.assertEqual(interp.env["result"], 30)

    def test_unary_minus(self):
        interp = run("x = -10\n")
        self.assertEqual(interp.env["x"], -10)

    def test_negative_decimal_literal(self):
        interp = run("temperature = -2.5\n")
        self.assertEqual(interp.env["temperature"], -2.5)

    def test_arithmetic_with_variables(self):
        interp = run("a = 10\nb = 3\nc = a + b\n")
        self.assertEqual(interp.env["c"], 13)

    def test_division_always_decimal(self):
        interp = run("result = 7 / 2\n")
        self.assertEqual(interp.env["result"], 3.5)

    def test_add_int_and_decimal(self):
        interp = run("x = 1 + 2.5\n")
        self.assertEqual(interp.env["x"], 3.5)


class TestComparisons(unittest.TestCase):
    def test_eq(self):
        interp = run("print(10 == 5)\n")
        self.assertEqual(interp.output, ["false"])

    def test_ne(self):
        interp = run("print(10 != 5)\n")
        self.assertEqual(interp.output, ["true"])

    def test_gt(self):
        interp = run("print(10 > 5)\n")
        self.assertEqual(interp.output, ["true"])

    def test_lt(self):
        interp = run("print(10 < 5)\n")
        self.assertEqual(interp.output, ["false"])

    def test_ge(self):
        interp = run("print(10 >= 10)\n")
        self.assertEqual(interp.output, ["true"])

    def test_le(self):
        interp = run("print(5 <= 10)\n")
        self.assertEqual(interp.output, ["true"])

    def test_comparison_prints_lowercase(self):
        interp = run("print(5 == 5)\nprint(5 == 3)\n")
        self.assertEqual(interp.output, ["true", "false"])



class TestLogical(unittest.TestCase):
    def test_and(self):
        interp = run("print(true and false)\n")
        self.assertEqual(interp.output, ["false"])

    def test_or(self):
        interp = run("print(false or true)\n")
        self.assertEqual(interp.output, ["true"])

    def test_not(self):
        interp = run("print(not true)\n")
        self.assertEqual(interp.output, ["false"])

    def test_logical_precedence(self):
        interp = run("print(true or false and false)\n")
        self.assertEqual(interp.output, ["true"])

    def test_not_before_and(self):
        interp = run("print(not false and true)\n")
        self.assertEqual(interp.output, ["true"])


class TestIfStatements(unittest.TestCase):
    def test_if_true(self):
        interp = run('age = 18\nif age >= 18:\n    print("Adult")\n')
        self.assertEqual(interp.output, ["Adult"])

    def test_if_false_no_output(self):
        interp = run('age = 10\nif age >= 18:\n    print("Adult")\n')
        self.assertEqual(interp.output, [])

    def test_if_else(self):
        interp = run('age = 10\nif age >= 18:\n    print("Adult")\nelse:\n    print("Minor")\n')
        self.assertEqual(interp.output, ["Minor"])

    def test_elif(self):
        interp = run('age = 13\nif age >= 18:\n    print("Adult")\nelif age >= 13:\n    print("Teenager")\nelse:\n    print("Child")\n')
        self.assertEqual(interp.output, ["Teenager"])

    def test_elif_chain(self):
        interp = run('age = 7\nif age >= 18:\n    print("Adult")\nelif age >= 13:\n    print("Teenager")\nelse:\n    print("Child")\n')
        self.assertEqual(interp.output, ["Child"])

    def test_nested_if(self):
        interp = run('age = 22\nif age >= 18:\n    if age >= 21:\n        print("Adult")\n    else:\n        print("Young adult")\n')
        self.assertEqual(interp.output, ["Adult"])



class TestWhileLoops(unittest.TestCase):
    def test_while_basic(self):
        src = ("count = 0\n"
               "while count < 3:\n"
               "    print(count)\n"
               "    count = count + 1\n")
        interp = run(src)
        self.assertEqual(interp.output, ["0", "1", "2"])


class TestForLoopsAndRange(unittest.TestCase):
    def test_range_one_arg(self):
        interp = run("for i in range(3):\n    print(i)\n")
        self.assertEqual(interp.output, ["0", "1", "2"])

    def test_range_two_args(self):
        interp = run("for i in range(2, 6):\n    print(i)\n")
        self.assertEqual(interp.output, ["2", "3", "4", "5"])

    def test_range_three_args(self):
        interp = run("for i in range(0, 10, 2):\n    print(i)\n")
        self.assertEqual(interp.output, ["0", "2", "4", "6", "8"])

    def test_negative_step(self):
        interp = run("for i in range(5, 0, -1):\n    print(i)\n")
        self.assertEqual(interp.output, ["5", "4", "3", "2", "1"])

    def test_for_variable_used(self):
        interp = run("total = 0\nfor i in range(3):\n    total = total + i\n")
        self.assertEqual(interp.env["total"], 3)



class TestBreakContinue(unittest.TestCase):
    def test_break(self):
        src = ("for i in range(10):\n"
               "    if i == 5:\n"
               "        break\n"
               "    print(i)\n")
        interp = run(src)
        self.assertEqual(interp.output, ["0", "1", "2", "3", "4"])

    def test_continue(self):
        src = ("for i in range(5):\n"
               "    if i == 2:\n"
               "        continue\n"
               "    print(i)\n")
        interp = run(src)
        self.assertEqual(interp.output, ["0", "1", "3", "4"])

    def test_break_in_while(self):
        src = ("count = 0\n"
               "while count < 10:\n"
               "    if count == 3:\n"
               "        break\n"
               "    print(count)\n"
               "    count = count + 1\n")
        interp = run(src)
        self.assertEqual(interp.output, ["0", "1", "2"])

    def test_nested_break_breaks_inner(self):
        src = ("for i in range(3):\n"
               "    for j in range(3):\n"
               "        if j == 1:\n"
               "            break\n"
               "        print(j)\n")
        interp = run(src)
        self.assertEqual(interp.output, ["0", "0", "0"])

    def test_break_outside_loop_raises(self):
        with self.assertRaises(RuntimeError):
            run("break\n")

    def test_continue_outside_loop_raises(self):
        with self.assertRaises(RuntimeError):
            run("continue\n")


class TestErrors(unittest.TestCase):
    def test_undefined_variable(self):
        with self.assertRaises(RuntimeError) as ctx:
            run("print(foo)\n")
        self.assertIn("foo", str(ctx.exception))

    def test_syntax_error_unexpected_char(self):
        with self.assertRaises(SyntaxError):
            run("x = @\n")

    def test_boolean_in_arithmetic_raises(self):
        with self.assertRaises(RuntimeError):
            run("x = true + 1\n")

    def test_type_mismatch_add_raises(self):
        with self.assertRaises(RuntimeError):
            run('x = 5 + "a"\n')

    def test_range_step_zero_raises(self):
        with self.assertRaises(RuntimeError):
            run("for i in range(5, 0, 0):\n    print(i)\n")



class TestNoneAndBool(unittest.TestCase):
    def test_none_literal(self):
        interp = run("x = none\n")
        self.assertIsNone(interp.env["x"])

    def test_none_prints(self):
        interp = run("print(none)\n")
        self.assertEqual(interp.output, ["none"])

    def test_bool_of_int(self):
        interp = run("print(bool(1))\nprint(bool(0))\n")
        self.assertEqual(interp.output, ["true", "false"])

    def test_bool_of_string(self):
        interp = run('print(bool("Hello"))\nprint(bool(""))\n')
        self.assertEqual(interp.output, ["true", "false"])

    def test_bool_of_list(self):
        interp = run("print(bool([]))\nprint(bool([1, 2]))\n")
        self.assertEqual(interp.output, ["false", "true"])

    def test_string_of_none(self):
        interp = run("x = string(none)\n")
        self.assertEqual(interp.env["x"], "none")


class TestFunctions(unittest.TestCase):
    def test_func_call(self):
        interp = run('func greet(name):\n    print("Hello", name)\ngreet("Alex")\n')
        self.assertEqual(interp.output, ["Hello Alex"])

    def test_func_with_return(self):
        interp = run("func add(a, b):\n    return a + b\nx = add(5, 3)\n")
        self.assertEqual(interp.env["x"], 8)

    def test_func_default_arg(self):
        interp = run('func greet(name, greeting = "Hello"):\n    print(greeting, name)\ngreet("Alex")\ngreet("Sam", "Welcome")\n')
        self.assertEqual(interp.output, ["Hello Alex", "Welcome Sam"])

    def test_recursion_factorial(self):
        interp = run("func factorial(n):\n    if n <= 1:\n        return 1\n    return n * factorial(n - 1)\nprint(factorial(5))\n")
        self.assertEqual(interp.output, ["120"])

    def test_func_no_return_none(self):
        interp = run("func proc(x):\n    print(x)\nr = proc(5)\n")
        self.assertEqual(interp.output, ["5"])
        interp2 = run("func proc(x):\n    print(x)\nx = proc(5)\nprint(x)\n")
        self.assertEqual(interp2.output, ["5", "none"])

    def test_function_arg_count(self):
        with self.assertRaises(RuntimeError):
            run("func add(a, b):\n    return a + b\nadd(1)\n")


class TestScope(unittest.TestCase):
    def test_global_modifies_module(self):
        interp = run("score = 10\nfunc increase():\n    global score\n    score = score + 5\nincrease()\nprint(score)\n")
        self.assertEqual(interp.output, ["15"])

    def test_function_reads_global(self):
        interp = run("base = 10\nfunc add_base(x):\n    return x + base\nprint(add_base(5))\n")
        self.assertEqual(interp.output, ["15"])

    def test_local_shadows_global(self):
        interp = run("x = 1\nfunc f():\n    x = 2\n    print(x)\nf()\nprint(x)\n")
        self.assertEqual(interp.output, ["2", "1"])

    def test_nonlocal(self):
        interp = run("func outer():\n    x = 1\n    func inner():\n        nonlocal x\n        x = 2\n    inner()\n    print(x)\nouter()\n")
        self.assertEqual(interp.output, ["2"])




class TestStrings(unittest.TestCase):
    def test_interpolation_variable(self):
        interp = run('name = "Alex"\nprint("Hi ${name}")\n')
        self.assertEqual(interp.output, ["Hi Alex"])

    def test_interpolation_expression(self):
        interp = run("age = 18\nprint(\"Next ${age + 1}\")\n")
        self.assertEqual(interp.output, ["Next 19"])

    def test_interpolation_multiple(self):
        interp = run('a = "X"\nb = "Y"\nprint("${a}${b}")\n')
        self.assertEqual(interp.output, ["XY"])

    def test_no_interpolation(self):
        interp = run('print("plain")\n')
        self.assertEqual(interp.output, ["plain"])

    def test_string_methods(self):
        interp = run('text = "Lipogram"\nprint(text.upper())\nprint(text.lower())\n')
        self.assertEqual(interp.output, ["LIPOGRAM", "lipogram"])

    def test_string_indexing_slicing(self):
        interp = run('text = "Lipogram"\nprint(text[0])\nprint(text[-1])\nprint(text[0:4])\nprint(text[::-1])\n')
        self.assertEqual(interp.output, ["L", "m", "Lipo", "margopiL"])

    def test_string_concat_repeat(self):
        interp = run('print("A" + "B")\nprint("x" * 3)\n')
        self.assertEqual(interp.output, ["AB", "xxx"])

    def test_string_len(self):
        interp = run("print(len(\"abc\"))\n")
        self.assertEqual(interp.output, ["3"])


class TestModules(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.tmpdir)

    def _write_module(self, name, source):
        path = os.path.join(self.tmpdir, name + ".lipo")
        with open(path, "w") as f:
            f.write(source)
        return path

    def test_import_module(self):
        self._write_module("math_tools", "PI = 3.14\nfunc add(a, b):\n    return a + b\n")
        interp = run("import math_tools\nprint(math_tools.add(2, 3))\nprint(math_tools.PI)\n", source_dir=self.tmpdir)
        self.assertEqual(interp.output, ["5", "3.14"])

    def test_from_import(self):
        self._write_module("math_tools", "PI = 3.14\nfunc add(a, b):\n    return a + b\n")
        interp = run("from math_tools import add\nprint(add(2, 3))\n", source_dir=self.tmpdir)
        self.assertEqual(interp.output, ["5"])

    def test_import_as(self):
        self._write_module("math_tools", "PI = 3.14\n")
        interp = run("import math_tools as mt\nprint(mt.PI)\n", source_dir=self.tmpdir)
        self.assertEqual(interp.output, ["3.14"])

    def test_module_not_found(self):
        with self.assertRaises(RuntimeError):
            run("import nonexistent_module\n")


class TestExceptions(unittest.TestCase):
    def test_try_except(self):
        interp = run('try:\n    raise ValueError("bad")\nexcept ValueError:\n    print("caught")\n')
        self.assertEqual(interp.output, ["caught"])

    def test_try_except_as(self):
        interp = run('try:\n    raise ValueError("boom")\nexcept ValueError as e:\n    print(e)\n')
        self.assertEqual(interp.output, ["boom"])

    def test_try_finally(self):
        interp = run("try:\n    print(\"body\")\nfinally:\n    print(\"finally\")\n")
        self.assertEqual(interp.output, ["body", "finally"])

    def test_try_else(self):
        interp = run("try:\n    print(\"body\")\nexcept ValueError:\n    print(\"no\")\nelse:\n    print(\"else\")\n")
        self.assertEqual(interp.output, ["body", "else"])

    def test_bare_except(self):
        interp = run("try:\n    raise TypeError(\"x\")\nexcept:\n    print(\"caught any\")\n")
        self.assertEqual(interp.output, ["caught any"])

    def test_unhandled_exception_propagates(self):
        with self.assertRaises(RuntimeError):
            run("raise ValueError(\"no handler\")\n")


class TestIO(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.tmpdir)

    def test_input(self):
        import io
        old_stdin = sys.stdin if hasattr(sys, "stdin") else None
        sys.stdin = io.StringIO("Alex\n")
        try:
            interp = run('name = input("Enter: ")\nprint(name)\n')
        finally:
            sys.stdin = old_stdin
        self.assertEqual(interp.output, ["Alex"])

    def test_file_write_read(self):
        path = os.path.join(self.tmpdir, "note.txt")
        interp = run('f = open("%s", "w")\nf.write("Hi")\nf.close()\nf = open("%s", "r")\nprint(f.read())\nf.close()\n' % (path, path))
        self.assertEqual(interp.output, ["Hi"])


if __name__ == "__main__":
    unittest.main()


