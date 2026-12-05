//! `wb_canvas_edit` held to what the daemon answered over boards.
//!
//! `packages/mcp-server/src/server/mcp/oracle/canvas-edit.jsonl` is recorded
//! by `canvas-edit.oracle.test.ts` beside it: its first row is the record
//! (two workspaces, `W` and the crowd's `C`, whose records the snapshots
//! hold, with the registry rows that address them, the handles a refusal
//! may name, the ids of the documents by name, and the replica and the
//! instant the recorder scripted the daemon with), the second the stored
//! records before any call, and every row after it one `tools/call`: the
//! result the TypeScript server drew, what it told the watching pages (the
//! activity, and the viewport requests), the documents it reported written,
//! and the stored record of the workspace it addressed when the call moved
//! it (its value, version vector and frontiers). Every answered row is
//! compared whole, its text byte for byte, and so is what it told and what
//! it stored; a row this crate leaves pending is named in [`PENDING`] and
//! answered as a pending tool that told nothing and stored nothing.

use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use whiteboard_crdt::{deep_value, frontier_pairs, import_bytes, version_pairs};
use whiteboard_mcp::{Identity, OpsCatalogue, Server};
use whiteboard_model::encoding::base64_to_bytes;
use whiteboard_ops::Ports;
use whiteboard_port_fakes::{
    FixedCaller, FixedClock, KeyedLock, MemoryRecordStore, MemoryRegistry, MemoryVersionStore,
    RecordingNotifier, RecordingObserver, SeqIdMint, block_on,
};
use whiteboard_ports::{ViewportMode, WorkspaceEntry, WorkspaceRecordStore};

const CASES: &str =
    include_str!("../../../../packages/mcp-server/src/server/mcp/oracle/canvas-edit.jsonl");
const W: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const C: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

/// The recorded calls this crate leaves pending. Each that the TypeScript
/// answers by writing is recorded last.
///
/// An object for the ops whose `length` is no number, which Zod compares
/// after JavaScript's coercions and nothing writes.
///
/// A text node, which a measurer sizes and judges (over the faces the font
/// port holds, which this operation does not read yet). A batch that changes two roots of the document
/// (nodes and edges, nodes and their locks, or the kind an unkinded board is
/// claimed with and its locks or a proposal), whose write order is an open
/// owner decision. And a board whose facets hold several keys, which npm
/// loro's hash map orders: the stencils recorded before these leave one on
/// the board most of them edit.
const PENDING: &[&str] = &[
    "ops whose length is a text",
    "a facets stored in an order only npm loro knows",
    "a text node, which a measurer sizes",
    "a text node resized, which a measurer judges",
    "a region set dropping a member and its edge, two roots",
    "a proposal on a board that states no kind, two roots",
    "a lock on a board that states no kind, two roots",
    "a node its edges go with",
    "a lock and a move, two roots",
    "a node and an edge, two roots",
];

struct Fakes {
    records: MemoryRecordStore,
    registry: MemoryRegistry,
    caller: FixedCaller,
    versions: MemoryVersionStore,
    lock: KeyedLock,
    clock: FixedClock,
    mint: SeqIdMint,
    notifier: RecordingNotifier,
    observer: RecordingObserver,
}

/// The fakes are lent to the server, so the test reads what a call left.
impl Ports for &Fakes {
    type Records = MemoryRecordStore;
    type Registry = MemoryRegistry;
    type Caller = FixedCaller;
    type Versions = MemoryVersionStore;
    type Lock = KeyedLock;
    type Clock = FixedClock;
    type Mint = SeqIdMint;
    type Notifier = RecordingNotifier;
    type Observer = RecordingObserver;
    type Fonts = whiteboard_port_fakes::FixedFonts;

    fn records(&self) -> &MemoryRecordStore {
        &self.records
    }

    fn registry(&self) -> &MemoryRegistry {
        &self.registry
    }

    fn caller(&self) -> &FixedCaller {
        &self.caller
    }

    fn versions(&self) -> &MemoryVersionStore {
        &self.versions
    }

    fn lock(&self) -> &KeyedLock {
        &self.lock
    }

    fn clock(&self) -> &FixedClock {
        &self.clock
    }

    fn mint(&self) -> &SeqIdMint {
        &self.mint
    }

    fn notifier(&self) -> &RecordingNotifier {
        &self.notifier
    }

    fn observer(&self) -> &RecordingObserver {
        &self.observer
    }

    fn fonts(&self) -> &whiteboard_port_fakes::FixedFonts {
        whiteboard_port_fakes::FixedFonts::none()
    }
}

#[cfg(test)]
fn text(row: &Value, key: &str) -> Option<String> {
    row.get(key).map(|v| v.as_str().expect("a string").to_owned())
}

#[cfg(test)]
fn bytes(base64: &Value) -> Vec<u8> {
    base64_to_bytes(base64.as_str().expect("base64 text")).expect("base64")
}

#[cfg(test)]
fn entry(row: &Value) -> WorkspaceEntry {
    WorkspaceEntry {
        workspace_id: text(row, "workspaceId").expect("an id"),
        namespace: text(row, "namespace"),
        segment: text(row, "segment"),
    }
}

#[cfg(test)]
/// The store keeps a write by merging it into the record, as the keeper does.
fn merge(record: &[u8], update: &[u8]) -> Result<Vec<u8>, String> {
    let doc = import_bytes(record).map_err(|e| e.0)?;
    doc.import(update).map_err(|e| e.to_string())?;
    doc.export(whiteboard_crdt::ExportMode::Snapshot).map_err(|e| e.to_string())
}

#[cfg(test)]
fn fakes(record: &Value) -> Fakes {
    let registry = record["registry"]
        .as_array()
        .expect("registry rows")
        .iter()
        .fold(MemoryRegistry::new(), |registry, row| registry.holding(entry(row)));
    let known = record["known"].as_array().expect("known handles");
    let caller = FixedCaller::new()
        .in_namespace(record["callerNamespace"].as_str().expect("a namespace"))
        .knowing(known.iter().map(|h| h.as_str().expect("a handle").to_owned()).collect());
    let peer: u64 = record["peer"].as_str().expect("a peer").parse().expect("a peer id");
    Fakes {
        records: MemoryRecordStore::new()
            .holding(W, bytes(&record["snapshots"][W]))
            .holding(C, bytes(&record["snapshots"][C]))
            .merging_with(merge),
        registry,
        caller,
        versions: MemoryVersionStore::new(),
        lock: KeyedLock::new(),
        clock: FixedClock::new(record["at"]["ms"].as_f64().expect("milliseconds")),
        mint: SeqIdMint::one_peer(peer),
        notifier: RecordingNotifier::new(),
        observer: RecordingObserver::new(),
    }
}

#[cfg(test)]
/// A model value as JSON, every number a double, as [`doubles`] reads the
/// recording.
fn as_json(value: &whiteboard_model::Value) -> Value {
    use whiteboard_model::Value as Plain;
    match value {
        Plain::Null => Value::Null,
        Plain::Bool(flag) => Value::Bool(*flag),
        Plain::Number(n) => json!(n),
        Plain::String(text) => Value::from(text.as_str()),
        Plain::Seq(items) => Value::Array(items.iter().map(as_json).collect()),
        Plain::Map(entries) => {
            Value::Object(entries.iter().map(|(k, v)| (k.clone(), as_json(v))).collect())
        }
        Plain::BigInt(digits) => json!(digits.parse::<f64>().expect("digits")),
    }
}

#[cfg(test)]
/// A recorded value with every number read as a double, so an integer
/// `JSON.parse` wrote and the double a record holds compare by value.
fn doubles(value: &Value) -> Value {
    match value {
        Value::Number(n) => json!(n.as_f64().expect("a number")),
        Value::Array(items) => Value::Array(items.iter().map(doubles).collect()),
        Value::Object(members) => {
            Value::Object(members.iter().map(|(k, v)| (k.clone(), doubles(v))).collect())
        }
        other => other.clone(),
    }
}

#[cfg(test)]
/// The stored record of `workspace` as the recorder reads it back: its
/// version vector and frontiers, and its value when `whole`. A call moves the
/// record it addresses and no other, and a record that did not move has the
/// version it had, so the value of the other is read only where it can differ.
fn stored(ports: &Fakes, workspace: &str, whole: bool) -> Value {
    let held = block_on(ports.records.load(workspace)).expect("a load").expect("the record");
    let doc = import_bytes(&held).expect("a record");
    let pairs = |pairs: Vec<(String, i64)>| {
        Value::Array(pairs.into_iter().map(|(peer, counter)| json!([peer, counter])).collect())
    };
    let value = if whole { as_json(&deep_value(&doc)) } else { Value::Null };
    doubles(&json!({
        "value": value,
        "version": pairs(version_pairs(&doc)),
        "frontiers": pairs(frontier_pairs(&doc)),
    }))
}

#[cfg(test)]
/// Both records held to what they should be after `case`: the one the call
/// addressed whole, the other by its version.
fn held_to(ports: &Fakes, expected: &[Value; 2], addressed: usize, case: &str) {
    for (at, workspace) in [W, C].into_iter().enumerate() {
        let mut want = expected[at].clone();
        if at != addressed {
            want["value"] = Value::Null;
        }
        assert_eq!(
            stored(ports, workspace, at == addressed),
            want,
            "{case}: the stored record of {workspace}"
        );
    }
}

#[cfg(test)]
/// What a call told the watching pages, as the recorder writes it.
fn activity(ports: &Fakes) -> Value {
    let told = ports.notifier.take_activity().into_iter().map(|told| {
        json!({
            "workspaceId": told.workspace_id,
            "documentId": told.document_id,
            "touched": {
                "nodes": told.touched.nodes,
                "edges": told.touched.edges,
                "lines": told.touched.lines,
                "comments": told.touched.comments,
            },
            "summary": told.summary,
        })
    });
    Value::Array(told.collect())
}

#[cfg(test)]
fn written(ports: &Fakes) -> Value {
    let told = ports.observer.take().into_iter().map(|written| {
        json!({
            "workspaceId": written.workspace_id,
            "documentId": written.document_id,
            "path": written.path,
        })
    });
    Value::Array(told.collect())
}

#[cfg(test)]
/// The viewport requests a call handed over, as the recorder writes them.
fn viewport(ports: &Fakes, from: usize) -> Value {
    let told = ports.notifier.requests().into_iter().skip(from).map(|request| {
        let mut held = serde_json::Map::new();
        held.insert("workspaceId".into(), json!(request.workspace_id));
        held.insert("documentId".into(), json!(request.document_id));
        if let Some(mode) = request.mode {
            let mode = if mode == ViewportMode::Fit { "fit" } else { "move" };
            held.insert("mode".into(), json!(mode));
        }
        if let Some(ids) = request.element_ids {
            held.insert("elementIds".into(), json!(ids));
        }
        Value::Object(held)
    });
    Value::Array(told.collect())
}

#[cfg(test)]
/// A pending call: answered as a pending tool that told no page, moved no
/// viewport and reported no write.
fn held_pending(ports: &Fakes, answer: &Value, requested: usize, case: &str) {
    let message = &answer["error"]["message"];
    assert_eq!(message, &json!("Tool wb_canvas_edit not found"), "{case} is pending");
    assert_eq!(answer["error"]["code"], json!(-32602), "{case}: as invalid params");
    assert_eq!(activity(ports), json!([]), "{case}: a pending call told no page");
    assert_eq!(viewport(ports, requested), json!([]), "{case}: and moved no viewport");
    assert_eq!(written(ports), json!([]), "{case}: a pending call reported no write");
}

#[test]
fn every_recorded_call_is_answered_as_the_daemon_answered_it() {
    let mut lines = CASES.lines();
    let record: Value = serde_json::from_str(lines.next().expect("a record")).expect("JSON");
    let before: Value = serde_json::from_str(lines.next().expect("a start")).expect("JSON");
    let identity =
        Identity { name: "whiteboard".into(), version: "0".into(), instructions: String::new() };
    let ports = &fakes(&record);
    let server = Server::new(identity, OpsCatalogue::new(ports));
    let mut expected = [doubles(&before["records"][W]), doubles(&before["records"][C])];
    held_to(ports, &expected, 0, "before any call");
    held_to(ports, &expected, 1, "before any call");
    let (mut answered, mut pending, mut edited, mut followed) = (0, 0, 0, 0);
    let mut seen: Vec<String> = Vec::new();
    for (id, line) in lines.enumerate() {
        let row: Value = serde_json::from_str(line).expect("a JSON row");
        let case = row["case"].as_str().expect("a case");
        let message =
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": row["params"] });
        let requested = ports.notifier.requests().len();
        let answer = block_on(server.handle(&message)).expect("an answer");
        let addressed = usize::from(matches!(
            row["params"]["arguments"]["workspaceId"].as_str(),
            Some(C | "crowd")
        ));
        if PENDING.contains(&case) {
            held_pending(ports, &answer, requested, case);
            held_to(ports, &expected, addressed, case);
            pending += 1;
            seen.push(case.to_owned());
            continue;
        }
        assert_eq!(answer["result"], row["answer"], "{case}");
        assert_eq!(activity(ports), row["activity"], "{case}: what the pages were told");
        assert_eq!(viewport(ports, requested), row["viewport"], "{case}: the viewport asked for");
        assert_eq!(written(ports), row["written"], "{case}: what was reported written");
        if let Some(moved) = row.get("record") {
            expected[usize::from(row["in"] == C)] = doubles(moved);
        }
        held_to(ports, &expected, addressed, case);
        answered += 1;
        edited += usize::from(row["answer"]["structuredContent"]["snapshot"].is_object());
        followed += usize::from(row["viewport"].as_array().is_some_and(|told| !told.is_empty()));
    }
    assert_eq!((answered, pending), (178, 10), "the recording's calls, answered and pending");
    seen.sort_unstable();
    let mut named: Vec<&str> = PENDING.to_vec();
    named.sort_unstable();
    assert_eq!(seen, named, "every pending case replayed exactly once");
    assert_eq!((edited, followed), (77, 45), "the calls that edited, and those that moved a view");
}

#[cfg(test)]
/// A server over the recording's records, before any call, and the record.
fn fresh() -> (Value, Fakes) {
    let record: Value =
        serde_json::from_str(CASES.lines().next().expect("a record")).expect("JSON");
    let ports = fakes(&record);
    (record, ports)
}

#[cfg(test)]
/// `arguments` called as `tool`, answered as the wire carries it.
fn called(server: &Server<OpsCatalogue<&Fakes>>, tool: &str, arguments: &Value) -> Value {
    let params = json!({ "name": tool, "arguments": arguments });
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    block_on(server.handle(&message)).expect("an answer")
}

#[cfg(test)]
fn identity() -> Identity {
    Identity { name: "whiteboard".into(), version: "0".into(), instructions: String::new() }
}

#[cfg(test)]
/// A batch on the recording's board at `path`.
fn on(record: &Value, path: &str, ops: &Value, more: &Value) -> Value {
    let mut arguments = json!({ "workspaceId": W, "documentId": record["ids"][path], "ops": ops });
    for (key, value) in more.as_object().into_iter().flatten() {
        arguments[key] = value.clone();
    }
    arguments
}

#[cfg(test)]
fn pending(answer: &Value) -> bool {
    answer["error"]["message"] == json!("Tool wb_canvas_edit not found")
}

#[test]
fn a_workspace_keeping_a_stencil_library_leaves_what_would_read_it_pending() {
    let (record, ports) = fresh();
    let server = Server::new(identity(), OpsCatalogue::new(&ports));
    let apply = json!({ "mode": "apply" });
    let stencilled = json!([{ "op": "node.add", "node": { "type": "group" },
        "stencil": "visual.queue" }]);
    let taking = json!([{ "op": "node.add", "node": { "type": "group",
        "facets": { "visual.stencil/v0": { "stencil": "visual.queue" } } } }]);
    let control = called(&server, "wb_canvas_edit", &on(&record, "empty", &stencilled, &apply));
    assert!(!pending(&control), "no library: the stencil is answered");
    assert_eq!(control["result"]["isError"], Value::Null, "{control}");
    assert!(
        control["result"]["structuredContent"].to_string().contains("visual.queue"),
        "no library: the stencil lands on the node: {control}"
    );
    let library = json!({ "workspaceId": W,
        "ops": [{ "op": "document.create", "path": "stencils", "kind": "spatial" }] });
    let created = called(&server, "wb_workspace_edit", &library);
    assert_eq!(created["result"]["isError"], Value::Null, "{created}");
    // Each on a board that holds no facets a stencil left, which would be
    // pending whatever the library.
    for (path, ops) in [("plain", &stencilled), ("board", &taking)] {
        let answer = called(&server, "wb_canvas_edit", &on(&record, path, ops, &apply));
        assert!(pending(&answer), "{path}: {answer}");
    }
    let plain = json!([{ "op": "node.add", "node": { "type": "group" }, "stencil": null }]);
    let answer = called(&server, "wb_canvas_edit", &on(&record, "plain", &plain, &apply));
    assert!(answer["result"]["structuredContent"].is_object(), "{answer}");
}

#[test]
fn a_proposal_holding_facets_of_several_keys_is_pending() {
    let (record, ports) = fresh();
    let server = Server::new(identity(), OpsCatalogue::new(&ports));
    let propose = json!({ "mode": "propose" });
    let narrow = json!([{ "op": "node.add",
        "node": { "type": "group", "facets": { "a.b/v1": 1 } } }]);
    let answer = called(&server, "wb_canvas_edit", &on(&record, "empty", &narrow, &propose));
    assert!(answer["result"]["structuredContent"]["proposed"].is_object(), "{answer}");
    let stencilled = json!([{ "op": "node.add", "node": { "type": "group" },
        "stencil": "visual.queue" }]);
    let answer = called(&server, "wb_canvas_edit", &on(&record, "empty", &stencilled, &propose));
    assert!(pending(&answer), "{answer}");
}
