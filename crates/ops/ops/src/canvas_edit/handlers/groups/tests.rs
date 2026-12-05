//! The bounds placement in groups is held to that the recording cannot
//! reach without a canvas's worth of nodes: how many a batch may place, and
//! the work it may spend finding room.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::spatial::{SpatialCanvas, SpatialNode};

use super::super::super::board::Board;
use super::super::super::board::Unplaced;
use super::super::super::placement::Meter;
use super::super::Stop;
use super::{hold_chosen_position, place_around, place_inside};

fn group() -> SpatialNode {
    SpatialNode { id: "g".to_owned(), width: 400.0, height: 300.0, ..SpatialNode::default() }
}

fn board() -> Board {
    Board::new(&SpatialCanvas { nodes: vec![group()], ..SpatialCanvas::default() }, &[], &[])
}

fn refusal(stop: Stop) -> String {
    match stop {
        Stop::Refused(detail) => detail,
        Stop::Pending(pending) => format!("pending {pending:?}"),
    }
}

#[test]
fn a_batch_places_up_to_a_canvas_of_nodes_inside_groups() {
    let mut board = board();
    board.placed_inside = 1999;
    assert!(place_inside(&mut board, &group(), &[(10.0, 10.0)]).is_ok());
    let past = place_inside(&mut board, &group(), &[(10.0, 10.0)]).map_err(refusal);
    let said = "a batch places at most 2000 nodes inside groups, and this op would take it to 2001; move the rest in another call";
    assert_eq!(past, Err(said.to_owned()));
}

#[test]
fn placing_refuses_once_the_batch_has_spent_its_work() {
    let mut board = board();
    board.meter = Meter::new(1);
    assert_eq!(place_inside(&mut board, &group(), &[(10.0, 10.0)]).ok(), Some(vec![(40.0, 40.0)]));
    let spent = place_inside(&mut board, &group(), &[(10.0, 10.0)]).map_err(refusal);
    let said = "placing inside \"g\" took more work than a batch may spend finding room in groups; give the node explicit x/y, or place the rest in another call";
    assert_eq!(spent, Err(said.to_owned()));
}

#[test]
fn a_node_positioned_flush_with_a_groups_far_edges_does_not_grow_it() {
    let at = |x: f64, y: f64| SpatialNode {
        id: "n".to_owned(),
        x,
        y,
        width: 100.0,
        height: 50.0,
        ..SpatialNode::default()
    };
    for (x, y) in [(300.0, 0.0), (0.0, 250.0), (300.0, 250.0)] {
        let mut board = board();
        assert!(hold_chosen_position(&mut board, &group(), &at(x, y)).is_ok());
        assert_eq!(board.node_at("g").map(|g| (g.width, g.height)), Some((400.0, 300.0)));
        assert!(board.touched_nodes.is_empty(), "({x}, {y}) is inside");
    }
    let mut board = board();
    assert!(hold_chosen_position(&mut board, &group(), &at(300.5, 250.5)).is_ok());
    assert_eq!(board.node_at("g").map(|g| (g.width, g.height)), Some((440.5, 340.5)));
}

#[test]
fn a_node_placed_within_a_gutter_of_the_bottom_grows_the_group_to_keep_it() {
    let short = SpatialNode { height: 100.0, ..group() };
    let mut board = Board::new(
        &SpatialCanvas { nodes: vec![short.clone()], ..SpatialCanvas::default() },
        &[],
        &[],
    );
    assert_eq!(place_inside(&mut board, &short, &[(10.0, 30.0)]).ok(), Some(vec![(40.0, 40.0)]));
    assert_eq!(board.node_at("g").map(|g| (g.width, g.height)), Some((400.0, 110.0)));
}

#[test]
fn a_group_at_the_cursor_keeps_a_width_it_was_given_past_its_members() {
    let member = SpatialNode {
        id: "m".to_owned(),
        x: 1000.0,
        width: 100.0,
        height: 50.0,
        ..SpatialNode::default()
    };
    let mut board = board();
    let given = Unplaced { width: Some(1000.0), height: None, placed: false };
    let placed = place_around(&mut board, &group(), &[member], given).ok();
    let box_of = placed.map(|g| (g.x, g.y, g.width, g.height));
    assert_eq!(box_of, Some((960.0, -40.0, 1000.0, 130.0)));
}

#[test]
fn a_frame_the_box_nests_in_is_no_wall_at_the_boxs_own_size() {
    let node = |id: &str, x: f64, y: f64, side: f64| SpatialNode {
        id: id.to_owned(),
        x,
        y,
        width: side,
        height: side,
        ..SpatialNode::default()
    };
    let (frame, member) = (node("f", 0.0, 0.0, 500.0), node("m", 100.0, 100.0, 50.0));
    let member = SpatialNode {
        resource: Some(whiteboard_model::spatial::NodeResource {
            mime_type: "application/octet-stream".to_owned(),
            location: Some("m.md".to_owned()),
            ..Default::default()
        }),
        ..member
    };
    let cursor = node("c", 0.0, 1000.0, 600.0);
    let canvas = SpatialCanvas {
        nodes: vec![frame, member.clone(), cursor.clone()],
        ..SpatialCanvas::default()
    };
    let mut board = Board::new(&canvas, &[], &[]);
    let placed = place_around(&mut board, &cursor, &[member], Unplaced::default()).ok();
    let box_of = placed.map(|g| (g.x, g.y, g.width, g.height));
    assert_eq!(box_of, Some((60.0, 60.0, 130.0, 130.0)));
}

#[test]
fn a_locked_group_at_the_cursor_keeps_its_box_when_a_member_would_reshape_it() {
    let member = SpatialNode {
        id: "m".to_owned(),
        x: 5000.0,
        y: 5000.0,
        width: 50.0,
        height: 50.0,
        ..SpatialNode::default()
    };
    let canvas = SpatialCanvas { nodes: vec![group()], ..SpatialCanvas::default() };
    let mut board = Board::new(&canvas, &["g".to_owned()], &[]);
    let refused =
        place_around(&mut board, &group(), &[member], Unplaced::default()).map_err(refusal);
    let said = "\"g\" is locked and placing it around its members would reshape it to 130x130; unlock it, or keep each node inside it";
    assert_eq!(refused.map(|g| g.id), Err(said.to_owned()));
    assert_eq!(
        board.node_at("g").map(|g| (g.x, g.y, g.width, g.height)),
        Some((0.0, 0.0, 400.0, 300.0))
    );
}

#[test]
fn a_group_still_at_the_cursor_refuses_a_bystander_its_box_already_covered() {
    let node = |id: &str, at: f64, side: f64| SpatialNode {
        id: id.to_owned(),
        x: at,
        y: at,
        width: side,
        height: side,
        resource: Some(whiteboard_model::spatial::NodeResource {
            mime_type: "application/octet-stream".to_owned(),
            location: Some(format!("{id}.md")),
            ..Default::default()
        }),
        ..SpatialNode::default()
    };
    let cursor = SpatialNode { width: 200.0, height: 200.0, ..group() };
    let (member, bystander) = (node("a", 100.0, 50.0), node("b", 80.0, 10.0));
    let canvas = SpatialCanvas {
        nodes: vec![cursor.clone(), member.clone(), bystander],
        ..SpatialCanvas::default()
    };
    let mut board = Board::new(&canvas, &[], &[]);
    let refused =
        place_around(&mut board, &cursor, &[member], Unplaced::default()).map_err(refusal);
    let said = "\"g\" placed around its members would reach \"b\"; move \"b\", or give \"g\" a position and size";
    assert_eq!(refused.map(|g| g.id), Err(said.to_owned()));
}

#[test]
fn a_locked_group_placed_around_its_members_keeps_its_box_for_a_member_that_fits() {
    // 10.1 + 123.45 - 10.1 is 123.45000000000002: a box recomputed from its
    // edges moves by a rounding ulp, which is not a reshape.
    let held = SpatialNode { x: 10.1, y: 0.0, width: 123.45, height: 300.0, ..group() };
    let member = SpatialNode {
        id: "b".to_owned(),
        x: 70.1,
        y: 100.0,
        width: 10.0,
        height: 10.0,
        ..SpatialNode::default()
    };
    let canvas = SpatialCanvas { nodes: vec![held.clone()], ..SpatialCanvas::default() };
    let mut board = Board::new(&canvas, &["g".to_owned()], &[]);
    let placed = place_around(
        &mut board,
        &held,
        &[member],
        Unplaced { placed: true, ..Unplaced::default() },
    )
    .map_err(refusal);
    assert_eq!(placed.map(|g| (g.x, g.y, g.width, g.height)), Ok((10.1, 0.0, 123.45, 300.0)));
}

fn placed_around(
    locked: bool,
    member: (f64, f64, f64, f64),
) -> Result<(f64, f64, f64, f64), String> {
    let held = SpatialNode { x: 10.1, y: 0.0, width: 123.45, height: 300.0, ..group() };
    let (x, y, width, height) = member;
    let member = SpatialNode { id: "b".to_owned(), x, y, width, height, ..SpatialNode::default() };
    let canvas = SpatialCanvas { nodes: vec![held.clone()], ..SpatialCanvas::default() };
    let locks = if locked { vec!["g".to_owned()] } else { Vec::new() };
    let mut board = Board::new(&canvas, &locks, &[]);
    place_around(&mut board, &held, &[member], Unplaced { placed: true, ..Unplaced::default() })
        .map(|g| (g.x, g.y, g.width, g.height))
        .map_err(refusal)
}

#[test]
fn an_unlocked_group_placed_around_its_members_takes_the_box_they_recompute() {
    // The kept box is the lock's alone: an unlocked group answers as the
    // TypeScript does, rounding included.
    assert_eq!(
        placed_around(false, (70.1, 100.0, 10.0, 10.0)),
        Ok((10.1, 0.0, 10.1 + 123.45 - 10.1, 300.0))
    );
}

#[test]
fn a_locked_group_placed_around_its_members_refuses_a_member_past_any_edge() {
    // Each member pokes, gutter included, past exactly one edge of the box
    // (10.1, 0) to (133.55, 300).
    for (edge, member) in [
        ("left", (40.0, 100.0, 10.0, 10.0)),
        ("top", (70.1, 30.0, 10.0, 10.0)),
        ("right", (90.0, 100.0, 10.0, 10.0)),
        ("bottom", (70.1, 255.0, 10.0, 10.0)),
    ] {
        let answer = placed_around(true, member);
        assert!(
            answer.as_ref().is_err_and(|said| said.contains("\"g\" is locked")),
            "a member past the {edge} edge: {answer:?}"
        );
    }
}
