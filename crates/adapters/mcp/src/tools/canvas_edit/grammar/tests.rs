//! The grammar admits what the schema admits in the shapes the ported verbs
//! take, and nothing that breaks one member of them.

use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::admits;

/// `base` with `key` set to `value`, or removed when `value` is absent.
fn with(base: &Value, key: &str, value: Option<Value>) -> Value {
    let mut changed = base.clone();
    if let Some(object) = changed.as_object_mut() {
        match value {
            Some(value) => object.insert(key.to_owned(), value),
            None => object.remove(key),
        };
    }
    changed
}

/// `base` with `key` inside `member` set to `value`, or removed.
fn inside(base: &Value, member: &str, key: &str, value: Option<Value>) -> Value {
    let held = with(&base[member], key, value);
    with(base, member, Some(held))
}

fn refuses(cases: &[Value]) {
    for case in cases {
        assert!(!admits(case), "admitted {case}");
    }
}

fn long(units: usize) -> Value {
    Value::String("x".repeat(units))
}

#[test]
fn a_node_draft_is_held_to_its_kind() {
    let file = json!({ "op": "node.add", "node": { "type": "file", "file": "a.md", "subpath": "#s",
        "id": "n", "x": -1.5, "y": 2, "width": 0, "height": 3, "color": "#a0B1c2" },
        "stencil": null, "within": null });
    let group = json!({ "op": "node.add", "node": { "type": "group", "label": "L",
        "background": "b.png", "backgroundStyle": "ratio", "color": "6" }, "within": "g" });
    let text = json!({ "op": "node.add", "node": { "type": "text", "text": "" } });
    for admitted in [&file, &group, &text] {
        assert!(admits(admitted), "{admitted}");
    }
    assert!(admits(&inside(&text, "node", "text", Some(long(8192)))));
    assert!(admits(&inside(&file, "node", "file", Some(long(8192)))));
    assert!(admits(&inside(&file, "node", "id", Some(long(256)))));
    assert!(admits(&inside(&group, "node", "label", Some(long(1024)))));
    refuses(&[
        json!("node.add"),
        json!({ "node": file["node"] }),
        with(&file, "stencil", Some(json!("visual.datastore"))),
        with(&file, "within", Some(json!(""))),
        with(&file, "within", Some(json!(1))),
        with(&file, "extra", Some(json!(1))),
        with(&file, "node", None),
        with(&file, "node", Some(json!("file"))),
        inside(&file, "node", "type", Some(json!("link"))),
        inside(&file, "node", "type", None),
        inside(&file, "node", "id", Some(json!(""))),
        inside(&file, "node", "id", Some(long(257))),
        inside(&file, "node", "x", Some(json!("1"))),
        inside(&file, "node", "y", Some(json!(null))),
        inside(&file, "node", "width", Some(json!(-1))),
        inside(&file, "node", "height", Some(json!(-0.5))),
        inside(&file, "node", "color", Some(json!("7"))),
        inside(&file, "node", "color", Some(json!("#12345"))),
        inside(&file, "node", "color", Some(json!("#12345g"))),
        inside(&file, "node", "color", Some(json!(1))),
        inside(&file, "node", "file", None),
        inside(&file, "node", "file", Some(long(8193))),
        inside(&file, "node", "subpath", Some(json!("s"))),
        inside(&file, "node", "subpath", Some(Value::String(format!("#{}", "x".repeat(8192))))),
        inside(&file, "node", "label", Some(json!("no room"))),
        inside(&group, "node", "label", Some(long(1025))),
        inside(&group, "node", "background", Some(long(8193))),
        inside(&group, "node", "backgroundStyle", Some(json!("tile"))),
        inside(&group, "node", "file", Some(json!("a.md"))),
        inside(&text, "node", "text", None),
        inside(&text, "node", "text", Some(long(8193))),
        inside(&text, "node", "label", Some(json!("x"))),
    ]);
}

#[test]
fn a_target_is_exactly_one_of_an_id_a_group_and_every_node() {
    let lock = json!({ "op": "node.lock", "id": "a", "locked": true });
    let remove = json!({ "op": "edge.remove", "all": true });
    let patch = json!({ "op": "node.patch", "within": "g", "patch": {}, "stencil": null });
    for admitted in [&lock, &remove, &patch, &with(&lock, "op", Some(json!("edge.lock")))] {
        assert!(admits(admitted), "{admitted}");
    }
    assert!(admits(&with(&remove, "op", Some(json!("node.remove")))));
    refuses(&[
        with(&lock, "locked", None),
        with(&lock, "locked", Some(json!("yes"))),
        with(&lock, "within", Some(json!("g"))),
        with(&lock, "id", None),
        with(&lock, "id", Some(json!(""))),
        with(&lock, "extra", Some(json!(1))),
        with(&remove, "all", Some(json!(false))),
        with(&remove, "locked", Some(json!(true))),
        with(&with(&remove, "all", None), "within", Some(json!(""))),
        with(&patch, "stencil", Some(json!("visual.datastore"))),
        with(&patch, "patch", None),
        with(&patch, "extra", Some(json!(1))),
        with(&patch, "within", None),
    ]);
}

#[test]
fn a_node_patch_names_geometry_a_colour_and_a_label_alone() {
    let patch = json!({ "op": "node.patch", "id": "a",
        "patch": { "x": 1, "y": -2.5, "width": 0, "height": 4, "color": "1", "label": "" } });
    assert!(admits(&patch));
    assert!(admits(&inside(&patch, "patch", "label", Some(long(1024)))));
    refuses(&[
        inside(&patch, "patch", "x", Some(json!("1"))),
        inside(&patch, "patch", "y", Some(json!(true))),
        inside(&patch, "patch", "width", Some(json!(-1))),
        inside(&patch, "patch", "height", Some(json!(-1))),
        inside(&patch, "patch", "color", Some(json!("blue"))),
        inside(&patch, "patch", "label", Some(long(1025))),
        inside(&patch, "patch", "text", Some(json!("x"))),
        with(&patch, "patch", Some(json!([]))),
    ]);
}

#[test]
fn a_splice_runs_forwards_over_whole_lines() {
    let splice = json!({ "op": "node.splice", "id": "t", "startLine": 1, "endLine": 1,
        "replacement": "" });
    assert!(admits(&splice));
    assert!(admits(&with(&splice, "replacement", Some(long(8192)))));
    assert!(admits(&with(&splice, "endLine", Some(json!(9_007_199_254_740_991_u64)))));
    refuses(&[
        with(&splice, "startLine", Some(json!(2))),
        with(&splice, "startLine", Some(json!(-1))),
        with(&splice, "startLine", Some(json!(0.5))),
        with(&splice, "endLine", Some(json!(9_007_199_254_740_992_u64))),
        with(&splice, "endLine", Some(json!("1"))),
        with(&splice, "endLine", None),
        with(&splice, "id", Some(json!(""))),
        with(&splice, "replacement", Some(long(8193))),
        with(&splice, "replacement", None),
        with(&splice, "extra", Some(json!(1))),
    ]);
}

#[test]
fn an_edge_names_nodes_at_both_ends() {
    let edge = json!({ "op": "edge.add", "edge": { "id": "e",
        "from": { "node": "a", "side": "left", "end": "none" }, "to": { "node": "b" },
        "color": "2", "label": "l", "bends": [{ "x": 0, "y": 1 }] } });
    let patch = json!({ "op": "edge.patch", "id": "e", "patch": { "to": { "node": "c" } } });
    assert!(admits(&edge));
    assert!(admits(&patch));
    assert!(admits(&inside(
        &edge,
        "edge",
        "bends",
        Some(json!(vec![json!({"x": 1, "y": 1}); 64]))
    )));
    let end = |value: Value| inside(&edge, "edge", "from", Some(value));
    refuses(&[
        inside(&edge, "edge", "to", None),
        inside(&edge, "edge", "id", Some(long(257))),
        inside(&edge, "edge", "facets", Some(json!({}))),
        inside(&edge, "edge", "color", Some(json!("8"))),
        inside(&edge, "edge", "label", Some(long(1025))),
        inside(&edge, "edge", "bends", Some(json!([]))),
        inside(&edge, "edge", "bends", Some(json!(vec![json!({"x": 1, "y": 1}); 65]))),
        inside(&edge, "edge", "bends", Some(json!([{ "x": 1 }]))),
        inside(&edge, "edge", "bends", Some(json!([{ "x": 1, "y": 1, "z": 1 }]))),
        inside(&edge, "edge", "bends", Some(json!([{ "x": 1, "y": "1" }]))),
        inside(&edge, "edge", "bends", Some(json!([1]))),
        end(json!({ "node": "" })),
        end(json!({ "side": "top" })),
        end(json!({ "node": "a", "side": "middle" })),
        end(json!({ "node": "a", "end": "dot" })),
        end(json!({ "node": "a", "kind": "node" })),
        end(json!("a")),
        with(&edge, "edge", None),
        with(&edge, "id", Some(json!("e"))),
        with(&patch, "id", None),
        with(&patch, "patch", None),
        inside(&patch, "patch", "id", Some(json!("e"))),
        inside(&patch, "patch", "to", Some(json!({ "node": "c", "x": 1 }))),
        with(&patch, "extra", Some(json!(1))),
    ]);
}

#[test]
fn a_line_ends_on_a_node_or_at_a_point() {
    let line = json!({ "op": "line.add", "line": {
        "from": { "kind": "node", "node": "a", "side": "top", "end": "arrow" },
        "to": { "kind": "point", "point": { "x": 1, "y": 2 }, "end": "none" } } });
    let patch = json!({ "op": "line.patch", "id": "l", "patch": { "label": "" } });
    let remove = json!({ "op": "line.remove", "id": "l" });
    for admitted in [&line, &patch, &remove] {
        assert!(admits(admitted), "{admitted}");
    }
    let end = |value: Value| inside(&line, "line", "to", Some(value));
    refuses(&[
        end(json!({ "kind": "point" })),
        end(json!({ "kind": "point", "point": { "x": 1, "y": 2 }, "node": "a" })),
        end(json!({ "kind": "point", "point": { "x": 1, "y": 2 }, "end": "dot" })),
        end(json!({ "kind": "node" })),
        end(json!({ "kind": "node", "node": "a", "side": "up" })),
        end(json!({ "kind": "node", "node": "a", "point": { "x": 1, "y": 2 } })),
        end(json!({ "kind": "edge", "node": "a" })),
        end(json!({ "node": "a" })),
        end(json!("a")),
        with(&line, "line", Some(json!([]))),
        with(&patch, "id", Some(json!(""))),
        with(&remove, "id", None),
        with(&remove, "extra", Some(json!(1))),
    ]);
}

#[test]
fn a_tidy_and_a_region_name_their_nodes() {
    let tidy = json!({ "op": "tidy", "scope": ["a"] });
    let region = json!({ "op": "region.set", "within": "g", "nodes": [], "edges": ["e"] });
    for admitted in
        [&tidy, &region, &json!({ "op": "tidy", "within": "g" }), &json!({ "op": "tidy" })]
    {
        assert!(admits(admitted), "{admitted}");
    }
    assert!(admits(&with(&tidy, "scope", Some(json!(vec!["a"; 2000])))));
    refuses(&[
        with(&tidy, "within", Some(json!("g"))),
        with(&tidy, "scope", Some(json!([]))),
        with(&tidy, "scope", Some(json!(vec!["a"; 2001]))),
        with(&tidy, "scope", Some(json!([""]))),
        with(&tidy, "scope", Some(json!("a"))),
        json!({ "op": "tidy", "within": "" }),
        with(&tidy, "extra", Some(json!(1))),
        with(&region, "within", None),
        with(&region, "nodes", None),
        with(&region, "nodes", Some(json!(vec!["a"; 2001]))),
        with(&region, "edges", Some(json!([1]))),
        with(&region, "extra", Some(json!(1))),
        json!({ "op": "comment.add" }),
        json!({ "op": 1 }),
    ]);
}
