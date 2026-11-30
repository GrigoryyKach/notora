//! Date formatting with moment-style tokens, template variables and daily-note names.

use chrono::{Datelike, NaiveDateTime, Timelike};
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_RU: [&str; 12] = ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"];
const MONTHS_UK: [&str; 12] = ["січень", "лютий", "березень", "квітень", "травень", "червень", "липень", "серпень", "вересень", "жовтень", "листопад", "грудень"];
const MONTHS_RU_GEN: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const MONTHS_UK_GEN: [&str; 12] = ["січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня"];
const DAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const DAYS_RU: [&str; 7] = ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"];
const DAYS_UK: [&str; 7] = ["неділя", "понеділок", "вівторок", "середа", "четвер", "п'ятниця", "субота"];

fn month_name(lang: &str, m0: usize) -> &'static str {
    match lang {
        "ru" => MONTHS_RU[m0],
        "uk" => MONTHS_UK[m0],
        _ => MONTHS_EN[m0],
    }
}

/// The month as it stands after a day number ("30 ноября"): the genitive in Russian and Ukrainian.
fn month_name_after_day(lang: &str, m0: usize) -> &'static str {
    match lang {
        "ru" => MONTHS_RU_GEN[m0],
        "uk" => MONTHS_UK_GEN[m0],
        _ => MONTHS_EN[m0],
    }
}

fn day_name(lang: &str, d0: usize) -> &'static str {
    match lang {
        "ru" => DAYS_RU[d0],
        "uk" => DAYS_UK[d0],
        _ => DAYS_EN[d0],
    }
}

fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn ordinal(lang: &str, n: u32) -> String {
    match lang {
        "ru" | "uk" => format!("{n}-й"),
        _ => {
            let suffix = match (n % 100, n % 10) {
                (11..=13, _) => "th",
                (_, 1) => "st",
                (_, 2) => "nd",
                (_, 3) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
    }
}

/// Formats a date with moment tokens: `YYYY YY MMMM MMM MM M DDDD DDD DD Do D dddd ddd dd d HH H hh h mm m ss s SSS
/// A a W WW Q X x`, and `[literal text]`. Month and weekday names exist in English, Russian and Ukrainian.
pub fn format_moment(fmt: &str, dt: &NaiveDateTime, lang: &str) -> String {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // True right after a day number and the spaces or [text] that follow it: a month there is in the genitive.
    let mut after_day = false;
    let starts = |i: usize, s: &str| -> bool { s.chars().enumerate().all(|(k, c)| chars.get(i + k) == Some(&c)) };
    let tokens = [
        "YYYY", "gggg", "GGGG", "MMMM", "DDDD", "dddd", "SSS", "MMM", "DDD", "ddd", "YY", "gg", "GG", "MM", "DD", "Do", "dd", "HH", "hh", "mm", "ss", "WW", "ww", "M", "D", "d", "H", "h", "m", "s", "A", "a", "W", "w", "Q", "X", "x",
    ];
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == ']') {
                out.extend(&chars[i + 1..i + 1 + end]);
                i += end + 2;
                continue;
            }
        }
        if chars[i] == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        let Some(tok) = tokens.iter().find(|t| starts(i, t)) else {
            if !chars[i].is_whitespace() {
                after_day = false;
            }
            out.push(chars[i]);
            i += 1;
            continue;
        };
        let was_after_day = after_day;
        after_day = matches!(*tok, "D" | "DD" | "Do");
        let wd = dt.weekday().num_days_from_sunday() as usize;
        let h12 = if dt.hour() % 12 == 0 { 12 } else { dt.hour() % 12 };
        match *tok {
            "YYYY" => out.push_str(&format!("{:04}", dt.year())),
            "YY" => out.push_str(&format!("{:02}", dt.year().rem_euclid(100))),
            "MMMM" => out.push_str(if was_after_day { month_name_after_day(lang, dt.month0() as usize) } else { month_name(lang, dt.month0() as usize) }),
            "MMM" => out.push_str(&short(if was_after_day { month_name_after_day(lang, dt.month0() as usize) } else { month_name(lang, dt.month0() as usize) }, 3)),
            "MM" => out.push_str(&format!("{:02}", dt.month())),
            "M" => out.push_str(&dt.month().to_string()),
            "DDDD" => out.push_str(&format!("{:03}", dt.ordinal())),
            "DDD" => out.push_str(&dt.ordinal().to_string()),
            "DD" => out.push_str(&format!("{:02}", dt.day())),
            "Do" => out.push_str(&ordinal(lang, dt.day())),
            "D" => out.push_str(&dt.day().to_string()),
            "dddd" => out.push_str(day_name(lang, wd)),
            "ddd" => out.push_str(&short(day_name(lang, wd), 3)),
            "dd" => out.push_str(&short(day_name(lang, wd), 2)),
            "d" => out.push_str(&wd.to_string()),
            "HH" => out.push_str(&format!("{:02}", dt.hour())),
            "H" => out.push_str(&dt.hour().to_string()),
            "hh" => out.push_str(&format!("{h12:02}")),
            "h" => out.push_str(&h12.to_string()),
            "mm" => out.push_str(&format!("{:02}", dt.minute())),
            "m" => out.push_str(&dt.minute().to_string()),
            "ss" => out.push_str(&format!("{:02}", dt.second())),
            "s" => out.push_str(&dt.second().to_string()),
            "SSS" => out.push_str(&format!("{:03}", dt.nanosecond() / 1_000_000)),
            "A" => out.push_str(if dt.hour() < 12 { "AM" } else { "PM" }),
            "a" => out.push_str(if dt.hour() < 12 { "am" } else { "pm" }),
            "WW" => out.push_str(&format!("{:02}", dt.iso_week().week())),
            "W" | "w" => out.push_str(&dt.iso_week().week().to_string()),
            "ww" => out.push_str(&format!("{:02}", dt.iso_week().week())),
            "gggg" | "GGGG" => out.push_str(&format!("{:04}", dt.iso_week().year())),
            "gg" | "GG" => out.push_str(&format!("{:02}", dt.iso_week().year().rem_euclid(100))),
            "Q" => out.push_str(&(dt.month0() / 3 + 1).to_string()),
            "X" => out.push_str(&dt.and_utc().timestamp().to_string()),
            "x" => out.push_str(&dt.and_utc().timestamp_millis().to_string()),
            _ => {}
        }
        i += tok.chars().count();
    }
    out
}

fn re_var() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\{\{\s*(title|date|time)\s*(?::([^}]*?))?\s*\}\}").unwrap())
}

pub struct Vars<'a> {
    pub title: &'a str,
    pub now: NaiveDateTime,
    pub date_format: &'a str,
    pub time_format: &'a str,
    pub lang: &'a str,
}

/// Replaces `{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMAT}}` and `{{time:FORMAT}}`.
pub fn render(text: &str, v: &Vars) -> String {
    re_var()
        .replace_all(text, |c: &regex::Captures| match &c[1] {
            "title" => v.title.to_string(),
            "date" => format_moment(c.get(2).map(|m| m.as_str()).filter(|s| !s.is_empty()).unwrap_or(v.date_format), &v.now, v.lang),
            _ => format_moment(c.get(2).map(|m| m.as_str()).filter(|s| !s.is_empty()).unwrap_or(v.time_format), &v.now, v.lang),
        })
        .into_owned()
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Inserted {
    /// New frontmatter block for the note (with `---` lines), when the template carries properties.
    pub frontmatter: Option<String>,
    pub body: String,
}

/// Renders a template for insertion into a note: the body goes at the cursor, the template's frontmatter is
/// merged into the note's (existing values win; lists are united).
pub fn insert_into(template: &str, note_text: &str, v: &Vars) -> Inserted {
    let rendered = render(template, v);
    let Some((yaml, body_start, _)) = crate::parse::split_frontmatter(&rendered) else {
        return Inserted { frontmatter: None, body: rendered };
    };
    let body = rendered[body_start..].to_string();
    let t_map: serde_yaml::Mapping = serde_yaml::from_str(yaml).unwrap_or_default();
    if t_map.is_empty() {
        return Inserted { frontmatter: None, body };
    }
    let mut note_map: serde_yaml::Mapping = match crate::parse::split_frontmatter(note_text) {
        Some((ny, _, _)) => serde_yaml::from_str(ny).unwrap_or_default(),
        None => serde_yaml::Mapping::new(),
    };
    for (k, tv) in t_map {
        match note_map.get_mut(&k) {
            None => {
                note_map.insert(k, tv);
            }
            Some(serde_yaml::Value::Sequence(existing)) => {
                if let serde_yaml::Value::Sequence(add) = tv {
                    for x in add {
                        if !existing.contains(&x) {
                            existing.push(x);
                        }
                    }
                }
            }
            Some(_) => {}
        }
    }
    let y = serde_yaml::to_string(&note_map).unwrap_or_default();
    Inserted { frontmatter: Some(format!("---\n{y}---\n")), body }
}

/// Vault-relative path of the daily note for `now`: `<folder>/<formatted name>.md`.
pub fn daily_path(folder: &str, format: &str, now: &NaiveDateTime, lang: &str) -> String {
    let fmt = if format.trim().is_empty() { "YYYY-MM-DD" } else { format };
    let name = format_moment(fmt, now, lang);
    let folder = folder.trim().trim_matches('/');
    if folder.is_empty() {
        format!("{name}.md")
    } else {
        format!("{folder}/{name}.md")
    }
}
