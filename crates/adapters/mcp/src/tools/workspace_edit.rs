//! `wb_workspace_edit` over `whiteboard-ops`'s `WorkspaceEdit`: its input
//! judged as the SDK judges it, every fault in the words the recording
//! holds; the workspace address handed to the operation as the
//! caller typed it, since the tool words its own refusal of an unknown one;
//! and what the operation leaves pending answered as a pending tool.

use serde_json::{Map, Value};
use whiteboard_model::checks::canonical_ulid;
use whiteboard_ops::{
    AppliedOp, WorkspaceEdit, WorkspaceEditAnswer, WorkspaceEditInput, WorkspaceOp, is_js_space,
};

use super::Binding;
use super::body_edit::fields::AUTHOR;
use super::document_list::WORKSPACE_ADDRESS;
use super::input::{
    Checked, Field, Input, Kind, Refined, at, expected, joined, object_issues, path_issues,
};
use super::json::Json;
use super::lengths::{Bounds, list_issues, string_issues};
use super::version_restore::path_segments;

/// `OPS_PER_CALL_MAX`, `DOCUMENT_PATH_MAX_LENGTH`, `DOCUMENT_NAME_MAX_LENGTH`
/// and `MARKDOWN_MAX_CHARS`.
const OPS_MAX: usize = 200;
const PATH_MAX: usize = 1024;
const NAME_MAX: usize = 200;
const MARKDOWN_MAX: usize = 256 * 1024;

const TOO_MANY_OPS: &str =
    "more ops than the 200-op limit for one call; split the batch across calls";
const OP_KINDS: &str = "Invalid discriminator value. Expected 'document.create' | 'document.set' | 'document.move' | 'document.delete' | 'folder.rename'";
const CREATE_KINDS: &str = "Invalid discriminator value. Expected 'markdown' | 'spatial'";
const NAME_TOO_LONG: &str = "a display name is at most 200 characters";
const MARKDOWN_TOO_LONG: &str = "markdown is longer than the 262144-character limit for one document; split the content across documents";

const SEGMENTS: Refined = Refined {
    test: path_segments,
    message: "each segment must be non-empty and contain only ASCII letters, digits and interior hyphens",
};

impl Binding for WorkspaceEdit {
    const NAME: &str = "wb_workspace_edit";
    const CONTRACT: &str = include_str!("../../../../../contracts/tools/wb_workspace_edit.json");
    const INPUT: Input = Input {
        fields: &[
            WORKSPACE_ADDRESS,
            Field { name: "createWorkspace", kind: Kind::Flag },
            Field { name: "actor", kind: Kind::Checked(AUTHOR) },
            Field {
                name: "ops",
                kind: Kind::Checked(Checked { issues: ops_issues, aborts: None }),
            },
        ],
        refine: None,
    };
    const RESOLVES_ITS_WORKSPACE: bool = true;

    fn input(arguments: &Map<String, Value>, _: Option<String>) -> WorkspaceEditInput {
        let ops = arguments.get("ops").and_then(Value::as_array);
        WorkspaceEditInput {
            address: text(arguments.get("workspaceId")).unwrap_or_default(),
            create_workspace: arguments.get("createWorkspace") == Some(&Value::Bool(true)),
            ops: ops.map(|ops| ops.iter().map(op_of).collect()).unwrap_or_default(),
        }
    }

    fn output(answer: &WorkspaceEditAnswer) -> Option<Json> {
        let WorkspaceEditAnswer::Edited(edited) = answer else { return None };
        let results = edited.results.iter().map(row).collect::<Vec<_>>();
        Some(Json::Object(vec![
            ("workspaceId", Json::Text(edited.workspace_id.clone())),
            ("applied", Json::Number(count(results.len()))),
            ("results", Json::List(results)),
        ]))
    }
}

/// A batch is far below 2^32 ops, so its count is an exact double.
fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn row(applied: &AppliedOp) -> Json {
    let mut members = vec![("op", Json::Text(applied.op.to_owned()))];
    if let Some(document_id) = &applied.document_id {
        members.push(("documentId", Json::Text(document_id.clone())));
    }
    members.push(("path", Json::Text(applied.path.clone())));
    // A follow pass that rewrote nothing says nothing.
    if !applied.followed.is_empty() {
        let ids = applied.followed.iter().map(|id| Json::Text(id.clone())).collect();
        members.push((
            "follow",
            Json::Object(vec![
                ("updatedDocumentIds", Json::List(ids)),
                ("failedDocumentIds", Json::List(Vec::new())),
            ]),
        ));
    }
    Json::Object(members)
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

/// An op the SDK has judged, as the operation tells them apart.
fn op_of(op: &Value) -> WorkspaceOp {
    let member = |key: &str| text(op.get(key));
    let document_id = || member("documentId").unwrap_or_default();
    match op.get("op").and_then(Value::as_str) {
        Some("document.create") if op.get("kind") == Some(&Value::from("spatial")) => {
            WorkspaceOp::CreateSpatial {
                path: member("path").unwrap_or_default(),
                name: member("name"),
            }
        }
        Some("document.create") => WorkspaceOp::CreateMarkdown,
        Some("document.move") => WorkspaceOp::Move {
            document_id: document_id(),
            path: member("path"),
            name: member("name"),
        },
        Some("document.delete") => WorkspaceOp::Delete { document_id: document_id() },
        Some("folder.rename") => WorkspaceOp::FolderRename {
            path: member("path").unwrap_or_default(),
            name: member("name"),
        },
        _ => WorkspaceOp::Set {
            document_id: document_id(),
            markdown: member("markdown").unwrap_or_default(),
        },
    }
}

/// `ops`: an array of one to 200 ops, each judged in turn.
fn ops_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    let bounds = Bounds { min: Some((1, None)), max: Some((OPS_MAX, Some(TOO_MANY_OPS))) };
    list_issues(path, value, bounds, op_issues)
}

/// A discriminator, judged before the arm it picks.
const PICKED: Kind = Kind::Checked(Checked { issues: |_, _| Vec::new(), aborts: None });
const OP: Field = Field { name: "op", kind: PICKED };
const KIND: Field = Field { name: "kind", kind: PICKED };

const DOCUMENT_ID: Field = Field {
    name: "documentId",
    kind: Kind::Text(Refined { test: canonical_ulid, message: "must be a canonical ULID" }),
};
const PATH: Field = Field {
    name: "path",
    kind: Kind::Checked(Checked {
        issues: |path, value| match value {
            None => vec![expected(path, "string", None)],
            Some(_) => path_issues(path, PATH_MAX, &SEGMENTS, value),
        },
        aborts: None,
    }),
};
const NAME: Field =
    Field { name: "name", kind: Kind::Checked(Checked { issues: name_issues, aborts: None }) };

const CREATE_MARKDOWN: &[Field] = &[
    OP,
    PATH,
    KIND,
    NAME,
    Field {
        name: "markdown",
        kind: Kind::Checked(Checked { issues: markdown_issues, aborts: None }),
    },
];
const CREATE_SPATIAL: &[Field] = &[OP, PATH, KIND, NAME];
const SET: &[Field] = &[
    OP,
    DOCUMENT_ID,
    Field {
        name: "markdown",
        kind: Kind::Checked(Checked {
            issues: |path, value| match value {
                None => vec![expected(path, "string", None)],
                Some(_) => markdown_issues(path, value),
            },
            aborts: None,
        }),
    },
];
const MOVE: &[Field] = &[
    OP,
    DOCUMENT_ID,
    Field { name: "path", kind: Kind::Path { max: PATH_MAX, segments: SEGMENTS } },
    NAME,
];
const DELETE: &[Field] = &[OP, DOCUMENT_ID];
const FOLDER: &[Field] = &[
    OP,
    PATH,
    Field {
        name: "name",
        kind: Kind::Checked(Checked { issues: folder_name_issues, aborts: None }),
    },
];

/// One op: an object whose `op` names an arm (a create's `kind` naming its
/// own), held to that arm's members, every fault in the arm's order.
fn op_issues(path: &str, op: &Value) -> Vec<String> {
    let Value::Object(members) = op else { return vec![expected(path, "object", Some(op))] };
    let fields = match members.get("op").and_then(Value::as_str) {
        Some("document.create") => match members.get("kind").and_then(Value::as_str) {
            Some("markdown") => CREATE_MARKDOWN,
            Some("spatial") => CREATE_SPATIAL,
            _ => return vec![at(&joined(path, "kind"), CREATE_KINDS)],
        },
        Some("document.set") => SET,
        Some("document.move") => MOVE,
        Some("document.delete") => DELETE,
        Some("folder.rename") => FOLDER,
        _ => return vec![at(&joined(path, "op"), OP_KINDS)],
    };
    object_issues(path, fields, members)
}

/// An optional `utf16Max(z.string(), max, too_long)`.
fn bounded(path: &str, value: Option<&Value>, max: usize, too_long: &'static str) -> Vec<String> {
    let bounds = Bounds { min: None, max: Some((max, Some(too_long))) };
    value.map_or_else(Vec::new, |held| string_issues(path, Some(held), bounds, None))
}

/// A display name: `documentNameSchema`.
fn name_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    bounded(path, value, NAME_MAX, NAME_TOO_LONG)
}

/// A body: `markdownInputSchema`.
fn markdown_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    bounded(path, value, MARKDOWN_MAX, MARKDOWN_TOO_LONG)
}

/// A folder's name: `folderNameSchema`, any string `folderNameRefusal` lets
/// through.
fn folder_name_issues(path: &str, value: Option<&Value>) -> Vec<String> {
    match value {
        None => Vec::new(),
        Some(Value::String(name)) => {
            folder_name_refusal(name).map(|why| at(path, why)).into_iter().collect()
        }
        other => vec![expected(path, "string", other)],
    }
}

/// `folderNameRefusal`: blank, holding a `/`, or past the name bound, each
/// judged on the name as JavaScript's `trim` leaves it.
fn folder_name_refusal(name: &str) -> Option<&'static str> {
    let trimmed = name.trim_matches(is_js_space);
    if trimmed.is_empty() {
        Some("A folder name cannot be blank.")
    } else if trimmed.contains('/') {
        Some("A folder name cannot contain \"/\", which separates folders in a path.")
    } else if trimmed.encode_utf16().count() > NAME_MAX {
        Some("A folder name is at most 200 characters.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
