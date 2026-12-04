//! A batch stored as a PROPOSAL (`storeCanvasProposal`): the batch resolved
//! as an applied one is, and the DIFFERENCE between the board and what the
//! batch made of it stored as the proposal's changes, one per element, in
//! element-id order. The content is left as it was and only the proposals
//! plane grows.
//!
//! A change says what it sets in the patch's vocabulary, not in the stored
//! one: a node's `text`, `file`, `url` and `subpath` are read out of its
//! resource, which those keys already account for. A difference no change
//! can carry is not answered here.

use whiteboard_model::Value;
use whiteboard_model::canvas_value::{edge_value, line_value, node_value};
use whiteboard_model::node_content::{
    frame_background, frame_background_style, frame_label, node_file, node_subpath, node_text,
    node_url,
};
use whiteboard_model::spatial::{
    BackgroundStyle, CanvasEdge, CanvasLine, SpatialCanvas, SpatialNode,
};

use super::{CanvasEditPending, Halt};
use crate::content::field;

/// `nodePatchFieldsSchema`'s keys.
const NODE_PATCH: [&str; 12] = [
    "x",
    "y",
    "width",
    "height",
    "color",
    "text",
    "file",
    "subpath",
    "url",
    "label",
    "background",
    "backgroundStyle",
];
/// `edgePatchFieldsSchema`'s keys: every field of an edge but its id and
/// its tags.
const EDGE_PATCH: [&str; 6] = ["from", "to", "color", "label", "facets", "bends"];
/// `linePatchFieldsSchema`'s keys: every field of a line but its id.
const LINE_PATCH: [&str; 6] = ["from", "to", "color", "label", "bends", "facets"];

/// A difference no proposed change can carry.
const UNREPRESENTABLE: Halt = Halt::Pending(CanvasEditPending::Undecided);

/// One element on one side of the diff: its id, its stored value, and the
/// node it is when it is one, whose content the patch reads by name.
struct Element<'a> {
    id: &'a str,
    value: Value,
    node: Option<&'a SpatialNode>,
}

/// `nodePatchField`: a content key read out of the resource or the frame,
/// any other as the node stores it.
fn read(element: &Element<'_>, key: &str) -> Option<Value> {
    let text = |held: Option<&str>| held.map(|held| Value::String(held.to_owned()));
    let Some(node) = element.node else { return field(&element.value, key).cloned() };
    match key {
        "text" => text(node_text(node)),
        "file" => text(node_file(node)),
        "url" => text(node_url(node)),
        "subpath" => text(node_subpath(node)),
        "label" => text(frame_label(node)),
        "background" => text(frame_background(node)),
        "backgroundStyle" => text(frame_background_style(node).map(BackgroundStyle::as_str)),
        _ => field(&element.value, key).cloned(),
    }
}

/// `sameFieldValue`: a number is the same by `Object.is`, an object or a
/// list by its JSON text, anything else by value.
fn same(before: Option<&Value>, after: Option<&Value>) -> bool {
    match (before, after) {
        (Some(Value::Number(a)), Some(Value::Number(b))) => a.to_bits() == b.to_bits(),
        _ => before == after,
    }
}

fn keys(value: &Value) -> impl Iterator<Item = &str> {
    let entries = match value {
        Value::Map(entries) => entries.as_slice(),
        _ => &[],
    };
    entries.iter().map(|(key, _)| key.as_str())
}

/// The surface one collection is on: its prefix, its patch keys, and the
/// names its change ops give the element.
struct Surface {
    kind: &'static str,
    /// The key a patch and a removal name the element under.
    named: &'static str,
    patch: &'static [&'static str],
    /// Stored keys the patch keys already express.
    expressed: &'static [&'static str],
}

impl Surface {
    fn change(&self, element: &str, op: &str, body: Vec<(&str, Value)>) -> Value {
        let mut change = vec![
            ("id".to_owned(), Value::String(format!("{}:{element}", self.kind))),
            ("status".to_owned(), Value::String("open".to_owned())),
            ("op".to_owned(), Value::String(format!("{}.{op}", self.kind))),
        ];
        change.extend(body.into_iter().map(|(key, value)| (key.to_owned(), value)));
        Value::Map(change)
    }

    /// `patchBetween`: the patch keys that differ, with what each held before
    /// when it held anything; a stored key outside them that differs is no
    /// change a proposal can carry.
    fn patched(&self, before: &Element<'_>, after: &Element<'_>) -> Result<Option<Value>, Halt> {
        let (mut patch, mut assumed) = (Vec::new(), Vec::new());
        for key in self.patch {
            let (had, has) = (read(before, key), read(after, key));
            if same(had.as_ref(), has.as_ref()) {
                continue;
            }
            patch.extend(has.map(|has| ((*key).to_owned(), has)));
            assumed.extend(had.map(|had| ((*key).to_owned(), had)));
        }
        let swept = keys(&before.value).chain(keys(&after.value));
        let outside =
            |key: &&str| *key != "id" && !self.patch.contains(key) && !self.expressed.contains(key);
        for key in swept.filter(outside) {
            if !same(field(&before.value, key), field(&after.value, key)) {
                return Err(UNREPRESENTABLE);
            }
        }
        if patch.is_empty() {
            return Ok(None);
        }
        let named = Value::String(after.id.to_owned());
        let body = vec![
            (self.named, named),
            ("patch", Value::Map(patch)),
            ("assumed", Value::Map(assumed)),
        ];
        Ok(Some(self.change(after.id, "patch", body)))
    }

    /// `diffCollection`: what the batch added, changed and removed.
    fn diff(&self, before: &[Element<'_>], after: &[Element<'_>]) -> Result<Vec<Value>, Halt> {
        let mut changes = Vec::new();
        for next in after {
            match before.iter().find(|prior| prior.id == next.id) {
                None => {
                    let added = vec![(self.kind, next.value.clone())];
                    changes.push(self.change(next.id, "add", added));
                }
                Some(prior) => changes.extend(self.patched(prior, next)?),
            }
        }
        for prior in before.iter().filter(|prior| after.iter().all(|next| next.id != prior.id)) {
            let named = Value::String(prior.id.to_owned());
            let body = vec![(self.named, named), ("assumed", prior.value.clone())];
            changes.push(self.change(prior.id, "remove", body));
        }
        Ok(changes)
    }
}

const NODES: Surface =
    Surface { kind: "node", named: "nodeId", patch: &NODE_PATCH, expressed: &["resource"] };
const EDGES: Surface =
    Surface { kind: "edge", named: "edgeId", patch: &EDGE_PATCH, expressed: &[] };
const LINES: Surface =
    Surface { kind: "line", named: "lineId", patch: &LINE_PATCH, expressed: &[] };

fn nodes<'a>(canvas: &'a SpatialCanvas) -> Vec<Element<'a>> {
    let element =
        |node: &'a SpatialNode| Element { id: &node.id, value: node_value(node), node: Some(node) };
    canvas.nodes.iter().map(element).collect()
}

fn edges<'a>(canvas: &'a SpatialCanvas) -> Vec<Element<'a>> {
    let element =
        |edge: &'a CanvasEdge| Element { id: &edge.id, value: edge_value(edge), node: None };
    canvas.edges.iter().map(element).collect()
}

fn lines<'a>(canvas: &'a SpatialCanvas) -> Vec<Element<'a>> {
    let element =
        |line: &'a CanvasLine| Element { id: &line.id, value: line_value(line), node: None };
    canvas.lines.iter().flatten().map(element).collect()
}

/// `proposedChangesFromDiff`: every change between the board and what the
/// batch made of it, ordered by change id in UTF-16 code units.
pub(super) fn changes(before: &SpatialCanvas, after: &SpatialCanvas) -> Result<Vec<Value>, Halt> {
    let mut changes = NODES.diff(&nodes(before), &nodes(after))?;
    changes.extend(EDGES.diff(&edges(before), &edges(after))?);
    changes.extend(LINES.diff(&lines(before), &lines(after))?);
    let id = |change: &Value| match field(change, "id") {
        Some(Value::String(id)) => id.encode_utf16().collect::<Vec<u16>>(),
        _ => Vec::new(),
    };
    changes.sort_by_key(id);
    Ok(changes)
}

#[cfg(test)]
mod tests;
