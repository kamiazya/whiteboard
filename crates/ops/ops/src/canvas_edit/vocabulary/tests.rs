//! What the recording cannot reach: a stencil that carries a colour (no
//! bundled one does), a stencil worn before the batch, a payload its schema
//! parses wider than it came, and which batches read a stencil library.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_facet_engine::plugin_manifest::FacetTarget;
use whiteboard_model::spatial::{
    CanvasColor, CanvasColorPreset, LineEnd, LineEndPoint, SpatialNode,
};
use whiteboard_model::{Map, Value, json};

use super::super::handlers::Stop;
use super::super::{CanvasOp, DraftKind, Drawn, Dressing, NodeDraft, NodePatch, Target};
use super::Vocabulary;

/// Two stencils of a table a test writes: one that colours, one that does not.
const TABLE: &str = r#"{
  "coloured": { "displayName": "C", "color": "1",
    "facets": { "visual.shape/v0": { "kind": "oval" }, "other.c/v1": { "c": 1 } } },
  "plain": { "displayName": "P", "facets": { "visual.shape/v0": { "kind": "diamond" } } }
}"#;

fn bucket(text: &str) -> Map {
    match json::parse(text).expect("JSON") {
        Value::Map(entries) => entries,
        _ => Map::new(),
    }
}

fn node(facets: Option<&str>, color: Option<CanvasColor>) -> SpatialNode {
    SpatialNode { id: "n".into(), facets: facets.map(bucket), color, ..SpatialNode::default() }
}

const fn preset(preset: CanvasColorPreset) -> CanvasColor {
    CanvasColor::CanvasColorPreset(preset)
}

fn keys(node: &SpatialNode) -> Vec<&str> {
    node.facets.iter().flatten().map(|(key, _)| key.as_str()).collect()
}

fn refusal(stop: Stop) -> String {
    match stop {
        Stop::Refused(detail) => detail,
        Stop::Pending(pending) => format!("pending {pending:?}"),
    }
}

#[test]
fn no_stencil_leaves_the_node_as_it_is() {
    let held = node(Some(r#"{ "a.b/v1": 1 }"#), None);
    let dressed = Vocabulary::new().dress(held.clone(), None, None).ok();
    assert_eq!(dressed, Some(held));
}

#[test]
fn a_stencil_no_table_holds_is_refused_naming_what_is_registered() {
    let vocabulary = Vocabulary::new();
    for id in ["visual.nope", "other.datastore", "datastore"] {
        let refused = vocabulary.dress(node(None, None), Some(id), None).map(|_| ());
        assert_eq!(
            refused.map_err(refusal),
            Err(format!(
                "no stencil \"{id}\" is registered \u{2014} registered: visual.datastore, visual.service, visual.gateway, visual.queue, visual.actor, visual.external"
            ))
        );
    }
}

#[test]
fn a_stencil_lays_its_facets_over_the_node_s_in_place_then_names_itself() {
    let held = node(Some(r#"{ "visual.shape/v0": { "kind": "x" }, "a.b/v1": 1 }"#), None);
    let dressed = Vocabulary::new().dress(held, Some("visual.datastore"), None).ok();
    let dressed = dressed.expect("dressed");
    assert_eq!(
        keys(&dressed),
        ["visual.shape/v0", "a.b/v1", "visual.symbol/v0", "visual.stencil/v0"]
    );
    let facets = Value::Map(dressed.facets.unwrap_or_default());
    let expected = json::parse(
        r#"{ "visual.shape/v0": { "kind": "cylinder" }, "a.b/v1": 1,
        "visual.symbol/v0": { "kind": "icon", "name": "database" },
        "visual.stencil/v0": { "stencil": "visual.datastore" } }"#,
    );
    assert_eq!(Ok(facets), expected);
}

#[test]
fn a_stencil_worn_before_takes_its_facets_with_it() {
    let worn = r#"{ "a.b/v1": 1, "visual.shape/v0": { "kind": "cylinder" },
        "visual.symbol/v0": { "kind": "icon", "name": "database" },
        "visual.stencil/v0": { "stencil": "visual.datastore" }, "c.d/v1": 2 }"#;
    let vocabulary = Vocabulary::new();
    let dressed = vocabulary.dress(node(Some(worn), None), Some("visual.service"), None).ok();
    let dressed = dressed.expect("dressed");
    assert_eq!(
        keys(&dressed),
        ["a.b/v1", "c.d/v1", "visual.shape/v0", "visual.symbol/v0", "visual.stencil/v0"]
    );
    // A worn stencil no table holds takes nothing but its own name.
    let unknown = r#"{ "visual.shape/v0": { "kind": "oval" },
        "visual.stencil/v0": { "stencil": "visual.gone" } }"#;
    let dressed = vocabulary.dress(node(Some(unknown), None), Some("visual.queue"), None).ok();
    let shape = dressed.as_ref().and_then(|n| n.facets.as_ref()).map(|f| f[0].1.clone());
    assert_eq!(shape, json::parse(r#"{ "kind": "parallelogram" }"#).ok());
    assert_eq!(dressed.as_ref().map(keys).map(|k| k.len()), Some(3));
}

#[test]
fn a_stencil_s_colour_replaces_the_node_s_and_a_named_one_wins() {
    let vocabulary = Vocabulary::over(TABLE);
    let held = node(None, Some(preset(CanvasColorPreset::V3)));
    let coloured = vocabulary.dress(held.clone(), Some("visual.coloured"), None).ok();
    assert_eq!(
        coloured.as_ref().map(|n| n.color.clone()),
        Some(Some(preset(CanvasColorPreset::V1)))
    );
    let plain = vocabulary.dress(held.clone(), Some("visual.plain"), None).ok();
    assert_eq!(
        plain.map(|n| n.color),
        Some(Some(preset(CanvasColorPreset::V3))),
        "not the stencil's"
    );
    let worn = vocabulary.dress(coloured.expect("dressed"), Some("visual.plain"), None).ok();
    assert_eq!(worn.as_ref().map(|n| n.color.clone()), Some(None), "the old stencil's, cleared");
    assert_eq!(worn.as_ref().map(keys), Some(vec!["visual.shape/v0", "visual.stencil/v0"]));
    let named = Some(preset(CanvasColorPreset::V5));
    let wins = vocabulary.dress(held, Some("visual.coloured"), named.as_ref()).ok();
    assert_eq!(wins.map(|n| n.color), Some(named));
}

#[test]
fn a_bucket_is_stored_as_judged() {
    let vocabulary = Vocabulary::new();
    let checked = |text: &str, target| vocabulary.checked(&bucket(text), target).map_err(refusal);
    assert_eq!(vocabulary.drafted(None, FacetTarget::Node).ok(), Some(None));
    assert_eq!(
        vocabulary.drafted(Some(&bucket(r#"{ "a.b/v1": 2 }"#)), FacetTarget::Node).ok(),
        Some(Some(bucket(r#"{ "a.b/v1": 2 }"#)))
    );
    assert_eq!(checked(r#"{ "a.b/v1": null }"#, FacetTarget::Node), Ok(None));
    assert_eq!(
        checked(r#"{ "a.b/v1": 1 }"#, FacetTarget::Edge),
        Ok(Some(bucket(r#"{ "a.b/v1": 1 }"#)))
    );
    assert_eq!(
        checked(r#"{ "visual.shape/v0": { "kind": "oval" } }"#, FacetTarget::Edge),
        Err("facet \"visual.shape/v0\" rejected: its targets are [node], and this write targets an edge".to_owned())
    );
    // A library stencil's schema fills in its `facets`, so a payload of one
    // key is stored as several, in the order its schema writes them.
    let library = r#"{ "visual.stencils/v0": { "stencils": { "s": { "displayName": "S" } } } }"#;
    assert_eq!(checked(library, FacetTarget::Document), Err("pending Undecided".to_owned()));
}

fn draft(facets: Option<&str>) -> NodeDraft {
    NodeDraft {
        id: None,
        kind: DraftKind::Group { label: None, background: None, style: None },
        x: None,
        y: None,
        width: None,
        height: None,
        color: None,
        facets: facets.map(bucket),
    }
}

fn drawn<End>(from: End, to: End, facets: Option<&str>) -> Drawn<End> {
    let dressing = Dressing { facets: facets.map(bucket), ..Dressing::default() };
    Drawn { id: None, from, to, dressing }
}

#[test]
fn a_batch_reads_the_library_for_a_stencil_or_a_facet_that_takes_one() {
    let vocabulary = Vocabulary::new();
    let add = |facets: Option<&str>, stencil: Option<&str>| CanvasOp::NodeAdd {
        node: draft(facets),
        within: None,
        stencil: stencil.map(str::to_owned),
    };
    let patch = |stencil: Option<&str>| CanvasOp::NodePatch {
        target: Target::All,
        patch: NodePatch::default(),
        stencil: stencil.map(str::to_owned),
    };
    let stencilled = r#"{ "visual.stencil/v0": { "stencil": "visual.queue" } }"#;
    let removed = r#"{ "visual.stencil/v0": null }"#;
    let other = r#"{ "a.b/v1": 1 }"#;
    let reads = |ops: &[CanvasOp]| vocabulary.reads_library(ops);
    assert_eq!(reads(&[]), Some(false));
    assert_eq!(reads(&[add(None, None), patch(None)]), Some(false));
    assert_eq!(reads(&[add(None, Some("visual.queue"))]), Some(true));
    assert_eq!(reads(&[patch(Some("visual.queue"))]), Some(true));
    assert_eq!(reads(&[add(Some(other), None), add(Some(removed), None)]), Some(false));
    assert_eq!(reads(&[add(Some(other), None), add(Some(stencilled), None)]), Some(true));
    let edge = whiteboard_model::spatial::EdgeEnd::default;
    let line = || LineEnd::LineEndPoint(LineEndPoint::default());
    let id = String::new;
    for op in [
        CanvasOp::EdgeAdd(drawn(edge(), edge(), Some(stencilled))),
        CanvasOp::EdgePatch { id: id(), patch: drawn(None, None, Some(stencilled)) },
        CanvasOp::LineAdd(drawn(line(), line(), Some(stencilled))),
        CanvasOp::LinePatch { id: id(), patch: drawn(None, None, Some(stencilled)) },
    ] {
        assert_eq!(reads(std::slice::from_ref(&op)), Some(true), "{}", op.name());
    }
}
