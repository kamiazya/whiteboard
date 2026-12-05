//! The snapshot's opt-in `layout`: the canvas laid out as the daemon's
//! `layoutSceneDigest` lays it out (the core's `scene-digest` query over a
//! request of the canvas alone, the light theme, the clean style, no file node
//! drawn open), measured in the faces the `FontSupply` port holds, and the
//! digest of what it drew.
//!
//! What the core refuses is answered as the TypeScript answers it: a digest
//! that derived nothing and says so. What the shim decides with what this
//! crate cannot see is pending: a request within reach of its cap, whose text
//! carries the handle the faces were registered under, and a fence, whose
//! tokens the host's tokeniser answers and no port carries.

use whiteboard_canvas_render::comments::CommentOptions;
use whiteboard_canvas_render::compose_canvas::{LayoutOptions, RenderStyle, layout_spatial_canvas};
use whiteboard_canvas_render::compose_node::BodySeams;
use whiteboard_canvas_render::font_measure::FontTableMeasurer;
use whiteboard_canvas_render::measure::FontStyle;
use whiteboard_canvas_render::references::{Expansion, ReferenceWire, WireHost};
use whiteboard_canvas_render::scene_digest::{SceneDigest, scene_digest};
use whiteboard_canvas_render::theme::mode::SpatialThemeMode;
use whiteboard_canvas_render::theme::spatial_theme::create_spatial_theme;
use whiteboard_canvas_render::theme::tokens::theme_table;
use whiteboard_det::format::js_number_to_string;
use whiteboard_model::Value;
use whiteboard_model::canvas_value::canvas_of;
use whiteboard_model::spatial::SpatialCanvas;
use whiteboard_plugin_visual::host::{THEMES, visual_registry};
use whiteboard_plugin_visual::render::StencilBadge;
use whiteboard_ports::FontFace;
use whiteboard_scene::{BoundingBox, NodeDecoration};

use super::SnapshotPending;

/// The longest request text the shim sends, in UTF-16 units: the query
/// entry's `maxBytes` (`crates/input-caps.json`), which it holds the text's
/// `length` to.
const REQUEST_MAX_UNITS: usize = 8 * 1024 * 1024;

/// What a request holds beside its canvas, at most: the measurer by its
/// handle, the mode, the expansion and the query, with room to spare.
const REQUEST_RESERVE: usize = 64 * 1024;

/// The deepest a wire nests before the shim refuses it (`WIRE_DEPTH`).
const WIRE_DEPTH: usize = 100;

/// The most nodes, edges and lines a request's canvas may hold.
const MAX_ELEMENTS: usize = 4096;

/// The most bytes a request's bodies may hold together.
const MAX_BODY_BYTES: usize = 3 * 1024 * 1024;

/// The units `JSON.stringify` writes `text` in, quoted.
fn quoted(text: &str) -> usize {
    text.chars().fold(2, |sum, c| {
        sum + match c {
            '"' | '\\' | '\u{8}' | '\t' | '\n' | '\u{c}' | '\r' => 2,
            c if u32::from(c) < 0x20 => 6,
            c => c.len_utf16(),
        }
    })
}

/// A number as the compact wire spells it: a safe integer other than `-0` as
/// itself, anything else as `["f", <16 hex digits>]`.
fn number_units(n: f64) -> usize {
    let safe = n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0;
    if safe && !(n == 0.0 && n.is_sign_negative()) { js_number_to_string(n).len() } else { 24 }
}

/// The units the compact wire of `value` takes as `JSON.stringify` writes it,
/// or `None` for a collection nested past what the wire carries. `depth` is
/// where it sits in the request, the request itself at 0.
fn wire_units(value: &Value, depth: usize) -> Option<usize> {
    let inner = |item: &Value| wire_units(item, depth + 1);
    match value {
        Value::Null | Value::Bool(true) => Some(4),
        Value::Bool(false) => Some(5),
        Value::String(text) => Some(quoted(text)),
        Value::Number(n) => Some(number_units(*n)),
        Value::BigInt(digits) => Some(8 + digits.len()),
        Value::Seq(items) if depth <= WIRE_DEPTH => {
            items.iter().try_fold(5, |sum, item| Some(sum + 1 + inner(item)?))
        }
        Value::Map(entries) if depth <= WIRE_DEPTH => entries
            .iter()
            .try_fold(5, |sum, (key, item)| Some(sum + 2 + quoted(key) + inner(item)?)),
        Value::Seq(_) | Value::Map(_) => None,
    }
}

/// What a layout says of a board beside its snapshot: the digest of the
/// scene it drew, but its nodes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SnapshotLayout {
    /// The nodes whose content does not fit their box, in the digest's order.
    pub overflowing: Vec<String>,
    pub overlaps: Vec<[String; 2]>,
    /// Each strict containment as `(parent, child)`.
    pub containment: Vec<(String, String)>,
    pub clusters: Vec<Vec<String>>,
    /// Each free region as `[x, y, w, h]`.
    pub free_regions: Vec<[f64; 4]>,
    /// A guard cut a derivation short, or the core refused the layout.
    pub partial: bool,
}

impl From<SceneDigest> for SnapshotLayout {
    fn from(digest: SceneDigest) -> Self {
        Self {
            overflowing: digest.nodes.into_iter().filter(|n| n.overflows).map(|n| n.id).collect(),
            overlaps: digest.overlaps,
            containment: digest.containment.into_iter().map(|c| (c.parent, c.child)).collect(),
            clusters: digest.clusters,
            free_regions: digest.free_regions.iter().map(|b| [b.x, b.y, b.w, b.h]).collect(),
            partial: digest.partial,
        }
    }
}

/// What the TypeScript answers for a layout the core refused: nothing
/// derived, and a digest that says so.
fn refused() -> SnapshotLayout {
    SnapshotLayout { partial: true, ..SnapshotLayout::default() }
}

/// Past the core's caps on a canvas request: its elements, or its bodies'
/// bytes together.
fn past_caps(canvas: &SpatialCanvas) -> bool {
    let lines = canvas.lines.as_ref().map_or(0, Vec::len);
    let bodies = canvas
        .nodes
        .iter()
        .filter_map(|node| node.resource.as_ref()?.content.as_ref())
        .map(String::len)
        .sum::<usize>();
    canvas.nodes.len() + canvas.edges.len() + lines > MAX_ELEMENTS || bodies > MAX_BODY_BYTES
}

/// The measurer over every face the reader reads: a face it cannot read is
/// dropped, as the core's registration drops one, and with none it measures
/// by the constant-ratio estimate.
fn measurer(faces: &[FontFace]) -> FontTableMeasurer<'_> {
    faces.iter().fold(FontTableMeasurer::new(), |measurer, face| {
        let style = if face.italic { FontStyle::Italic } else { FontStyle::Normal };
        measurer.clone().with_face(&face.family, face.bold, style, &face.bytes).unwrap_or(measurer)
    })
}

/// Every box the digest names is finite: a digest naming one that is not is
/// refused by the core, since its text would write it as `null`.
fn finite(digest: &SceneDigest) -> bool {
    let finite = |b: &BoundingBox| [b.x, b.y, b.w, b.h].iter().all(|n| n.is_finite());
    digest.nodes.iter().all(|node| finite(&node.bbox)) && digest.free_regions.iter().all(finite)
}

/// The digest of `canvas` laid out over `faces`, or what this crate leaves
/// pending of it.
pub(super) fn digest(
    faces: &[FontFace],
    canvas: &Value,
) -> Result<SnapshotLayout, SnapshotPending> {
    let units = wire_units(canvas, 1).ok_or(SnapshotPending::LayoutRequest)?;
    if units > REQUEST_MAX_UNITS {
        return Ok(refused());
    }
    if units + REQUEST_RESERVE > REQUEST_MAX_UNITS {
        return Err(SnapshotPending::LayoutRequest);
    }
    let canvas = canvas_of(canvas).ok_or(SnapshotPending::UndecidedRead)?;
    if past_caps(&canvas) {
        return Ok(refused());
    }
    laid_out(faces, &canvas)
}

/// Lays an admitted canvas out the way the snapshot's request asks: light
/// theme, clean style, no references, a fence's tokens left to the host.
fn laid_out(faces: &[FontFace], canvas: &SpatialCanvas) -> Result<SnapshotLayout, SnapshotPending> {
    let (Ok(registry), Some(themes)) = (visual_registry(), theme_table("visual", THEMES)) else {
        return Err(SnapshotPending::UndecidedRead);
    };
    let measure = measurer(faces);
    let appearance = create_spatial_theme(SpatialThemeMode::Light, None);
    let wire = ReferenceWire::default();
    let host = WireHost::new(&wire, Expansion::Every(false));
    let badge = StencilBadge { registry: &registry };
    let decorations: [&dyn NodeDecoration; 1] = [&badge];
    // The request names no family, so a theme's is never declared.
    let held = |_: &str| false;
    let options = LayoutOptions {
        measure: &measure,
        appearance: &appearance,
        geometry: None,
        style: RenderStyle::Clean,
        themes: &themes,
        font_available: Some(&held),
        registry: &registry,
        decorations: &decorations,
        tag_library: None,
        suppressed: &[],
        locked: &[],
        side_overrides: None,
        host: &host,
        comments: CommentOptions::default(),
        proposals: &[],
        content_cache: None,
        fragment_table_reads: None,
        body: BodySeams {
            inline: &host,
            highlight: Some(&host),
            math: None,
            diagram: None,
            embeds: Some(&host),
        },
        budget: None,
        embed_path: &[],
    };
    let laid = layout_spatial_canvas(canvas, &options);
    if !host.needs().is_empty() {
        return Err(SnapshotPending::Fences);
    }
    Ok(scene_digest(&laid.scene).ok().filter(finite).map_or_else(refused, SnapshotLayout::from))
}

#[cfg(test)]
mod tests;
