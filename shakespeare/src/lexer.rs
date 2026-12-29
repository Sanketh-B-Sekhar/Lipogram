//! Lipogram lexer / tokenizer.
//!
//! Produces tokens with source locations, indentation tokens (INDENT/DEDENT),
//! newline tokens, and preserves whitespace-after-comma information for the
//! custom Lipogram print-spacing rule.

use crate::diagnostics::{Diagnostic, Location};

pub type LexResult<T> = std::result::Result<T, Diagnostic>;

/// Token kinds mirroring the Python reference implementation.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Int(i64),
    Decimal(f64),
    String(String),
    Bool(bool),
    Id(String),
    Print,
    StringFn,
    IntegerFn,
    DecimalFn,
    BoolFn,
    LenFn,
    Assign,
    LParen,
    RParen,
    Comma,
    Colon,
    Newline,
    Eof,
    // Arithmetic
    Plus,
    Minus,
    Star,
    Slash,
    Mod,
    Pow,
    // Comparison
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    // Control flow / block
    Indent,
    Dedent,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Break,
    Continue,
    Range,
    // Functions / scope
    Func,
    Return,
    Global,
    Nonlocal,
    // Logical operators
    And,
    Or,
    Not,
    // None / identity
    NoneLit,
    Is,
    IsNot,
    // Error handling
    Try,
    Except,
    Finally,
    Raise,
    // Modules
    Import,
    From,
    As,
    // Collections
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Dot,
}

impl TokenKind {
    /// Keyword lookup, mirroring the Python KEYWORDS map.
    pub fn keyword(name: &str) -> Option<TokenKind> {
        match name {
            "print" => Some(TokenKind::Print),
            "string" => Some(TokenKind::StringFn),
            "integer" => Some(TokenKind::IntegerFn),
            "decimal" => Some(TokenKind::DecimalFn),
            "bool" => Some(TokenKind::BoolFn),
            "len" => Some(TokenKind::LenFn),
            "true" => Some(TokenKind::Bool(true)),
            "false" => Some(TokenKind::Bool(false)),
            "none" => Some(TokenKind::NoneLit),
            "if" => Some(TokenKind::If),
            "elif" => Some(TokenKind::Elif),
            "else" => Some(TokenKind::Else),
            "while" => Some(TokenKind::While),
            "for" => Some(TokenKind::For),
            "in" => Some(TokenKind::In),
            "break" => Some(TokenKind::Break),
            "continue" => Some(TokenKind::Continue),
            "range" => Some(TokenKind::Range),
            "and" => Some(TokenKind::And),
            "or" => Some(TokenKind::Or),
            "not" => Some(TokenKind::Not),
            "is" => Some(TokenKind::Is),
            "func" => Some(TokenKind::Func),
            "return" => Some(TokenKind::Return),
            "global" => Some(TokenKind::Global),
            "nonlocal" => Some(TokenKind::Nonlocal),
            "try" => Some(TokenKind::Try),
            "except" => Some(TokenKind::Except),
            "finally" => Some(TokenKind::Finally),
            "raise" => Some(TokenKind::Raise),
            "import" => Some(TokenKind::Import),
            "from" => Some(TokenKind::From),
            "as" => Some(TokenKind::As),
            _ => None,
        }
    }
}

/// A token with its source location.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub location: Location,
    /// True when this COMMA token was immediately followed by whitespace.
    pub whitespace_after_comma: bool,
}

impl Token {
    pub fn new(kind: TokenKind, line: usize, column: usize) -> Self {
        Self {
            kind,
            location: Location::new(line, column),
            whitespace_after_comma: false,
        }
    }
}

/// The lexer state.
pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }
    /// Lex the whole source into a token stream.
    pub fn tokenize(&mut self) -> LexResult<Vec<Token>> {
        let mut tokens = Vec::new();
        let mut indent_stack: Vec<usize> = vec![0];
        let mut at_line_start = true;

        while self.pos < self.chars.len() {
            let ch = self.peek();

            if ch == '\n' {
                self.advance();
                tokens.push(Token::new(TokenKind::Newline, self.line, self.col));
                at_line_start = true;
                continue;
            }

            if at_line_start {
                let indent = self.consume_spaces();
                while self.peek() == '\t' {
                    self.advance();
                }

                if indent > *indent_stack.last().unwrap() {
                    indent_stack.push(indent);
                    tokens.push(Token::new(TokenKind::Indent, self.line, self.col));
                } else if indent < *indent_stack.last().unwrap() {
                    while indent < *indent_stack.last().unwrap() {
                        indent_stack.pop();
                        tokens.push(Token::new(TokenKind::Dedent, self.line, self.col));
                    }
                    if indent != *indent_stack.last().unwrap() {
                        return self.err("Inconsistent indentation", self.line, self.col);
                    }
                }
                at_line_start = false;
                continue;
            }

            if ch == ' ' || ch == '\t' || ch == '\r' {
                self.advance();
                continue;
            }

            match ch {
                '0'..='9' => {
                    tokens.push(self.read_number()?);
                }
                '#' => {
                    // Comment: skip to end of line
                    while self.peek() != '\n' && self.pos < self.chars.len() {
                        self.advance();
                    }
                    continue;
                }
                '-' => {
                    // A '-' followed by a digit is a unary negative number only
                    // at the start of an expression. After a value (digit, ')',
                    // ']', '}', identifier) it is a binary subtraction operator.
                    let prev = self.prev_meaningful_char();
                    let is_unary = match prev {
                        None => true, // start of input or after newline
                        Some(c) if c.is_ascii_digit() => false,
                        Some(c) if c == ')' || c == ']' || c == '}' => false,
                        Some(c) if c.is_ascii_alphabetic() => false,
                        _ => true, // after operator, (, comma, '=', etc.
                    };
                    if is_unary && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
                        tokens.push(self.read_negative_number()?);
                    } else {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Minus, self.line, self.col));
                    }
                }
                '"' | '\'' => {
                    tokens.push(self.read_string()?);
                }
                c if c.is_ascii_alphabetic() || c == '_' => {
                    tokens.push(self.read_identifier()?);
                }
                '=' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    if self.peek() == '=' {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Eq, line, col));
                    } else {
                        tokens.push(Token::new(TokenKind::Assign, line, col));
                    }
                }
                '!' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    if self.peek() == '=' {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Ne, line, col));
                    } else {
                        return self.err("Unexpected character '!'", line, col);
                    }
                }
                '>' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    if self.peek() == '=' {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Ge, line, col));
                    } else {
                        tokens.push(Token::new(TokenKind::Gt, line, col));
                    }
                }
                '<' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    if self.peek() == '=' {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Le, line, col));
                    } else {
                        tokens.push(Token::new(TokenKind::Lt, line, col));
                    }
                }
                ',' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    let ws_after = matches!(self.peek(), ' ' | '\t');
                    let mut tok = Token::new(TokenKind::Comma, line, col);
                    tok.whitespace_after_comma = ws_after;
                    tokens.push(tok);
                }
                '(' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::LParen, line, col));
                }
                ')' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::RParen, line, col));
                }
                ':' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::Colon, line, col));
                }
                '+' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::Plus, line, col));
                }
                '*' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    if self.peek() == '*' {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Pow, line, col));
                    } else {
                        tokens.push(Token::new(TokenKind::Star, line, col));
                    }
                }
                '/' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::Slash, line, col));
                }
                '%' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::Mod, line, col));
                }
                '.' => {
                    let (line, col) = (self.line, self.col);
                    // Check if the next character is a digit (leading-dot decimal like .5)
                    if self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
                        tokens.push(self.read_leading_dot_decimal()?);
                    } else {
                        self.advance();
                        tokens.push(Token::new(TokenKind::Dot, line, col));
                    }
                }
                '[' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::LBracket, line, col));
                }
                ']' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::RBracket, line, col));
                }
                '{' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::LBrace, line, col));
                }
                '}' => {
                    let (line, col) = (self.line, self.col);
                    self.advance();
                    tokens.push(Token::new(TokenKind::RBrace, line, col));
                }
                _ => {
                    return self.err(format!("Unexpected character {ch:?}"), self.line, self.col);
                }
            }
        }

        while indent_stack.len() > 1 {
            indent_stack.pop();
            tokens.push(Token::new(TokenKind::Dedent, self.line, self.col));
        }

        tokens.push(Token::new(TokenKind::Eof, self.line, self.col));
        Ok(tokens)
    }

    // ----- helpers -----

    fn peek(&self) -> char {
        self.chars.get(self.pos).copied().unwrap_or('\0')
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> char {
        let ch = self.chars[self.pos];
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        ch
    }

    fn consume_spaces(&mut self) -> usize {
        let mut n = 0;
        while self.peek() == ' ' {
            self.advance();
            n += 1;
        }
        n
    }

    /// Look back past whitespace for the previous meaningful character.
    /// A newline acts as an expression boundary: if one is encountered while
    /// looking back, this returns None (start of a new expression).
    fn prev_meaningful_char(&self) -> Option<char> {
        let mut i = self.pos;
        while i > 0 {
            i -= 1;
            let c = self.chars[i];
            if c == '\n' {
                return None; // newline boundary: new expression starts here
            }
            if c != ' ' && c != '\t' && c != '\r' {
                return Some(c);
            }
        }
        None
    }

    fn err<T>(&self, message: impl Into<String>, line: usize, col: usize) -> LexResult<T> {
        Err(Diagnostic::error(message.into(), Location::new(line, col)))
    }

    fn read_number(&mut self) -> LexResult<Token> {
        let (line, col) = (self.line, self.col);
        let mut is_decimal = false;
        let mut s = String::new();
        while matches!(self.peek(), '0'..='9' | '.') {
            let ch = self.advance();
            if ch == '.' {
                if is_decimal {
                    return self.err("Invalid number with multiple decimal points", line, col);
                }
                is_decimal = true;
            }
            s.push(ch);
        }
        if is_decimal {
            let v: f64 = s.parse().map_err(|_| -> Diagnostic {
                Diagnostic::error(
                    "Invalid decimal literal".to_string(),
                    Location::new(line, col),
                )
            })?;
            Ok(Token::new(TokenKind::Decimal(v), line, col))
        } else {
            let v: i64 = s.parse().map_err(|_| -> Diagnostic {
                Diagnostic::error(
                    "Invalid integer literal".to_string(),
                    Location::new(line, col),
                )
            })?;
            Ok(Token::new(TokenKind::Int(v), line, col))
        }
    }

    fn read_negative_number(&mut self) -> LexResult<Token> {
        let (line, col) = (self.line, self.col);
        self.advance(); // consume '-'
        let mut is_decimal = false;
        let mut s = String::new();
        while matches!(self.peek(), '0'..='9' | '.') {
            let ch = self.advance();
            if ch == '.' {
                if is_decimal {
                    return self.err("Invalid number with multiple decimal points", line, col);
                }
                is_decimal = true;
            }
            s.push(ch);
        }
        if is_decimal {
            let v: f64 = s.parse::<f64>().map_err(|_| -> Diagnostic {
                Diagnostic::error(
                    "Invalid decimal literal".to_string(),
                    Location::new(line, col),
                )
            })?;
            Ok(Token::new(TokenKind::Decimal(-v), line, col))
        } else {
            let v: i64 = s.parse::<i64>().map_err(|_| -> Diagnostic {
                Diagnostic::error(
                    "Invalid integer literal".to_string(),
                    Location::new(line, col),
                )
            })?;
            Ok(Token::new(TokenKind::Int(-v), line, col))
        }
    }

    fn read_leading_dot_decimal(&mut self) -> LexResult<Token> {
        let (line, col) = (self.line, self.col);
        self.advance(); // consume '.'
        let mut s = String::new();
        s.push('.');
        while matches!(self.peek(), '0'..='9' | '.') {
            let ch = self.advance();
            if ch == '.' {
                if s.contains('.') {
                    return self.err("Invalid number with multiple decimal points", line, col);
                }
                s.push(ch);
            } else {
                s.push(ch);
            }
        }
        let v: f64 = s.parse().map_err(|_| -> Diagnostic {
            Diagnostic::error(
                "Invalid decimal literal".to_string(),
                Location::new(line, col),
            )
        })?;
        Ok(Token::new(TokenKind::Decimal(v), line, col))
    }

    fn read_string(&mut self) -> LexResult<Token> {
        let quote = self.advance(); // opening quote
        let (line, col) = (self.line, self.col);
        let mut s = String::new();
        loop {
            let ch = self.peek();
            if ch == '\0' {
                return self.err("Unterminated string", line, col);
            }
            if ch == quote {
                self.advance(); // closing quote
                break;
            }
            if ch == '\\' {
                self.advance(); // consume backslash
                let esc = self.peek();
                match esc {
                    'n' => {
                        s.push('\n');
                        self.advance();
                    }
                    't' => {
                        s.push('\t');
                        self.advance();
                    }
                    '\\' => {
                        s.push('\\');
                        self.advance();
                    }
                    '"' => {
                        s.push('"');
                        self.advance();
                    }
                    '\'' => {
                        s.push('\'');
                        self.advance();
                    }
                    _ => {
                        s.push(esc);
                        self.advance();
                    }
                }
                continue;
            }
            s.push(ch);
            self.advance();
        }
        Ok(Token::new(TokenKind::String(s), line, col))
    }

    fn read_identifier(&mut self) -> LexResult<Token> {
        let (line, col) = (self.line, self.col);
        let mut ident = String::new();
        while self.peek().is_ascii_alphanumeric() || self.peek() == '_' {
            ident.push(self.advance());
        }
        let kind = TokenKind::keyword(&ident).unwrap_or(TokenKind::Id(ident.clone()));
        Ok(Token::new(kind, line, col))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(src: &str) -> Vec<Token> {
        let mut l = Lexer::new(src);
        l.tokenize().unwrap()
    }

    #[test]
    fn tokens_include_indent_dedent() {
        let toks = lex("if x:\n    print(1)\n");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::If));
        assert!(kinds.contains(&&TokenKind::Indent));
        assert!(kinds.contains(&&TokenKind::Print));
        assert!(kinds.contains(&&TokenKind::Dedent));
    }

    #[test]
    fn comma_whitespace_preserved() {
        let toks = lex("print(a, b)\n");
        let commas: Vec<&Token> = toks
            .iter()
            .filter(|t| matches!(t.kind, TokenKind::Comma))
            .collect();
        assert_eq!(commas.len(), 1);
        assert!(commas[0].whitespace_after_comma);
    }

    #[test]
    fn no_space_after_comma() {
        let toks = lex("print(a,b)\n");
        let commas: Vec<&Token> = toks
            .iter()
            .filter(|t| matches!(t.kind, TokenKind::Comma))
            .collect();
        assert_eq!(commas.len(), 1);
        assert!(!commas[0].whitespace_after_comma);
    }

    #[test]
    fn negative_number() {
        let toks = lex("x = -5\n");
        let ints: Vec<&Token> = toks
            .iter()
            .filter(|t| matches!(t.kind, TokenKind::Int(v) if v == -5))
            .collect();
        assert_eq!(ints.len(), 1);
    }

    #[test]
    fn escape_sequences() {
        let toks = lex(r#"print("a\nb\tc")"#);
        let strings: Vec<&Token> = toks
            .iter()
            .filter(|t| matches!(t.kind, TokenKind::String(_)))
            .collect();
        assert_eq!(strings.len(), 1);
        if let TokenKind::String(s) = &strings[0].kind {
            assert_eq!(s, "a\nb\tc");
        } else {
            panic!("expected string");
        }
    }

    #[test]
    fn negative_decimal() {
        let toks = lex("x = -2.5\n");
        let decs: Vec<&Token> = toks
            .iter()
            .filter(|t| matches!(t.kind, TokenKind::Decimal(v) if (v - (-2.5)).abs() < 1e-9))
            .collect();
        assert_eq!(decs.len(), 1);
    }

    #[test]
    fn bool_and_none_literals() {
        let toks = lex("x = true\ny = false\nz = none\n");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::Bool(true)));
        assert!(kinds.contains(&&TokenKind::Bool(false)));
        assert!(kinds.contains(&&TokenKind::NoneLit));
    }

    #[test]
    fn comment_full_line() {
        let toks = lex("# This is a comment
");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::Eof));
    }

    #[test]
    fn comment_inline() {
        let toks = lex("x = 5 # inline comment
");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::Id("x".to_string())));
        assert!(kinds.contains(&&TokenKind::Int(5)));
        assert!(kinds.contains(&&TokenKind::Newline));
    }

    #[test]
    fn comment_inside_string() {
        let toks = lex(r#"x = "hello # not a comment"
"#);
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::String("hello # not a comment".to_string())));
    }

    #[test]
    fn comment_no_interfere_indent() {
        let toks = lex("# comment
if x:
    print(1)
");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::If));
        assert!(kinds.contains(&&TokenKind::Indent));
        assert!(kinds.contains(&&TokenKind::Print));
        assert!(kinds.contains(&&TokenKind::Dedent));
    }

    #[test]
    fn comment_empty_pound() {
        let toks = lex("#
");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::Eof));
    }

    #[test]
    fn comment_multiple() {
        let toks = lex("# first
# second
x = 1
");
        let kinds: Vec<&TokenKind> = toks.iter().map(|t| &t.kind).collect();
        assert!(kinds.contains(&&TokenKind::Eof));
    }

    #[test]
    fn test_leading_dot() {
        let toks = lex(".5
");
        // Check if we get a Decimal token
        assert!(matches!(toks[0].kind, TokenKind::Decimal(_)), "Expected Decimal token for .5");
    }

    #[test]
    fn test_leading_dot2() {
        let toks = lex(".25
");
        assert!(matches!(toks[0].kind, TokenKind::Decimal(_)), "Expected Decimal token for .25");
    }

    #[test]
    fn test_leading_dot3() {
        let toks = lex(".001
");
        assert!(matches!(toks[0].kind, TokenKind::Decimal(_)), "Expected Decimal token for .001");
    }

}
