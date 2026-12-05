//! Zod 4.6.7's issues for small schemas, each named beside its assertion.

use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::{Bounds, UNJUDGED, length_issues, list_issues, string_issues};
use crate::tools::input::{Refined, at};

const NOT_A_STRING: &str = "f: Invalid input: expected string, received object";
const NOT_A_LIST: &str = "f: Invalid input: expected array, received object";

/// `utf16Max(z.string().min(1), 3)`.
fn sized(value: &Value) -> Vec<String> {
    string_issues("f", Some(value), Bounds::within(1, 3), None)
}

/// `utf16Max(z.string().min(1, "EMPTY"), 3, "BIG")`.
fn worded(value: &Value) -> Vec<String> {
    let bounds = Bounds { min: Some((1, Some("EMPTY"))), max: Some((3, Some("BIG"))) };
    string_issues("f", Some(value), bounds, None)
}

/// `z.array(z.string().min(1, "BLANK")).min(2).max(3, "MANY")`.
fn listed(value: &Value) -> Vec<String> {
    let bounds = Bounds { min: Some((2, None)), max: Some((3, Some("MANY"))) };
    let item = |path: &str, held: &Value| {
        let bounds = Bounds { min: Some((1, Some("BLANK"))), max: None };
        string_issues(path, Some(held), bounds, None)
    };
    list_issues("f", Some(value), bounds, item)
}

#[test]
fn a_string_is_judged_in_characters_then_in_utf16_units() {
    assert_eq!(sized(&json!("")), ["f: Too small: expected string to have >=1 characters"]);
    assert_eq!(sized(&json!("abc")), Vec::<String>::new());
    assert_eq!(sized(&json!("abcd")), ["f: Too big: expected string to have <=3 characters"]);
    assert_eq!(sized(&json!("\u{1F600}a")), Vec::<String>::new());
    assert_eq!(
        sized(&json!("\u{1F600}ab")),
        ["f: Too big: expected string to have <=3 UTF-16 units"]
    );
    assert_eq!(
        sized(&json!("\u{1F600}\u{1F600}")),
        ["f: Too big: expected string to have <=3 UTF-16 units"]
    );
    assert_eq!(
        sized(&json!("\u{1F600}".repeat(4))),
        ["f: Too big: expected string to have <=3 characters"]
    );
    assert_eq!(worded(&json!("")), ["f: EMPTY"]);
    assert_eq!(worded(&json!("abcd")), ["f: BIG"]);
    assert_eq!(worded(&json!("\u{1F600}\u{1F600}")), ["f: BIG"]);
}

#[test]
fn a_value_that_is_no_string_is_judged_for_its_length_after_its_type() {
    let list = "f: Invalid input: expected string, received array";
    assert_eq!(sized(&json!([])), [list, "f: Too small: expected array to have >=1 items"]);
    assert_eq!(sized(&json!([1, 2, 3, 4])), [list, "f: Too big: expected array to have <=3 items"]);
    assert_eq!(sized(&json!([1])), [list]);
    assert_eq!(
        sized(&json!({ "length": 0 })),
        [NOT_A_STRING, "f: Too small: expected unknown to be >=1"]
    );
    assert_eq!(
        sized(&json!({ "length": 4 })),
        [NOT_A_STRING, "f: Too big: expected unknown to be <=3"]
    );
    assert_eq!(
        sized(&json!({ "length": 0.5 })),
        [NOT_A_STRING, "f: Too small: expected unknown to be >=1"]
    );
    assert_eq!(
        sized(&json!({ "length": 3.5 })),
        [NOT_A_STRING, "f: Too big: expected unknown to be <=3"]
    );
    assert_eq!(sized(&json!({ "length": 1 })), [NOT_A_STRING]);
    assert_eq!(sized(&json!({ "length": 3 })), [NOT_A_STRING]);
    assert_eq!(sized(&json!({})), [NOT_A_STRING]);
    assert_eq!(sized(&json!(7)), ["f: Invalid input: expected string, received number"]);
    assert_eq!(worded(&json!({ "length": 0 })), [NOT_A_STRING, "f: EMPTY"]);
    assert_eq!(worded(&json!({ "length": 9 })), [NOT_A_STRING, "f: BIG"]);
    assert_eq!(
        worded(&json!([1, 2, 3, 4])),
        ["f: Invalid input: expected string, received array", "f: BIG"]
    );
}

#[test]
fn a_length_that_is_no_number_is_left_unjudged() {
    for length in [json!("1"), json!(null), json!(true), json!([]), json!({})] {
        assert_eq!(sized(&json!({ "length": length })), [NOT_A_STRING, UNJUDGED], "{length}");
    }
}

/// `z.string().min(1).refine(no "x", "X")`, then `utf16Max(…, 3, "BIG")`: the
/// refinement sits between the floor and the ceiling, and neither stops it.
#[test]
fn a_refinement_of_the_base_schema_is_judged_between_floor_and_ceiling() {
    let refined = Refined { test: |text| !text.contains('x'), message: "X" };
    let judged = |value: Value| {
        let bounds = Bounds { min: Some((1, None)), max: Some((3, Some("BIG"))) };
        string_issues("f", Some(&value), bounds, Some(&refined))
    };
    assert_eq!(judged(json!("xxxx")), ["f: X", "f: BIG"]);
    assert_eq!(judged(json!("x")), ["f: X"]);
    assert_eq!(judged(json!("")), ["f: Too small: expected string to have >=1 characters"]);
    assert_eq!(judged(json!({ "length": 9 })), [NOT_A_STRING, "f: BIG"]);
}

#[test]
fn an_array_past_its_maximum_is_refused_for_its_length_alone() {
    assert_eq!(listed(&json!(["", "", "", ""])), ["f: MANY"]);
    assert_eq!(listed(&json!([1, 2, 3, 4])), ["f: MANY"]);
}

#[test]
fn an_array_within_its_maximum_has_its_items_judged_then_its_floor() {
    assert_eq!(
        listed(&json!([""])),
        ["f.0: BLANK", "f: Too small: expected array to have >=2 items"]
    );
    assert_eq!(
        listed(&json!([[], "a"])),
        ["f.0: Invalid input: expected string, received array", "f.0: BLANK"]
    );
    assert_eq!(listed(&json!(["a", "b", "c"])), Vec::<String>::new());
}

#[test]
fn a_value_that_is_no_array_is_judged_for_its_length_after_its_type() {
    let text = "f: Invalid input: expected array, received string";
    assert_eq!(listed(&json!("a")), [text, "f: Too small: expected string to have >=2 characters"]);
    assert_eq!(listed(&json!("abcd")), [text, "f: MANY"]);
    assert_eq!(listed(&json!("\u{1F600}\u{1F600}")), [text]);
    assert_eq!(
        listed(&json!({ "length": 1 })),
        [NOT_A_LIST, "f: Too small: expected unknown to be >=2"]
    );
    assert_eq!(listed(&json!({ "length": 4 })), [NOT_A_LIST, "f: MANY"]);
    assert_eq!(listed(&json!({ "length": "4" })), [NOT_A_LIST, UNJUDGED]);
    assert_eq!(listed(&json!(null)), ["f: Invalid input: expected array, received null"]);
    let absent = list_issues("f", None, Bounds::within(1, 3), |_, _| Vec::new());
    assert_eq!(absent, ["f: Invalid input: expected array, received undefined"]);
}

#[test]
fn a_bound_with_no_floor_or_no_ceiling_judges_only_the_other() {
    let ceiling = Bounds { min: None, max: Some((2, None)) };
    assert_eq!(length_issues("f", Some(&json!([])), ceiling), Vec::<String>::new());
    let floor = Bounds { min: Some((2, None)), max: None };
    assert_eq!(length_issues("f", Some(&json!([1, 2, 3])), floor), Vec::<String>::new());
    assert_eq!(
        length_issues("", Some(&json!([1, 2, 3])), ceiling),
        [at("", "Too big: expected array to have <=2 items")]
    );
}
