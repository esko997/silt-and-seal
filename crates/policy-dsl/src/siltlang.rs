use crate::ast::*;
use crate::fsm::{CompiledFsm, FsmTransition};
use protocol::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("siltlang parse error at col {col}: {message}")]
pub struct SiltParseError {
    pub col: usize,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Collection {
    Regions,   // @r
    Sites,     // @s
    Routes,    // @e
    Caravans,  // @c
    Armies,    // @a
    Couriers,  // @k
    Officials, // @o
    Estates,   // @t
    Archives,  // @arc
    Pops,      // @p
    Markets,   // @m
    Currency,  // @cur
    Districts, // @d
    Fsms,      // @fsm
    Biosphere, // @bio
    Seams,      // @seam
    Herds,      // @herd
    Workplaces, // @work
    Skills,     // @skill
    Techs,      // @tech
    Grids,      // @grid
    Ideologies, // @ideol
    Levies,     // @levy
    Supplies,   // @supply
    Scouts,     // @scout
    Contacts,   // @contact
    Goods,      // @goods
    Clearing,   // @clearing
    Futures,    // @futures
    Convoys,    // @convoy
    Land,       // @land
    Pioneers,   // @pioneer
    Rivers,     // @river
    Credits,    // @credit
    Households, // @house
    Policies,   // @policy / @pol
    Disputes,   // @dispute / @disputes
    Mastery,    // @mastery
    Tom,        // @tom
    Clio,       // @clio
    Banks,      // @banks
    Edicts,     // @edicts
    Petitions,  // @petitions
}

impl Collection {
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag.to_ascii_lowercase().as_str() {
            "r" | "reg" | "regions" => Some(Self::Regions),
            "s" | "site" | "sites" => Some(Self::Sites),
            "e" | "route" | "routes" => Some(Self::Routes),
            "c" | "car" => Some(Self::Caravans),
            "a" | "army" | "armies" => Some(Self::Armies),
            "k" | "courier" | "couriers" | "inbox" => Some(Self::Couriers),
            "o" | "off" | "officials" | "chars" => Some(Self::Officials),
            "t" | "est" | "estates" => Some(Self::Estates),
            "arc" | "archive" | "archives" => Some(Self::Archives),
            "p" | "pop" | "pops" | "cohorts" => Some(Self::Pops),
            "m" | "mkt" | "market" | "markets" => Some(Self::Markets),
            "cur" | "currency" | "coin" | "mint" => Some(Self::Currency),
            "d" | "dist" | "district" | "districts" | "city" | "cities" => Some(Self::Districts),
            "fsm" | "fsms" | "automaton" | "automata" => Some(Self::Fsms),
            "bio" | "biosphere" | "valley" | "ecology" => Some(Self::Biosphere),
            "seam" | "seams" => Some(Self::Seams),
            "herd" | "herds" => Some(Self::Herds),
            "work" | "works" | "workplace" | "workplaces" => Some(Self::Workplaces),
            "skill" | "skills" => Some(Self::Skills),
            "tech" | "techs" | "blueprint" | "blueprints" | "bp" => Some(Self::Techs),
            "grid" | "grids" | "power" | "power_grid" => Some(Self::Grids),
            "ideol" | "ideology" | "ideologies" => Some(Self::Ideologies),
            "levy" | "levies" => Some(Self::Levies),
            "supply" | "supplies" => Some(Self::Supplies),
            "scout" | "scouts" => Some(Self::Scouts),
            "contact" | "contacts" | "first_contact" | "first_contacts" => Some(Self::Contacts),
            "goods" | "good" | "inv" | "inventory" | "commodity" | "commodities" => {
                Some(Self::Goods)
            }
            "clearing" | "clear" | "trade" | "clearinghouse" => Some(Self::Clearing),
            "futures" | "future" | "spec" | "contracts" => Some(Self::Futures),
            "convoy" | "convoys" | "caravan" | "caravans" => Some(Self::Convoys),
            "land" | "claim" | "claims" => Some(Self::Land),
            "dispute" | "disputes" | "border" | "borders" => Some(Self::Disputes),
            "policy" | "policies" | "pol" => Some(Self::Policies),
            "mastery" | "craft" | "crafts" => Some(Self::Mastery),
            "pioneer" | "pioneers" | "settler" | "settlers" => Some(Self::Pioneers),
            "river" | "rivers" | "hydro" | "hydrology" => Some(Self::Rivers),
            "credit" | "credits" | "loan" | "loans" => Some(Self::Credits),
            "house" | "houses" | "household" | "households" | "wages" => Some(Self::Households),
            "tom" | "dossier" | "dossiers" | "rivals" | "mental_model" => Some(Self::Tom),
            "clio" | "cliodynamics" | "psi" | "sdt" | "secular" => Some(Self::Clio),
            "bank" | "banks" | "exchange" | "exchanges" => Some(Self::Banks),
            "edict" | "edicts" | "dam" | "dams" => Some(Self::Edicts),
            "petition" | "petitions" => Some(Self::Petitions),
            _ => None,
        }
    }

    pub fn tag(&self) -> &'static str {
        match self {
            Self::Regions => "@r",
            Self::Sites => "@s",
            Self::Routes => "@e",
            Self::Caravans => "@c",
            Self::Armies => "@a",
            Self::Couriers => "@k",
            Self::Officials => "@o",
            Self::Estates => "@t",
            Self::Archives => "@arc",
            Self::Pops => "@p",
            Self::Markets => "@m",
            Self::Currency => "@cur",
            Self::Districts => "@d",
            Self::Fsms => "@fsm",
            Self::Biosphere => "@bio",
            Self::Seams => "@seam",
            Self::Herds => "@herd",
            Self::Workplaces => "@work",
            Self::Skills => "@skill",
            Self::Techs => "@tech",
            Self::Grids => "@grid",
            Self::Ideologies => "@ideol",
            Self::Levies => "@levy",
            Self::Supplies => "@supply",
            Self::Scouts => "@scout",
            Self::Contacts => "@contact",
            Self::Goods => "@goods",
            Self::Clearing => "@clearing",
            Self::Futures => "@futures",
            Self::Convoys => "@convoy",
            Self::Land => "@land",
            Self::Pioneers => "@pioneer",
            Self::Rivers => "@river",
            Self::Credits => "@credit",
            Self::Households => "@house",
            Self::Policies => "@policy",
            Self::Disputes => "@dispute",
            Self::Mastery => "@mastery",
            Self::Tom => "@tom",
            Self::Clio => "@clio",
            Self::Banks => "@banks",
            Self::Edicts => "@edicts",
            Self::Petitions => "@petitions",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Selector {
    pub collection: Collection,
    pub filter: Option<FilterExpr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FilterExpr {
    Own,
    Id(EntityId),
    BorderAny,
    Border(String),
    Symptom(String),
    Contradicted(Option<String>),
    Unknown(String),
    BoolFlag(String),
    Compare {
        metric: String,
        op: CompOp,
        value: ValueLit,
    },
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
    Not(Box<FilterExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReduceOp {
    Sum,   // +/
    Min,   // </
    Max,   // >/
    Avg,   // avg/
    Count, // #/
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiltAction {
    pub name: String,
    pub args: Vec<Arg>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgendaOp {
    Show,
    Clear,
    Set {
        doing: Option<String>,
        why: Option<String>,
        next: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SiltStmt {
    Query {
        selector: Selector,
        fields: Vec<String>,
    },
    Reduce {
        op: ReduceOp,
        selector: Selector,
        field: Option<String>,
    },
    Action {
        selector: Selector,
        actions: Vec<SiltAction>,
    },
    PolicySet {
        ast: PolicyAst,
        canonical: String,
    },
    PolicyRemove {
        name: String,
    },
    FsmSet(CompiledFsm),
    FsmRemove {
        name: String,
    },
    Agenda(AgendaOp),
}

fn starts_siltlang_stmt(s: &str) -> bool {
    let t = s.trim_start();
    if t.is_empty() {
        return true;
    }
    let bytes = t.as_bytes();
    match bytes[0] {
        b'@' | b'!' => true,
        b'+' | b'<' | b'>' | b'#' => bytes.get(1) == Some(&b'/'),
        b'p' | b'P' => bytes.get(1) == Some(&b':'),
        b'f' | b'F' => {
            bytes.len() >= 4
                && bytes[1].eq_ignore_ascii_case(&b's')
                && bytes[2].eq_ignore_ascii_case(&b'm')
                && bytes[3] == b':'
        }
        b'a' | b'A' => {
            (bytes.len() >= 3 && bytes[1].eq_ignore_ascii_case(&b'g') && bytes[2] == b':')
                || (bytes.len() >= 4
                    && bytes[1].eq_ignore_ascii_case(&b'v')
                    && bytes[2].eq_ignore_ascii_case(&b'g')
                    && bytes[3] == b'/')
                || t.eq_ignore_ascii_case("ag")
                || (bytes.len() >= 3
                    && bytes[1].eq_ignore_ascii_case(&b'g')
                    && (bytes[2].is_ascii_whitespace() || bytes[2] == b';'))
        }
        _ => false,
    }
}

/// Split a SiltLang program into non-empty top-level statements separated by `;` outside quotes.
/// Agenda (`ag:`) statements preserve embedded `;` unless the text after `;` starts another SiltLang statement.
pub fn split_statements(program: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = program.as_bytes();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;

    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            }
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b';' => {
                let seg = program[start..i].trim();
                if strip_agenda_prefix(seg).is_some() && !starts_siltlang_stmt(&program[i + 1..]) {
                    continue;
                }
                if !seg.is_empty() {
                    out.push(seg);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = program[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Parse an entire semicolon-separated SiltLang program.
pub fn parse_siltlang(program: &str) -> Result<Vec<SiltStmt>, SiltParseError> {
    let stmts = split_statements(program);
    let mut parsed = Vec::with_capacity(stmts.len());
    for raw in stmts {
        parsed.push(parse_siltlang_stmt(raw)?);
    }
    Ok(parsed)
}

/// Parse a single SiltLang statement (already split on `;`).
pub fn parse_siltlang_stmt(raw: &str) -> Result<SiltStmt, SiltParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SiltParseError {
            col: 1,
            message: "empty statement".into(),
        });
    }

    // Specialized Royal Agenda shorthand: `ag: doing=... | why=... | next=...` or `ag: clear` / `ag: show`
    if let Some(rest) = strip_agenda_prefix(trimmed) {
        return parse_agenda_stmt(rest);
    }

    // Classical Finite State Machine mini-AI: `fsm:<name> ...` or `fsm:<name> -`
    if let Some(rest) = strip_fsm_prefix(trimmed) {
        return parse_fsm_stmt(trimmed, rest);
    }

    let tokens = lex_siltlang(trimmed)?;
    let mut p = SiltParser { tokens, pos: 0 };
    let stmt = p.parse_stmt()?;
    if !matches!(p.peek().kind, Tok::Eof) {
        let t = p.peek();
        return Err(SiltParseError {
            col: t.col,
            message: format!("unexpected trailing token {:?}", t.kind),
        });
    }
    Ok(stmt)
}

fn strip_agenda_prefix(s: &str) -> Option<&str> {
    if s.eq_ignore_ascii_case("ag") {
        return Some("");
    }
    let bytes = s.as_bytes();
    if bytes.len() >= 3
        && (bytes[0] == b'a' || bytes[0] == b'A')
        && (bytes[1] == b'g' || bytes[1] == b'G')
        && bytes[2] == b':'
    {
        return Some(&s[3..]);
    }
    None
}

fn parse_agenda_stmt(rest: &str) -> Result<SiltStmt, SiltParseError> {
    let body = rest.trim();
    if body.is_empty() || body.eq_ignore_ascii_case("show") {
        return Ok(SiltStmt::Agenda(AgendaOp::Show));
    }
    if body.eq_ignore_ascii_case("clear") {
        return Ok(SiltStmt::Agenda(AgendaOp::Clear));
    }

    let mut doing: Option<String> = None;
    let mut why: Option<String> = None;
    let mut next: Option<String> = None;
    let mut last_field: Option<&str> = None;

    for part in body.split('|') {
        let seg = part.trim();
        if seg.is_empty() {
            continue;
        }
        if let Some((k, v)) = seg.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = strip_quotes(v.trim()).to_string();
            match key.as_str() {
                "doing" | "do" | "goal" => {
                    doing = Some(val);
                    last_field = Some("doing");
                }
                "why" | "reason" => {
                    why = Some(val);
                    last_field = Some("why");
                }
                "next" | "plan" => {
                    next = Some(val);
                    last_field = Some("next");
                }
                _ => {
                    return Err(SiltParseError {
                        col: 1,
                        message: format!(
                            "unknown agenda field '{key}' (expected doing=, why=, or next=)"
                        ),
                    });
                }
            }
        } else {
            let text = strip_quotes(seg);
            match last_field {
                Some("doing") => {
                    if let Some(ref mut d) = doing {
                        d.push_str(" | ");
                        d.push_str(text);
                    }
                }
                Some("why") => {
                    if let Some(ref mut w) = why {
                        w.push_str(" | ");
                        w.push_str(text);
                    }
                }
                Some("next") => {
                    if let Some(ref mut n) = next {
                        n.push_str(" | ");
                        n.push_str(text);
                    }
                }
                _ => {
                    doing = Some(text.to_string());
                    last_field = Some("doing");
                }
            }
        }
    }

    if doing.is_none() && why.is_none() && next.is_none() {
        return Err(SiltParseError {
            col: 1,
            message: "empty agenda update (use `ag: doing=... | why=... | next=...` or `ag: clear`)"
                .into(),
        });
    }

    Ok(SiltStmt::Agenda(AgendaOp::Set { doing, why, next }))
}

fn strip_quotes(s: &str) -> &str {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn strip_fsm_prefix(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.len() >= 4
        && bytes[0].eq_ignore_ascii_case(&b'f')
        && bytes[1].eq_ignore_ascii_case(&b's')
        && bytes[2].eq_ignore_ascii_case(&b'm')
        && bytes[3] == b':'
    {
        return Some(&s[4..]);
    }
    None
}

fn split_fsm_clauses(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'\n' || b == b'\r' {
            let seg = input[start..i].trim();
            if !seg.is_empty() {
                out.push(seg);
            }
            i += 1;
            start = i;
            continue;
        }
        if b == b':' && i + 1 < bytes.len() && bytes[i + 1] == b':' {
            let seg = input[start..i].trim();
            if !seg.is_empty() {
                out.push(seg);
            }
            i += 2;
            start = i;
            continue;
        }
        i += 1;
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn find_outside_quotes(input: &str, needle: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || bytes.len() < nb.len() {
        return None;
    }
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    let mut i = 0usize;
    while i + nb.len() <= bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if &bytes[i..i + nb.len()] == nb {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn rfind_outside_quotes(input: &str, needle: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || bytes.len() < nb.len() {
        return None;
    }
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    let mut last = None;
    let mut i = 0usize;
    while i + nb.len() <= bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if &bytes[i..i + nb.len()] == nb {
            last = Some(i);
            i += nb.len();
            continue;
        }
        i += 1;
    }
    last
}

fn is_valid_state_name(s: &str) -> bool {
    !s.is_empty()
        && (s.as_bytes()[0].is_ascii_alphabetic() || s.as_bytes()[0] == b'_')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn parse_fsm_stmt(full_source: &str, rest: &str) -> Result<SiltStmt, SiltParseError> {
    let segments = split_fsm_clauses(rest);
    if segments.is_empty() {
        return Err(SiltParseError {
            col: 5,
            message: "empty fsm statement (expected `fsm:<name> @r[own] init=STATE :: ...` or `fsm:<name> -`)"
                .into(),
        });
    }

    let header = segments[0];
    let clauses = &segments[1..];

    let header_tokens = lex_siltlang(header)?;
    let mut hp = SiltParser {
        tokens: header_tokens,
        pos: 0,
    };
    let raw_name = hp.parse_slug_ident("fsm name")?;
    let name = raw_name.replace('-', "_");

    // Removal shorthand: `fsm:<name> -` (or `rm` / `del` / `delete`)
    if clauses.is_empty()
        && (matches!(hp.peek().kind, Tok::Minus)
            || matches!(&hp.peek().kind, Tok::Ident(s) if matches!(s.to_ascii_lowercase().as_str(), "rm" | "del" | "delete")))
    {
        hp.advance();
        if !matches!(hp.peek().kind, Tok::Eof) {
            let t = hp.peek();
            return Err(SiltParseError {
                col: t.col,
                message: format!("unexpected trailing token {:?} after fsm remove", t.kind),
            });
        }
        return Ok(SiltStmt::FsmRemove { name });
    }

    let mut selector: Option<Selector> = None;
    let mut init_state: Option<String> = None;

    while !matches!(hp.peek().kind, Tok::Eof) {
        match hp.peek().kind.clone() {
            Tok::At => {
                if selector.is_some() {
                    return Err(SiltParseError {
                        col: hp.peek().col,
                        message: "duplicate scope selector in fsm header".into(),
                    });
                }
                selector = Some(hp.parse_selector()?);
            }
            Tok::Ident(k)
                if matches!(k.to_ascii_lowercase().as_str(), "init" | "start" | "initial") =>
            {
                hp.advance();
                hp.expect(Tok::Eq, "'=' after init")?;
                let st = match hp.peek().kind.clone() {
                    Tok::Str(s) => {
                        hp.advance();
                        s
                    }
                    _ => hp.parse_slug_ident("init state name")?,
                };
                if !is_valid_state_name(&st) {
                    return Err(SiltParseError {
                        col: hp.peek().col,
                        message: format!("invalid fsm init state '{st}'"),
                    });
                }
                init_state = Some(st);
            }
            other => {
                return Err(SiltParseError {
                    col: hp.peek().col,
                    message: format!("unexpected token {other:?} in fsm header"),
                });
            }
        }
    }

    let sel = selector.ok_or_else(|| SiltParseError {
        col: 1,
        message: "fsm requires a scope selector (e.g. `@r[own]`)".into(),
    })?;
    let (scope, scope_cond) = compile_selector_to_policy(&sel)?;

    if clauses.is_empty() {
        return Err(SiltParseError {
            col: 1,
            message: "fsm requires at least one transition clause (`:: FROM: cond -> actions => TO`)"
                .into(),
        });
    }

    let mut transitions = Vec::with_capacity(clauses.len());
    for clause in clauses {
        let Some(colon_idx) = find_outside_quotes(clause, ":") else {
            return Err(SiltParseError {
                col: 1,
                message: format!(
                    "fsm transition '{clause}' missing `<FROM_STATE>:` prefix"
                ),
            });
        };
        let from_state = strip_quotes(clause[..colon_idx].trim()).to_string();
        if from_state != "*" && !is_valid_state_name(&from_state) {
            return Err(SiltParseError {
                col: 1,
                message: format!("invalid fsm from-state '{from_state}'"),
            });
        }
        let body = clause[colon_idx + 1..].trim();
        let Some(fat_idx) = rfind_outside_quotes(body, "=>") else {
            return Err(SiltParseError {
                col: 1,
                message: format!(
                    "fsm transition '{clause}' missing `=> <TO_STATE>` target"
                ),
            });
        };
        let lhs = body[..fat_idx].trim();
        let to_state = strip_quotes(body[fat_idx + 2..].trim()).to_string();
        if !is_valid_state_name(&to_state) {
            return Err(SiltParseError {
                col: 1,
                message: format!("invalid fsm to-state '{to_state}'"),
            });
        }

        let (cond_str, acts_str) = if let Some(arrow_idx) = find_outside_quotes(lhs, "->") {
            (lhs[..arrow_idx].trim(), lhs[arrow_idx + 2..].trim())
        } else {
            (lhs, "")
        };

        if cond_str.is_empty() {
            return Err(SiltParseError {
                col: 1,
                message: format!("fsm transition '{clause}' has empty condition"),
            });
        }

        let cond_tokens = lex_siltlang(cond_str)?;
        let mut cp = SiltParser {
            tokens: cond_tokens,
            pos: 0,
        };
        let filter_expr = cp.parse_filter_or()?;
        if !matches!(cp.peek().kind, Tok::Eof) {
            let t = cp.peek();
            return Err(SiltParseError {
                col: t.col,
                message: format!(
                    "unexpected trailing token {:?} in fsm condition '{cond_str}'",
                    t.kind
                ),
            });
        }
        let mut condition = compile_filter_expr(&filter_expr)?;
        if let Some(ref extra) = scope_cond {
            condition = BoolExpr::And(Box::new(extra.clone()), Box::new(condition));
        }

        let actions = if acts_str.is_empty() {
            Vec::new()
        } else {
            let act_tokens = lex_siltlang(acts_str)?;
            let mut ap = SiltParser {
                tokens: act_tokens,
                pos: 0,
            };
            let mut list = vec![ap.parse_policy_action_item()?];
            while matches!(ap.peek().kind, Tok::Comma) {
                ap.advance();
                list.push(ap.parse_policy_action_item()?);
            }
            if !matches!(ap.peek().kind, Tok::Eof) {
                let t = ap.peek();
                return Err(SiltParseError {
                    col: t.col,
                    message: format!(
                        "unexpected trailing token {:?} in fsm actions '{acts_str}'",
                        t.kind
                    ),
                });
            }
            list
        };

        transitions.push(FsmTransition {
            from_state,
            condition,
            actions,
            to_state,
        });
    }

    let init_state = match init_state {
        Some(st) => st,
        None => {
            let first = &transitions[0].from_state;
            if first == "*" {
                return Err(SiltParseError {
                    col: 1,
                    message: "fsm starting with wildcard `*:` requires explicit `init=<STATE>`".into(),
                });
            }
            first.clone()
        }
    };

    Ok(SiltStmt::FsmSet(CompiledFsm {
        name,
        source: full_source.to_string(),
        scope,
        init_state,
        transitions,
        entity_states: BTreeMap::new(),
        trigger_count: 0,
        last_fired_tick: 0,
        created_tick: 0,
    }))
}

/// Map terse SiltLang metric aliases to canonical `EpistemicLedger` / `PolicySchemaRegistry` keys.
pub fn canonical_metric(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "food_d" | "fd" | "food_days" | "reported_food_days" => "reported_food_days".into(),
        "food" | "stocks.food" => "stocks.food".into(),
        "water" | "stocks.water" => "stocks.water".into(),
        "salvage" | "salv" | "stocks.salvage" => "stocks.salvage".into(),
        "spores" | "stocks.spores" => "stocks.spores".into(),
        "unr" | "unrest" => "unrest".into(),
        "her" | "heresy" | "heresy_pressure" => "heresy_pressure".into(),
        "age" | "report_age" => "report_age".into(),
        "gap" | "manifest_gap" => "manifest_gap".into(),
        "lit" | "literacy" => "literacy".into(),
        "gar" | "garrison" | "garrison_strength" => "garrison_strength".into(),
        "haz" | "hazard" | "route_hazard" => "route_hazard".into(),
        "yield" | "yield_ratio" | "eco.yield_ratio" => "eco.yield_ratio".into(),
        "clarity" | "archive_clarity" => "archive_clarity".into(),
        "loy" | "loyalty" | "estate.loyalty" => "estate.loyalty".into(),
        "inf" | "influence" | "estate.influence" => "estate.influence".into(),
        "$food" | "food_price" | "market.food_price" => "market.food_price".into(),
        "$water" | "water_price" | "market.water_price" => "market.water_price".into(),
        "$salvage" | "$salv" | "salvage_price" | "market.salvage_price" => {
            "market.salvage_price".into()
        }
        "$spores" | "spores_price" | "market.spores_price" => "market.spores_price".into(),
        "market.inflation" | "mkt_inf" => "market.inflation".into(),
        "pop.total" | "pop_total" => "pop.total".into(),
        "pop.dominant_creed" | "dominant_creed" => "pop.dominant_creed".into(),
        "pop.minority_share" | "minority_share" => "pop.minority_share".into(),
        "surv" | "need_survival" | "pop.need_survival" => "pop.need_survival".into(),
        "mil" | "militancy" | "pop.militancy" => "pop.militancy".into(),
        "pop.literacy" => "pop.literacy".into(),
        "crops" | "crops_ripe" | "bio.crops_ripe" => "bio.crops_ripe".into(),
        "reeds" | "reed_cells" | "bio.reed_cells" => "bio.reed_cells".into(),
        "mycelia" | "mycelia_cells" | "bio.mycelia_cells" => "bio.mycelia_cells".into(),
        "pathogens" | "pathogen_cells" | "bio.pathogen_cells" => "bio.pathogen_cells".into(),
        "pop" | "people.count" => "people.count".into(),
        "sick" | "people.sick" => "people.sick".into(),
        "mood" | "avg_mood" | "people.avg_mood" => "people.avg_mood".into(),
        "coal" | "stocks.coal" => "stocks.coal".into(),
        "iron" | "iron_ingot" | "stocks.iron_ingot" => "stocks.iron_ingot".into(),
        "copper" | "copper_ore" | "stocks.copper_ore" => "stocks.copper_ore".into(),
        "oil" | "crude_oil" | "stocks.crude_oil" => "stocks.crude_oil".into(),
        "grain" | "stocks.grain" => "stocks.grain".into(),
        "tools" | "stocks.tools" => "stocks.tools".into(),
        "fx" | "currency.fx" => "currency.fx".into(),
        "clearing" | "clearing_net" | "trade.clearing_net" => "trade.clearing_net".into(),
        "disputes" | "border_dispute" | "border_disputes" | "frontier.border_disputes" => {
            "frontier.border_disputes".into()
        }
        "effluent" | "river_effluent" | "river.effluent" => "river.effluent".into(),
        "strikes" | "house.strikes" => "house.strikes".into(),
        other => other.to_string(),
    }
}

/// Map terse symptom aliases (`?crust`, `?bitter`, ...) to canonical symptom names (without `sym:`).
pub fn canonical_symptom(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("sym:")
        .or_else(|| trimmed.strip_prefix("SYM:"))
        .unwrap_or(trimmed);
    match stripped.to_ascii_lowercase().as_str() {
        "crust" | "soil_crust_white" => "soil_crust_white".into(),
        "bitter" | "water_bitter" => "water_bitter".into(),
        "haze" | "spore_amber_haze" => "spore_amber_haze".into(),
        "groan" | "sluice_groan" => "sluice_groan".into(),
        "storm" | "glass_storm" => "glass_storm".into(),
        "thin" | "granary_thin" => "granary_thin".into(),
        "seal" | "seal_remelted" => "seal_remelted".into(),
        "restless" | "banner_restless" => "banner_restless".into(),
        "creed" | "whispered_creed" => "whispered_creed".into(),
        other => other.to_string(),
    }
}

fn canonical_policy_action(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "ration" | "set_ration" => "set_ration".into(),
        "tax" | "set_tax" => "set_tax".into(),
        "tariff" => "tariff".into(),
        "halt" | "halt_export" => "halt_export".into(),
        "treat" | "apply_treatment" => "apply_treatment".into(),
        "audit" | "dispatch_auditor" => "dispatch_auditor".into(),
        "interval" | "set_report_interval" => "set_report_interval".into(),
        "scribes" | "fund_scribes" => "fund_scribes".into(),
        "recopy" | "recopy_archive" => "recopy_archive".into(),
        "estate" | "fund_estate" => "fund_estate".into(),
        "garrison" | "reinforce_garrison" => "reinforce_garrison".into(),
        "patrol" | "patrol_route" => "patrol_route".into(),
        "intercept" | "intercept_hostile" => "intercept_hostile".into(),
        "inspect" | "inspect_couriers" => "inspect_couriers".into(),
        "repair" | "repair_infra" => "repair_infra".into(),
        "sub" | "subsidize" => "subsidize".into(),
        "healers" | "commission_healers" => "commission_healers".into(),
        "quarantine" => "quarantine".into(),
        "festival" | "sponsor_festival" => "sponsor_festival".into(),
        "plant_reeds" | "reeds" => "plant_reeds".into(),
        "dispatch_supply" | "resupply" => "dispatch_supply".into(),
        "demobilize" | "disband" => "demobilize".into(),
        "prospect" => "prospect".into(),
        "mint" | "mint_coin" => "mint_coin".into(),
        "export_floor" => "export_floor".into(),
        "settle_clearing" => "settle_clearing".into(),
        "levy" | "raise_levy" => "raise_levy".into(),
        "alert" => "alert".into(),
        other => other.to_string(),
    }
}

/// Format a `PolicyAst` into canonical Policy DSL source that round-trips through `parse_policy`.
pub fn format_policy_dsl(ast: &PolicyAst) -> String {
    let mut s = format!(
        "POLICY {} PRIORITY {} COOLDOWN {} SCOPE {}",
        ast.name,
        ast.priority,
        ast.cooldown,
        format_scope(&ast.scope)
    );
    if let Some(cond) = &ast.condition {
        s.push_str(" WHERE ");
        s.push_str(&format_bool_expr(cond));
    }
    s.push_str(" DO ");
    let acts: Vec<String> = ast.actions.iter().map(format_action_call).collect();
    s.push_str(&acts.join(", "));
    s
}

fn format_scope(scope: &ScopeExpr) -> String {
    match scope {
        ScopeExpr::OwnRegions => "own.regions".into(),
        ScopeExpr::OwnSites => "own.sites".into(),
        ScopeExpr::OwnRoutes => "own.routes".into(),
        ScopeExpr::BorderRoutes => "border.routes".into(),
        ScopeExpr::OwnEstates => "own.estates".into(),
        ScopeExpr::OwnArmies => "own.armies".into(),
        ScopeExpr::OwnCaravans => "own.caravans".into(),
        ScopeExpr::OwnArchives => "own.archives".into(),
        ScopeExpr::NamedRegion(name) => format!("region(\"{}\")", escape_dsl_str(name)),
        ScopeExpr::NamedRoute(name) => format!("route(\"{}\")", escape_dsl_str(name)),
        ScopeExpr::NamedSite(name) => format!("site(\"{}\")", escape_dsl_str(name)),
    }
}

fn format_bool_expr(expr: &BoolExpr) -> String {
    match expr {
        BoolExpr::Or(a, b) => format!("({} OR {})", format_bool_expr(a), format_bool_expr(b)),
        BoolExpr::And(a, b) => format!("({} AND {})", format_bool_expr(a), format_bool_expr(b)),
        BoolExpr::Not(inner) => format!("NOT ({})", format_bool_expr(inner)),
        BoolExpr::Compare { metric, op, value } => {
            let op_s = match op {
                CompOp::Lt => "<",
                CompOp::Le => "<=",
                CompOp::Gt => ">",
                CompOp::Ge => ">=",
                CompOp::Eq => "==",
                CompOp::Ne => "!=",
            };
            format!("{metric} {op_s} {}", format_value_lit(value))
        }
        BoolExpr::Predicate { name, args } => {
            let a: Vec<String> = args.iter().map(format_arg).collect();
            format!("{name}({})", a.join(", "))
        }
    }
}

fn format_action_call(act: &ActionCall) -> String {
    let a: Vec<String> = act.args.iter().map(format_arg).collect();
    format!("{}({})", act.name, a.join(", "))
}

fn format_arg(arg: &Arg) -> String {
    match &arg.name {
        Some(k) => format!("{k}={}", format_value_lit(&arg.value)),
        None => format_value_lit(&arg.value),
    }
}

fn format_value_lit(val: &ValueLit) -> String {
    match val {
        ValueLit::Int(i) => i.to_string(),
        ValueLit::Float(f) => {
            let s = f.to_string();
            if s.contains('.') {
                s
            } else {
                format!("{s}.0")
            }
        }
        ValueLit::Bool(b) => b.to_string(),
        ValueLit::Str(s) => format!("\"{}\"", escape_dsl_str(s)),
        ValueLit::Ident(id) => {
            let safe = !id.is_empty()
                && (id.as_bytes()[0].is_ascii_alphabetic() || id.as_bytes()[0] == b'_')
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == ':');
            if safe {
                id.clone()
            } else {
                format!("\"{}\"", escape_dsl_str(id))
            }
        }
    }
}

fn escape_dsl_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

// ---------------------------------------------------------------------------
// Lexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    At,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Comma,
    Dot,
    Colon,
    Bang,
    Question,
    Amp,
    Pipe,
    Plus,
    Minus,
    Slash,
    Hash,
    Arrow, // -> or =>
    Eq,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Ident(String),
    Eof,
}

#[derive(Debug, Clone)]
struct SToken {
    kind: Tok,
    col: usize,
}

fn lex_siltlang(input: &str) -> Result<Vec<SToken>, SiltParseError> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut tokens = Vec::new();

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let col = i + 1;
        match c {
            '@' => {
                tokens.push(SToken { kind: Tok::At, col });
                i += 1;
            }
            '[' => {
                tokens.push(SToken { kind: Tok::LBracket, col });
                i += 1;
            }
            ']' => {
                tokens.push(SToken { kind: Tok::RBracket, col });
                i += 1;
            }
            '{' => {
                tokens.push(SToken { kind: Tok::LBrace, col });
                i += 1;
            }
            '}' => {
                tokens.push(SToken { kind: Tok::RBrace, col });
                i += 1;
            }
            '(' => {
                tokens.push(SToken { kind: Tok::LParen, col });
                i += 1;
            }
            ')' => {
                tokens.push(SToken { kind: Tok::RParen, col });
                i += 1;
            }
            ',' => {
                tokens.push(SToken { kind: Tok::Comma, col });
                i += 1;
            }
            ':' => {
                tokens.push(SToken { kind: Tok::Colon, col });
                i += 1;
            }
            '?' => {
                tokens.push(SToken { kind: Tok::Question, col });
                i += 1;
            }
            '+' => {
                tokens.push(SToken { kind: Tok::Plus, col });
                i += 1;
            }
            '/' => {
                tokens.push(SToken { kind: Tok::Slash, col });
                i += 1;
            }
            '#' => {
                tokens.push(SToken { kind: Tok::Hash, col });
                i += 1;
            }
            '&' => {
                if i + 1 < chars.len() && chars[i + 1] == '&' {
                    i += 2;
                } else {
                    i += 1;
                }
                tokens.push(SToken { kind: Tok::Amp, col });
            }
            '|' => {
                if i + 1 < chars.len() && chars[i + 1] == '|' {
                    i += 2;
                } else {
                    i += 1;
                }
                tokens.push(SToken { kind: Tok::Pipe, col });
            }
            '!' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(SToken { kind: Tok::Ne, col });
                    i += 2;
                } else {
                    tokens.push(SToken { kind: Tok::Bang, col });
                    i += 1;
                }
            }
            '=' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(SToken { kind: Tok::EqEq, col });
                    i += 2;
                } else if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(SToken { kind: Tok::Arrow, col });
                    i += 2;
                } else {
                    tokens.push(SToken { kind: Tok::Eq, col });
                    i += 1;
                }
            }
            '<' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(SToken { kind: Tok::Le, col });
                    i += 2;
                } else {
                    tokens.push(SToken { kind: Tok::Lt, col });
                    i += 1;
                }
            }
            '>' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    tokens.push(SToken { kind: Tok::Ge, col });
                    i += 2;
                } else {
                    tokens.push(SToken { kind: Tok::Gt, col });
                    i += 1;
                }
            }
            '-' => {
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(SToken { kind: Tok::Arrow, col });
                    i += 2;
                } else if i + 1 < chars.len()
                    && (chars[i + 1].is_ascii_digit()
                        || (chars[i + 1] == '.'
                            && i + 2 < chars.len()
                            && chars[i + 2].is_ascii_digit()))
                {
                    let (tok, next_i) = lex_number(&chars, i, col)?;
                    tokens.push(tok);
                    i = next_i;
                } else {
                    tokens.push(SToken { kind: Tok::Minus, col });
                    i += 1;
                }
            }
            '.' => {
                if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                    let (tok, next_i) = lex_number(&chars, i, col)?;
                    tokens.push(tok);
                    i = next_i;
                } else {
                    tokens.push(SToken { kind: Tok::Dot, col });
                    i += 1;
                }
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch == quote {
                        i += 1;
                        closed = true;
                        break;
                    }
                    if ch == '\\' && i + 1 < chars.len() {
                        i += 1;
                        s.push(chars[i]);
                        i += 1;
                        continue;
                    }
                    s.push(ch);
                    i += 1;
                }
                if !closed {
                    return Err(SiltParseError {
                        col,
                        message: "unterminated string literal".into(),
                    });
                }
                tokens.push(SToken { kind: Tok::Str(s), col });
            }
            ch if ch.is_ascii_digit() => {
                let (tok, next_i) = lex_number(&chars, i, col)?;
                tokens.push(tok);
                i = next_i;
            }
            ch if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' => {
                let mut ident = String::new();
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$')
                {
                    ident.push(chars[i]);
                    i += 1;
                }
                let kind = match ident.as_str() {
                    "true" | "TRUE" => Tok::Bool(true),
                    "false" | "FALSE" => Tok::Bool(false),
                    _ => Tok::Ident(ident),
                };
                tokens.push(SToken { kind, col });
            }
            other => {
                return Err(SiltParseError {
                    col,
                    message: format!("unexpected character '{other}'"),
                });
            }
        }
    }

    tokens.push(SToken {
        kind: Tok::Eof,
        col: chars.len() + 1,
    });
    Ok(tokens)
}

fn lex_number(chars: &[char], start: usize, col: usize) -> Result<(SToken, usize), SiltParseError> {
    let mut i = start;
    let mut buf = String::new();
    let mut is_float = false;

    if chars[i] == '-' {
        buf.push('-');
        i += 1;
    }
    if i < chars.len() && chars[i] == '.' {
        buf.push('0');
        buf.push('.');
        is_float = true;
        i += 1;
    }
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            buf.push(chars[i]);
            i += 1;
        } else if chars[i] == '.' && !is_float && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()
        {
            is_float = true;
            buf.push('.');
            i += 1;
        } else {
            break;
        }
    }
    if is_float {
        let f = buf.parse::<f64>().map_err(|_| SiltParseError {
            col,
            message: format!("invalid float literal '{buf}'"),
        })?;
        Ok((SToken { kind: Tok::Float(f), col }, i))
    } else {
        let n = buf.parse::<i64>().map_err(|_| SiltParseError {
            col,
            message: format!("invalid integer literal '{buf}'"),
        })?;
        Ok((SToken { kind: Tok::Int(n), col }, i))
    }
}

// ---------------------------------------------------------------------------
// Recursive-descent parser
// ---------------------------------------------------------------------------

struct SiltParser {
    tokens: Vec<SToken>,
    pos: usize,
}

impl SiltParser {
    fn peek(&self) -> &SToken {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_at(&self, offset: usize) -> Option<&SToken> {
        self.tokens.get(self.pos + offset)
    }

    fn advance(&mut self) -> SToken {
        let t = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }

    fn expect(&mut self, expected: Tok, label: &str) -> Result<SToken, SiltParseError> {
        let t = self.peek().clone();
        if t.kind == expected {
            self.advance();
            Ok(t)
        } else {
            Err(SiltParseError {
                col: t.col,
                message: format!("expected {label}, found {:?}", t.kind),
            })
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<String, SiltParseError> {
        let t = self.peek().clone();
        if let Tok::Ident(s) = t.kind {
            self.advance();
            Ok(s)
        } else {
            Err(SiltParseError {
                col: t.col,
                message: format!("expected {label}, found {:?}", t.kind),
            })
        }
    }

    fn parse_dotted_ident(&mut self, label: &str) -> Result<String, SiltParseError> {
        let mut s = self.expect_ident(label)?;
        while matches!(self.peek().kind, Tok::Dot)
            && matches!(self.peek_at(1).map(|t| &t.kind), Some(Tok::Ident(_)))
        {
            self.advance(); // '.'
            let seg = self.expect_ident("field segment")?;
            s.push('.');
            s.push_str(&seg);
        }
        Ok(s)
    }

    fn parse_slug_ident(&mut self, label: &str) -> Result<String, SiltParseError> {
        let mut s = self.expect_ident(label)?;
        while matches!(self.peek().kind, Tok::Minus)
            && matches!(self.peek_at(1).map(|t| &t.kind), Some(Tok::Ident(_) | Tok::Int(_)))
        {
            self.advance(); // '-'
            s.push('-');
            match self.advance().kind {
                Tok::Ident(seg) => s.push_str(&seg),
                Tok::Int(n) => s.push_str(&n.to_string()),
                _ => unreachable!(),
            }
        }
        Ok(s)
    }

    fn parse_stmt(&mut self) -> Result<SiltStmt, SiltParseError> {
        // 1. Standing policy shorthand: `p:<name> ...`
        if matches!(&self.peek().kind, Tok::Ident(id) if id.eq_ignore_ascii_case("p"))
            && matches!(self.peek_at(1).map(|t| &t.kind), Some(Tok::Colon))
        {
            return self.parse_policy_stmt();
        }

        // 2. APL reduction: `+/`, `</`, `>/`, `avg/`, `#/`
        if let Some(op) = self.try_consume_reduce_op() {
            let selector = self.parse_selector()?;
            let field = if matches!(self.peek().kind, Tok::Dot) {
                self.advance();
                Some(self.parse_dotted_ident("field name")?)
            } else {
                None
            };
            if op != ReduceOp::Count && field.is_none() {
                return Err(SiltParseError {
                    col: self.peek().col,
                    message: "numeric reduction (+/, </, >/, avg/) requires a `.field` suffix (e.g. `+/ @r[own].food`)"
                        .into(),
                });
            }
            return Ok(SiltStmt::Reduce {
                op,
                selector,
                field,
            });
        }

        // 2b. Selector-less sovereign immediate action: `! debase(0.15)` or bare `borrow(300)`
        if matches!(self.peek().kind, Tok::Bang) {
            self.advance();
            let mut actions = vec![self.parse_silt_action()?];
            while matches!(self.peek().kind, Tok::Comma) {
                self.advance();
                actions.push(self.parse_silt_action()?);
            }
            return Ok(SiltStmt::Action {
                selector: Selector {
                    collection: Collection::Currency,
                    filter: None,
                },
                actions,
            });
        }
        if let Tok::Ident(ref id) = self.peek().kind {
            if matches!(
                id.to_ascii_lowercase().as_str(),
                "debase"
                    | "borrow"
                    | "repay"
                    | "default"
                    | "subsidize"
                    | "sub"
                    | "incite_revolt"
                    | "revolt"
                    | "petition_sanctuary"
                    | "sanctuary"
                    | "abdicate"
                    | "hire_mercs"
                    | "hire"
                    | "build"
                    | "zone"
                    | "charter"
                    | "adopt_codex"
                    | "adopt"
                    | "plant_reeds"
                    | "commission_healers"
                    | "healers"
                    | "quarantine"
                    | "sponsor_festival"
                    | "festival"
                    | "repair"
                    | "repair_infra"
                    | "settle"
                    | "settle_frontier"
                    | "charter_town"
                    | "found_guild"
                    | "guild"
                    | "prototype"
                    | "proto"
                    | "adopt_blueprint"
                    | "raise_levy"
                    | "levy"
                    | "march_levy"
                    | "demobilize"
                    | "disband"
                    | "dispatch_supply"
                    | "resupply"
                    | "scout"
                    | "range"
                    | "build_corridor"
                    | "blaze_road"
                    | "mint_coin"
                    | "mint"
                    | "tariff_good"
                    | "embargo"
                    | "export_floor"
                    | "ship_good"
                    | "ship"
                    | "future"
                    | "speculate"
                    | "ration"
                    | "set_ration"
                    | "prospect"
                    | "claim_seam"
                    | "claim_land"
                    | "renounce_claim"
                    | "cede_claim"
                    | "land_rights"
                    | "found_city"
                    | "found_fob"
                    | "extend_credit"
                    | "call_loan"
                    | "settle_clearing"
                    | "license_blueprint"
                    | "dossier"
                    | "promise"
                    | "reform_institutions"
                    | "reform"
                    | "charter_bank"
                    | "build_dam"
                    | "breach_dam"
                    | "enact_edict"
                    | "upgrade_corridor"
                    | "respond_petition"
                    | "answer_petition"
                    | "reply_petition"
            ) {
                let mut actions = vec![self.parse_silt_action()?];
                while matches!(self.peek().kind, Tok::Comma) {
                    self.advance();
                    actions.push(self.parse_silt_action()?);
                }
                return Ok(SiltStmt::Action {
                    selector: Selector {
                        collection: Collection::Currency,
                        filter: None,
                    },
                    actions,
                });
            }
        }

        // 3. Selector-led statement: Query, Projection, or Immediate Action
        let selector = self.parse_selector()?;
        match self.peek().kind {
            Tok::Bang => {
                self.advance();
                let mut actions = vec![self.parse_silt_action()?];
                while matches!(self.peek().kind, Tok::Comma) {
                    self.advance();
                    actions.push(self.parse_silt_action()?);
                }
                Ok(SiltStmt::Action { selector, actions })
            }
            Tok::LBrace => {
                self.advance();
                let mut fields = Vec::new();
                while matches!(self.peek().kind, Tok::Comma) {
                    self.advance();
                }
                while !matches!(self.peek().kind, Tok::RBrace | Tok::Eof) {
                    fields.push(self.parse_dotted_ident("projection field")?);
                    if matches!(self.peek().kind, Tok::Comma) {
                        while matches!(self.peek().kind, Tok::Comma) {
                            self.advance();
                        }
                    } else {
                        break;
                    }
                }
                self.expect(Tok::RBrace, "'}'")?;
                Ok(SiltStmt::Query { selector, fields })
            }
            Tok::Dot => {
                self.advance();
                let field = self.parse_dotted_ident("projection field")?;
                Ok(SiltStmt::Query {
                    selector,
                    fields: vec![field],
                })
            }
            Tok::Eof => Ok(SiltStmt::Query {
                selector,
                fields: Vec::new(),
            }),
            _ => {
                let t = self.peek();
                Err(SiltParseError {
                    col: t.col,
                    message: format!(
                        "expected `{{fields}}`, `.field`, or `! action` after selector, found {:?}",
                        t.kind
                    ),
                })
            }
        }
    }

    fn try_consume_reduce_op(&mut self) -> Option<ReduceOp> {
        let is_slash_next = matches!(self.peek_at(1).map(|t| &t.kind), Some(Tok::Slash));
        if !is_slash_next {
            return None;
        }
        let op = match &self.peek().kind {
            Tok::Plus => Some(ReduceOp::Sum),
            Tok::Lt => Some(ReduceOp::Min),
            Tok::Gt => Some(ReduceOp::Max),
            Tok::Hash => Some(ReduceOp::Count),
            Tok::Ident(s) if s.eq_ignore_ascii_case("avg") => Some(ReduceOp::Avg),
            _ => None,
        }?;
        self.advance();
        self.advance();
        Some(op)
    }

    fn looks_like_curly_filter(&self) -> bool {
        if !matches!(self.peek().kind, Tok::LBrace) {
            return false;
        }
        let mut depth = 0usize;
        let mut i = self.pos;
        let mut has_filter_tok = false;
        while i < self.tokens.len() {
            match self.tokens[i].kind {
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let next_is_followup = matches!(
                            self.tokens.get(i + 1).map(|t| &t.kind),
                            Some(Tok::LBrace | Tok::Bang | Tok::Dot)
                        );
                        return has_filter_tok || next_is_followup;
                    }
                }
                Tok::Eq
                | Tok::EqEq
                | Tok::Ne
                | Tok::Lt
                | Tok::Le
                | Tok::Gt
                | Tok::Ge
                | Tok::Amp
                | Tok::Pipe
                | Tok::Question
                | Tok::Bang
                | Tok::Colon
                | Tok::LParen => {
                    if depth == 1 {
                        has_filter_tok = true;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        false
    }

    fn parse_selector(&mut self) -> Result<Selector, SiltParseError> {
        self.expect(Tok::At, "'@' collection prefix")?;
        let col_tok = self.peek().clone();
        let tag = self.expect_ident(
            "collection tag (r, s, e, c, a, k, o, t, arc, p, m, cur, d, policy, fsm, bio, seam, herd, work, skill, mastery, tech, grid, ideol, levy, supply, scout, contact, goods, clearing, futures, convoy, land, dispute, pioneer, river, credit, house)",
        )?;
        let Some(collection) = Collection::from_tag(&tag) else {
            return Err(SiltParseError {
                col: col_tok.col,
                message: format!(
                    "unknown collection '@{tag}' (valid: @r, @s, @e, @c, @a, @k, @o, @t, @arc, @p, @m, @cur, @d, @policy, @fsm, @bio, @seam, @herd, @work, @skill, @mastery, @tech, @grid, @ideol, @levy, @supply, @scout, @contact, @goods, @clearing, @futures, @convoy, @land, @dispute, @pioneer, @river, @credit, @house)"
                ),
            });
        };
        let filter = if matches!(self.peek().kind, Tok::LBracket) {
            self.advance();
            let expr = if matches!(self.peek().kind, Tok::RBracket) {
                None
            } else {
                Some(self.parse_filter_or()?)
            };
            self.expect(Tok::RBracket, "']'")?;
            expr
        } else if self.looks_like_curly_filter() {
            self.advance(); // '{'
            let expr = if matches!(self.peek().kind, Tok::RBrace) {
                None
            } else {
                Some(self.parse_filter_or()?)
            };
            self.expect(Tok::RBrace, "'}'")?;
            expr
        } else {
            None
        };
        Ok(Selector { collection, filter })
    }

    fn parse_filter_or(&mut self) -> Result<FilterExpr, SiltParseError> {
        let mut lhs = self.parse_filter_and()?;
        while matches!(self.peek().kind, Tok::Pipe) {
            self.advance();
            let rhs = self.parse_filter_and()?;
            lhs = FilterExpr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_filter_and(&mut self) -> Result<FilterExpr, SiltParseError> {
        let mut lhs = self.parse_filter_not()?;
        while matches!(self.peek().kind, Tok::Amp) {
            self.advance();
            let rhs = self.parse_filter_not()?;
            lhs = FilterExpr::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_filter_not(&mut self) -> Result<FilterExpr, SiltParseError> {
        if matches!(self.peek().kind, Tok::Bang) {
            self.advance();
            let inner = self.parse_filter_not()?;
            return Ok(FilterExpr::Not(Box::new(inner)));
        }
        self.parse_filter_atom()
    }

    fn parse_filter_atom(&mut self) -> Result<FilterExpr, SiltParseError> {
        match self.peek().kind.clone() {
            Tok::LParen => {
                self.advance();
                let inner = self.parse_filter_or()?;
                self.expect(Tok::RParen, "')'")?;
                Ok(inner)
            }
            Tok::Question => {
                self.advance();
                let mut sym = self.expect_ident("symptom name")?;
                // Allow `?sym:soil_crust_white`
                if sym.eq_ignore_ascii_case("sym") && matches!(self.peek().kind, Tok::Colon) {
                    self.advance();
                    sym = self.expect_ident("symptom name")?;
                }
                if sym.eq_ignore_ascii_case("contra") {
                    return Ok(FilterExpr::Contradicted(None));
                }
                Ok(FilterExpr::Symptom(canonical_symptom(&sym)))
            }
            Tok::Ident(_) => {
                let start_col = self.peek().col;
                let ident = self.parse_dotted_ident("filter predicate or metric")?;
                let lower = ident.to_ascii_lowercase();

                if lower == "own" {
                    return Ok(FilterExpr::Own);
                }

                if lower == "contra" || lower == "contradicted" {
                    if matches!(self.peek().kind, Tok::LParen) {
                        self.advance();
                        let field = match self.advance().kind {
                            Tok::Str(s) => s,
                            Tok::Ident(s) => {
                                let mut full = s;
                                while matches!(self.peek().kind, Tok::Dot) {
                                    self.advance();
                                    full.push('.');
                                    full.push_str(&self.expect_ident("field segment")?);
                                }
                                full
                            }
                            other => {
                                return Err(SiltParseError {
                                    col: start_col,
                                    message: format!("expected field name in contra(...), got {other:?}"),
                                });
                            }
                        };
                        self.expect(Tok::RParen, "')'")?;
                        return Ok(FilterExpr::Contradicted(Some(canonical_metric(&field))));
                    }
                    return Ok(FilterExpr::Contradicted(None));
                }

                if lower == "unknown" || lower == "blind" {
                    self.expect(Tok::LParen, "'('")?;
                    let field = match self.peek().kind.clone() {
                        Tok::Str(s) => {
                            self.advance();
                            s
                        }
                        _ => self.parse_dotted_ident("field name")?,
                    };
                    self.expect(Tok::RParen, "')'")?;
                    return Ok(FilterExpr::Unknown(canonical_metric(&field)));
                }

                if lower == "border" {
                    if matches!(self.peek().kind, Tok::Colon) {
                        self.advance();
                        let target = match self.advance() {
                            SToken { kind: Tok::Ident(s), .. } => s,
                            SToken { kind: Tok::Str(s), .. } => s,
                            SToken { kind: Tok::Int(n), .. } if n >= 0 => format!("e{n}"),
                            other => {
                                return Err(SiltParseError {
                                    col: other.col,
                                    message: format!(
                                        "expected actor id/name after `border:`, found {:?}",
                                        other.kind
                                    ),
                                });
                            }
                        };
                        return Ok(FilterExpr::Border(target));
                    }
                    return Ok(FilterExpr::BorderAny);
                }

                if lower == "id" && matches!(self.peek().kind, Tok::Eq | Tok::EqEq) {
                    self.advance();
                    let eid = self.parse_entity_id_val()?;
                    return Ok(FilterExpr::Id(eid));
                }

                // Comparison: `<metric> <op> <value>`
                let op = match self.peek().kind {
                    Tok::Lt => Some(CompOp::Lt),
                    Tok::Le => Some(CompOp::Le),
                    Tok::Gt => Some(CompOp::Gt),
                    Tok::Ge => Some(CompOp::Ge),
                    Tok::Eq | Tok::EqEq => Some(CompOp::Eq),
                    Tok::Ne => Some(CompOp::Ne),
                    _ => None,
                };
                if let Some(op) = op {
                    self.advance();
                    let value = self.parse_value_lit()?;
                    return Ok(FilterExpr::Compare {
                        metric: ident,
                        op,
                        value,
                    });
                }

                // Bare boolean flags (e.g., `@k[unread]`, `@k[read]`, `@k[intercepted]`, `@o[alive]`, `@cur[frozen]`, `@supply[returning]`, `@futures[settled]`)
                if matches!(
                    lower.as_str(),
                    "unread" | "read" | "intercepted" | "alive" | "frozen" | "returning" | "settled"
                ) {
                    return Ok(FilterExpr::BoolFlag(lower));
                }

                Err(SiltParseError {
                    col: start_col,
                    message: format!(
                        "expected comparison operator (<, <=, >, >=, =, !=) after '{ident}'"
                    ),
                })
            }
            other => Err(SiltParseError {
                col: self.peek().col,
                message: format!("unexpected token in filter: {other:?}"),
            }),
        }
    }

    fn parse_entity_id_val(&mut self) -> Result<EntityId, SiltParseError> {
        let t = self.advance();
        match t.kind {
            Tok::Int(n) if n >= 0 => Ok(EntityId(n as u64)),
            Tok::Ident(s) | Tok::Str(s) => parse_entity_str(&s).ok_or_else(|| SiltParseError {
                col: t.col,
                message: format!("invalid entity id '{s}' (expected e.g. e5 or 5)"),
            }),
            other => Err(SiltParseError {
                col: t.col,
                message: format!("expected entity id (e.g. e5 or 5), found {other:?}"),
            }),
        }
    }

    fn parse_silt_action(&mut self) -> Result<SiltAction, SiltParseError> {
        let raw_name = self.expect_ident("action name")?;
        let name = if raw_name.eq_ignore_ascii_case("ration") {
            "set_ration".to_string()
        } else {
            raw_name
        };
        let args = if matches!(self.peek().kind, Tok::LParen) {
            self.parse_arg_list()?
        } else {
            Vec::new()
        };
        Ok(SiltAction { name, args })
    }

    fn parse_policy_stmt(&mut self) -> Result<SiltStmt, SiltParseError> {
        self.advance(); // 'p'
        self.expect(Tok::Colon, "':'")?;
        let raw_name = self.parse_slug_ident("policy name")?;
        let name = raw_name.replace('-', "_");

        // Optional removal shorthand: `p:<name> rm`
        if matches!(&self.peek().kind, Tok::Ident(s) if matches!(s.to_ascii_lowercase().as_str(), "rm" | "del" | "delete"))
        {
            self.advance();
            return Ok(SiltStmt::PolicyRemove { name });
        }

        let mut priority: u32 = 15;
        let mut cooldown: u64 = 10;

        while let Tok::Ident(k) = self.peek().kind.clone() {
            let kl = k.to_ascii_lowercase();
            if kl == "prio" || kl == "priority" {
                self.advance();
                self.expect(Tok::Eq, "'='")?;
                priority = self.expect_u64("prio")? as u32;
            } else if kl == "cd" || kl == "cooldown" {
                self.advance();
                self.expect(Tok::Eq, "'='")?;
                cooldown = self.expect_u64("cd")?;
            } else {
                break;
            }
        }

        let selector = self.parse_selector()?;
        self.expect(Tok::Arrow, "'->'")?;

        let mut actions = vec![self.parse_policy_action_item()?];
        while matches!(self.peek().kind, Tok::Comma) {
            self.advance();
            actions.push(self.parse_policy_action_item()?);
        }

        let (scope, condition) = compile_selector_to_policy(&selector)?;
        let ast = PolicyAst {
            name,
            priority,
            cooldown,
            scope,
            condition,
            actions,
        };
        let canonical = format_policy_dsl(&ast);
        Ok(SiltStmt::PolicySet { ast, canonical })
    }

    fn parse_policy_action_item(&mut self) -> Result<ActionCall, SiltParseError> {
        // Alert shorthand: `!H:tag` | `!M:tag` | `!L:tag`
        if matches!(self.peek().kind, Tok::Bang) {
            self.advance();
            let sev_tok = self.peek().clone();
            let sev_raw = self.expect_ident("alert severity (H, M, L)")?;
            let sev = match sev_raw.to_ascii_uppercase().as_str() {
                "H" | "HIGH" => "HIGH",
                "M" | "MED" | "MEDIUM" => "MED",
                "L" | "LOW" => "LOW",
                _ => {
                    return Err(SiltParseError {
                        col: sev_tok.col,
                        message: format!(
                            "unknown alert severity '!{sev_raw}' (expected !H:tag, !M:tag, or !L:tag)"
                        ),
                    });
                }
            };
            self.expect(Tok::Colon, "':' after alert severity")?;
            let tag = match self.peek().kind.clone() {
                Tok::Str(s) => {
                    self.advance();
                    s
                }
                _ => self.parse_slug_ident("alert tag")?,
            };
            return Ok(ActionCall {
                name: "alert".into(),
                args: vec![
                    Arg {
                        name: None,
                        value: ValueLit::Ident(sev.into()),
                    },
                    Arg {
                        name: None,
                        value: ValueLit::Str(tag),
                    },
                ],
            });
        }

        let raw_name = self.expect_ident("policy action name")?;
        let args = if matches!(self.peek().kind, Tok::LParen) {
            self.parse_arg_list()?
        } else {
            Vec::new()
        };
        Ok(ActionCall {
            name: canonical_policy_action(&raw_name),
            args,
        })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Arg>, SiltParseError> {
        self.expect(Tok::LParen, "'('")?;
        let mut args = Vec::new();
        if !matches!(self.peek().kind, Tok::RParen) {
            loop {
                args.push(self.parse_arg()?);
                if matches!(self.peek().kind, Tok::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect(Tok::RParen, "')'")?;
        Ok(args)
    }

    fn parse_arg(&mut self) -> Result<Arg, SiltParseError> {
        if let Tok::Ident(ref name) = self.peek().kind {
            if matches!(self.peek_at(1).map(|t| &t.kind), Some(Tok::Eq)) {
                let key = name.clone();
                self.advance();
                self.advance();
                let value = self.parse_value_lit()?;
                return Ok(Arg {
                    name: Some(key),
                    value,
                });
            }
        }
        let value = self.parse_value_lit()?;
        Ok(Arg { name: None, value })
    }

    fn parse_value_lit(&mut self) -> Result<ValueLit, SiltParseError> {
        let t = self.advance();
        match t.kind {
            Tok::Int(i) => Ok(ValueLit::Int(i)),
            Tok::Float(f) => Ok(ValueLit::Float(f)),
            Tok::Bool(b) => Ok(ValueLit::Bool(b)),
            Tok::Str(s) => Ok(ValueLit::Str(s)),
            Tok::Ident(mut s) => {
                while matches!(self.peek().kind, Tok::Colon)
                    && matches!(
                        self.peek_at(1).map(|tok| &tok.kind),
                        Some(Tok::Ident(_) | Tok::Int(_))
                    )
                {
                    self.advance(); // ':'
                    s.push(':');
                    match self.advance().kind {
                        Tok::Ident(seg) => s.push_str(&seg),
                        Tok::Int(n) => s.push_str(&n.to_string()),
                        _ => unreachable!(),
                    }
                }
                Ok(ValueLit::Ident(s))
            }
            other => Err(SiltParseError {
                col: t.col,
                message: format!("expected literal value, found {other:?}"),
            }),
        }
    }

    fn expect_u64(&mut self, label: &str) -> Result<u64, SiltParseError> {
        let t = self.advance();
        if let Tok::Int(n) = t.kind {
            if n >= 0 {
                return Ok(n as u64);
            }
        }
        Err(SiltParseError {
            col: t.col,
            message: format!("expected non-negative integer for {label}, found {:?}", t.kind),
        })
    }
}

pub fn parse_entity_str(raw: &str) -> Option<EntityId> {
    let trimmed = raw.trim();
    let num = trimmed
        .strip_prefix('e')
        .or_else(|| trimmed.strip_prefix('E'))
        .unwrap_or(trimmed);
    num.parse::<u64>().ok().map(EntityId)
}

fn flatten_and<'a>(expr: &'a FilterExpr, out: &mut Vec<&'a FilterExpr>) {
    if let FilterExpr::And(a, b) = expr {
        flatten_and(a, out);
        flatten_and(b, out);
    } else {
        out.push(expr);
    }
}

fn compile_selector_to_policy(
    sel: &Selector,
) -> Result<(ScopeExpr, Option<BoolExpr>), SiltParseError> {
    let mut conjuncts: Vec<&FilterExpr> = Vec::new();
    if let Some(f) = &sel.filter {
        flatten_and(f, &mut conjuncts);
    }

    let mut named_id: Option<EntityId> = None;
    let mut has_border = false;
    for c in &conjuncts {
        match c {
            FilterExpr::Id(eid) if named_id.is_none() => named_id = Some(*eid),
            FilterExpr::BorderAny | FilterExpr::Border(_) => has_border = true,
            _ => {}
        }
    }

    let scope = match sel.collection {
        Collection::Regions => match named_id {
            Some(eid) => ScopeExpr::NamedRegion(eid.to_string()),
            None => ScopeExpr::OwnRegions,
        },
        Collection::Sites => match named_id {
            Some(eid) => ScopeExpr::NamedSite(eid.to_string()),
            None => ScopeExpr::OwnSites,
        },
        Collection::Routes => match named_id {
            Some(eid) => ScopeExpr::NamedRoute(eid.to_string()),
            None if has_border => ScopeExpr::BorderRoutes,
            None => ScopeExpr::OwnRoutes,
        },
        Collection::Estates => ScopeExpr::OwnEstates,
        Collection::Armies => ScopeExpr::OwnArmies,
        Collection::Caravans => ScopeExpr::OwnCaravans,
        Collection::Archives => ScopeExpr::OwnArchives,
        Collection::Couriers
        | Collection::Officials
        | Collection::Pops
        | Collection::Markets
        | Collection::Currency
        | Collection::Districts
        | Collection::Fsms
        | Collection::Biosphere
        | Collection::Seams
        | Collection::Herds
        | Collection::Workplaces
        | Collection::Skills
        | Collection::Techs
        | Collection::Grids
        | Collection::Ideologies
        | Collection::Levies
        | Collection::Supplies
        | Collection::Scouts
        | Collection::Contacts
        | Collection::Goods
        | Collection::Clearing
        | Collection::Futures
        | Collection::Convoys
        | Collection::Land
        | Collection::Pioneers
        | Collection::Rivers
        | Collection::Credits
        | Collection::Households
        | Collection::Policies
        | Collection::Disputes
        | Collection::Mastery
        | Collection::Tom
        | Collection::Clio
        | Collection::Banks
        | Collection::Edicts
        | Collection::Petitions => {
            return Err(SiltParseError {
                col: 1,
                message: format!(
                    "standing policies cannot target {} (use @r, @s, @e, @t, @a, @c, or @arc)",
                    sel.collection.tag()
                ),
            });
        }
    };

    let mut compiled_parts: Vec<BoolExpr> = Vec::new();
    let mut consumed_id = false;
    for c in conjuncts {
        match c {
            FilterExpr::Own => continue,
            FilterExpr::BorderAny if matches!(scope, ScopeExpr::BorderRoutes) => continue,
            FilterExpr::Id(_)
                if !consumed_id
                    && matches!(
                        scope,
                        ScopeExpr::NamedRegion(_)
                            | ScopeExpr::NamedRoute(_)
                            | ScopeExpr::NamedSite(_)
                    ) =>
            {
                consumed_id = true;
                continue;
            }
            other => {
                compiled_parts.push(compile_filter_expr(other)?);
            }
        }
    }

    let condition = compiled_parts
        .into_iter()
        .reduce(|acc, item| BoolExpr::And(Box::new(acc), Box::new(item)));

    Ok((scope, condition))
}

fn compile_filter_expr(expr: &FilterExpr) -> Result<BoolExpr, SiltParseError> {
    match expr {
        FilterExpr::And(a, b) => Ok(BoolExpr::And(
            Box::new(compile_filter_expr(a)?),
            Box::new(compile_filter_expr(b)?),
        )),
        FilterExpr::Or(a, b) => Ok(BoolExpr::Or(
            Box::new(compile_filter_expr(a)?),
            Box::new(compile_filter_expr(b)?),
        )),
        FilterExpr::Not(inner) => Ok(BoolExpr::Not(Box::new(compile_filter_expr(inner)?))),
        FilterExpr::Compare { metric, op, value } => Ok(BoolExpr::Compare {
            metric: canonical_metric(metric),
            op: *op,
            value: value.clone(),
        }),
        FilterExpr::Symptom(sym) => Ok(BoolExpr::Predicate {
            name: "has_symptom".into(),
            args: vec![Arg {
                name: None,
                value: ValueLit::Str(canonical_symptom(sym)),
            }],
        }),
        FilterExpr::Contradicted(field_opt) => Ok(BoolExpr::Predicate {
            name: "is_contradicted".into(),
            args: vec![Arg {
                name: None,
                value: ValueLit::Str(
                    field_opt
                        .as_deref()
                        .map(canonical_metric)
                        .unwrap_or_else(|| "stocks.food".into()),
                ),
            }],
        }),
        FilterExpr::Unknown(field) => Ok(BoolExpr::Predicate {
            name: "is_unknown".into(),
            args: vec![Arg {
                name: None,
                value: ValueLit::Str(canonical_metric(field)),
            }],
        }),
        FilterExpr::Border(target) => Ok(BoolExpr::Predicate {
            name: "border_with".into(),
            args: vec![Arg {
                name: None,
                value: ValueLit::Str(target.clone()),
            }],
        }),
        FilterExpr::Own | FilterExpr::Id(_) | FilterExpr::BorderAny | FilterExpr::BoolFlag(_) => {
            Err(SiltParseError {
                col: 1,
                message: format!(
                    "filter atom `{expr:?}` cannot appear inside a standing policy WHERE clause"
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_policy;
    use crate::validator::PolicySchemaRegistry;

    #[test]
    fn parses_query_projection_and_filters() {
        let prog = "@r[own & (food_d<20 | ?crust) & !contra]{id,name,food_d,unr,sym,ep}";
        let stmts = parse_siltlang(prog).expect("query should parse");
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert!(selector.filter.is_some());
                assert_eq!(fields, &["id", "name", "food_d", "unr", "sym", "ep"]);
            }
            other => panic!("expected Query, got {other:?}"),
        }
    }

    #[test]
    fn parses_all_apl_reductions() {
        let prog = "+/ @r[own].food; </ @r[own].food_d; >/ @r[own].unr; avg/ @r[own].unr; #/ @r[own & unr>.5]";
        let stmts = parse_siltlang(prog).expect("reductions should parse");
        assert_eq!(stmts.len(), 5);
        assert!(matches!(
            &stmts[0],
            SiltStmt::Reduce {
                op: ReduceOp::Sum,
                field: Some(f),
                ..
            } if f == "food"
        ));
        assert!(matches!(
            &stmts[1],
            SiltStmt::Reduce {
                op: ReduceOp::Min,
                field: Some(f),
                ..
            } if f == "food_d"
        ));
        assert!(matches!(
            &stmts[2],
            SiltStmt::Reduce {
                op: ReduceOp::Max,
                field: Some(f),
                ..
            } if f == "unr"
        ));
        assert!(matches!(
            &stmts[3],
            SiltStmt::Reduce {
                op: ReduceOp::Avg,
                field: Some(f),
                ..
            } if f == "unr"
        ));
        assert!(matches!(
            &stmts[4],
            SiltStmt::Reduce {
                op: ReduceOp::Count,
                field: None,
                ..
            }
        ));
    }

    #[test]
    fn parses_batch_immediate_actions() {
        let prog = concat!(
            "@r[id=e5] ! audit; ",
            "@r[id=2] ! exp(silt_leach); ",
            "@r[id=e3] ! spy(watch_route); ",
            "@r[id=e1] ! caravan(to=e2,food=50,salvage=10); ",
            "@o[id=e119] ! purge; ",
            "@a[own] ! march(e4)"
        );
        let stmts = parse_siltlang(prog).expect("batch actions should parse");
        assert_eq!(stmts.len(), 6);

        match &stmts[0] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(5))));
                assert_eq!(actions[0].name, "audit");
            }
            other => panic!("unexpected {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(2))));
                assert_eq!(actions[0].name, "exp");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("silt_leach".into()));
            }
            other => panic!("unexpected {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "caravan");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("to"));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(50));
            }
            other => panic!("unexpected {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Officials);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(119))));
                assert_eq!(actions[0].name, "purge");
            }
            other => panic!("unexpected {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Armies);
                assert_eq!(actions[0].name, "march");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e4".into()));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn compiles_standing_policy_and_roundtrips_through_policy_dsl() {
        let prog = "p:drought prio=20 cd=12 @r[own & (food_d<20 | ?crust)] -> ration(.7), !H:drought";
        let stmts = parse_siltlang(prog).expect("policy shorthand should parse");
        assert_eq!(stmts.len(), 1);
        let SiltStmt::PolicySet { ast, canonical } = &stmts[0] else {
            panic!("expected PolicySet");
        };
        assert_eq!(ast.name, "drought");
        assert_eq!(ast.priority, 20);
        assert_eq!(ast.cooldown, 12);
        assert_eq!(ast.scope, ScopeExpr::OwnRegions);
        assert_eq!(ast.actions.len(), 2);
        assert_eq!(ast.actions[0].name, "set_ration");
        assert_eq!(ast.actions[1].name, "alert");

        // Must validate against PolicySchemaRegistry and round-trip through standard parse_policy!
        let reg = PolicySchemaRegistry::with_core_defaults();
        let rep = reg.validate(ast);
        assert!(rep.valid, "validation errors: {:?}", rep.errors);

        let reparsed = parse_policy(canonical).expect("canonical policy DSL must reparse");
        assert_eq!(&reparsed, ast);
    }

    #[test]
    fn compiles_border_route_policy_and_all_action_aliases() {
        let prog = concat!(
            "p:border_watch @e[border:e115] -> tariff(salvage, .2), inspect(.5), !M:border; ",
            "p:audit_gap prio=25 cd=20 @r[own & (age>12 | gap>.15 | contra)] -> audit(), !H:audit; ",
            "p:civic @r[own & (unr>.5 | her>.5 | loy<.6)] -> tax(.15), treat(silt_leach), scribes(20), estate(peasantry, 25), garrison(90), repair(10), !L:civic"
        );
        let stmts = parse_siltlang(prog).expect("policies should parse");
        assert_eq!(stmts.len(), 3);
        let reg = PolicySchemaRegistry::with_core_defaults();

        for stmt in &stmts {
            let SiltStmt::PolicySet { ast, canonical } = stmt else {
                panic!("expected PolicySet");
            };
            let rep = reg.validate(ast);
            assert!(rep.valid, "policy {} invalid: {:?}", ast.name, rep.errors);
            let reparsed = parse_policy(canonical).expect("canonical DSL must reparse");
            assert_eq!(&reparsed, ast);
        }

        if let SiltStmt::PolicySet { ast, .. } = &stmts[0] {
            assert_eq!(ast.scope, ScopeExpr::BorderRoutes);
        }
    }

    #[test]
    fn parses_agenda_shorthand_and_semicolons() {
        let prog = "ag: doing=stabilize south | why=alkali crust on e2 | next=audit e5; ag: clear; ag: show";
        let stmts = parse_siltlang(prog).expect("agenda stmts should parse");
        assert_eq!(stmts.len(), 3);
        assert_eq!(
            stmts[0],
            SiltStmt::Agenda(AgendaOp::Set {
                doing: Some("stabilize south".into()),
                why: Some("alkali crust on e2".into()),
                next: Some("audit e5".into()),
            })
        );
        assert_eq!(stmts[1], SiltStmt::Agenda(AgendaOp::Clear));
        assert_eq!(stmts[2], SiltStmt::Agenda(AgendaOp::Show));
    }

    #[test]
    fn symptom_aliases_resolve_cleanly() {
        assert_eq!(canonical_symptom("crust"), "soil_crust_white");
        assert_eq!(canonical_symptom("bitter"), "water_bitter");
        assert_eq!(canonical_symptom("haze"), "spore_amber_haze");
        assert_eq!(canonical_symptom("groan"), "sluice_groan");
        assert_eq!(canonical_symptom("thin"), "granary_thin");
        assert_eq!(canonical_symptom("restless"), "banner_restless");
        assert_eq!(canonical_symptom("creed"), "whispered_creed");
        assert_eq!(canonical_symptom("sym:soil_crust_white"), "soil_crust_white");
    }

    #[test]
    fn parses_wave2a_pops_markets_currency_and_monetary_actions() {
        let prog = concat!(
            "@p[mil>0.5]{region,prof,creed,sz}; ",
            "@m[food>2]{id,food,inf}; ",
            "@cur{code,fx,purity,debt}; ",
            "! debase(0.15); borrow(300); ",
            "! repay(200); default; ",
            "! subsidize(e5, food, 50); ",
            "p:sub_food @r[own & $food>2] -> sub(food, 40)"
        );
        let stmts = parse_siltlang(prog).expect("wave2a siltlang should parse");
        assert_eq!(stmts.len(), 9);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Pops);
                assert!(selector.filter.is_some());
                assert_eq!(fields, &["region", "prof", "creed", "sz"]);
            }
            other => panic!("expected @p Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Markets);
                assert!(selector.filter.is_some());
                assert_eq!(fields, &["id", "food", "inf"]);
            }
            other => panic!("expected @m Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(fields, &["code", "fx", "purity", "debt"]);
            }
            other => panic!("expected @cur Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "debase");
                assert_eq!(actions[0].args[0].value, ValueLit::Float(0.15));
            }
            other => panic!("expected debase Action, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "borrow");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(300));
            }
            other => panic!("expected borrow Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "repay");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(200));
            }
            other => panic!("expected repay Action, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "default");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected default Action, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "subsidize");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected subsidize Action, got {other:?}"),
        }
        match &stmts[8] {
            SiltStmt::PolicySet { ast, canonical } => {
                assert_eq!(ast.name, "sub_food");
                assert_eq!(ast.actions[0].name, "subsidize");
                let reparsed = parse_policy(canonical).expect("canonical policy must reparse");
                assert_eq!(&reparsed, ast);
            }
            other => panic!("expected PolicySet, got {other:?}"),
        }
    }

    #[test]
    fn parses_exile_and_abdicate_actions() {
        let prog = "! incite_revolt(e5); petition_sanctuary(e145); abdicate(\"end\"); @r[id=e5] ! incite_revolt";
        let stmts = parse_siltlang(prog).expect("exile & abdicate siltlang should parse");
        assert_eq!(stmts.len(), 4);

        match &stmts[0] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "incite_revolt");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e5".into()));
            }
            other => panic!("expected incite_revolt Action, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "petition_sanctuary");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e145".into()));
            }
            other => panic!("expected petition_sanctuary Action, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "abdicate");
                assert_eq!(actions[0].args[0].value, ValueLit::Str("end".into()));
            }
            other => panic!("expected abdicate Action, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(5))));
                assert_eq!(actions[0].name, "incite_revolt");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected region-targeted incite_revolt Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_hire_mercs_actions() {
        let prog = "! hire_mercs(e150, 250, e5); ! hire_mercs(250); hire_mercs(e150, 300); @r[id=e5] ! hire_mercs(250)";
        let stmts = parse_siltlang(prog).expect("hire_mercs siltlang should parse");
        assert_eq!(stmts.len(), 4);

        match &stmts[0] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "hire_mercs");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e150".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(250));
                assert_eq!(actions[0].args[2].value, ValueLit::Ident("e5".into()));
            }
            other => panic!("expected explicit hire_mercs Action, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "hire_mercs");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(250));
            }
            other => panic!("expected autopick hire_mercs Action, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "hire_mercs");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e150".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(300));
            }
            other => panic!("expected bare hire_mercs Action, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(5))));
                assert_eq!(actions[0].name, "hire_mercs");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(250));
            }
            other => panic!("expected region-targeted hire_mercs Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_fsm_mini_ai_and_remove() {
        let prog = concat!(
            "fsm:granary @r[own] init=CALM ",
            ":: CALM: food_d<22 | ?crust -> ration(.75), !M:low => ALERT ",
            ":: ALERT: food_d>=28 -> ration(1.0) => CALM; ",
            "fsm:granary -"
        );
        let stmts = parse_siltlang(prog).expect("fsm mini-ai and remove should parse");
        assert_eq!(stmts.len(), 2);

        match &stmts[0] {
            SiltStmt::FsmSet(fsm) => {
                assert_eq!(fsm.name, "granary");
                assert_eq!(fsm.scope, ScopeExpr::OwnRegions);
                assert_eq!(fsm.init_state, "CALM");
                assert_eq!(fsm.transitions.len(), 2);

                let t0 = &fsm.transitions[0];
                assert_eq!(t0.from_state, "CALM");
                assert_eq!(t0.to_state, "ALERT");
                assert_eq!(t0.actions.len(), 2);
                assert_eq!(t0.actions[0].name, "set_ration");
                assert_eq!(t0.actions[0].args[0].value, ValueLit::Float(0.75));
                assert_eq!(t0.actions[1].name, "alert");
                assert!(matches!(t0.condition, BoolExpr::Or(_, _)));

                let t1 = &fsm.transitions[1];
                assert_eq!(t1.from_state, "ALERT");
                assert_eq!(t1.to_state, "CALM");
                assert_eq!(t1.actions.len(), 1);
                assert_eq!(t1.actions[0].name, "set_ration");
                assert_eq!(
                    t1.condition,
                    BoolExpr::Compare {
                        metric: "reported_food_days".into(),
                        op: CompOp::Ge,
                        value: ValueLit::Int(28),
                    }
                );
            }
            other => panic!("expected FsmSet, got {other:?}"),
        }

        assert_eq!(
            stmts[1],
            SiltStmt::FsmRemove {
                name: "granary".into()
            }
        );

        // Also verify newline-separated clauses and action-less transitions (`->` omitted)
        let multiline = "fsm:watch @r[own] init=CALM\nCALM: food_d<18 => ALERT\nALERT: food_d>=25 -> ration(1.0) => CALM";
        let m_stmt = parse_siltlang_stmt(multiline).expect("multiline fsm should parse");
        match m_stmt {
            SiltStmt::FsmSet(fsm) => {
                assert_eq!(fsm.name, "watch");
                assert_eq!(fsm.transitions.len(), 2);
                assert!(fsm.transitions[0].actions.is_empty());
                assert_eq!(fsm.transitions[0].to_state, "ALERT");
                assert_eq!(fsm.transitions[1].actions[0].name, "set_ration");
            }
            other => panic!("expected FsmSet for multiline, got {other:?}"),
        }
    }

    #[test]
    fn parses_city_building_and_codex_actions() {
        let prog = concat!(
            "@d{region,charter,roads,buildings}; ",
            "@fsm{name,init,triggers}; ",
            "! charter(e5, planned); ",
            "build(granary, e5); ",
            "zone(e5, road, 6, 8); ",
            "adopt_codex(codex_fsm_granary)"
        );
        let stmts = parse_siltlang(prog).expect("city building and codex actions should parse");
        assert_eq!(stmts.len(), 6);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Districts);
                assert_eq!(fields, &["region", "charter", "roads", "buildings"]);
            }
            other => panic!("expected @d Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Fsms);
                assert_eq!(fields, &["name", "init", "triggers"]);
            }
            other => panic!("expected @fsm Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "charter");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e5".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("planned".into()));
            }
            other => panic!("expected charter Action, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "build");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("granary".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e5".into()));
            }
            other => panic!("expected build Action, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "zone");
                assert_eq!(actions[0].args.len(), 4);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e5".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("road".into()));
                assert_eq!(actions[0].args[2].value, ValueLit::Int(6));
                assert_eq!(actions[0].args[3].value, ValueLit::Int(8));
            }
            other => panic!("expected zone Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "adopt_codex");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(
                    actions[0].args[0].value,
                    ValueLit::Ident("codex_fsm_granary".into())
                );
            }
            other => panic!("expected adopt_codex Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_bio_collection_and_steward_civic_orders() {
        let prog = concat!(
            "@bio[own]{id,name,crops,reeds,mycelia,pathogens,pop,sick,mood}; ",
            "! plant_reeds(e1); ",
            "healers(e1); ",
            "quarantine(e1); ",
            "festival(e1); ",
            "@r[id=e5] ! plant_reeds; ",
            "@r[id=e5] ! commission_healers; ",
            "@r[id=e5] ! quarantine; ",
            "@r[id=e5] ! sponsor_festival"
        );
        let stmts = parse_siltlang(prog).expect("@bio and steward civic orders should parse");
        assert_eq!(stmts.len(), 9);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Biosphere);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(
                    fields,
                    &[
                        "id",
                        "name",
                        "crops",
                        "reeds",
                        "mycelia",
                        "pathogens",
                        "pop",
                        "sick",
                        "mood"
                    ]
                );
            }
            other => panic!("expected @bio Query, got {other:?}"),
        }

        for (idx, expected_name) in [
            (1, "plant_reeds"),
            (2, "healers"),
            (3, "quarantine"),
            (4, "festival"),
        ] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, expected_name);
                    assert_eq!(actions[0].args.len(), 1);
                    assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                }
                other => panic!("expected bare/selector-less {expected_name} Action, got {other:?}"),
            }
        }

        for (idx, expected_name) in [
            (5, "plant_reeds"),
            (6, "commission_healers"),
            (7, "quarantine"),
            (8, "sponsor_festival"),
        ] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Regions);
                    assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(5))));
                    assert_eq!(actions[0].name, expected_name);
                    assert!(actions[0].args.is_empty());
                }
                other => panic!("expected region-targeted {expected_name} Action, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_repair_settle_agenda_semicolons_and_curly_fsm_filters() {
        let prog = concat!(
            "@r[id=e1] ! repair(2); ",
            "! repair(e1, 3); ",
            "! settle(e6); ",
            "charter_town(e6); ",
            "ag: doing=reinforce sluice | why=groan persists; dry season prep | extra note | next=audit e5; ",
            "@fsm[name=steward]{name,init,states}; ",
            "@fsm{name=steward}{name,states}; ",
            "@fsm{name=steward}"
        );
        let stmts = parse_siltlang(prog).expect("ergonomic siltlang program should parse");
        assert_eq!(stmts.len(), 8);

        match &stmts[0] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "repair");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(2));
            }
            other => panic!("expected targeted repair Action, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "repair");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(3));
            }
            other => panic!("expected standalone repair Action, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "settle");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e6".into()));
            }
            other => panic!("expected settle Action, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "charter_town");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e6".into()));
            }
            other => panic!("expected charter_town Action, got {other:?}"),
        }
        assert_eq!(
            stmts[4],
            SiltStmt::Agenda(AgendaOp::Set {
                doing: Some("reinforce sluice".into()),
                why: Some("groan persists; dry season prep | extra note".into()),
                next: Some("audit e5".into()),
            })
        );
        for (idx, expected_fields) in [
            (5, vec!["name", "init", "states"]),
            (6, vec!["name", "states"]),
            (7, vec![]),
        ] {
            match &stmts[idx] {
                SiltStmt::Query { selector, fields } => {
                    assert_eq!(selector.collection, Collection::Fsms);
                    assert_eq!(
                        selector.filter,
                        Some(FilterExpr::Compare {
                            metric: "name".into(),
                            op: CompOp::Eq,
                            value: ValueLit::Ident("steward".into()),
                        })
                    );
                    let expected: Vec<String> =
                        expected_fields.into_iter().map(String::from).collect();
                    assert_eq!(fields, &expected);
                }
                other => panic!("expected @fsm filtered Query at idx {idx}, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_seam_and_herd_collections() {
        let prog = concat!(
            "@seam[own]{id,name,kind,x,y,richness,region}; ",
            "@seams[kind=iron]{id,name,tiles}; ",
            "@seam[id=1]{id,name}; ",
            "@herd{id,species,count,x,y}; ",
            "@herds[own]{id,species,count,owner}"
        );
        let stmts = parse_siltlang(prog).expect("@seam and @herd queries should parse");
        assert_eq!(stmts.len(), 5);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Seams);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(
                    fields,
                    &["id", "name", "kind", "x", "y", "richness", "region"]
                );
            }
            other => panic!("expected @seam[own] Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Seams);
                assert_eq!(
                    selector.filter,
                    Some(FilterExpr::Compare {
                        metric: "kind".into(),
                        op: CompOp::Eq,
                        value: ValueLit::Ident("iron".into()),
                    })
                );
                assert_eq!(fields, &["id", "name", "tiles"]);
            }
            other => panic!("expected @seams[kind=iron] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Seams);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(fields, &["id", "name"]);
            }
            other => panic!("expected @seam[id=1] Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Herds);
                assert_eq!(selector.filter, None);
                assert_eq!(fields, &["id", "species", "count", "x", "y"]);
            }
            other => panic!("expected @herd Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Herds);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "species", "count", "owner"]);
            }
            other => panic!("expected @herds[own] Query, got {other:?}"),
        }
    }

    #[test]
    fn parses_work_skill_collections_and_found_guild_actions() {
        let prog = concat!(
            "@work[own]{id,name,kind,workers,output,wage}; ",
            "@works[region=e1]{id,name}; ",
            "@skill{id,code,name,practitioners}; ",
            "@skills[aptitude=wit]{id,code}; ",
            "! found_guild(signal_corps, \"Signal Corps\", e1, wit); ",
            "! guild(salt_alchemists, \"Salt Alchemists\", e2, attunement); ",
            "found_guild(glass_blowers, \"Glass Blowers\", e1, dexterity); ",
            "@r[id=e1] ! found_guild(signal_corps, Signal_Corps, wit)"
        );
        let stmts =
            parse_siltlang(prog).expect("@work, @skill, and found_guild statements should parse");
        assert_eq!(stmts.len(), 8);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Workplaces);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "name", "kind", "workers", "output", "wage"]);
            }
            other => panic!("expected @work[own] Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Workplaces);
                assert_eq!(fields, &["id", "name"]);
            }
            other => panic!("expected @works Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Skills);
                assert_eq!(selector.filter, None);
                assert_eq!(fields, &["id", "code", "name", "practitioners"]);
            }
            other => panic!("expected @skill Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Skills);
                assert_eq!(fields, &["id", "code"]);
            }
            other => panic!("expected @skills Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "found_guild");
                assert_eq!(actions[0].args.len(), 4);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("signal_corps".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Str("Signal Corps".into()));
                assert_eq!(actions[0].args[2].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[3].value, ValueLit::Ident("wit".into()));
            }
            other => panic!("expected standalone found_guild Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "guild");
                assert_eq!(actions[0].args.len(), 4);
            }
            other => panic!("expected guild alias Action, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "found_guild");
                assert_eq!(actions[0].args.len(), 4);
            }
            other => panic!("expected bare found_guild Action, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "found_guild");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("signal_corps".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("Signal_Corps".into()));
                assert_eq!(actions[0].args[2].value, ValueLit::Ident("wit".into()));
            }
            other => panic!("expected region-targeted found_guild Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_tech_grid_collections_and_prototype_actions() {
        let prog = concat!(
            "@tech{id,code,name,domain,watts,grid_watts,eff,rel,rolling,skill,inventor,region,adopted,codex}; ",
            "@techs[own]{id,name,domain}; ",
            "@grid{region,conductor,gen_w,use_w,loss_w,powered,poles}; ",
            "@grids[own]{region,gen_w,powered}; ",
            "! prototype(e1, steam_piston); ",
            "! prototype(e1, heat_vessel:coal:iron, pressure_to_torque:steam:iron); ",
            "@r[id=e1] ! prototype(hydro_dynamo); ",
            "prototype(e1, cart_axle); ",
            "! adopt_blueprint(1, e2); ",
            "! adopt(1, e2); ",
            "@r[id=e2] ! adopt_blueprint(1); ",
            "adopt_blueprint(bp2, e3)"
        );
        let stmts = parse_siltlang(prog)
            .expect("@tech, @grid, prototype, and adopt_blueprint statements should parse");
        assert_eq!(stmts.len(), 12);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Techs);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &[
                        "id",
                        "code",
                        "name",
                        "domain",
                        "watts",
                        "grid_watts",
                        "eff",
                        "rel",
                        "rolling",
                        "skill",
                        "inventor",
                        "region",
                        "adopted",
                        "codex"
                    ]
                );
            }
            other => panic!("expected @tech Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Techs);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "name", "domain"]);
            }
            other => panic!("expected @techs[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Grids);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &["region", "conductor", "gen_w", "use_w", "loss_w", "powered", "poles"]
                );
            }
            other => panic!("expected @grid Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Grids);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["region", "gen_w", "powered"]);
            }
            other => panic!("expected @grids[own] Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "prototype");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("steam_piston".into()));
            }
            other => panic!("expected standalone prototype preset Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "prototype");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(
                    actions[0].args[1].value,
                    ValueLit::Ident("heat_vessel:coal:iron".into())
                );
                assert_eq!(
                    actions[0].args[2].value,
                    ValueLit::Ident("pressure_to_torque:steam:iron".into())
                );
            }
            other => panic!("expected prototype coupler Action, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "prototype");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("hydro_dynamo".into()));
            }
            other => panic!("expected targeted prototype Action, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "prototype");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("cart_axle".into()));
            }
            other => panic!("expected bare prototype Action, got {other:?}"),
        }
        match &stmts[8] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "adopt_blueprint");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e2".into()));
            }
            other => panic!("expected adopt_blueprint Action, got {other:?}"),
        }
        match &stmts[9] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "adopt");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e2".into()));
            }
            other => panic!("expected adopt alias Action, got {other:?}"),
        }
        match &stmts[10] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(2))));
                assert_eq!(actions[0].name, "adopt_blueprint");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
            }
            other => panic!("expected targeted adopt_blueprint Action, got {other:?}"),
        }
        match &stmts[11] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "adopt_blueprint");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("bp2".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e3".into()));
            }
            other => panic!("expected bare adopt_blueprint Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_ideology_levy_supply_and_war_actions() {
        let prog = concat!(
            "@ideol{region,ethos,commons_guild,eco_ind,open_secret,auto_state,weariness,tension,drift}; ",
            "@ideologies[own]{region,ethos,tension}; ",
            "@ideology[id=e1]{region,weariness}; ",
            "@levy{id,name,actor,home,target,status,members,gear,supply,morale,strength,x,y}; ",
            "@levies[own]{id,name,status}; ",
            "@supply{id,levy,actor,origin,mode,rations,returning,intercepted,x,y}; ",
            "@supplies[own]{id,levy,mode,rations}; ",
            "! raise_levy(e1, 8, e2); ",
            "@r[id=e1] ! raise_levy(8, e2); ",
            "levy(e1, 6); ",
            "! march_levy(1, e3); ",
            "march_levy(1, e3); ",
            "@levy[id=1] ! march_levy(e3); ",
            "! demobilize(1); ",
            "disband(1); ",
            "@levy[id=1] ! demobilize; ",
            "! dispatch_supply(1); ",
            "resupply(1); ",
            "@levy[id=1] ! dispatch_supply"
        );
        let stmts = parse_siltlang(prog)
            .expect("@ideol, @levy, @supply, and conflict war actions should parse");
        assert_eq!(stmts.len(), 19);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Ideologies);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &[
                        "region",
                        "ethos",
                        "commons_guild",
                        "eco_ind",
                        "open_secret",
                        "auto_state",
                        "weariness",
                        "tension",
                        "drift",
                    ]
                );
            }
            other => panic!("expected @ideol Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Ideologies);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["region", "ethos", "tension"]);
            }
            other => panic!("expected @ideologies[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Ideologies);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(fields, &["region", "weariness"]);
            }
            other => panic!("expected @ideology[id=e1] Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Levies);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &[
                        "id", "name", "actor", "home", "target", "status", "members", "gear",
                        "supply", "morale", "strength", "x", "y",
                    ]
                );
            }
            other => panic!("expected @levy Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Levies);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "name", "status"]);
            }
            other => panic!("expected @levies[own] Query, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Supplies);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &[
                        "id",
                        "levy",
                        "actor",
                        "origin",
                        "mode",
                        "rations",
                        "returning",
                        "intercepted",
                        "x",
                        "y",
                    ]
                );
            }
            other => panic!("expected @supply Query, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Supplies);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "levy", "mode", "rations"]);
            }
            other => panic!("expected @supplies[own] Query, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "raise_levy");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(8));
                assert_eq!(actions[0].args[2].value, ValueLit::Ident("e2".into()));
            }
            other => panic!("expected ! raise_levy Action, got {other:?}"),
        }
        match &stmts[8] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "raise_levy");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(8));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e2".into()));
            }
            other => panic!("expected targeted raise_levy Action, got {other:?}"),
        }
        match &stmts[9] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "levy");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Int(6));
            }
            other => panic!("expected bare levy alias Action, got {other:?}"),
        }
        match &stmts[10] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "march_levy");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e3".into()));
            }
            other => panic!("expected ! march_levy Action, got {other:?}"),
        }
        match &stmts[11] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "march_levy");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected bare march_levy Action, got {other:?}"),
        }
        match &stmts[12] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Levies);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "march_levy");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e3".into()));
            }
            other => panic!("expected targeted march_levy Action, got {other:?}"),
        }
        match &stmts[13] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "demobilize");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
            }
            other => panic!("expected ! demobilize Action, got {other:?}"),
        }
        match &stmts[14] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "disband");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
            }
            other => panic!("expected bare disband alias Action, got {other:?}"),
        }
        match &stmts[15] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Levies);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "demobilize");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected targeted demobilize Action, got {other:?}"),
        }
        match &stmts[16] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "dispatch_supply");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
            }
            other => panic!("expected ! dispatch_supply Action, got {other:?}"),
        }
        match &stmts[17] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "resupply");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
            }
            other => panic!("expected bare resupply alias Action, got {other:?}"),
        }
        match &stmts[18] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Levies);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "dispatch_supply");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected targeted dispatch_supply Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_scout_contacts_and_corridor_actions() {
        let prog = concat!(
            "@scout{id,region,x,y,tx,ty,status,discoveries}; ",
            "@scouts[own]{id,status}; ",
            "@contact{actor_a,actor_b,tick,x,y,region,summary}; ",
            "@contacts{actor_a,actor_b,summary}; ",
            "! scout(e1, se); ",
            "! range(center); ",
            "scout(e1, 160, 140); ",
            "@r[id=e1] ! scout(nw); ",
            "! build_corridor(e1, e3); ",
            "blaze_road(e1, e3); ",
            "@r[id=e1] ! build_corridor(e3)"
        );
        let stmts = parse_siltlang(prog)
            .expect("@scout, @contact, scout/range, and build_corridor/blaze_road should parse");
        assert_eq!(stmts.len(), 11);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Scouts);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &["id", "region", "x", "y", "tx", "ty", "status", "discoveries"]
                );
            }
            other => panic!("expected @scout Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Scouts);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(fields, &["id", "status"]);
            }
            other => panic!("expected @scouts[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Contacts);
                assert_eq!(selector.filter, None);
                assert_eq!(
                    fields,
                    &["actor_a", "actor_b", "tick", "x", "y", "region", "summary"]
                );
            }
            other => panic!("expected @contact Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Contacts);
                assert_eq!(fields, &["actor_a", "actor_b", "summary"]);
            }
            other => panic!("expected @contacts Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "scout");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("se".into()));
            }
            other => panic!("expected ! scout Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "range");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("center".into()));
            }
            other => panic!("expected ! range alias Action, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "scout");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[1].value, ValueLit::Int(160));
                assert_eq!(actions[0].args[2].value, ValueLit::Int(140));
            }
            other => panic!("expected bare scout coord Action, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "scout");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("nw".into()));
            }
            other => panic!("expected targeted scout Action, got {other:?}"),
        }
        match &stmts[8] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "build_corridor");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e3".into()));
            }
            other => panic!("expected ! build_corridor Action, got {other:?}"),
        }
        match &stmts[9] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "blaze_road");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected bare blaze_road alias Action, got {other:?}"),
        }
        match &stmts[10] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(selector.filter, Some(FilterExpr::Id(EntityId(1))));
                assert_eq!(actions[0].name, "build_corridor");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e3".into()));
            }
            other => panic!("expected targeted build_corridor Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_goods_clearing_futures_trailing_commas_and_trade_actions() {
        let prog = concat!(
            "@r[own]{id, name, }; ",
            "@goods[own]{region, , commodity, stock, spot, bid, ask, trend, supply, demand, }; ",
            "@inv[region=e1]{commodity, stock}; ",
            "@commodity{region, commodity, stock}; ",
            "@clearing{pair, actor_a, actor_b, gross_ab, gross_ba, net_a, fx_ab, shipments, tariffs, }; ",
            "@trade{pair, net_a}; ",
            "@futures[!settled]{id, actor, region, commodity, side, qty, strike, maturity, settled, pnl, }; ",
            "@spec{id, side, qty}; ",
            "! mint_coin(e1, salvage_alloy, 4); ",
            "mint(e1, copper_wire, 6); ",
            "@r[id=e1] ! mint_coin(copper_wire, 6); ",
            "! tariff_good(copper_ore, 0.25); ",
            "tariff_good(iron_ingot, 0.15); ",
            "! embargo(e84, crude_oil); ",
            "embargo(e84, all); ",
            "! embargo(e84, crude_oil, lift); ",
            "! export_floor(e1, coal, 20); ",
            "export_floor(e1, grain, 30); ",
            "! ship_good(e1, e7, grain, 40); ",
            "ship(e1, e7, coal, 15); ",
            "! future(buy, e1, coal, 20, 48); ",
            "speculate(sell, e1, grain, 15)"
        );
        let stmts = parse_siltlang(prog)
            .expect("@goods, @clearing, @futures, trailing commas, and trade actions should parse");
        assert_eq!(stmts.len(), 22);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(fields, &["id", "name"]);
            }
            other => panic!("expected @r trailing-comma Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Goods);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
                assert_eq!(
                    fields,
                    &[
                        "region",
                        "commodity",
                        "stock",
                        "spot",
                        "bid",
                        "ask",
                        "trend",
                        "supply",
                        "demand"
                    ]
                );
            }
            other => panic!("expected @goods Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, .. } => assert_eq!(selector.collection, Collection::Goods),
            other => panic!("expected @inv Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, .. } => assert_eq!(selector.collection, Collection::Goods),
            other => panic!("expected @commodity Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Clearing);
                assert_eq!(
                    fields,
                    &[
                        "pair",
                        "actor_a",
                        "actor_b",
                        "gross_ab",
                        "gross_ba",
                        "net_a",
                        "fx_ab",
                        "shipments",
                        "tariffs"
                    ]
                );
            }
            other => panic!("expected @clearing Query, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Clearing)
            }
            other => panic!("expected @trade Query, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Futures);
                assert!(selector.filter.is_some());
                assert_eq!(
                    fields,
                    &[
                        "id",
                        "actor",
                        "region",
                        "commodity",
                        "side",
                        "qty",
                        "strike",
                        "maturity",
                        "settled",
                        "pnl"
                    ]
                );
            }
            other => panic!("expected @futures Query, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Futures)
            }
            other => panic!("expected @spec Query, got {other:?}"),
        }
        match &stmts[8] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "mint_coin");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected ! mint_coin Action, got {other:?}"),
        }
        match &stmts[9] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "mint");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected bare mint Action, got {other:?}"),
        }
        match &stmts[10] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(actions[0].name, "mint_coin");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected targeted mint_coin Action, got {other:?}"),
        }
        match &stmts[11] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "tariff_good");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected ! tariff_good Action, got {other:?}"),
        }
        match &stmts[12] {
            SiltStmt::Action { actions, .. } => assert_eq!(actions[0].name, "tariff_good"),
            other => panic!("expected bare tariff_good Action, got {other:?}"),
        }
        match &stmts[13] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "embargo");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected ! embargo Action, got {other:?}"),
        }
        match &stmts[14] {
            SiltStmt::Action { actions, .. } => assert_eq!(actions[0].name, "embargo"),
            other => panic!("expected bare embargo Action, got {other:?}"),
        }
        match &stmts[15] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "embargo");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected lift embargo Action, got {other:?}"),
        }
        match &stmts[16] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "export_floor");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected ! export_floor Action, got {other:?}"),
        }
        match &stmts[17] {
            SiltStmt::Action { actions, .. } => assert_eq!(actions[0].name, "export_floor"),
            other => panic!("expected bare export_floor Action, got {other:?}"),
        }
        match &stmts[18] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "ship_good");
                assert_eq!(actions[0].args.len(), 4);
            }
            other => panic!("expected ! ship_good Action, got {other:?}"),
        }
        match &stmts[19] {
            SiltStmt::Action { actions, .. } => assert_eq!(actions[0].name, "ship"),
            other => panic!("expected bare ship Action, got {other:?}"),
        }
        match &stmts[20] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "future");
                assert_eq!(actions[0].args.len(), 5);
            }
            other => panic!("expected ! future Action, got {other:?}"),
        }
        match &stmts[21] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "speculate");
                assert_eq!(actions[0].args.len(), 4);
            }
            other => panic!("expected bare speculate Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_v23_convoy_flexible_ship_ration_prospect_and_claim_seam() {
        let prog = concat!(
            "@convoy{id,commodity,qty,from,to,seller,buyer,mode,state}; ",
            "@convoys[own]{id,commodity,qty}; ",
            "@caravan[!own]{id,state}; ",
            "@caravans{id,mode,kind}; ",
            "! ship_good(e1, e7, grain, 40); ",
            "! ship_good(e7, grain, 40); ",
            "! ship_good(from=e1, to=e7, commodity=grain, qty=40); ",
            "! ship_good(to=e7, good=grain, amount=40); ",
            "@r[own] ! ration(0.75); ",
            "! ration(e1, 0.8); ",
            "ration(e1, 0.85); ",
            "@r[id=e1] ! set_ration(0.7); ",
            "! prospect(e1); ",
            "! prospect(); ",
            "! prospect(region=e1); ",
            "prospect(e1); ",
            "! claim_seam(14); ",
            "! claim_seam(e14); ",
            "! claim_seam(seam=14); ",
            "claim_seam(14)"
        );
        let stmts = parse_siltlang(prog)
            .expect("v2.3 @convoy/@caravan, flexible ship_good, ration, prospect, and claim_seam should parse");
        assert_eq!(stmts.len(), 20);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Convoys);
                assert_eq!(selector.collection.tag(), "@convoy");
                assert_eq!(
                    fields,
                    &["id", "commodity", "qty", "from", "to", "seller", "buyer", "mode", "state"]
                );
            }
            other => panic!("expected @convoy Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Convoys);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @convoys[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Convoys);
                assert_eq!(
                    selector.filter,
                    Some(FilterExpr::Not(Box::new(FilterExpr::Own)))
                );
            }
            other => panic!("expected @caravan[!own] Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Convoys);
            }
            other => panic!("expected @caravans Query, got {other:?}"),
        }
        // 4-arg, 3-arg, and keyword ship_good
        match &stmts[4] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "ship_good");
                assert_eq!(actions[0].args.len(), 4);
            }
            other => panic!("expected 4-arg ship_good, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "ship_good");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e7".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("grain".into()));
                assert_eq!(actions[0].args[2].value, ValueLit::Int(40));
            }
            other => panic!("expected 3-arg ship_good, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "ship_good");
                assert_eq!(actions[0].args.len(), 4);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("from"));
                assert_eq!(actions[0].args[1].name.as_deref(), Some("to"));
                assert_eq!(actions[0].args[2].name.as_deref(), Some("commodity"));
                assert_eq!(actions[0].args[3].name.as_deref(), Some("qty"));
            }
            other => panic!("expected keyword ship_good, got {other:?}"),
        }
        match &stmts[7] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "ship_good");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("to"));
                assert_eq!(actions[0].args[1].name.as_deref(), Some("good"));
                assert_eq!(actions[0].args[2].name.as_deref(), Some("amount"));
            }
            other => panic!("expected keyword-alias ship_good, got {other:?}"),
        }
        // ration alias -> set_ration
        for idx in 8..=11 {
            match &stmts[idx] {
                SiltStmt::Action { actions, .. } => {
                    assert_eq!(actions[0].name, "set_ration");
                }
                other => panic!("expected set_ration Action at {idx}, got {other:?}"),
            }
        }
        // prospect variants
        match &stmts[12] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "prospect");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
            }
            other => panic!("expected ! prospect(e1), got {other:?}"),
        }
        match &stmts[13] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "prospect");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected ! prospect(), got {other:?}"),
        }
        match &stmts[14] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "prospect");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("region"));
            }
            other => panic!("expected ! prospect(region=e1), got {other:?}"),
        }
        match &stmts[15] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "prospect");
                assert_eq!(actions[0].args.len(), 1);
            }
            other => panic!("expected bare prospect(e1), got {other:?}"),
        }
        // claim_seam variants
        match &stmts[16] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "claim_seam");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(14));
            }
            other => panic!("expected ! claim_seam(14), got {other:?}"),
        }
        match &stmts[17] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "claim_seam");
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e14".into()));
            }
            other => panic!("expected ! claim_seam(e14), got {other:?}"),
        }
        match &stmts[18] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "claim_seam");
                assert_eq!(actions[0].args[0].name.as_deref(), Some("seam"));
                assert_eq!(actions[0].args[0].value, ValueLit::Int(14));
            }
            other => panic!("expected ! claim_seam(seam=14), got {other:?}"),
        }
        match &stmts[19] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "claim_seam");
                assert_eq!(actions[0].args[0].value, ValueLit::Int(14));
            }
            other => panic!("expected bare claim_seam(14), got {other:?}"),
        }
    }

    #[test]
    fn parses_v24a_land_pioneer_river_and_founding_actions() {
        let prog = concat!(
            "@land{id,actor,name,x,y,radius,contested,rival}; ",
            "@claims[own]{id,name}; ",
            "@disputes[!own]{id,rival}; ",
            "@pioneer{id,actor,kind,name,from,x,y,tx,ty,settlers,timber,stone,tools,food}; ",
            "@settlers[own]{id,kind}; ",
            "@river{region,river,pos_pct,flow,effluent,draw,pathogen,tenure}; ",
            "@hydrology[own]{region,flow,tenure}; ",
            "! claim_land(128, 128, 16, \"Midland Fork\"); ",
            "claim_land(128, 128, 16, \"Midland Fork\"); ",
            "! land_rights(e1, freehold); ",
            "@r[own] ! land_rights(crown_lease); ",
            "land_rights(e1, guild_charter); ",
            "! found_city(128, 128, \"Bridgeport\", e1); ",
            "found_city(128, 128, \"Bridgeport\", e1); ",
            "! found_fob(140, 120, \"Ironwatch\"); ",
            "found_fob(140, 120, \"Ironwatch\")"
        );
        let stmts = parse_siltlang(prog)
            .expect("v2.4a @land/@pioneer/@river and founding/land actions should parse");
        assert_eq!(stmts.len(), 16);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Land);
                assert_eq!(selector.collection.tag(), "@land");
                assert_eq!(
                    fields,
                    &["id", "actor", "name", "x", "y", "radius", "contested", "rival"]
                );
            }
            other => panic!("expected @land Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Land);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @claims[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Disputes);
                assert_eq!(
                    selector.filter,
                    Some(FilterExpr::Not(Box::new(FilterExpr::Own)))
                );
            }
            other => panic!("expected @disputes[!own] Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Pioneers);
                assert_eq!(selector.collection.tag(), "@pioneer");
                assert_eq!(
                    fields,
                    &[
                        "id", "actor", "kind", "name", "from", "x", "y", "tx", "ty", "settlers",
                        "timber", "stone", "tools", "food"
                    ]
                );
            }
            other => panic!("expected @pioneer Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Pioneers);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @settlers[own] Query, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Rivers);
                assert_eq!(selector.collection.tag(), "@river");
                assert_eq!(
                    fields,
                    &["region", "river", "pos_pct", "flow", "effluent", "draw", "pathogen", "tenure"]
                );
            }
            other => panic!("expected @river Query, got {other:?}"),
        }
        match &stmts[6] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Rivers);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @hydrology[own] Query, got {other:?}"),
        }
        // ! claim_land and bare claim_land
        for idx in [7, 8] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "claim_land");
                    assert_eq!(actions[0].args.len(), 4);
                    assert_eq!(actions[0].args[0].value, ValueLit::Int(128));
                    assert_eq!(actions[0].args[1].value, ValueLit::Int(128));
                    assert_eq!(actions[0].args[2].value, ValueLit::Int(16));
                    assert_eq!(actions[0].args[3].value, ValueLit::Str("Midland Fork".into()));
                }
                other => panic!("expected claim_land Action at {idx}, got {other:?}"),
            }
        }
        // ! land_rights(e1, freehold)
        match &stmts[9] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "land_rights");
                assert_eq!(actions[0].args.len(), 2);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("e1".into()));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("freehold".into()));
            }
            other => panic!("expected ! land_rights Action, got {other:?}"),
        }
        // @r[own] ! land_rights(crown_lease)
        match &stmts[10] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Regions);
                assert_eq!(actions[0].name, "land_rights");
                assert_eq!(actions[0].args.len(), 1);
                assert_eq!(actions[0].args[0].value, ValueLit::Ident("crown_lease".into()));
            }
            other => panic!("expected targeted land_rights Action, got {other:?}"),
        }
        // bare land_rights(e1, guild_charter)
        match &stmts[11] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "land_rights");
                assert_eq!(actions[0].args.len(), 2);
            }
            other => panic!("expected bare land_rights Action, got {other:?}"),
        }
        // ! found_city and bare found_city
        for idx in [12, 13] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "found_city");
                    assert_eq!(actions[0].args.len(), 4);
                    assert_eq!(actions[0].args[0].value, ValueLit::Int(128));
                    assert_eq!(actions[0].args[1].value, ValueLit::Int(128));
                    assert_eq!(actions[0].args[2].value, ValueLit::Str("Bridgeport".into()));
                    assert_eq!(actions[0].args[3].value, ValueLit::Ident("e1".into()));
                }
                other => panic!("expected found_city Action at {idx}, got {other:?}"),
            }
        }
        // ! found_fob and bare found_fob
        for idx in [14, 15] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "found_fob");
                    assert_eq!(actions[0].args.len(), 3);
                    assert_eq!(actions[0].args[0].value, ValueLit::Int(140));
                    assert_eq!(actions[0].args[1].value, ValueLit::Int(120));
                    assert_eq!(actions[0].args[2].value, ValueLit::Str("Ironwatch".into()));
                }
                other => panic!("expected found_fob Action at {idx}, got {other:?}"),
            }
        }

        // Standing policies cannot target @land, @pioneer, or @river
        for bad in [
            "p:bad_land @land[own] -> audit",
            "p:bad_pioneer @pioneer[own] -> audit",
            "p:bad_river @river[own] -> audit",
        ] {
            let err = parse_siltlang_stmt(bad).expect_err("query-only collections cannot be policy targets");
            assert!(
                err.message.contains("standing policies cannot target"),
                "unexpected error for `{bad}`: {err}"
            );
        }
    }

    #[test]
    fn parses_v24b_credit_house_and_settlement_actions() {
        let prog = concat!(
            "@credit{id,creditor,debtor,principal,limit,rate,due,frozen,defaulted}; ",
            "@loans[own]; ",
            "@credits[!own]; ",
            "@house{region,avg_wage,wages,spending,tax,savings,strikes,drain_out,drain_in}; ",
            "@households[own]; ",
            "@wages[!own]; ",
            "! extend_credit(e84, 500, 0.05); ",
            "extend_credit(e84, 500, 0.05); ",
            "! extend_credit(debtor=e84, limit=750, rate=0.04); ",
            "! call_loan(e84); ",
            "call_loan(e84); ",
            "! settle_clearing(e84); ",
            "settle_clearing(e84)"
        );
        let stmts = parse_siltlang(prog).expect("parse v2.4b credit/house/settlement program");
        assert_eq!(stmts.len(), 13);

        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Credits);
                assert_eq!(selector.collection.tag(), "@credit");
                assert_eq!(
                    fields,
                    &[
                        "id",
                        "creditor",
                        "debtor",
                        "principal",
                        "limit",
                        "rate",
                        "due",
                        "frozen",
                        "defaulted"
                    ]
                );
            }
            other => panic!("expected @credit Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Credits);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @loans[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Credits);
                assert_eq!(
                    selector.filter,
                    Some(FilterExpr::Not(Box::new(FilterExpr::Own)))
                );
            }
            other => panic!("expected @credits[!own] Query, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Households);
                assert_eq!(selector.collection.tag(), "@house");
                assert_eq!(
                    fields,
                    &[
                        "region",
                        "avg_wage",
                        "wages",
                        "spending",
                        "tax",
                        "savings",
                        "strikes",
                        "drain_out",
                        "drain_in"
                    ]
                );
            }
            other => panic!("expected @house Query, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Households);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @households[own] Query, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Households);
                assert_eq!(
                    selector.filter,
                    Some(FilterExpr::Not(Box::new(FilterExpr::Own)))
                );
            }
            other => panic!("expected @wages[!own] Query, got {other:?}"),
        }

        // ! extend_credit and bare extend_credit
        for idx in [6, 7] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "extend_credit");
                    assert_eq!(actions[0].args.len(), 3);
                    assert_eq!(actions[0].args[0].value, ValueLit::Ident("e84".into()));
                    assert_eq!(actions[0].args[1].value, ValueLit::Int(500));
                    assert_eq!(actions[0].args[2].value, ValueLit::Float(0.05));
                }
                other => panic!("expected extend_credit Action at {idx}, got {other:?}"),
            }
        }
        // keyword extend_credit
        match &stmts[8] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "extend_credit");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("debtor"));
                assert_eq!(actions[0].args[1].name.as_deref(), Some("limit"));
                assert_eq!(actions[0].args[2].name.as_deref(), Some("rate"));
            }
            other => panic!("expected keyword extend_credit Action, got {other:?}"),
        }
        // ! call_loan and bare call_loan
        for idx in [9, 10] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "call_loan");
                    assert_eq!(actions[0].args.len(), 1);
                    assert_eq!(actions[0].args[0].value, ValueLit::Ident("e84".into()));
                }
                other => panic!("expected call_loan Action at {idx}, got {other:?}"),
            }
        }
        // ! settle_clearing and bare settle_clearing
        for idx in [11, 12] {
            match &stmts[idx] {
                SiltStmt::Action { selector, actions } => {
                    assert_eq!(selector.collection, Collection::Currency);
                    assert_eq!(actions[0].name, "settle_clearing");
                    assert_eq!(actions[0].args.len(), 1);
                    assert_eq!(actions[0].args[0].value, ValueLit::Ident("e84".into()));
                }
                other => panic!("expected settle_clearing Action at {idx}, got {other:?}"),
            }
        }

        // Standing policies cannot target @credit or @house
        for bad in [
            "p:bad_credit @credit[own] -> audit",
            "p:bad_house @house[own] -> audit",
        ] {
            let err = parse_siltlang_stmt(bad)
                .expect_err("query-only collections cannot be policy targets");
            assert!(
                err.message.contains("standing policies cannot target"),
                "unexpected error for `{bad}`: {err}"
            );
        }
    }

    #[test]
    fn parses_v24c_economic_frontier_policies_and_license_blueprint() {
        // 1. All 11 metric aliases resolve to canonical ledger keys
        assert_eq!(canonical_metric("coal"), "stocks.coal");
        assert_eq!(canonical_metric("iron"), "stocks.iron_ingot");
        assert_eq!(canonical_metric("iron_ingot"), "stocks.iron_ingot");
        assert_eq!(canonical_metric("copper"), "stocks.copper_ore");
        assert_eq!(canonical_metric("copper_ore"), "stocks.copper_ore");
        assert_eq!(canonical_metric("oil"), "stocks.crude_oil");
        assert_eq!(canonical_metric("crude_oil"), "stocks.crude_oil");
        assert_eq!(canonical_metric("grain"), "stocks.grain");
        assert_eq!(canonical_metric("tools"), "stocks.tools");
        assert_eq!(canonical_metric("fx"), "currency.fx");
        assert_eq!(canonical_metric("clearing"), "trade.clearing_net");
        assert_eq!(canonical_metric("clearing_net"), "trade.clearing_net");
        assert_eq!(canonical_metric("disputes"), "frontier.border_disputes");
        assert_eq!(canonical_metric("border_dispute"), "frontier.border_disputes");
        assert_eq!(canonical_metric("border_disputes"), "frontier.border_disputes");
        assert_eq!(canonical_metric("effluent"), "river.effluent");
        assert_eq!(canonical_metric("river_effluent"), "river.effluent");
        assert_eq!(canonical_metric("strikes"), "house.strikes");

        // 2. Standing policies & FSMs with new economic/frontier metrics and actions
        let prog = concat!(
            "p:econ_guard prio=22 cd=12 @r[own & (coal<10 | fx<0.8 | clearing<-50)] -> prospect(), mint_coin(), export_floor(coal, 15), settle_clearing(); ",
            "p:frontier_levy @r[own & (disputes>0 | effluent>40 | strikes>0)] -> raise_levy(); ",
            "fsm:resource_watch @r[own] init=CALM :: CALM: coal<8 & tools<12 -> prospect(), export_floor(grain, 20) => PROSPECT :: PROSPECT: disputes>0 -> levy() => ALERT; ",
            "! license_blueprint(1, e84, 150); ",
            "license_blueprint(blueprint_id=2, to_actor=e85, price=225)"
        );
        let stmts = parse_siltlang(prog).expect("v24c program should parse");
        assert_eq!(stmts.len(), 5);

        match &stmts[0] {
            SiltStmt::PolicySet { ast, canonical } => {
                assert_eq!(ast.name, "econ_guard");
                let names: Vec<&str> = ast.actions.iter().map(|a| a.name.as_str()).collect();
                assert_eq!(
                    names,
                    vec!["prospect", "mint_coin", "export_floor", "settle_clearing"]
                );
                assert_eq!(ast.actions[2].args.len(), 2);
                assert_eq!(ast.actions[2].args[0].value, ValueLit::Ident("coal".into()));
                assert_eq!(ast.actions[2].args[1].value, ValueLit::Int(15));
                let reparsed = parse_policy(canonical).expect("econ_guard should round-trip");
                assert_eq!(&reparsed, ast);
            }
            other => panic!("expected PolicySet for econ_guard, got {other:?}"),
        }

        match &stmts[1] {
            SiltStmt::PolicySet { ast, canonical } => {
                assert_eq!(ast.name, "frontier_levy");
                assert_eq!(ast.actions.len(), 1);
                assert_eq!(ast.actions[0].name, "raise_levy");
                let reparsed = parse_policy(canonical).expect("frontier_levy should round-trip");
                assert_eq!(&reparsed, ast);
            }
            other => panic!("expected PolicySet for frontier_levy, got {other:?}"),
        }

        match &stmts[2] {
            SiltStmt::FsmSet(fsm) => {
                assert_eq!(fsm.name, "resource_watch");
                assert_eq!(fsm.init_state, "CALM");
                assert_eq!(fsm.transitions.len(), 2);
                assert_eq!(fsm.transitions[0].actions[0].name, "prospect");
                assert_eq!(fsm.transitions[0].actions[1].name, "export_floor");
                assert_eq!(fsm.transitions[1].actions[0].name, "raise_levy");
            }
            other => panic!("expected FsmSet for resource_watch, got {other:?}"),
        }

        match &stmts[3] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "license_blueprint");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].value, ValueLit::Int(1));
                assert_eq!(actions[0].args[1].value, ValueLit::Ident("e84".into()));
                assert_eq!(actions[0].args[2].value, ValueLit::Int(150));
            }
            other => panic!("expected ! license_blueprint Action, got {other:?}"),
        }

        match &stmts[4] {
            SiltStmt::Action { selector, actions } => {
                assert_eq!(selector.collection, Collection::Currency);
                assert_eq!(actions[0].name, "license_blueprint");
                assert_eq!(actions[0].args.len(), 3);
                assert_eq!(actions[0].args[0].name.as_deref(), Some("blueprint_id"));
                assert_eq!(actions[0].args[1].name.as_deref(), Some("to_actor"));
                assert_eq!(actions[0].args[2].name.as_deref(), Some("price"));
            }
            other => panic!("expected bare license_blueprint Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_v30_tom_clio_dossier_promise_and_reform() {
        let prog = concat!(
            "@tom{rival,name,trust,kept,broken,lies,needs,hypothesis}; ",
            "@clio[own]; ",
            "! dossier(e91, -0.35, \"hoarding coal\", \"coal,grain\"); ",
            "! promise(e91, \"no border raids\", 60); ",
            "! reform_institutions(e1); ",
            "reform_institutions()"
        );
        let stmts = parse_siltlang(prog).expect("v3.0 SiltLang program should parse");
        assert_eq!(stmts.len(), 6);
        match &stmts[0] {
            SiltStmt::Query { selector, fields } => {
                assert_eq!(selector.collection, Collection::Tom);
                assert_eq!(fields.len(), 8);
            }
            other => panic!("expected @tom Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Clio);
                assert_eq!(selector.filter, Some(FilterExpr::Own));
            }
            other => panic!("expected @clio[own] Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "dossier");
                assert_eq!(actions[0].args.len(), 4);
                assert_eq!(actions[0].args[1].value, ValueLit::Float(-0.35));
            }
            other => panic!("expected ! dossier Action, got {other:?}"),
        }
        match &stmts[3] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "promise");
                assert_eq!(actions[0].args.len(), 3);
            }
            other => panic!("expected ! promise Action, got {other:?}"),
        }
        match &stmts[4] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "reform_institutions");
                assert_eq!(actions[0].args.len(), 1);
            }
            other => panic!("expected ! reform_institutions Action, got {other:?}"),
        }
        match &stmts[5] {
            SiltStmt::Action { actions, .. } => {
                assert_eq!(actions[0].name, "reform_institutions");
                assert!(actions[0].args.is_empty());
            }
            other => panic!("expected bare reform_institutions Action, got {other:?}"),
        }
    }

    #[test]
    fn parses_v40_banks_edicts_petitions_dams_and_corridor_upgrade() {
        let script = concat!(
            "@banks; ",
            "@edicts; ",
            "@petitions; ",
            "! charter_bank(region=e1); ",
            "! build_dam(region=e1); ",
            "! breach_dam(region=e1); ",
            "! enact_edict(name=\"River Charter\", region=e1, kind=\"free_port\"); ",
            "! upgrade_corridor(from=e1, to=e2)"
        );
        let stmts = parse_siltlang(script)
            .expect("v4.0 @banks/@edicts/@petitions and commands should parse");
        assert_eq!(stmts.len(), 8);
        match &stmts[0] {
            SiltStmt::Query { selector, .. } => assert_eq!(selector.collection, Collection::Banks),
            other => panic!("expected @banks Query, got {other:?}"),
        }
        match &stmts[1] {
            SiltStmt::Query { selector, .. } => assert_eq!(selector.collection, Collection::Edicts),
            other => panic!("expected @edicts Query, got {other:?}"),
        }
        match &stmts[2] {
            SiltStmt::Query { selector, .. } => {
                assert_eq!(selector.collection, Collection::Petitions)
            }
            other => panic!("expected @petitions Query, got {other:?}"),
        }
        let expected_verbs = [
            "charter_bank",
            "build_dam",
            "breach_dam",
            "enact_edict",
            "upgrade_corridor",
        ];
        for (idx, verb) in expected_verbs.iter().enumerate() {
            match &stmts[3 + idx] {
                SiltStmt::Action { actions, .. } => assert_eq!(actions[0].name, *verb),
                other => panic!("expected ! {verb} Action, got {other:?}"),
            }
        }
    }
}
