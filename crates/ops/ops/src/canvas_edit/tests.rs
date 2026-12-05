//! The bounds the recording cannot reach without a board of a canvas's
//! worth per case: each judged at its edge, one either side.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::spatial::{
    CanvasLine, CanvasPoint, LineEnd, LineEndPoint, NodeResource, SpatialCanvas, SpatialNode,
};

use super::board::Board;
use super::handlers::apply;
use super::vocabulary::Vocabulary;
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
        facets: None,
    }
}

#[test]
fn a_batch_patches_up_to_a_canvas_of_nodes_and_no_more() {
    let loaded = canvas(2000);
    let mut board = Board::new(&loaded, &[], &[]);
    let every =
        CanvasOp::NodePatch { target: Target::All, patch: NodePatch::default(), stencil: None };
    assert_eq!(apply(&mut board, &Vocabulary::new(), &every, 0), Ok(()));
    let one = CanvasOp::NodePatch {
        target: Target::Id("f0".into()),
        patch: NodePatch::default(),
        stencil: None,
    };
    let refused =
        apply(&mut board, &Vocabulary::new(), &one, 1).expect_err("one node past the bound");
    assert!(refusal(&refused).contains("would take it to 2001;"), "{}", refusal(&refused));
}

#[test]
fn the_node_ceiling_refuses_growth_past_it_and_only_growth() {
    for (loaded, refused) in [(1999, false), (2000, true), (2001, true)] {
        let loaded = canvas(loaded);
        let mut board = Board::new(&loaded, &[], &[]);
        let add = CanvasOp::NodeAdd { node: group_draft(), within: None, stencil: None };
        assert_eq!(apply(&mut board, &Vocabulary::new(), &add, 0), Ok(()));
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
    assert_eq!(
        apply(&mut board, &Vocabulary::new(), &splice("short", "y".repeat(8192)), 0),
        Ok(())
    );
    let past = apply(&mut board, &Vocabulary::new(), &splice("short", "y".repeat(8193)), 1)
        .expect_err("past");
    assert!(refusal(&past).contains("8192-character limit"), "{}", refusal(&past));
    assert_eq!(apply(&mut board, &Vocabulary::new(), &splice("long", "z".repeat(8500)), 2), Ok(()));
    assert_eq!(
        apply(&mut board, &Vocabulary::new(), &splice("long", "y".repeat(8500)), 2),
        Ok(()),
        "no longer"
    );
    let longer = apply(&mut board, &Vocabulary::new(), &splice("long", "z".repeat(8501)), 3)
        .expect_err("grows");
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
    assert_eq!(
        apply(
            &mut board,
            &Vocabulary::new(),
            &CanvasOp::NodeAdd { node: draft, within: None, stencil: None },
            0
        ),
        Ok(())
    );
    let placed = Placed { id: "n1".into(), x: 0.0, y: 0.0, width: 260.0, height: 120.0 };
    assert_eq!(board.geometry(), vec![placed]);
}

#[test]
fn a_bucket_is_wide_when_it_holds_several_facets_or_a_payload_of_several_keys() {
    let bucket = |text: &str| match whiteboard_model::json::parse(text) {
        Ok(whiteboard_model::Value::Map(entries)) => entries,
        _ => Vec::new(),
    };
    assert!(!super::wide(None));
    for narrow in ["{}", r#"{ "a.b/v1": 1 }"#, r#"{ "a.b/v1": { "x": [1, 2] } }"#] {
        assert!(!super::wide(Some(&bucket(narrow))), "{narrow}");
    }
    for wide in [r#"{ "a.b/v1": 1, "c.d/v1": 2 }"#, r#"{ "a.b/v1": { "x": 1, "y": 2 } }"#] {
        assert!(super::wide(Some(&bucket(wide))), "{wide}");
    }
    let wide = Some(bucket(r#"{ "a.b/v1": 1, "c.d/v1": 2 }"#));
    let mut canvas = canvas(1);
    assert!(!super::holds_wide_facets(&canvas));
    canvas.nodes[0].facets.clone_from(&wide);
    assert!(super::holds_wide_facets(&canvas), "a node's");
    canvas.nodes[0].facets = None;
    canvas
        .edges
        .push(whiteboard_model::spatial::CanvasEdge { facets: wide.clone(), ..Default::default() });
    assert!(super::holds_wide_facets(&canvas), "an edge's");
    canvas.edges.clear();
    canvas.lines = Some(vec![CanvasLine { facets: wide, ..ink(0) }]);
    assert!(super::holds_wide_facets(&canvas), "a line's");
}

fn add(draft: NodeDraft, within: Option<&str>) -> CanvasOp {
    CanvasOp::NodeAdd { node: draft, within: within.map(str::to_owned), stencil: None }
}

fn cursor_group(id: &str) -> NodeDraft {
    NodeDraft { id: Some(id.to_owned()), x: None, y: None, ..group_draft() }
}

fn run(board: &mut Board, ops: &[CanvasOp]) -> Result<(), String> {
    let vocabulary = Vocabulary::new();
    ops.iter()
        .enumerate()
        .try_for_each(|(at, op)| apply(board, &vocabulary, op, at))
        .map_err(|halt| refusal(&halt))
}

#[test]
fn a_group_added_again_after_it_was_removed_is_not_cursor_placed() {
    let mut board = Board::new(&SpatialCanvas::default(), &[], &[]);
    let chosen = NodeDraft {
        id: Some("g".to_owned()),
        x: Some(1000.0),
        y: Some(1000.0),
        width: Some(300.0),
        height: Some(300.0),
        ..group_draft()
    };
    let member = NodeDraft {
        id: Some("a".to_owned()),
        kind: DraftKind::File { file: "a.md".into(), subpath: None },
        x: Some(0.0),
        y: Some(0.0),
        width: Some(50.0),
        height: Some(50.0),
        ..group_draft()
    };
    let refused = run(
        &mut board,
        &[
            add(cursor_group("g"), None),
            CanvasOp::NodeRemove(Target::Id("g".into())),
            add(chosen, None),
            add(member, Some("g")),
        ],
    );
    let said = refused.expect_err("a member before the top-left of a group the caller placed");
    assert!(said.contains("would not be inside \"g\""), "{said}");
}

#[test]
fn a_region_that_drops_a_cursor_placed_group_forgets_where_the_cursor_put_it() {
    let group = |id: &str, side: f64| SpatialNode {
        id: id.to_owned(),
        x: 100.0,
        y: 100.0,
        width: side,
        height: side,
        ..SpatialNode::default()
    };
    let outer = SpatialNode { x: 0.0, y: 0.0, ..group("outer", 1000.0) };
    let loaded =
        SpatialCanvas { nodes: vec![outer, group("inner", 50.0)], ..SpatialCanvas::default() };
    let mut board = Board::new(&loaded, &[], &[]);
    board.placed_by_cursor.insert("inner".to_owned(), super::board::Unplaced::default());
    let set = CanvasOp::RegionSet { within: "outer".to_owned(), nodes: Vec::new(), edges: None };
    assert_eq!(run(&mut board, &[set]), Ok(()));
    assert!(board.node_at("inner").is_none(), "the region dropped the group");
    assert!(board.placed_by_cursor.is_empty(), "{:?}", board.placed_by_cursor);
}
