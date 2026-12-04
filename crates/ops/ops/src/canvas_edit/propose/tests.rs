//! The diff's judgements the recording cannot reach without a board shaped
//! for each: a difference no change carries, `Object.is` on a zero, a field
//! the batch took away, and the order the changes are stored in.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::Value;
use whiteboard_model::spatial::{CanvasEdge, EdgeEnd, NodeResource, SpatialCanvas, SpatialNode};

use super::{changes, same};
use crate::content::field;

fn frame(id: &str) -> SpatialNode {
    SpatialNode { id: id.to_owned(), width: 10.0, height: 10.0, ..SpatialNode::default() }
}

fn board(nodes: Vec<SpatialNode>) -> SpatialCanvas {
    SpatialCanvas { nodes, ..SpatialCanvas::default() }
}

fn ids(changes: &[Value]) -> Vec<String> {
    changes
        .iter()
        .map(|change| match field(change, "id") {
            Some(Value::String(id)) => id.clone(),
            _ => String::new(),
        })
        .collect()
}

#[test]
fn a_zero_is_not_its_negative_but_a_nested_one_is() {
    let zero = Value::Number(0.0);
    assert!(same(Some(&zero), Some(&Value::Number(0.0))));
    assert!(!same(Some(&zero), Some(&Value::Number(-0.0))));
    let nested = |n: f64| Value::Seq(vec![Value::Number(n)]);
    assert!(same(Some(&nested(0.0)), Some(&nested(-0.0))), "JSON writes both as 0");
    assert!(same(None, None));
    assert!(!same(None, Some(&zero)));
}

#[test]
fn a_node_moved_to_negative_zero_is_a_change() {
    let mut moved = frame("a");
    moved.x = -0.0;
    let diffed = changes(&board(vec![frame("a")]), &board(vec![moved])).ok();
    assert_eq!(diffed.as_deref().map(ids), Some(vec!["node:a".to_owned()]));
}

#[test]
fn a_difference_outside_the_patch_is_no_change_a_proposal_carries() {
    let mut tagged = frame("a");
    tagged.tags = Some(vec!["t".to_owned()]);
    assert!(changes(&board(vec![frame("a")]), &board(vec![tagged])).is_err());
    let edge = |label: Option<&str>, tags: Option<Vec<String>>| CanvasEdge {
        id: "e".to_owned(),
        from: EdgeEnd { node: "a".to_owned(), ..EdgeEnd::default() },
        to: EdgeEnd { node: "a".to_owned(), ..EdgeEnd::default() },
        label: label.map(str::to_owned),
        tags,
        ..CanvasEdge::default()
    };
    let on = |edge: CanvasEdge| SpatialCanvas { edges: vec![edge], ..board(vec![frame("a")]) };
    let tagged = on(edge(None, Some(vec!["t".to_owned()])));
    assert!(changes(&on(edge(None, None)), &tagged).is_err(), "an edge's tags are not patched");
    let relabelled = changes(&on(edge(None, None)), &on(edge(Some("x"), None))).ok();
    assert_eq!(relabelled.as_deref().map(ids), Some(vec!["edge:e".to_owned()]));
}

#[test]
fn a_field_taken_away_is_patched_to_nothing_and_assumed_as_it_was() {
    let shown = |content: &str| SpatialNode {
        resource: Some(NodeResource {
            mime_type: "text/markdown".to_owned(),
            content: Some(content.to_owned()),
            ..NodeResource::default()
        }),
        ..frame("t")
    };
    let mut plain = shown("x");
    plain.resource = Some(NodeResource {
        mime_type: "application/octet-stream".to_owned(),
        location: Some("x.md".to_owned()),
        ..NodeResource::default()
    });
    let diffed = changes(&board(vec![shown("x")]), &board(vec![plain])).ok().unwrap_or_default();
    let change = diffed.first().cloned().unwrap_or(Value::Null);
    let patch = field(&change, "patch").cloned();
    let file = Value::Map(vec![("file".to_owned(), Value::String("x.md".to_owned()))]);
    assert_eq!(patch, Some(file), "the text gone says nothing in the patch");
    let assumed = field(&change, "assumed").cloned();
    let text = Value::Map(vec![("text".to_owned(), Value::String("x".to_owned()))]);
    assert_eq!(assumed, Some(text));
}

#[test]
fn changes_are_ordered_by_id_in_code_units() {
    let before = board(vec![frame("\u{ff21}"), frame("b")]);
    let after = board(vec![frame("a"), frame("\u{10000}")]);
    let diffed = changes(&before, &after).ok().unwrap_or_default();
    let want = ["node:a", "node:b", "node:\u{10000}", "node:\u{ff21}"];
    assert_eq!(ids(&diffed), want.map(str::to_owned).to_vec());
}
