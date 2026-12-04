//! The in-group packer (`placeWithin`): coordinate-less nodes laid out INSIDE
//! a box, in rows from its top-left, around what the box already holds, and
//! the work it may spend doing so.
//!
//! Each row is walked past whatever crowds the candidate, and when the row is
//! full the next starts under the lowest of what blocked it. Each node's
//! search resumes where the previous one landed. The rects already taken are
//! bucketed by the rows they crowd, so a row reads its neighbours rather than
//! everything; which rects a row reads is what the work meter counts, so the
//! index is the TypeScript's, bucket for bucket.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap};

use whiteboard_det::format::js_number_to_string;

use super::board::GUTTER;

/// `PLACEMENT_WORK_PER_BATCH`: bucket entries read plus walk steps taken,
/// across one batch's placements in groups.
pub(super) const WORK_PER_BATCH: u64 = 10_000_000;
/// `ROW_BUCKET_PX`.
const ROW_BUCKET_PX: f64 = 512.0;
/// `MAX_BUCKETS_PER_RECT`: a rect reaching across more is kept in the list
/// every row reads.
const MAX_BUCKETS_PER_RECT: f64 = 32.0;
/// `Number.MAX_SAFE_INTEGER`.
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A box on the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

/// `overlaps`: the two boxes share area.
pub(super) fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// `PlacementMeter`: the work one batch's placements may spend between
/// them.
pub(super) struct Meter {
    spent: u64,
    limit: u64,
}

impl Meter {
    pub(super) const fn new(limit: u64) -> Self {
        Self { spent: 0, limit }
    }

    /// Records `units` of work; false once the total has passed the limit.
    fn spend(&mut self, units: usize) -> bool {
        self.spent = self.spent.saturating_add(u64::try_from(units).unwrap_or(u64::MAX));
        self.spent <= self.limit
    }
}

/// The rows `[top, bottom]` reaches, or `None` for the list every row reads:
/// a span past the bucket limit, or an index that is no safe integer (past
/// 2^53 an index no longer changes when incremented).
fn bucket_span(top: f64, bottom: f64) -> Option<(f64, f64)> {
    let (first, last) = ((top / ROW_BUCKET_PX).floor(), (bottom / ROW_BUCKET_PX).floor());
    let safe = |n: f64| n.abs() <= SAFE_INTEGER;
    (safe(first) && safe(last) && last - first <= MAX_BUCKETS_PER_RECT).then_some((first, last))
}

/// The buckets of a span, each named by its index's bits. No index is `-0`,
/// since no row and no rect edge sums to it, so the bits name a bucket as a
/// `Map` keys its number. A span reaches at most 33 buckets.
fn buckets_of((first, last): (f64, f64)) -> impl Iterator<Item = u64> {
    (0_u8..=33)
        .map(move |step| first + f64::from(step))
        .take_while(move |at| *at <= last)
        .map(f64::to_bits)
}

/// Indices sorted by their rect's left edge. Which of two rects with one
/// left edge comes first is not observable: the sweep answers the
/// earliest taken of those crowding a candidate whatever order they enter.
fn by_left(mut indices: Vec<usize>, rects: &[Rect]) -> Vec<usize> {
    // `a.x - b.x`: a zero and its negative are a tie, and no left edge is NaN.
    indices.sort_by(|a, b| rects[*a].x.partial_cmp(&rects[*b].x).unwrap_or(Ordering::Equal));
    indices
}

/// `TakenRows`: the rects a box has taken, each in every bucket its
/// gutter-widened vertical extent touches, or in the list every row reads
/// when it reaches past the bucket limit.
#[derive(Default)]
struct Taken {
    rects: Vec<Rect>,
    buckets: BTreeMap<u64, Vec<usize>>,
    tall: Vec<usize>,
}

impl Taken {
    fn add(&mut self, rect: Rect) {
        let index = self.rects.len();
        self.rects.push(rect);
        let Some(span) = bucket_span(rect.y - GUTTER, rect.y + rect.height + GUTTER) else {
            self.tall.push(index);
            return;
        };
        for bucket in buckets_of(span) {
            self.buckets.entry(bucket).or_default().push(index);
        }
    }

    /// The rects crowding a candidate of `size` anywhere in the row at `y`,
    /// as a sweep along it: those of the buckets the row reaches (or of the
    /// whole box, when the row has no bucket) that crowd it vertically,
    /// which does not depend on where along the row a candidate stands. A
    /// rect read in two buckets is entered twice, which answers as once.
    fn row(&self, y: f64, size: (f64, f64)) -> Sweep {
        let every: Vec<usize>;
        let sources: Vec<&[usize]> = match bucket_span(y, y + size.1) {
            None => {
                every = (0..self.rects.len()).collect();
                vec![&every]
            }
            Some(span) => std::iter::once(self.tall.as_slice())
                .chain(
                    buckets_of(span)
                        .filter_map(|bucket| self.buckets.get(&bucket))
                        .map(Vec::as_slice),
                )
                .collect(),
        };
        let read = sources.iter().map(|source| source.len()).sum();
        let crowding = sources.concat().into_iter().filter(|index| {
            let rect = &self.rects[*index];
            y < rect.y + rect.height + GUTTER && rect.y < y + size.1 + GUTTER
        });
        let by_left = by_left(crowding.collect(), &self.rects).into_iter().peekable();
        Sweep { by_left, active: BinaryHeap::new(), width: size.0, read }
    }
}

/// `RowSweep`: one row's crowding rects, answering the EARLIEST taken that
/// crowds a candidate moving only right.
struct Sweep {
    by_left: std::iter::Peekable<std::vec::IntoIter<usize>>,
    active: BinaryHeap<Reverse<usize>>,
    width: f64,
    /// How many bucket entries building this row read.
    read: usize,
}

impl Sweep {
    /// `x` must not decrease between calls.
    fn first_crowding(&mut self, x: f64, rects: &[Rect]) -> Option<Rect> {
        while let Some(next) = self.by_left.next_if(|next| {
            rects[*next].x.partial_cmp(&(x + self.width + GUTTER)) == Some(Ordering::Less)
        }) {
            self.active.push(Reverse(next));
        }
        while let Some(&Reverse(top)) = self.active.peek() {
            let rect = rects[top];
            if x < rect.x + rect.width + GUTTER {
                return Some(rect);
            }
            self.active.pop();
        }
        None
    }
}

/// Where a slot search starts: a row's `y`, the `x` to try first, and, when
/// resuming partway along a row, the lowest bottom seen in it so far.
#[derive(Clone, Copy)]
struct RowCursor {
    y: f64,
    x: f64,
    mid_row: Option<f64>,
}

/// What one row's walk found: a slot and where the next search resumes, or
/// where the row after it starts.
enum Walk {
    Found(Rect, RowCursor),
    Full(f64),
}

/// One row's walk from `row` to `right`; `None` once the meter runs out.
fn walk_row(
    size: (f64, f64),
    taken: &Taken,
    row: RowCursor,
    right: f64,
    meter: &mut Meter,
) -> Option<Walk> {
    let (y, mut x) = (row.y, row.x);
    // Always lowered below by the first step, since a row that is not
    // resumed takes at least one.
    let mut next_row = row.mid_row.unwrap_or(f64::INFINITY);
    let mut row_start = row.mid_row.is_none();
    let mut sweep = taken.row(y, size);
    if !meter.spend(sweep.read) {
        return None;
    }
    while row_start || x + size.0 <= right {
        if !meter.spend(1) {
            return None;
        }
        row_start = false;
        let hit = sweep.first_crowding(x, &taken.rects);
        let below = hit.map_or(y + size.1, |hit| hit.y + hit.height) + GUTTER;
        next_row = next_row.min(below);
        let Some(hit) = hit else {
            let at = Rect { x, y, width: size.0, height: size.1 };
            let resume = RowCursor { y, x: x + size.0 + GUTTER, mid_row: Some(next_row) };
            return Some(Walk::Found(at, resume));
        };
        x = hit.x + hit.width + GUTTER;
    }
    Some(Walk::Full(next_row))
}

/// `placeWithin`: where each of `sizes` goes inside `area`, around
/// `occupied`; `None` once the meter runs out.
pub(super) fn place_within(
    area: &Rect,
    sizes: &[(f64, f64)],
    occupied: &[Rect],
    meter: &mut Meter,
) -> Option<Vec<(f64, f64)>> {
    let mut taken = Taken::default();
    for rect in occupied {
        taken.add(*rect);
    }
    let start = RowCursor { y: area.y + GUTTER, x: area.x + GUTTER, mid_row: None };
    let right = area.x + area.width;
    let mut from = start;
    let mut out = Vec::with_capacity(sizes.len());
    for size in sizes {
        let mut row = from;
        let (at, resume) = loop {
            match walk_row(*size, &taken, row, right, meter)? {
                Walk::Found(at, resume) => break (at, resume),
                Walk::Full(next_row) => row = RowCursor { y: next_row, ..start },
            }
        };
        out.push((at.x, at.y));
        taken.add(at);
        from = resume;
    }
    Some(out)
}

/// Whether a walk along one axis of a box at `edge` advances: the first slot
/// starts a gutter in, and each step adds an extent and then a gutter.
fn steps_from(edge: f64, extent: f64) -> bool {
    let start = edge + GUTTER;
    let next = start + extent + GUTTER;
    // `!==`: a zero is its negative, and NaN is no number's equal.
    let differs = |a: f64, b: f64| a.partial_cmp(&b) != Some(Ordering::Equal);
    differs(next, start) && differs(next + extent + GUTTER, next)
}

/// `unplaceableWithin`: why nothing can be placed inside the group, or
/// `None` when it can.
pub(super) fn unplaceable_within(id: &str, area: &Rect, sizes: &[(f64, f64)]) -> Option<String> {
    let collapses = sizes
        .iter()
        .any(|(width, height)| !steps_from(area.x, *width) || !steps_from(area.y, *height));
    collapses.then(|| {
        format!(
            "group \"{id}\" at ({}, {}) is too far from the origin to place nodes inside it: at that magnitude adding a node's size does not move a coordinate. Give the node explicit x/y, or move the group nearer the origin",
            js_number_to_string(area.x),
            js_number_to_string(area.y)
        )
    })
}

/// `outsideDetail`: why a positioned node cannot go in the group it named,
/// with the way out.
pub(super) fn outside_detail(id: &str, node: (f64, f64), group: (&str, f64, f64)) -> String {
    let mut over = Vec::new();
    if node.0 < group.1 {
        over.push(format!(
            "left edge {} is before the group's {}",
            js_number_to_string(node.0),
            js_number_to_string(group.1)
        ));
    }
    if node.1 < group.2 {
        over.push(format!(
            "top edge {} is above the group's {}",
            js_number_to_string(node.1),
            js_number_to_string(group.2)
        ));
    }
    format!(
        "node \"{id}\" would not be inside \"{}\": {}. The group grows to the right and down but keeps its top-left: move the node, or omit its x/y to have it placed inside",
        group.0,
        over.join(", ")
    )
}

#[cfg(test)]
mod tests;
