//! The bounds placement in groups is held to that the recording cannot
//! reach without a canvas's worth of nodes: how many a batch may place, and
//! the work it may spend finding room.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::spatial::{SpatialCanvas, SpatialNode};

use super::super::super::board::Board;
use super::super::super::placement::Meter;
use super::super::Stop;
use super::place_inside;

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
