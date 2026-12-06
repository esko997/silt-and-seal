use crate::ast::*;
use crate::lexer::{tokenize, Token, TokenKind};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("parse error at {line}:{col}: {message}")]
pub struct ParseError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

pub fn parse_policy(input: &str) -> Result<PolicyAst, ParseError> {
    let tokens = tokenize(input).map_err(|e| ParseError {
        line: e.line,
        col: e.col,
        message: e.message,
    })?;
    let mut p = Parser { tokens, pos: 0 };
    let ast = p.parse_policy_stmt()?;
    if !matches!(p.peek().kind, TokenKind::Eof) {
        let t = p.peek();
        return Err(ParseError {
            line: t.line,
            col: t.col,
            message: format!("unexpected trailing token {:?}", t.kind),
        });
    }
    Ok(ast)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn advance(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, ParseError> {
        let t = self.peek().clone();
        if t.kind == expected {
            self.advance();
            Ok(t)
        } else {
            Err(ParseError {
                line: t.line,
                col: t.col,
                message: format!("expected {label}, found {:?}", t.kind),
            })
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<String, ParseError> {
        let t = self.peek().clone();
        if let TokenKind::Ident(s) = t.kind {
            self.advance();
            Ok(s)
        } else {
            Err(ParseError {
                line: t.line,
                col: t.col,
                message: format!("expected {label}, found {:?}", t.kind),
            })
        }
    }

    fn expect_u64(&mut self, label: &str) -> Result<u64, ParseError> {
        let t = self.peek().clone();
        if let TokenKind::Int(n) = t.kind {
            if n >= 0 {
                self.advance();
                return Ok(n as u64);
            }
        }
        Err(ParseError {
            line: t.line,
            col: t.col,
            message: format!("expected non-negative integer for {label}, found {:?}", t.kind),
        })
    }

    fn parse_policy_stmt(&mut self) -> Result<PolicyAst, ParseError> {
        self.expect(TokenKind::Policy, "POLICY")?;
        let name = self.expect_ident("policy name")?;

        let mut priority: u32 = 10;
        let mut cooldown: u64 = 0;

        loop {
            match self.peek().kind {
                TokenKind::Priority => {
                    self.advance();
                    priority = self.expect_u64("PRIORITY")? as u32;
                }
                TokenKind::Cooldown => {
                    self.advance();
                    cooldown = self.expect_u64("COOLDOWN")?;
                }
                _ => break,
            }
        }

        self.expect(TokenKind::Scope, "SCOPE")?;
        let scope = self.parse_scope()?;

        let condition = if matches!(self.peek().kind, TokenKind::Where) {
            self.advance();
            Some(self.parse_or()?)
        } else {
            None
        };

        self.expect(TokenKind::Do, "DO")?;
        let mut actions = vec![self.parse_action_call()?];
        while matches!(self.peek().kind, TokenKind::Comma) {
            self.advance();
            actions.push(self.parse_action_call()?);
        }

        Ok(PolicyAst {
            name,
            priority,
            cooldown,
            scope,
            condition,
            actions,
        })
    }

    fn parse_scope(&mut self) -> Result<ScopeExpr, ParseError> {
        let t = self.peek().clone();
        let ident = self.expect_ident("scope expression")?;
        match ident.as_str() {
            "own.regions" => Ok(ScopeExpr::OwnRegions),
            "own.sites" => Ok(ScopeExpr::OwnSites),
            "own.routes" => Ok(ScopeExpr::OwnRoutes),
            "border.routes" => Ok(ScopeExpr::BorderRoutes),
            "own.estates" => Ok(ScopeExpr::OwnEstates),
            "own.armies" => Ok(ScopeExpr::OwnArmies),
            "own.caravans" => Ok(ScopeExpr::OwnCaravans),
            "own.archives" => Ok(ScopeExpr::OwnArchives),
            "region" | "route" | "site" => {
                self.expect(TokenKind::LParen, "'('")?;
                let target = match self.advance() {
                    Token { kind: TokenKind::Str(s), .. }
                    | Token { kind: TokenKind::Ident(s), .. } => s,
                    other => {
                        return Err(ParseError {
                            line: other.line,
                            col: other.col,
                            message: format!("expected entity name/id, found {:?}", other.kind),
                        });
                    }
                };
                self.expect(TokenKind::RParen, "')'")?;
                Ok(match ident.as_str() {
                    "region" => ScopeExpr::NamedRegion(target),
                    "route" => ScopeExpr::NamedRoute(target),
                    _ => ScopeExpr::NamedSite(target),
                })
            }
            _ => Err(ParseError {
                line: t.line,
                col: t.col,
                message: format!(
                    "unknown scope '{ident}' (expected own.regions, own.sites, own.routes, border.routes, own.estates, own.armies, own.caravans, own.archives, region(...), route(...), or site(...))"
                ),
            }),
        }
    }

    fn parse_or(&mut self) -> Result<BoolExpr, ParseError> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek().kind, TokenKind::Or) {
            self.advance();
            let rhs = self.parse_and()?;
            lhs = BoolExpr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<BoolExpr, ParseError> {
        let mut lhs = self.parse_not()?;
        while matches!(self.peek().kind, TokenKind::And) {
            self.advance();
            let rhs = self.parse_not()?;
            lhs = BoolExpr::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_not(&mut self) -> Result<BoolExpr, ParseError> {
        if matches!(self.peek().kind, TokenKind::Not) {
            self.advance();
            let inner = self.parse_not()?;
            Ok(BoolExpr::Not(Box::new(inner)))
        } else {
            self.parse_primary()
        }
    }

    fn parse_primary(&mut self) -> Result<BoolExpr, ParseError> {
        if matches!(self.peek().kind, TokenKind::LParen) {
            self.advance();
            let expr = self.parse_or()?;
            self.expect(TokenKind::RParen, "')'")?;
            return Ok(expr);
        }

        let ident = self.expect_ident("metric or predicate")?;
        if matches!(self.peek().kind, TokenKind::LParen) {
            let args = self.parse_arg_list()?;
            return Ok(BoolExpr::Predicate { name: ident, args });
        }

        let op = match self.peek().kind {
            TokenKind::Lt => CompOp::Lt,
            TokenKind::Le => CompOp::Le,
            TokenKind::Gt => CompOp::Gt,
            TokenKind::Ge => CompOp::Ge,
            TokenKind::EqEq => CompOp::Eq,
            TokenKind::Ne => CompOp::Ne,
            _ => {
                let t = self.peek();
                return Err(ParseError {
                    line: t.line,
                    col: t.col,
                    message: format!(
                        "expected comparison operator (<, <=, >, >=, ==, !=) after metric '{ident}', found {:?}",
                        t.kind
                    ),
                });
            }
        };
        self.advance();
        let value = self.parse_value_lit()?;
        Ok(BoolExpr::Compare {
            metric: ident,
            op,
            value,
        })
    }

    fn parse_action_call(&mut self) -> Result<ActionCall, ParseError> {
        let name = self.expect_ident("action name")?;
        let args = self.parse_arg_list()?;
        Ok(ActionCall { name, args })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Arg>, ParseError> {
        self.expect(TokenKind::LParen, "'('")?;
        let mut args = Vec::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                args.push(self.parse_arg()?);
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(args)
    }

    fn parse_arg(&mut self) -> Result<Arg, ParseError> {
        if let TokenKind::Ident(ref name) = self.peek().kind {
            if matches!(self.peek_next().map(|t| &t.kind), Some(TokenKind::Eq)) {
                let name = name.clone();
                self.advance(); // ident
                self.advance(); // =
                let value = self.parse_value_lit()?;
                return Ok(Arg {
                    name: Some(name),
                    value,
                });
            }
        }
        let value = self.parse_value_lit()?;
        Ok(Arg { name: None, value })
    }

    fn parse_value_lit(&mut self) -> Result<ValueLit, ParseError> {
        let t = self.advance();
        match t.kind {
            TokenKind::Int(i) => Ok(ValueLit::Int(i)),
            TokenKind::Float(f) => Ok(ValueLit::Float(f)),
            TokenKind::Bool(b) => Ok(ValueLit::Bool(b)),
            TokenKind::Str(s) => Ok(ValueLit::Str(s)),
            TokenKind::Ident(s) => Ok(ValueLit::Ident(s)),
            other => Err(ParseError {
                line: t.line,
                col: t.col,
                message: format!("expected literal value, found {:?}", other),
            }),
        }
    }
}
