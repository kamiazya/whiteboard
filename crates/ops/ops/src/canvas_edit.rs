//! `wb_canvas_edit`: a batch of edits to one spatial canvas as one
//! transaction (server-core's `createCanvasEditTool`), under one hold of the
//! workspace's write lock.
//!
//! Every op runs against a working copy of the board as loaded, and the first
//! that cannot be applied refuses the batch with nothing kept. What the batch
//! leaves is written to the document as a copy of its own and stored once,
//! then told to the pages watching it.
//!
//! A batch of content alone is stored as a PROPOSAL unless the caller asks it
//! applied ([`propose`]): the difference it would make, beside the content.
//!
//! What is not answered yet is [`CanvasEditPending`]: a text node a measurer
//! would size or judge (the measurement
//! port is an open owner decision), a write the content
//! sync declines (one
//! that changes more than one root of the document, whose order is an open
//! owner decision), an answer spelling facets whose order only npm loro's
//! hash map knows, and a stencil or a facet naming one in a workspace that
//! keeps a stencil library of its own.

mod board;
mod handlers;
mod placement;
mod propose;
mod save;
mod summary;
mod vocabulary;

use whiteboard_api_contracts::Refusal;
use whiteboard_model::Value;
use whiteboard_model::canvas_value::canvas_of;
use whiteboard_model::checks::{PathStep, spatial_canvas_integrity};
use whiteboard_model::crdt::QueryName;
use whiteboard_model::spatial::{
    BackgroundStyle, CanvasColor, CanvasPoint, EdgeEnd, LineEnd, SpatialCanvas,
};
use whiteboard_ports::{
    AgentActivity, ClientNotifier, Clock, IdMint, Touched, ViewportMode, ViewportRequest,
    WorkspaceLock,
};

use crate::body_edit::proposal;
use crate::canvas_snapshot::{CanvasSnapshotOutput, FacetOrder, SnapshotPending, project_canvas};
use crate::content::{field, holds_wide_map};
use crate::document_get::Stop;
use crate::document_get::engine::{Fault, Hosted};
use crate::document_resolve::resolve_in;
use crate::record::load_record;
use crate::{Contract, Operation, Ports, Row};
use board::Board;
use vocabulary::Vocabulary;
use whiteboard_plugin_visual::stencil_library::STENCIL_LIBRARY_PATH;

/// Which node or edge ops a selector names: one id, every one inside a
/// group, or every one on the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Id(String),
    Within(String),
    All,
}

/// What a drafted node shows.
#[derive(Debug, Clone, PartialEq)]
pub enum DraftKind {
    Text(String),
    File {
        file: String,
        subpath: Option<String>,
    },
    /// A link node's URL.
    Link(String),
    Group {
        label: Option<String>,
        background: Option<String>,
        style: Option<BackgroundStyle>,
    },
}

/// A node to add; geometry the caller left out is decided for it.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeDraft {
    pub id: Option<String>,
    pub kind: DraftKind,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub color: Option<CanvasColor>,
    /// The facets bucket the draft carries, a null payload deleting its key.
    pub facets: Option<whiteboard_model::Map>,
}

/// What a `node.patch` changes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodePatch {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub color: Option<CanvasColor>,
    pub label: Option<String>,
}

/// The fields an edge or a line carries beside its ends, each changed when
/// given.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dressing {
    pub color: Option<CanvasColor>,
    pub label: Option<String>,
    pub bends: Option<Vec<CanvasPoint>>,
    /// The facets bucket given, which a patch's replaces the element's.
    pub facets: Option<whiteboard_model::Map>,
}

/// An edge or a line: its id when the caller named one, its ends and its
/// dressing. A patch is the same shape with each end optional.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn<End> {
    pub id: Option<String>,
    pub from: End,
    pub to: End,
    pub dressing: Dressing,
}

/// One op of a batch.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasOp {
    /// `within` is the group it names; `stencil` the registered stencil the
    /// node is dressed in, a `null` one read as none.
    NodeAdd {
        node: NodeDraft,
        within: Option<String>,
        stencil: Option<String>,
    },
    NodePatch {
        target: Target,
        patch: NodePatch,
        stencil: Option<String>,
    },
    /// `startLine` and `endLine` as the caller counted them.
    NodeSplice {
        id: String,
        start_line: f64,
        end_line: f64,
        replacement: String,
    },
    NodeRemove(Target),
    EdgeAdd(Drawn<EdgeEnd>),
    EdgePatch {
        id: String,
        patch: Drawn<Option<EdgeEnd>>,
    },
    EdgeRemove(Target),
    LineAdd(Drawn<LineEnd>),
    LinePatch {
        id: String,
        patch: Drawn<Option<LineEnd>>,
    },
    LineRemove(String),
    NodeLock {
        target: Target,
        locked: bool,
    },
    EdgeLock {
        target: Target,
        locked: bool,
    },
    Tidy {
        scope: Option<Vec<String>>,
        within: Option<String>,
    },
    /// The group, its members in the order given, and the edges kept among
    /// them when the caller lists them.
    RegionSet {
        within: String,
        nodes: Vec<String>,
        edges: Option<Vec<String>>,
    },
}

impl CanvasOp {
    /// The verb, as a refusal names it.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NodeAdd { .. } => "node.add",
            Self::NodePatch { .. } => "node.patch",
            Self::NodeSplice { .. } => "node.splice",
            Self::NodeRemove(_) => "node.remove",
            Self::EdgeAdd(_) => "edge.add",
            Self::EdgePatch { .. } => "edge.patch",
            Self::EdgeRemove(_) => "edge.remove",
            Self::LineAdd(_) => "line.add",
            Self::LinePatch { .. } => "line.patch",
            Self::LineRemove(_) => "line.remove",
            Self::NodeLock { .. } => "node.lock",
            Self::EdgeLock { .. } => "edge.lock",
            Self::Tidy { .. } => "tidy",
            Self::RegionSet { .. } => "region.set",
        }
    }

    /// Whether a proposal can carry the op (`isProposableOp`): content, which
    /// a lock, a tidy and `region.set` are not.
    const fn proposable(&self) -> bool {
        !matches!(
            self,
            Self::NodeLock { .. }
                | Self::EdgeLock { .. }
                | Self::Tidy { .. }
                | Self::RegionSet { .. }
        )
    }
}

/// Whether the batch changes the document or proposes a change to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasEditMode {
    Apply,
    Propose,
}

/// The workspace, already resolved to its canonical id, the document, the
/// ops in order, the mode the caller gave, the proposal a proposed batch
/// continues and who it is by, and whether a watching page's viewport
/// follows what the batch touched.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasEditInput {
    pub workspace_id: String,
    pub document_id: String,
    pub ops: Vec<CanvasOp>,
    pub mode: Option<CanvasEditMode>,
    pub proposal_id: Option<String>,
    pub author: Option<String>,
    pub follow: bool,
}

/// Where a node the batch positioned without being told ended up.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The batch's answer: what it touched, each kind sorted; where it placed
/// what the caller left unplaced, by id; the board after it, which is the
/// board as it was when the batch was proposed; and the proposal it went
/// into, as the document stores it.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasEditOutput {
    pub document_id: String,
    pub applied: usize,
    pub touched: Touched,
    pub geometry: Vec<Placed>,
    pub snapshot: CanvasSnapshotOutput,
    pub proposed: Option<Value>,
}

/// What this crate does not answer yet, which a binding answers as a pending
/// tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasEditPending {
    /// A text node's size, which a text measurer decides.
    Measurement,
    /// A write the content sync declines: more than one root changed.
    Declined,
    /// What the snapshot of the board after the batch leaves pending: facets
    /// in an order only npm loro's hash map knows, or a text cut inside a
    /// surrogate pair.
    Snapshot(SnapshotPending),
    /// A read or a write this crate's reading of the engine does not hold.
    Undecided,
    /// A stencil, or a facet naming one, in a workspace that keeps a stencil
    /// library document, whose stencils this crate does not compose.
    StencilLibrary,
}

/// The call's answer, or the part of it this crate does not answer yet.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasEditAnswer {
    Edited(Box<CanvasEditOutput>),
    Pending(CanvasEditPending),
}

/// `createCanvasEditTool`'s execute, which only `wb_canvas_edit` calls.
#[derive(Debug, Clone, Copy)]
pub struct CanvasEdit;

/// Why a batch stops before answering.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Halt {
    Refused(Refusal),
    Pending(CanvasEditPending),
}

impl From<Refusal> for Halt {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<Fault> for Halt {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Retired(found) => Self::Refused(Refusal::RetiredStoredShape { found }),
            Fault::Stop(Stop::Refused(refusal)) => Self::Refused(refusal),
            Fault::Stop(Stop::Pending(_)) => Self::Pending(CanvasEditPending::Undecided),
        }
    }
}

const UNDECIDED: Halt = Halt::Pending(CanvasEditPending::Undecided);
const STORED_ORDER: Halt = Halt::Pending(CanvasEditPending::Snapshot(SnapshotPending::StoredOrder));

/// Whether a bucket holds several facets, or a payload of several keys.
fn wide(facets: Option<&whiteboard_model::Map>) -> bool {
    facets.is_some_and(|facets| facets.len() > 1 || facets.iter().any(|(_, v)| holds_wide_map(v)))
}

/// Whether any element of `canvas` holds a [`wide`] bucket.
fn holds_wide_facets(canvas: &SpatialCanvas) -> bool {
    canvas.nodes.iter().any(|node| wide(node.facets.as_ref()))
        || canvas.edges.iter().any(|edge| wide(edge.facets.as_ref()))
        || canvas.lines.iter().flatten().any(|line| wide(line.facets.as_ref()))
}

/// One op refused: where it stands in the batch and why.
pub(crate) fn refused(index: usize, op: &str, detail: String) -> Halt {
    Halt::Refused(Refusal::CanvasEditOpRefused {
        detail,
        op: op.to_owned(),
        op_index: u64::try_from(index).unwrap_or(u64::MAX),
    })
}

impl Operation for CanvasEdit {
    type Input = CanvasEditInput;
    type Output = CanvasEditAnswer;

    const ROW: Row = Row {
        name: "canvasEdit",
        tool: Some("wb_canvas_edit"),
        route: None,
        input: Contract { schema: "canvasEditInputSchema" },
        output: Contract { schema: "canvasEditOutputSchema" },
    };

    async fn execute<P: Ports>(
        ports: &P,
        input: CanvasEditInput,
    ) -> Result<CanvasEditAnswer, Refusal> {
        let _held = ports.lock().lock(&input.workspace_id).await;
        match edit(ports, &input).await {
            Ok(output) => Ok(CanvasEditAnswer::Edited(Box::new(output))),
            Err(Halt::Refused(refusal)) => Err(refusal),
            Err(Halt::Pending(pending)) => Ok(CanvasEditAnswer::Pending(pending)),
        }
    }
}

/// `decideProposing`: an omitted mode proposes a batch every op of which a
/// proposal can carry; an explicit propose refuses the first op it cannot.
fn decide_proposing(input: &CanvasEditInput) -> Result<bool, Halt> {
    match input.mode {
        None => Ok(input.ops.iter().all(CanvasOp::proposable)),
        Some(CanvasEditMode::Apply) => Ok(false),
        Some(CanvasEditMode::Propose) => {
            match input.ops.iter().enumerate().find(|(_, op)| !op.proposable()) {
                Some((index, op)) => {
                    let detail = "a proposal cannot carry this verb: it has no single anchor \
                        to follow, or it changes what it was not asked about, so nobody could \
                        adopt part of it";
                    Err(refused(index, op.name(), detail.to_owned()))
                }
                None => Ok(true),
            }
        }
    }
}

/// The detail a markdown document is refused with.
const NOT_A_CANVAS: &str = "This edits a JSON Canvas, and its only node holds its OKF body. Write its content through `wb_workspace_edit`'s `document.set` op, or a passage of its body through wb_body_edit.";

/// What the document holds before the batch: its canvas, whether it states a
/// kind at all, and its lock sets, read in the TypeScript's order.
struct Loaded {
    canvas: SpatialCanvas,
    kinded: bool,
    node_locks: Vec<String>,
    edge_locks: Vec<String>,
}

fn load(hosted: Hosted<'_>, document_id: &str) -> Result<Loaded, Halt> {
    let read = hosted.read(QueryName::SpatialCanvas, &[])?;
    let canvas = field(&read, "canvas").and_then(canvas_of).ok_or(UNDECIDED)?;
    let kind = match hosted.read(QueryName::DocumentKind, &[])? {
        Value::String(kind) => Some(kind),
        _ => None,
    };
    if let Some(kind) = kind.as_ref().filter(|kind| *kind != "spatial") {
        return Err(Halt::Refused(Refusal::DocumentKindMismatch {
            detail: NOT_A_CANVAS.to_owned(),
            document_id: document_id.to_owned(),
            kind: kind.clone(),
        }));
    }
    Ok(Loaded {
        canvas,
        kinded: kind.is_some(),
        node_locks: ids(hosted.read(QueryName::NodeLocks, &[])?)?,
        edge_locks: ids(hosted.read(QueryName::EdgeLocks, &[])?)?,
    })
}

/// A lock set as the engine answers it: a list of ids.
fn ids(answer: Value) -> Result<Vec<String>, Halt> {
    let Value::Seq(items) = answer else { return Err(UNDECIDED) };
    items
        .into_iter()
        .map(|item| match item {
            Value::String(id) => Ok(id),
            _ => Err(UNDECIDED),
        })
        .collect()
}

/// The document a batch edits, as opened: its record, where it sits, and
/// what it held before the batch.
struct Opened<'a> {
    record: &'a whiteboard_workspace_index::WorkspaceRecord,
    path: &'a str,
    loaded: Loaded,
}

impl Opened<'_> {
    fn hosted<'h>(&'h self, input: &'h CanvasEditInput) -> Hosted<'h> {
        Hosted { record: self.record, document_id: &input.document_id }
    }

    fn located<'l>(&'l self, input: &'l CanvasEditInput) -> save::Located<'l> {
        save::Located { workspace_id: &input.workspace_id, id: &input.document_id, path: self.path }
    }
}

/// The batch decided, stored and told.
async fn edit<P: Ports>(ports: &P, input: &CanvasEditInput) -> Result<CanvasEditOutput, Halt> {
    let proposing = decide_proposing(input)?;
    let ws = input.workspace_id.as_str();
    let peer = ports.mint().peer_id();
    let (bytes, _) = load_record(ports.records(), ws).await.map_err(|e| Refusal::from(&e))?;
    let record = whiteboard_workspace_index::WorkspaceRecord::open_as(&bytes, peer)
        .map_err(|_| UNDECIDED)?;
    let entry = resolve_in(&record, ws, &input.document_id)?;
    let hosted = Hosted { record: &record, document_id: &input.document_id };
    let loaded = load(hosted, &input.document_id)?;
    let opened = Opened { record: &record, path: &entry.path, loaded };
    let vocabulary = Vocabulary::new();
    if vocabulary.reads_library(&input.ops).ok_or(UNDECIDED)? && keeps_library(&record)? {
        return Err(Halt::Pending(CanvasEditPending::StencilLibrary));
    }
    let (board, after) = resolve_batch(input, &vocabulary, &opened.loaded)?;
    if proposing {
        return propose(ports, input, &opened, &board, &after).await;
    }
    commit(ports, input, &opened, &board, &after).await
}

/// Whether the workspace keeps a stencil library document.
fn keeps_library(record: &whiteboard_workspace_index::WorkspaceRecord) -> Result<bool, Halt> {
    let entries = whiteboard_workspace_index::list_documents(record).map_err(|_| UNDECIDED)?;
    Ok(entries.iter().any(|entry| entry.path == STENCIL_LIBRARY_PATH))
}

/// `resolveBatch`: every op run on a working copy of the board, and the
/// canvas that results, judged whole.
fn resolve_batch(
    input: &CanvasEditInput,
    vocabulary: &Vocabulary,
    loaded: &Loaded,
) -> Result<(Board, SpatialCanvas), Halt> {
    let mut board = Board::new(&loaded.canvas, &loaded.node_locks, &loaded.edge_locks);
    for (index, op) in input.ops.iter().enumerate() {
        handlers::apply(&mut board, vocabulary, op, index)?;
        board.refuse_growth(&loaded.canvas, index, op.name())?;
    }
    let after = board.canvas(&loaded.canvas);
    refuse_invalid(&after, input.ops.len())?;
    Ok((board, after))
}

/// The kind an unkinded document is claimed with, before anything else the
/// batch writes.
fn claimed(loaded: &Loaded) -> Vec<whiteboard_model::crdt::Write> {
    save::claim(loaded.kinded).into_iter().collect()
}

/// `commitBatch`: the batch written, stored and told.
async fn commit<P: Ports>(
    ports: &P,
    input: &CanvasEditInput,
    opened: &Opened<'_>,
    board: &Board,
    after: &SpatialCanvas,
) -> Result<CanvasEditOutput, Halt> {
    // What the batch wrote is spelt in its own order; what it loaded, in an
    // order only the store knows when a bucket holds several keys.
    if holds_wide_facets(&opened.loaded.canvas) {
        return Err(STORED_ORDER);
    }
    let locks = (&board.node_locks, &board.edge_locks);
    let snapshot = project_canvas(&input.document_id, after, locks, FacetOrder::Written)
        .map_err(|pending| Halt::Pending(CanvasEditPending::Snapshot(pending)))?;
    let mut writes = claimed(&opened.loaded);
    writes.extend(save::writes(&opened.loaded.canvas, after, board));
    save::store(ports, opened.record, opened.located(input), &writes).await?;
    let touched = board.touched();
    announce(ports, input, &touched).await;
    Ok(CanvasEditOutput {
        document_id: input.document_id.clone(),
        applied: input.ops.len(),
        touched,
        geometry: board.geometry(),
        snapshot,
        proposed: None,
    })
}

/// `commitAsProposal`: the difference the batch would make stored as a
/// proposal, and nobody told, since nothing changed for a watching page;
/// the answer's board is the one as loaded.
async fn propose<P: Ports>(
    ports: &P,
    input: &CanvasEditInput,
    opened: &Opened<'_>,
    board: &Board,
    after: &SpatialCanvas,
) -> Result<CanvasEditOutput, Halt> {
    let loaded = &opened.loaded;
    // The proposal is read back from the store, which spells a bucket of
    // several keys in its own order.
    if holds_wide_facets(after) {
        return Err(STORED_ORDER);
    }
    let changes = propose::changes(&loaded.canvas, after)?;
    if changes.is_empty() {
        let detail = "this batch would change nothing, so there is nothing to propose";
        return Err(refused(input.ops.len().saturating_sub(1), "batch", detail.to_owned()));
    }
    let hosted = opened.hosted(input);
    let held = proposals(hosted)?;
    let continuing = input.proposal_id.as_deref().and_then(|id| proposal::find(&held, id));
    let now = ports.clock().now_iso().map_err(|e| Refusal::from(&e))?;
    let asked =
        proposal::Asked { id: input.proposal_id.as_deref(), author: input.author.as_deref() };
    let stored = proposal::Stored::of(asked, continuing, &held, &now);
    stored.refuse_growth(&held, &changes)?;
    let locks = (&board.node_locks, &board.edge_locks);
    let snapshot = project_canvas(&input.document_id, &loaded.canvas, locks, FacetOrder::Stored)
        .map_err(|pending| Halt::Pending(CanvasEditPending::Snapshot(pending)))?;
    let mut writes = claimed(loaded);
    writes.push(stored.write(changes));
    save::store(ports, opened.record, opened.located(input), &writes).await?;
    let proposed = proposal::find(&proposals(hosted)?, &stored.id).cloned().ok_or(UNDECIDED)?;
    Ok(CanvasEditOutput {
        document_id: input.document_id.clone(),
        applied: 0,
        touched: board.touched(),
        geometry: board.geometry(),
        snapshot,
        proposed: Some(proposed),
    })
}

/// The proposals the document holds, each as the reader answers it.
fn proposals(hosted: Hosted<'_>) -> Result<Vec<Value>, Halt> {
    match hosted.read(QueryName::Proposals, &[])? {
        Value::Seq(held) => Ok(held),
        _ => Err(UNDECIDED),
    }
}

/// The canvas the batch leaves, judged whole: a stored edge whose end names
/// no node refuses every batch, as the TypeScript's parse of it does.
fn refuse_invalid(after: &SpatialCanvas, ops: usize) -> Result<(), Halt> {
    let issues = spatial_canvas_integrity(after);
    if issues.is_empty() {
        return Ok(());
    }
    let said: Vec<String> = issues
        .iter()
        .map(|issue| {
            let path: Vec<String> = issue
                .path
                .iter()
                .map(|step| match step {
                    PathStep::Key(key) => (*key).to_owned(),
                    PathStep::Index(at) => at.to_string(),
                })
                .collect();
            format!("{}: {}", path.join("."), issue.message)
        })
        .collect();
    let detail = format!("the resulting canvas is not valid: {}", said.join("; "));
    Err(refused(ops.saturating_sub(1), "batch", detail))
}

/// `announceEdit`: the activity, then the viewport onto the nodes the batch
/// touched, unless the caller turned following off or no node was touched.
async fn announce<P: Ports>(ports: &P, input: &CanvasEditInput, touched: &Touched) {
    ports.notifier().agent_activity(&AgentActivity {
        workspace_id: input.workspace_id.clone(),
        document_id: input.document_id.clone(),
        touched: touched.clone(),
        summary: summary::of(&input.ops),
    });
    if !input.follow || touched.nodes.is_empty() {
        return;
    }
    let request = ViewportRequest {
        workspace_id: input.workspace_id.clone(),
        document_id: input.document_id.clone(),
        mode: Some(ViewportMode::Fit),
        element_ids: Some(touched.nodes.clone()),
        scroll_x: None,
        scroll_y: None,
        zoom: None,
    };
    ports.notifier().request_viewport(&request).await;
}

#[cfg(test)]
mod tests;
