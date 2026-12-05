//! The members of a `wb_thread_edit` op as the SDK judges them: an id, a
//! message, a flag and the anchor with its arms, each worded as
//! Zod 4 words it, every fault of a value reported in the order Zod finds
//! them.

use serde_json::{Map, Value};

use crate::tools::input::{Checked, Field, Kind, aborts, at, expected, joined, object_issues};
use crate::tools::lengths::{self, Bounds, list_issues};

/// `ID_MAX_CHARS`, `COMMENT_MESSAGE_MAX_CHARS`,
/// `TEXT_ANCHOR_CONTEXT_MAX_CHARS`, `TEXT_ANCHOR_QUOTE_MAX_CHARS` and
/// `CANVAS_MAX_NODES`.
const ID_MAX: usize = 256;
const BODY_MAX: usize = 4096;
const CONTEXT_MAX: usize = 32;
const QUOTE_MAX: usize = 1024;
const NODES_MAX: usize = 2000;
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A string under `bounds`, as a bounded string schema judges any value.
fn string_issues(path: &str, value: Option<&Value>, bounds: Bounds) -> Vec<String> {
    lengths::string_issues(path, value, bounds, None)
}

fn optional(
    value: Option<&Value>,
    judge: impl FnOnce(Option<&Value>) -> Vec<String>,
) -> Vec<String> {
    value.map_or_else(Vec::new, |held| judge(Some(held)))
}

/// Whether an optional member of the wrong type is there: Zod's type issue
/// stops the refinements of the object holding it.
fn wrong_type(value: Option<&Value>, holds: fn(&Value) -> bool) -> bool {
    value.is_some_and(|held| !holds(held))
}

const ID_BOUNDS: Bounds = Bounds {
    min: Some((1, Some("annotation id must not be empty"))),
    max: Some((ID_MAX, Some("an id is longer than the 256-character limit for one id"))),
};

/// A thread's id as it is chosen: `annotationIdInputSchema`.
pub(super) const NEW_ID: Checked = Checked {
    issues: |path, value| optional(value, |held| string_issues(path, held, ID_BOUNDS)),
    aborts: None,
};

/// A thread's id as it is named: `annotationIdSchema`, required and unbounded.
pub(super) const THREAD_ID: Checked = Checked {
    issues: |path, value| string_issues(path, value, Bounds { max: None, ..ID_BOUNDS }),
    aborts: None,
};

/// A message: `commentMessageInputSchema`, required.
pub(super) const BODY: Checked = Checked {
    issues: |path, value| {
        let bounds = Bounds {
            min: Some((1, Some("a comment message must not be empty"))),
            max: Some((
                BODY_MAX,
                Some(
                    "a comment message is longer than the 4096-character limit; split it across replies",
                ),
            )),
        };
        string_issues(path, value, bounds)
    },
    aborts: None,
};

/// `resolved`: an optional boolean.
pub(super) const RESOLVED: Checked = Checked {
    issues: |path, value| match value {
        None | Some(Value::Bool(_)) => Vec::new(),
        other => vec![expected(path, "boolean", other)],
    },
    aborts: None,
};

const NODE_ID_BOUNDS: Bounds =
    Bounds { min: Some((1, Some("node id must not be empty"))), max: None };

/// A node's or an edge's id in an anchor: `nodeIdSchema`.
const REFERENCE: Checked = Checked {
    issues: |path, value| optional(value, |held| string_issues(path, held, NODE_ID_BOUNDS)),
    aborts: Some(|value| wrong_type(value, Value::is_string)),
};

/// `integerSchema`, or `nonnegativeIntegerSchema`; one past the safe range is
/// not worded here.
fn whole(path: &str, value: Option<&Value>, floor: bool) -> Vec<String> {
    match value {
        Some(Value::Number(held)) => {
            let n = held.as_f64().unwrap_or(f64::NAN);
            if n > SAFE_INTEGER {
                vec![at(path, "Too big: expected int to be <=9007199254740991")]
            } else if n < -SAFE_INTEGER {
                vec![at(path, "Too small: expected int to be >=-9007199254740991")]
            } else if n.fract() != 0.0 {
                vec![expected(path, "int", value)]
            } else if floor && n < 0.0 {
                vec![at(path, "Too small: expected number to be >=0")]
            } else {
                Vec::new()
            }
        }
        other => vec![expected(path, "number", other)],
    }
}

fn required_int(floor: bool) -> impl Fn(&str, Option<&Value>) -> Vec<String> {
    move |path, value| whole(path, value, floor)
}

/// Whether a number is no whole number: the type issue, or `int()`'s, which
/// aborts outright.
fn not_whole(value: &Value) -> bool {
    value.as_f64().is_none_or(|n| n.fract() != 0.0)
}

const X: Checked = Checked {
    issues: |path, value| required_int(false)(path, value),
    aborts: Some(|value| value.is_none_or(not_whole)),
};
const START: Checked = Checked {
    issues: |path, value| required_int(true)(path, value),
    aborts: Some(|value| value.is_none_or(not_whole)),
};
const SIZE: Checked = Checked {
    issues: |path, value| optional(value, |held| whole(path, held, true)),
    aborts: Some(|value| value.is_some_and(not_whole)),
};

/// `nodeIds`: two to 2000 node ids.
const NODE_SET: Checked = Checked {
    issues: |path, value| {
        let bounds = Bounds {
            min: Some((2, Some("a node set names at least two nodes"))),
            max: Some((
                NODES_MAX,
                Some(
                    "a node set names more nodes than the 2000-node limit for one comment anchor, a whole canvas's worth",
                ),
            )),
        };
        optional(value, |held| {
            list_issues(path, held, bounds, |at, id| string_issues(at, Some(id), NODE_ID_BOUNDS))
        })
    },
    aborts: Some(|value| {
        wrong_type(value, |held| {
            held.as_array()
                .is_some_and(|ids| ids.len() <= NODES_MAX && ids.iter().all(Value::is_string))
        })
    }),
};

/// A kind the anchor union names; judged before the arm it picks.
const KIND: Field = Field {
    name: "kind",
    kind: Kind::Checked(Checked { issues: |_, _| Vec::new(), aborts: None }),
};

const SPATIAL_FIELDS: &[Field] = &[
    KIND,
    Field { name: "nodeId", kind: Kind::Checked(REFERENCE) },
    Field { name: "edgeId", kind: Kind::Checked(REFERENCE) },
    Field { name: "nodeIds", kind: Kind::Checked(NODE_SET) },
    Field { name: "x", kind: Kind::Checked(X) },
    Field { name: "y", kind: Kind::Checked(X) },
    Field { name: "width", kind: Kind::Checked(SIZE) },
    Field { name: "height", kind: Kind::Checked(SIZE) },
];

const TEXT_FIELDS: &[Field] = &[
    KIND,
    Field { name: "nodeId", kind: Kind::Checked(REFERENCE) },
    Field { name: "quote", kind: Kind::Checked(QUOTE) },
    Field { name: "start", kind: Kind::Checked(START) },
    Field { name: "end", kind: Kind::Checked(START) },
];

const DOCUMENT_FIELDS: &[Field] = &[KIND];

/// A context beside a quote, which a tool bounds.
const CONTEXT: Checked = Checked {
    issues: |path, value| {
        let words = "a text anchor's context is longer than the 32-character limit; keep the characters nearest the passage";
        optional(value, |held| {
            string_issues(path, held, Bounds { min: None, max: Some((CONTEXT_MAX, Some(words))) })
        })
    },
    aborts: Some(|value| wrong_type(value, Value::is_string)),
};

const EXACT: Checked = Checked {
    issues: |path, value| {
        let words = "a text anchor's quote is longer than the 1024-character limit for the passage one anchor quotes; quote a shorter passage, or split a replacement across changes";
        let empty = "a text anchor must quote at least one character";
        string_issues(
            path,
            value,
            Bounds { min: Some((1, Some(empty))), max: Some((QUOTE_MAX, Some(words))) },
        )
    },
    aborts: Some(|value| !value.is_some_and(Value::is_string)),
};

const QUOTE_FIELDS: &[Field] = &[
    Field { name: "prefix", kind: Kind::Checked(CONTEXT) },
    Field { name: "exact", kind: Kind::Checked(EXACT) },
    Field { name: "suffix", kind: Kind::Checked(CONTEXT) },
];

const QUOTE: Checked = Checked {
    issues: |path, value| match value {
        Some(Value::Object(quote)) => object_issues(path, QUOTE_FIELDS, quote),
        other => vec![expected(path, "object", other)],
    },
    aborts: Some(|value| match value {
        Some(Value::Object(quote)) => any_aborts(QUOTE_FIELDS, quote),
        _ => true,
    }),
};

/// Whether a member of `object` stops Zod judging its refinements.
fn any_aborts(fields: &[Field], object: &Map<String, Value>) -> bool {
    fields.iter().any(|field| aborts(&field.kind, object.get(field.name)))
}

/// The refinements of an arm that fail, in the schema's order.
type Refinements = fn(&Map<String, Value>) -> Vec<&'static str>;

/// An anchor: an object whose `kind` names an arm, held to that arm.
pub(super) const ANCHOR: Checked = Checked { issues: anchor_issues, aborts: None };

fn anchor_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    let Some(Value::Object(anchor)) = value else {
        return vec![expected(path, "object", value)];
    };
    let (fields, refines): (&[Field], Refinements) =
        match anchor.get("kind").and_then(Value::as_str) {
            Some("spatial") => (SPATIAL_FIELDS, spatial_refinements),
            Some("text") => (TEXT_FIELDS, text_refinements),
            Some("document") => (DOCUMENT_FIELDS, |_| Vec::new()),
            _ => {
                let words = "Invalid discriminator value. Expected 'spatial' | 'text' | 'document'";
                return vec![at(&joined(path, "kind"), words)];
            }
        };
    let issues = object_issues(path, fields, anchor);
    // A refinement runs over the parsed object only when no member's issue
    // aborted it; an unknown key, a length and a refinement's own issue do not.
    if any_aborts(fields, anchor) {
        return issues;
    }
    issues.into_iter().chain(refines(anchor).into_iter().map(|words| at(path, words))).collect()
}

fn refs(anchor: &Map<String, Value>, key: &str) -> bool {
    anchor.contains_key(key)
}

/// The spatial arm's refinements that fail, in the schema's order.
fn spatial_refinements(anchor: &Map<String, Value>) -> Vec<&'static str> {
    let named = ["nodeId", "edgeId", "nodeIds"].iter().filter(|key| refs(anchor, key)).count();
    let mut broken = Vec::new();
    if named > 1 {
        broken.push("a spatial anchor names a node, an edge or a node set, not two of them");
    }
    if let Some(Value::Array(ids)) = anchor.get("nodeIds") {
        let distinct: std::collections::BTreeSet<&str> =
            ids.iter().filter_map(Value::as_str).collect();
        if distinct.len() != ids.len() {
            broken.push("a node set names each node once");
        }
    }
    if refs(anchor, "width") != refs(anchor, "height") {
        broken.push("a region has both a width and a height");
    }
    broken
}

/// The text arm's one refinement: a passage does not end before it starts.
fn text_refinements(anchor: &Map<String, Value>) -> Vec<&'static str> {
    let number = |key: &str| anchor.get(key).and_then(Value::as_f64);
    match (number("start"), number("end")) {
        (Some(start), Some(end)) if end < start => {
            vec!["a text anchor must not end before it starts"]
        }
        _ => Vec::new(),
    }
}
