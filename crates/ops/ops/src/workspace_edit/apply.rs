//! One op applied to the batch's copy of the record, as the tool's handler
//! for it applies it: a folder named through the index, a document moved and
//! renamed (`wbDocumentMove`, then the index's name), a spatial document
//! created, a body or a delete refused, and what is not answered yet left
//! pending.

use whiteboard_api_contracts::Refusal;
use whiteboard_codec::okf::has_frontmatter;
use whiteboard_ports::DocumentMoved;
use whiteboard_workspace_index::display_name::js_trim;
use whiteboard_workspace_index::{
    MoveDocument, SetDocumentName, SetFolderName, list_documents, move_document,
    refuse_deleting_descendants, resolve_document_by_id, set_document_name_of, set_folder_name_of,
};

use super::{AppliedOp, Batch, Halt, Told, WorkspaceOp, create, follow, refused};
use crate::Ports;

/// The stage `parseOkf` refuses a text with no frontmatter fence at, and the
/// words the core's shim (`packages/core-wasm/src/okf.ts`) gives it, since
/// the core reports the refusal without prose.
const NO_FENCE_STAGE: &str = "frontmatter-schema";
const NO_FENCE: &str = "document does not start with a --- frontmatter block. A minimal OKF document is `---`, a `type:` line, `---`, then the body";

/// The op applied, or why the batch stops at it.
pub(super) fn apply<P: Ports>(
    ports: &P,
    batch: &mut Batch<'_>,
    op: &WorkspaceOp,
) -> Result<AppliedOp, Halt> {
    let name = op.name();
    let row = |document_id: Option<&String>, path: String, followed: Vec<String>| AppliedOp {
        op: name,
        document_id: document_id.cloned(),
        path,
        followed,
    };
    match op {
        WorkspaceOp::CreateSpatial { path, name: given } => {
            let (document_id, path) = create::spatial(ports, batch, path, given.as_deref())?;
            Ok(row(Some(&document_id), path, Vec::new()))
        }
        WorkspaceOp::Move { document_id, path, name: given } => {
            let (path, followed) =
                moved(ports, batch, document_id, path.as_deref(), given.as_deref())?;
            Ok(row(Some(document_id), path, followed))
        }
        WorkspaceOp::FolderRename { path, name: given } => {
            let input =
                SetFolderName { workspace_id: batch.workspace_id, path, name: given.as_deref() };
            set_folder_name_of(&batch.record, &input).map_err(refused::of)?;
            Ok(row(None, path.clone(), Vec::new()))
        }
        WorkspaceOp::Set { document_id, markdown } => Err(set(batch, document_id, markdown)),
        // A delete evacuates the document into a blob before it removes it,
        // and no port here holds blobs: what it refuses first is answered.
        WorkspaceOp::Delete { document_id } => {
            let path = located(batch, document_id)?;
            refuse_deleting_descendants(&batch.record, &path).map_err(refused::of)?;
            Err(Halt::Pending)
        }
        WorkspaceOp::CreateMarkdown => Err(Halt::Pending),
    }
}

/// `document.set` as far as it refuses: a document the workspace does not
/// hold, then a text with no frontmatter fence. A text that opens with one is
/// a write, left pending.
fn set(batch: &Batch<'_>, document_id: &str, markdown: &str) -> Halt {
    if let Err(halt) = located(batch, document_id) {
        return halt;
    }
    if has_frontmatter(markdown) {
        return Halt::Pending;
    }
    Halt::Refused(Refusal::OkfParseFailed {
        stage: NO_FENCE_STAGE.to_owned(),
        message: NO_FENCE.to_owned(),
        detail: String::new(),
    })
}

/// The path of the document `document_id` names, refused as the tool refuses
/// a document the workspace does not hold.
fn located(batch: &Batch<'_>, document_id: &str) -> Result<String, Halt> {
    match resolve_document_by_id(&batch.record, document_id) {
        Ok(Some(entry)) => Ok(entry.path),
        Ok(None) => Err(not_found(batch, document_id)),
        Err(_) => Err(Halt::Pending),
    }
}

fn not_found(batch: &Batch<'_>, document_id: &str) -> Halt {
    Halt::Refused(Refusal::DocumentNotFound {
        document_id: document_id.to_owned(),
        workspace_id: batch.workspace_id.to_owned(),
    })
}

/// `document.move`: the move first, when the op names a path, then the
/// rename, when it names a name; a name refused after the move leaves the
/// move standing, as the TypeScript's does. The path the document holds
/// after, and the documents the move's follow pass rewrote.
fn moved<P: Ports>(
    ports: &P,
    batch: &mut Batch<'_>,
    document_id: &str,
    to: Option<&str>,
    name: Option<&str>,
) -> Result<(String, Vec<String>), Halt> {
    let (path, followed) = match (to, name) {
        (None, None) => return Err(Halt::Refused(Refusal::DocumentMoveNeedsTarget)),
        (Some(to), _) => moved_to(ports, batch, document_id, to)?,
        (None, Some(_)) => (located(batch, document_id)?, Vec::new()),
    };
    if let Some(name) = name {
        // Blank means no name, the normalisation a create applies.
        let name = js_trim(name);
        let input = SetDocumentName {
            workspace_id: batch.workspace_id,
            document_id,
            name: (!name.is_empty()).then_some(name),
        };
        set_document_name_of(&batch.record, &input).map_err(refused::of)?;
    }
    Ok((path, followed))
}

/// `wbDocumentMove`: the listing before the move, the move, and the follow
/// pass over the references other documents wrote to the old paths.
fn moved_to<P: Ports>(
    ports: &P,
    batch: &mut Batch<'_>,
    document_id: &str,
    to: &str,
) -> Result<(String, Vec<String>), Halt> {
    let before = list_documents(&batch.record).map_err(|_| Halt::Pending)?;
    let Some(entry) = before.iter().find(|entry| entry.document_id == document_id) else {
        return Err(not_found(batch, document_id));
    };
    if entry.path == to {
        return Ok((to.to_owned(), Vec::new()));
    }
    let input = MoveDocument { workspace_id: batch.workspace_id, from: &entry.path, to };
    move_document(&batch.record, &input).map_err(refused::of)?;
    batch.told.push(Told::Moved(DocumentMoved {
        workspace_id: batch.workspace_id.to_owned(),
        from: entry.path.clone(),
        to: to.to_owned(),
    }));
    let followed = follow::follow(ports, batch, &before, &entry.path, to)?;
    Ok((to.to_owned(), followed))
}
