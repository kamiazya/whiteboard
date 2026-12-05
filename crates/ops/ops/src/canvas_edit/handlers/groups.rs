//! What placing nodes in a group does to the group (`CanvasEditSession`'s
//! `growToHold`, `placeInside`, `placeAround`, and `holdChosenPosition`):
//! the packer's slots, the group grown to hold them, and the walls neither
//! may cross.

use whiteboard_det::format::js_number_to_string;
use whiteboard_model::node_content::is_frame;
use whiteboard_model::spatial::SpatialNode;

use super::super::Placed;
use super::super::board::{Board, CANVAS_MAX_NODES, GUTTER, Unplaced, enclosed_by, rect_of};
use super::super::placement::{Rect, outside_detail, overlaps, place_within, unplaceable_within};
use super::{Step, Stop};

fn number(n: f64) -> String {
    js_number_to_string(n)
}

/// The group as the board holds it now.
fn current(board: &Board, group: &SpatialNode) -> SpatialNode {
    board.node_at(&group.id).cloned().unwrap_or_else(|| group.clone())
}

/// The group with a new box, its geometry reported.
fn reshape(board: &mut Board, group: &SpatialNode, to: Rect) -> SpatialNode {
    let next =
        SpatialNode { x: to.x, y: to.y, width: to.width, height: to.height, ..group.clone() };
    board.replace(next.clone());
    board.touched_nodes.insert(next.id.clone());
    let placed =
        Placed { id: next.id.clone(), x: to.x, y: to.y, width: to.width, height: to.height };
    board.place(placed);
    next
}

/// `growToHold`: the group grown right and down until every rect is inside
/// it, `keep` short of the edge, never over a node the old box did not
/// overlap, and never when it is locked.
pub(super) fn grow_to_hold(
    board: &mut Board,
    group: &SpatialNode,
    rects: &[Rect],
    keep: f64,
) -> Step {
    let bounds = current(board, group);
    let (mut width, mut height) = (bounds.width, bounds.height);
    for rect in rects {
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        if right + keep > bounds.x + bounds.width {
            width = width.max(right + GUTTER - bounds.x);
        }
        if bottom + keep > bounds.y + bounds.height {
            height = height.max(bottom + GUTTER - bounds.y);
        }
    }
    if width <= bounds.width && height <= bounds.height {
        return Ok(());
    }
    let (was, grown) = (rect_of(&bounds), Rect { width, height, ..rect_of(&bounds) });
    let wall = board.nodes.iter().find(|node| {
        node.id != bounds.id && !overlaps(&rect_of(node), &was) && overlaps(&rect_of(node), &grown)
    });
    let needs = format!("{}x{}", number(width), number(height));
    if let Some(wall) = wall {
        return Err(format!(
            "\"{}\" would have to grow to {needs} and that reaches \"{}\"; move \"{}\" or place the node elsewhere",
            bounds.id, wall.id, wall.id
        )
        .into());
    }
    if board.node_locked(&bounds.id) {
        return Err(format!(
            "\"{}\" is locked and too small for what goes in it (needs {needs}); unlock it, or keep each node inside it",
            bounds.id
        )
        .into());
    }
    reshape(board, &bounds, grown);
    Ok(())
}

/// `placeInside`: slots for `sizes` inside the group around what it holds,
/// the group grown to hold them; at most a canvas's worth a batch, and no
/// more work than the meter allows.
pub(super) fn place_inside(
    board: &mut Board,
    group: &SpatialNode,
    sizes: &[(f64, f64)],
) -> Result<Vec<(f64, f64)>, Stop> {
    let placing = board.placed_inside + sizes.len();
    if placing > CANVAS_MAX_NODES {
        return Err(format!(
            "a batch places at most 2000 nodes inside groups, and this op would take it to {placing}; move the rest in another call"
        )
        .into());
    }
    board.placed_inside = placing;
    let bounds = current(board, group);
    let area = rect_of(&bounds);
    if let Some(detail) = unplaceable_within(&bounds.id, &area, sizes) {
        return Err(detail.into());
    }
    let occupied: Vec<Rect> =
        board.nodes.iter().filter(|node| enclosed_by(&bounds, node)).map(rect_of).collect();
    let Some(placements) = place_within(&area, sizes, &occupied, &mut board.meter) else {
        return Err(format!(
            "placing inside \"{}\" took more work than a batch may spend finding room in groups; give the node explicit x/y, or place the rest in another call",
            bounds.id
        )
        .into());
    };
    let rects: Vec<Rect> = placements
        .iter()
        .zip(sizes)
        .map(|((x, y), (width, height))| Rect { x: *x, y: *y, width: *width, height: *height })
        .collect();
    grow_to_hold(board, &bounds, &rects, GUTTER)?;
    Ok(placements)
}

/// The box covering `rects`.
fn bounds_of(rects: &[Rect]) -> Option<Rect> {
    if rects.is_empty() {
        return None;
    }
    let (mut left, mut top) = (f64::INFINITY, f64::INFINITY);
    let (mut right, mut bottom) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for rect in rects {
        left = left.min(rect.x);
        top = top.min(rect.y);
        right = right.max(rect.x + rect.width);
        bottom = bottom.max(rect.y + rect.height);
    }
    Some(Rect { x: left, y: top, width: right - left, height: bottom - top })
}

/// A locked group keeps its box, as it does when growth would reach it.
fn refuse_locked_reshape(board: &Board, group: &SpatialNode, to: Rect) -> Step {
    if to != rect_of(group) && board.node_locked(&group.id) {
        return Err(format!(
            "\"{}\" is locked and placing it around its members would reshape it to {}x{}; unlock it, or keep each node inside it",
            group.id,
            number(to.width),
            number(to.height)
        )
        .into());
    }
    Ok(())
}

/// The box `placeAround` puts a group in. A locked box its members already
/// fit inside is kept as it stands: recomputing it from its edges can move a
/// width by a rounding ulp, which is not a reshape.
fn held_box(board: &Board, group: &SpatialNode, around: &[Rect], given: Unplaced) -> Rect {
    let own = rect_of(group);
    if given.placed
        && board.node_locked(&group.id)
        && around.iter().all(|rect| within_box(rect, &own))
    {
        return own;
    }
    let covered = bounds_of(around).unwrap_or(own);
    Rect {
        width: given.width.unwrap_or(0.0).max(covered.width),
        height: given.height.unwrap_or(0.0).max(covered.height),
        ..covered
    }
}

fn within_box(inner: &Rect, outer: &Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// `placeAround`: a group the batch put at the cursor, put around `members`
/// instead: their bounds plus the gutter, joined with the box it already
/// holds when it holds something, never smaller than a size it was given. A
/// bystander in that box is a wall; a frame the box nests inside is not, and
/// neither is another group still at the cursor.
pub(super) fn place_around(
    board: &mut Board,
    group: &SpatialNode,
    members: &[SpatialNode],
    given: Unplaced,
) -> Result<SpatialNode, Stop> {
    let mut around: Vec<Rect> = members
        .iter()
        .map(|node| Rect {
            x: node.x - GUTTER,
            y: node.y - GUTTER,
            width: node.width + 2.0 * GUTTER,
            height: node.height + 2.0 * GUTTER,
        })
        .collect();
    if given.placed {
        around.push(rect_of(group));
    }
    let to = held_box(board, group, &around, given);
    let placed =
        SpatialNode { x: to.x, y: to.y, width: to.width, height: to.height, ..group.clone() };
    let wall = board.nodes.iter().find(|node| {
        node.id != group.id
            && members.iter().all(|member| member.id != node.id)
            && !(given.placed && enclosed_by(group, node))
            && !board.unsettled(&node.id)
            && overlaps(&rect_of(node), &to)
            && !(is_frame(node) && enclosed_by(node, &placed))
    });
    if let Some(wall) = wall {
        return Err(format!(
            "\"{}\" placed around its members would reach \"{}\"; move \"{}\", or give \"{}\" a position and size",
            group.id, wall.id, wall.id, group.id
        )
        .into());
    }
    refuse_locked_reshape(board, group, to)?;
    let placed = reshape(board, group, to);
    board.placed_by_cursor.insert(group.id.clone(), Unplaced { placed: true, ..given });
    Ok(placed)
}

/// `holdChosenPosition`: a node the caller positioned in a group the caller
/// named. A group the cursor placed goes around it; any other grows to hold
/// it, except before its top-left, which growth cannot reach.
pub(super) fn hold_chosen_position(
    board: &mut Board,
    group: &SpatialNode,
    node: &SpatialNode,
) -> Step {
    if let Some(given) = board.placed_by_cursor.get(&group.id).copied() {
        place_around(board, group, std::slice::from_ref(node), given)?;
        return Ok(());
    }
    if node.x < group.x || node.y < group.y {
        let detail = outside_detail(&node.id, (node.x, node.y), (&group.id, group.x, group.y));
        return Err(detail.into());
    }
    grow_to_hold(board, group, &[rect_of(node)], 0.0)
}

#[cfg(test)]
mod tests;
