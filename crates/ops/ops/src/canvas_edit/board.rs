//! The working copy one batch edits (`CanvasEditSession`): the board's
//! elements and lock sets as loaded, what the batch touched, where it placed
//! what it was not told, and the selectors every op resolves its target by.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use whiteboard_model::frames::frame_holds;
use whiteboard_model::node_content::is_frame;
use whiteboard_model::spatial::{CanvasEdge, CanvasLine, SpatialCanvas, SpatialNode};
use whiteboard_ports::Touched;

use super::placement::{Meter, Rect, WORK_PER_BATCH};
use super::{Halt, Placed, Target, refused};

/// `CANVAS_MAX_NODES`: also how many nodes a batch's patches may reach.
pub(super) const CANVAS_MAX_NODES: usize = 2000;
/// `CANVAS_MAX_EDGES_AND_LINES`.
const CANVAS_MAX_EDGES_AND_LINES: usize = 2000;
/// The gap the cursor leaves between nodes, and below what is there.
pub(super) const GUTTER: f64 = 40.0;
/// How many auto-placed nodes go in a row before the next one wraps.
const COLUMNS: usize = 4;

/// `PlacementCursor`: nodes laid out four to a row below whatever the board
/// held at the first placement, anchored once.
#[derive(Default)]
struct Cursor {
    started: bool,
    base_x: f64,
    x: f64,
    y: f64,
    row_height: f64,
    column: usize,
}

impl Cursor {
    fn next(&mut self, nodes: &[SpatialNode], width: f64, height: f64) -> (f64, f64) {
        if !self.started {
            let (x, y) = bottom_left(nodes);
            (self.base_x, self.x, self.y) = (x, x, y);
            self.started = true;
        }
        let at = (self.x, self.y);
        self.x += width + GUTTER;
        self.row_height = self.row_height.max(height);
        self.column += 1;
        if self.column >= COLUMNS {
            self.x = self.base_x;
            self.y += self.row_height + GUTTER;
            self.row_height = 0.0;
            self.column = 0;
        }
        at
    }
}

/// `contentBottomLeft`: the left of everything, a gutter below its bottom;
/// the origin for an empty board.
fn bottom_left(nodes: &[SpatialNode]) -> (f64, f64) {
    if nodes.is_empty() {
        return (0.0, 0.0);
    }
    let (mut left, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    for node in nodes {
        left = left.min(node.x);
        bottom = bottom.max(node.y + node.height);
    }
    (left, bottom + GUTTER)
}

/// `prevailingWidth`: the commonest width among the boxes that are not
/// frames, the wider on a tie, in the order the widths first appear.
fn prevailing_width(nodes: &[SpatialNode]) -> Option<f64> {
    let mut counts: Vec<(f64, usize)> = Vec::new();
    for node in nodes.iter().filter(|node| !is_frame(node)) {
        match counts
            .iter_mut()
            .find(|(width, _)| width.partial_cmp(&node.width) == Some(Ordering::Equal))
        {
            Some(entry) => entry.1 += 1,
            None => counts.push((node.width, 1)),
        }
    }
    let mut best: Option<(f64, usize)> = None;
    for (width, count) in counts {
        // The widths are distinct, so a count and a width order them wholly.
        let wins = best.is_none_or(|(held, most)| {
            (count, width).partial_cmp(&(most, held)) == Some(Ordering::Greater)
        });
        if wins {
            best = Some((width, count));
        }
    }
    best.map(|(width, _)| width)
}

/// A group this batch put at the cursor: the size it was given (a default is
/// not a choice), and whether it has since been placed around members.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Unplaced {
    pub(super) width: Option<f64>,
    pub(super) height: Option<f64>,
    pub(super) placed: bool,
}

/// A node's box.
pub(super) const fn rect_of(node: &SpatialNode) -> Rect {
    Rect { x: node.x, y: node.y, width: node.width, height: node.height }
}

/// `enclosedBy`: strict containment in a group's box, the group excluded.
pub(super) fn enclosed_by(group: &SpatialNode, node: &SpatialNode) -> bool {
    node.id != group.id && frame_holds(group, node)
}

/// The first `<prefix><n>` nobody has taken.
pub(super) fn mint(taken: &[&str], prefix: &str) -> String {
    (1_u64..=u64::MAX)
        .map(|n| format!("{prefix}{n}"))
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .unwrap_or_default()
}

/// The board one batch edits.
pub(super) struct Board {
    pub(super) nodes: Vec<SpatialNode>,
    pub(super) edges: Vec<CanvasEdge>,
    pub(super) lines: Vec<CanvasLine>,
    pub(super) node_locks: BTreeSet<String>,
    pub(super) edge_locks: BTreeSet<String>,
    /// Read once, off the board as loaded.
    pub(super) prevailing: Option<f64>,
    pub(super) touched_nodes: BTreeSet<String>,
    pub(super) touched_edges: BTreeSet<String>,
    pub(super) touched_lines: BTreeSet<String>,
    placed: Vec<Placed>,
    cursor: Cursor,
    /// Whether the batch has tidied; it tidies at most once.
    pub(super) tidied: bool,
    /// How many nodes the batch's patches have reached between them.
    pub(super) patched: usize,
    /// Groups the batch put at the cursor, by id.
    pub(super) placed_by_cursor: BTreeMap<String, Unplaced>,
    /// How many nodes the batch has placed inside groups.
    pub(super) placed_inside: usize,
    /// What the batch's placements inside groups may still spend.
    pub(super) meter: Meter,
}

impl Board {
    pub(super) fn new(
        canvas: &SpatialCanvas,
        node_locks: &[String],
        edge_locks: &[String],
    ) -> Self {
        Self {
            nodes: canvas.nodes.clone(),
            edges: canvas.edges.clone(),
            lines: canvas.lines.clone().unwrap_or_default(),
            node_locks: node_locks.iter().cloned().collect(),
            edge_locks: edge_locks.iter().cloned().collect(),
            prevailing: prevailing_width(&canvas.nodes),
            touched_nodes: BTreeSet::new(),
            touched_edges: BTreeSet::new(),
            touched_lines: BTreeSet::new(),
            placed: Vec::new(),
            cursor: Cursor::default(),
            tidied: false,
            patched: 0,
            placed_by_cursor: BTreeMap::new(),
            placed_inside: 0,
            meter: Meter::new(WORK_PER_BATCH),
        }
    }

    pub(super) fn node_at(&self, id: &str) -> Option<&SpatialNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub(super) fn edge_at(&self, id: &str) -> Option<&CanvasEdge> {
        self.edges.iter().find(|edge| edge.id == id)
    }

    pub(super) fn line_at(&self, id: &str) -> Option<&CanvasLine> {
        self.lines.iter().find(|line| line.id == id)
    }

    pub(super) fn node_locked(&self, id: &str) -> bool {
        self.node_locks.contains(id)
    }

    pub(super) fn edge_locked(&self, id: &str) -> bool {
        self.edge_locks.contains(id)
    }

    /// The next place on the cursor's walk.
    pub(super) fn next_place(&mut self, width: f64, height: f64) -> (f64, f64) {
        self.cursor.next(&self.nodes, width, height)
    }

    /// Where a node the caller did not place ended up; a later placement of
    /// the same node replaces the earlier one.
    pub(super) fn place(&mut self, placed: Placed) {
        self.placed.retain(|held| held.id != placed.id);
        self.placed.push(placed);
    }

    /// The group `id` names, or the sentence that refuses it.
    pub(super) fn group_named(&self, id: &str) -> Result<&SpatialNode, String> {
        self.node_at(id).filter(|node| is_frame(node)).ok_or_else(|| {
            format!(
                "\"{id}\" is not a group on the canvas; within names one to place inside — to wrap boxes that already exist in a new group, add the group and then region.set"
            )
        })
    }

    /// The ids of the nodes strictly inside `group`, the group excluded.
    fn inside(&self, group: &SpatialNode) -> Vec<String> {
        self.nodes.iter().filter(|node| enclosed_by(group, node)).map(|n| n.id.clone()).collect()
    }

    /// Whether `id` is a group this batch put at the cursor and has not yet
    /// placed around anything.
    pub(super) fn unsettled(&self, id: &str) -> bool {
        self.placed_by_cursor.get(id).is_some_and(|given| !given.placed)
    }

    /// A node replaced by its new self, wherever it stands.
    pub(super) fn replace(&mut self, next: SpatialNode) {
        if let Some(held) = self.nodes.iter_mut().find(|node| node.id == next.id) {
            *held = next;
        }
    }

    /// `nodeTargets`: the node ids one target selects, in canvas order; never
    /// empty.
    pub(super) fn node_targets(&self, target: &Target) -> Result<Vec<String>, String> {
        match target {
            Target::Id(id) if self.node_at(id).is_none() => {
                Err(format!("node \"{id}\" is not on the canvas"))
            }
            Target::Id(id) => Ok(vec![id.clone()]),
            Target::Within(group) => {
                let group = self.group_named(group)?;
                let ids = self.inside(group);
                if ids.is_empty() {
                    return Err(format!("no node is inside \"{}\"", group.id));
                }
                Ok(ids)
            }
            Target::All if self.nodes.is_empty() => Err("the canvas has no nodes".to_owned()),
            Target::All => Ok(self.nodes.iter().map(|node| node.id.clone()).collect()),
        }
    }

    /// `edgeTargets`: the edge ids one target selects, in canvas order; an
    /// edge is inside a group when both its ends are.
    pub(super) fn edge_targets(&self, target: &Target) -> Result<Vec<String>, String> {
        match target {
            Target::Id(id) if self.edge_at(id).is_none() => {
                Err(format!("edge \"{id}\" is not on the canvas"))
            }
            Target::Id(id) => Ok(vec![id.clone()]),
            Target::Within(group) => {
                let group = self.group_named(group)?;
                let inside = self.inside(group);
                let ids: Vec<String> = self
                    .edges
                    .iter()
                    .filter(|edge| {
                        inside.contains(&edge.from.node) && inside.contains(&edge.to.node)
                    })
                    .map(|edge| edge.id.clone())
                    .collect();
                if ids.is_empty() {
                    return Err(format!("no edge has both ends inside \"{}\"", group.id));
                }
                Ok(ids)
            }
            Target::All if self.edges.is_empty() => Err("the canvas has no edges".to_owned()),
            Target::All => Ok(self.edges.iter().map(|edge| edge.id.clone()).collect()),
        }
    }

    /// `refuseCanvasGrowth`: the op that takes the board past a ceiling,
    /// judged against the board as loaded, so a board stored past one still
    /// takes a batch that ends no larger than it began.
    pub(super) fn refuse_growth(
        &self,
        loaded: &SpatialCanvas,
        index: usize,
        op: &str,
    ) -> Result<(), Halt> {
        let grows = |max: usize, before: usize, after: usize| after > max && after > before;
        if grows(CANVAS_MAX_NODES, loaded.nodes.len(), self.nodes.len()) {
            let detail = format!(
                "the canvas would hold {} nodes, past the 2000-node limit for one canvas; remove nodes first, or split the board across canvases",
                self.nodes.len()
            );
            return Err(refused(index, op, detail));
        }
        let before = loaded.edges.len() + loaded.lines.as_ref().map_or(0, Vec::len);
        let routed = self.edges.len() + self.lines.len();
        if grows(CANVAS_MAX_EDGES_AND_LINES, before, routed) {
            let detail = format!(
                "the canvas would hold {routed} edges and lines, past the limit of 2000 edges and lines together for one canvas; remove edges or lines first, or split the board across canvases"
            );
            return Err(refused(index, op, detail));
        }
        Ok(())
    }

    /// The canvas after the batch: what the ops reach, with the envelope
    /// they cannot (the board's own facets and tags) carried over, and no
    /// `lines` when there is no ink.
    pub(super) fn canvas(&self, loaded: &SpatialCanvas) -> SpatialCanvas {
        SpatialCanvas {
            nodes: self.nodes.clone(),
            edges: self.edges.clone(),
            lines: (!self.lines.is_empty()).then(|| self.lines.clone()),
            facets: loaded.facets.clone(),
            tags: loaded.tags.clone(),
        }
    }

    /// What the batch touched, each kind in UTF-16 code unit order.
    pub(super) fn touched(&self) -> Touched {
        let sorted = |set: &BTreeSet<String>| {
            let mut ids: Vec<String> = set.iter().cloned().collect();
            ids.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            ids
        };
        Touched {
            nodes: sorted(&self.touched_nodes),
            edges: sorted(&self.touched_edges),
            lines: sorted(&self.touched_lines),
            comments: Vec::new(),
        }
    }

    /// Where the batch placed what it was not told, by id.
    pub(super) fn geometry(&self) -> Vec<Placed> {
        let mut placed = self.placed.clone();
        placed.sort_by(|a, b| a.id.encode_utf16().cmp(b.id.encode_utf16()));
        placed
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;
    use whiteboard_model::spatial::{NodeResource, SpatialNode};

    use super::{bottom_left, mint, prevailing_width};

    fn node(width: f64, frame: bool) -> SpatialNode {
        let resource = (!frame).then(|| NodeResource {
            mime_type: "application/octet-stream".to_owned(),
            location: Some("a.md".to_owned()),
            ..NodeResource::default()
        });
        SpatialNode { width, height: 10.0, resource, ..SpatialNode::default() }
    }

    #[test]
    fn the_prevailing_width_is_the_commonest_the_wider_on_a_tie_and_frames_have_no_vote() {
        assert_eq!(prevailing_width(&[]), None);
        assert_eq!(prevailing_width(&[node(500.0, true)]), None);
        let tied = [node(100.0, false), node(200.0, false)];
        assert_eq!(prevailing_width(&tied), Some(200.0));
        let tied = [node(200.0, false), node(100.0, false)];
        assert_eq!(prevailing_width(&tied), Some(200.0));
        let most = [node(100.0, false), node(300.0, false), node(100.0, false), node(9.0, true)];
        assert_eq!(prevailing_width(&most), Some(100.0));
        let late = [node(300.0, false), node(100.0, false), node(100.0, false)];
        assert_eq!(prevailing_width(&late), Some(100.0));
    }

    #[test]
    fn the_cursor_starts_a_gutter_below_everything_and_at_its_left() {
        assert_eq!(bottom_left(&[]), (0.0, 0.0));
        let mut low = node(5.0, true);
        (low.x, low.y) = (-30.0, 100.0);
        let mut left = node(5.0, true);
        (left.x, left.y) = (-50.0, 0.0);
        assert_eq!(bottom_left(&[left, low]), (-50.0, 150.0));
    }

    #[test]
    fn a_minted_id_is_the_first_nobody_took() {
        assert_eq!(mint(&[], "n"), "n1");
        assert_eq!(mint(&["n1", "n3"], "n"), "n2");
        assert_eq!(mint(&["e1", "e2"], "e"), "e3");
    }
}
