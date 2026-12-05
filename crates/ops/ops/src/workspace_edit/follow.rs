//! A move's follow pass (`followReferencesAfterRename`): the aliases the move
//! retires and what each now reads (`movesForPathChange` and
//! `planReferenceRewrite`), and every document whose references, read as the
//! facts cache reads them, name one, rewritten
//! (`planDocumentReferenceRewrite`) and kept as a session's save keeps it.

use std::collections::BTreeMap;

use whiteboard_model::Value;
use whiteboard_model::crdt::{Write, WriterName};
use whiteboard_ports::{Clock, DocumentWritten, IdMint};
use whiteboard_reference_graph::{
    DocumentEdit, RawReference, extract_content_facts, plan_document_reference_rewrite,
};
use whiteboard_workspace_index::document_path::{is_self_or_descendant, rebase_path};
use whiteboard_workspace_index::{DocumentEntry, list_documents};

use super::{Batch, Halt, Told};
use crate::Ports;
use crate::content::read_loaded;
use crate::document_get::engine::Hosted;
use crate::document_save::save_batch;

/// What a move of `from` to `to` (the caller has held that they differ)
/// rewrites each old alias to: every document the move carried, at its
/// rebased path, but an old path that spells a live document's id, which
/// resolves to that document whoever's path it is, and a new path that
/// spells one falls back to the moved document's own id.
pub(super) fn plan(before: &[DocumentEntry], from: &str, to: &str) -> BTreeMap<String, String> {
    let live = |alias: &str| before.iter().any(|entry| entry.document_id == alias);
    before
        .iter()
        .filter(|entry| is_self_or_descendant(&entry.path, from))
        .filter(|entry| !live(&entry.path))
        .map(|entry| {
            let rebased = rebase_path(&entry.path, from, to);
            let target = if live(&rebased) { entry.document_id.clone() } else { rebased };
            (entry.path.clone(), target)
        })
        .collect()
}

/// The documents the pass rewrote, in listing order, their writes left in the
/// batch's copy of the record and each told to the keeper once stored. A
/// document whose content this crate does not read leaves the pass
/// undecided, even where the TypeScript's plan was empty and it read
/// nothing; so does an edit to a board, and a body the rewrite would carry
/// past its ceiling (which the TypeScript reports as failed).
pub(super) fn follow<P: Ports>(
    ports: &P,
    batch: &mut Batch<'_>,
    before: &[DocumentEntry],
    from: &str,
    to: &str,
) -> Result<Vec<String>, Halt> {
    let plan = plan(before, from, to);
    let after = list_documents(&batch.record).map_err(|_| Halt::Pending)?;
    let mut rewritten = Vec::new();
    for entry in &after {
        let hosted = Hosted { record: &batch.record, document_id: &entry.document_id };
        let edit = read_loaded(hosted, entry, |loaded| {
            let facts = extract_content_facts(loaded);
            let named = facts.refs.iter().any(|reference| plan.contains_key(target_of(reference)));
            named.then(|| plan_document_reference_rewrite(&loaded.content, &plan))
        })
        .map_err(|_| Halt::Pending)?;
        match edit {
            None | Some(Ok(None)) => {}
            Some(Ok(Some(DocumentEdit::MarkdownBody(body)))) => {
                keep_body(ports, batch, entry, body)?;
                rewritten.push(entry.document_id.clone());
            }
            Some(Ok(Some(_)) | Err(_)) => return Err(Halt::Pending),
        }
    }
    Ok(rewritten)
}

/// The rewritten body written as `writeMarkdownBody` writes it and kept as
/// the document's content, the keeper told once the batch is stored.
fn keep_body<P: Ports>(
    ports: &P,
    batch: &mut Batch<'_>,
    entry: &DocumentEntry,
    body: String,
) -> Result<(), Halt> {
    let args = Value::Map(vec![("body".to_owned(), Value::String(body))]);
    let writes = [Write { op: WriterName::WriteMarkdownBody, args }];
    let now_ms = ports.clock().now_ms();
    save_batch(&batch.record, ports.mint().peer_id(), now_ms, &entry.document_id, &writes)
        .map_err(|_| Halt::Pending)?;
    batch.told.push(Told::Written(DocumentWritten {
        workspace_id: batch.workspace_id.to_owned(),
        document_id: entry.document_id.clone(),
        path: entry.path.clone(),
    }));
    Ok(())
}

fn target_of(reference: &RawReference) -> &str {
    match reference {
        RawReference::Wikilink { target, .. } | RawReference::Node { target, .. } => target,
    }
}
