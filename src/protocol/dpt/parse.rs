//! Human-readable values accepted by the runtime DPT API.

use super::view;
use super::{DptPayload, DptType};
use crate::error::Result;

impl DptType {
    /// Parse a human-readable value into raw bytes for this DPT type.
    ///
    /// This is the reverse of [`super::DptView::formatted`]: it accepts the same
    /// formats that method produces (e.g. `"On"`, `"23.5 °C"`,
    /// `"2026-06-11"`), plus common synonyms for booleans (`true`/`false`,
    /// `1`/`0`).
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError) if `input` doesn't parse into a
    /// value this DPT can encode, or if the parsed value is out of range.
    pub fn parse(&self, input: &str) -> Result<Vec<u8>> {
        let input = if matches!(self.main(), 4 | 16 | 234) {
            input
        } else {
            input.trim()
        };
        let payload = super::table::parse(*self, input)?;
        self.encode(&payload)
    }
}

/// Parse a boolean, accepting the subtype's own semantic label pair (e.g.
/// "Open"/"Closed" for `OpenClose`) case-insensitively, plus generic
/// true/false, 1/0, on/off, yes/no synonyms.
pub(in crate::protocol::dpt) fn parse_bool(s: &str, dpt: DptType) -> Option<bool> {
    let lower = s.to_ascii_lowercase();
    if lower == view::bool_label(true, dpt).to_ascii_lowercase() {
        return Some(true);
    }
    if lower == view::bool_label(false, dpt).to_ascii_lowercase() {
        return Some(false);
    }
    match lower.as_str() {
        "true" | "1" | "on" | "yes" => Some(true),
        "false" | "0" | "off" | "no" => Some(false),
        _ => None,
    }
}

/// Parse a plain or unit-suffixed number, stripping the DPT's own unit
/// symbol if present (e.g. `"23.5 °C"` for a `Temperature` DPT).
pub(in crate::protocol::dpt) fn parse_number(s: &str, dpt: DptType) -> Option<f64> {
    let s = match dpt.unit() {
        Some(unit) => s.strip_suffix(unit.symbol()).map_or(s, str::trim),
        None => s,
    };
    s.trim().parse::<f64>().ok()
}

/// Split a trailing `" (Weekday)"` suffix off, returning the day-of-week
/// number (0 if absent or unrecognized).
pub(in crate::protocol::dpt) fn split_weekday_suffix(s: &str) -> (&str, u8) {
    if let Some(open) = s.rfind('(')
        && let Some(close_offset) = s[open..].find(')')
    {
        let name = s[open + 1..open + close_offset].trim();
        if let Some(day) = weekday_number(name) {
            return (s[..open].trim(), day);
        }
    }
    (s.trim(), 0)
}

pub(in crate::protocol::dpt) fn weekday_number(name: &str) -> Option<u8> {
    (1..=7).find(|&d| view::weekday_name(d) == Some(name))
}

pub(in crate::protocol::dpt) fn parse_date(s: &str) -> Option<DptPayload> {
    let mut it = s.trim().splitn(3, '-');
    let year: u16 = it.next()?.parse().ok()?;
    let month: u8 = it.next()?.parse().ok()?;
    let day: u8 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(DptPayload::Date { day, month, year })
}

pub(in crate::protocol::dpt) fn parse_scene_number(s: &str) -> Option<u8> {
    let s = s.trim();
    let digits = s
        .strip_prefix("Scene ")
        .or_else(|| s.strip_prefix("scene "))
        .unwrap_or(s);
    let n: u8 = digits.trim().parse().ok()?;
    (1..=64).contains(&n).then_some(n)
}

/// Strip a `"Name("`/`")"` wrapper if present, otherwise return the input
/// trimmed and unwrapped (so bare `"r, g, b"` also works).
pub(in crate::protocol::dpt) fn strip_wrapper<'text>(s: &'text str, prefix: &str) -> &'text str {
    let s = s.trim();
    s.strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(s)
}
