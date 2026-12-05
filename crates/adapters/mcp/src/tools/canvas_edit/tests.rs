//! `ops` judged whole, as Zod judges an array of ops: an op the grammar does
//! not word left unjudged rather than guessed.

use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::{UNJUDGED, ops_issues};

fn issues(value: Option<&Value>) -> Vec<String> {
    ops_issues("ops", value)
}

#[test]
fn ops_that_are_no_list_are_refused_as_their_type() {
    assert_eq!(issues(None), ["ops: Invalid input: expected array, received undefined"]);
    assert_eq!(
        issues(Some(&json!(true))),
        ["ops: Invalid input: expected array, received boolean"]
    );
    assert_eq!(issues(Some(&json!({}))), ["ops: Invalid input: expected array, received object"]);
    let object = "ops: Invalid input: expected array, received object";
    assert_eq!(issues(Some(&json!({ "length": 3 }))), [object]);
    assert_eq!(
        issues(Some(&json!({ "length": 0 }))),
        [object, "ops: Too small: expected unknown to be >=1"]
    );
    assert_eq!(issues(Some(&json!({ "length": "3" }))), [object, UNJUDGED]);
    assert_eq!(
        issues(Some(&json!("tidy"))),
        ["ops: Invalid input: expected array, received string"]
    );
    let long = Value::String("x".repeat(201));
    let past = "ops: more ops than the 200-op limit for one call; split the batch across calls";
    assert_eq!(issues(Some(&long)), ["ops: Invalid input: expected array, received string", past]);
    assert_eq!(issues(Some(&json!({ "length": 201 }))), [object, past]);
}

#[test]
fn a_list_is_held_to_its_length_then_each_op_is_judged() {
    let tidy = json!({ "op": "tidy" });
    let refused = json!("tidy");
    let unjudged = json!({ "op": "tidy", "x": 1 });
    let list = |items: Vec<Value>| issues(Some(&Value::Array(items)));
    assert_eq!(list(vec![]), ["ops: Too small: expected array to have >=1 items"]);
    assert_eq!(list(vec![tidy.clone(); 200]), Vec::<String>::new());
    let past = "ops: more ops than the 200-op limit for one call; split the batch across calls";
    assert_eq!(list(vec![tidy.clone(); 201]), [past]);
    let mut crowded = vec![unjudged.clone(); 201];
    crowded[200] = refused.clone();
    assert_eq!(list(crowded), [past], "past 200, no op is judged");
    assert_eq!(
        list(vec![refused.clone(), tidy.clone(), refused]),
        [
            "ops.0: Invalid input: expected object, received string",
            "ops.2: Invalid input: expected object, received string"
        ]
    );
    assert_eq!(
        list(vec![json!(1), unjudged]),
        ["ops.0: Invalid input: expected object, received number", UNJUDGED],
        "one op unjudged leaves the list so"
    );
}
