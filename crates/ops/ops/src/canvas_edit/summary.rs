//! The line a watching person reads for a batch (`summarizeOps`): each tally
//! the ops earned, in the order a summary reads, counted from the ops rather
//! than from what they touched, then whether the layout was tidied.

use super::CanvasOp;

const WORDS: [&str; 5] = ["added", "changed", "removed", "locked", "unlocked"];

/// The tally an op earns; a splice and `region.set` earn none, and a tidy is
/// said apart.
const fn tally_of(op: &CanvasOp) -> Option<usize> {
    match op {
        CanvasOp::NodeAdd { .. } | CanvasOp::EdgeAdd(_) | CanvasOp::LineAdd(_) => Some(0),
        CanvasOp::NodePatch { .. } | CanvasOp::EdgePatch { .. } | CanvasOp::LinePatch { .. } => {
            Some(1)
        }
        CanvasOp::NodeRemove(_) | CanvasOp::EdgeRemove(_) | CanvasOp::LineRemove(_) => Some(2),
        CanvasOp::NodeLock { locked: true, .. } | CanvasOp::EdgeLock { locked: true, .. } => {
            Some(3)
        }
        CanvasOp::NodeLock { .. } | CanvasOp::EdgeLock { .. } => Some(4),
        CanvasOp::NodeSplice { .. } | CanvasOp::Tidy { .. } | CanvasOp::RegionSet { .. } => None,
    }
}

pub(super) fn of(ops: &[CanvasOp]) -> String {
    let mut counts = [0_usize; WORDS.len()];
    for op in ops {
        if let Some(count) = tally_of(op).and_then(|at| counts.get_mut(at)) {
            *count += 1;
        }
    }
    let mut said: Vec<String> = WORDS
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(word, count)| format!("{word} {count}"))
        .collect();
    if ops.iter().any(|op| matches!(op, CanvasOp::Tidy { .. })) {
        said.push("tidied the layout".to_owned());
    }
    if said.is_empty() { "edited the canvas".to_owned() } else { said.join(", ") }
}
