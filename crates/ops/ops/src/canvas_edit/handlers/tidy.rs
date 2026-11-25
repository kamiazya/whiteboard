//! `tidy`: the board's boxes settled by `whiteboard-canvas-render`'s tidy,
//! once a batch, locked nodes standing as fixed obstacles.

use std::collections::BTreeSet;

use whiteboard_canvas_render::tidy::{TidyNode, TidyOptions, tidy_nodes};
use whiteboard_model::node_content::is_frame;

use super::super::board::Board;
use super::super::{Placed, Target};
use super::Step;

/// The node ids a tidy is scoped to: every node inside a group, or each id
/// named, each refused by name when the board does not hold it.
fn scoped(
    board: &Board,
    scope: Option<&[String]>,
    within: Option<&str>,
) -> Result<Option<BTreeSet<String>>, String> {
    if let Some(group) = within {
        return Ok(Some(
            board.node_targets(&Target::Within(group.to_owned()))?.into_iter().collect(),
        ));
    }
    let Some(scope) = scope else { return Ok(None) };
    let mut ids = BTreeSet::new();
    for id in scope {
        ids.extend(board.node_targets(&Target::Id(id.clone()))?);
    }
    Ok(Some(ids))
}

pub(super) fn tidy(board: &mut Board, scope: Option<&[String]>, within: Option<&str>) -> Step {
    if board.tidied {
        return Err("a batch tidies at most once; name every node to tidy in one scope, or tidy again in another call".to_owned().into());
    }
    board.tidied = true;
    let scope = scoped(board, scope, within)?;
    let boxes: Vec<TidyNode> = board
        .nodes
        .iter()
        .map(|node| TidyNode {
            id: node.id.clone(),
            frame: is_frame(node),
            x: node.x,
            y: node.y,
            width: node.width,
            height: node.height,
        })
        .collect();
    let options = TidyOptions {
        scope,
        locked: board.node_locks.iter().filter(|id| board.node_at(id).is_some()).cloned().collect(),
        edges: Some(
            board
                .edges
                .iter()
                .map(|edge| (Some(edge.from.node.clone()), Some(edge.to.node.clone())))
                .collect(),
        ),
    };
    for moved in tidy_nodes(&boxes, &options) {
        let Some(node) = board.nodes.iter_mut().find(|node| node.id == moved.id) else { continue };
        (node.x, node.y) = (moved.x, moved.y);
        if let Some((width, height)) = moved.size {
            (node.width, node.height) = (width, height);
        }
        let placed = Placed {
            id: node.id.clone(),
            x: node.x,
            y: node.y,
            width: node.width,
            height: node.height,
        };
        board.touched_nodes.insert(placed.id.clone());
        board.place(placed);
    }
    Ok(())
}
