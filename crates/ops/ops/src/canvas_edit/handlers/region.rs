//! `region.set`: a group's membership restated. What was inside and is not
//! listed goes, with the edges it strands; what is listed and elsewhere is
//! placed inside; and when `edges` is given, an edge between members that it
//! leaves out goes too. Everything it refuses is refused before anything
//! moves, since it deletes by omission.

use std::collections::BTreeSet;

use whiteboard_model::spatial::{CanvasEdge, SpatialNode};

use super::super::Placed;
use super::super::board::{Board, enclosed_by, rect_of};
use super::super::placement::overlaps;
use super::groups::{place_around, place_inside};
use super::{Step, Stop};

/// What one `region.set` names: the group, the members in the order given
/// (a repeat kept), and the edges to keep when it lists them.
pub(super) struct Region<'a> {
    pub(super) within: &'a str,
    pub(super) nodes: &'a [String],
    pub(super) edges: Option<&'a [String]>,
}

/// Each id once, in the order it first appears.
fn distinct(ids: &[String]) -> Vec<&str> {
    let mut seen = BTreeSet::new();
    ids.iter().map(String::as_str).filter(|id| seen.insert(*id)).collect()
}

/// `refuseRegionMembers`: the group listed as its own member, a member that
/// is not on the canvas, a locked node the op would drop or move.
fn refuse_members(board: &Board, group: &str, members: &[&str], in_scope: &[SpatialNode]) -> Step {
    if members.contains(&group) {
        return Err(format!("\"{group}\" is the group itself, not one of its members").into());
    }
    if let Some(id) = members.iter().find(|id| board.node_at(id).is_none()) {
        return Err(format!(
            "node \"{id}\" is not on the canvas; region.set names members that exist — create it with node.add and within \"{group}\""
        )
        .into());
    }
    if let Some(node) = in_scope.iter().find(|node| board.node_locked(&node.id)) {
        return Err(format!("node \"{}\" inside the region is locked", node.id).into());
    }
    let elsewhere = |id: &&&str| in_scope.iter().all(|node| node.id != **id);
    if let Some(id) = members.iter().filter(elsewhere).find(|id| board.node_locked(id)) {
        return Err(format!(
            "node \"{id}\" is locked; unlock it before moving it into \"{group}\""
        )
        .into());
    }
    Ok(())
}

/// `leavingEdges`: the edges a membership change removes, each with the
/// consequence that removes it, in canvas order.
fn leaving(
    edges: &[CanvasEdge],
    members: &[&str],
    keep: Option<&[&str]>,
    dropped: &[String],
) -> Vec<(String, String)> {
    let member = |end: &str| members.contains(&end);
    let mut out = Vec::new();
    for edge in edges {
        let ends = [edge.from.node.as_str(), edge.to.node.as_str()];
        if let Some(gone) = ends.into_iter().find(|end| dropped.iter().any(|id| id == end)) {
            out.push((
                edge.id.clone(),
                format!("would be stranded when region.set drops node \"{gone}\""),
            ));
            continue;
        }
        let unlisted = keep.is_some_and(|keep| !keep.contains(&edge.id.as_str()));
        if unlisted && ends.into_iter().all(member) {
            out.push((
                edge.id.clone(),
                "would be deleted by region.set leaving it out of edges".to_owned(),
            ));
        }
    }
    out
}

/// `refuseListedEdges`: a listed edge must exist and have both ends among
/// the members.
fn refuse_listed(board: &Board, members: &[&str], keep: &[&str]) -> Step {
    for id in keep {
        let Some(edge) = board.edge_at(id) else {
            return Err(format!("edge \"{id}\" is not on the canvas").into());
        };
        let ends = [edge.from.node.as_str(), edge.to.node.as_str()];
        if let Some(end) = ends.into_iter().find(|end| !members.contains(end)) {
            return Err(format!(
                "edge \"{id}\" ends at \"{end}\", which is not a member; an edge is in the region only when both ends are"
            )
            .into());
        }
    }
    Ok(())
}

/// `bringMembersIn`: the listed members that are elsewhere, placed inside
/// around those already there; one across the boundary is left where it is.
fn bring_in(
    board: &mut Board,
    group: &SpatialNode,
    listed: &[String],
    in_scope: &[SpatialNode],
) -> Step {
    let arriving: Vec<SpatialNode> = listed
        .iter()
        .filter(|id| in_scope.iter().all(|node| node.id != **id))
        .filter_map(|id| board.node_at(id))
        .filter(|node| !overlaps(&rect_of(node), &rect_of(group)))
        .cloned()
        .collect();
    let sizes: Vec<(f64, f64)> = arriving.iter().map(|node| (node.width, node.height)).collect();
    let placements = place_inside(board, group, &sizes)?;
    for (node, (x, y)) in arriving.into_iter().zip(placements) {
        let placed = Placed { id: node.id.clone(), x, y, width: node.width, height: node.height };
        board.touched_nodes.insert(node.id.clone());
        board.place(placed);
        board.replace(SpatialNode { x, y, ..node });
    }
    Ok(())
}

/// The op: refused up front, then the group put around its members when the
/// batch placed it at the cursor, the omitted members dropped, the others
/// brought in, and the edges settled.
pub(super) fn set(board: &mut Board, region: &Region<'_>) -> Step {
    let mut group = board.group_named(region.within)?.clone();
    let unsettled = board.unsettled(&group.id);
    let in_scope: Vec<SpatialNode> = if unsettled {
        Vec::new()
    } else {
        board.nodes.iter().filter(|node| enclosed_by(&group, node)).cloned().collect()
    };
    let members = distinct(region.nodes);
    refuse_members(board, &group.id, &members, &in_scope)?;
    let dropped: Vec<String> = in_scope
        .iter()
        .filter(|node| !members.contains(&node.id.as_str()))
        .map(|node| node.id.clone())
        .collect();
    let keep = region.edges.map(distinct);
    for (id, consequence) in leaving(&board.edges, &members, keep.as_deref(), &dropped) {
        if board.edge_locked(&id) {
            return Err(Stop::from(format!(
                "edge \"{id}\" is locked and {consequence}; unlock it with an edge.lock op first"
            )));
        }
    }
    if let Some(given) = board.placed_by_cursor.get(&group.id).copied().filter(|_| unsettled) {
        let held: Vec<SpatialNode> =
            members.iter().filter_map(|id| board.node_at(id)).cloned().collect();
        if !held.is_empty() {
            group = place_around(board, &group, &held, given)?;
        }
    }
    for id in &dropped {
        board.touched_nodes.insert(id.clone());
        board.node_locks.remove(id);
        board.placed_by_cursor.remove(id);
    }
    board.nodes.retain(|node| !dropped.contains(&node.id));
    bring_in(board, &group, region.nodes, &in_scope)?;
    if let Some(keep) = keep.as_deref() {
        refuse_listed(board, &members, keep)?;
    }
    let gone = leaving(&board.edges, &members, keep.as_deref(), &dropped);
    board.edges.retain(|edge| gone.iter().all(|(id, _)| *id != edge.id));
    board.touched_edges.extend(gone.into_iter().map(|(id, _)| id));
    Ok(())
}
