//! What the recording cannot reach of a layout: the request's length against
//! the shim's cap and its depth against the wire's, the core's caps, a scene
//! no digest can name, a fence, and a face the reader cannot read.

use super::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_model::json::parse;

const REGULAR: &[u8] =
    include_bytes!("../../../../../../packages/mcp-server/assets/fonts/Roboto/Roboto-Regular.ttf");

fn value(text: &str) -> Value {
    parse(text).expect("JSON")
}

/// A board of one node holding `content` under a kind nothing draws, so its
/// layout costs nothing however long the content is.
fn holding(content: &str) -> Value {
    Value::Map(vec![
        (
            "nodes".to_owned(),
            Value::Seq(vec![Value::Map(vec![
                ("id".to_owned(), Value::String("n".to_owned())),
                ("x".to_owned(), Value::Number(0.0)),
                ("y".to_owned(), Value::Number(0.0)),
                ("width".to_owned(), Value::Number(10.0)),
                ("height".to_owned(), Value::Number(10.0)),
                (
                    "resource".to_owned(),
                    Value::Map(vec![
                        ("mimeType".to_owned(), Value::String("application/x-new".to_owned())),
                        ("content".to_owned(), Value::String(content.to_owned())),
                    ]),
                ),
            ])]),
        ),
        ("edges".to_owned(), Value::Seq(Vec::new())),
    ])
}

/// A board whose wire is exactly `units` long.
fn of_length(units: usize) -> Value {
    let base = wire_units(&holding(""), 1).expect("a wire");
    holding(&"a".repeat(units - base))
}

/// A text node of `text` at `width` by `height`.
fn text_board(text: &str, width: u32, height: u32) -> Value {
    value(&format!(
        r#"{{"nodes":[{{"id":"n","x":0,"y":0,"width":{width},"height":{height},"resource":{{"mimeType":"text/markdown","content":{text:?}}}}}],"edges":[]}}"#
    ))
}

/// What a refused layout answers: nothing derived, and `partial`.
fn nothing() -> SnapshotLayout {
    SnapshotLayout {
        overflowing: Vec::new(),
        overlaps: Vec::new(),
        containment: Vec::new(),
        clusters: Vec::new(),
        free_regions: Vec::new(),
        partial: true,
    }
}

fn laid(canvas: &Value) -> Result<SnapshotLayout, SnapshotPending> {
    digest(&[], canvas)
}

#[test]
fn the_wire_is_as_long_as_json_stringify_writes_it() {
    let text = Value::String("q\"\\\u{8}\t\n\u{c}\r\u{1}\u{1f} é😀".to_owned());
    let numbers = [1.0, -3.0, 1.5, -0.0, 9_007_199_254_740_991.0, 9_007_199_254_740_992.0, 0.0];
    let mut items = vec![Value::Null, Value::Bool(true), Value::Bool(false), text];
    items.extend(numbers.map(Value::Number));
    items.push(Value::Map(Vec::new()));
    items.push(Value::BigInt("12".to_owned()));
    let held = Value::Map(vec![("k\n".to_owned(), Value::Seq(items))]);
    let written = concat!(
        r#"["m","k\n",["s",null,true,false,"q\"\\\b\t\n\f\r\u0001\u001f é😀","#,
        r#"1,-3,["f","3ff8000000000000"],["f","8000000000000000"],9007199254740991,"#,
        r#"["f","4340000000000000"],0,["m"],["b","12"]]]"#
    );
    assert_eq!(wire_units(&held, 1), Some(written.encode_utf16().count()));
    assert_eq!(wire_units(&Value::Seq(Vec::new()), 1), Some(r#"["s"]"#.len()));
}

#[test]
fn a_collection_past_the_wires_depth_is_pending() {
    let nested =
        |levels: usize, inner: Value| (0..levels).fold(inner, |inner, _| Value::Seq(vec![inner]));
    // The canvas sits at depth 1, so 99 levels inside it reach depth 100.
    assert!(wire_units(&nested(99, Value::Seq(Vec::new())), 1).is_some());
    assert!(wire_units(&nested(100, Value::Seq(Vec::new())), 1).is_none());
    assert!(wire_units(&nested(100, Value::Number(1.0)), 1).is_some(), "a leaf is not nested");
    let mapped = |levels: usize| {
        (0..levels).fold(Value::Null, |inner, _| Value::Map(vec![("k".to_owned(), inner)]))
    };
    assert!(wire_units(&mapped(100), 1).is_some());
    assert!(wire_units(&mapped(101), 1).is_none());
    let mut board = holding("");
    if let Value::Map(members) = &mut board {
        members.push(("facets".to_owned(), nested(100, Value::Map(Vec::new()))));
    }
    assert_eq!(laid(&board), Err(SnapshotPending::LayoutRequest));
}

#[test]
fn a_request_within_reach_of_the_cap_is_pending_and_one_past_it_is_refused() {
    // The shim's cap is 8 MiB of UTF-16 units; the last 64 KiB are left pending.
    let at = 8_388_608 - 65_536;
    assert_eq!(laid(&of_length(at)), Ok(nothing()), "past the bodies' cap");
    assert_eq!(laid(&of_length(at + 1)), Err(SnapshotPending::LayoutRequest));
    assert_eq!(laid(&of_length(8_388_608)), Err(SnapshotPending::LayoutRequest));
    assert_eq!(laid(&of_length(8_388_609)), Ok(nothing()));
}

#[test]
fn a_board_past_the_cores_caps_derives_nothing() {
    // The core's caps: 3 MiB of bodies, 4,096 elements.
    let bodies = laid(&holding(&"a".repeat(3_145_728))).expect("a layout");
    assert!(!bodies.partial, "the bodies' cap itself is laid out");
    assert_eq!(laid(&holding(&"a".repeat(3_145_729))), Ok(nothing()));
    let board = |lines: usize| {
        let line = r#"{"id":"l","from":{"kind":"point","point":{"x":0,"y":0}},"to":{"kind":"point","point":{"x":1,"y":1}}}"#;
        value(&format!(
            r#"{{"nodes":[{{"id":"a","x":0,"y":0,"width":9,"height":9}},{{"id":"b","x":50,"y":0,"width":9,"height":9}}],"edges":[{{"id":"e","from":{{"node":"a"}},"to":{{"node":"b"}}}}],"lines":[{}]}}"#,
            vec![line; lines].join(",")
        ))
    };
    assert!(!laid(&board(4093)).expect("a layout").partial, "at the cap");
    assert_eq!(laid(&board(4094)), Ok(nothing()));
}

#[test]
fn a_scene_no_digest_can_name_derives_nothing() {
    let at = |x: f64, y: f64| {
        let mut board = holding("");
        if let Value::Map(members) = &mut board
            && let Some((_, Value::Seq(nodes))) = members.first_mut()
            && let Some(Value::Map(node)) = nodes.first_mut()
        {
            node[1].1 = Value::Number(x);
            node[2].1 = Value::Number(y);
        }
        laid(&board)
    };
    assert_eq!(at(f64::INFINITY, 0.0), Ok(nothing()), "a grid no width sizes");
    assert_eq!(at(f64::INFINITY, f64::INFINITY), Ok(nothing()), "a box past every number");
    assert!(!at(0.0, 0.0).expect("a layout").partial);
}

#[test]
fn a_fence_the_highlighter_colours_is_pending() {
    assert_eq!(laid(&text_board("```js\nlet a = 1\n```", 260, 120)), Err(SnapshotPending::Fences));
    let plain = laid(&text_board("```\nlet a = 1\n```", 260, 120)).expect("a layout");
    assert_eq!(plain.clusters, vec![vec!["n".to_owned()]]);
}

#[test]
fn a_face_the_reader_cannot_read_is_dropped() {
    let face = |family: &str, bytes: &[u8]| FontFace {
        family: family.to_owned(),
        bold: false,
        italic: false,
        bytes: bytes.to_vec(),
    };
    // Twelve `i`s fit one line of 100px in Roboto, and wrap in the estimate.
    let word = text_board("iiiiiiiiiiii", 100, 65);
    assert_eq!(laid(&word).map(|l| l.overflowing), Ok(vec!["n".to_owned()]));
    let faces = [face("Junk", b"not a font"), face("Roboto", REGULAR)];
    assert_eq!(digest(&faces, &word).map(|l| l.overflowing), Ok(Vec::new()));
}

#[test]
fn a_canvas_the_lift_refuses_is_left_to_its_caller() {
    let stray = value(r#"{"nodes":[],"edges":[],"stray":1}"#);
    assert_eq!(laid(&stray), Err(SnapshotPending::UndecidedRead));
}
