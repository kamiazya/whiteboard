//! The packer held to what the TypeScript's `placeWithin` answered for
//! layouts written to reach each part of it: the slots it chose, and the
//! work it spent choosing them, exactly — a layout placed at that much and
//! refused at one unit less. The work counts the bucket entries each row
//! reads, so it pins the row index as well as the walk.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::{
    Meter, Rect, Taken, bucket_span, outside_detail, overlaps, place_within, unplaceable_within,
};

const fn r(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}

/// Thirty small rects scattered over a box, so rows read several buckets,
/// sort them once and insert into them after.
fn crowd() -> Vec<Rect> {
    (0_u32..30)
        .map(|i| {
            let at = |n: u32, by: u32, step: f64| f64::from((i * n) % by) * step + 40.0;
            r(
                at(37, 13, 45.0),
                at(53, 17, 70.0),
                f64::from(20 + (i % 5) * 7),
                f64::from(15 + (i % 4) * 11),
            )
        })
        .collect()
}

struct Layout {
    name: &'static str,
    area: Rect,
    sizes: &'static [(f64, f64)],
    occupied: Vec<Rect>,
    at: Vec<(f64, f64)>,
    work: u64,
}

fn ordinary() -> Vec<Layout> {
    vec![
        Layout {
            name: "occupied",
            area: r(0.0, 0.0, 500.0, 300.0),
            sizes: &[(100.0, 50.0), (200.0, 80.0), (50.0, 50.0), (300.0, 30.0), (80.0, 80.0)],
            occupied: vec![r(40.0, 40.0, 100.0, 100.0), r(200.0, 40.0, 50.0, 300.0)],
            at: vec![(290.0, 40.0), (290.0, 130.0), (40.0, 180.0), (40.0, 380.0), (380.0, 380.0)],
            work: 48,
        },
        Layout {
            name: "tall",
            area: r(0.0, 0.0, 400.0, 30000.0),
            sizes: &[(60.0, 60.0); 5],
            occupied: vec![r(100.0, 0.0, 50.0, 20000.0)],
            at: vec![(190.0, 40.0), (290.0, 40.0), (190.0, 140.0), (290.0, 140.0), (190.0, 240.0)],
            work: 31,
        },
        Layout {
            name: "unsafe",
            area: r(0.0, 0.0, 300.0, 300.0),
            sizes: &[(50.0, 1e300), (30.0, 30.0)],
            occupied: vec![r(40.0, 40.0, 50.0, 50.0), r(200.0, 40.0, 50.0, 50.0)],
            at: vec![(40.0, 130.0), (130.0, 130.0)],
            work: 11,
        },
    ]
}

fn crowded() -> Vec<Layout> {
    vec![
        Layout {
            name: "crowd",
            area: r(0.0, 0.0, 640.0, 1300.0),
            sizes: &[
                (30.0, 20.0),
                (60.0, 40.0),
                (15.0, 15.0),
                (100.0, 30.0),
                (45.0, 45.0),
                (20.0, 60.0),
                (80.0, 10.0),
                (10.0, 10.0),
                (70.0, 70.0),
                (25.0, 35.0),
            ],
            occupied: crowd(),
            at: vec![
                (100.0, 40.0),
                (488.0, 40.0),
                (588.0, 40.0),
                (107.0, 100.0),
                (256.0, 106.0),
                (602.0, 106.0),
                (341.0, 176.0),
                (461.0, 176.0),
                (40.0, 187.0),
                (609.0, 206.0),
            ],
            work: 378,
        },
        Layout {
            name: "overflow",
            area: r(0.0, 0.0, 200.0, 200.0),
            sizes: &[(1000.0, 50.0), (50.0, 50.0)],
            occupied: vec![r(40.0, 40.0, 20.0, 20.0)],
            at: vec![(40.0, 100.0), (40.0, 190.0)],
            work: 9,
        },
        Layout {
            name: "vertical",
            area: r(0.0, 0.0, 400.0, 400.0),
            sizes: &[(100.0, 50.0)],
            occupied: vec![r(100.0, -20.0, 50.0, 20.0), r(100.0, 130.0, 50.0, 50.0)],
            at: vec![(40.0, 40.0)],
            work: 3,
        },
    ]
}

fn crowding() -> Vec<Layout> {
    vec![
        // A rect at the candidate's far edge and gutter does not crowd it.
        Layout {
            name: "entering",
            area: r(0.0, 0.0, 400.0, 300.0),
            sizes: &[(100.0, 50.0)],
            occupied: vec![r(180.0, 40.0, 50.0, 50.0)],
            at: vec![(40.0, 40.0)],
            work: 2,
        },
        // A node flush with the right edge after a step still fits the row.
        Layout {
            name: "flush",
            area: r(0.0, 0.0, 300.0, 300.0),
            sizes: &[(160.0, 50.0)],
            occupied: vec![r(40.0, 40.0, 60.0, 50.0)],
            at: vec![(140.0, 40.0)],
            work: 3,
        },
        Layout {
            name: "bucketed",
            area: r(0.0, 475.0, 400.0, 400.0),
            sizes: &[(50.0, 10.0)],
            occupied: vec![r(40.0, 460.0, 50.0, 20.0)],
            at: vec![(130.0, 515.0)],
            work: 3,
        },
    ]
}

fn bucketed() -> Vec<Layout> {
    vec![
        // And one whose top less the gutter reaches the bucket before crowds
        // a row in it.
        Layout {
            name: "above",
            area: r(0.0, 430.0, 400.0, 400.0),
            sizes: &[(50.0, 10.0)],
            occupied: vec![r(40.0, 515.0, 50.0, 20.0)],
            at: vec![(130.0, 470.0)],
            work: 3,
        },
    ]
}

fn layouts() -> Vec<Layout> {
    [ordinary(), crowded(), crowding(), bucketed()].into_iter().flatten().collect()
}

#[test]
fn every_layout_lands_where_the_typescript_put_it_at_exactly_its_work() {
    for layout in layouts() {
        let placed = |limit: u64| {
            place_within(&layout.area, layout.sizes, &layout.occupied, &mut Meter::new(limit))
        };
        assert_eq!(placed(layout.work).as_ref(), Some(&layout.at), "{}", layout.name);
        assert_eq!(placed(layout.work - 1), None, "{}: one unit less", layout.name);
    }
}

#[test]
fn a_meter_is_shared_across_the_placements_it_is_spent_on() {
    let first = layouts().into_iter().next().map(|layout| (layout.area, layout.occupied));
    let Some((area, occupied)) = first else { return };
    let mut meter = Meter::new(48 + 47);
    assert!(
        place_within(
            &area,
            &[(100.0, 50.0), (200.0, 80.0), (50.0, 50.0), (300.0, 30.0), (80.0, 80.0)],
            &occupied,
            &mut meter
        )
        .is_some()
    );
    assert!(
        place_within(
            &area,
            &[(100.0, 50.0), (200.0, 80.0), (50.0, 50.0), (300.0, 30.0), (80.0, 80.0)],
            &occupied,
            &mut meter
        )
        .is_none()
    );
}

#[test]
fn a_span_is_bucketed_up_to_its_limit_and_safe_indices_only() {
    assert_eq!(bucket_span(0.0, 511.0), Some((0.0, 0.0)));
    assert_eq!(bucket_span(-1.0, 512.0), Some((-1.0, 1.0)));
    assert_eq!(bucket_span(0.0, 32.0 * 512.0), Some((0.0, 32.0)));
    assert_eq!(bucket_span(0.0, 33.0 * 512.0), None, "past 32 buckets");
    let edge = 9_007_199_254_740_991.0 * 512.0;
    assert_eq!(bucket_span(edge, edge), Some((9_007_199_254_740_991.0, 9_007_199_254_740_991.0)));
    assert_eq!(bucket_span(edge * 2.0, edge * 2.0), None, "no safe integer");
    assert_eq!(bucket_span(-edge * 2.0, 0.0), None);
}

#[test]
fn boxes_overlap_only_when_they_share_area() {
    let a = r(0.0, 0.0, 10.0, 10.0);
    assert!(overlaps(&a, &r(9.0, 9.0, 5.0, 5.0)));
    assert!(!overlaps(&a, &r(10.0, 0.0, 5.0, 5.0)), "touching on the right");
    assert!(!overlaps(&a, &r(0.0, 10.0, 5.0, 5.0)), "touching below");
    assert!(!overlaps(&r(10.0, 0.0, 5.0, 5.0), &a), "touching on the left");
    assert!(!overlaps(&r(0.0, 10.0, 5.0, 5.0), &a), "touching above");
}

#[test]
fn a_group_is_unplaceable_where_a_step_no_longer_moves_a_coordinate() {
    let near = r(1e15, 1e15, 10.0, 10.0);
    assert_eq!(unplaceable_within("g", &near, &[(10.0, 10.0)]), None);
    // At 5e16 a step still moves a coordinate (its spacing is 8), where
    // forty times it would not.
    assert_eq!(unplaceable_within("g", &r(5e16, 5e16, 1.0, 1.0), &[(10.0, 10.0)]), None);
    // A node of no size still steps: the gutter alone moves each slot.
    let none = unplaceable_within("g", &r(0.0, 0.0, 1.0, 1.0), &[(0.0, 0.0)]);
    assert_eq!(none, None, "a node of no size");
    assert_eq!(unplaceable_within("g", &r(1e21, 0.0, 1.0, 1.0), &[]), None, "nothing to place");
    let far = |x: f64, y: f64| unplaceable_within("g", &r(x, y, 1.0, 1.0), &[(10.0, 10.0)]);
    let said = "group \"g\" at (0, 1e+21) is too far from the origin to place nodes inside it: at that magnitude adding a node's size does not move a coordinate. Give the node explicit x/y, or move the group nearer the origin";
    assert_eq!(far(0.0, 1e21).as_deref(), Some(said));
    assert!(far(1e21, 0.0).is_some());
    // Just under 2^59: the first step lands on the binade, where the second
    // rounds back onto it.
    assert!(far(576_460_752_303_423_360.0, 0.0).is_some(), "the second step collapses");
}

#[test]
fn a_node_outside_a_group_is_told_each_edge_it_is_over() {
    let both = outside_detail("n", (-1.5, -2.0), ("g", 0.0, 0.0));
    assert!(
        both.contains(
            "left edge -1.5 is before the group's 0, top edge -2 is above the group's 0."
        ),
        "{both}"
    );
    let left = outside_detail("n", (-1.0, 5.0), ("g", 0.0, 0.0));
    assert!(left.contains(": left edge -1 is before the group's 0. The group"), "{left}");
    let top = outside_detail("n", (0.0, -1.0), ("g", 0.0, 0.0));
    assert!(top.contains(": top edge -1 is above the group's 0. The group"), "{top}");
    let level = outside_detail("n", (-1.0, 0.0), ("g", 0.0, 0.0));
    assert!(!level.contains("top edge"), "{level}");
}

#[test]
fn a_taken_rect_is_read_only_by_rows_its_gutter_widened_extent_reaches() {
    // Bottom 40 + 20 + 40 = 100: bucket 0 alone, so a row in bucket 1 reads
    // nothing of it and a row in bucket 0 reads it once.
    let mut taken = Taken::default();
    taken.add(r(40.0, 40.0, 50.0, 20.0));
    assert_eq!(taken.row(100.0, (10.0, 10.0)).read, 1, "a row in its bucket");
    assert_eq!(taken.row(600.0, (10.0, 10.0)).read, 0, "a row in the bucket after");
    // Bottom 440 + 20 + 40 = 500 still ends in bucket 0; its top less the
    // gutter does too.
    taken.add(r(40.0, 440.0, 50.0, 20.0));
    assert_eq!(taken.row(600.0, (10.0, 10.0)).read, 0, "neither reaches bucket 1");
    // Bottom 460 + 20 + 40 = 520 reaches bucket 1.
    taken.add(r(40.0, 460.0, 50.0, 20.0));
    assert_eq!(taken.row(600.0, (10.0, 10.0)).read, 1, "its gutter reaches bucket 1");
}
