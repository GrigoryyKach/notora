//! Dataview's query language (DQL), written from scratch on top of the index. Queries never run any script.
//!
//! Supported: `TABLE [WITHOUT ID]`, `LIST [WITHOUT ID]`, `TASK`, `CALENDAR`; `FROM` with tags, folders, links,
//! `outgoing()`, `-`, `and`, `or`, parentheses; `WHERE`, `SORT`, `GROUP BY`, `FLATTEN`, `LIMIT`; the implicit
//! `file.*` fields; frontmatter and inline fields (`key:: value`, `[key:: value]`); expressions with the
//! operators `+ - * / % = != < > <= >= and or !`, indexing, lambdas and the common functions. The same
//! expression language drives the filters and formulas of Bases (`bases.rs`), which add `==`, `&&`, `||` and
//! method calls such as `file.hasTag("x")`.

use crate::index::{dir_of, strip_md, Index};
use crate::parse::split_frontmatter;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Timelike};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value as J};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

// ───────────── values ─────────────

#[derive(Clone, Debug)]
pub struct TaskV {
    pub path: String,
    pub line: usize,
    pub text: String,
    pub status: char,
    pub fields: Vec<(String, V)>,
}

#[derive(Clone, Debug)]
pub struct Lam {
    pub params: Vec<String>,
    pub body: E,
}

#[derive(Clone, Debug)]
pub enum V {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    /// Milliseconds since 1970-01-01 (naive, no zone) and whether a time of day is given.
    Date(i64, bool),
    /// Milliseconds.
    Dur(i64),
    /// A link: the target path (or the text when unresolved) and the display text.
    Link(String, Option<String>),
    /// A note as a value (`this`, `rows`, group members): its fields are the note's properties.
    Page(String),
    /// The `file` metadata object of a note.
    File(String),
    List(Vec<V>),
    Obj(Vec<(String, V)>),
    Task(Box<TaskV>),
    Lambda(Rc<Lam>),
}

impl V {
    pub fn truthy(&self) -> bool {
        match self {
            V::Null => false,
            V::Bool(b) => *b,
            V::Num(n) => *n != 0.0,
            V::Str(s) => !s.is_empty(),
            V::List(l) => !l.is_empty(),
            V::Dur(d) => *d != 0,
            _ => true,
        }
    }
}

const DAY: i64 = 86_400_000;

fn ndt_to_ms(d: &NaiveDateTime) -> i64 {
    d.and_utc().timestamp_millis()
}

fn ms_to_ndt(ms: i64) -> NaiveDateTime {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.naive_utc()).unwrap_or_default()
}

pub fn parse_date(s: &str) -> Option<(i64, bool)> {
    let s = s.trim();
    if s.len() >= 10 && s.as_bytes().get(4) == Some(&b'-') && s.as_bytes().get(7) == Some(&b'-') {
        if s.len() == 10 {
            let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
            return Some((ndt_to_ms(&d.and_hms_opt(0, 0, 0)?), false));
        }
        let t = s.replace(' ', "T");
        let t = t.trim_end_matches('Z');
        for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"] {
            if let Ok(d) = NaiveDateTime::parse_from_str(t, f) {
                return Some((ndt_to_ms(&d), true));
            }
        }
        // `2026-01-02T10:00:00+02:00`: the zone is dropped, the wall clock kept.
        if t.len() > 19 {
            return parse_date(&t[..19]);
        }
    }
    None
}

pub fn parse_dur(s: &str) -> Option<i64> {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = R.get_or_init(|| Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(milliseconds?|ms|seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h|days?|d|weeks?|w|months?|mo|years?|yrs?|y)\b").unwrap());
    let mut total = 0f64;
    let mut any = false;
    let mut rest = s.trim().to_string();
    for c in re.captures_iter(s) {
        any = true;
        let n: f64 = c[1].parse().ok()?;
        let unit = c[2].to_lowercase();
        let ms = match unit.as_str() {
            u if u.starts_with("ms") || u.starts_with("milli") => 1.0,
            "s" | "sec" | "secs" | "second" | "seconds" => 1000.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60_000.0,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3_600_000.0,
            "d" | "day" | "days" => DAY as f64,
            "w" | "week" | "weeks" => 7.0 * DAY as f64,
            "mo" | "month" | "months" => 30.0 * DAY as f64,
            _ => 365.0 * DAY as f64,
        };
        total += n * ms;
        rest = rest.replacen(&c[0], "", 1);
    }
    let leftover: String = rest.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let leftover = leftover.replace("and", "");
    (any && leftover.is_empty()).then_some(total as i64)
}

pub fn dur_string(ms: i64) -> String {
    if ms == 0 {
        return "0 seconds".into();
    }
    let neg = ms < 0;
    let mut r = ms.abs();
    let mut parts: Vec<String> = Vec::new();
    let mut take = |unit_ms: i64, name: &str| {
        let n = r / unit_ms;
        if n > 0 {
            r -= n * unit_ms;
            parts.push(format!("{n} {name}{}", if n == 1 { "" } else { "s" }));
        }
    };
    take(7 * DAY, "week");
    take(DAY, "day");
    take(3_600_000, "hour");
    take(60_000, "minute");
    take(1000, "second");
    take(1, "millisecond");
    format!("{}{}", if neg { "-" } else { "" }, parts.join(", "))
}

pub fn date_string(ms: i64, time: bool) -> String {
    let d = ms_to_ndt(ms);
    if time {
        d.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else {
        d.format("%Y-%m-%d").to_string()
    }
}

fn num_string(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n}");
        s
    }
}

fn type_rank(v: &V) -> u8 {
    match v {
        V::Null => 0,
        V::Bool(_) => 1,
        V::Num(_) => 2,
        V::Str(_) => 3,
        V::Date(..) => 4,
        V::Dur(_) => 5,
        V::Link(..) | V::Page(_) | V::File(_) => 6,
        V::List(_) => 7,
        V::Obj(_) => 8,
        V::Task(_) => 9,
        V::Lambda(_) => 10,
    }
}

fn link_key(v: &V) -> String {
    match v {
        V::Link(p, _) | V::Page(p) | V::File(p) => p.to_lowercase(),
        _ => String::new(),
    }
}

pub fn cmp_v(a: &V, b: &V) -> Ordering {
    let (ra, rb) = (type_rank(a), type_rank(b));
    if ra != rb {
        return ra.cmp(&rb);
    }
    match (a, b) {
        (V::Bool(x), V::Bool(y)) => x.cmp(y),
        (V::Num(x), V::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (V::Str(x), V::Str(y)) => natural_cmp(&x.to_lowercase(), &y.to_lowercase()).then_with(|| x.cmp(y)),
        (V::Date(x, _), V::Date(y, _)) => x.cmp(y),
        (V::Dur(x), V::Dur(y)) => x.cmp(y),
        (V::List(x), V::List(y)) => {
            for (p, q) in x.iter().zip(y.iter()) {
                let o = cmp_v(p, q);
                if o != Ordering::Equal {
                    return o;
                }
            }
            x.len().cmp(&y.len())
        }
        _ if ra == 6 => natural_cmp(&link_key(a), &link_key(b)),
        _ => Ordering::Equal,
    }
}

/// Compares with digit runs read as numbers ("note 2" before "note 10").
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ia, mut ib) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ia.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ia.next();
                }
                let mut nb = String::new();
                while let Some(c) = ib.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    ib.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ia.next();
                ib.next();
            }
        }
    }
}

pub fn eq_v(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Null, V::Null) => true,
        (V::Bool(x), V::Bool(y)) => x == y,
        (V::Num(x), V::Num(y)) => x == y,
        (V::Str(x), V::Str(y)) => x == y,
        (V::Date(x, _), V::Date(y, _)) => x == y,
        (V::Dur(x), V::Dur(y)) => x == y,
        (V::List(x), V::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq_v(p, q)),
        _ if type_rank(a) == 6 && type_rank(b) == 6 => link_key(a) == link_key(b),
        _ => false,
    }
}

// ───────────── lexer ─────────────

#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String),
    Id(String),
    Tag(String),
    Link(String),
    P(&'static str),
    Eof,
}

#[derive(Clone, Debug)]
struct Tok {
    t: T,
    pos: usize,
    end: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct DqlError {
    pub message: String,
    pub pos: usize,
    pub line: usize,
    pub col: usize,
}

type PR<X> = Result<X, (usize, String)>;

fn is_id_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn lex(src: &str) -> PR<Vec<Tok>> {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let at = |i: usize| chars.get(i).map(|x| x.1);
    let byte = |i: usize| chars.get(i).map(|x| x.0).unwrap_or(src.len());
    while i < chars.len() {
        let (pos, c) = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && at(i + 1) == Some('/') {
            while i < chars.len() && chars[i].1 != '\n' {
                i += 1;
            }
            continue;
        }
        if c.is_ascii_digit() {
            let s = i;
            while i < chars.len() && (chars[i].1.is_ascii_digit() || (chars[i].1 == '.' && at(i + 1).is_some_and(|d| d.is_ascii_digit()))) {
                i += 1;
            }
            let text = &src[byte(s)..byte(i)];
            out.push(Tok { t: T::Num(text.parse().map_err(|_| (pos, format!("not a number: {text}")))?), pos, end: byte(i) });
            continue;
        }
        if is_id_start(c) {
            let s = i;
            i += 1;
            while i < chars.len() {
                let ch = chars[i].1;
                if is_id_char(ch) || (ch == '-' && at(i + 1).is_some_and(is_id_char) && at(i + 1).is_some_and(|n| !n.is_ascii_digit() || false)) {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Tok { t: T::Id(src[byte(s)..byte(i)].to_string()), pos, end: byte(i) });
            continue;
        }
        if c == '"' || c == '\'' {
            let q = c;
            let mut s = String::new();
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i].1;
                if ch == '\\' && i + 1 < chars.len() {
                    let n = chars[i + 1].1;
                    s.push(match n {
                        'n' => '\n',
                        't' => '\t',
                        o => o,
                    });
                    i += 2;
                    continue;
                }
                if ch == q {
                    closed = true;
                    i += 1;
                    break;
                }
                // A string ends on its own line: a forgotten closing quote is reported where the string starts.
                if ch == '\n' {
                    break;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err((pos, "the string is not closed".into()));
            }
            out.push(Tok { t: T::Str(s), pos, end: byte(i) });
            continue;
        }
        if c == '[' && at(i + 1) == Some('[') {
            let rest = &src[byte(i) + 2..];
            let Some(close) = rest.find("]]") else { return Err((pos, "the link is not closed (missing ]])".into())) };
            let inner = rest[..close].to_string();
            let end_byte = byte(i) + 2 + close + 2;
            while i < chars.len() && chars[i].0 < end_byte {
                i += 1;
            }
            out.push(Tok { t: T::Link(inner), pos, end: end_byte });
            continue;
        }
        if c == '#' {
            let s = i + 1;
            let mut j = s;
            while j < chars.len() && (is_id_char(chars[j].1) || matches!(chars[j].1, '/' | '-')) {
                j += 1;
            }
            if j > s {
                out.push(Tok { t: T::Tag(src[byte(s)..byte(j)].to_string()), pos, end: byte(j) });
                i = j;
                continue;
            }
            return Err((pos, "a # must be followed by a tag name".into()));
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().map(|x| x.1).collect();
        let p2: Option<&'static str> = match two.as_str() {
            "<=" => Some("<="),
            ">=" => Some(">="),
            "!=" => Some("!="),
            "==" => Some("=="),
            "=>" => Some("=>"),
            "&&" => Some("&&"),
            "||" => Some("||"),
            _ => None,
        };
        if let Some(p) = p2 {
            out.push(Tok { t: T::P(p), pos, end: byte(i + 2) });
            i += 2;
            continue;
        }
        let p1: Option<&'static str> = match c {
            '+' => Some("+"),
            '-' => Some("-"),
            '*' => Some("*"),
            '/' => Some("/"),
            '%' => Some("%"),
            '=' => Some("="),
            '<' => Some("<"),
            '>' => Some(">"),
            '&' => Some("&"),
            '|' => Some("|"),
            '!' => Some("!"),
            '(' => Some("("),
            ')' => Some(")"),
            '[' => Some("["),
            ']' => Some("]"),
            ',' => Some(","),
            '.' => Some("."),
            ':' => Some(":"),
            '{' => Some("{"),
            '}' => Some("}"),
            _ => None,
        };
        match p1 {
            Some(p) => {
                out.push(Tok { t: T::P(p), pos, end: byte(i + 1) });
                i += 1;
            }
            None => return Err((pos, format!("unexpected character '{c}'"))),
        }
    }
    out.push(Tok { t: T::Eof, pos: src.len(), end: src.len() });
    Ok(out)
}

// ───────────── syntax tree ─────────────

#[derive(Clone, Debug)]
pub enum E {
    Lit(V),
    Var(String),
    Field(Box<E>, String),
    Index(Box<E>, Box<E>),
    Call(String, Vec<E>),
    Method(Box<E>, String, Vec<E>),
    Un(char, Box<E>),
    Bin(&'static str, Box<E>, Box<E>),
    List(Vec<E>),
    Obj(Vec<(String, E)>),
    Lambda(Vec<String>, Box<E>),
}

#[derive(Clone, Debug)]
pub enum Src {
    Tag(String),
    Folder(String),
    Link(String),
    Outgoing(String),
    Not(Box<Src>),
    And(Box<Src>, Box<Src>),
    Or(Box<Src>, Box<Src>),
}

#[derive(Clone, Debug)]
pub enum Op {
    Where(E),
    Sort(Vec<(E, bool)>),
    Group(E, String),
    Flatten(E, String),
    Limit(E),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Table,
    List,
    Task,
    Calendar,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub expr: E,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Query {
    pub kind: Kind,
    pub without_id: bool,
    pub fields: Vec<Field>,
    pub from: Option<Src>,
    pub ops: Vec<Op>,
}

pub struct Parser<'a> {
    src: &'a str,
    toks: Vec<Tok>,
    i: usize,
}

const KEYWORDS: &[&str] = &["from", "where", "sort", "group", "flatten", "limit", "as", "asc", "desc", "ascending", "descending", "by"];

impl<'a> Parser<'a> {
    pub fn new(src: &'a str) -> PR<Parser<'a>> {
        Ok(Parser { src, toks: lex(src)?, i: 0 })
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.i.min(self.toks.len() - 1)]
    }
    fn next(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.i < self.toks.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn is_p(&self, p: &str) -> bool {
        matches!(&self.peek().t, T::P(q) if *q == p)
    }
    fn eat_p(&mut self, p: &str) -> bool {
        if self.is_p(p) {
            self.next();
            true
        } else {
            false
        }
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(&self.peek().t, T::Id(s) if s.eq_ignore_ascii_case(k))
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.next();
            true
        } else {
            false
        }
    }
    fn expect_p(&mut self, p: &str, what: &str) -> PR<()> {
        if self.eat_p(p) {
            Ok(())
        } else {
            Err((self.peek().pos, format!("expected {what}")))
        }
    }
    fn describe(&self) -> String {
        match &self.peek().t {
            T::Eof => "the end of the query".into(),
            T::Id(s) => format!("'{s}'"),
            T::Num(n) => format!("'{}'", num_string(*n)),
            T::Str(s) => format!("\"{s}\""),
            T::Tag(s) => format!("'#{s}'"),
            T::Link(s) => format!("[[{s}]]"),
            T::P(p) => format!("'{p}'"),
        }
    }

    pub fn query(&mut self) -> PR<Query> {
        let t = self.next();
        let T::Id(word) = &t.t else { return Err((t.pos, "a query starts with TABLE, LIST, TASK or CALENDAR".into())) };
        let kind = match word.to_ascii_lowercase().as_str() {
            "table" => Kind::Table,
            "list" => Kind::List,
            "task" => Kind::Task,
            "calendar" => Kind::Calendar,
            _ => return Err((t.pos, format!("a query starts with TABLE, LIST, TASK or CALENDAR, not '{word}'"))),
        };
        let mut q = Query { kind, without_id: false, fields: Vec::new(), from: None, ops: Vec::new() };
        if kind != Kind::Task && self.is_kw("without") {
            self.next();
            if !self.eat_kw("id") {
                return Err((self.peek().pos, "expected ID after WITHOUT".into()));
            }
            q.without_id = true;
        }
        match kind {
            Kind::Table => {
                if !self.at_clause() && !matches!(self.peek().t, T::Eof) {
                    loop {
                        q.fields.push(self.field()?);
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                }
            }
            Kind::List => {
                if !self.at_clause() && !matches!(self.peek().t, T::Eof) {
                    q.fields.push(self.field()?);
                }
            }
            Kind::Calendar => {
                if self.at_clause() || matches!(self.peek().t, T::Eof) {
                    return Err((self.peek().pos, "CALENDAR needs a date expression, such as CALENDAR file.cday".into()));
                }
                q.fields.push(self.field()?);
            }
            Kind::Task => {}
        }
        loop {
            let tk = self.peek().clone();
            match &tk.t {
                T::Eof => break,
                T::Id(w) => match w.to_ascii_lowercase().as_str() {
                    "from" => {
                        if q.from.is_some() {
                            return Err((tk.pos, "a query has only one FROM".into()));
                        }
                        self.next();
                        q.from = Some(self.src_or()?);
                    }
                    "where" => {
                        self.next();
                        q.ops.push(Op::Where(self.expr()?));
                    }
                    "sort" => {
                        self.next();
                        let mut keys = Vec::new();
                        loop {
                            let e = self.expr()?;
                            let desc = if self.eat_kw("desc") || self.eat_kw("descending") {
                                true
                            } else {
                                self.eat_kw("asc");
                                self.eat_kw("ascending");
                                false
                            };
                            keys.push((e, desc));
                            if !self.eat_p(",") {
                                break;
                            }
                        }
                        q.ops.push(Op::Sort(keys));
                    }
                    "group" => {
                        self.next();
                        if !self.eat_kw("by") {
                            return Err((self.peek().pos, "expected BY after GROUP".into()));
                        }
                        let start = self.peek().pos;
                        let e = self.expr()?;
                        let name = if self.eat_kw("as") { self.ident("a name after AS")? } else { self.text_since(start) };
                        q.ops.push(Op::Group(e, name));
                    }
                    "flatten" => {
                        self.next();
                        let start = self.peek().pos;
                        let e = self.expr()?;
                        let name = if self.eat_kw("as") { self.ident("a name after AS")? } else { last_ident(&e).unwrap_or_else(|| self.text_since(start)) };
                        q.ops.push(Op::Flatten(e, name));
                    }
                    "limit" => {
                        self.next();
                        q.ops.push(Op::Limit(self.expr()?));
                    }
                    _ => return Err((tk.pos, format!("unexpected {}; a clause is FROM, WHERE, SORT, GROUP BY, FLATTEN or LIMIT", self.describe()))),
                },
                _ => return Err((tk.pos, format!("unexpected {}", self.describe()))),
            }
        }
        Ok(q)
    }

    fn at_clause(&self) -> bool {
        // `sort(x)` is a function call, not a SORT clause (`FROM (`, `WHERE (` are clauses).
        let next_is_call = matches!(self.toks.get(self.i + 1).map(|t| &t.t), Some(T::P("(")));
        matches!(&self.peek().t, T::Id(s) if {
            let l = s.to_ascii_lowercase();
            ["from", "where", "group", "flatten", "limit"].contains(&l.as_str()) || (l == "sort" && !next_is_call)
        })
    }

    fn ident(&mut self, what: &str) -> PR<String> {
        let t = self.next();
        match t.t {
            T::Id(s) => Ok(s),
            T::Str(s) => Ok(s),
            _ => Err((t.pos, format!("expected {what}"))),
        }
    }

    fn text_since(&self, start: usize) -> String {
        let end = self.toks[self.i.saturating_sub(1)].end;
        self.src[start..end.max(start)].trim().to_string()
    }

    fn field(&mut self) -> PR<Field> {
        let start = self.peek().pos;
        let expr = self.expr()?;
        let text = self.text_since(start);
        let name = if self.eat_kw("as") { self.ident("a column name after AS")? } else { text };
        Ok(Field { expr, name })
    }

    // ── sources ──
    fn src_or(&mut self) -> PR<Src> {
        let mut l = self.src_and()?;
        while self.is_kw("or") || self.is_p("|") {
            self.next();
            l = Src::Or(Box::new(l), Box::new(self.src_and()?));
        }
        Ok(l)
    }
    fn src_and(&mut self) -> PR<Src> {
        let mut l = self.src_atom()?;
        while self.is_kw("and") || self.is_p("&") {
            self.next();
            l = Src::And(Box::new(l), Box::new(self.src_atom()?));
        }
        Ok(l)
    }
    fn src_atom(&mut self) -> PR<Src> {
        let t = self.next();
        match t.t {
            T::P("-") => Ok(Src::Not(Box::new(self.src_atom()?))),
            T::P("(") => {
                let s = self.src_or()?;
                self.expect_p(")", "a closing )")?;
                Ok(s)
            }
            T::Tag(s) => Ok(Src::Tag(s)),
            T::Str(s) => Ok(Src::Folder(s.trim_matches('/').to_string())),
            T::Link(s) => Ok(Src::Link(s)),
            T::Id(w) if w.eq_ignore_ascii_case("outgoing") => {
                self.expect_p("(", "( after outgoing")?;
                let l = self.next();
                let T::Link(s) = l.t else { return Err((l.pos, "outgoing() takes a link, such as outgoing([[Note]])".into())) };
                self.expect_p(")", "a closing )")?;
                Ok(Src::Outgoing(s))
            }
            T::Id(w) => Err((t.pos, format!("'{w}' is not a source; use #tag, \"folder\", [[link]] or outgoing([[link]])"))),
            _ => Err((t.pos, "FROM needs a source: #tag, \"folder\", [[link]] or outgoing([[link]])".into())),
        }
    }

    // ── expressions ──
    pub fn expr(&mut self) -> PR<E> {
        self.bin(0)
    }

    fn bin_op(&self) -> Option<(&'static str, u8)> {
        match &self.peek().t {
            T::P(p) => match *p {
                "|" | "||" => Some(("|", 1)),
                "&" | "&&" => Some(("&", 2)),
                "=" | "==" => Some(("=", 3)),
                "!=" => Some(("!=", 3)),
                "<" => Some(("<", 4)),
                ">" => Some((">", 4)),
                "<=" => Some(("<=", 4)),
                ">=" => Some((">=", 4)),
                "+" => Some(("+", 5)),
                "-" => Some(("-", 5)),
                "*" => Some(("*", 6)),
                "/" => Some(("/", 6)),
                "%" => Some(("%", 6)),
                _ => None,
            },
            T::Id(w) if w.eq_ignore_ascii_case("or") => Some(("|", 1)),
            T::Id(w) if w.eq_ignore_ascii_case("and") => Some(("&", 2)),
            _ => None,
        }
    }

    fn bin(&mut self, min: u8) -> PR<E> {
        let mut l = self.unary()?;
        while let Some((op, prec)) = self.bin_op() {
            if prec < min {
                break;
            }
            self.next();
            let r = self.bin(prec + 1)?;
            l = E::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> PR<E> {
        if self.eat_p("-") {
            return Ok(E::Un('-', Box::new(self.unary()?)));
        }
        if self.eat_p("!") {
            return Ok(E::Un('!', Box::new(self.unary()?)));
        }
        if self.is_kw("not") {
            self.next();
            return Ok(E::Un('!', Box::new(self.unary()?)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> PR<E> {
        let mut e = self.primary()?;
        loop {
            if self.is_p(".") {
                self.next();
                let t = self.next();
                let T::Id(name) = t.t else { return Err((t.pos, "expected a field name after '.'".into())) };
                if self.is_p("(") {
                    let args = self.args()?;
                    e = E::Method(Box::new(e), name, args);
                } else {
                    e = E::Field(Box::new(e), name);
                }
            } else if self.is_p("[") {
                self.next();
                let i = self.expr()?;
                self.expect_p("]", "a closing ]")?;
                e = E::Index(Box::new(e), Box::new(i));
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> PR<Vec<E>> {
        self.expect_p("(", "(")?;
        let mut out = Vec::new();
        if !self.is_p(")") {
            loop {
                out.push(self.expr()?);
                if !self.eat_p(",") {
                    break;
                }
            }
        }
        if !self.eat_p(")") {
            return Err((self.peek().pos, format!("expected ',' or ')' but found {}", self.describe())));
        }
        Ok(out)
    }

    fn primary(&mut self) -> PR<E> {
        let t = self.next();
        match t.t {
            T::Num(n) => Ok(E::Lit(V::Num(n))),
            T::Str(s) => Ok(E::Lit(V::Str(s))),
            T::Link(s) => Ok(E::Call("link".into(), vec![E::Lit(V::Str(s))])),
            T::Tag(s) => Ok(E::Lit(V::Str(format!("#{s}")))),
            T::P("(") => {
                // `(a, b) => body` or a parenthesised expression.
                let save = self.i;
                let mut params = Vec::new();
                let mut ok = true;
                if !self.is_p(")") {
                    loop {
                        match self.next().t {
                            T::Id(p) => params.push(p),
                            _ => {
                                ok = false;
                                break;
                            }
                        }
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                }
                if ok && self.eat_p(")") && self.eat_p("=>") {
                    let body = self.expr()?;
                    return Ok(E::Lambda(params, Box::new(body)));
                }
                self.i = save;
                let e = self.expr()?;
                self.expect_p(")", "a closing )")?;
                Ok(e)
            }
            T::P("[") => {
                let mut items = Vec::new();
                if !self.is_p("]") {
                    loop {
                        items.push(self.expr()?);
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                }
                self.expect_p("]", "a closing ]")?;
                Ok(E::List(items))
            }
            T::P("{") => {
                let mut items = Vec::new();
                if !self.is_p("}") {
                    loop {
                        let k = self.next();
                        let key = match k.t {
                            T::Id(s) | T::Str(s) => s,
                            _ => return Err((k.pos, "expected a key".into())),
                        };
                        self.expect_p(":", "':' after the key")?;
                        items.push((key, self.expr()?));
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                }
                self.expect_p("}", "a closing }")?;
                Ok(E::Obj(items))
            }
            T::Id(w) => {
                let lw = w.to_ascii_lowercase();
                if lw == "true" {
                    return Ok(E::Lit(V::Bool(true)));
                }
                if lw == "false" {
                    return Ok(E::Lit(V::Bool(false)));
                }
                if lw == "null" {
                    return Ok(E::Lit(V::Null));
                }
                if KEYWORDS.contains(&lw.as_str()) && lw != "by" && !(lw == "sort" && self.is_p("(")) {
                    return Err((t.pos, format!("expected an expression, found '{w}'")));
                }
                if self.is_p("=>") {
                    self.next();
                    let body = self.expr()?;
                    return Ok(E::Lambda(vec![w], Box::new(body)));
                }
                if self.is_p("(") {
                    let args = self.args()?;
                    return Ok(E::Call(lw, args));
                }
                Ok(E::Var(w))
            }
            T::Eof => Err((t.pos, "the expression is incomplete".into())),
            _ => {
                let d = self.toks[self.i.saturating_sub(1)].clone();
                Err((d.pos, format!("expected an expression, found {}", describe_tok(&d.t))))
            }
        }
    }
}

fn describe_tok(t: &T) -> String {
    match t {
        T::P(p) => format!("'{p}'"),
        T::Id(s) => format!("'{s}'"),
        _ => "something else".into(),
    }
}

fn last_ident(e: &E) -> Option<String> {
    match e {
        E::Var(n) => Some(n.clone()),
        E::Field(_, n) => Some(n.clone()),
        _ => None,
    }
}

pub fn line_col(src: &str, pos: usize) -> (usize, usize) {
    let pos = pos.min(src.len());
    let before = &src[..pos];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map(|l| l.chars().count()).unwrap_or(0) + 1;
    (line, col)
}

fn to_err(src: &str, (pos, message): (usize, String)) -> DqlError {
    let (line, col) = line_col(src, pos);
    DqlError { message, pos, line, col }
}

pub fn parse_query(src: &str) -> Result<Query, DqlError> {
    let mut p = Parser::new(src).map_err(|e| to_err(src, e))?;
    p.query().map_err(|e| to_err(src, e))
}

pub fn parse_expr(src: &str) -> Result<E, DqlError> {
    let mut p = Parser::new(src).map_err(|e| to_err(src, e))?;
    let e = p.expr().map_err(|e| to_err(src, e))?;
    if !matches!(p.peek().t, T::Eof) {
        return Err(to_err(src, (p.peek().pos, format!("unexpected {}", p.describe()))));
    }
    Ok(e)
}

// ───────────── evaluation ─────────────

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub path: Option<String>,
    pub task: Option<TaskV>,
    pub vars: Vec<(String, V)>,
}

pub struct Ctx<'a> {
    pub idx: &'a Index,
    pub this: String,
    pub now: NaiveDateTime,
    inl: std::cell::OnceCell<Arc<HashMap<String, Vec<String>>>>,
    /// Bases: formulas by name, evaluated on demand.
    pub formulas: HashMap<String, E>,
    depth: std::cell::Cell<u32>,
}

fn normalize_key(k: &str) -> String {
    k.trim().to_lowercase().replace([' ', '_'], "-")
}

impl<'a> Ctx<'a> {
    pub fn new(idx: &'a Index, this: &str) -> Ctx<'a> {
        Ctx { idx, this: this.to_string(), now: Local::now().naive_local(), inl: Default::default(), formulas: HashMap::new(), depth: Default::default() }
    }

    fn inlinks(&self) -> &Arc<HashMap<String, Vec<String>>> {
        self.inl.get_or_init(|| self.idx.inlinks_map())
    }

    fn link_to(&self, p: &str) -> V {
        V::Link(p.to_string(), None)
    }

    pub fn resolve_link_text(&self, text: &str, from: &str) -> V {
        let (target, alias) = match text.split_once('|') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (text, None),
        };
        let target = target.split('#').next().unwrap_or("").trim();
        match self.idx.resolve(target, from).path {
            Some(p) => V::Link(p, alias),
            None => V::Link(target.to_string(), alias.or_else(|| Some(target.to_string()))),
        }
    }

    pub fn json_to_v(&self, j: &J, from: &str) -> V {
        match j {
            J::Null => V::Null,
            J::Bool(b) => V::Bool(*b),
            J::Number(n) => V::Num(n.as_f64().unwrap_or(0.0)),
            J::String(s) => self.str_to_v(s, from),
            J::Array(a) => V::List(a.iter().map(|x| self.json_to_v(x, from)).collect()),
            J::Object(o) => V::Obj(o.iter().map(|(k, v)| (k.clone(), self.json_to_v(v, from))).collect()),
        }
    }

    fn str_to_v(&self, s: &str, from: &str) -> V {
        let t = s.trim();
        if let Some((ms, time)) = parse_date(t) {
            return V::Date(ms, time);
        }
        if t.starts_with("[[") && t.ends_with("]]") && t.len() > 4 && !t[2..t.len() - 2].contains("]]") {
            return self.resolve_link_text(&t[2..t.len() - 2], from);
        }
        V::Str(s.to_string())
    }

    /// An inline-field value as written: number, boolean, date, duration, link, list, or text.
    pub fn raw_to_v(&self, raw: &str, from: &str) -> V {
        let t = raw.trim();
        if t.contains(',') && !t.contains("[[") {
            return V::List(t.split(',').map(|x| self.raw_to_v(x, from)).collect());
        }
        match t.to_ascii_lowercase().as_str() {
            "true" => return V::Bool(true),
            "false" => return V::Bool(false),
            _ => {}
        }
        if let Ok(n) = t.parse::<f64>() {
            if !t.is_empty() {
                return V::Num(n);
            }
        }
        if let Some(d) = parse_date(t) {
            return V::Date(d.0, d.1);
        }
        if let Some(d) = parse_dur(t) {
            if t.chars().any(|c| c.is_alphabetic()) && t.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return V::Dur(d);
            }
        }
        if t.starts_with("[[") {
            let mut links = Vec::new();
            let mut rest = t;
            while let Some(a) = rest.find("[[") {
                let Some(b) = rest[a..].find("]]") else { break };
                links.push(self.resolve_link_text(&rest[a + 2..a + b], from));
                rest = &rest[a + b + 2..];
            }
            if links.len() == 1 && t.starts_with("[[") && t.ends_with("]]") {
                return links.remove(0);
            }
            if !links.is_empty() {
                return V::List(links);
            }
        }
        V::Str(t.to_string())
    }

    /// A property of a note: frontmatter first, then inline fields. Keys match exactly or after normalising case and spaces.
    pub fn page_field(&self, path: &str, key: &str) -> V {
        let Some(note) = self.idx.notes.get(path) else { return V::Null };
        if let Some(J::Object(o)) = &note.parsed.frontmatter {
            if let Some(v) = o.get(key) {
                return self.json_to_v(v, path);
            }
            let nk = normalize_key(key);
            for (k, v) in o {
                if normalize_key(k) == nk {
                    return self.json_to_v(v, path);
                }
            }
        }
        let nk = normalize_key(key);
        let vals: Vec<V> = note.parsed.fields.iter().filter(|(k, _)| k == key || normalize_key(k) == nk).map(|(_, v)| self.raw_to_v(v, path)).collect();
        match vals.len() {
            0 => V::Null,
            1 => vals.into_iter().next().unwrap(),
            _ => V::List(vals),
        }
    }

    fn tasks_of(&self, path: &str) -> Vec<TaskV> {
        let Some(note) = self.idx.notes.get(path) else { return Vec::new() };
        note.parsed
            .tasks
            .iter()
            .map(|t| {
                let mut fields = Vec::new();
                static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
                let re = R.get_or_init(|| Regex::new(r"[\[(]([\p{L}\p{N}_\-]+)::\s*([^\])]*)[\])]").unwrap());
                for c in re.captures_iter(&t.text) {
                    fields.push((c[1].to_string(), self.raw_to_v(&c[2], path)));
                }
                TaskV { path: path.to_string(), line: t.line, text: t.text.clone(), status: t.status, fields }
            })
            .collect()
    }

    fn file_field(&self, path: &str, name: &str) -> V {
        let Some(entry) = self.idx.files.get(path) else { return V::Null };
        let note = self.idx.notes.get(path);
        let fname = path.rsplit('/').next().unwrap_or(path);
        match name {
            "name" => V::Str(strip_md(fname).to_string()),
            "path" => V::Str(path.to_string()),
            "folder" => V::Str(dir_of(path).to_string()),
            "ext" => V::Str(fname.rsplit_once('.').map(|x| x.1.to_string()).unwrap_or_default()),
            "size" => V::Num(entry.size as f64),
            "ctime" => V::Date(entry.ctime, true),
            "mtime" => V::Date(entry.mtime, true),
            "cday" => V::Date(entry.ctime / DAY * DAY, false),
            "mday" => V::Date(entry.mtime / DAY * DAY, false),
            "link" => self.link_to(path),
            "tags" => {
                let mut out: Vec<V> = Vec::new();
                if let Some(n) = note {
                    for t in &n.parsed.tags {
                        let mut acc = String::new();
                        for part in t.split('/') {
                            if !acc.is_empty() {
                                acc.push('/');
                            }
                            acc.push_str(part);
                            let s = V::Str(format!("#{acc}"));
                            if !out.iter().any(|x| eq_v(x, &s)) {
                                out.push(s);
                            }
                        }
                    }
                }
                V::List(out)
            }
            "etags" => V::List(note.map(|n| n.parsed.tags.iter().map(|t| V::Str(format!("#{t}"))).collect()).unwrap_or_default()),
            "aliases" => V::List(note.map(|n| n.parsed.aliases.iter().map(|a| V::Str(a.clone())).collect()).unwrap_or_default()),
            "inlinks" => V::List(self.inlinks().get(path).map(|v| v.iter().map(|p| self.link_to(p)).collect()).unwrap_or_default()),
            "outlinks" => V::List(self.idx.outlinks(path).iter().map(|p| self.link_to(p)).collect()),
            "tasks" => V::List(self.tasks_of(path).into_iter().map(|t| V::Task(Box::new(t))).collect()),
            "starred" => V::Bool(false),
            "day" => {
                let stem = strip_md(fname);
                if stem.len() >= 10 {
                    if let Some(d) = parse_date(&stem[..10]) {
                        return V::Date(d.0, false);
                    }
                }
                match self.page_field(path, "date") {
                    V::Date(ms, _) => V::Date(ms / DAY * DAY, false),
                    _ => V::Null,
                }
            }
            "words" => V::Num(note.map(|n| n.parsed.words as f64).unwrap_or(0.0)),
            _ => V::Null,
        }
    }

    pub fn get_var(&self, row: &Row, name: &str) -> V {
        for (k, v) in row.vars.iter().rev() {
            if k == name {
                return v.clone();
            }
        }
        if name == "this" {
            return V::Page(self.this.clone());
        }
        if let Some(t) = &row.task {
            match name {
                "text" => return V::Str(t.text.clone()),
                "completed" => return V::Bool(t.status == 'x' || t.status == 'X'),
                "checked" => return V::Bool(t.status != ' '),
                "status" => return V::Str(t.status.to_string()),
                "line" => return V::Num(t.line as f64),
                "fullyCompleted" => return V::Bool(t.status == 'x' || t.status == 'X'),
                "link" => return V::Link(t.path.clone(), None),
                _ => {}
            }
            let nk = normalize_key(name);
            if let Some((_, v)) = t.fields.iter().find(|(k, _)| k == name || normalize_key(k) == nk) {
                return v.clone();
            }
        }
        let Some(p) = &row.path else { return V::Null };
        match name {
            "file" => V::File(p.clone()),
            "note" => V::Page(p.clone()),
            "formula" => V::Obj(Vec::new()),
            _ => self.page_field(p, name),
        }
    }

    fn field_of(&self, base: &V, name: &str, row: &Row) -> V {
        match base {
            V::Page(p) => {
                if name == "file" {
                    V::File(p.clone())
                } else {
                    self.page_field(p, name)
                }
            }
            V::File(p) => self.file_field(p, name),
            V::Link(p, _) => {
                if self.idx.notes.contains_key(p) {
                    if name == "file" {
                        V::File(p.clone())
                    } else {
                        self.page_field(p, name)
                    }
                } else {
                    V::Null
                }
            }
            V::Obj(o) => o.iter().find(|(k, _)| k == name).map(|x| x.1.clone()).unwrap_or(V::Null),
            V::Task(t) => {
                let mut r = Row { path: Some(t.path.clone()), task: Some((**t).clone()), vars: Vec::new() };
                r.vars.clear();
                self.get_var(&r, name)
            }
            V::List(l) => {
                let mut out = Vec::new();
                for x in l {
                    match self.field_of(x, name, row) {
                        V::List(inner) => out.extend(inner),
                        V::Null => {}
                        v => out.push(v),
                    }
                }
                V::List(out)
            }
            V::Date(ms, _) => {
                let d = ms_to_ndt(*ms);
                match name {
                    "year" => V::Num(d.year() as f64),
                    "month" => V::Num(d.month() as f64),
                    "day" => V::Num(d.day() as f64),
                    "hour" => V::Num(d.hour() as f64),
                    "minute" => V::Num(d.minute() as f64),
                    "second" => V::Num(d.second() as f64),
                    "weekday" => V::Num(d.weekday().number_from_monday() as f64),
                    "week" => V::Num(d.iso_week().week() as f64),
                    _ => V::Null,
                }
            }
            V::Dur(ms) => match name {
                "years" => V::Num(*ms as f64 / (365.0 * DAY as f64)),
                "months" => V::Num(*ms as f64 / (30.0 * DAY as f64)),
                "weeks" => V::Num(*ms as f64 / (7.0 * DAY as f64)),
                "days" => V::Num(*ms as f64 / DAY as f64),
                "hours" => V::Num(*ms as f64 / 3_600_000.0),
                "minutes" => V::Num(*ms as f64 / 60_000.0),
                "seconds" => V::Num(*ms as f64 / 1000.0),
                "milliseconds" => V::Num(*ms as f64),
                _ => V::Null,
            },
            _ => V::Null,
        }
    }

    pub fn eval(&self, e: &E, row: &Row) -> V {
        match e {
            E::Lit(v) => v.clone(),
            E::Var(n) => self.get_var(row, n),
            E::Field(b, n) => {
                // `formula.x` (Bases): evaluate the named formula for this row.
                if let E::Var(v) = &**b {
                    if v == "formula" && row.vars.iter().all(|(k, _)| k != "formula") {
                        return self.formula(n, row);
                    }
                }
                let base = self.eval(b, row);
                self.field_of(&base, n, row)
            }
            E::Index(b, i) => {
                let base = self.eval(b, row);
                let idx = self.eval(i, row);
                match (&base, &idx) {
                    (V::List(l), V::Num(n)) => {
                        let k = if *n < 0.0 { l.len() as i64 + *n as i64 } else { *n as i64 };
                        l.get(k.max(0) as usize).cloned().filter(|_| k >= 0).unwrap_or(V::Null)
                    }
                    (_, V::Str(s)) => self.field_of(&base, s, row),
                    (V::Str(s), V::Num(n)) => s.chars().nth(*n as usize).map(|c| V::Str(c.to_string())).unwrap_or(V::Null),
                    _ => V::Null,
                }
            }
            E::Un('-', x) => match self.eval(x, row) {
                V::Num(n) => V::Num(-n),
                V::Dur(d) => V::Dur(-d),
                _ => V::Null,
            },
            E::Un(_, x) => V::Bool(!self.eval(x, row).truthy()),
            E::Bin(op, a, b) => self.binary(op, a, b, row),
            E::List(items) => V::List(items.iter().map(|x| self.eval(x, row)).collect()),
            E::Obj(items) => V::Obj(items.iter().map(|(k, x)| (k.clone(), self.eval(x, row))).collect()),
            E::Lambda(p, b) => V::Lambda(Rc::new(Lam { params: p.clone(), body: (**b).clone() })),
            E::Call(name, args) => {
                // `date(today)`, `date(eoy)`: a bare word that names a moment is the word itself.
                if name == "date" && args.len() == 1 {
                    if let E::Var(w) = &args[0] {
                        let lw = w.to_ascii_lowercase();
                        if ["today", "now", "tomorrow", "yesterday", "sow", "eow", "som", "eom", "soy", "eoy"].contains(&lw.as_str()) && matches!(self.get_var(row, w), V::Null) {
                            return self.call("date", vec![V::Str(lw)], row);
                        }
                    }
                }
                let vals: Vec<V> = args.iter().map(|a| self.eval(a, row)).collect();
                self.call(name, vals, row)
            }
            E::Method(obj, name, args) => {
                let o = self.eval(obj, row);
                let mut vals: Vec<V> = vec![o.clone()];
                vals.extend(args.iter().map(|a| self.eval(a, row)));
                let ln = name.to_ascii_lowercase();
                match (&o, ln.as_str()) {
                    (V::File(p), "hastag") => {
                        let tags = self.file_field(p, "tags");
                        let want: Vec<String> = vals[1..].iter().map(|v| to_str(v).trim_start_matches('#').to_lowercase()).collect();
                        V::Bool(matches!(&tags, V::List(l) if l.iter().any(|t| { let s = to_str(t).trim_start_matches('#').to_lowercase(); want.iter().any(|w| &s == w || s.starts_with(&format!("{w}/"))) })))
                    }
                    (V::File(p), "infolder") => {
                        let f = to_str(vals.get(1).unwrap_or(&V::Null)).trim_matches('/').to_string();
                        let folder = dir_of(p);
                        V::Bool(f.is_empty() || folder == f || folder.starts_with(&format!("{f}/")))
                    }
                    (V::File(p), "haslink") => {
                        let target = match vals.get(1) {
                            Some(V::Link(t, _)) | Some(V::Page(t)) | Some(V::File(t)) => t.clone(),
                            Some(v) => to_str(v),
                            None => String::new(),
                        };
                        let outs = self.idx.outlinks(p);
                        V::Bool(outs.iter().any(|o| o == &target || strip_md(o.rsplit('/').next().unwrap_or(o)).eq_ignore_ascii_case(&target)))
                    }
                    (V::File(p) | V::Page(p), "hasproperty") => {
                        let k = to_str(vals.get(1).unwrap_or(&V::Null));
                        V::Bool(!matches!(self.page_field(p, &k), V::Null))
                    }
                    _ => self.call(&ln, vals, row),
                }
            }
        }
    }

    fn formula(&self, name: &str, row: &Row) -> V {
        let Some(e) = self.formulas.get(name) else { return V::Null };
        if self.depth.get() > 16 {
            return V::Null;
        }
        self.depth.set(self.depth.get() + 1);
        let v = self.eval(e, row);
        self.depth.set(self.depth.get() - 1);
        v
    }

    fn binary(&self, op: &str, a: &E, b: &E, row: &Row) -> V {
        if op == "&" {
            let l = self.eval(a, row);
            return if !l.truthy() { V::Bool(false) } else { V::Bool(self.eval(b, row).truthy()) };
        }
        if op == "|" {
            let l = self.eval(a, row);
            return if l.truthy() { V::Bool(true) } else { V::Bool(self.eval(b, row).truthy()) };
        }
        let l = self.eval(a, row);
        let r = self.eval(b, row);
        match op {
            "=" => V::Bool(eq_v(&l, &r)),
            "!=" => V::Bool(!eq_v(&l, &r)),
            // A missing value is neither smaller nor larger than anything (Dataview itself ranks null lowest,
            // which makes `WHERE due < today` match every note without a due date).
            "<" | ">" | "<=" | ">=" if matches!(l, V::Null) || matches!(r, V::Null) => V::Bool(false),
            "<" => V::Bool(cmp_v(&l, &r) == Ordering::Less),
            ">" => V::Bool(cmp_v(&l, &r) == Ordering::Greater),
            "<=" => V::Bool(cmp_v(&l, &r) != Ordering::Greater),
            ">=" => V::Bool(cmp_v(&l, &r) != Ordering::Less),
            "+" => match (&l, &r) {
                (V::Num(x), V::Num(y)) => V::Num(x + y),
                (V::Date(d, t), V::Dur(u)) | (V::Dur(u), V::Date(d, t)) => V::Date(d + u, *t || u % DAY != 0),
                (V::Dur(x), V::Dur(y)) => V::Dur(x + y),
                (V::List(x), V::List(y)) => V::List(x.iter().chain(y.iter()).cloned().collect()),
                (V::Null, _) | (_, V::Null) => V::Null,
                _ => V::Str(format!("{}{}", to_str(&l), to_str(&r))),
            },
            "-" => match (&l, &r) {
                (V::Num(x), V::Num(y)) => V::Num(x - y),
                (V::Date(x, _), V::Date(y, _)) => V::Dur(x - y),
                (V::Date(d, t), V::Dur(u)) => V::Date(d - u, *t || u % DAY != 0),
                (V::Dur(x), V::Dur(y)) => V::Dur(x - y),
                _ => V::Null,
            },
            "*" => match (&l, &r) {
                (V::Num(x), V::Num(y)) => V::Num(x * y),
                (V::Dur(d), V::Num(n)) | (V::Num(n), V::Dur(d)) => V::Dur((*d as f64 * n) as i64),
                (V::Str(s), V::Num(n)) => V::Str(s.repeat(n.max(0.0) as usize)),
                _ => V::Null,
            },
            "/" => match (&l, &r) {
                (V::Num(x), V::Num(y)) if *y != 0.0 => V::Num(x / y),
                (V::Dur(d), V::Num(n)) if *n != 0.0 => V::Dur((*d as f64 / n) as i64),
                _ => V::Null,
            },
            "%" => match (&l, &r) {
                (V::Num(x), V::Num(y)) if *y != 0.0 => V::Num(x % y),
                _ => V::Null,
            },
            _ => V::Null,
        }
    }

    fn call_lambda(&self, f: &V, args: Vec<V>, row: &Row) -> V {
        let V::Lambda(l) = f else { return V::Null };
        let mut r = row.clone();
        for (p, a) in l.params.iter().zip(args) {
            r.vars.push((p.clone(), a));
        }
        self.eval(&l.body, &r)
    }

    fn call(&self, name: &str, a: Vec<V>, row: &Row) -> V {
        let arg = |i: usize| a.get(i).cloned().unwrap_or(V::Null);
        let num = |v: &V| match v {
            V::Num(n) => Some(*n),
            _ => None,
        };
        match name {
            "length" => match arg(0) {
                V::List(l) => V::Num(l.len() as f64),
                V::Str(s) => V::Num(s.chars().count() as f64),
                V::Obj(o) => V::Num(o.len() as f64),
                _ => V::Num(0.0),
            },
            "contains" | "icontains" | "econtains" => {
                let ci = name == "icontains";
                let needle = arg(1);
                match arg(0) {
                    V::Str(s) => {
                        let n = to_str(&needle);
                        V::Bool(if ci { s.to_lowercase().contains(&n.to_lowercase()) } else if name == "econtains" { s == n } else { s.contains(&n) })
                    }
                    V::List(l) => V::Bool(l.iter().any(|x| match (x, &needle) {
                        (V::Str(p), V::Str(q)) if ci => p.eq_ignore_ascii_case(q),
                        (V::Str(p), V::Str(q)) if name == "contains" => p == q,
                        (p, q) => eq_v(p, q),
                    })),
                    V::Obj(o) => V::Bool(o.iter().any(|(k, _)| *k == to_str(&needle))),
                    _ => V::Bool(false),
                }
            }
            "containsword" => V::Bool(to_str(&arg(0)).to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == to_str(&arg(1)).to_lowercase())),
            "startswith" => V::Bool(to_str(&arg(0)).starts_with(&to_str(&arg(1)))),
            "endswith" => V::Bool(to_str(&arg(0)).ends_with(&to_str(&arg(1)))),
            "lower" | "tolowercase" => V::Str(to_str(&arg(0)).to_lowercase()),
            "upper" | "touppercase" => V::Str(to_str(&arg(0)).to_uppercase()),
            "trim" => V::Str(to_str(&arg(0)).trim().to_string()),
            "replace" => V::Str(to_str(&arg(0)).replace(&to_str(&arg(1)), &to_str(&arg(2)))),
            "regextest" | "regexmatch" => match Regex::new(&to_str(&arg(0)).to_string()) {
                Ok(re) => {
                    let s = to_str(&arg(1));
                    if name == "regexmatch" {
                        V::Bool(re.find(&s).is_some_and(|m| m.start() == 0 && m.end() == s.len()))
                    } else {
                        V::Bool(re.is_match(&s))
                    }
                }
                Err(_) => V::Null,
            },
            "regexreplace" => match Regex::new(&to_str(&arg(1))) {
                Ok(re) => V::Str(re.replace_all(&to_str(&arg(0)), to_str(&arg(2)).as_str()).into_owned()),
                Err(_) => V::Null,
            },
            "split" => {
                let s = to_str(&arg(0));
                let sep = to_str(&arg(1));
                V::List(match Regex::new(&sep) {
                    Ok(re) => re.split(&s).map(|x| V::Str(x.to_string())).collect(),
                    Err(_) => s.split(&sep).map(|x| V::Str(x.to_string())).collect(),
                })
            }
            "join" => match arg(0) {
                V::List(l) => V::Str(l.iter().map(to_str).collect::<Vec<_>>().join(&if a.len() > 1 { to_str(&arg(1)) } else { ", ".to_string() })),
                v => V::Str(to_str(&v)),
            },
            "substring" => {
                let s: Vec<char> = to_str(&arg(0)).chars().collect();
                let from = num(&arg(1)).unwrap_or(0.0).max(0.0) as usize;
                let to = num(&arg(2)).map(|n| n.max(0.0) as usize).unwrap_or(s.len()).min(s.len());
                V::Str(if from >= to { String::new() } else { s[from..to].iter().collect() })
            }
            "slice" => match arg(0) {
                V::List(l) => {
                    let from = num(&arg(1)).unwrap_or(0.0).max(0.0) as usize;
                    let to = num(&arg(2)).map(|n| n.max(0.0) as usize).unwrap_or(l.len()).min(l.len());
                    V::List(if from >= to { vec![] } else { l[from..to].to_vec() })
                }
                V::Str(s) => {
                    let c: Vec<char> = s.chars().collect();
                    let from = num(&arg(1)).unwrap_or(0.0).max(0.0) as usize;
                    let to = num(&arg(2)).map(|n| n.max(0.0) as usize).unwrap_or(c.len()).min(c.len());
                    V::Str(if from >= to { String::new() } else { c[from..to].iter().collect() })
                }
                _ => V::Null,
            },
            "truncate" => {
                let s = to_str(&arg(0));
                let n = num(&arg(1)).unwrap_or(0.0) as usize;
                if s.chars().count() <= n {
                    V::Str(s)
                } else {
                    V::Str(s.chars().take(n.saturating_sub(3)).collect::<String>() + "...")
                }
            }
            "round" => match (num(&arg(0)), num(&arg(1))) {
                (Some(x), Some(d)) => {
                    let f = 10f64.powi(d as i32);
                    V::Num((x * f).round() / f)
                }
                (Some(x), None) => V::Num(x.round()),
                _ => V::Null,
            },
            "floor" => num(&arg(0)).map(|x| V::Num(x.floor())).unwrap_or(V::Null),
            "ceil" => num(&arg(0)).map(|x| V::Num(x.ceil())).unwrap_or(V::Null),
            "trunc" => num(&arg(0)).map(|x| V::Num(x.trunc())).unwrap_or(V::Null),
            "abs" => num(&arg(0)).map(|x| V::Num(x.abs())).unwrap_or(V::Null),
            "min" | "max" => {
                let items: Vec<V> = if a.len() == 1 { if let V::List(l) = &a[0] { l.clone() } else { a.clone() } } else { a.clone() };
                let items: Vec<V> = items.into_iter().filter(|v| !matches!(v, V::Null)).collect();
                let pick = if name == "min" { items.into_iter().min_by(cmp_v) } else { items.into_iter().max_by(cmp_v) };
                pick.unwrap_or(V::Null)
            }
            "sum" | "product" | "average" => {
                let items: Vec<f64> = match arg(0) {
                    V::List(l) => l.iter().filter_map(|v| num(v)).collect(),
                    V::Num(n) => vec![n],
                    _ => vec![],
                };
                if items.is_empty() {
                    return if name == "sum" { V::Num(0.0) } else if name == "product" { V::Num(1.0) } else { V::Null };
                }
                match name {
                    "sum" => V::Num(items.iter().sum()),
                    "product" => V::Num(items.iter().product()),
                    _ => V::Num(items.iter().sum::<f64>() / items.len() as f64),
                }
            }
            "reverse" => match arg(0) {
                V::List(mut l) => {
                    l.reverse();
                    V::List(l)
                }
                v => v,
            },
            "sort" => match arg(0) {
                V::List(mut l) => {
                    l.sort_by(cmp_v);
                    V::List(l)
                }
                v => v,
            },
            "unique" => match arg(0) {
                V::List(l) => {
                    let mut out: Vec<V> = Vec::new();
                    for x in l {
                        if !out.iter().any(|y| eq_v(y, &x)) {
                            out.push(x);
                        }
                    }
                    V::List(out)
                }
                v => v,
            },
            "nonnull" => match arg(0) {
                V::List(l) => V::List(l.into_iter().filter(|x| !matches!(x, V::Null)).collect()),
                v => v,
            },
            "flat" => match arg(0) {
                V::List(l) => {
                    let mut out = Vec::new();
                    for x in l {
                        if let V::List(inner) = x {
                            out.extend(inner);
                        } else {
                            out.push(x);
                        }
                    }
                    V::List(out)
                }
                v => v,
            },
            "filter" | "map" => {
                let (V::List(l), f) = (arg(0), arg(1)) else { return V::Null };
                if name == "filter" {
                    V::List(l.into_iter().filter(|x| self.call_lambda(&f, vec![x.clone()], row).truthy()).collect())
                } else {
                    V::List(l.into_iter().map(|x| self.call_lambda(&f, vec![x], row)).collect())
                }
            }
            "any" | "all" | "none" => {
                let items: Vec<V> = match (arg(0), a.get(1)) {
                    (V::List(l), Some(f @ V::Lambda(_))) => l.into_iter().map(|x| self.call_lambda(f, vec![x], row)).collect(),
                    (V::List(l), _) => l,
                    (v, _) => vec![v],
                };
                match name {
                    "any" => V::Bool(items.iter().any(V::truthy)),
                    "all" => V::Bool(items.iter().all(V::truthy)),
                    _ => V::Bool(!items.iter().any(V::truthy)),
                }
            }
            "list" | "array" => {
                if a.len() == 1 {
                    if let V::List(_) = &a[0] {
                        return a[0].clone();
                    }
                }
                V::List(a)
            }
            "typeof" => V::Str(
                match arg(0) {
                    V::Null => "null",
                    V::Bool(_) => "boolean",
                    V::Num(_) => "number",
                    V::Str(_) => "string",
                    V::Date(..) => "date",
                    V::Dur(_) => "duration",
                    V::Link(..) => "link",
                    V::Page(_) | V::File(_) => "object",
                    V::List(_) => "array",
                    V::Obj(_) => "object",
                    V::Task(_) => "object",
                    V::Lambda(_) => "function",
                }
                .to_string(),
            ),
            "choice" | "if" => {
                if arg(0).truthy() {
                    arg(1)
                } else {
                    arg(2)
                }
            }
            "default" | "ldefault" => {
                if matches!(arg(0), V::Null) {
                    arg(1)
                } else {
                    arg(0)
                }
            }
            "isnull" => V::Bool(matches!(arg(0), V::Null)),
            "number" => match arg(0) {
                V::Num(n) => V::Num(n),
                V::Str(s) => {
                    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
                    let re = R.get_or_init(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap());
                    re.find(&s).and_then(|m| m.as_str().parse().ok()).map(V::Num).unwrap_or(V::Null)
                }
                _ => V::Null,
            },
            "string" | "tostring" => V::Str(to_str(&arg(0))),
            "link" => match arg(0) {
                V::Str(s) => match self.resolve_link_text(&s, &self.this) {
                    V::Link(p, d) => V::Link(p, a.get(1).map(to_str).or(d)),
                    v => v,
                },
                V::Page(p) | V::File(p) => V::Link(p, a.get(1).map(to_str)),
                v => v,
            },
            "date" => match arg(0) {
                V::Str(s) => match s.to_lowercase().as_str() {
                    "today" => V::Date(ndt_to_ms(&self.now.date().and_hms_opt(0, 0, 0).unwrap()), false),
                    "now" => V::Date(ndt_to_ms(&self.now), true),
                    "tomorrow" => V::Date(ndt_to_ms(&self.now.date().and_hms_opt(0, 0, 0).unwrap()) + DAY, false),
                    "yesterday" => V::Date(ndt_to_ms(&self.now.date().and_hms_opt(0, 0, 0).unwrap()) - DAY, false),
                    w @ ("sow" | "eow" | "som" | "eom" | "soy" | "eoy") => {
                        let d = self.now.date();
                        let r = match w {
                            "sow" => d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64),
                            "eow" => d + chrono::Duration::days(6 - d.weekday().num_days_from_monday() as i64),
                            "som" => d.with_day(1).unwrap(),
                            "eom" => {
                                let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
                                NaiveDate::from_ymd_opt(y, m, 1).unwrap() - chrono::Duration::days(1)
                            }
                            "soy" => NaiveDate::from_ymd_opt(d.year(), 1, 1).unwrap(),
                            _ => NaiveDate::from_ymd_opt(d.year(), 12, 31).unwrap(),
                        };
                        V::Date(ndt_to_ms(&r.and_hms_opt(0, 0, 0).unwrap()), false)
                    }
                    _ => parse_date(&s).map(|(m, t)| V::Date(m, t)).unwrap_or(V::Null),
                },
                V::Date(m, t) => V::Date(m, t),
                V::Link(p, _) | V::Page(p) => match self.file_field(&p, "day") {
                    V::Null => V::Null,
                    v => v,
                },
                _ => V::Null,
            },
            "dur" | "duration" => match arg(0) {
                V::Str(s) => parse_dur(&s).map(V::Dur).unwrap_or(V::Null),
                V::Dur(d) => V::Dur(d),
                _ => V::Null,
            },
            "striptime" => match arg(0) {
                V::Date(m, _) => V::Date(m.div_euclid(DAY) * DAY, false),
                v => v,
            },
            "dateformat" => match (arg(0), arg(1)) {
                (V::Date(m, _), V::Str(f)) => V::Str(crate::template::format_moment(&luxon_to_moment(&f), &ms_to_ndt(m), "en")),
                _ => V::Null,
            },
            "object" => {
                let mut o = Vec::new();
                for ch in a.chunks(2) {
                    if ch.len() == 2 {
                        o.push((to_str(&ch[0]), ch[1].clone()));
                    }
                }
                V::Obj(o)
            }
            "extract" => match arg(0) {
                V::Obj(o) => V::List(a[1..].iter().map(|k| o.iter().find(|(n, _)| *n == to_str(k)).map(|x| x.1.clone()).unwrap_or(V::Null)).collect()),
                _ => V::Null,
            },
            "isempty" => V::Bool(!arg(0).truthy()),
            "tostring_" => V::Null,
            _ => V::Null,
        }
    }

    // ───────────── queries ─────────────

    fn pages(&self) -> Arc<Vec<String>> {
        self.idx.sorted_paths()
    }

    fn eval_src(&self, s: &Src, universe: &[String]) -> HashSet<String> {
        match s {
            Src::Tag(t) => {
                let t = t.to_lowercase();
                universe
                    .iter()
                    .filter(|p| self.idx.notes[*p].parsed.tags.iter().any(|x| { let x = x.to_lowercase(); x == t || x.starts_with(&format!("{t}/")) }))
                    .cloned()
                    .collect()
            }
            Src::Folder(f) => {
                let f = f.to_lowercase();
                universe
                    .iter()
                    .filter(|p| {
                        let l = p.to_lowercase();
                        f.is_empty() || l == f || l == format!("{f}.md") || l.starts_with(&format!("{f}/"))
                    })
                    .cloned()
                    .collect()
            }
            Src::Link(l) => match self.resolve_link_text(l, &self.this) {
                V::Link(target, _) => self.inlinks().get(&target).map(|v| v.iter().cloned().collect()).unwrap_or_default(),
                _ => HashSet::new(),
            },
            Src::Outgoing(l) => match self.resolve_link_text(l, &self.this) {
                V::Link(target, _) => self.idx.outlinks(&target).into_iter().filter(|p| self.idx.notes.contains_key(p)).collect(),
                _ => HashSet::new(),
            },
            Src::Not(x) => {
                let inner = self.eval_src(x, universe);
                universe.iter().filter(|p| !inner.contains(*p)).cloned().collect()
            }
            Src::And(a, b) => {
                let (x, y) = (self.eval_src(a, universe), self.eval_src(b, universe));
                x.intersection(&y).cloned().collect()
            }
            Src::Or(a, b) => {
                let mut x = self.eval_src(a, universe);
                x.extend(self.eval_src(b, universe));
                x
            }
        }
    }

    pub fn run(&self, q: &Query) -> QueryOut {
        let t0 = std::time::Instant::now();
        let universe = self.pages();
        let mut paths: Vec<String> = match &q.from {
            Some(s) => {
                let set = self.eval_src(s, &universe);
                universe.iter().filter(|p| set.contains(*p)).cloned().collect()
            }
            None => universe.to_vec(),
        };
        // The note that holds the query is part of its own result only when it matches (Dataview does the same).
        let touched = paths.clone();
        let mut rows: Vec<Row> = Vec::new();
        if q.kind == Kind::Task {
            for p in paths.drain(..) {
                for t in self.tasks_of(&p) {
                    rows.push(Row { path: Some(p.clone()), task: Some(t), vars: Vec::new() });
                }
            }
        } else {
            rows = paths.into_iter().map(|p| Row { path: Some(p), task: None, vars: Vec::new() }).collect();
        }
        let mut grouped = false;
        let mut group_name = String::from("Group");
        for op in &q.ops {
            match op {
                Op::Where(e) => rows.retain(|r| self.eval(e, r).truthy()),
                Op::Sort(keys) => {
                    let mut keyed: Vec<(Vec<V>, Row)> = rows.drain(..).map(|r| (keys.iter().map(|(e, _)| self.eval(e, &r)).collect(), r)).collect();
                    keyed.sort_by(|a, b| {
                        for (i, (_, desc)) in keys.iter().enumerate() {
                            let o = cmp_v(&a.0[i], &b.0[i]);
                            let o = if *desc { o.reverse() } else { o };
                            if o != Ordering::Equal {
                                return o;
                            }
                        }
                        Ordering::Equal
                    });
                    rows = keyed.into_iter().map(|x| x.1).collect();
                }
                Op::Limit(e) => {
                    if let V::Num(n) = self.eval(e, &Row::default()) {
                        rows.truncate(n.max(0.0) as usize);
                    }
                }
                Op::Flatten(e, name) => {
                    let mut out = Vec::new();
                    for r in rows.drain(..) {
                        match self.eval(e, &r) {
                            V::List(l) => {
                                for x in l {
                                    let mut n = r.clone();
                                    n.vars.push((name.clone(), x));
                                    out.push(n);
                                }
                            }
                            V::Null => {}
                            v => {
                                let mut n = r.clone();
                                n.vars.push((name.clone(), v));
                                out.push(n);
                            }
                        }
                    }
                    rows = out;
                }
                Op::Group(e, name) => {
                    let mut groups: Vec<(V, Vec<Row>)> = Vec::new();
                    for r in rows.drain(..) {
                        let k = self.eval(e, &r);
                        match groups.iter_mut().find(|(gk, _)| eq_v(gk, &k)) {
                            Some(g) => g.1.push(r),
                            None => groups.push((k, vec![r])),
                        }
                    }
                    groups.sort_by(|a, b| cmp_v(&a.0, &b.0));
                    rows = groups
                        .into_iter()
                        .map(|(k, members)| {
                            let items: Vec<V> = members
                                .iter()
                                .map(|m| match (&m.task, &m.path) {
                                    (Some(t), _) => V::Task(Box::new(t.clone())),
                                    (None, Some(p)) => V::Page(p.clone()),
                                    _ => V::Null,
                                })
                                .collect();
                            Row { path: None, task: None, vars: vec![(name.clone(), k.clone()), ("key".into(), k), ("rows".into(), V::List(items))] }
                        })
                        .collect();
                    grouped = true;
                    group_name = name.clone();
                }
            }
        }
        let total = rows.len();
        let mut out = QueryOut { kind: String::new(), headers: Vec::new(), rows: Vec::new(), groups: None, total, ms: 0, error: None, touched: Vec::new(), touched_all: false };
        if touched.len() > 400 {
            out.touched_all = true;
        } else {
            out.touched = touched;
        }
        match q.kind {
            Kind::Table => {
                out.kind = "table".into();
                if !q.without_id {
                    out.headers.push(if grouped { group_name.clone() } else { "File".into() });
                }
                out.headers.extend(q.fields.iter().map(|f| f.name.clone()));
                for r in &rows {
                    let mut cells = Vec::new();
                    if !q.without_id {
                        cells.push(if grouped { self.to_json(&self.get_var(r, &group_name)) } else { self.to_json(&r.path.as_ref().map(|p| V::Link(p.clone(), None)).unwrap_or(V::Null)) });
                    }
                    for f in &q.fields {
                        cells.push(self.to_json(&self.eval(&f.expr, r)));
                    }
                    out.rows.push(cells);
                }
            }
            Kind::List => {
                out.kind = "list".into();
                for r in &rows {
                    let id = if grouped { self.get_var(r, &group_name) } else { r.path.as_ref().map(|p| V::Link(p.clone(), None)).unwrap_or(V::Null) };
                    let mut cells = Vec::new();
                    if !q.without_id {
                        cells.push(self.to_json(&id));
                    }
                    if let Some(f) = q.fields.first() {
                        cells.push(self.to_json(&self.eval(&f.expr, r)));
                    }
                    out.rows.push(cells);
                }
            }
            Kind::Task => {
                out.kind = "task".into();
                if grouped {
                    let mut gs = Vec::new();
                    for r in &rows {
                        let key = self.to_json(&self.get_var(r, &group_name));
                        let tasks = match self.get_var(r, "rows") {
                            V::List(l) => l.iter().map(|t| self.to_json(t)).collect(),
                            _ => Vec::new(),
                        };
                        gs.push(json!({ "key": key, "tasks": tasks }));
                    }
                    out.groups = Some(gs);
                } else {
                    for r in &rows {
                        if let Some(t) = &r.task {
                            out.rows.push(vec![self.to_json(&V::Task(Box::new(t.clone())))]);
                        }
                    }
                }
            }
            Kind::Calendar => {
                out.kind = "calendar".into();
                out.headers = vec!["date".into(), "file".into()];
                let f = &q.fields[0];
                for r in &rows {
                    if let V::Date(ms, _) = self.eval(&f.expr, r) {
                        out.rows.push(vec![json!({ "t": "date", "v": date_string(ms, false) }), self.to_json(&r.path.as_ref().map(|p| V::Link(p.clone(), None)).unwrap_or(V::Null))]);
                    }
                }
            }
        }
        out.ms = t0.elapsed().as_millis() as u64;
        out
    }

    pub fn to_json(&self, v: &V) -> J {
        match v {
            V::Null => J::Null,
            V::Bool(b) => json!(b),
            V::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    json!(*n as i64)
                } else {
                    json!(n)
                }
            }
            V::Str(s) => json!(s),
            V::Date(ms, t) => json!({ "t": "date", "v": date_string(*ms, *t) }),
            V::Dur(ms) => json!({ "t": "dur", "v": dur_string(*ms) }),
            V::Link(p, d) => {
                let exists = self.idx.files.contains_key(p);
                let name = d.clone().unwrap_or_else(|| strip_md(p.rsplit('/').next().unwrap_or(p)).to_string());
                json!({ "t": "link", "path": p, "name": name, "exists": exists })
            }
            V::Page(p) | V::File(p) => self.to_json(&V::Link(p.clone(), None)),
            V::List(l) => J::Array(l.iter().map(|x| self.to_json(x)).collect()),
            V::Obj(o) => json!({ "t": "obj", "v": o.iter().map(|(k, x)| (k.clone(), self.to_json(x))).collect::<serde_json::Map<String, J>>() }),
            V::Task(t) => json!({ "t": "task", "path": t.path, "line": t.line, "text": t.text, "status": t.status.to_string(), "completed": t.status == 'x' || t.status == 'X' }),
            V::Lambda(_) => J::Null,
        }
    }
}

pub fn to_str(v: &V) -> String {
    match v {
        V::Null => String::new(),
        V::Bool(b) => b.to_string(),
        V::Num(n) => num_string(*n),
        V::Str(s) => s.clone(),
        V::Date(ms, t) => date_string(*ms, *t),
        V::Dur(ms) => dur_string(*ms),
        V::Link(p, d) => d.clone().unwrap_or_else(|| strip_md(p.rsplit('/').next().unwrap_or(p)).to_string()),
        V::Page(p) | V::File(p) => strip_md(p.rsplit('/').next().unwrap_or(p)).to_string(),
        V::List(l) => l.iter().map(to_str).collect::<Vec<_>>().join(", "),
        V::Obj(_) => "[object]".into(),
        V::Task(t) => t.text.clone(),
        V::Lambda(_) => String::new(),
    }
}

/// Luxon's tokens (`yyyy-MM-dd HH:mm`, `EEE`) as moment's, which `template::format_moment` reads.
fn luxon_to_moment(f: &str) -> String {
    f.replace("yyyy", "YYYY").replace("yy", "YY").replace("dd", "DD").replace("EEEE", "dddd").replace("EEE", "ddd").replace("MMMM", "MMMM")
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct QueryOut {
    pub kind: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<J>>,
    pub groups: Option<Vec<J>>,
    pub total: usize,
    pub ms: u64,
    pub error: Option<DqlError>,
    /// Notes the query read from (empty with `touched_all` when there are many).
    pub touched: Vec<String>,
    pub touched_all: bool,
}

impl QueryOut {
    pub fn failed(e: DqlError) -> QueryOut {
        QueryOut { kind: "error".into(), headers: vec![], rows: vec![], groups: None, total: 0, ms: 0, error: Some(e), touched: vec![], touched_all: false }
    }
}

/// Runs a query text for the note `this`.
pub fn run_query(idx: &Index, src: &str, this: &str) -> QueryOut {
    match parse_query(src) {
        Ok(q) => Ctx::new(idx, this).run(&q),
        Err(e) => QueryOut::failed(e),
    }
}

/// The text of an inline query (`= expr`) evaluated for the note `this`.
pub fn run_inline(idx: &Index, expr: &str, this: &str) -> J {
    match parse_expr(expr) {
        Ok(e) => {
            let ctx = Ctx::new(idx, this);
            let row = Row { path: Some(this.to_string()), task: None, vars: Vec::new() };
            json!({ "ok": true, "value": ctx.to_json(&ctx.eval(&e, &row)) })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// The body of a note without its frontmatter, for tests that need the same cut as the editor.
pub fn body_of(text: &str) -> &str {
    match split_frontmatter(text) {
        Some((_, start, _)) => &text[start..],
        None => text,
    }
}
