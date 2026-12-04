//! `wb_canvas_edit` over `whiteboard-ops`'s `CanvasEdit`: its input judged
//! as the SDK judges it as far as the recording holds the SDK's words, the
//! ops read into the operation's, and what the operation leaves pending
//! answered as a pending tool.
//!
//! An op is judged by [`grammar::judge`]: one it admits is read, one it
//! refuses is refused in the SDK's words, and any other (a fault in words no
//! recording holds, or a member no ported verb reads) is [`UNJUDGED`], so the
//! call is answered as a pending tool rather than in words guessed.

mod grammar;

use serde_json::{Map, Value};
use whiteboard_model::canvas_value::{bends_of, color_of, edge_end_of, line_end_of};
use whiteboard_model::checks::canonical_ulid;
use whiteboard_model::spatial::{BackgroundStyle, CanvasColor};
use whiteboard_ops::{
    CanvasEdit, CanvasEditAnswer, CanvasEditInput, CanvasEditMode, CanvasOp, DraftKind, Drawn,
    Dressing, NodeDraft, NodePatch, Target,
};

use super::Binding;
use super::body_edit::fields;
use super::canvas_snapshot::snapshot_json;
use super::document_list::WORKSPACE_ADDRESS;
use super::facet_set::plain;
use super::input::{Checked, Field, Input, Kind, Refined, expected, joined, length_issue};
use super::json::Json;
use super::thread_edit::UNJUDGED;

/// `OPS_PER_CALL_MAX`.
const OPS_MAX: usize = 200;
/// `OPS_PER_CALL_LIMIT_PHRASE`'s refusal.
const TOO_MANY_OPS: &str =
    "more ops than the 200-op limit for one call; split the batch across calls";

impl Binding for CanvasEdit {
    const NAME: &str = "wb_canvas_edit";
    const CONTRACT: &str = include_str!("../../../../../contracts/tools/wb_canvas_edit.json");
    const INPUT: Input = Input {
        fields: &[
            WORKSPACE_ADDRESS,
            Field {
                name: "documentId",
                kind: Kind::Text(Refined {
                    test: canonical_ulid,
                    message: "must be a canonical ULID",
                }),
            },
            Field {
                name: "ops",
                kind: Kind::Checked(Checked { issues: ops_issues, aborts: None }),
            },
            Field { name: "mode", kind: Kind::Choice(&["apply", "propose"]) },
            Field { name: "proposalId", kind: Kind::Checked(fields::PROPOSAL_ID) },
            Field { name: "author", kind: Kind::Checked(fields::AUTHOR) },
            Field { name: "follow", kind: Kind::Flag },
        ],
        refine: None,
    };

    fn input(arguments: &Map<String, Value>, workspace_id: Option<String>) -> CanvasEditInput {
        let ops = arguments.get("ops").and_then(Value::as_array);
        CanvasEditInput {
            workspace_id: workspace_id.unwrap_or_default(),
            document_id: text(arguments.get("documentId")).unwrap_or_default(),
            ops: ops.map(|ops| ops.iter().map(op_of).collect()).unwrap_or_default(),
            mode: match arguments.get("mode").and_then(Value::as_str) {
                Some("apply") => Some(CanvasEditMode::Apply),
                Some(_) => Some(CanvasEditMode::Propose),
                None => None,
            },
            proposal_id: text(arguments.get("proposalId")),
            author: text(arguments.get("author")),
            follow: arguments.get("follow").and_then(Value::as_bool).unwrap_or(true),
        }
    }

    fn output(answer: &CanvasEditAnswer) -> Option<Json> {
        let CanvasEditAnswer::Edited(edited) = answer else { return None };
        let ids = |ids: &[String]| Json::List(ids.iter().cloned().map(Json::Text).collect());
        let touched = Json::Object(vec![
            ("nodes", ids(&edited.touched.nodes)),
            ("edges", ids(&edited.touched.edges)),
            ("lines", ids(&edited.touched.lines)),
        ]);
        let geometry = edited.geometry.iter().map(|placed| {
            Json::Object(vec![
                ("id", Json::Text(placed.id.clone())),
                ("x", Json::Number(placed.x)),
                ("y", Json::Number(placed.y)),
                ("width", Json::Number(placed.width)),
                ("height", Json::Number(placed.height)),
            ])
        });
        let applied = f64::from(u32::try_from(edited.applied).unwrap_or(u32::MAX));
        let mut members = vec![
            ("documentId", Json::Text(edited.document_id.clone())),
            ("applied", Json::Number(applied)),
            ("touched", touched),
            ("geometry", Json::List(geometry.collect())),
            ("snapshot", snapshot_json(&edited.snapshot)),
        ];
        if let Some(proposal) = &edited.proposed {
            members.push(("proposed", Json::Plain(proposal.clone())));
        }
        Some(Json::Object(members))
    }

    fn unjudged(refusal: &str) -> bool {
        refusal.contains(UNJUDGED)
    }
}

/// `ops`: one to 200 ops, each judged by [`grammar::judge`] and the refused
/// ones' issues in order. A list past 200 is judged only when every op is
/// admitted, and an object with a `length` not at all.
fn ops_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    let bounds = |length: usize, what: &str| {
        length_issue(path, (1, OPS_MAX), length, what, Some(TOO_MANY_OPS))
    };
    let unjudged = || vec![UNJUDGED.to_owned()];
    let ops = match value {
        Some(Value::Array(ops)) => ops,
        Some(Value::String(text)) => {
            let units = super::input::characters(text);
            return std::iter::once(expected(path, "array", value))
                .chain(bounds(units, "string"))
                .collect();
        }
        Some(Value::Object(object)) if object.contains_key("length") => return unjudged(),
        _ => return vec![expected(path, "array", value)],
    };
    let verdicts: Vec<grammar::Verdict> = ops
        .iter()
        .enumerate()
        .map(|(at, op)| grammar::judge(&joined(path, &at.to_string()), op))
        .collect();
    if verdicts.contains(&grammar::Verdict::Unjudged) {
        return unjudged();
    }
    let refused: Vec<String> = verdicts
        .into_iter()
        .filter_map(|verdict| match verdict {
            grammar::Verdict::Refused(issue) => Some(issue),
            _ => None,
        })
        .collect();
    match bounds(ops.len(), "array") {
        Some(_) if !refused.is_empty() => unjudged(),
        Some(issue) => vec![issue],
        None => refused,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

/// A list of ids, as the grammar holds it to be.
fn ids(value: Option<&Value>) -> Option<Vec<String>> {
    let items = value.and_then(Value::as_array)?;
    Some(items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
}

fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64)
}

fn color(value: Option<&Value>) -> Option<CanvasColor> {
    value.and_then(|held| color_of(&plain(held)))
}

fn target(op: &Value) -> Target {
    match (text(op.get("id")), text(op.get("within"))) {
        (Some(id), _) => Target::Id(id),
        (None, Some(group)) => Target::Within(group),
        (None, None) => Target::All,
    }
}

fn draft(node: &Value) -> NodeDraft {
    let member = |name: &str| text(node.get(name));
    let kind = match node.get("type").and_then(Value::as_str) {
        Some("text") => DraftKind::Text(member("text").unwrap_or_default()),
        Some("file") => {
            DraftKind::File { file: member("file").unwrap_or_default(), subpath: member("subpath") }
        }
        Some("link") => DraftKind::Link(member("url").unwrap_or_default()),
        _ => DraftKind::Group {
            label: member("label"),
            background: member("background"),
            style: member("backgroundStyle").and_then(|style| BackgroundStyle::from_wire(&style)),
        },
    };
    NodeDraft {
        id: member("id"),
        kind,
        x: number(node.get("x")),
        y: number(node.get("y")),
        width: number(node.get("width")),
        height: number(node.get("height")),
        color: color(node.get("color")),
        facets: bucket(node.get("facets")),
    }
}

/// A facets bucket as given, in the order this binding reads it.
fn bucket(value: Option<&Value>) -> Option<whiteboard_model::Map> {
    let members = value.and_then(Value::as_object)?;
    Some(members.iter().map(|(key, payload)| (key.clone(), plain(payload))).collect())
}

fn node_patch(patch: &Value) -> NodePatch {
    NodePatch {
        x: number(patch.get("x")),
        y: number(patch.get("y")),
        width: number(patch.get("width")),
        height: number(patch.get("height")),
        color: color(patch.get("color")),
        label: text(patch.get("label")),
    }
}

/// An edge or a line as drawn, each end read by `end`.
fn drawn<End>(element: &Value, end: impl Fn(&Value) -> Option<End>) -> Drawn<Option<End>> {
    let read = |name: &str| element.get(name).and_then(&end);
    Drawn {
        id: text(element.get("id")),
        from: read("from"),
        to: read("to"),
        dressing: Dressing {
            color: color(element.get("color")),
            label: text(element.get("label")),
            bends: element.get("bends").and_then(|held| bends_of(&plain(held))),
            facets: bucket(element.get("facets")),
        },
    }
}

/// A draft, whose ends the grammar has held to be there.
fn whole<End: Default>(drawn: Drawn<Option<End>>) -> Drawn<End> {
    let (from, to) = (drawn.from.unwrap_or_default(), drawn.to.unwrap_or_default());
    Drawn { id: drawn.id, from, to, dressing: drawn.dressing }
}

fn edge_end(value: &Value) -> Option<whiteboard_model::spatial::EdgeEnd> {
    edge_end_of(&plain(value))
}

fn line_end(value: &Value) -> Option<whiteboard_model::spatial::LineEnd> {
    line_end_of(&plain(value))
}

/// An op [`grammar::judge`] admits, read into the operation's: every member the
/// grammar holds to be there is read as given.
fn op_of(op: &Value) -> CanvasOp {
    let member = |name: &str| op.get(name).unwrap_or(&Value::Null);
    let locked = || member("locked").as_bool().unwrap_or(false);
    let id = || text(Some(member("id"))).unwrap_or_default();
    match member("op").as_str().unwrap_or_default() {
        "node.add" => CanvasOp::NodeAdd {
            node: draft(member("node")),
            within: text(op.get("within")),
            stencil: text(op.get("stencil")),
        },
        "node.patch" => CanvasOp::NodePatch {
            target: target(op),
            patch: node_patch(member("patch")),
            stencil: text(op.get("stencil")),
        },
        "node.splice" => CanvasOp::NodeSplice {
            id: id(),
            start_line: member("startLine").as_f64().unwrap_or_default(),
            end_line: member("endLine").as_f64().unwrap_or_default(),
            replacement: text(Some(member("replacement"))).unwrap_or_default(),
        },
        "node.remove" => CanvasOp::NodeRemove(target(op)),
        "edge.add" => CanvasOp::EdgeAdd(whole(drawn(member("edge"), edge_end))),
        "edge.patch" => CanvasOp::EdgePatch { id: id(), patch: drawn(member("patch"), edge_end) },
        "edge.remove" => CanvasOp::EdgeRemove(target(op)),
        "line.add" => CanvasOp::LineAdd(whole(drawn(member("line"), line_end))),
        "line.patch" => CanvasOp::LinePatch { id: id(), patch: drawn(member("patch"), line_end) },
        "line.remove" => CanvasOp::LineRemove(id()),
        "node.lock" => CanvasOp::NodeLock { target: target(op), locked: locked() },
        "edge.lock" => CanvasOp::EdgeLock { target: target(op), locked: locked() },
        "tidy" => CanvasOp::Tidy { scope: ids(op.get("scope")), within: text(op.get("within")) },
        _ => CanvasOp::RegionSet {
            within: text(op.get("within")).unwrap_or_default(),
            nodes: ids(op.get("nodes")).unwrap_or_default(),
            edges: ids(op.get("edges")),
        },
    }
}

#[cfg(test)]
mod tests;
