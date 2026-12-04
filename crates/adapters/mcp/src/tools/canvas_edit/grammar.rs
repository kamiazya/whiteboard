//! The ops this binding judges: an op whose every member is one the schema
//! admits, in the shapes the ported verbs take. Anything else — a fault, or
//! a member this binding does not read (facets, a stencil id, a link's URL,
//! which Zod judges in words no recording holds) — is not judged here, and
//! the call is answered as a pending tool.

use serde_json::{Map, Value};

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

/// An edge or line draft, or a patch of one (`ends` absent allowed).
fn drawn(value: &Value, end: fn(&Value) -> bool, draft: bool) -> bool {
    let Some(element) = object(value) else { return false };
    let names: &[&str] = if draft {
        &["id", "from", "to", "color", "label", "bends"]
    } else {
        &["from", "to", "color", "label", "bends"]
    };
    let ends = ["from", "to"].iter().all(|name| match element.get(*name) {
        Some(held) => end(held),
        None => !draft,
    });
    only(element, names) && ends && optional(element, "id", new_id) && dressing(element)
}

/// A node draft of a kind this binding reads: text, file or group.
fn node_draft(value: &Value) -> bool {
    let Some(node) = object(value) else { return false };
    let common = optional(node, "id", new_id)
        && ["x", "y"].iter().all(|name| optional(node, name, number))
        && ["width", "height"].iter().all(|name| optional(node, name, size))
        && optional(node, "color", color);
    let base = ["type", "id", "x", "y", "width", "height", "color"];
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
    common && kind
}

/// Exactly one of `id`, `within` and `all: true`.
fn target(op: &Object) -> bool {
    let named = ["id", "within", "all"].iter().filter(|name| op.contains_key(**name)).count();
    named == 1
        && optional(op, "id", id)
        && optional(op, "within", id)
        && optional(op, "all", |held| held == &Value::Bool(true))
}

/// An op naming no stencil, which is `null` or absent.
fn no_stencil(op: &Object) -> bool {
    optional(op, "stencil", Value::is_null)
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

fn splice(op: &Object) -> bool {
    let line =
        |name: &str| op.get(name).and_then(|held| whole(held).then(|| held.as_f64()).flatten());
    let ordered =
        matches!((line("startLine"), line("endLine")), (Some(start), Some(end)) if start <= end);
    only(op, &["op", "id", "startLine", "endLine", "replacement"])
        && op.get("id").is_some_and(id)
        && ordered
        && op.get("replacement").is_some_and(|text| text_within(text, TEXT_MAX, false))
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

/// Whether this binding judges `op` to be one the schema admits.
pub(super) fn admits(op: &Value) -> bool {
    let Some(op) = object(op) else { return false };
    let member = |name: &str, test: fn(&Value) -> bool| op.get(name).is_some_and(test);
    let lock = |op: &Object| target(op) && member("locked", Value::is_boolean);
    match op.get("op").and_then(Value::as_str) {
        Some("node.add") => {
            only(op, &["op", "node", "stencil", "within"])
                && member("node", node_draft)
                && no_stencil(op)
                && optional(op, "within", |held| held.is_null() || id(held))
        }
        Some("node.patch") => {
            only(op, &["op", "id", "within", "all", "patch", "stencil"])
                && target(op)
                && member("patch", node_patch)
                && no_stencil(op)
        }
        Some("node.splice") => splice(op),
        Some("node.remove" | "edge.remove") => {
            only(op, &["op", "id", "within", "all"]) && target(op)
        }
        Some("edge.add") => {
            only(op, &["op", "edge"]) && member("edge", |e| drawn(e, edge_end, true))
        }
        Some("edge.patch") => {
            only(op, &["op", "id", "patch"])
                && member("id", id)
                && member("patch", |p| drawn(p, edge_end, false))
        }
        Some("line.add") => {
            only(op, &["op", "line"]) && member("line", |l| drawn(l, line_end, true))
        }
        Some("line.patch") => {
            only(op, &["op", "id", "patch"])
                && member("id", id)
                && member("patch", |p| drawn(p, line_end, false))
        }
        Some("line.remove") => only(op, &["op", "id"]) && member("id", id),
        Some("node.lock" | "edge.lock") => {
            only(op, &["op", "id", "within", "all", "locked"]) && lock(op)
        }
        Some("tidy") => tidy(op),
        Some("region.set") => region(op),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
