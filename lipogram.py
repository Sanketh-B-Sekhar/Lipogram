"""Lipogram interpreter - variables, values, conversions, printing,
arithmetic, comparisons, logical operators, indentation-based control flow."""

import sys
import os
import builtins

# ---------------------------------------------------------------------------
# Token types
# ---------------------------------------------------------------------------
TT_INT = "INT"
TT_DECIMAL = "DECIMAL"
TT_STRING = "STRING"
TT_BOOL = "BOOL"
TT_ID = "ID"
TT_PRINT = "PRINT"
TT_STRING_FN = "STRING_FN"
TT_INTEGER_FN = "INTEGER_FN"
TT_DECIMAL_FN = "DECIMAL_FN"
TT_ASSIGN = "ASSIGN"
TT_LPAREN = "LPAREN"
TT_RPAREN = "RPAREN"
TT_COMMA = "COMMA"
TT_COLON = "COLON"
TT_NEWLINE = "NEWLINE"
TT_EOF = "EOF"

# Brackets / collection literals
TT_LBRACKET = "LBRACKET"
TT_RBRACKET = "RBRACKET"
TT_LBRACE = "LBRACE"
TT_RBRACE = "RBRACE"

# Dot / attribute access
TT_DOT = "DOT"


# Arithmetic
TT_PLUS = "PLUS"
TT_MINUS = "MINUS"
TT_STAR = "STAR"
TT_SLASH = "SLASH"
TT_MOD = "MOD"
TT_POW = "POW"

# Comparison
TT_EQ = "EQ"
TT_NE = "NE"
TT_GT = "GT"
TT_LT = "LT"
TT_GE = "GE"
TT_LE = "LE"

# Control flow / block
TT_INDENT = "INDENT"
TT_DEDENT = "DEDENT"
TT_IF = "IF"
TT_ELIF = "ELIF"
TT_ELSE = "ELSE"
TT_WHILE = "WHILE"
TT_FOR = "FOR"
TT_IN = "IN"
TT_BREAK = "BREAK"
TT_CONTINUE = "CONTINUE"
TT_RANGE = "RANGE"
TT_AND = "AND"
TT_OR = "OR"
TT_NOT = "NOT"

# Modules / imports
TT_IMPORT = "IMPORT"
TT_FROM = "FROM"
TT_AS = "AS"

# Error handling
TT_TRY = "TRY"
TT_EXCEPT = "EXCEPT"
TT_FINALLY = "FINALLY"
TT_RAISE = "RAISE"

# None / builtins / identity
TT_NONE = "NONE"
TT_BOOL_FN = "BOOL_FN"
TT_LEN = "LEN"
TT_IS = "IS"
TT_IS_NOT = "IS_NOT"

# Functions / scope
TT_FUNC = "FUNC"
TT_RETURN = "RETURN"
TT_GLOBAL = "GLOBAL"
TT_NONLOCAL = "NONLOCAL"


class Token:
    def __init__(self, type_, value=None, line=None, col=None,
                 whitespace_after_comma=False):
        self.type = type_
        self.value = value
        self.line = line
        self.col = col
        self.whitespace_after_comma = whitespace_after_comma

    def __repr__(self):
        return (f"Token({self.type}, {self.value!r}, "
                f"line={self.line}, col={self.col})")


KEYWORDS = {
    "print": TT_PRINT,
    "string": TT_STRING_FN,
    "integer": TT_INTEGER_FN,
    "decimal": TT_DECIMAL_FN,
    "true": TT_BOOL,
    "false": TT_BOOL,
    "if": TT_IF,
    "elif": TT_ELIF,
    "else": TT_ELSE,
    "while": TT_WHILE,
    "for": TT_FOR,
    "in": TT_IN,
    "break": TT_BREAK,
    "continue": TT_CONTINUE,
    "range": TT_RANGE,
    "and": TT_AND,
    "or": TT_OR,
    "not": TT_NOT,
    "none": TT_NONE,
    "bool": TT_BOOL_FN,
    "len": TT_LEN,
    "is": TT_IS,
    "func": TT_FUNC,
    "return": TT_RETURN,
    "global": TT_GLOBAL,
    "nonlocal": TT_NONLOCAL,
    "import": TT_IMPORT,
    "from": TT_FROM,
    "as": TT_AS,
    "try": TT_TRY,
    "except": TT_EXCEPT,
    "finally": TT_FINALLY,
    "raise": TT_RAISE,
}

# ---------------------------------------------------------------------------
# Lexer
# ---------------------------------------------------------------------------
class Lexer:
    def __init__(self, text):
        self.text = text
        self.pos = 0
        self.line = 1
        self.col = 1

    def error(self, msg):
        raise SyntaxError(f"{msg} at line {self.line}, col {self.col}")

    def peek(self):
        if self.pos < len(self.text):
            return self.text[self.pos]
        return None

    def peek_next(self):
        if self.pos + 1 < len(self.text):
            return self.text[self.pos + 1]
        return None

    def advance(self):
        ch = self.text[self.pos]
        self.pos += 1
        if ch == "\n":
            self.line += 1
            self.col = 1
        else:
            self.col += 1
        return ch

    def read_number(self):
        start_line, start_col = self.line, self.col
        is_decimal = False
        num_str = ""
        while self.peek() is not None and (self.peek().isdigit() or self.peek() == "."):
            ch = self.advance()
            if ch == ".":
                if is_decimal:
                    self.error("Invalid number with multiple decimal points")
                is_decimal = True
            num_str += ch
        if is_decimal:
            return Token(TT_DECIMAL, float(num_str), start_line, start_col)
        return Token(TT_INT, int(num_str), start_line, start_col)

    def read_negative_number(self):
        start_line, start_col = self.line, self.col
        self.advance()  # consume "-"
        is_decimal = False
        num_str = ""
        while self.peek() is not None and (self.peek().isdigit() or self.peek() == "."):
            c = self.advance()
            if c == ".":
                if is_decimal:
                    self.error("Invalid number with multiple decimal points")
                is_decimal = True
            num_str += c
        if is_decimal:
            return Token(TT_DECIMAL, -float(num_str), start_line, start_col)
        return Token(TT_INT, -int(num_str), start_line, start_col)

    def read_string(self):
        quote = self.advance()  # consume opening quote
        start_line, start_col = self.line, self.col
        s = ""
        while self.peek() is not None and self.peek() != quote:
            ch = self.advance()
            s += ch
        if self.peek() is None:
            self.error("Unterminated string")
        self.advance()  # consume closing quote
        return Token(TT_STRING, s, start_line, start_col)

    def read_identifier(self):
        start_line, start_col = self.line, self.col
        ident = ""
        while self.peek() is not None and (self.peek().isalnum() or self.peek() == "_"):
            ident += self.advance()
        tt = KEYWORDS.get(ident, TT_ID)
        if tt == TT_BOOL:
            val = True if ident == "true" else False
        elif tt in (TT_STRING_FN, TT_INTEGER_FN, TT_DECIMAL_FN, TT_RANGE):
            val = ident
        else:
            val = ident
        return Token(tt, val, start_line, start_col)


    def make_tokens(self):
        tokens = []
        indent_stack = [0]
        at_line_start = True

        while self.pos < len(self.text):
            ch = self.peek()

            if ch == "\n":
                self.advance()
                tokens.append(Token(TT_NEWLINE, None, self.line, self.col))
                at_line_start = True
                continue

            if at_line_start:
                indent = 0
                while self.peek() == " ":
                    self.advance()
                    indent += 1
                while self.peek() == "\t":
                    self.advance()

                if indent > indent_stack[-1]:
                    indent_stack.append(indent)
                    tokens.append(Token(TT_INDENT, None, self.line, self.col))
                elif indent < indent_stack[-1]:
                    while indent < indent_stack[-1]:
                        indent_stack.pop()
                        tokens.append(Token(TT_DEDENT, None, self.line, self.col))
                    if indent != indent_stack[-1]:
                        self.error("Inconsistent indentation")
                at_line_start = False
                continue

            if ch in (" ", "\t", "\r"):
                self.advance()
                continue

            if ch.isdigit():
                tokens.append(self.read_number())
                continue

            if ch == "-":
                if self.peek_next() is not None and self.peek_next().isdigit():
                    tokens.append(self.read_negative_number())
                    continue
                self.advance()
                tokens.append(Token(TT_MINUS, "-", self.line, self.col))
                continue

            if ch in ('"', "'"):
                tokens.append(self.read_string())
                continue

            if ch.isalpha() or ch == "_":
                tokens.append(self.read_identifier())
                continue

            if ch == "=":
                start_line, start_col = self.line, self.col
                self.advance()
                if self.peek() == "=":
                    self.advance()
                    tokens.append(Token(TT_EQ, "==", start_line, start_col))
                else:
                    tokens.append(Token(TT_ASSIGN, "=", start_line, start_col))
                continue

            if ch == "!":
                start_line, start_col = self.line, self.col
                self.advance()
                if self.peek() == "=":
                    self.advance()
                    tokens.append(Token(TT_NE, "!=", start_line, start_col))
                else:
                    self.error("Unexpected character '!'")
                continue

            if ch == ">":
                start_line, start_col = self.line, self.col
                self.advance()
                if self.peek() == "=":
                    self.advance()
                    tokens.append(Token(TT_GE, ">=", start_line, start_col))
                else:
                    tokens.append(Token(TT_GT, ">", start_line, start_col))
                continue

            if ch == "<":
                start_line, start_col = self.line, self.col
                self.advance()
                if self.peek() == "=":
                    self.advance()
                    tokens.append(Token(TT_LE, "<=", start_line, start_col))
                else:
                    tokens.append(Token(TT_LT, "<", start_line, start_col))
                continue

            if ch == ",":
                start_line, start_col = self.line, self.col
                self.advance()
                ws_after = self.peek() in (" ", "\t")
                tokens.append(Token(TT_COMMA, ",", start_line, start_col,
                                    whitespace_after_comma=ws_after))
                continue

            if ch == "(":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_LPAREN, "(", start_line, start_col))
                continue

            if ch == ")":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_RPAREN, ")", start_line, start_col))
                continue

            if ch == ":":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_COLON, ":", start_line, start_col))
                continue

            if ch == "+":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_PLUS, "+", start_line, start_col))
                continue

            if ch == "*":
                start_line, start_col = self.line, self.col
                self.advance()
                if self.peek() == "*":
                    self.advance()
                    tokens.append(Token(TT_POW, "**", start_line, start_col))
                else:
                    tokens.append(Token(TT_STAR, "*", start_line, start_col))
                continue

            if ch == "/":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_SLASH, "/", start_line, start_col))
                continue

            if ch == "%":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_MOD, "%", start_line, start_col))
                continue

            if ch == ".":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_DOT, ".", start_line, start_col))
                continue

            if ch == "[":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_LBRACKET, "[", start_line, start_col))
                continue

            if ch == "]":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_RBRACKET, "]", start_line, start_col))
                continue

            if ch == "{":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_LBRACE, "{", start_line, start_col))
                continue

            if ch == "}":
                start_line, start_col = self.line, self.col
                self.advance()
                tokens.append(Token(TT_RBRACE, "}", start_line, start_col))
                continue

            self.error(f"Unexpected character {ch!r}")

        while len(indent_stack) > 1:
            indent_stack.pop()
            tokens.append(Token(TT_DEDENT, None, self.line, self.col))

        tokens.append(Token(TT_EOF, None, self.line, self.col))
        return tokens

    def tokenize(self):
        return self.make_tokens()



# ---------------------------------------------------------------------------
# AST nodes
# ---------------------------------------------------------------------------
class Node:
    pass


class Assign(Node):
    def __init__(self, target, value):
        # target: Var, Index, or Slice node
        self.target = target
        self.value = value


class Print(Node):
    def __init__(self, args):
        self.args = args  # list of (node, whitespace_after_comma)


class IntLit(Node):
    def __init__(self, value):
        self.value = value


class DecimalLit(Node):
    def __init__(self, value):
        self.value = value


class StringLit(Node):
    def __init__(self, value):
        self.value = value


class BoolLit(Node):
    def __init__(self, value):
        self.value = value


class Var(Node):
    def __init__(self, name):
        self.name = name


class Convert(Node):
    def __init__(self, func, arg):
        self.func = func  # 'string' | 'integer' | 'decimal'
        self.arg = arg


class BinOp(Node):
    def __init__(self, left, op, right):
        self.left = left
        self.op = op
        self.right = right


class UnaryOp(Node):
    def __init__(self, op, operand):
        self.op = op
        self.operand = operand


class IfStmt(Node):
    def __init__(self, branches, orelse):
        # branches: list of (condition, body); condition None for else
        self.branches = branches
        self.orelse = orelse


class WhileStmt(Node):
    def __init__(self, condition, body):
        self.condition = condition
        self.body = body


class ForStmt(Node):
    def __init__(self, target, iterable, body):
        self.target = target
        self.iterable = iterable  # Call node for range(...)
        self.body = body


class Break(Node):
    pass


class Continue(Node):
    pass


class Call(Node):
    def __init__(self, func, args):
        # func: expression node evaluating to a callable (Var, Attribute, ...)
        self.func = func
        self.args = args


class ExprStmt(Node):
    def __init__(self, expression):
        self.expression = expression


class NoneLit(Node):
    def __init__(self):
        pass


class FuncDef(Node):
    def __init__(self, name, params, defaults, body):
        # params: list of param names
        # defaults: list parallel to trailing params (None where no default)
        self.name = name
        self.params = params
        self.defaults = defaults
        self.body = body


class Return(Node):
    def __init__(self, value):
        self.value = value  # may be None (implicit none)


class GlobalStmt(Node):
    def __init__(self, names):
        self.names = names


class NonlocalStmt(Node):
    def __init__(self, names):
        self.names = names


class Index(Node):
    def __init__(self, obj, index):
        self.obj = obj
        self.index = index


class Attribute(Node):
    def __init__(self, obj, name):
        self.obj = obj
        self.name = name


class Slice(Node):
    def __init__(self, obj, start, stop, step):
        self.obj = obj
        self.start = start
        self.stop = stop
        self.step = step


class ListLit(Node):
    def __init__(self, elements):
        self.elements = elements


class DictLit(Node):
    def __init__(self, pairs):
        # pairs: list of (key_node, value_node)
        self.pairs = pairs


class SetLit(Node):
    def __init__(self, elements):
        self.elements = elements


class TupleLit(Node):
    def __init__(self, elements):
        self.elements = elements


class MethodCall(Node):
    def __init__(self, obj, method, args):
        self.obj = obj
        self.method = method
        self.args = args


class InterpolatedString(Node):
    def __init__(self, parts):
        # parts: list of ('text', str) or ('expr', node)
        self.parts = parts


class ImportStmt(Node):
    def __init__(self, module, alias):
        self.module = module
        self.alias = alias


class FromImportStmt(Node):
    def __init__(self, module, names):
        # names: list of (name, alias)
        self.module = module
        self.names = names


class TryStmt(Node):
    def __init__(self, body, handlers, orelse, finally_body):
        # handlers: list of (exc_type_name or None, var_name or None, body)
        self.body = body
        self.handlers = handlers
        self.orelse = orelse
        self.finally_body = finally_body


class RaiseStmt(Node):
    def __init__(self, exc_expr):
        self.exc_expr = exc_expr



# ---------------------------------------------------------------------------
# Parser
# ---------------------------------------------------------------------------
class Parser:
    def __init__(self, tokens):
        self.tokens = tokens
        self.pos = 0
        self.last_comma_ws = False

    def peek(self):
        return self.tokens[self.pos]

    def peek_next(self):
        if self.pos + 1 < len(self.tokens):
            return self.tokens[self.pos + 1]
        return None

    def advance(self):
        tok = self.tokens[self.pos]
        self.pos += 1
        return tok

    def expect(self, ttype):
        tok = self.peek()
        if tok.type != ttype:
            raise SyntaxError(
                f"Expected {ttype}, got {tok.type} at line {tok.line}, col {tok.col}")
        return self.advance()

    def parse(self):
        statements = []
        while self.peek().type != TT_EOF:
            if self.peek().type == TT_NEWLINE:
                self.advance()
                continue
            statements.append(self.statement())
        return statements

    def statement(self):
        tok = self.peek()
        if tok.type == TT_PRINT:
            return self.print_statement()
        if tok.type == TT_IF:
            return self.if_statement()
        if tok.type == TT_WHILE:
            return self.while_statement()
        if tok.type == TT_FOR:
            return self.for_statement()
        if tok.type == TT_BREAK:
            self.advance()
            self.expect(TT_NEWLINE)
            return Break()
        if tok.type == TT_CONTINUE:
            self.advance()
            self.expect(TT_NEWLINE)
            return Continue()
        if tok.type == TT_FUNC:
            return self.func_statement()
        if tok.type == TT_RETURN:
            self.advance()
            if self.peek().type == TT_NEWLINE:
                value = None
            else:
                value = self.expression()
            self.expect(TT_NEWLINE)
            return Return(value)
        if tok.type == TT_GLOBAL:
            self.advance()
            names = [self.expect(TT_ID).value]
            while self.peek().type == TT_COMMA:
                self.advance()
                names.append(self.expect(TT_ID).value)
            self.expect(TT_NEWLINE)
            return GlobalStmt(names)
        if tok.type == TT_NONLOCAL:
            self.advance()
            names = [self.expect(TT_ID).value]
            while self.peek().type == TT_COMMA:
                self.advance()
                names.append(self.expect(TT_ID).value)
            self.expect(TT_NEWLINE)
            return NonlocalStmt(names)
        if tok.type == TT_IMPORT:
            return self.import_statement()
        if tok.type == TT_FROM:
            return self.from_import_statement()
        if tok.type == TT_TRY:
            return self.try_statement()
        if tok.type == TT_RAISE:
            return self.raise_statement()
        if tok.type == TT_ID:
            # Distinguish assignment (target = value) from a bare expression
            # statement such as a method call (e.g. numbers.append(40)).
            saved_pos = self.pos
            target = self.parse_assign_target()
            if self.peek().type == TT_ASSIGN:
                self.advance()  # '='
                value = self.expression()
                self.expect(TT_NEWLINE)
                return Assign(target, value)
            # Not an assignment: rewind and parse as an expression statement.
            self.pos = saved_pos
            return ExprStmt(self.expression())
        raise SyntaxError(
            f"Unexpected token {tok.type} at line {tok.line}, col {tok.col}")

    def parse_postfix(self):
        node = self.parse_primary()
        while True:
            tok = self.peek()
            if tok.type == TT_LPAREN:
                self.advance()  # '('
                args = []
                if self.peek().type != TT_RPAREN:
                    args.append(self.expression())
                    while self.peek().type == TT_COMMA:
                        self.advance()
                        args.append(self.expression())
                self.expect(TT_RPAREN)
                node = Call(node, args)
                continue
            if tok.type == TT_LBRACKET:
                self.advance()  # '['
                if self.peek().type == TT_COLON:
                    node = self.parse_slice(node, start=None)
                elif self.peek().type == TT_RBRACKET:
                    self.advance()
                    raise RuntimeError("Empty index not supported")
                else:
                    start = self.expression()
                    if self.peek().type == TT_COLON:
                        self.advance()  # ':'
                        if self.peek().type == TT_RBRACKET:
                            node = Slice(node, start, None, None)
                            self.advance()
                        else:
                            stop = self.expression()
                            step = None
                            if self.peek().type == TT_COLON:
                                self.advance()
                                if self.peek().type != TT_RBRACKET:
                                    step = self.expression()
                            node = Slice(node, start, stop, step)
                    else:
                        node = Index(node, start)
                    self.expect(TT_RBRACKET)
                continue
            if tok.type == TT_DOT:
                self.advance()  # '.'
                name_tok = self.expect(TT_ID)
                node = Attribute(node, name_tok.value)
                continue
            break
        return node

    def parse_slice(self, node, start):
        # Current token is ':' (already consumed the '[').
        self.advance()  # first ':'
        stop = None
        step = None
        if self.peek().type == TT_RBRACKET:
            # [:] or [start:]
            pass
        elif self.peek().type == TT_COLON:
            # [::step] or [start::step] or [:stop:step] handled below
            self.advance()  # second ':'
            if self.peek().type != TT_RBRACKET:
                step = self.expression()
        else:
            stop = self.expression()
            if self.peek().type == TT_COLON:
                self.advance()
                if self.peek().type != TT_RBRACKET:
                    step = self.expression()
        self.expect(TT_RBRACKET)
        return Slice(node, start, stop, step)

    def parse_list_or_set(self):
        self.advance()  # '['
        elements = []
        if self.peek().type != TT_RBRACKET:
            elements.append(self.expression())
            while self.peek().type == TT_COMMA:
                self.advance()
                if self.peek().type == TT_RBRACKET:
                    break
                elements.append(self.expression())
        self.expect(TT_RBRACKET)
        return ListLit(elements)

    def parse_dict_or_set(self):
        self.advance()  # '{'
        if self.peek().type == TT_RBRACE:
            self.advance()
            return DictLit([])
        first_key = self.expression()
        if self.peek().type == TT_COLON:
            self.advance()  # ':'
            first_val = self.expression()
            pairs = [(first_key, first_val)]
            while self.peek().type == TT_COMMA:
                self.advance()
                if self.peek().type == TT_RBRACE:
                    break
                k = self.expression()
                self.expect(TT_COLON)
                v = self.expression()
                pairs.append((k, v))
            self.expect(TT_RBRACE)
            return DictLit(pairs)
        else:
            elements = [first_key]
            while self.peek().type == TT_COMMA:
                self.advance()
                if self.peek().type == TT_RBRACE:
                    break
                elements.append(self.expression())
            self.expect(TT_RBRACE)
            return SetLit(elements)


    def block(self):
        """Parse an indented block. Returns list of statements."""
        self.expect(TT_NEWLINE)
        self.expect(TT_INDENT)
        stmts = []
        while self.peek().type not in (TT_DEDENT, TT_EOF):
            if self.peek().type == TT_NEWLINE:
                self.advance()
                continue
            stmts.append(self.statement())
        self.expect(TT_DEDENT)
        return stmts

    def assignment_statement(self):
        target = self.parse_assign_target()
        self.expect(TT_ASSIGN)
        value = self.expression()
        self.expect(TT_NEWLINE)
        return Assign(target, value)

    def parse_assign_target(self):
        node = self.parse_primary()
        while True:
            tok = self.peek()
            if tok.type == TT_LBRACKET:
                self.advance()  # '['
                if self.peek().type == TT_COLON:
                    node = self.parse_slice(node, start=None)
                elif self.peek().type == TT_RBRACKET:
                    self.advance()
                    raise RuntimeError("Empty index not supported")
                else:
                    start = self.expression()
                    if self.peek().type == TT_COLON:
                        self.advance()  # ':'
                        if self.peek().type == TT_RBRACKET:
                            node = Slice(node, start, None, None)
                            self.advance()
                        else:
                            stop = self.expression()
                            step = None
                            if self.peek().type == TT_COLON:
                                self.advance()
                                if self.peek().type != TT_RBRACKET:
                                    step = self.expression()
                            node = Slice(node, start, stop, step)
                    else:
                        node = Index(node, start)
                    self.expect(TT_RBRACKET)
                continue
            break
        return node



    def print_statement(self):
        self.expect(TT_PRINT)
        self.expect(TT_LPAREN)
        args = []
        first = True
        while True:
            tok = self.peek()
            if tok.type == TT_RPAREN:
                break
            arg = self.expression()
            ws = self.last_comma_ws if not first else False
            args.append((arg, ws))
            first = False
            if self.peek().type == TT_COMMA:
                comma_tok = self.advance()
                self.last_comma_ws = comma_tok.whitespace_after_comma
                continue
            break
        self.expect(TT_RPAREN)
        self.expect(TT_NEWLINE)
        return Print(args)

    # Precedence climbing expression parser.
    #
    #   or        := and (or and)*
    #   and       := not (and not)*
    #   not       := 'not' not | comparison
    #   comparison:= sum (('=='|'!='|'>'|'<'|'>='|'<=') sum)*
    #   sum       := term (('+'|'-') term)*
    #   term      := factor (('*'|'/'|'%'|'**') factor)*
    #   factor    := ('+'|'-') factor | primary
    #   primary   := INT | DECIMAL | STRING | BOOL | ID | call | '(' expr ')'

    def expression(self):
        return self.parse_or()

    def parse_or(self):
        node = self.parse_and()
        while self.peek().type == TT_OR:
            op = self.advance().value
            right = self.parse_and()
            node = BinOp(node, op, right)
        return node

    def parse_and(self):
        node = self.parse_not()
        while self.peek().type == TT_AND:
            op = self.advance().value
            right = self.parse_not()
            node = BinOp(node, op, right)
        return node

    def parse_not(self):
        if self.peek().type == TT_NOT:
            op = self.advance().value
            operand = self.parse_not()
            return UnaryOp(op, operand)
        return self.parse_comparison()

    def parse_comparison(self):
        node = self.parse_sum()
        while self.peek().type in (TT_EQ, TT_NE, TT_GT, TT_LT, TT_GE, TT_LE,
                                   TT_IS, TT_IN):
            if self.peek().type == TT_IS:
                self.advance()  # 'is'
                if self.peek().type == TT_NOT:
                    self.advance()  # 'not'
                    op = "is not"
                else:
                    op = "is"
            elif self.peek().type == TT_IN:
                self.advance()  # 'in'
                op = "in"
            else:
                op = self.advance().value
            right = self.parse_sum()
            node = BinOp(node, op, right)
        return node

    def parse_sum(self):
        node = self.parse_term()
        while self.peek().type in (TT_PLUS, TT_MINUS):
            op = self.advance().value
            right = self.parse_term()
            node = BinOp(node, op, right)
        return node

    def parse_term(self):
        node = self.parse_factor()
        # '**' is right-associative; others left.
        while self.peek().type == TT_POW:
            op = self.advance().value
            right = self.parse_factor()
            node = BinOp(node, op, right)
        while self.peek().type in (TT_STAR, TT_SLASH, TT_MOD):
            op = self.advance().value
            right = self.parse_factor()
            node = BinOp(node, op, right)
        return node

    def parse_factor(self):
        tok = self.peek()
        if tok.type == TT_MINUS:
            self.advance()
            operand = self.parse_factor()
            return UnaryOp("-", operand)
        if tok.type == TT_PLUS:
            self.advance()
            return self.parse_factor()
        return self.parse_postfix()

    def parse_primary(self):
        tok = self.peek()
        if tok.type == TT_INT:
            self.advance()
            return IntLit(tok.value)
        if tok.type == TT_DECIMAL:
            self.advance()
            return DecimalLit(tok.value)
        if tok.type == TT_STRING:
            self.advance()
            value = tok.value
            if "${" in value:
                return InterpolatedString(self.parse_interpolation(value))
            return StringLit(value)
        if tok.type == TT_BOOL:
            self.advance()
            return BoolLit(tok.value)
        if tok.type == TT_NONE:
            self.advance()
            return NoneLit()
        if tok.type == TT_LPAREN:
            self.advance()
            # Could be a tuple or a parenthesized expression.
            node = self.expression()
            if self.peek().type == TT_COMMA:
                elements = [node]
                while self.peek().type == TT_COMMA:
                    self.advance()
                    if self.peek().type == TT_RPAREN:
                        # Trailing comma: single-element tuple.
                        elements.append(None)
                        break
                    elements.append(self.expression())
                self.expect(TT_RPAREN)
                return TupleLit(elements)
            self.expect(TT_RPAREN)
            return node
        if tok.type == TT_LBRACKET:
            return self.parse_list_or_set()
        if tok.type == TT_LBRACE:
            return self.parse_dict_or_set()
        if tok.type in (TT_ID, TT_STRING_FN, TT_INTEGER_FN, TT_DECIMAL_FN,
                        TT_RANGE, TT_BOOL_FN, TT_LEN):
            name = tok.value
            self.advance()
            # Built-ins and user functions are variables; calls are handled
            # as postfix in parse_postfix.
            return Var(name)
        raise SyntaxError(
            f"Unexpected token {tok.type} at line {tok.line}, col {tok.col}")


    def parse_expression_only(self):
        node = self.expression()
        while self.peek().type == TT_NEWLINE:
            self.advance()
        if self.peek().type != TT_EOF:
            raise SyntaxError(
                f"Unexpected token {self.peek().type} in interpolation")
        return node

    def parse_interpolation(self, text):
        parts = []
        i = 0
        while i < len(text):
            marker = text.find("${", i)
            if marker == -1:
                if i < len(text):
                    parts.append(("text", text[i:]))
                break
            if marker > i:
                parts.append(("text", text[i:marker]))
            j = marker + 2
            depth = 1
            while j < len(text) and depth > 0:
                if text[j] == "{":
                    depth += 1
                elif text[j] == "}":
                    depth -= 1
                j += 1
            if depth != 0:
                raise SyntaxError("Unclosed '${}' interpolation")
            inner = text[marker + 2:j - 1]
            sub_lexer = Lexer(inner)
            sub_tokens = sub_lexer.tokenize()
            sub_parser = Parser(sub_tokens)
            expr = sub_parser.parse_expression_only()
            parts.append(("expr", expr))
            i = j
        return parts


    def if_statement(self):
        branches = []
        # First branch (if)
        self.advance()  # 'if'
        cond = self.expression()
        self.expect(TT_COLON)
        body = self.block()
        branches.append((cond, body))
        # elif / else branches
        while self.peek().type == TT_ELIF:
            self.advance()  # 'elif'
            cond = self.expression()
            self.expect(TT_COLON)
            body = self.block()
            branches.append((cond, body))
        orelse = None
        if self.peek().type == TT_ELSE:
            self.advance()  # 'else'
            self.expect(TT_COLON)
            orelse = self.block()
        return IfStmt(branches, orelse)

    def while_statement(self):
        self.advance()  # 'while'
        cond = self.expression()
        self.expect(TT_COLON)
        body = self.block()
        return WhileStmt(cond, body)

    def for_statement(self):
        self.advance()  # 'for'
        target_tok = self.expect(TT_ID)
        self.expect(TT_IN)
        iterable = self.expression()  # expected Call to range(...)
        self.expect(TT_COLON)
        body = self.block()
        return ForStmt(target_tok.value, iterable, body)

    def func_statement(self):
        self.advance()  # 'func'
        name_tok = self.expect(TT_ID)
        self.expect(TT_LPAREN)
        params = []
        defaults = []
        if self.peek().type != TT_RPAREN:
            while True:
                param_tok = self.expect(TT_ID)
                params.append(param_tok.value)
                if self.peek().type == TT_ASSIGN:
                    self.advance()  # '='
                    defaults.append(self.expression())
                else:
                    defaults.append(None)
                if self.peek().type == TT_COMMA:
                    self.advance()
                    continue
                break
        self.expect(TT_RPAREN)
        self.expect(TT_COLON)
        body = self.block()
        return FuncDef(name_tok.value, params, defaults, body)

    def import_statement(self):
        self.advance()  # 'import'
        module = self.expect(TT_ID).value
        alias = None
        if self.peek().type == TT_AS:
            self.advance()
            alias = self.expect(TT_ID).value
        self.expect(TT_NEWLINE)
        return ImportStmt(module, alias)

    def from_import_statement(self):
        self.advance()  # 'from'
        module = self.expect(TT_ID).value
        self.expect(TT_IMPORT)
        names = []
        while True:
            name = self.expect(TT_ID).value
            alias = None
            if self.peek().type == TT_AS:
                self.advance()
                alias = self.expect(TT_ID).value
            names.append((name, alias))
            if self.peek().type == TT_COMMA:
                self.advance()
                continue
            break
        self.expect(TT_NEWLINE)
        return FromImportStmt(module, names)



    def try_statement(self):
        self.advance()  # 'try'
        self.expect(TT_COLON)
        body = self.block()
        handlers = []
        while self.peek().type == TT_EXCEPT:
            self.advance()  # 'except'
            exc_type = None
            var = None
            if self.peek().type != TT_COLON:
                exc_type = self.expect(TT_ID).value
                if self.peek().type == TT_AS:
                    self.advance()  # 'as'
                    var = self.expect(TT_ID).value
            self.expect(TT_COLON)
            handler_body = self.block()
            handlers.append((exc_type, var, handler_body))
        orelse = None
        if self.peek().type == TT_ELSE:
            self.advance()  # 'else'
            self.expect(TT_COLON)
            orelse = self.block()
        finally_body = None
        if self.peek().type == TT_FINALLY:
            self.advance()  # 'finally'
            self.expect(TT_COLON)
            finally_body = self.block()
        if not handlers and finally_body is None:
            raise SyntaxError("'try' requires at least one 'except' or 'finally'")
        return TryStmt(body, handlers, orelse, finally_body)

    def raise_statement(self):
        self.advance()  # 'raise'
        exc = None
        if self.peek().type != TT_NEWLINE:
            exc = self.expression()
        self.expect(TT_NEWLINE)
        return RaiseStmt(exc)



# ---------------------------------------------------------------------------
# Interpreter
# ---------------------------------------------------------------------------
class RuntimeError(builtins.RuntimeError):
    pass


class BreakException(RuntimeError):
    pass


class ContinueException(RuntimeError):
    pass


class ReturnException(RuntimeError):
    def __init__(self, value=None):
        self.value = value


class LipogramException(RuntimeError):
    def __init__(self, exc):
        self.exc = exc


class Environment:
    """A scope environment with a parent link for lexical scoping."""

    def __init__(self, parent=None, is_module=False):
        self.vars = {}
        self.parent = parent
        self.is_module = is_module
        self.global_names = set()
        self.nonlocal_names = set()

    def get(self, name):
        if name in self.vars:
            return self.vars[name]
        if self.parent is not None:
            return self.parent.get(name)
        raise RuntimeError(f"Undefined variable '{name}'")

    def set_local(self, name, value):
        self.vars[name] = value

    def set_global(self, name, value):
        env = self
        while env.parent is not None:
            env = env.parent
        env.vars[name] = value

    def set_nonlocal(self, name, value):
        env = self.parent
        while env is not None and not env.is_module:
            if name in env.vars:
                env.vars[name] = value
                return
            env = env.parent
        raise RuntimeError(f"Variable '{name}' not found in enclosing scope")

    def define(self, name, value):
        self.vars[name] = value

    def __getitem__(self, name):
        return self.get(name)

    def __setitem__(self, name, value):
        self.set_local(name, value)


class FuncValue:
    def __init__(self, params, defaults, body, defining_env):
        self.params = params
        self.defaults = defaults
        self.body = body
        self.defining_env = defining_env


class BuiltinFunc:
    def __init__(self, fn):
        self.fn = fn

    def call(self, args):
        return self.fn(args)



class ExceptionValue:
    def __init__(self, type_name, message="", cause=None):
        self.type_name = type_name
        self.message = message
        self.cause = cause

    def __str__(self):
        return self.message


class Interpreter:
    def __init__(self):
        self.env = Environment(is_module=True)
        self.output = []
        self.modules = {}
        self.search_paths = []
        self.current_dir = ""
        self._register_builtins()

    def _register_builtins(self):
        self.env.set_local("print", BuiltinFunc(self._builtin_print))
        self.env.set_local("string", BuiltinFunc(self._builtin_string))
        self.env.set_local("integer", BuiltinFunc(self._builtin_integer))
        self.env.set_local("decimal", BuiltinFunc(self._builtin_decimal))
        self.env.set_local("bool", BuiltinFunc(self._builtin_bool))
        self.env.set_local("len", BuiltinFunc(self._builtin_len))
        self.env.set_local("range", BuiltinFunc(self._builtin_range))
        self.env.set_local("ValueError", BuiltinFunc(self._builtin_value_error))
        self.env.set_local("TypeError", BuiltinFunc(self._builtin_type_error))
        self.env.set_local("input", BuiltinFunc(self._builtin_input))
        self.env.set_local("open", BuiltinFunc(self._builtin_open))

    def _builtin_value_error(self, args):
        msg = args[0] if args else ""
        return ExceptionValue("ValueError", str(msg))

    def _builtin_type_error(self, args):
        msg = args[0] if args else ""
        return ExceptionValue("TypeError", str(msg))

    def _builtin_input(self, args):
        if len(args) > 1:
            raise RuntimeError("input() takes at most one argument")
        prompt = ""
        if len(args) == 1:
            prompt = str(args[0])
        sys.stdout.write(prompt)
        sys.stdout.flush()
        line = sys.stdin.readline()
        if line.endswith("\n"):
            line = line[:-1]
        return line

    def _builtin_open(self, args):
        if len(args) < 1 or len(args) > 2:
            raise RuntimeError("open() takes 1 or 2 arguments")
        name = args[0]
        mode = args[1] if len(args) == 2 else "r"
        if not isinstance(name, str):
            raise RuntimeError("open() filename must be a string")
        if not isinstance(mode, str):
            raise RuntimeError("open() mode must be a string")
        return open(name, mode)

    def _builtin_print(self, args):
        self.output.append(" ".join(self.format_value(a) for a in args))
        return None

    def _builtin_string(self, args):
        if len(args) != 1:
            raise RuntimeError("string() takes exactly one argument")
        return self.convert("string", args[0])

    def _builtin_integer(self, args):
        if len(args) != 1:
            raise RuntimeError("integer() takes exactly one argument")
        return self.convert("integer", args[0])

    def _builtin_decimal(self, args):
        if len(args) != 1:
            raise RuntimeError("decimal() takes exactly one argument")
        return self.convert("decimal", args[0])

    def _builtin_bool(self, args):
        if len(args) != 1:
            raise RuntimeError("bool() takes exactly one argument")
        return self.is_truthy(args[0])

    def _builtin_len(self, args):
        if len(args) != 1:
            raise RuntimeError("len() takes exactly one argument")
        val = args[0]
        if isinstance(val, (str, list, tuple, dict, set)):
            return len(val)
        raise RuntimeError(f"object of type {type(val).__name__} has no len()")

    def _builtin_range(self, args):
        if len(args) < 1 or len(args) > 3:
            raise RuntimeError("range() takes 1 to 3 arguments")
        if len(args) == 1:
            start, stop, step = 0, args[0], 1
        elif len(args) == 2:
            start, stop, step = args[0], args[1], 1
        else:
            start, stop, step = args[0], args[1], args[2]
        if step == 0:
            raise RuntimeError("range() step must not be zero")
        result = []
        current = start
        if step > 0:
            while current < stop:
                result.append(current)
                current += step
        else:
            while current > stop:
                result.append(current)
                current += step
        return result

    def run(self, statements):
        for stmt in statements:
            self.execute(stmt)

    def execute(self, stmt):
        if isinstance(stmt, Assign):
            val = self.evaluate(stmt.value)
            self.do_assign(stmt.target, val)
        elif isinstance(stmt, Print):
            parts = []
            for i, (arg_node, ws_after_comma) in enumerate(stmt.args):
                if i > 0:
                    if ws_after_comma:
                        parts.append(" ")
                parts.append(self.format_value(self.evaluate(arg_node)))
            self.output.append("".join(parts))
        elif isinstance(stmt, IfStmt):
            self.execute_if(stmt)
        elif isinstance(stmt, WhileStmt):
            self.execute_while(stmt)
        elif isinstance(stmt, ForStmt):
            self.execute_for(stmt)
        elif isinstance(stmt, FuncDef):
            self.env.set_local(
                stmt.name,
                FuncValue(stmt.params, stmt.defaults, stmt.body, self.env))
        elif isinstance(stmt, Return):
            raise ReturnException(self.evaluate(stmt.value)
                                  if stmt.value is not None else None)
        elif isinstance(stmt, GlobalStmt):
            for name in stmt.names:
                self.env.global_names.add(name)
                self.env.set_global(name, self.env.get(name))
        elif isinstance(stmt, NonlocalStmt):
            for name in stmt.names:
                self.env.nonlocal_names.add(name)
                self.env.set_nonlocal(name, self.env.get(name))
        elif isinstance(stmt, ImportStmt):
            mod_env = self.load_module(stmt.module)
            name = stmt.alias if stmt.alias else stmt.module
            self.env.set_local(name, mod_env)
        elif isinstance(stmt, FromImportStmt):
            mod_env = self.load_module(stmt.module)
            for name, alias in stmt.names:
                value = mod_env.get(name)
                self.env.set_local(alias if alias else name, value)
        elif isinstance(stmt, TryStmt):
            self.execute_try(stmt)
        elif isinstance(stmt, RaiseStmt):
            exc = self.evaluate(stmt.exc_expr) if stmt.exc_expr is not None else ExceptionValue("Exception")
            if not isinstance(exc, ExceptionValue):
                exc = ExceptionValue("Exception", str(exc))
            raise LipogramException(exc)
        elif isinstance(stmt, ExprStmt):
            self.evaluate(stmt.expression)
        elif isinstance(stmt, Break):
            raise BreakException()
        elif isinstance(stmt, Continue):
            raise ContinueException()
        else:
            raise RuntimeError(f"Unknown statement type {type(stmt)}")

    def execute_if(self, stmt):
        for cond, body in stmt.branches:
            if cond is None or self.is_truthy(self.evaluate(cond)):
                try:
                    for s in body:
                        self.execute(s)
                except BreakException:
                    raise
                except ContinueException:
                    raise
                return
        if stmt.orelse is not None:
            for s in stmt.orelse:
                self.execute(s)

    def execute_try(self, stmt):
        body_exc = None
        try:
            for s in stmt.body:
                self.execute(s)
        except LipogramException as le:
            body_exc = le.exc
        except (BreakException, ContinueException, ReturnException):
            raise

        if body_exc is not None:
            handler = None
            for handler_type, var, body in stmt.handlers:
                if handler_type is None or handler_type == body_exc.type_name:
                    handler = (handler_type, var, body)
                    break
            if handler is None:
                raise LipogramException(body_exc)
            _, var, handler_body = handler
            try:
                if var is not None:
                    self.env.set_local(var, body_exc)
                for s in handler_body:
                    self.execute(s)
            except LipogramException:
                raise
        else:
            if stmt.orelse is not None:
                for s in stmt.orelse:
                    self.execute(s)

        if stmt.finally_body is not None:
            for s in stmt.finally_body:
                self.execute(s)

    def execute_while(self, stmt):
        while self.is_truthy(self.evaluate(stmt.condition)):
            try:
                for s in stmt.body:
                    self.execute(s)
            except BreakException:
                break
            except ContinueException:
                continue

    def execute_for(self, stmt):
        values = self.eval_range(stmt.iterable)
        for val in values:
            self.env.set_local(stmt.target, val)
            try:
                for s in stmt.body:
                    self.execute(s)
            except BreakException:
                break
            except ContinueException:
                continue

    def do_assign(self, target, val):
        if isinstance(target, Var):
            name = target.name
            if name in self.env.global_names:
                self.env.set_global(name, val)
            elif name in self.env.nonlocal_names:
                self.env.set_nonlocal(name, val)
            else:
                self.env.set_local(name, val)
        elif isinstance(target, Index):
            obj = self.evaluate(target.obj)
            idx = self.evaluate(target.index)
            if isinstance(obj, list):
                obj[idx] = val
            elif isinstance(obj, dict):
                obj[idx] = val
            else:
                raise RuntimeError(f"Object of type {type(obj).__name__} does not support item assignment")
        elif isinstance(target, Slice):
            obj = self.evaluate(target.obj)
            if not isinstance(obj, list):
                raise RuntimeError(f"Object of type {type(obj).__name__} does not support slice assignment")
            start = self.evaluate(target.start) if target.start is not None else None
            stop = self.evaluate(target.stop) if target.stop is not None else None
            step = self.evaluate(target.step) if target.step is not None else None
            obj[start:stop:step] = val
        else:
            raise RuntimeError(f"Invalid assignment target {type(target)}")


    def do_index(self, obj, idx):
        if isinstance(obj, (list, tuple, str)):
            return obj[idx]
        if isinstance(obj, dict):
            if idx not in obj:
                raise RuntimeError(f"Key not found: {idx!r}")
            return obj[idx]
        raise RuntimeError(f"Object of type {type(obj).__name__} is not indexable")

    def do_slice(self, obj, start, stop, step):
        if not isinstance(obj, (list, tuple, str)):
            raise RuntimeError(f"Object of type {type(obj).__name__} is not sliceable")
        start_val = self.evaluate(start) if start is not None else None
        stop_val = self.evaluate(stop) if stop is not None else None
        step_val = self.evaluate(step) if step is not None else None
        return obj[start_val:stop_val:step_val]

    def resolve_module(self, name):
        candidates = []
        if self.current_dir:
            candidates.append(os.path.join(self.current_dir, name + ".lipo"))
            candidates.append(os.path.join(self.current_dir, name, "__init__.lipo"))
        for sp in self.search_paths:
            candidates.append(os.path.join(sp, name + ".lipo"))
            candidates.append(os.path.join(sp, name, "__init__.lipo"))
        for c in candidates:
            if os.path.isfile(c):
                return c
        return None

    def load_module(self, name):
        if name in self.modules:
            return self.modules[name]
        path = self.resolve_module(name)
        if path is None:
            raise RuntimeError(f"Module not found: {name}")
        with open(path, "r") as f:
            source = f.read()
        mod_env = Environment(is_module=True)
        self.modules[name] = mod_env  # cache before executing (circular imports)
        sub = Interpreter()
        sub.env = mod_env
        sub.modules = self.modules
        sub.search_paths = self.search_paths
        sub.current_dir = os.path.dirname(os.path.abspath(path))
        try:
            run_source(source, interpreter=sub, source_dir=sub.current_dir)
        except Exception:
            self.modules.pop(name, None)
            raise
        return mod_env

    def eval_range(self, node):
        if not (isinstance(node, Call) and isinstance(node.func, Var)
                and node.func.name == "range"):
            raise RuntimeError("Expected range() call in for loop")
        args = node.args
        if len(args) == 1:
            start, stop, step = 0, self.evaluate(args[0]), 1
        elif len(args) == 2:
            start, stop, step = self.evaluate(args[0]), self.evaluate(args[1]), 1
        elif len(args) == 3:
            start, stop, step = (self.evaluate(args[0]), self.evaluate(args[1]),
                                 self.evaluate(args[2]))
        else:
            raise RuntimeError("range() takes 1 to 3 arguments")
        if step == 0:
            raise RuntimeError("range() step must not be zero")
        result = []
        current = start
        if step > 0:
            while current < stop:
                result.append(current)
                current += step
        else:
            while current > stop:
                result.append(current)
                current += step
        return result

    def evaluate(self, node):
        if isinstance(node, IntLit):
            return node.value
        if isinstance(node, DecimalLit):
            return node.value
        if isinstance(node, StringLit):
            return node.value
        if isinstance(node, BoolLit):
            return node.value
        if isinstance(node, NoneLit):
            return None
        if isinstance(node, Var):
            return self.env.get(node.name)
        if isinstance(node, Convert):
            val = self.evaluate(node.arg)
            return self.convert(node.func, val)
        if isinstance(node, BinOp):
            return self.eval_binop(node)
        if isinstance(node, UnaryOp):
            return self.eval_unary(node)
        if isinstance(node, Call):
            return self.eval_call(node)
        if isinstance(node, Index):
            obj = self.evaluate(node.obj)
            idx = self.evaluate(node.index)
            return self.do_index(obj, idx)
        if isinstance(node, Slice):
            obj = self.evaluate(node.obj)
            return self.do_slice(obj, node.start, node.stop, node.step)
        if isinstance(node, ListLit):
            return [self.evaluate(e) for e in node.elements]
        if isinstance(node, DictLit):
            return {self.evaluate(k): self.evaluate(v)
                    for k, v in node.pairs}
        if isinstance(node, SetLit):
            return {self.evaluate(e) for e in node.elements}
        if isinstance(node, TupleLit):
            return tuple(self.evaluate(e) for e in node.elements)
        if isinstance(node, MethodCall):
            obj = self.evaluate(node.obj)
            method = getattr(obj, node.method, None)
            if method is None or not callable(method):
                raise RuntimeError(
                    f"Object has no method '{node.method}'")
            args = [self.evaluate(a) for a in node.args]
            return method(*args)
        if isinstance(node, Attribute):
            obj = self.evaluate(node.obj)
            if isinstance(obj, Environment):
                return obj.get(node.name)
            return getattr(obj, node.name)
        if isinstance(node, InterpolatedString):
            return self.eval_interpolated_string(node)
        raise RuntimeError(f"Unknown expression type {type(node)}")

    def eval_interpolated_string(self, node):
        parts = []
        for kind, value in node.parts:
            if kind == "text":
                parts.append(value)
            else:
                parts.append(self.format_value(self.evaluate(value)))
        return "".join(parts)

    def is_truthy(self, val):
        if val is None:
            return False
        if isinstance(val, bool):
            return val
        if isinstance(val, (int, float)):
            return val != 0
        if isinstance(val, str):
            return val != ""
        if isinstance(val, (list, tuple, dict, set)):
            return len(val) > 0
        return True

    def format_value(self, val):
        if val is None:
            return "none"
        if isinstance(val, bool):
            return "true" if val else "false"
        return str(val)


    def eval_binop(self, node):
        left = self.evaluate(node.left)
        right = self.evaluate(node.right)
        op = node.op

        if op == "+":
            if isinstance(left, str) and isinstance(right, str):
                return left + right
            if isinstance(left, (list, tuple)) and isinstance(right, (list, tuple)):
                return left + right
            return self.num_op(left, right, lambda a, b: a + b)
        if op == "-":
            return self.num_op(left, right, lambda a, b: a - b)
        if op == "*":
            if isinstance(left, str) and isinstance(right, int):
                return left * right
            if isinstance(left, int) and isinstance(right, str):
                return right * left
            if isinstance(left, (list, tuple)) and isinstance(right, int):
                return left * right
            if isinstance(left, int) and isinstance(right, (list, tuple)):
                return right * left
            return self.num_op(left, right, lambda a, b: a * b)
        if op == "/":
            return self.num_op(left, right, lambda a, b: a / b)
        if op == "%":
            return self.num_op(left, right, lambda a, b: a % b)
        if op == "**":
            return self.num_op(left, right, lambda a, b: a ** b)
        if op == "==":
            return left == right
        if op == "!=":
            return left != right
        if op == "is":
            return left is right
        if op == "is not":
            return left is not right
        if op == ">":
            return self.cmp_op(left, right, lambda a, b: a > b)
        if op == "<":
            return self.cmp_op(left, right, lambda a, b: a < b)
        if op == ">=":
            return self.cmp_op(left, right, lambda a, b: a >= b)
        if op == "<=":
            return self.cmp_op(left, right, lambda a, b: a <= b)
        if op == "and":
            return self.is_truthy(left) and self.is_truthy(right)
        if op == "or":
            return self.is_truthy(left) or self.is_truthy(right)
        if op == "in":
            return self.in_op(left, right)
        if op == "not in":
            return not self.in_op(left, right)
        raise RuntimeError(f"Unknown operator {op}")

    def num_op(self, a, b, fn):
        if isinstance(a, bool) or isinstance(b, bool):
            raise RuntimeError("Cannot use booleans in arithmetic")
        if not isinstance(a, (int, float)) or not isinstance(b, (int, float)):
            raise RuntimeError("Arithmetic requires numeric operands")
        return fn(a, b)

    def cmp_op(self, a, b, fn):
        if isinstance(a, bool) or isinstance(b, bool):
            raise RuntimeError("Cannot compare booleans")
        if type(a) is not type(b):
            raise RuntimeError("Cannot compare values of different types")
        if not isinstance(a, (int, float, str)):
            raise RuntimeError("Comparison requires numeric or string operands")
        return fn(a, b)

    def in_op(self, left, right):
        if isinstance(right, (list, tuple, str, set, dict)):
            return left in right
        raise RuntimeError(f"Object of type {type(right).__name__} is not iterable")

    def eval_unary(self, node):
        operand = self.evaluate(node.operand)
        if node.op == "-":
            if isinstance(operand, bool):
                raise RuntimeError("Cannot negate a boolean")
            if not isinstance(operand, (int, float)):
                raise RuntimeError("Unary minus requires a numeric operand")
            return -operand
        if node.op == "not":
            return not self.is_truthy(operand)
        raise RuntimeError(f"Unknown unary operator {node.op}")

    def eval_call(self, node):
        func_val = self.evaluate(node.func)
        args = [self.evaluate(a) for a in node.args]
        if isinstance(func_val, BuiltinFunc):
            return func_val.call(args)
        if isinstance(func_val, FuncValue):
            return self.call_user_func(func_val, args)
        if callable(func_val):
            return func_val(*args)
        raise RuntimeError(f"'{self._func_name(node.func)}' is not callable")

    def _func_name(self, node):
        if isinstance(node, Var):
            return node.name
        if isinstance(node, Attribute):
            return f"<object>.{node.name}"
        return type(node).__name__

    def call_user_func(self, func_val, args):
        params = func_val.params
        defaults = func_val.defaults
        num_defaults = len([d for d in defaults if d is not None])
        min_args = len(params) - num_defaults
        if len(args) < min_args or len(args) > len(params):
            raise RuntimeError(
                f"Function takes {len(params)} arguments but {len(args)} were given")

        local_env = Environment(parent=func_val.defining_env)
        for i, param in enumerate(params):
            if i < len(args):
                local_env.set_local(param, args[i])
            else:
                if defaults[i] is not None:
                    local_env.set_local(param, self.evaluate(defaults[i]))
                else:
                    raise RuntimeError(f"Missing argument '{param}'")

        try:
            for stmt in func_val.body:
                self.execute_in_env(stmt, local_env)
        except ReturnException as ret:
            return ret.value
        return None

    def execute_in_env(self, stmt, env):
        old_env = self.env
        self.env = env
        try:
            self.execute(stmt)
        finally:
            self.env = old_env

    def convert(self, func, val):
        if func == "string":
            if isinstance(val, bool):
                return "true" if val else "false"
            if val is None:
                return "none"
            return str(val)
        if func == "integer":
            if isinstance(val, bool):
                return 1 if val else 0
            if isinstance(val, int):
                return val
            if isinstance(val, float):
                return int(val)  # truncates toward zero
            if isinstance(val, str):
                return int(val)
            raise RuntimeError(f"Cannot convert {val!r} to integer")
        if func == "decimal":
            if isinstance(val, bool):
                return 1.0 if val else 0.0
            if isinstance(val, int):
                return float(val)
            if isinstance(val, float):
                return val
            if isinstance(val, str):
                return float(val)
            raise RuntimeError(f"Cannot convert {val!r} to decimal")
        raise RuntimeError(f"Unknown conversion '{func}'")



# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def run_source(source, interpreter=None, source_dir=""):
    if interpreter is None:
        interpreter = Interpreter()
    interpreter.current_dir = source_dir
    lexer = Lexer(source)
    tokens = lexer.tokenize()
    parser = Parser(tokens)
    statements = parser.parse()
    interpreter.run(statements)
    return interpreter


def main(argv):
    if len(argv) < 2:
        print("Usage: python lipogram.py <file.lip>")
        return 1
    path = argv[1]
    with open(path, "r") as f:
        source = f.read()
    source_dir = os.path.dirname(os.path.abspath(path))
    interp = run_source(source, source_dir=source_dir)
    for line in interp.output:
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

