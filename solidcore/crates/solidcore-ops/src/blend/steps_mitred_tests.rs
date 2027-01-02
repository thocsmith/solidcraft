//! [`Blended::mitred`] of a blend built in several steps: each design has a corner that
//! [`Turn::Auto`] mitres in an early step, and ends with a step that mitres none (a round without a
//! corner, or a boolean). Each route is called by its own function, and its volume is worked out by
//! hand, so the corner is mitred in the body the note is about.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::disallowed_methods
)] // the tests' helpers and closed forms, not ops computing geometry

use super::*;
use crate::boolean::boolean;
use crate::{make_box, BooleanOp};
use core::f64::consts::PI;

/// What a round of 1 takes off a right-angled edge, or fills in one, over a length of 1: the square
/// less the quarter disc.
const ALONG: f64 = 1.0 - PI / 4.0;

/// What two such rounds that meet at a right angle in a mitre both take: the square of the section's
/// width `1 - sqrt(1 - t^2)` summed over its height, `1 - 2 (pi / 4) + 2 / 3`.
const SHARED: f64 = 5.0 / 3.0 - PI / 2.0;

/// Every turn swept where that builds, mitred where it does not.
fn auto() -> BlendOptions {
    BlendOptions {
        turn: Turn::Auto,
        ..BlendOptions::default()
    }
}

fn fixes() {
    crate::session::set_thread_fixes(solidcore::kernel::UpstreamFixes::NAMES.iter().copied())
        .unwrap();
}

fn joined(a: Body, b: Body, op: BooleanOp) -> Body {
    boolean(a, b, op).unwrap().unwrap()
}

/// The edges of `body` through `points`, by their places in its edge list.
fn edges_at(body: &Body, points: &[[f64; 3]]) -> Vec<usize> {
    measure_body("edges_at", body, |k, b| {
        let native = b.edge_list().to_vec();
        let mut at = Vec::new();
        for p in points {
            let q = Vec3::new(p[0], p[1], p[2]);
            for (i, &e) in native.iter().enumerate() {
                if runs_through(k, b, e, (q, 1e-6))? {
                    at.push(i);
                }
            }
        }
        Ok(Ok::<_, Error>(at))
    })
    .unwrap()
    .unwrap()
}

/// That `mitred` names a corner at one of `corners` and the sharp `kind` edge there, to be
/// rounded at `radius` first: the radius of the step that mitred it.
fn names(mitred: Option<&MitredTurn>, corners: &[[f64; 3]], kind: &str, radius: &str) {
    let mitred = mitred.expect("no corner named");
    let at = mitred.at.expect("no place");
    assert!(
        corners
            .iter()
            .any(|c| c.iter().zip(at).all(|(c, a)| (c - a).abs() < 1e-6)),
        "{mitred:?}"
    );
    let why = [
        format!("sharp {kind} corner edge"),
        format!("at a radius of at least {radius} first"),
    ];
    assert!(why.iter().all(|w| mitred.why.contains(w)), "{mitred:?}");
}

/// That `body` holds `want`, and passes the check.
fn holds(body: &Body, want: f64) {
    let v = body.volume(1e-10).unwrap();
    assert!((v - want).abs() < 1e-7 * want, "{v}, not {want}");
    assert!(body.check(crate::CheckLevel::All).unwrap().is_valid());
}

/// A 30 x 20 x 10 plate with a step 12 high on it from y = 8, and a pocket 10 x 3 and 3 deep in the
/// floor before the step. The step's foot and top edge are rounded 3, and what the one fills the
/// other takes off; the edges of the pocket's floor are rounded 1. The pocket takes 90, its rounds
/// fill `26 ALONG - 4 SHARED`: 10230 and that. No ball turns past the pocket's upright edges, so its
/// corners are mitred: with the inside edges first, in the first of two turns, and the radius named
/// is theirs, not the 3 of the turn after it.
#[test]
fn rounds_of_one_side_first_name_the_corner_they_mitred() {
    fixes();
    let plate = make_box([0.0; 3], [30.0, 20.0, 10.0]).unwrap();
    let step = make_box([0.0, 8.0, 10.0], [30.0, 12.0, 12.0]).unwrap();
    let pocket = make_box([10.0, 1.0, 7.0], [10.0, 3.0, 5.0]).unwrap();
    let part = joined(plate, step, BooleanOp::Union);
    let part = joined(part, pocket, BooleanOp::Subtract);
    let picks = edges_at(
        &part,
        &[
            [15.0, 8.0, 10.0],
            [15.0, 8.0, 22.0],
            [15.0, 1.0, 7.0],
            [20.0, 2.5, 7.0],
            [15.0, 4.0, 7.0],
            [10.0, 2.5, 7.0],
        ],
    );
    assert_eq!(picks.len(), 6);
    let asked = Asked {
        order: None,
        edges: &picks,
        each: &[3.0, 3.0, 1.0, 1.0, 1.0, 1.0],
        edge_turns: &[],
        split: SplitEnds::No,
    };
    let corners = [
        [10.0, 1.0, 7.0],
        [20.0, 1.0, 7.0],
        [20.0, 4.0, 7.0],
        [10.0, 4.0, 7.0],
    ];
    for sides in [[Side::Concave, Side::Convex], [Side::Convex, Side::Concave]] {
        let out = part.copy().unwrap();
        let made = sides_in_turns(&out, asked, auto(), sides, true, OntoEarlier::Allowed)
            .unwrap()
            .expect("not built in turns");
        names(made.mitred.as_ref(), &corners, "concave", "1");
        holds(&out, 10230.0 + 26.0 * ALONG - 4.0 * SHARED);
    }
}

/// A 40 x 20 x 20 block with a closed hollow `[30, 38] x [2, 18] x [10, 18]`, its top edge at x = 40
/// rounded 7, and a pocket 12 x 12 and 5 deep in its top, the edges of its floor rounded 1. The
/// round breaks into the hollow along its edge at (38, 18): it is built on the block with the
/// hollow filled, and the hollow cut again. Of the `20 * 49 ALONG` the round takes, what lies past
/// its arc within the hollow, 16 long, was not there: with the arc about (33, 13), the area between
/// it and the corner (5, 5) from there, `25 - 5 sqrt(24) - 24.5 (asin(5 / 7) - asin(sqrt(24) / 7))`.
/// The hollow takes 1024, the pocket 720, and its rounds fill `48 ALONG - 4 SHARED`.
#[test]
fn a_round_past_a_void_names_the_corner_mitred_before_the_void_is_cut_again() {
    fixes();
    let part = make_box([0.0; 3], [40.0, 20.0, 20.0]).unwrap();
    let hollow = make_box([30.0, 2.0, 10.0], [8.0, 16.0, 8.0]).unwrap();
    let pocket = make_box([4.0, 4.0, 15.0], [12.0, 12.0, 10.0]).unwrap();
    let part = joined(part, hollow, BooleanOp::Subtract);
    let part = joined(part, pocket, BooleanOp::Subtract);
    let picks = edges_at(
        &part,
        &[
            [40.0, 10.0, 20.0],
            [10.0, 4.0, 15.0],
            [16.0, 10.0, 15.0],
            [10.0, 16.0, 15.0],
            [4.0, 10.0, 15.0],
        ],
    );
    assert_eq!(picks.len(), 5);
    let sizes = [7.0, 1.0, 1.0, 1.0, 1.0];
    let made = past_voids::blend_past_voids(&part, None, Blend::Round, &picks, &sizes, auto())
        .unwrap()
        .expect("not built past the void");
    let corners = [
        [4.0, 4.0, 15.0],
        [16.0, 4.0, 15.0],
        [16.0, 16.0, 15.0],
        [4.0, 16.0, 15.0],
    ];
    names(made.mitred.as_ref(), &corners, "concave", "1");
    let c = 24.0_f64.sqrt();
    let hollowed = 25.0 - 5.0 * c - 24.5 * ((5.0_f64 / 7.0).asin() - (c / 7.0).asin());
    let taken = 20.0 * 49.0 * ALONG - 16.0 * hollowed;
    holds(
        &part,
        16000.0 - 1024.0 - 720.0 - taken + 48.0 * ALONG - 4.0 * SHARED,
    );
}

/// A 40 x 20 x 10 plate with a post `[32, 39] x [4, 8]`, 5 high, on it, the top edges at x = 40 and
/// y = 20 rounded 2. The round along x = 40 runs into the post, 1 from the edge: both are built on
/// the plate without the post, and the post given back with what it carries on through the plate.
/// The two rounds meet at (40, 20, 10), where no ball turns past the sharp upright edge, so the
/// corner is mitred. They take `4 ALONG` over 60 less `8 SHARED`, but not what lies under the post:
/// over its 4, the area above the arc from x = 38 to 39, `2 - sqrt(3) / 2 - pi / 3`.
#[test]
fn rounds_into_a_wall_name_the_corner_mitred_before_the_wall_is_given_back() {
    fixes();
    let plate = make_box([0.0; 3], [40.0, 20.0, 10.0]).unwrap();
    let post = make_box([32.0, 4.0, 10.0], [7.0, 4.0, 5.0]).unwrap();
    let part = joined(plate, post, BooleanOp::Union);
    let picks = edges_at(&part, &[[40.0, 10.0, 10.0], [20.0, 20.0, 10.0]]);
    assert_eq!(picks.len(), 2);
    let made = round_into_wall::blend_into_walls(
        &part,
        None,
        Blend::Round,
        &picks,
        &[2.0; 2],
        auto(),
        false,
        SplitEnds::No,
        round_into_wall::LastWalls::No,
        round_into_wall::Pieces::Either,
    )
    .unwrap();
    let Some(round_into_wall::IntoWalls::Made(made)) = made else {
        panic!("not built past the post");
    };
    names(made.mitred.as_ref(), &[[40.0, 20.0, 10.0]], "convex", "2");
    let under = 4.0 * (2.0 - 3.0_f64.sqrt() / 2.0 - PI / 3.0);
    holds(&part, 8140.0 - 240.0 * ALONG + 8.0 * SHARED + under);
}

/// A 40 x 20 x 10 block whose top edge at x = 40 is cut off 1 by 1 at 45 degrees. Both edges of that
/// strip are rounded 3, wider than it, and with them the bottom edges at x = 0 and y = 20. The
/// strip is taken out and the sharp edge it leaves rounded in its place, so the rounds take
/// `9 ALONG` over 20 and 60, less `27 SHARED` at the corner (0, 20, 0), which is mitred.
#[test]
fn a_round_that_swallows_a_strip_names_the_corner_it_mitred() {
    fixes();
    let part = make_box([0.0; 3], [40.0, 20.0, 10.0]).unwrap();
    let top = edges_at(&part, &[[40.0, 10.0, 10.0]]);
    blend(&part, Blend::Chamfer, &top, &[1.0], &[], Corners::Filled).unwrap();
    let picks = edges_at(
        &part,
        &[
            [40.0, 10.0, 9.0],
            [39.0, 10.0, 10.0],
            [0.0, 10.0, 0.0],
            [20.0, 20.0, 0.0],
        ],
    );
    assert_eq!(picks.len(), 4);
    let made = consume::blend_consuming_faces(
        &part,
        None,
        Blend::Round,
        &picks,
        &[3.0; 4],
        auto(),
        SplitEnds::No,
    )
    .unwrap()
    .expect("the strip is not taken out");
    names(made.mitred.as_ref(), &[[0.0, 20.0, 0.0]], "convex", "3");
    holds(&part, 8000.0 - 720.0 * ALONG + 27.0 * SHARED);
}

/// Steps joined keep the first corner mitred, whichever step it is from.
#[test]
fn the_first_step_that_mitred_a_corner_is_the_one_named() {
    let corner = |x: f64| {
        Some(MitredTurn {
            at: Some([x, 0.0, 0.0]),
            why: String::new(),
        })
    };
    let step = |mitred| StepsMade {
        faces: vec![3],
        mitred,
    };
    assert_eq!(step(corner(2.0)).after(corner(1.0)), step(corner(1.0)));
    assert_eq!(step(None).after(corner(1.0)), step(corner(1.0)));
    assert_eq!(step(corner(2.0)).after(None), step(corner(2.0)));
    let all = step(corner(1.0)).blended(2);
    assert_eq!((all.dropped, all.made), (vec![false; 2], vec![3]));
    assert_eq!(all.mitred, corner(1.0));
}
