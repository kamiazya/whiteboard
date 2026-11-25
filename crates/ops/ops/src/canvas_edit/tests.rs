//! The bounds the recording cannot reach without a board of a canvas's
//! worth per case: each judged at its edge, one either side.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::spatial::{
    CanvasLine, CanvasPoint, LineEnd, LineEndPoint, NodeResource, SpatialCanvas, SpatialNode,
};

use super::board::Board;
use super::handlers::apply;
use super::{CanvasOp, DraftKind, Halt, NodeDraft, NodePatch, Placed, Target};

fn file(id: usize) -> SpatialNode {
    SpatialNode {
        id: format!("f{id}"),
        width: 10.0,
        height: 10.0,
        resource: Some(NodeResource {
            mime_type: "application/octet-stream".to_owned(),
            location: Some("a.md".to_owned()),
            ..NodeResource::default()
        }),
        ..SpatialNode::default()
    }
}

fn text(id: &str, content: &str) -> SpatialNode {
    SpatialNode {
        id: id.to_owned(),
        resource: Some(NodeResource {
            mime_type: "text/markdown".to_owned(),
            content: Some(content.to_owned()),
            ..NodeResource::default()
        }),
        ..SpatialNode::default()
    }
}

fn canvas(nodes: usize) -> SpatialCanvas {
    SpatialCanvas { nodes: (0..nodes).map(file).collect(), ..SpatialCanvas::default() }
}

fn ink(id: usize) -> CanvasLine {
    let point = LineEnd::LineEndPoint(LineEndPoint { point: CanvasPoint::default(), end: None });
    CanvasLine { id: format!("l{id}"), from: point.clone(), to: point, ..CanvasLine::default() }
}

fn refusal(halt: &Halt) -> String {
    match halt {
        Halt::Refused(refusal) => refusal.message(),
        Halt::Pending(pending) => format!("pending {pending:?}"),
    }
}

fn group_draft() -> NodeDraft {
    NodeDraft {
        id: None,
        kind: DraftKind::Group { label: None, background: None, style: None },
        x: Some(0.0),
        y: Some(0.0),
        width: None,
        height: None,
        color: None,
    }
}

#[test]
fn a_batch_patches_up_to_a_canvas_of_nodes_and_no_more() {
    let loaded = canvas(2000);
    let mut board = Board::new(&loaded, &[], &[]);
    let every = CanvasOp::NodePatch { target: Target::All, patch: NodePatch::default() };
    assert_eq!(apply(&mut board, &every, 0), Ok(()));
    let one = CanvasOp::NodePatch { target: Target::Id("f0".into()), patch: NodePatch::default() };
    let refused = apply(&mut board, &one, 1).expect_err("one node past the bound");
    assert!(refusal(&refused).contains("would take it to 2001;"), "{}", refusal(&refused));
}

#[test]
fn the_node_ceiling_refuses_growth_past_it_and_only_growth() {
    for (loaded, refused) in [(1999, false), (2000, true), (2001, true)] {
        let loaded = canvas(loaded);
        let mut board = Board::new(&loaded, &[], &[]);
        let add = CanvasOp::NodeAdd { node: group_draft(), within: None };
        assert_eq!(apply(&mut board, &add, 0), Ok(()));
        let grown = board.refuse_growth(&loaded, 0, "node.add");
        assert_eq!(grown.is_err(), refused, "{} nodes loaded", loaded.nodes.len());
    }
    let loaded = canvas(2001);
    let board = Board::new(&loaded, &[], &[]);
    assert_eq!(board.refuse_growth(&loaded, 0, "node.lock"), Ok(()));
}

#[test]
fn the_edge_and_line_ceiling_counts_both_against_the_board_as_loaded() {
    for (edges, lines, refused) in [(1000, 999, false), (1000, 1000, true)] {
        let loaded = SpatialCanvas {
            edges: vec![whiteboard_model::spatial::CanvasEdge::default(); edges],
            lines: Some((0..lines).map(ink).collect()),
            ..SpatialCanvas::default()
        };
        let mut board = Board::new(&loaded, &[], &[]);
        board.lines.push(ink(lines));
        let grown = board.refuse_growth(&loaded, 0, "line.add");
        assert_eq!(grown.is_err(), refused, "{edges} edges and {lines} lines loaded");
    }
    let past = SpatialCanvas {
        edges: vec![whiteboard_model::spatial::CanvasEdge::default(); 1001],
        lines: Some((0..1000).map(ink).collect()),
        ..SpatialCanvas::default()
    };
    let board = Board::new(&past, &[], &[]);
    assert_eq!(board.refuse_growth(&past, 0, "edge.lock"), Ok(()), "a board no larger");
}

#[test]
fn a_splice_may_grow_a_text_to_its_limit_and_shrink_one_past_it() {
    let splice = |id: &str, replacement: String| CanvasOp::NodeSplice {
        id: id.to_owned(),
        start_line: 0.0,
        end_line: 0.0,
        replacement,
    };
    let loaded = SpatialCanvas {
        nodes: vec![text("short", "a"), text("long", &"x".repeat(9000))],
        ..SpatialCanvas::default()
    };
    let mut board = Board::new(&loaded, &[], &[]);
    assert_eq!(apply(&mut board, &splice("short", "y".repeat(8192)), 0), Ok(()));
    let past = apply(&mut board, &splice("short", "y".repeat(8193)), 1).expect_err("past");
    assert!(refusal(&past).contains("8192-character limit"), "{}", refusal(&past));
    assert_eq!(apply(&mut board, &splice("long", "z".repeat(8500)), 2), Ok(()));
    assert_eq!(apply(&mut board, &splice("long", "y".repeat(8500)), 2), Ok(()), "no longer");
    let longer = apply(&mut board, &splice("long", "z".repeat(8501)), 3).expect_err("grows");
    assert!(refusal(&longer).contains("8192-character limit"), "{}", refusal(&longer));
}

#[test]
fn an_unplaced_file_on_an_empty_board_takes_the_default_box_at_the_origin() {
    let loaded = SpatialCanvas::default();
    let mut board = Board::new(&loaded, &[], &[]);
    let draft = NodeDraft {
        kind: DraftKind::File { file: "a.md".into(), subpath: None },
        x: None,
        y: Some(5.0),
        ..group_draft()
    };
    assert_eq!(apply(&mut board, &CanvasOp::NodeAdd { node: draft, within: None }, 0), Ok(()));
    let placed = Placed { id: "n1".into(), x: 0.0, y: 0.0, width: 260.0, height: 120.0 };
    assert_eq!(board.geometry(), vec![placed]);
}
