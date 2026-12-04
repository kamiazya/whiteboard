//! What an op's facets bucket is judged by and what a stencil dresses a node
//! in (`facetWriterFor`, `dressWithStencil`, `applyStencil`): the bundled
//! visual registry, built once a batch and only when an op asks for it, and
//! the bundled stencils' own facets and colour.
//!
//! A workspace that keeps a stencil library of its own composes it beside the
//! registry; a batch that would read one there is left pending before this is
//! asked ([`Vocabulary::reads_library`]).

use std::cell::OnceCell;

use whiteboard_facet_engine::plugin_manifest::{AssetKind, FacetTarget};
use whiteboard_facet_engine::registry::Registry;
use whiteboard_model::canvas_value::color_of;
use whiteboard_model::spatial::{CanvasColor, SpatialNode};
use whiteboard_model::{Map, Value, json};
use whiteboard_plugin_visual::host::{STENCILS, visual_registry};
use whiteboard_plugin_visual::read::{VISUAL_STENCIL_KEY, node_stencil};

use super::handlers::Stop;
use super::{CanvasEditPending, CanvasOp};
use crate::content::{field, holds_wide_map};
use crate::facet_set::judge::{judge, writes_a_stencil};

const UNDECIDED: Stop = Stop::Pending(CanvasEditPending::Undecided);

/// The registry and the stencil table one batch reads, each built when first
/// asked for.
pub(super) struct Vocabulary {
    registry: OnceCell<Option<Registry>>,
    /// The stencil assets by bare name, as JSON text.
    stencils: &'static str,
    table: OnceCell<Option<Value>>,
}

/// The bucket an op carries, if it carries one.
fn bucket_of(op: &CanvasOp) -> Option<&Map> {
    match op {
        CanvasOp::NodeAdd { node, .. } => node.facets.as_ref(),
        CanvasOp::EdgeAdd(drawn) => drawn.dressing.facets.as_ref(),
        CanvasOp::EdgePatch { patch, .. } => patch.dressing.facets.as_ref(),
        CanvasOp::LineAdd(drawn) => drawn.dressing.facets.as_ref(),
        CanvasOp::LinePatch { patch, .. } => patch.dressing.facets.as_ref(),
        _ => None,
    }
}

/// `{ ...into, ...from }`: a key already there keeps its place and takes the
/// new value, a new one follows.
fn spread(into: &mut Map, from: Map) {
    for (key, value) in from {
        match into.iter_mut().find(|(held, _)| *held == key) {
            Some(entry) => entry.1 = value,
            None => into.push((key, value)),
        }
    }
}

fn entries(value: Option<&Value>) -> Map {
    match value {
        Some(Value::Map(entries)) => entries.clone(),
        _ => Map::new(),
    }
}

impl Vocabulary {
    pub(super) const fn new() -> Self {
        Self::over(STENCILS)
    }

    /// A vocabulary whose stencils are `stencils`, the bundled registry's ids.
    pub(super) const fn over(stencils: &'static str) -> Self {
        Self { registry: OnceCell::new(), stencils, table: OnceCell::new() }
    }

    fn registry(&self) -> Option<&Registry> {
        self.registry.get_or_init(|| visual_registry().ok()).as_ref()
    }

    /// Whether the batch reads the workspace's stencil library
    /// (`resolveEditWriter`): an op naming a stencil, or a bucket writing a
    /// facet that takes one.
    pub(super) fn reads_library(&self, ops: &[CanvasOp]) -> Option<bool> {
        let names = |op: &CanvasOp| {
            matches!(
                op,
                CanvasOp::NodeAdd { stencil: Some(_), .. }
                    | CanvasOp::NodePatch { stencil: Some(_), .. }
            )
        };
        if ops.iter().any(names) {
            return Some(true);
        }
        let mut buckets = ops.iter().filter_map(bucket_of).peekable();
        if buckets.peek().is_none() {
            return Some(false);
        }
        let registry = self.registry()?;
        Some(buckets.any(|bucket| writes_a_stencil(registry, bucket)))
    }

    /// A bucket as it is stored once judged (`checkedFacets`): the payloads
    /// as their schemas parsed them, an emptied bucket none at all.
    pub(super) fn checked(&self, bucket: &Map, target: FacetTarget) -> Result<Option<Map>, Stop> {
        let registry = self.registry().ok_or(UNDECIDED)?;
        let writes = judge(registry, target, bucket).map_err(|e| Stop::Refused(e.message()))?;
        // A payload its schema parsed into several keys is spelt in the
        // order the schema writes them, which this crate does not hold.
        if writes.sets.iter().any(|(_, payload)| holds_wide_map(payload)) {
            return Err(UNDECIDED);
        }
        Ok((!writes.sets.is_empty()).then_some(writes.sets))
    }

    /// The bucket a draft stores (`withCheckedFacets`): none when it gave none.
    pub(super) fn drafted(
        &self,
        bucket: Option<&Map>,
        target: FacetTarget,
    ) -> Result<Option<Map>, Stop> {
        Ok(bucket.map(|bucket| self.checked(bucket, target)).transpose()?.flatten())
    }

    /// `dressWithStencil`: `node` in the stencil `id`, a colour the op named
    /// winning; no stencil, the node as it is.
    pub(super) fn dress(
        &self,
        node: SpatialNode,
        stencil: Option<&str>,
        named: Option<&CanvasColor>,
    ) -> Result<SpatialNode, Stop> {
        let Some(id) = stencil else { return Ok(node) };
        let registry = self.registry().ok_or(UNDECIDED)?;
        let Some(asset) = self.asset(id) else {
            let registered = registry.registered(AssetKind::Stencils).join(", ");
            return Err(Stop::Refused(format!(
                "no stencil \"{id}\" is registered \u{2014} registered: {registered}"
            )));
        };
        let worn = node_stencil(node.facets.as_ref(), registry).and_then(|worn| self.asset(&worn));
        let mut next = applied(node, id, asset, worn);
        if let Some(color) = named {
            next.color = Some(color.clone());
        }
        Ok(next)
    }

    /// A registered stencil's asset (`stencilAsset`): `visual.<name>`.
    fn asset(&self, id: &str) -> Option<&Value> {
        let name = id.strip_prefix("visual.")?;
        let table = self.table.get_or_init(|| json::parse(self.stencils).ok()).as_ref()?;
        field(table, name)
    }
}

/// `applyStencil`: the facets the stencil it wore set taken off, the new
/// stencil's laid on and the stencil named; its colour the new stencil's, or
/// none where only the old one gave it one.
fn applied(node: SpatialNode, id: &str, asset: &Value, worn: Option<&Value>) -> SpatialNode {
    let worn_keys = entries(worn.and_then(|worn| field(worn, "facets")));
    let held = |key: &String| key == VISUAL_STENCIL_KEY || worn_keys.iter().any(|(k, _)| k == key);
    let mut facets: Map = node.facets.clone().unwrap_or_default();
    facets.retain(|(key, _)| !held(key));
    spread(&mut facets, entries(field(asset, "facets")));
    let named = vec![("stencil".to_owned(), Value::String(id.to_owned()))];
    spread(&mut facets, vec![(VISUAL_STENCIL_KEY.to_owned(), Value::Map(named))]);
    let mut next = SpatialNode { facets: Some(facets), ..node };
    if let Some(color) = field(asset, "color").and_then(color_of) {
        next.color = Some(color);
    } else if worn.and_then(|worn| field(worn, "color")).is_some() {
        next.color = None;
    }
    next
}

#[cfg(test)]
mod tests;
