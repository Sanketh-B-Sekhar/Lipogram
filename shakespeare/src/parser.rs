//! Parser: turns a token stream into an AST.
//! Recursive-descent parser mirroring the Python reference grammar:
//!
//!   program  := statement*
//!   statement:= print | if | while | for | func | return | global | nonlocal
//!            | import | from | try | raise | break | continue | assignment | expr
//!   expression := or -> and -> not -> comparison -> sum -> term -> factor -> primary

use crate::ast::{AssignTarget, BinOp, Expr, Program, Statement, UnaryOp};
use crate::diagnostics::Diagnostic;
use crate::lexer::{Token, TokenKind};

pub type ParseResult<T> = std::result::Result<T, Diagnostic>;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse(mut self) -> ParseResult<Program> {
        let mut statements = Vec::new();
        while self.peek().kind != TokenKind::Eof {
            if self.peek().kind == TokenKind::Newline {
                self.advance();
                continue;
            }
            statements.push(self.statement()?);
        }
        Ok(Program { statements })
    }

    // ----- token helpers -----

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_kind(&self) -> TokenKind {
        self.peek().kind.clone()
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        self.pos += 1;
        tok
    }

    fn expect(&mut self, kind: TokenKind) -> ParseResult<Token> {
        let tok = self.peek().clone();
        if tok.kind != kind {
            return Err(Diagnostic::error(
                format!("Expected {kind:?}, got {:?}", tok.kind),
                tok.location,
            ));
        }
        self.pos += 1;
        Ok(tok)
    }

    fn statement(&mut self) -> ParseResult<Statement> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Print => self.print_statement(),
            TokenKind::If => self.if_statement(),
            TokenKind::While => self.while_statement(),
            TokenKind::For => self.for_statement(),
            TokenKind::Func => self.func_statement(),
            TokenKind::Return => self.return_statement(),
            TokenKind::Global => self.global_statement(),
            TokenKind::Nonlocal => self.nonlocal_statement(),
            TokenKind::Import => self.import_statement(),
            TokenKind::From => self.from_import_statement(),
            TokenKind::Try => self.try_statement(),
            TokenKind::Raise => self.raise_statement(),
            TokenKind::Break => {
                self.advance();
                self.expect_newline()?;
                Ok(Statement::Break)
            }
            TokenKind::Continue => {
                self.advance();
                self.expect_newline()?;
                Ok(Statement::Continue)
            }
            TokenKind::Id(_) => {
                // Distinguish assignment (target = value, including index and
                // slice assignment targets) from an expression statement such
                // as a method call.
                let saved = self.pos;
                if let Ok(target) = self.parse_assign_target() {
                    if self.peek_kind() == TokenKind::Assign {
                        self.advance(); // '='
                        let value = self.expression()?;
                        self.expect_newline()?;
                        return Ok(Statement::Assign { target, value });
                    }
                }
                self.pos = saved;
                let expr = self.expression()?;
                self.expect_newline()?;
                Ok(Statement::Expr(expr))
            }
            _ => Err(Diagnostic::error(
                format!("Unexpected token {:?}", tok.kind),
                tok.location,
            )),
        }
    }

    fn expect_newline(&mut self) -> ParseResult<()> {
        loop {
            match self.peek_kind() {
                TokenKind::Newline => {
                    self.advance();
                    return Ok(());
                }
                TokenKind::Eof | TokenKind::Dedent => return Ok(()),
                _ => {
                    return Err(Diagnostic::error(
                        "Expected newline".to_string(),
                        self.peek().location,
                    ))
                }
            }
        }
    }

    fn print_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // print
        self.expect(TokenKind::LParen)?;
        let mut args: Vec<(Expr, bool)> = Vec::new();
        if self.peek_kind() != TokenKind::RParen {
            args.push((self.expression()?, false));
            while self.peek_kind() == TokenKind::Comma {
                let comma_tok = self.peek().clone();
                self.advance();
                let ws_after = comma_tok.whitespace_after_comma;
                args.push((self.expression()?, ws_after));
            }
        }
        self.expect(TokenKind::RParen)?;
        self.expect_newline()?;
        Ok(Statement::Print { args })
    }

    fn if_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // if
        let cond = self.expression()?;
        self.expect(TokenKind::Colon)?;
        let body = self.block()?;
        let mut branches = vec![(cond, body)];
        let mut orelse = None;
        while self.peek_kind() == TokenKind::Elif {
            self.advance();
            let cond = self.expression()?;
            self.expect(TokenKind::Colon)?;
            let body = self.block()?;
            branches.push((cond, body));
        }
        if self.peek_kind() == TokenKind::Else {
            self.advance();
            self.expect(TokenKind::Colon)?;
            orelse = Some(self.block()?);
        }
        Ok(Statement::If { branches, orelse })
    }

    fn while_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // while
        let cond = self.expression()?;
        self.expect(TokenKind::Colon)?;
        let body = self.block()?;
        Ok(Statement::While {
            condition: cond,
            body,
        })
    }

    fn for_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // for
        let target = match self.advance() {
            Token {
                kind: TokenKind::Id(name),
                ..
            } => name,
            t => {
                return Err(Diagnostic::error(
                    format!("Expected identifier, got {:?}", t.kind),
                    t.location,
                ))
            }
        };
        self.expect(TokenKind::In)?;
        let iterable = self.expression()?;
        self.expect(TokenKind::Colon)?;
        let body = self.block()?;
        Ok(Statement::For {
            target,
            iterable,
            body,
        })
    }

    fn block(&mut self) -> ParseResult<Vec<Statement>> {
        self.expect_newline()?;
        self.expect(TokenKind::Indent)?;
        let mut stmts = Vec::new();
        while self.peek_kind() != TokenKind::Dedent && self.peek_kind() != TokenKind::Eof {
            if self.peek_kind() == TokenKind::Newline {
                self.advance();
                continue;
            }
            stmts.push(self.statement()?);
        }
        self.expect(TokenKind::Dedent)?;
        Ok(stmts)
    }

    pub fn expression(&mut self) -> ParseResult<Expr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_and()?;
        while self.peek_kind() == TokenKind::Or {
            self.advance();
            let right = self.parse_and()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op: BinOp::Or,
                right: Box::new(right),
            };
        }
        Ok(node)
    }

    fn parse_and(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_not()?;
        while self.peek_kind() == TokenKind::And {
            self.advance();
            let right = self.parse_not()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op: BinOp::And,
                right: Box::new(right),
            };
        }
        Ok(node)
    }

    fn parse_not(&mut self) -> ParseResult<Expr> {
        if self.peek_kind() == TokenKind::Not {
            self.advance();
            let operand = self.parse_not()?;
            return Ok(Expr::UnaryOp {
                op: UnaryOp::Not,
                operand: Box::new(operand),
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_sum()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Eq => BinOp::Eq,
                TokenKind::Ne => BinOp::Ne,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Ge => BinOp::Ge,
                TokenKind::Le => BinOp::Le,
                TokenKind::Is => BinOp::Is,
                TokenKind::In => BinOp::In,
                TokenKind::Not => {
                    // 'not in' is a binary comparison operator. Only treat
                    // 'not' as such when followed by 'in'; otherwise leave it
                    // for parse_not to handle as a unary operator.
                    if self.pos + 1 < self.tokens.len()
                        && self.tokens[self.pos + 1].kind == TokenKind::In
                    {
                        BinOp::NotIn
                    } else {
                        break;
                    }
                }
                _ => break,
            };
            self.advance();
            // If we consumed 'not' for 'not in', also consume 'in'
            if matches!(op, BinOp::NotIn) {
                self.advance();
            }
            let op = if op == BinOp::Is && self.peek_kind() == TokenKind::Not {
                self.advance();
                BinOp::IsNot
            } else {
                op
            };
            let right = self.parse_sum()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op,
                right: Box::new(right),
            };
        }
        Ok(node)
    }

    fn parse_sum(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_term()?;
        while matches!(self.peek_kind(), TokenKind::Plus | TokenKind::Minus) {
            let op = if self.peek_kind() == TokenKind::Plus {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            self.advance();
            let right = self.parse_term()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op,
                right: Box::new(right),
            };
        }
        Ok(node)
    }

    fn parse_term(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_factor()?;
        while self.peek_kind() == TokenKind::Pow {
            self.advance();
            let right = self.parse_factor()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op: BinOp::Pow,
                right: Box::new(right),
            };
        }
        while matches!(
            self.peek_kind(),
            TokenKind::Star | TokenKind::Slash | TokenKind::Mod
        ) {
            let op = match self.peek_kind() {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Mod => BinOp::Mod,
                _ => unreachable!(),
            };
            self.advance();
            let right = self.parse_factor()?;
            node = Expr::BinOp {
                left: Box::new(node),
                op,
                right: Box::new(right),
            };
        }
        Ok(node)
    }

    fn parse_factor(&mut self) -> ParseResult<Expr> {
        if self.peek_kind() == TokenKind::Minus {
            self.advance();
            let operand = self.parse_factor()?;
            return Ok(Expr::UnaryOp {
                op: UnaryOp::Neg,
                operand: Box::new(operand),
            });
        }
        if self.peek_kind() == TokenKind::Plus {
            self.advance();
            return self.parse_factor();
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> ParseResult<Expr> {
        let mut node = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::LParen => {
                    self.advance();
                    let mut args = Vec::new();
                    if self.peek_kind() != TokenKind::RParen {
                        args.push(self.expression()?);
                        while self.peek_kind() == TokenKind::Comma {
                            self.advance();
                            args.push(self.expression()?);
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                    node = Expr::Call {
                        func: Box::new(node),
                        args,
                    };
                }
                TokenKind::Dot => {
                    self.advance();
                    let name = match self.advance() {
                        Token {
                            kind: TokenKind::Id(name),
                            ..
                        } => name,
                        t => {
                            return Err(Diagnostic::error(
                                format!("Expected identifier, got {:?}", t.kind),
                                t.location,
                            ))
                        }
                    };
                    node = Expr::Attribute {
                        obj: Box::new(node),
                        name,
                    };
                }
                TokenKind::LBracket => {
                    self.advance();
                    if self.peek_kind() == TokenKind::Colon {
                        self.advance(); // consume the leading ':'
                        node = self.parse_slice(node, None)?;
                    } else {
                        let index = self.expression()?;
                        if self.peek_kind() == TokenKind::Colon {
                            self.advance();
                            node = self.parse_slice(node, Some(Box::new(index)))?;
                        } else {
                            node = Expr::Index {
                                obj: Box::new(node),
                                index: Box::new(index),
                            };
                            self.expect(TokenKind::RBracket)?;
                        }
                    }
                }
                _ => break,
            }
        }
        Ok(node)
    }

    fn parse_slice(&mut self, node: Expr, start: Option<Box<Expr>>) -> ParseResult<Expr> {
        // Current token is the one after the first ':' (consumed by caller).
        // Supported forms: [start:stop], [start:stop:step], [start::step],
        // [:stop], [::step], [::-1], etc.
        let mut stop = None;
        let mut step = None;
        if self.peek_kind() == TokenKind::Colon {
            self.advance();
            if self.peek_kind() != TokenKind::RBracket {
                step = Some(Box::new(self.expression()?));
            }
        } else if self.peek_kind() != TokenKind::RBracket {
            stop = Some(Box::new(self.expression()?));
            if self.peek_kind() == TokenKind::Colon {
                self.advance();
                if self.peek_kind() != TokenKind::RBracket {
                    step = Some(Box::new(self.expression()?));
                }
            }
        }
        self.expect(TokenKind::RBracket)?;
        Ok(Expr::Slice {
            obj: Box::new(node),
            start,
            stop,
            step,
        })
    }

    /// Parse a string token, expanding `${...}` interpolations into string
    /// concatenations of literal chunks and formatted sub-expressions.
    fn parse_string_literal(
        &mut self,
        text: String,
        location: crate::diagnostics::Location,
    ) -> ParseResult<Expr> {
        if !text.contains("${") {
            return Ok(Expr::String(text));
        }
        let chars: Vec<char> = text.chars().collect();
        let mut parts: Vec<Expr> = Vec::new();
        let mut i = 0usize;
        let mut text_start = 0usize;
        while i < chars.len() {
            if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
                if i > text_start {
                    parts.push(Expr::String(chars[text_start..i].iter().collect()));
                }
                let mut j = i + 2;
                let mut depth = 1usize;
                while j < chars.len() && depth > 0 {
                    if chars[j] == '{' {
                        depth += 1;
                    } else if chars[j] == '}' {
                        depth -= 1;
                    }
                    j += 1;
                }
                if depth != 0 {
                    return Err(Diagnostic::error(
                        "Unclosed '${}' interpolation".to_string(),
                        location,
                    ));
                }
                let inner: String = chars[i + 2..j - 1].iter().collect();
                if inner.trim().is_empty() {
                    return Err(Diagnostic::error(
                        "Empty interpolation expression".to_string(),
                        location,
                    ));
                }
                let mut lexer = crate::lexer::Lexer::new(&inner);
                let tokens = lexer.tokenize().map_err(|mut d| {
                    d.location = location;
                    d
                })?;
                let mut sub = Parser::new(tokens);
                while sub.peek_kind() == TokenKind::Newline {
                    sub.advance();
                }
                let expr = sub.expression()?;
                while sub.peek_kind() == TokenKind::Newline {
                    sub.advance();
                }
                if sub.peek_kind() != TokenKind::Eof {
                    return Err(Diagnostic::error(
                        "Unexpected token in interpolation".to_string(),
                        location,
                    ));
                }
                parts.push(Expr::Call {
                    func: Box::new(Expr::Var("string".to_string())),
                    args: vec![expr],
                });
                i = j;
                text_start = j;
            } else {
                i += 1;
            }
        }
        if text_start < chars.len() {
            parts.push(Expr::String(chars[text_start..].iter().collect()));
        }
        let mut iter = parts.into_iter();
        let mut result = match iter.next() {
            Some(p) => p,
            None => return Ok(Expr::String(String::new())),
        };
        for part in iter {
            result = Expr::BinOp {
                left: Box::new(result),
                op: BinOp::Add,
                right: Box::new(part),
            };
        }
        Ok(result)
    }

    fn func_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // func
        let name = match self.advance() {
            Token {
                kind: TokenKind::Id(name),
                ..
            } => name,
            t => {
                return Err(Diagnostic::error(
                    format!("Expected identifier, got {:?}", t.kind),
                    t.location,
                ))
            }
        };
        self.expect(TokenKind::LParen)?;
        let mut params = Vec::new();
        let mut defaults = Vec::new();
        if self.peek_kind() != TokenKind::RParen {
            loop {
                let p = match self.advance() {
                    Token {
                        kind: TokenKind::Id(name),
                        ..
                    } => name,
                    t => {
                        return Err(Diagnostic::error(
                            format!("Expected parameter, got {:?}", t.kind),
                            t.location,
                        ))
                    }
                };
                params.push(p);
                if self.peek_kind() == TokenKind::Assign {
                    self.advance();
                    defaults.push(Some(self.expression()?));
                } else {
                    defaults.push(None);
                }
                if self.peek_kind() == TokenKind::Comma {
                    self.advance();
                    continue;
                }
                break;
            }
        }
        self.expect(TokenKind::RParen)?;
        self.expect(TokenKind::Colon)?;
        let body = self.block()?;
        Ok(Statement::FuncDef {
            name,
            params,
            defaults,
            body,
        })
    }

    fn return_statement(&mut self) -> ParseResult<Statement> {
        self.advance(); // return
        let value = if self.peek_kind() == TokenKind::Newline
            || self.peek_kind() == TokenKind::Dedent
            || self.peek_kind() == TokenKind::Eof
        {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect_newline()?;
        Ok(Statement::Return { value })
    }

    fn parse_assign_target(&mut self) -> ParseResult<AssignTarget> {
        let node = self.parse_postfix()?;
        match node {
            Expr::Var(name) => Ok(AssignTarget::Var(name)),
            Expr::Index { obj, index } => Ok(AssignTarget::Index { obj, index }),
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => Ok(AssignTarget::Slice {
                obj,
                start,
                stop,
                step,
            }),
            _ => Err(Diagnostic::error(
                "Invalid assignment target".to_string(),
                self.peek().location,
            )),
        }
    }

    fn global_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        let mut names = Vec::new();
        loop {
            names.push(match self.advance() {
                Token {
                    kind: TokenKind::Id(name),
                    ..
                } => name,
                t => {
                    return Err(Diagnostic::error(
                        format!("Expected identifier, got {:?}", t.kind),
                        t.location,
                    ))
                }
            });
            if self.peek_kind() == TokenKind::Comma {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_newline()?;
        Ok(Statement::Global { names })
    }

    fn nonlocal_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        let mut names = Vec::new();
        loop {
            names.push(match self.advance() {
                Token {
                    kind: TokenKind::Id(name),
                    ..
                } => name,
                t => {
                    return Err(Diagnostic::error(
                        format!("Expected identifier, got {:?}", t.kind),
                        t.location,
                    ))
                }
            });
            if self.peek_kind() == TokenKind::Comma {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_newline()?;
        Ok(Statement::Nonlocal { names })
    }

    fn import_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        let module = match self.advance() {
            Token {
                kind: TokenKind::Id(name),
                ..
            } => name,
            t => {
                return Err(Diagnostic::error(
                    format!("Expected module name, got {:?}", t.kind),
                    t.location,
                ))
            }
        };
        let alias = if self.peek_kind() == TokenKind::As {
            self.advance();
            Some(match self.advance() {
                Token {
                    kind: TokenKind::Id(name),
                    ..
                } => name,
                t => {
                    return Err(Diagnostic::error(
                        format!("Expected alias, got {:?}", t.kind),
                        t.location,
                    ))
                }
            })
        } else {
            None
        };
        self.expect_newline()?;
        Ok(Statement::Import { module, alias })
    }

    fn from_import_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        let module = match self.advance() {
            Token {
                kind: TokenKind::Id(name),
                ..
            } => name,
            t => {
                return Err(Diagnostic::error(
                    format!("Expected module name, got {:?}", t.kind),
                    t.location,
                ))
            }
        };
        self.expect(TokenKind::Import)?;
        let mut names = Vec::new();
        loop {
            let name = match self.advance() {
                Token {
                    kind: TokenKind::Id(name),
                    ..
                } => name,
                t => {
                    return Err(Diagnostic::error(
                        format!("Expected import name, got {:?}", t.kind),
                        t.location,
                    ))
                }
            };
            let alias = if self.peek_kind() == TokenKind::As {
                self.advance();
                Some(match self.advance() {
                    Token {
                        kind: TokenKind::Id(name),
                        ..
                    } => name,
                    t => {
                        return Err(Diagnostic::error(
                            format!("Expected alias, got {:?}", t.kind),
                            t.location,
                        ))
                    }
                })
            } else {
                None
            };
            names.push((name, alias));
            if self.peek_kind() == TokenKind::Comma {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_newline()?;
        Ok(Statement::FromImport { module, names })
    }

    fn try_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        self.expect(TokenKind::Colon)?;
        let body = self.block()?;
        let mut handlers = Vec::new();
        while self.peek_kind() == TokenKind::Except {
            self.advance();
            let exc_type = if self.peek_kind() == TokenKind::Colon {
                None
            } else {
                Some(match self.advance() {
                    Token {
                        kind: TokenKind::Id(name),
                        ..
                    } => name,
                    t => {
                        return Err(Diagnostic::error(
                            format!("Expected exception type, got {:?}", t.kind),
                            t.location,
                        ))
                    }
                })
            };
            let var = if self.peek_kind() == TokenKind::As {
                self.advance();
                Some(match self.advance() {
                    Token {
                        kind: TokenKind::Id(name),
                        ..
                    } => name,
                    t => {
                        return Err(Diagnostic::error(
                            format!("Expected variable, got {:?}", t.kind),
                            t.location,
                        ))
                    }
                })
            } else {
                None
            };
            self.expect(TokenKind::Colon)?;
            let handler_body = self.block()?;
            handlers.push((exc_type, var, handler_body));
        }
        let mut orelse = None;
        if self.peek_kind() == TokenKind::Else {
            self.advance();
            self.expect(TokenKind::Colon)?;
            orelse = Some(self.block()?);
        }
        let mut finally = None;
        if self.peek_kind() == TokenKind::Finally {
            self.advance();
            self.expect(TokenKind::Colon)?;
            finally = Some(self.block()?);
        }
        Ok(Statement::Try {
            body,
            handlers,
            orelse,
            finally,
        })
    }

    fn raise_statement(&mut self) -> ParseResult<Statement> {
        self.advance();
        let expr = if self.peek_kind() == TokenKind::Newline
            || self.peek_kind() == TokenKind::Dedent
            || self.peek_kind() == TokenKind::Eof
        {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect_newline()?;
        Ok(Statement::Raise { expr })
    }

    fn parse_primary(&mut self) -> ParseResult<Expr> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr::Int(v))
            }
            TokenKind::Decimal(v) => {
                self.advance();
                Ok(Expr::Decimal(v))
            }
            TokenKind::String(s) => {
                self.advance();
                self.parse_string_literal(s, tok.location)
            }
            TokenKind::Bool(v) => {
                self.advance();
                Ok(Expr::Bool(v))
            }
            TokenKind::NoneLit => {
                self.advance();
                Ok(Expr::None)
            }
            TokenKind::LParen => {
                self.advance();
                if self.peek_kind() == TokenKind::RParen {
                    self.advance();
                    return Ok(Expr::Tuple(Vec::new()));
                }
                let node = self.expression()?;
                if self.peek_kind() == TokenKind::Comma {
                    let mut elements = vec![node];
                    while self.peek_kind() == TokenKind::Comma {
                        self.advance();
                        if self.peek_kind() == TokenKind::RParen {
                            break;
                        }
                        elements.push(self.expression()?);
                    }
                    self.expect(TokenKind::RParen)?;
                    Ok(Expr::Tuple(elements))
                } else {
                    self.expect(TokenKind::RParen)?;
                    Ok(node)
                }
            }
            TokenKind::LBracket => self.parse_list(),
            TokenKind::LBrace => self.parse_dict_or_set(),
            TokenKind::Id(name) => {
                self.advance();
                Ok(Expr::Var(name))
            }
            TokenKind::Range => {
                self.advance();
                Ok(Expr::Var("range".into()))
            }
            TokenKind::StringFn => {
                self.advance();
                Ok(Expr::Var("string".into()))
            }
            TokenKind::IntegerFn => {
                self.advance();
                Ok(Expr::Var("integer".into()))
            }
            TokenKind::DecimalFn => {
                self.advance();
                Ok(Expr::Var("decimal".into()))
            }
            TokenKind::BoolFn => {
                self.advance();
                Ok(Expr::Var("bool".into()))
            }
            TokenKind::LenFn => {
                self.advance();
                Ok(Expr::Var("len".into()))
            }
            _ => Err(Diagnostic::error(
                format!("Unexpected token {:?} in expression", tok.kind),
                tok.location,
            )),
        }
    }

    fn parse_list(&mut self) -> ParseResult<Expr> {
        self.advance(); // '['
        let mut elements = Vec::new();
        if self.peek_kind() != TokenKind::RBracket {
            elements.push(self.expression()?);
            while self.peek_kind() == TokenKind::Comma {
                self.advance();
                if self.peek_kind() == TokenKind::RBracket {
                    break;
                }
                elements.push(self.expression()?);
            }
        }
        self.expect(TokenKind::RBracket)?;
        Ok(Expr::List(elements))
    }

    fn parse_dict_or_set(&mut self) -> ParseResult<Expr> {
        self.advance(); // '{'
        if self.peek_kind() == TokenKind::RBrace {
            self.advance();
            return Ok(Expr::Dict(vec![]));
        }
        let key = self.expression()?;
        if self.peek_kind() == TokenKind::Colon {
            self.advance();
            let mut pairs = vec![(key, self.expression()?)];
            while self.peek_kind() == TokenKind::Comma {
                self.advance();
                if self.peek_kind() == TokenKind::RBrace {
                    break;
                }
                let k = self.expression()?;
                self.expect(TokenKind::Colon)?;
                pairs.push((k, self.expression()?));
            }
            self.expect(TokenKind::RBrace)?;
            Ok(Expr::Dict(pairs))
        } else {
            let mut elements = vec![key];
            while self.peek_kind() == TokenKind::Comma {
                self.advance();
                if self.peek_kind() == TokenKind::RBrace {
                    break;
                }
                elements.push(self.expression()?);
            }
            self.expect(TokenKind::RBrace)?;
            Ok(Expr::Set(elements))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn parse(src: &str) -> Program {
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let parser = Parser::new(tokens);
        parser.parse().unwrap()
    }

    #[test]
    fn parse_simple_assignment() {
        let prog = parse("x = 5\n");
        assert_eq!(prog.statements.len(), 1);
        assert!(
            matches!(&prog.statements[0], Statement::Assign { target: AssignTarget::Var(n), .. } if n == "x")
        );
    }

    #[test]
    fn parse_print_comma_space() {
        let prog = parse("print(\"Hello\", name)\n");
        assert!(matches!(&prog.statements[0], Statement::Print { args } if args.len() == 2));
    }

    #[test]
    fn parse_if_elif_else() {
        let src = "if a:\n    print(1)\nelif b:\n    print(2)\nelse:\n    print(3)\n";
        let prog = parse(src);
        assert!(
            matches!(&prog.statements[0], Statement::If { branches, .. } if branches.len() == 2)
        );
    }

    #[test]
    fn parse_function_call() {
        let prog = parse("print(add(2, 3))\n");
        assert!(matches!(&prog.statements[0], Statement::Print { args } if args.len() == 1));
    }

    #[test]
    fn parse_arithmetic_precedence() {
        let prog = parse("x = 5 + 3 * 2\n");
        assert!(matches!(
            &prog.statements[0],
            Statement::Assign {
                value: Expr::BinOp { op: BinOp::Add, .. },
                ..
            }
        ));
    }

    #[test]
    fn parse_list_and_dict() {
        let prog = parse("x = [1, 2, 3]\ny = {\"a\": 1}\n");
        assert!(matches!(
            &prog.statements[0],
            Statement::Assign {
                value: Expr::List(..),
                ..
            }
        ));
        assert!(matches!(
            &prog.statements[1],
            Statement::Assign {
                value: Expr::Dict(..),
                ..
            }
        ));
    }

    #[test]
    fn parse_while_and_for() {
        let pw = parse("while c:\n    print(1)\n");
        assert!(matches!(&pw.statements[0], Statement::While { .. }));
        let pf = parse("for i in range(3):\n    print(i)\n");
        assert!(matches!(&pf.statements[0], Statement::For { .. }));
    }

    #[test]
    fn parse_func_and_return() {
        let src = "func f():\n    return 1\n";
        let prog = parse(src);
        assert!(matches!(&prog.statements[0], Statement::FuncDef { .. }));
    }
}
