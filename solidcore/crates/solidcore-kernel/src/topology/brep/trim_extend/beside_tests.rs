//! Sides of a plane face carried on along sheets beside it ([`super::section`]). The sheets are planes,
//! so every value is a polygon's; curved sheets, and sheets of several faces, are tested through
//! SolidCraft's Extend, which builds them.

use super::*;
use crate::primitive::api_trim_ops::create_planar_faces;
use crate::surface::extend::ExtendRefusal;
use crate::topology::brep::trim_extend::{extend_trim_beside, TrimExtension};

/// The one face through `points`, in their order.
fn sheet(k: &mut Kernel, points: &[[f64; 3]]) -> Brep {
    let at = |p: &[f64; 3]| Point3::new(p[0], p[1], p[2]);
    let next = points.iter().cycle().skip(1);
    let sides: Vec<Curve> = points
        .iter()
        .zip(next)
        .map(|(a, z)| Curve::from(create_line_segment(at(a), at(z)).expect("a side")))
        .collect();
    create_planar_faces(k, &sides).expect("a plane face")
}

/// The face x -30 .. 0, y 0 .. 20 in z = 0.
fn face(k: &mut Kernel) -> Brep {
    sheet(
        k,
        &[
            [-30.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 20.0, 0.0],
            [-30.0, 20.0, 0.0],
        ],
    )
}

/// The sheet that stands across z = 0 along the line from `a` to `z`.
fn wall(k: &mut Kernel, a: [f64; 2], z: [f64; 2]) -> Brep {
    sheet(
        k,
        &[
            [a[0], a[1], -5.0],
            [z[0], z[1], -5.0],
            [z[0], z[1], 5.0],
            [a[0], a[1], 5.0],
        ],
    )
}

/// The edge of `b` with its middle at `p`.
fn edge_at(k: &Kernel, b: &Brep, p: [f64; 3]) -> EdgeId {
    let p = Point3::new(p[0], p[1], p[2]);
    *b.edge_list()
        .iter()
        .find(|e| {
            let edge = b.edge(**e).expect("an edge");
            let curve = edge.curve.as_ref().expect("its curve");
            let middle = curve.evaluate_point(k, edge.interval.evaluate(0.5));
            (middle.expect("its middle") - p).length() < 1e-9
        })
        .expect("the edge")
}

/// [`face`] with its side x = 0 moved by `distance`, its lower side on `lower` and its upper on
/// `upper`.
fn extended(
    k: &mut Kernel,
    distance: f64,
    lower: Option<&Brep>,
    upper: Option<&Brep>,
) -> Result<TrimExtension> {
    let b = face(k);
    let f = *b.face_list().first().expect("a face");
    let e = edge_at(k, &b, [0.0, 10.0, 0.0]);
    let sides = [
        (lower, edge_at(k, &b, [-15.0, 0.0, 0.0])),
        (upper, edge_at(k, &b, [-15.0, 20.0, 0.0])),
    ];
    let on: Vec<SideOn<'_>> = sides
        .into_iter()
        .filter_map(|(sheet, edge)| {
            let sheet = sheet?;
            Some(SideOn {
                edge,
                sheet,
                within: 1e-6,
            })
        })
        .collect();
    extend_trim_beside(k, &b, f, e, distance, &on)
}

fn area(k: &Kernel, out: &mut TrimExtension) -> f64 {
    crate::mass::integrator::properties::face_area(k, &mut out.brep, out.face, 1e-10)
        .expect("an area")
}

/// The lower side turns onto the sheet along (3, 1): 12 out it is 4 up, so the strip adds
/// 12 x 20 - 12 x 4 / 2 = 216, and the turn makes a fifth edge. The same where the sheet ends half
/// way, at x = 6: its plane goes on.
#[test]
fn a_side_runs_on_along_the_sheet_it_ends_on_and_past_its_end() {
    let mut k = Kernel::default();
    for far in [[60.0, 20.0], [6.0, 2.0]] {
        let lower = wall(&mut k, [0.0, 0.0], far);
        let mut out = extended(&mut k, 12.0, Some(&lower), None).expect("extended");
        let got = area(&k, &mut out);
        assert!((got - 816.0).abs() < 1e-6, "{got}");
        assert_eq!(out.brep.edge_list().len(), 5);
    }
}

/// A sheet along the side's own line: the plain extension, 30 x 20 + 12 x 20, four edges.
#[test]
fn a_side_on_a_sheet_along_it_stays_one_edge() {
    let mut k = Kernel::default();
    let lower = wall(&mut k, [-40.0, 0.0], [40.0, 0.0]);
    let mut out = extended(&mut k, 12.0, Some(&lower), None).expect("extended");
    let got = area(&k, &mut out);
    assert!((got - 840.0).abs() < 1e-6, "{got}");
    assert_eq!(out.brep.edge_list().len(), 4);
}

/// Two sheets that lean together at 45 degrees meet 10 out: 8 out, the strip is
/// 8 x 20 - 2 x 8 x 8 / 2 = 96; 12 out, the sides have met.
#[test]
fn sides_that_meet_before_the_distance_are_refused() {
    let mut k = Kernel::default();
    let lower = wall(&mut k, [0.0, 0.0], [30.0, 30.0]);
    let upper = wall(&mut k, [0.0, 20.0], [30.0, -10.0]);
    let mut out = extended(&mut k, 8.0, Some(&lower), Some(&upper)).expect("extended");
    let got = area(&k, &mut out);
    assert!((got - 696.0).abs() < 1e-6, "{got}");
    let refused = extended(&mut k, 12.0, Some(&lower), Some(&upper));
    assert!(
        matches!(
            refused,
            Err(SolidError::ExtendRefused {
                refusal: ExtendRefusal::SidesMeet,
                ..
            })
        ),
        "{refused:?}"
    );
}

/// Along (3, 1) a sheet that ends at (6, 2) carries the lower side √40, one that ends at (60, 20) ten
/// times as far, and one that ends at the corner not at all.
#[test]
fn how_far_a_sheet_carries_a_side_is_told() {
    let mut k = Kernel::default();
    let b = face(&mut k);
    let f = *b.face_list().first().expect("a face");
    let (e, edge) = (
        edge_at(&k, &b, [0.0, 10.0, 0.0]),
        edge_at(&k, &b, [-15.0, 0.0, 0.0]),
    );
    for (from, far, want) in [
        ([0.0, 0.0], [6.0, 2.0], 40.0_f64.sqrt()),
        ([0.0, 0.0], [60.0, 20.0], 4000.0_f64.sqrt()),
        ([-30.0, 0.0], [0.0, 0.0], 0.0),
    ] {
        let sheet = wall(&mut k, from, far);
        let side = SideOn {
            edge,
            sheet: &sheet,
            within: 1e-6,
        };
        let got = carried(&mut k, &b, f, e, side, 100.0).expect("read");
        assert!((got.length - want).abs() < 1e-6, "{far:?}: {got:?}");
        assert_eq!(got.along.is_empty(), want == 0.0, "{far:?}");
    }
}
