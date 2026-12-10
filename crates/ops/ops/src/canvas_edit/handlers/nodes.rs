//! The node ops: add, patch, splice and remove.

use whiteboard_facet_engine::plugin_manifest::FacetTarget;
use whiteboard_model::Map;
use whiteboard_model::node_content::{NodeKind, is_frame, node_kind, node_text};
use whiteboard_model::spatial::{NodeResource, SpatialNode};

use super::super::board::{Board, CANVAS_MAX_NODES, Unplaced, mint};
use super::super::vocabulary::Vocabulary;
use super::super::{CanvasEditPending, DraftKind, NodeDraft, NodePatch, Placed, Target};
use super::groups::{hold_chosen_position, place_inside};
use super::{Step, Stop, locked_detail};
use crate::js_offset::offset;

/// `NODE_TEXT_MAX_CHARS`, in UTF-16 units.
const NODE_TEXT_MAX_CHARS: usize = 8 * 1024;
const TEXT_MIME: &str = "text/markdown";
const FILE_MIME: &str = "application/octet-stream";
const LINK_MIME: &str = "text/uri-list";

const MEASURED: Stop = Stop::Pending(CanvasEditPending::Measurement);

/// `publishedKind`: the word the canvas tools call a node's kind.
fn published_kind(node: &SpatialNode) -> &'static str {
    match node_kind(node) {
        Some(NodeKind::Text) => "text",
        Some(NodeKind::File) => "file",
        Some(NodeKind::Link) => "link",
        Some(NodeKind::Frame) | None => "group",
    }
}

/// `draftSize` for a node that is not text: a group keeps the flat default
/// rather than the board's width.
fn draft_size(board: &Board, draft: &NodeDraft) -> (f64, f64) {
    let group = matches!(draft.kind, DraftKind::Group { .. });
    let (fallback_width, fallback_height) = if group { (400.0, 300.0) } else { (260.0, 120.0) };
    let prevailing = if group { None } else { board.prevailing };
    let width = draft.width.or(prevailing).unwrap_or(fallback_width);
    (width, draft.height.unwrap_or(fallback_height))
}

/// The model node a draft that is not text becomes, carrying the facets its
/// bucket was judged to store.
fn node_of(
    draft: &NodeDraft,
    id: String,
    (at, size): ((f64, f64), (f64, f64)),
    facets: Option<Map>,
) -> SpatialNode {
    let mut node = SpatialNode {
        id,
        x: at.0,
        y: at.1,
        width: size.0,
        height: size.1,
        color: draft.color.clone(),
        facets,
        ..SpatialNode::default()
    };
    match &draft.kind {
        DraftKind::Text(_) => {}
        DraftKind::File { file, subpath } => {
            node.resource = Some(NodeResource {
                mime_type: FILE_MIME.to_owned(),
                location: Some(file.clone()),
                subpath: subpath.clone(),
                ..NodeResource::default()
            });
        }
        DraftKind::Link(url) => {
            node.resource = Some(NodeResource {
                mime_type: LINK_MIME.to_owned(),
                location: Some(url.clone()),
                ..NodeResource::default()
            });
        }
        DraftKind::Group { label, background, style } => {
            node.label.clone_from(label);
            node.background.clone_from(background);
            node.background_style = *style;
        }
    }
    node
}

/// `node.add`: the node where the caller put it, in a slot inside the group
/// it names, or at the cursor, then dressed in the stencil it names; a group
/// at the cursor is remembered, since a later `region.set` puts it around its
/// members.
pub(super) fn add(
    board: &mut Board,
    vocabulary: &Vocabulary,
    draft: &NodeDraft,
    within: Option<&str>,
    stencil: Option<&str>,
) -> Step {
    let facets = vocabulary.drafted(draft.facets.as_ref(), FacetTarget::Node)?;
    let id = draft.id.clone().unwrap_or_else(|| {
        let taken: Vec<&str> = board.nodes.iter().map(|node| node.id.as_str()).collect();
        mint(&taken, "n")
    });
    if board.node_at(&id).is_some() {
        return Err(format!(
            "node id \"{id}\" is already on the canvas; patch it or choose another id"
        )
        .into());
    }
    // A text node's height is measured, which is pending here.
    if matches!(draft.kind, DraftKind::Text(_)) {
        return Err(MEASURED);
    }
    let (width, height) = draft_size(board, draft);
    let group = within.map(|within| board.group_named(within).cloned()).transpose()?;
    let chosen = draft.x.zip(draft.y);
    let at = match (chosen, &group) {
        (Some(at), _) => at,
        (None, None) => board.next_place(width, height),
        (None, Some(group)) => {
            let slots = place_inside(board, group, &[(width, height)])?;
            slots.first().copied().unwrap_or_default()
        }
    };
    let node = node_of(draft, id.clone(), (at, (width, height)), facets);
    if let Some(group) = group.as_ref().filter(|_| chosen.is_some()) {
        hold_chosen_position(board, group, &node)?;
    }
    board.nodes.push(vocabulary.dress(node, stencil, draft.color.as_ref())?);
    if chosen.is_none() {
        board.place(Placed { id: id.clone(), x: at.0, y: at.1, width, height });
    }
    if chosen.is_none() && group.is_none() && matches!(draft.kind, DraftKind::Group { .. }) {
        let given = Unplaced { width: draft.width, height: draft.height, placed: false };
        board.placed_by_cursor.insert(id.clone(), given);
    }
    board.touched_nodes.insert(id);
    Ok(())
}

/// `patchedNode`: the patch laid over the node, a label refused on a node
/// that is no frame (where it would be dropped), and a text node's new size
/// judged by a measurer, which is pending here.
fn patched(node: &SpatialNode, patch: &NodePatch) -> Result<SpatialNode, Stop> {
    let mut next = node.clone();
    next.x = patch.x.unwrap_or(next.x);
    next.y = patch.y.unwrap_or(next.y);
    next.width = patch.width.unwrap_or(next.width);
    next.height = patch.height.unwrap_or(next.height);
    if patch.color.is_some() {
        next.color.clone_from(&patch.color);
    }
    if patch.label.is_some() {
        if !is_frame(&next) {
            return Err(format!(
                "a {} node has no label — the patch would have been accepted and silently dropped, so it is refused instead",
                published_kind(node)
            )
            .into());
        }
        next.label.clone_from(&patch.label);
    }
    let resized = patch.width.is_some() || patch.height.is_some();
    if resized && node_text(&next).is_some() {
        return Err(MEASURED);
    }
    Ok(next)
}

/// `node.patch`: the patch laid over every node the target names, then each
/// dressed in the stencil the op names, after the patch so a colour it names
/// still wins.
pub(super) fn patch(
    board: &mut Board,
    vocabulary: &Vocabulary,
    target: &Target,
    patch: &NodePatch,
    stencil: Option<&str>,
) -> Step {
    let ids = board.node_targets(target)?;
    if let Some(id) = ids.iter().find(|id| board.node_locked(id)) {
        return Err(locked_detail("node", id).into());
    }
    let patching = board.patched + ids.len();
    if patching > CANVAS_MAX_NODES {
        return Err(format!(
            "a batch patches at most 2000 nodes between its node.patch ops, and this op would take it to {patching}; put the fields in one op, or patch the rest in another call"
        )
        .into());
    }
    board.patched = patching;
    for id in &ids {
        let Some(held) = board.nodes.iter().position(|node| node.id == *id) else { continue };
        let next = patched(&board.nodes[held], patch)?;
        board.nodes[held] = next;
        board.touched_nodes.insert(id.clone());
    }
    let Some(stencil) = stencil else { return Ok(()) };
    for node in &mut board.nodes {
        if ids.contains(&node.id) {
            let held = std::mem::take(node);
            *node = vocabulary.dress(held, Some(stencil), patch.color.as_ref())?;
        }
    }
    Ok(())
}

/// `node.splice`: lines `[start, end]` of a text node's body replaced, the
/// range refused rather than clamped, and only growth past the text limit
/// refused, so a node written before the limit stays editable toward it.
pub(super) fn splice(board: &mut Board, id: &str, lines: (f64, f64), replacement: &str) -> Step {
    let Some(at) = board.nodes.iter().position(|node| node.id == id) else {
        return Err(format!("node \"{id}\" is not on the canvas").into());
    };
    if board.node_locked(id) {
        return Err(locked_detail("node", id).into());
    }
    let node = &board.nodes[at];
    let Some(text) = node_text(node) else {
        return Err(format!(
            "a {} node holds no text to splice; only a text node does",
            published_kind(node)
        )
        .into());
    };
    let body: Vec<&str> = text.split('\n').collect();
    let (start, end) = (offset(lines.0), offset(lines.1));
    if start >= body.len() || end >= body.len() {
        return Err(format!(
            "range [{start}, {end}] is out of bounds for a {}-line body",
            body.len()
        )
        .into());
    }
    let mut kept: Vec<&str> = body[..start].to_vec();
    kept.extend(replacement.split('\n'));
    kept.extend(&body[end + 1..]);
    let spliced = kept.join("\n");
    let units = |text: &str| text.encode_utf16().count();
    if units(&spliced) > units(text) && units(&spliced) > NODE_TEXT_MAX_CHARS {
        return Err("node text is longer than the 8192-character limit for one node; split it across nodes, or put it in a markdown document and embed that".to_owned().into());
    }
    let mut next = node.clone();
    if let Some(resource) = next.resource.as_mut() {
        TEXT_MIME.clone_into(&mut resource.mime_type);
        resource.content = Some(spliced);
    }
    board.nodes[at] = next;
    board.touched_nodes.insert(id.to_owned());
    Ok(())
}

/// `node.remove`: the nodes, the locks that named them, and every edge and
/// line with an end on one of them; a locked edge that would go refuses it.
pub(super) fn remove(board: &mut Board, target: &Target) -> Step {
    let ids = board.node_targets(target)?;
    if let Some(id) = ids.iter().find(|id| board.node_locked(id)) {
        return Err(locked_detail("node", id).into());
    }
    let on = |node: &str| ids.iter().any(|id| id == node);
    for edge in &board.edges {
        let end = [&edge.from.node, &edge.to.node].into_iter().find(|end| on(end));
        if let Some(end) = end.filter(|_| board.edge_locked(&edge.id)) {
            return Err(format!(
                "edge \"{}\" is locked and would be deleted with node \"{end}\"; unlock it with an edge.lock op first",
                edge.id
            )
            .into());
        }
    }
    let (edges, kept): (Vec<_>, Vec<_>) =
        board.edges.drain(..).partition(|edge| on(&edge.from.node) || on(&edge.to.node));
    board.edges = kept;
    board.touched_edges.extend(edges.into_iter().map(|edge| edge.id));
    let ink_on = |end: &whiteboard_model::spatial::LineEnd| super::line_node(end).is_some_and(on);
    let (lines, kept): (Vec<_>, Vec<_>) =
        board.lines.drain(..).partition(|line| ink_on(&line.from) || ink_on(&line.to));
    board.lines = kept;
    board.touched_lines.extend(lines.into_iter().map(|line| line.id));
    board.nodes.retain(|node| !on(&node.id));
    for id in ids {
        board.node_locks.remove(&id);
        // Cursor placement belongs to the node instance that was placed; a
        // node added later under the same id was not.
        board.placed_by_cursor.remove(&id);
        board.touched_nodes.insert(id);
    }
    Ok(())
}
