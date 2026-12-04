//! What a batch writes (`commitBatch`), and the write kept: the kind an
//! unkinded document is claimed with (which a proposal writes too), every
//! node's and every edge's lock as the batch left it, then the canvas
//! reconciled against what was loaded, applied to a copy of the document and
//! stored as the content its node holds.

use whiteboard_api_contracts::Refusal;
use whiteboard_model::Value;
use whiteboard_model::canvas_value::canvas_value;
use whiteboard_model::crdt::{Write, WriterName};
use whiteboard_model::spatial::SpatialCanvas;
use whiteboard_ports::{Clock, DocumentWritten, IdMint, WorkspaceRecordStore, WriteObserver};
use whiteboard_workspace_index::WorkspaceRecord;

use super::board::Board;
use super::{CanvasEditPending, Halt};
use crate::Ports;
use crate::document_save::save_batch;

/// Which document is written, and where it sits.
pub(super) struct Located<'a> {
    pub(super) workspace_id: &'a str,
    pub(super) id: &'a str,
    pub(super) path: &'a str,
}

fn lock(op: WriterName, id: &str, locked: bool) -> Write {
    let args = vec![
        ("id".to_owned(), Value::String(id.to_owned())),
        ("locked".to_owned(), Value::Bool(locked)),
    ];
    Write { op, args: Value::Map(args) }
}

/// `claimSpatialDocument`'s write: the kind a document that states none is
/// claimed with.
pub(super) fn claim(kinded: bool) -> Option<Write> {
    let kind = vec![("kind".to_owned(), Value::String("spatial".to_owned()))];
    (!kinded).then_some(Write { op: WriterName::WriteDocumentKind, args: Value::Map(kind) })
}

/// The batch's writes after the claim, in the order the TypeScript's
/// session takes them: every lock, then the canvas reconciled.
pub(super) fn writes(loaded: &SpatialCanvas, after: &SpatialCanvas, board: &Board) -> Vec<Write> {
    let mut writes = Vec::new();
    for node in &after.nodes {
        writes.push(lock(WriterName::SetNodeLock, &node.id, board.node_locked(&node.id)));
    }
    for edge in &after.edges {
        writes.push(lock(WriterName::SetEdgeLock, &edge.id, board.edge_locked(&edge.id)));
    }
    let canvases =
        vec![("prev".to_owned(), canvas_value(loaded)), ("next".to_owned(), canvas_value(after))];
    writes.push(Write { op: WriterName::ReconcileSpatialCanvas, args: Value::Map(canvases) });
    writes
}

/// The writes kept, and the keeper told; a write the content sync declines
/// is pending, with nothing stored.
pub(super) async fn store<P: Ports>(
    ports: &P,
    record: &WorkspaceRecord,
    document: Located<'_>,
    writes: &[Write],
) -> Result<(), Halt> {
    let peer = ports.mint().peer_id();
    let update = save_batch(record, peer, ports.clock().now_ms(), document.id, writes)
        .map_err(|_| Halt::Pending(CanvasEditPending::Declined))?;
    if let Some(update) = update {
        ports
            .records()
            .append(document.workspace_id, &update)
            .await
            .map_err(|e| Halt::Refused(Refusal::from(&e)))?;
    }
    let told = DocumentWritten {
        workspace_id: document.workspace_id.to_owned(),
        document_id: document.id.to_owned(),
        path: document.path.to_owned(),
    };
    ports.observer().document_written(&told).await;
    Ok(())
}
