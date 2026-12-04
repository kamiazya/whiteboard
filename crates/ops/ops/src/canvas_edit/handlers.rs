//! One handler per op (`CANVAS_EDIT_HANDLERS`), each applied to the board
//! and refused by the sentence the TypeScript's handler throws.

mod groups;
mod nodes;
mod region;
mod tidy;

use std::collections::BTreeSet;

use whiteboard_facet_engine::plugin_manifest::FacetTarget;
use whiteboard_model::Map;
use whiteboard_model::spatial::{CanvasEdge, CanvasLine, EdgeEnd, LineEnd};

use super::board::{Board, mint};
use super::vocabulary::Vocabulary;
use super::{CanvasEditPending, CanvasOp, Drawn, Halt, Target, refused};

/// Why one op stops: the detail a refusal of it carries, or what it needs
/// that this crate does not answer yet.
pub(super) enum Stop {
    Refused(String),
    Pending(CanvasEditPending),
}

impl From<String> for Stop {
    fn from(detail: String) -> Self {
        Self::Refused(detail)
    }
}

type Step = Result<(), Stop>;

/// Applies op `index` of the batch, its facets and stencil read through
/// `vocabulary`.
pub(super) fn apply(
    board: &mut Board,
    vocabulary: &Vocabulary,
    op: &CanvasOp,
    index: usize,
) -> Result<(), Halt> {
    let step = match op {
        CanvasOp::NodeAdd { node, within, stencil } => {
            nodes::add(board, vocabulary, node, within.as_deref(), stencil.as_deref())
        }
        CanvasOp::NodePatch { target, patch, stencil } => {
            nodes::patch(board, vocabulary, target, patch, stencil.as_deref())
        }
        CanvasOp::NodeSplice { id, start_line, end_line, replacement } => {
            nodes::splice(board, id, (*start_line, *end_line), replacement)
        }
        CanvasOp::NodeRemove(target) => nodes::remove(board, target),
        CanvasOp::EdgeAdd(draft) => add_edge(board, vocabulary, draft),
        CanvasOp::EdgePatch { id, patch } => patch_edge(board, vocabulary, id, patch),
        CanvasOp::EdgeRemove(target) => remove_edges(board, target),
        CanvasOp::LineAdd(draft) => add_line(board, vocabulary, draft),
        CanvasOp::LinePatch { id, patch } => patch_line(board, vocabulary, id, patch),
        CanvasOp::LineRemove(id) => remove_line(board, id),
        CanvasOp::NodeLock { target, locked } => lock_nodes(board, target, *locked),
        CanvasOp::EdgeLock { target, locked } => lock_edges(board, target, *locked),
        CanvasOp::Tidy { scope, within } => tidy::tidy(board, scope.as_deref(), within.as_deref()),
        CanvasOp::RegionSet { within, nodes, edges } => {
            region::set(board, &region::Region { within, nodes, edges: edges.as_deref() })
        }
    };
    step.map_err(|stop| match stop {
        Stop::Refused(detail) => refused(index, op.name(), detail),
        Stop::Pending(pending) => Halt::Pending(pending),
    })
}

/// `lockedDetail`.
pub(super) fn locked_detail(kind: &str, id: &str) -> String {
    let op = if kind == "node" { "a node.lock" } else { "an edge.lock" };
    format!("{kind} \"{id}\" is locked; unlock it with {op} op first")
}

/// Every id edges and lines answer to: one id space.
fn element_ids(board: &Board) -> Vec<&str> {
    let edges = board.edges.iter().map(|edge| edge.id.as_str());
    edges.chain(board.lines.iter().map(|line| line.id.as_str())).collect()
}

/// The node a line's end sits on, when it sits on one.
fn line_node(end: &LineEnd) -> Option<&str> {
    match end {
        LineEnd::LineEndNode(on) => Some(on.node.as_str()),
        LineEnd::LineEndPoint(_) => None,
    }
}

/// Every node `ends` names must be on the board; `then` is what a refusal
/// adds after the name.
fn refuse_missing_ends<'e>(
    board: &Board,
    ends: impl IntoIterator<Item = &'e str>,
    then: &str,
) -> Step {
    for end in ends {
        if board.node_at(end).is_none() {
            return Err(format!("endpoint \"{end}\" is not on the canvas{then}").into());
        }
    }
    Ok(())
}

const ADD_FIRST: &str = "; add that node first";

/// The bucket an edge or a line draft stores, judged as an edge's: a line
/// is ink, which is the edge slot of the facet targets.
fn ink_facets<End>(vocabulary: &Vocabulary, drawn: &Drawn<End>) -> Result<Option<Map>, Stop> {
    vocabulary.drafted(drawn.dressing.facets.as_ref(), FacetTarget::Edge)
}

/// A patch's bucket, which REPLACES the element's: an emptied one leaves it
/// none.
fn patched_facets<End>(
    vocabulary: &Vocabulary,
    held: &mut Option<Map>,
    patch: &Drawn<End>,
) -> Result<(), Stop> {
    if let Some(bucket) = patch.dressing.facets.as_ref() {
        *held = vocabulary.checked(bucket, FacetTarget::Edge)?;
    }
    Ok(())
}

fn add_edge(board: &mut Board, vocabulary: &Vocabulary, draft: &Drawn<EdgeEnd>) -> Step {
    let facets = ink_facets(vocabulary, draft)?;
    let id = draft.id.clone().unwrap_or_else(|| mint(&element_ids(board), "e"));
    if board.edge_at(&id).is_some() {
        return Err(format!(
            "edge id \"{id}\" is already on the canvas; patch it or choose another id"
        )
        .into());
    }
    if board.line_at(&id).is_some() {
        return Err(format!(
            "\"{id}\" is already the id of a line; edges and lines share one id space"
        )
        .into());
    }
    refuse_missing_ends(board, [draft.from.node.as_str(), draft.to.node.as_str()], ADD_FIRST)?;
    board.edges.push(CanvasEdge {
        id: id.clone(),
        from: draft.from.clone(),
        to: draft.to.clone(),
        color: draft.dressing.color.clone(),
        label: draft.dressing.label.clone(),
        bends: draft.dressing.bends.clone(),
        facets,
        tags: None,
    });
    board.touched_edges.insert(id);
    Ok(())
}

fn patch_edge(
    board: &mut Board,
    vocabulary: &Vocabulary,
    id: &str,
    patch: &Drawn<Option<EdgeEnd>>,
) -> Step {
    let Some(edge) = board.edge_at(id) else {
        return Err(format!("edge \"{id}\" is not on the canvas").into());
    };
    if board.edge_locked(id) {
        return Err(locked_detail("edge", id).into());
    }
    let mut merged = edge.clone();
    patched_facets(vocabulary, &mut merged.facets, patch)?;
    merged.from = patch.from.clone().unwrap_or(merged.from);
    merged.to = patch.to.clone().unwrap_or(merged.to);
    dress(&mut merged.color, &mut merged.label, &mut merged.bends, patch);
    refuse_missing_ends(board, [merged.from.node.as_str(), merged.to.node.as_str()], "")?;
    if let Some(held) = board.edges.iter_mut().find(|edge| edge.id == id) {
        *held = merged;
    }
    board.touched_edges.insert(id.to_owned());
    Ok(())
}

/// The dressing a patch names, laid over what the element holds.
fn dress<End>(
    color: &mut Option<whiteboard_model::spatial::CanvasColor>,
    label: &mut Option<String>,
    bends: &mut Option<Vec<whiteboard_model::spatial::CanvasPoint>>,
    patch: &Drawn<End>,
) {
    let given = &patch.dressing;
    if given.color.is_some() {
        color.clone_from(&given.color);
    }
    if given.label.is_some() {
        label.clone_from(&given.label);
    }
    if given.bends.is_some() {
        bends.clone_from(&given.bends);
    }
}

fn remove_edges(board: &mut Board, target: &Target) -> Step {
    let ids = board.edge_targets(target)?;
    if let Some(id) = ids.iter().find(|id| board.edge_locked(id)) {
        return Err(locked_detail("edge", id).into());
    }
    board.edges.retain(|edge| !ids.contains(&edge.id));
    for id in &ids {
        board.edge_locks.remove(id);
    }
    board.touched_edges.extend(ids);
    Ok(())
}

fn add_line(board: &mut Board, vocabulary: &Vocabulary, draft: &Drawn<LineEnd>) -> Step {
    let facets = ink_facets(vocabulary, draft)?;
    let id = draft.id.clone().unwrap_or_else(|| mint(&element_ids(board), "l"));
    if board.line_at(&id).is_some() {
        return Err(format!(
            "line id \"{id}\" is already on the canvas; patch it or choose another id"
        )
        .into());
    }
    if board.edge_at(&id).is_some() {
        return Err(format!(
            "\"{id}\" is already the id of an edge; edges and lines share one id space"
        )
        .into());
    }
    let ends = [line_node(&draft.from), line_node(&draft.to)];
    refuse_missing_ends(board, ends.into_iter().flatten(), ADD_FIRST)?;
    board.lines.push(CanvasLine {
        id: id.clone(),
        from: draft.from.clone(),
        to: draft.to.clone(),
        color: draft.dressing.color.clone(),
        label: draft.dressing.label.clone(),
        bends: draft.dressing.bends.clone(),
        facets,
    });
    board.touched_lines.insert(id);
    Ok(())
}

fn patch_line(
    board: &mut Board,
    vocabulary: &Vocabulary,
    id: &str,
    patch: &Drawn<Option<LineEnd>>,
) -> Step {
    let Some(line) = board.line_at(id) else {
        return Err(format!("line \"{id}\" is not on the canvas").into());
    };
    let mut merged = line.clone();
    patched_facets(vocabulary, &mut merged.facets, patch)?;
    merged.from = patch.from.clone().unwrap_or(merged.from);
    merged.to = patch.to.clone().unwrap_or(merged.to);
    dress(&mut merged.color, &mut merged.label, &mut merged.bends, patch);
    let ends = [line_node(&merged.from), line_node(&merged.to)];
    refuse_missing_ends(board, ends.into_iter().flatten(), "")?;
    if let Some(held) = board.lines.iter_mut().find(|line| line.id == id) {
        *held = merged;
    }
    board.touched_lines.insert(id.to_owned());
    Ok(())
}

fn remove_line(board: &mut Board, id: &str) -> Step {
    if board.line_at(id).is_none() {
        return Err(format!("line \"{id}\" is not on the canvas").into());
    }
    board.lines.retain(|line| line.id != id);
    board.touched_lines.insert(id.to_owned());
    Ok(())
}

/// A lock set with `ids` added or taken out.
fn set_locks(locks: &mut BTreeSet<String>, ids: &[String], locked: bool) {
    for id in ids {
        if locked {
            locks.insert(id.clone());
        } else {
            locks.remove(id);
        }
    }
}

fn lock_nodes(board: &mut Board, target: &Target, locked: bool) -> Step {
    let ids = board.node_targets(target)?;
    set_locks(&mut board.node_locks, &ids, locked);
    board.touched_nodes.extend(ids);
    Ok(())
}

fn lock_edges(board: &mut Board, target: &Target, locked: bool) -> Step {
    let ids = board.edge_targets(target)?;
    set_locks(&mut board.edge_locks, &ids, locked);
    board.touched_edges.extend(ids);
    Ok(())
}
