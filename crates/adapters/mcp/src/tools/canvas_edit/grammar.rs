//! The ops this binding judges: an op whose every member is one the schema
//! admits, in the shapes the ported verbs take, and the faults the SDK's
//! words are recorded for — an item that is no object, a verb no op has, a
//! splice whose lines run backwards and a link whose URL does not parse.
//! Anything else is not judged here, and the call is answered as a pending
//! tool.
//!
//! A facets bucket is judged only when it holds at most one key and no
//! payload object of several: the arguments reach this binding with every
//! object's keys sorted, where Zod keeps the order the client wrote them in.

use serde_json::{Map, Value};
use whiteboard_codec::json_canvas::url_can_parse;

use super::super::facet_set::facet_key;
use super::super::input::{at, expected, joined};

/// `ID_MAX_CHARS`.
const ID_MAX: usize = 256;
/// `NODE_TEXT_MAX_CHARS`.
pub(super) const TEXT_MAX: usize = 8 * 1024;
/// `NODE_LOCATION_MAX_CHARS`.
const LOCATION_MAX: usize = 8 * 1024;
/// `LABEL_MAX_CHARS`.
const LABEL_MAX: usize = 1024;
/// `CANVAS_MAX_NODES`, `CANVAS_MAX_EDGES_AND_LINES`.
const ELEMENTS_MAX: usize = 2000;
/// The most bends a line is drawn through.
const BENDS_MAX: usize = 64;
/// `Number.MAX_SAFE_INTEGER`, which Zod's `int()` holds a number to.
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

type Object = Map<String, Value>;

/// What the grammar makes of one op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    Admitted,
    /// Refused, in the SDK's words.
    Refused(String),
    /// A fault, or a member, this binding does not judge.
    Unjudged,
}

impl From<bool> for Verdict {
    fn from(admitted: bool) -> Self {
        if admitted { Self::Admitted } else { Self::Unjudged }
    }
}

/// The verbs, in the order the schema's discriminated union names them.
const VERBS: [&str; 14] = [
    "node.add",
    "node.patch",
    "node.splice",
    "node.remove",
    "edge.add",
    "edge.patch",
    "edge.remove",
    "line.add",
    "line.patch",
    "line.remove",
    "node.lock",
    "edge.lock",
    "tidy",
    "region.set",
];

/// Every member of `object` is one of `names`.
fn only(object: &Object, names: &[&str]) -> bool {
    object.keys().all(|key| names.contains(&key.as_str()))
}

/// A member absent, or held to `test`.
fn optional(object: &Object, name: &str, test: impl Fn(&Value) -> bool) -> bool {
    object.get(name).is_none_or(test)
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A string of at most `max` UTF-16 units, and at least one when `filled`.
fn text_within(value: &Value, max: usize, filled: bool) -> bool {
    value.as_str().is_some_and(|text| units(text) <= max && (!filled || !text.is_empty()))
}

/// `nodeIdSchema`: a string of at least one character.
fn id(value: &Value) -> bool {
    value.as_str().is_some_and(|text| !text.is_empty())
}

fn new_id(value: &Value) -> bool {
    text_within(value, ID_MAX, true)
}

fn number(value: &Value) -> bool {
    value.is_number()
}

fn size(value: &Value) -> bool {
    value.as_f64().is_some_and(|n| n >= 0.0)
}

fn label(value: &Value) -> bool {
    text_within(value, LABEL_MAX, false)
}

fn location(value: &Value) -> bool {
    text_within(value, LOCATION_MAX, false)
}

fn one_of(value: &Value, options: &[&str]) -> bool {
    value.as_str().is_some_and(|text| options.contains(&text))
}

/// A preset digit or a six-digit hex colour.
fn color(value: &Value) -> bool {
    let Some(text) = value.as_str() else { return false };
    let hex = text
        .strip_prefix('#')
        .is_some_and(|digits| digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()));
    hex || ["1", "2", "3", "4", "5", "6"].contains(&text)
}

/// A non-negative safe integer.
fn whole(value: &Value) -> bool {
    value.as_f64().is_some_and(|n| n >= 0.0 && n.fract() == 0.0 && n <= SAFE_INTEGER)
}

fn object(value: &Value) -> Option<&Object> {
    value.as_object()
}

fn ids(value: &Value, min: usize) -> bool {
    value
        .as_array()
        .is_some_and(|items| (min..=ELEMENTS_MAX).contains(&items.len()) && items.iter().all(id))
}

fn point(value: &Value) -> bool {
    object(value).is_some_and(|point| {
        only(point, &["x", "y"])
            && ["x", "y"].iter().all(|axis| point.get(*axis).is_some_and(number))
    })
}

fn bends(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|items| (1..=BENDS_MAX).contains(&items.len()) && items.iter().all(point))
}

fn side(value: &Value) -> bool {
    one_of(value, &["top", "right", "bottom", "left"])
}

fn arrowhead(value: &Value) -> bool {
    one_of(value, &["none", "arrow"])
}

fn edge_end(value: &Value) -> bool {
    object(value).is_some_and(|end| {
        only(end, &["node", "side", "end"])
            && end.get("node").is_some_and(id)
            && optional(end, "side", side)
            && optional(end, "end", arrowhead)
    })
}

fn line_end(value: &Value) -> bool {
    let Some(end) = object(value) else { return false };
    let shape = match end.get("kind").and_then(Value::as_str) {
        Some("node") => {
            only(end, &["kind", "node", "side", "end"])
                && end.get("node").is_some_and(id)
                && optional(end, "side", side)
        }
        Some("point") => {
            only(end, &["kind", "point", "end"]) && end.get("point").is_some_and(point)
        }
        _ => false,
    };
    shape && optional(end, "end", arrowhead)
}

/// The dressing an edge or a line carries beside its ends.
fn dressing(element: &Object) -> bool {
    optional(element, "color", color)
        && optional(element, "label", label)
        && optional(element, "bends", bends)
}

/// A facets bucket this binding reads: a record of facet keys, at most one,
/// whose payload holds no object of several keys and no `__proto__`.
fn facets(value: &Value) -> bool {
    value.as_object().is_some_and(|bucket| {
        bucket.len() <= 1 && bucket.keys().all(|key| facet_key(key)) && bucket.values().all(narrow)
    })
}

/// A value whose every object holds at most one key, none of them `__proto__`.
fn narrow(value: &Value) -> bool {
    match value {
        Value::Object(members) => {
            members.len() <= 1
                && members.iter().all(|(key, held)| key != "__proto__" && narrow(held))
        }
        Value::Array(items) => items.iter().all(narrow),
        _ => true,
    }
}

/// An edge or line draft, or a patch of one (`ends` absent allowed).
fn drawn(value: &Value, end: fn(&Value) -> bool, draft: bool) -> bool {
    let Some(element) = object(value) else { return false };
    let names: &[&str] = if draft {
        &["id", "from", "to", "color", "label", "bends", "facets"]
    } else {
        &["from", "to", "color", "label", "bends", "facets"]
    };
    let ends = ["from", "to"].iter().all(|name| match element.get(*name) {
        Some(held) => end(held),
        None => !draft,
    });
    only(element, names)
        && ends
        && optional(element, "id", new_id)
        && dressing(element)
        && optional(element, "facets", facets)
}

/// Whether a URL reaches Zod's `z.url()` as it is stored: printable ASCII,
/// no space at either end (which the schema trims off), and no `xn--` label,
/// the one host `url_can_parse` judges otherwise than the URL parser — looked
/// for after percent-decoding too, since both parsers decode a host first.
fn plain_url(text: &str) -> bool {
    let ends = |c: Option<char>| c.is_some_and(|c| c != ' ');
    text.chars().all(|c| matches!(c, ' '..='~'))
        && ends(text.chars().next())
        && ends(text.chars().last())
        && !percent_decoded(text).to_ascii_lowercase().contains("xn--")
        && units(text) <= LOCATION_MAX
}

/// `text` with each `%XX` escape decoded to its byte; one that is not two hex
/// digits stays as written. Only ASCII bytes matter to the `xn--` check, so a
/// decoded byte past ASCII is kept as a replacement character.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escape = (byte == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(decoded) = escape {
            out.push(if decoded.is_ascii() { char::from(decoded) } else { '\u{fffd}' });
            at += 3;
        } else {
            out.push(char::from(byte));
            at += 1;
        }
    }
    out
}

/// A link's URL at `path`: admitted when the URL parser takes it, refused
/// in Zod's words when it does not, and unjudged unless it is [`plain_url`].
fn url(path: &str, value: Option<&Value>) -> Verdict {
    match value.and_then(Value::as_str) {
        Some(text) if plain_url(text) && url_can_parse(text) => Verdict::Admitted,
        Some(text) if plain_url(text) => Verdict::Refused(at(path, "Invalid URL")),
        _ => Verdict::Unjudged,
    }
}

/// A node draft of a kind this binding reads: text, file, link or group,
/// a link's URL judged last at `path`.
fn node_draft(path: &str, value: &Value) -> Verdict {
    let Some(node) = object(value) else { return Verdict::Unjudged };
    let common = optional(node, "id", new_id)
        && ["x", "y"].iter().all(|name| optional(node, name, number))
        && ["width", "height"].iter().all(|name| optional(node, name, size))
        && optional(node, "color", color)
        && optional(node, "facets", facets);
    let base = ["type", "id", "x", "y", "width", "height", "color", "facets"];
    if node.get("type").and_then(Value::as_str) == Some("link") {
        let shape = common && only(node, &[&base[..], &["url"]].concat());
        return if shape { url(&joined(path, "url"), node.get("url")) } else { Verdict::Unjudged };
    }
    let kind = match node.get("type").and_then(Value::as_str) {
        Some("text") => {
            only(node, &[&base[..], &["text"]].concat())
                && node.get("text").is_some_and(|text| text_within(text, TEXT_MAX, false))
        }
        Some("file") => {
            only(node, &[&base[..], &["file", "subpath"]].concat())
                && node.get("file").is_some_and(location)
                && optional(node, "subpath", |held| {
                    location(held) && held.as_str().is_some_and(|text| text.starts_with('#'))
                })
        }
        Some("group") => {
            only(node, &[&base[..], &["label", "background", "backgroundStyle"]].concat())
                && optional(node, "label", label)
                && optional(node, "background", location)
                && optional(node, "backgroundStyle", |held| {
                    one_of(held, &["cover", "ratio", "repeat"])
                })
        }
        _ => false,
    };
    (common && kind).into()
}

/// Exactly one of `id`, `within` and `all: true`.
fn target(op: &Object) -> bool {
    let named = ["id", "within", "all"].iter().filter(|name| op.contains_key(**name)).count();
    named == 1
        && optional(op, "id", id)
        && optional(op, "within", id)
        && optional(op, "all", |held| held == &Value::Bool(true))
}

/// An op's stencil: absent, `null`, or a namespaced id.
fn stencil(op: &Object) -> bool {
    optional(op, "stencil", |held| match held {
        Value::Null => true,
        Value::String(id) => namespaced_id(id),
        _ => false,
    })
}

/// `^[a-z][a-z0-9-]*\.[a-z][a-z0-9-]*$`.
fn namespaced_id(text: &str) -> bool {
    let segment = |part: &str| {
        part.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    text.split_once('.').is_some_and(|(plugin, name)| segment(plugin) && segment(name))
}

fn node_patch(value: &Value) -> bool {
    object(value).is_some_and(|patch| {
        only(patch, &["x", "y", "width", "height", "color", "label"])
            && ["x", "y"].iter().all(|name| optional(patch, name, number))
            && ["width", "height"].iter().all(|name| optional(patch, name, size))
            && optional(patch, "color", color)
            && optional(patch, "label", label)
    })
}

/// A splice whose every member the schema admits: admitted when its lines
/// run forward, refused by the schema's refinement at `path` when not.
fn splice(path: &str, op: &Object) -> Verdict {
    let line =
        |name: &str| op.get(name).and_then(|held| whole(held).then(|| held.as_f64()).flatten());
    let shaped = only(op, &["op", "id", "startLine", "endLine", "replacement"])
        && op.get("id").is_some_and(id)
        && op.get("replacement").is_some_and(|text| text_within(text, TEXT_MAX, false));
    match (line("startLine"), line("endLine")) {
        (Some(start), Some(end)) if shaped && start <= end => Verdict::Admitted,
        (Some(_), Some(_)) if shaped => Verdict::Refused(at(path, "startLine must be <= endLine")),
        _ => Verdict::Unjudged,
    }
}

fn tidy(op: &Object) -> bool {
    only(op, &["op", "scope", "within"])
        && !(op.contains_key("scope") && op.contains_key("within"))
        && optional(op, "scope", |held| ids(held, 1))
        && optional(op, "within", id)
}

fn region(op: &Object) -> bool {
    only(op, &["op", "within", "nodes", "edges"])
        && op.get("within").is_some_and(id)
        && op.get("nodes").is_some_and(|held| ids(held, 0))
        && optional(op, "edges", |held| ids(held, 0))
}

/// `retiredCommentVerb`'s redirect, for a verb of the retired comment ops.
fn retired(verb: &str) -> String {
    format!(
        "\"{verb}\" is not a wb_canvas_edit op: comments are threads, written with wb_thread_edit (thread.add, message.add, thread.resolve)."
    )
}

/// What the grammar makes of the op at `path`: an item that is no object,
/// or names no verb, refused as the discriminated union refuses it.
pub(super) fn judge(path: &str, op: &Value) -> Verdict {
    let Some(object) = op.as_object() else {
        return Verdict::Refused(expected(path, "object", Some(op)));
    };
    let verb = object.get("op").and_then(Value::as_str);
    match verb {
        Some(verb) if VERBS.contains(&verb) => shaped(path, object, verb),
        Some(verb) if verb.starts_with("comment.") => {
            Verdict::Refused(at(&joined(path, "op"), &retired(verb)))
        }
        _ => {
            let verbs: Vec<String> = VERBS.iter().map(|verb| format!("'{verb}'")).collect();
            let message = format!("Invalid discriminator value. Expected {}", verbs.join(" | "));
            Verdict::Refused(at(&joined(path, "op"), &message))
        }
    }
}

/// Whether this binding judges `op` to be one the schema admits.
#[cfg(test)]
pub(super) fn admits(op: &Value) -> bool {
    judge("", op) == Verdict::Admitted
}

/// An op naming `verb`, judged by its arm of the union.
fn shaped(path: &str, op: &Object, verb: &str) -> Verdict {
    let member = |name: &str, test: fn(&Value) -> bool| op.get(name).is_some_and(test);
    let lock = |op: &Object| target(op) && member("locked", Value::is_boolean);
    let admitted = match verb {
        "node.add" => {
            let rest = only(op, &["op", "node", "stencil", "within"])
                && stencil(op)
                && optional(op, "within", |held| held.is_null() || id(held));
            let Some(node) = op.get("node").filter(|_| rest) else { return Verdict::Unjudged };
            return node_draft(&joined(path, "node"), node);
        }
        "node.patch" => {
            only(op, &["op", "id", "within", "all", "patch", "stencil"])
                && target(op)
                && member("patch", node_patch)
                && stencil(op)
        }
        "node.splice" => return splice(path, op),
        "node.remove" | "edge.remove" => only(op, &["op", "id", "within", "all"]) && target(op),
        "edge.add" => only(op, &["op", "edge"]) && member("edge", |e| drawn(e, edge_end, true)),
        "edge.patch" => {
            only(op, &["op", "id", "patch"])
                && member("id", id)
                && member("patch", |p| drawn(p, edge_end, false))
        }
        "line.add" => only(op, &["op", "line"]) && member("line", |l| drawn(l, line_end, true)),
        "line.patch" => {
            only(op, &["op", "id", "patch"])
                && member("id", id)
                && member("patch", |p| drawn(p, line_end, false))
        }
        "line.remove" => only(op, &["op", "id"]) && member("id", id),
        "node.lock" | "edge.lock" => only(op, &["op", "id", "within", "all", "locked"]) && lock(op),
        "tidy" => tidy(op),
        _ => region(op),
    };
    admitted.into()
}

#[cfg(test)]
mod tests;
