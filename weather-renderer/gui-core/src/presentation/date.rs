//! Calendar labels with an explicit caller-supplied local day.

use super::{digit_prefixes, js_trim, js_whitespace};
use chrono::{Datelike, NaiveDate};

/// Renderer supplies its local year/month/day. None (invalid clock) uses the
/// original 1970-01-01 fallback; no implicit UTC or process-timezone conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalCalendarDay {
    date: NaiveDate,
}

impl LocalCalendarDay {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        js_calendar_date(year, month, day).map(|date| Self { date })
    }
}

fn js_calendar_date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    if (0..100).contains(&year) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

fn today(now: Option<LocalCalendarDay>) -> NaiveDate {
    now.map(|day| day.date)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(1970, 1, 1).expect("epoch day"))
}

fn separator(value: &str, chinese: char) -> Option<&str> {
    let c = value.chars().next()?;
    if matches!(c, '-' | '/' | '.') || c == chinese {
        Some(&value[c.len_utf8()..])
    } else {
        None
    }
}

fn month_day(input: &str) -> Option<(u32, u32)> {
    for (month, tail) in digit_prefixes(input, 1, 2) {
        let Some(tail) = separator(tail, '月') else {
            continue;
        };
        for (day, tail) in digit_prefixes(tail, 1, 2) {
            let tail = tail.strip_prefix('日').unwrap_or(tail);
            if tail.is_empty()
                || tail.starts_with('T')
                || tail.chars().next().is_some_and(js_whitespace)
            {
                return Some((month, day));
            }
        }
    }
    None
}

fn parsed_date(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    for (year, tail) in digit_prefixes(input, 4, 4) {
        if let Some((month, day)) = separator(tail, '年').and_then(month_day) {
            return js_calendar_date(year as i32, month, day);
        }
    }
    let (month, day) = month_day(input)?;
    // min_by_key returns the first equal minimum: earlier candidate year wins.
    [today.year() - 1, today.year(), today.year() + 1]
        .into_iter()
        .filter_map(|year| js_calendar_date(year, month, day))
        .min_by_key(|date| (*date - today).num_days().abs())
}

fn specific(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}
fn label(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        -1 => "昨天".into(),
        0 => "今天".into(),
        1 => "明天".into(),
        2..=7 => [
            "星期日",
            "星期一",
            "星期二",
            "星期三",
            "星期四",
            "星期五",
            "星期六",
        ][date.weekday().num_days_from_sunday() as usize]
            .into(),
        _ => specific(date),
    }
}

fn time_text(input: &str) -> Option<&str> {
    for (index, c) in input.char_indices() {
        if c != 'T' && !js_whitespace(c) {
            continue;
        }
        let start = &input[index + c.len_utf8()..];
        for (_, tail) in digit_prefixes(start, 1, 2) {
            let Some(tail) = tail.strip_prefix(':') else {
                continue;
            };
            if let Some((_, tail)) = digit_prefixes(tail, 2, 2).first() {
                let tail = tail
                    .strip_prefix(':')
                    .and_then(|s| digit_prefixes(s, 2, 2).first().map(|x| x.1))
                    .unwrap_or(tail);
                return Some(&start[..start.len() - tail.len()]);
            }
        }
    }
    None
}

pub fn multi_day_date_label(value: Option<&str>, now: Option<LocalCalendarDay>) -> String {
    let input = js_trim(value.unwrap_or_default());
    if input.is_empty() {
        return "—".into();
    }
    let today = today(now);
    parsed_date(input, today)
        .map(|date| label(date, today))
        .unwrap_or_else(|| input.into())
}

pub fn multi_day_date_time_label(value: Option<&str>, now: Option<LocalCalendarDay>) -> String {
    let input = js_trim(value.unwrap_or_default());
    if input.is_empty() {
        return "—".into();
    }
    let today = today(now);
    let Some(date) = parsed_date(input, today) else {
        return input.into();
    };
    let label = label(date, today);
    time_text(input)
        .map(|time| format!("{label} {time}"))
        .unwrap_or(label)
}

pub fn calendar_date_iso(value: Option<&str>, now: Option<LocalCalendarDay>) -> Option<String> {
    parsed_date(js_trim(value?), today(now)).map(specific)
}
