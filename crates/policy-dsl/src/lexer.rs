use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Policy,
    Priority,
    Cooldown,
    Scope,
    Where,
    Do,
    And,
    Or,
    Not,
    Bool(bool),
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    LParen,
    RParen,
    Comma,
    Eq,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("lex error at {line}:{col}: {message}")]
pub struct LexError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut tokens = Vec::new();

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            col += 1;
            continue;
        }
        // Comments starting with #
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        let start_col = col;
        match c {
            '(' => {
                tokens.push(Token { kind: TokenKind::LParen, line, col: start_col });
                i += 1;
                col += 1;
            }
            ')' => {
                tokens.push(Token { kind: TokenKind::RParen, line, col: start_col });
                i += 1;
                col += 1;
            }
            ',' => {
                tokens.push(Token { kind: TokenKind::Comma, line, col: start_col });
                i += 1;
                col += 1;
            }
            '=' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(Token { kind: TokenKind::EqEq, line, col: start_col });
                    i += 2;
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Eq, line, col: start_col });
                    i += 1;
                    col += 1;
                }
            }
            '!' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(Token { kind: TokenKind::Ne, line, col: start_col });
                    i += 2;
                    col += 2;
                } else {
                    return Err(LexError {
                        line,
                        col: start_col,
                        message: "unexpected '!'; use '!=' or keyword NOT".to_string(),
                    });
                }
            }
            '<' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(Token { kind: TokenKind::Le, line, col: start_col });
                    i += 2;
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Lt, line, col: start_col });
                    i += 1;
                    col += 1;
                }
            }
            '>' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(Token { kind: TokenKind::Ge, line, col: start_col });
                    i += 2;
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Gt, line, col: start_col });
                    i += 1;
                    col += 1;
                }
            }
            '"' => {
                i += 1;
                col += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch == '"' {
                        i += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    if ch == '\\' && i + 1 < chars.len() {
                        i += 1;
                        col += 1;
                        s.push(chars[i]);
                        i += 1;
                        col += 1;
                        continue;
                    }
                    if ch == '\n' {
                        return Err(LexError {
                            line,
                            col: start_col,
                            message: "unterminated string literal".to_string(),
                        });
                    }
                    s.push(ch);
                    i += 1;
                    col += 1;
                }
                if !closed {
                    return Err(LexError {
                        line,
                        col: start_col,
                        message: "unterminated string literal".to_string(),
                    });
                }
                tokens.push(Token { kind: TokenKind::Str(s), line, col: start_col });
            }
            ch if ch.is_ascii_digit()
                || (ch == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) =>
            {
                let mut num = String::new();
                if ch == '-' {
                    num.push('-');
                    i += 1;
                    col += 1;
                }
                let mut is_float = false;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    if chars[i] == '.' {
                        if is_float {
                            break;
                        }
                        is_float = true;
                    }
                    num.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                if is_float {
                    let f = num.parse::<f64>().map_err(|_| LexError {
                        line,
                        col: start_col,
                        message: format!("invalid float '{num}'"),
                    })?;
                    tokens.push(Token { kind: TokenKind::Float(f), line, col: start_col });
                } else {
                    let n = num.parse::<i64>().map_err(|_| LexError {
                        line,
                        col: start_col,
                        message: format!("invalid integer '{num}'"),
                    })?;
                    tokens.push(Token { kind: TokenKind::Int(n), line, col: start_col });
                }
            }
            ch if ch.is_ascii_alphabetic() || ch == '_' => {
                let mut ident = String::new();
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric()
                        || chars[i] == '_'
                        || chars[i] == '.'
                        || chars[i] == ':')
                {
                    ident.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                let kind = match ident.as_str() {
                    "POLICY" => TokenKind::Policy,
                    "PRIORITY" => TokenKind::Priority,
                    "COOLDOWN" => TokenKind::Cooldown,
                    "SCOPE" => TokenKind::Scope,
                    "WHERE" => TokenKind::Where,
                    "DO" => TokenKind::Do,
                    "AND" => TokenKind::And,
                    "OR" => TokenKind::Or,
                    "NOT" => TokenKind::Not,
                    "true" | "TRUE" => TokenKind::Bool(true),
                    "false" | "FALSE" => TokenKind::Bool(false),
                    _ => TokenKind::Ident(ident),
                };
                tokens.push(Token { kind, line, col: start_col });
            }
            other => {
                return Err(LexError {
                    line,
                    col: start_col,
                    message: format!("unexpected character '{other}'"),
                });
            }
        }
    }

    tokens.push(Token { kind: TokenKind::Eof, line, col });
    Ok(tokens)
}
