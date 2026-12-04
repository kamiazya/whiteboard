//! The grammar admits what the schema admits in the shapes the ported verbs
//! take, and nothing that breaks one member of them.

use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::{Verdict, admits, judge};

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
        with(&file, "stencil", Some(json!("visual"))),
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
        with(&patch, "stencil", Some(json!("Visual.datastore"))),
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
        inside(&edge, "edge", "facets", Some(json!({ "a.b/v1": 1, "c.d/v1": 2 }))),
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

#[test]
fn a_stencil_is_a_namespaced_id_or_null() {
    let patch = json!({ "op": "node.patch", "id": "a", "patch": {} });
    for id in ["a.b", "a1-.b-2", "visual.datastore"] {
        assert!(admits(&with(&patch, "stencil", Some(json!(id)))), "{id}");
    }
    assert!(admits(&with(&patch, "stencil", Some(Value::Null))));
    refuses(&[with(&patch, "stencil", Some(json!(1)))]);
    let add = json!({ "op": "node.add", "node": { "type": "group" }, "stencil": "visual.d-2" });
    assert!(admits(&add));
    let refused: Vec<Value> =
        ["", "a", "a.", ".b", "1a.b", "a.1b", "a.b.c", "aB.c", "a.b_c", "a.b c"]
            .iter()
            .map(|id| with(&patch, "stencil", Some(json!(id))))
            .collect();
    refuses(&refused);
}

#[test]
fn a_facets_bucket_holds_one_narrow_facet_at_most() {
    let node = json!({ "op": "node.add", "node": { "type": "group" } });
    let bucket = |value: Value| inside(&node, "node", "facets", Some(value));
    for admitted in [
        json!({}),
        json!({ "a.b/v1": null }),
        json!({ "a.b/v1": { "k": [{ "x": 1 }, 2] } }),
        json!({ "visual.shape/v0": { "kind": "oval" } }),
    ] {
        assert!(admits(&bucket(admitted.clone())), "{admitted}");
    }
    refuses(&[
        bucket(json!([])),
        bucket(json!(null)),
        bucket(json!({ "a.b/v1": 1, "c.d/v1": 2 })),
        bucket(json!({ "a.b": 1 })),
        bucket(json!({ "a.b/v1": { "x": 1, "y": 2 } })),
        bucket(json!({ "a.b/v1": [{ "x": 1, "y": 2 }] })),
        bucket(json!({ "a.b/v1": { "__proto__": 1 } })),
        bucket(json!({ "a.b/v1": { "k": { "__proto__": 1 } } })),
    ]);
    let line = json!({ "op": "line.patch", "id": "l", "patch": { "facets": { "a.b/v1": 1 } } });
    assert!(admits(&line));
    refuses(&[inside(&line, "patch", "facets", Some(json!(1)))]);
}

#[test]
fn a_link_is_judged_by_its_url() {
    let link = |url: Value| json!({ "op": "node.add", "node": { "type": "link", "url": url } });
    let at = |url: &str| judge("ops.3", &link(json!(url)));
    for url in ["https://example.com/b", "mailto:a@example.com", "a:b c"] {
        assert_eq!(at(url), Verdict::Admitted, "{url}");
    }
    let invalid = Verdict::Refused("ops.3.node.url: Invalid URL".to_owned());
    for url in ["example.com/b", "https://", "http://a b/", "https://x%n--a/", "https://a%zz/"] {
        assert_eq!(at(url), invalid, "{url}");
    }
    let past = format!("https://a/{}", "x".repeat(8192 - 10));
    assert_eq!(at(&past[..8192]), Verdict::Admitted);
    for unjudged in [
        " https://a",
        "https://a ",
        "https://a\tb",
        "https://\u{e9}",
        "https://xn--a",
        "http://XN--a",
        "https://%78%6e--a/",
        "https://x%6E--a",
        "https://%58N--a",
    ] {
        assert_eq!(at(unjudged), Verdict::Unjudged, "{unjudged:?}");
    }
    assert_eq!(at(&format!("{past}x")), Verdict::Unjudged);
    assert_eq!(judge("", &link(json!(1))), Verdict::Unjudged);
    let node = |more: Value| {
        let mut held = link(json!("https://a"));
        if let Some(node) = held["node"].as_object_mut() {
            node.extend(more.as_object().cloned().unwrap_or_default());
        }
        judge("", &held)
    };
    assert_eq!(node(json!({ "x": 1, "color": "2", "facets": {} })), Verdict::Admitted);
    assert_eq!(node(json!({ "file": "a.md" })), Verdict::Unjudged);
    assert_eq!(node(json!({ "width": -1 })), Verdict::Unjudged);
    let beside = |key: &str, value: Value| {
        let mut held = link(json!("nope"));
        held[key] = value;
        judge("", &held)
    };
    assert_eq!(beside("stencil", json!(1)), Verdict::Unjudged);
    assert_eq!(beside("within", json!("")), Verdict::Unjudged);
    assert_eq!(beside("extra", json!(1)), Verdict::Unjudged);
}

#[test]
fn an_item_is_refused_in_the_sdk_s_words() {
    let verbs = "'node.add' | 'node.patch' | 'node.splice' | 'node.remove' | 'edge.add' | 'edge.patch' | 'edge.remove' | 'line.add' | 'line.patch' | 'line.remove' | 'node.lock' | 'edge.lock' | 'tidy' | 'region.set'";
    let discriminator =
        Verdict::Refused(format!("ops.1.op: Invalid discriminator value. Expected {verbs}"));
    for op in
        [json!({ "op": "node.frob" }), json!({}), json!({ "op": 1 }), json!({ "op": "comment" })]
    {
        assert_eq!(judge("ops.1", &op), discriminator, "{op}");
    }
    let retired = "ops.1.op: \"comment.x\" is not a wb_canvas_edit op: comments are threads, written with wb_thread_edit (thread.add, message.add, thread.resolve).";
    assert_eq!(judge("ops.1", &json!({ "op": "comment.x" })), Verdict::Refused(retired.to_owned()));
    assert_eq!(
        judge("ops.1", &json!("tidy")),
        Verdict::Refused("ops.1: Invalid input: expected object, received string".to_owned())
    );
    assert_eq!(judge("ops.1", &json!({ "op": "tidy", "x": 1 })), Verdict::Unjudged);
    assert_eq!(
        judge("ops.1", &json!({ "op": "region.set", "within": "g", "nodes": [] })),
        Verdict::Admitted
    );
}

#[test]
fn a_splice_running_backwards_is_refused_by_the_refinement() {
    let splice = json!({ "op": "node.splice", "id": "t", "startLine": 2, "endLine": 1,
        "replacement": "" });
    let backwards = Verdict::Refused("ops.0: startLine must be <= endLine".to_owned());
    assert_eq!(judge("ops.0", &splice), backwards);
    assert_eq!(judge("ops.0", &with(&splice, "endLine", Some(json!(2)))), Verdict::Admitted);
    for broken in [
        with(&splice, "extra", Some(json!(1))),
        with(&splice, "id", None),
        with(&splice, "replacement", Some(json!(1))),
        with(&splice, "startLine", Some(json!(-3))),
    ] {
        assert_eq!(judge("ops.0", &broken), Verdict::Unjudged, "{broken}");
    }
}
