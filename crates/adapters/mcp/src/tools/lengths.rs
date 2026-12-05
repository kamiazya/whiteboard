//! Zod 4's length checks as the SDK words them, for every bound tool.
//!
//! A `min` or `max` on a string or an array is judged on ANY value that has a
//! `length`, after the type issue it drew: Zod gives the check a `when` that
//! asks only `value.length !== undefined`, so the check runs even once the
//! parse has failed. The words follow the value's origin (`string` counts
//! code points, `array` items, anything else is `unknown`) unless the schema
//! gave its own. An array past its maximum is refused for its length alone,
//! before any item is parsed. A length issue never stops a refinement; a type
//! issue does.
//!
//! An object whose `length` is no number is compared after JavaScript's
//! coercions, which no recording holds, so it is [`UNJUDGED`].

use serde_json::Value;

use super::input::{Refined, at, characters, expected, joined};

/// A refusal this binding has no recording of: the call is answered as a
/// pending tool, never in words guessed.
pub(crate) const UNJUDGED: &str = "\u{0}unjudged";

/// A check's own words, or `None` for Zod's.
pub(crate) type Words = Option<&'static str>;

/// A schema's length checks: its `min` and its `max`, each with its words.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) min: Option<(usize, Words)>,
    pub(crate) max: Option<(usize, Words)>,
}

impl Bounds {
    /// `min(min).max(max)`, both in Zod's words.
    pub(crate) const fn within(min: usize, max: usize) -> Self {
        Self { min: Some((min, None)), max: Some((max, None)) }
    }

    const fn floor(self) -> Self {
        Self { max: None, ..self }
    }

    const fn ceiling(self) -> Self {
        Self { min: None, ..self }
    }
}

/// A count as the double a JavaScript comparison holds; the schemas' bounds
/// and any list a call carries are far below `u32::MAX`.
fn double(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

/// The bounds a value's `length` breaks, floor first, worded for its origin.
pub(crate) fn length_issues(path: &str, value: Option<&Value>, bounds: Bounds) -> Vec<String> {
    let (length, origin, unit) = match value {
        Some(Value::Array(items)) => (double(items.len()), "array", " items"),
        Some(Value::String(text)) => (double(characters(text)), "string", " characters"),
        Some(Value::Object(held)) => match held.get("length") {
            None => return Vec::new(),
            Some(length @ Value::Number(_)) => (length.as_f64().unwrap_or(f64::NAN), "unknown", ""),
            Some(_) => return vec![UNJUDGED.to_owned()],
        },
        _ => return Vec::new(),
    };
    let verb = if unit.is_empty() { "be" } else { "have" };
    let floor = bounds.min.filter(|(min, _)| length < double(*min)).map(|(min, words)| {
        words.map_or_else(
            || format!("Too small: expected {origin} to {verb} >={min}{unit}"),
            str::to_owned,
        )
    });
    let ceiling = bounds.max.filter(|(max, _)| length > double(*max)).map(|(max, words)| {
        words.map_or_else(
            || format!("Too big: expected {origin} to {verb} <={max}{unit}"),
            str::to_owned,
        )
    });
    floor.into_iter().chain(ceiling).map(|words| at(path, &words)).collect()
}

/// A bounded string, as `utf16Max` over a string schema judges it (every
/// bounded string a bound tool takes is one): a value of another type is the
/// type issue and then its length; a string, its floor, the base schema's own
/// refinement `refine`, its ceiling in characters, and only when that passed
/// its ceiling in UTF-16 units, in the ceiling's words.
pub(crate) fn string_issues(
    path: &str,
    value: Option<&Value>,
    bounds: Bounds,
    refine: Option<&Refined>,
) -> Vec<String> {
    let Some(Value::String(text)) = value else {
        return std::iter::once(expected(path, "string", value))
            .chain(length_issues(path, value, bounds))
            .collect();
    };
    let refined = refine.filter(|refined| !(refined.test)(text)).map(|r| at(path, r.message));
    let ceiling = length_issues(path, value, bounds.ceiling());
    let units =
        bounds.max.filter(|(max, _)| ceiling.is_empty() && text.encode_utf16().count() > *max);
    let units = units.map(|(max, words)| {
        at(
            path,
            &words.map_or_else(
                || format!("Too big: expected string to have <={max} UTF-16 units"),
                str::to_owned,
            ),
        )
    });
    length_issues(path, value, bounds.floor())
        .into_iter()
        .chain(refined)
        .chain(ceiling)
        .chain(units)
        .collect()
}

/// An array whose items `item` judges: past its maximum, its length alone;
/// within it, each item's issues and then its floor. A value of another type
/// is the type issue and then its length.
pub(crate) fn list_issues(
    path: &str,
    value: Option<&Value>,
    bounds: Bounds,
    item: impl Fn(&str, &Value) -> Vec<String>,
) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return std::iter::once(expected(path, "array", value))
            .chain(length_issues(path, value, bounds))
            .collect();
    };
    let past = length_issues(path, value, bounds.ceiling());
    if !past.is_empty() {
        return past;
    }
    items
        .iter()
        .enumerate()
        .flat_map(|(at, held)| item(&joined(path, &at.to_string()), held))
        .chain(length_issues(path, value, bounds.floor()))
        .collect()
}

#[cfg(test)]
mod tests;
