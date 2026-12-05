//! A tool's arguments judged as the SDK judges them against the tool's Zod
//! input schema, and refused in its words: `Input validation error: Invalid
//! arguments for tool <name>: ` and then each issue as `<path>: <message>`
//! (the message alone at the root), joined by `, `.
//!
//! The JSON Schema a contract publishes cannot say this: a refinement's
//! message is Zod's and is not in it. So a tool declares its input here, as
//! the strict object its Zod schema is, and the recording holds the two equal.

use serde_json::{Map, Value};
use whiteboard_model::checks::canonical_ulid;

use super::lengths::{Bounds, UNJUDGED, list_issues, string_issues};
use crate::schema::received;

/// A strict object: each field as its kind requires, and any other key refused.
pub(crate) struct Input {
    pub(crate) fields: &'static [Field],
    /// The schema's `superRefine` over the whole object: the message of the
    /// one issue it raises, if any. Zod judges it only when no issue so far
    /// aborted the parse ([`aborts`]), and names it after every field's.
    pub(crate) refine: Option<Refinement>,
}

/// A refinement over the whole object: the message of its issue, if any.
pub(crate) type Refinement = fn(&Map<String, Value>) -> Option<&'static str>;

/// A member and what it must be.
pub(crate) struct Field {
    pub(crate) name: &'static str,
    pub(crate) kind: Kind,
}

/// The member kinds the bound tools' schemas use.
pub(crate) enum Kind {
    /// A required string, refined.
    Text(Refined),
    /// A required string `min` to `max` characters long, then at most `max`
    /// UTF-16 units: `utf16Max(z.string().min(min), max)`.
    Sized { min: usize, max: usize },
    /// A required array, its items judged by `item`.
    List { bounds: Bounds, item: Item },
    /// An optional strict object.
    Object(&'static [Field]),
    /// An optional boolean.
    Flag,
    /// An optional string, any string.
    OptionalText,
    /// An optional string, one of these.
    Choice(&'static [&'static str]),
    /// An optional non-empty string of at most `max` UTF-16 units, refused
    /// past it with `too_big`: `utf16Max(z.string().min(1), max, too_big)`.
    Bounded { max: usize, too_big: &'static str },
    /// The same string, required.
    RequiredBounded { max: usize, too_big: &'static str },
    /// An optional document path: `utf16Max(z.string().min(1), max)` refined
    /// by `segments`, which Zod judges whatever the length checks said.
    Path { max: usize, segments: Refined },
    /// An optional array, its items judged by `item`.
    Listed { bounds: Bounds, item: Item },
    /// An optional integer from `min` to `max` (whole numbers, which
    /// `Display` writes as Zod does).
    Whole { min: f64, max: f64 },
    /// An optional number from `min` to `max` (an infinite bound: none),
    /// bounds `Display` writes as Zod does. JSON spells no number that is
    /// not finite, so `finite()` refuses nothing a call can carry.
    Real { min: f64, max: f64 },
    /// A member whose schema the kinds above do not express (a nested
    /// refinement, a string held to a grammar), judged by the tool's own
    /// functions.
    Checked(Checked),
}

/// An item of a list: its issues at `path`. Every list a bound tool takes
/// holds strings, so an item of another type stops a refinement.
pub(crate) type Item = fn(&str, &Value) -> Vec<String>;

/// `documentIdSchema` as an item: a canonical ULID.
pub(crate) fn document_id(path: &str, value: &Value) -> Vec<String> {
    let ulid = Refined { test: canonical_ulid, message: "must be a canonical ULID" };
    text_issue(path, &ulid, Some(value)).into_iter().collect()
}

/// A member judged by the tool's own functions.
pub(crate) struct Checked {
    /// The member's issues at `path`, as the SDK words them.
    pub(crate) issues: fn(&str, Option<&Value>) -> Vec<String>,
    /// Whether a value of the member's stops Zod judging a refinement over
    /// the object holding it ([`aborts`]); none for a member no refinement
    /// of the object holding it reads.
    pub(crate) aborts: Option<fn(Option<&Value>) -> bool>,
}

/// `Number.MAX_SAFE_INTEGER`, which Zod's `int()` holds a number to.
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A string held to `test`, refused with `message` when it fails.
pub(crate) struct Refined {
    pub(crate) test: fn(&str) -> bool,
    pub(crate) message: &'static str,
}

/// How the SDK refuses a call's arguments: in its words, or with a fault
/// whose words no recording holds, which the call answers as a pending tool.
/// The second is told by an issue that IS [`UNJUDGED`], never by a search of
/// the text, since an issue may quote the caller's own value.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Unjudged,
    Words(String),
}

pub(crate) fn refusal(
    tool: &str,
    input: &Input,
    arguments: &Map<String, Value>,
) -> Option<Refusal> {
    let mut issues = object_issues("", input.fields, arguments);
    let aborted = input.fields.iter().any(|field| aborts(&field.kind, arguments.get(field.name)));
    if let Some(refine) = input.refine
        && !aborted
        && let Some(message) = refine(arguments)
    {
        issues.push(message.to_owned());
    }
    if issues.iter().any(|issue| issue == UNJUDGED) {
        return Some(Refusal::Unjudged);
    }
    (!issues.is_empty()).then(|| {
        Refusal::Words(format!(
            "Input validation error: Invalid arguments for tool {tool}: {}",
            issues.join(", ")
        ))
    })
}

/// `<path>: <message>`, or the message alone at the root.
pub(crate) fn at(path: &str, message: &str) -> String {
    if path.is_empty() { message.to_owned() } else { format!("{path}: {message}") }
}

pub(crate) fn joined(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}

pub(crate) fn expected(path: &str, kind: &str, value: Option<&Value>) -> String {
    at(path, &format!("Invalid input: expected {kind}, received {}", received(value)))
}

/// Each field's issues in the schema's order, then the keys it does not name.
/// Zod names those in the order the client wrote them; a `serde_json` map has
/// sorted them already.
pub(crate) fn object_issues(
    path: &str,
    fields: &[Field],
    object: &Map<String, Value>,
) -> Vec<String> {
    let mut issues: Vec<String> = fields
        .iter()
        .flat_map(|field| {
            field_issues(&joined(path, field.name), &field.kind, object.get(field.name))
        })
        .collect();
    let unknown: Vec<String> = object
        .keys()
        .filter(|key| !fields.iter().any(|field| field.name == key.as_str()))
        .map(|key| format!("\"{key}\""))
        .collect();
    if !unknown.is_empty() {
        let plural = if unknown.len() > 1 { "s" } else { "" };
        issues.push(at(path, &format!("Unrecognized key{plural}: {}", unknown.join(", "))));
    }
    issues
}

fn field_issues(path: &str, kind: &Kind, value: Option<&Value>) -> Vec<String> {
    match kind {
        Kind::Text(refined) => text_issue(path, refined, value).into_iter().collect(),
        Kind::List { bounds, item } => list_issues(path, value, *bounds, item),
        Kind::Sized { min, max } => string_issues(path, value, Bounds::within(*min, *max), None),
        Kind::Listed { bounds, item } => match value {
            None => Vec::new(),
            Some(_) => list_issues(path, value, *bounds, item),
        },
        Kind::Bounded { max, too_big } => match value {
            None => Vec::new(),
            Some(_) => string_issues(path, value, bounded(*max, too_big), None),
        },
        Kind::RequiredBounded { max, too_big } => {
            string_issues(path, value, bounded(*max, too_big), None)
        }
        Kind::Path { max, segments } => path_issues(path, *max, segments, value),
        Kind::Whole { min, max } => whole_issues(path, (*min, *max), value),
        Kind::Real { min, max } => real_issues(path, (*min, *max), value),
        Kind::Checked(checked) => (checked.issues)(path, value),
        Kind::Object(fields) => match value {
            None => Vec::new(),
            Some(Value::Object(object)) => object_issues(path, fields, object),
            Some(_) => vec![expected(path, "object", value)],
        },
        Kind::Flag => match value {
            None | Some(Value::Bool(_)) => Vec::new(),
            Some(_) => vec![expected(path, "boolean", value)],
        },
        Kind::OptionalText => match value {
            None | Some(Value::String(_)) => Vec::new(),
            Some(_) => vec![expected(path, "string", value)],
        },
        Kind::Choice(options) => match value {
            None => Vec::new(),
            Some(Value::String(text)) if options.contains(&text.as_str()) => Vec::new(),
            // Zod's enum names its options whatever was given, a non-string
            // and `null` included.
            Some(_) => {
                let options: Vec<String> = options.iter().map(|o| format!("\"{o}\"")).collect();
                vec![at(path, &format!("Invalid option: expected one of {}", options.join("|")))]
            }
        },
    }
}

fn text_issue(path: &str, refined: &Refined, value: Option<&Value>) -> Option<String> {
    match value.and_then(Value::as_str) {
        Some(text) if (refined.test)(text) => None,
        Some(_) => Some(at(path, refined.message)),
        None => Some(expected(path, "string", value)),
    }
}

/// A string's length in characters, as Zod 4 counts one: code points.
pub(crate) fn characters(text: &str) -> usize {
    text.chars().count()
}

/// `utf16Max(z.string().min(1), max, too_big)`, its words the schema's past
/// either ceiling.
const fn bounded(max: usize, too_big: &'static str) -> Bounds {
    Bounds { min: Some((1, None)), max: Some((max, Some(too_big))) }
}

/// An optional document path: its length as a sized string, then its
/// segments, which Zod judges after a length issue too, since neither
/// aborts; a value that is no string is judged for its length alone.
pub(crate) fn path_issues(
    path: &str,
    max: usize,
    segments: &Refined,
    value: Option<&Value>,
) -> Vec<String> {
    let Some(given) = value else { return Vec::new() };
    let mut issues = string_issues(path, Some(given), Bounds::within(1, max), None);
    if let Value::String(text) = given
        && !(segments.test)(text)
    {
        issues.push(at(path, segments.message));
    }
    issues
}

/// An integer's issues as Zod's `number().int().min().max()` judges one: a
/// fraction is the only issue, while an integer past the safe range is one
/// and the bounds are judged on beside it.
fn whole_issues(path: &str, (min, max): (f64, f64), value: Option<&Value>) -> Vec<String> {
    let Some(given) = value else { return Vec::new() };
    let Some(number) = given.as_f64() else { return vec![expected(path, "number", value)] };
    if number.fract() != 0.0 {
        return vec![expected(path, "int", Some(given))];
    }
    let mut issues = Vec::new();
    if number > SAFE_INTEGER {
        issues.push(at(path, "Too big: expected int to be <=9007199254740991"));
    } else if number < -SAFE_INTEGER {
        issues.push(at(path, "Too small: expected int to be >=-9007199254740991"));
    }
    if number < min {
        issues.push(at(path, &format!("Too small: expected number to be >={min}")));
    }
    if number > max {
        issues.push(at(path, &format!("Too big: expected number to be <={max}")));
    }
    issues
}

/// A number's issues as Zod's `number().min().max()` judges one: below or
/// above a bound, never both.
fn real_issues(path: &str, (min, max): (f64, f64), value: Option<&Value>) -> Vec<String> {
    let Some(given) = value else { return Vec::new() };
    let Some(number) = given.as_f64() else { return vec![expected(path, "number", value)] };
    if number < min {
        vec![at(path, &format!("Too small: expected number to be >={min}"))]
    } else if number > max {
        vec![at(path, &format!("Too big: expected number to be <={max}"))]
    } else {
        Vec::new()
    }
}

/// Whether the field's issue stops Zod judging the object's refinement: a
/// value of the wrong type (a missing required one included, and an option
/// it does not list), or an array past its maximum, which Zod judges before
/// any item. A bound on a number or a string's length, a refined string and
/// an unknown key let it run.
pub(crate) fn aborts(kind: &Kind, value: Option<&Value>) -> bool {
    let not_text = |value: &Value| !value.is_string();
    match (kind, value) {
        (Kind::Checked(checked), value) => checked.aborts.is_some_and(|aborts| aborts(value)),
        (
            Kind::Text(_) | Kind::Sized { .. } | Kind::RequiredBounded { .. } | Kind::List { .. },
            None,
        ) => true,
        (_, None) => false,
        (
            Kind::Text(_)
            | Kind::Sized { .. }
            | Kind::OptionalText
            | Kind::Bounded { .. }
            | Kind::RequiredBounded { .. }
            | Kind::Path { .. },
            Some(v),
        ) => not_text(v),
        (Kind::List { bounds, .. } | Kind::Listed { bounds, .. }, Some(v)) => {
            let past = |length: usize| bounds.max.is_some_and(|(max, _)| length > max);
            v.as_array().is_none_or(|items| past(items.len()) || items.iter().any(not_text))
        }
        (Kind::Choice(options), Some(v)) => !v.as_str().is_some_and(|o| options.contains(&o)),
        (Kind::Flag, Some(v)) => !v.is_boolean(),
        (Kind::Whole { .. } | Kind::Real { .. }, Some(v)) => !v.is_number(),
        (Kind::Object(fields), Some(Value::Object(object))) => {
            fields.iter().any(|field| aborts(&field.kind, object.get(field.name)))
        }
        (Kind::Object(_), Some(_)) => true,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::{Checked, Field, Input, Kind, Refusal, at, field_issues, refusal};
    use crate::tools::lengths::UNJUDGED;

    const FIELDS: &[Field] = &[
        Field { name: "f", kind: Kind::Flag },
        Field { name: "o", kind: Kind::Object(&[Field { name: "g", kind: Kind::Flag }]) },
    ];
    const REFINED: Input = Input { fields: FIELDS, refine: Some(|_| Some("REFINED")) };

    fn issues(arguments: &Value) -> String {
        let arguments: &Map<String, Value> = arguments.as_object().expect("an object");
        let Some(Refusal::Words(text)) = refusal("t", &REFINED, arguments) else {
            panic!("a refusal in words")
        };
        text.trim_start_matches("Input validation error: Invalid arguments for tool t: ").to_owned()
    }

    /// Zod 4's answers to `z.object({ f: z.boolean().optional(), o:
    /// z.object({ g: z.boolean().optional() }).strict().optional() }).strict()`
    /// refined by an issue `REFINED` on every value: a value of the wrong type
    /// stops the refinement, at any depth, and a valid one lets it run.
    #[test]
    fn a_value_of_the_wrong_type_stops_the_refinement() {
        assert_eq!(issues(&json!({})), "REFINED");
        assert_eq!(issues(&json!({ "f": true })), "REFINED");
        assert_eq!(
            issues(&json!({ "f": "x" })),
            "f: Invalid input: expected boolean, received string"
        );
        assert_eq!(
            issues(&json!({ "o": { "g": 1 } })),
            "o.g: Invalid input: expected boolean, received number"
        );
        assert_eq!(issues(&json!({ "o": { "g": true } })), "REFINED");
        assert_eq!(
            issues(&json!({ "o": 3 })),
            "o: Invalid input: expected object, received number"
        );
    }

    const TYPE: &str = "f: Invalid input: expected string, received object";

    /// Zod 4's issues for `z.string().min(1).max(3)` on an object: the type
    /// issue, then the length's, worded for `unknown`, whenever `length` is a
    /// number; an object without one has the type issue alone.
    #[test]
    fn an_object_with_a_numeric_length_is_judged_for_it_after_the_type_issue() {
        let judged =
            |value: Value| field_issues("f", &Kind::Sized { min: 1, max: 3 }, Some(&value));
        assert_eq!(
            judged(json!({ "length": 0 })),
            [TYPE, "f: Too small: expected unknown to be >=1"]
        );
        assert_eq!(
            judged(json!({ "length": 9 })),
            [TYPE, "f: Too big: expected unknown to be <=3"]
        );
        assert_eq!(judged(json!({ "length": 1 })), [TYPE]);
        assert_eq!(judged(json!({ "length": 3 })), [TYPE]);
        assert_eq!(judged(json!({ "length": 2 })), [TYPE]);
        assert_eq!(judged(json!({ "length": 1.5 })), [TYPE]);
        assert_eq!(
            judged(json!({ "length": -1 })),
            [TYPE, "f: Too small: expected unknown to be >=1"]
        );
        assert_eq!(judged(json!({})), [TYPE]);
    }

    /// The same, for `utf16Max(z.string().min(1), 3, "BIG")`: the schema's own
    /// words replace the default past the maximum, as they do for an array.
    #[test]
    fn a_bounded_object_with_a_numeric_length_is_refused_in_the_schema_s_words() {
        let bounded = Kind::Bounded { max: 3, too_big: "BIG" };
        let judged = |value: Value| field_issues("f", &bounded, Some(&value));
        assert_eq!(judged(json!({ "length": 9 })), [TYPE, "f: BIG"]);
        assert_eq!(
            judged(json!({ "length": 0 })),
            [TYPE, "f: Too small: expected unknown to be >=1"]
        );
        assert_eq!(judged(json!({ "length": 3 })), [TYPE]);
        assert_eq!(judged(json!({ "other": 9 })), [TYPE]);
    }

    /// A member whose issue quotes the caller's text, as a tag's does, and one
    /// that this binding cannot judge.
    const QUOTING: &[Field] = &[
        Field {
            name: "t",
            kind: Kind::Checked(Checked {
                issues: |path, value| {
                    value.and_then(Value::as_str).map_or_else(Vec::new, |text| {
                        vec![at(path, &format!("tag \"{text}\" is no tag"))]
                    })
                },
                aborts: None,
            }),
        },
        Field {
            name: "u",
            kind: Kind::Checked(Checked {
                issues: |_, value| value.map_or_else(Vec::new, |_| vec![UNJUDGED.to_owned()]),
                aborts: None,
            }),
        },
    ];

    fn judged(arguments: &Value) -> Option<Refusal> {
        let input = Input { fields: QUOTING, refine: None };
        refusal("t", &input, arguments.as_object().expect("an object"))
    }

    #[test]
    fn a_quoted_value_cannot_leave_a_call_unjudged() {
        let marked = json!({ "t": format!("x:{UNJUDGED}") });
        let Some(Refusal::Words(text)) = judged(&marked) else {
            panic!("the quoted marker is refused in words")
        };
        assert!(text.ends_with(&format!("t: tag \"x:{UNJUDGED}\" is no tag")), "{text}");
        assert!(matches!(judged(&json!({ "u": 1 })), Some(Refusal::Unjudged)));
        assert!(matches!(judged(&json!({ "t": "x", "u": 1 })), Some(Refusal::Unjudged)));
        assert!(judged(&json!({})).is_none());
    }
}
