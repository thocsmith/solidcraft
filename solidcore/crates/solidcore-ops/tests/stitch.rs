//! The stitch and merge family on boxes.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::disallowed_methods
)] // test

use solidcore::math::det;
use solidcore_ops::boolean::union_all;
use solidcore_ops::stitch::{gather, open_edges, sew, stitch};
use solidcore_ops::sweep::{extrude, planar_faces, Curve, DraftCorner};
use solidcore_ops::{make_box, session, Body, Error};

fn all_fixes() {
    session::set_thread_fixes(solidcore::kernel::UpstreamFixes::NAMES.iter().copied()).unwrap();
}

#[test]
fn a_closed_box_stitches_to_itself_closed() {
    all_fixes();
    let b = make_box([0.0, 0.0, 0.0], [1.0, 2.0, 3.0]).unwrap();
    let (s, closed) = stitch(b, 1e-6).unwrap();
    assert!(closed);
    assert_eq!(s.counts().unwrap(), [6, 12, 8]);
    for t in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let b = make_box([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]).unwrap();
        assert_eq!(stitch(b, t).unwrap_err(), Error::Argument, "{t}");
    }
}

/// The planar sheet bounded by the closed polygon through `corners`.
fn sheet(corners: &[[f64; 3]]) -> Body {
    let next = corners.iter().cycle().skip(1);
    let sides: Vec<Curve> = corners
        .iter()
        .zip(next)
        .map(|(&start, &end)| Curve::Line { start, end })
        .collect();
    planar_faces(&sides).unwrap()
}

/// The square of side `side` in z = 0 whose lower x is `x0`.
fn square(x0: f64, side: f64) -> Body {
    let x1 = x0 + side;
    sheet(&[
        [x0, 0.0, 0.0],
        [x1, 0.0, 0.0],
        [x1, side, 0.0],
        [x0, side, 0.0],
    ])
}

/// The record edges of `body` one face uses once, from its record (each edge's uses), and the
/// record edges whose both ends have x in `[lo, hi]`.
fn record_edges(body: &Body, lo: f64, hi: f64) -> (Vec<usize>, Vec<usize>) {
    let (rec, _) = body.to_record().unwrap();
    let x = |v: u32| rec.vertices.get(v as usize).unwrap().point[0];
    let edges = rec.edges.iter().enumerate();
    let one_use = edges
        .clone()
        .filter(|(_, e)| e.uses.len() == 1)
        .map(|(i, _)| i)
        .collect();
    let across = edges
        .filter(|(_, e)| e.vertices.iter().all(|&v| (lo..=hi).contains(&x(v))))
        .map(|(i, _)| i)
        .collect();
    (one_use, across)
}

#[test]
fn two_squares_sharing_an_edge_sew_into_one_open_sheet() {
    all_fixes();
    let (a, b) = (square(0.0, 1.0), square(1.0, 1.0));
    let gathered = gather(&[&a, &b]).unwrap();
    assert_eq!(gathered.counts().unwrap()[..2], [2, 8]);
    assert_eq!(open_edges(&gathered).unwrap(), (0..8).collect::<Vec<_>>());
    let sewn = sew(&[&a, &b], 1e-6).unwrap();
    assert!(!sewn.closed);
    assert_eq!(sewn.body.counts().unwrap()[..2], [2, 7]);
    let (one_use, shared) = record_edges(&sewn.body, 1.0, 1.0);
    assert_eq!(sewn.open_edges.len(), 6);
    assert_eq!(sewn.open_edges, one_use);
    assert_eq!(shared.len(), 1);
    assert!(shared.iter().all(|e| !sewn.open_edges.contains(e)));
    // the inputs are unchanged, and a body given twice is taken once
    assert_eq!(a.counts().unwrap()[..2], [1, 4]);
    assert_eq!(gather(&[&a, &a]).unwrap().counts().unwrap()[..2], [1, 4]);
    assert_eq!(gather(&[]).unwrap_err(), Error::Argument);
}
#[test]
fn a_boxs_six_faces_as_six_sheets_sew_closed() {
    all_fixes();
    let p = |x: f64, y: f64, z: f64| [x, y, z];
    let faces = [
        sheet(&[p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)]),
        sheet(&[p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)]),
        sheet(&[p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)]),
        sheet(&[p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.), p(1., 1., 0.)]),
        sheet(&[p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.), p(0., 1., 0.)]),
        sheet(&[p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)]),
    ];
    let refs: Vec<&Body> = faces.iter().collect();
    let sewn = sew(&refs, 1e-6).unwrap();
    assert!(sewn.closed);
    assert!(sewn.open_edges.is_empty());
    assert_eq!(sewn.body.counts().unwrap(), [6, 12, 8]);
    assert!((sewn.body.volume(1e-6).unwrap() - 1.0).abs() < 1e-9);
}

/// Entity tolerances describe uncertainty, not permission to close a wider gap.
#[test]
fn a_lifted_cube_lid_sews_only_within_the_requested_tolerance() {
    all_fixes();
    for gap in [1e-5, 2e-5, 5e-5] {
        let (o, t, z) = (0.0, 1.0, 1.0 + gap);
        let faces = [
            sheet(&[[o, o, o], [o, t, o], [t, t, o], [t, o, o]]),
            sheet(&[[o, o, z], [t, o, z], [t, t, z], [o, t, z]]),
            sheet(&[[o, o, o], [t, o, o], [t, o, t], [o, o, t]]),
            sheet(&[[o, t, o], [o, t, t], [t, t, t], [t, t, o]]),
            sheet(&[[o, o, o], [o, o, t], [o, t, t], [o, t, o]]),
            sheet(&[[t, o, o], [t, t, o], [t, t, t], [t, o, t]]),
        ];
        let refs: Vec<&Body> = faces.iter().collect();
        for tolerance in [1e-4, 1e-6, 1e-9] {
            let gathered = gather(&refs).unwrap();
            let (body, closed) =
                solidcore_ops::stitch::stitch_at_requested_tolerance(gathered, tolerance).unwrap();
            let sewn = solidcore_ops::stitch::Sewn {
                open_edges: open_edges(&body).unwrap(),
                body,
                closed,
            };
            let joins = gap < tolerance;
            assert_eq!(sewn.closed, joins, "gap {gap}, tolerance {tolerance}");
            assert_eq!(sewn.open_edges.len(), if joins { 0 } else { 8 });
            assert_eq!(
                sewn.body.counts().unwrap(),
                if joins { [6, 12, 8] } else { [6, 16, 12] },
                "gap {gap}, tolerance {tolerance}"
            );
        }
    }
}

/// Squares of side 10 with a gap of 0.5 between them: a tolerance a fifth of the gap sews
/// nothing; one twice the gap, a tenth of the side, sews the two edges across the gap into one.
#[test]
fn sheets_half_apart_sew_only_at_a_tolerance_past_the_gap() {
    all_fixes();
    let (side, gap) = (10.0, 0.5);
    let (a, b) = (square(0.0, side), square(side + gap, side));
    let apart = sew(&[&a, &b], gap / 5.0).unwrap();
    assert!(!apart.closed);
    assert_eq!(apart.body.counts().unwrap()[..2], [2, 8]);
    assert_eq!(apart.open_edges, (0..8).collect::<Vec<_>>());
    assert_eq!(apart.open_edges, record_edges(&apart.body, 0.0, 0.0).0);
    let joined = sew(&[&a, &b], 2.0 * gap).unwrap();
    assert!(!joined.closed);
    assert_eq!(joined.body.counts().unwrap()[..2], [2, 7]);
    let (one_use, across) = record_edges(&joined.body, side, side + gap);
    assert_eq!(joined.open_edges.len(), 6);
    assert_eq!(joined.open_edges, one_use);
    assert_eq!(across.len(), 1);
    assert!(across.iter().all(|e| !joined.open_edges.contains(e)));
    for t in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(sew(&[&a, &b], t).unwrap_err(), Error::Argument, "{t}");
    }
}

/// A square tube capped at both ends by a union of the three sheets arrives closed but with
/// no material; stitched, the space it encloses is the solid, as for the box from `make_box`.
#[test]
fn a_tube_closed_by_a_union_of_caps_stitches_to_a_solid() {
    all_fixes();
    let at = |z: f64| -> Vec<Curve> {
        let p = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
        (0..4)
            .map(|i| Curve::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect()
    };
    let tube = extrude(
        &at(0.0),
        [0.0, 0.0, 1.0],
        1.0,
        0.0,
        DraftCorner::Curvature,
        false,
    )
    .unwrap();
    let caps = [
        planar_faces(&at(0.0)).unwrap(),
        planar_faces(&at(1.0)).unwrap(),
    ];
    let [bottom, top] = caps;
    let merged = union_all(vec![tube, bottom, top]).unwrap();
    let (s, closed) = stitch(merged, 1e-6).unwrap();
    assert!(closed);
    assert_eq!(s.counts().unwrap(), [6, 12, 8]);
    let v = s.volume(1e-6).unwrap();
    assert!(v > 0.0 && (v - 1.0).abs() < 1e-9, "{v}");
    let made = make_box([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]).unwrap();
    assert!((made.volume(1e-6).unwrap() - v).abs() < 1e-9);
}

/// Sheets sewn across a gap near the stitch tolerance (#17295: `surface.stitch` at 0.05 and
/// 0.1), a body at the default tolerance of 1e-5 (a limit of 0.01): the seam edge carries about
/// the gap, which is past 1000 times the body's tolerance, and the check refused it (`SmBrep`
/// Test #59, "Edge tolerance relative to brep tolerance"). The sewn body's tolerance is raised
/// to cover its widest edge's, and the check, as a stitch is held to it, finds the body valid.
#[test]
fn sheets_sewn_across_a_wide_gap_pass_the_check_on_their_edge_tolerances() {
    all_fixes();
    let side = 2.0;
    for tol in [0.02, 0.05, 0.1] {
        let gap = 0.95 * tol;
        let (a, b) = (square(0.0, side), square(side + gap, side));
        let sewn = sew(&[&a, &b], tol).unwrap();
        assert_eq!(sewn.body.counts().unwrap()[..2], [2, 7], "tolerance {tol}");
        let check = sewn
            .body
            .check_scoped(
                solidcore_ops::check::CheckLevel::All,
                solidcore_ops::check::ValidityScope::Stitched,
            )
            .unwrap();
        assert!(check.is_valid(), "tolerance {tol}: {check}");
        let (before, after) = (a.tolerance().unwrap(), sewn.body.tolerance().unwrap());
        if tol > 0.04 {
            assert!(after > before, "tolerance {tol}: {before} -> {after}");
        } else {
            assert!(after >= before, "tolerance {tol}: {before} -> {after}");
        }
    }
}

/// The unit square [x0, x0 + 1] x [0, 1] in z = 0 as the plane trimmed by its model-space sides
/// (`trim_surface_with_3d_curves`), a sheet whose tolerance is that call's 0.01.
fn trimmed_square(x0: f64) -> Body {
    use solidcore::curve::curve::Curve as KernelCurve;
    use solidcore::curve::line::Line;
    use solidcore::geom::extent1d::Extent1d;
    use solidcore::geom::extent2d::Extent2d;
    use solidcore::geom::vector2d::Vec2;
    use solidcore::math::{Point3, Vec3};
    use solidcore::surface::plane::Plane;
    use solidcore::surface::surface::Surface;
    let mut k = solidcore::Kernel::default();
    let domain = Extent2d::from_bounds(-10.0, -10.0, 10.0, 10.0);
    let plane = Plane::new(
        Point3::new(0.0, 0.0, 0.0),
        Vec3::X,
        Vec3::Y,
        Vec2::new(1.0, 1.0),
        &domain,
    );
    let corners = [[x0, 0.0], [x0 + 1.0, 0.0], [x0 + 1.0, 1.0], [x0, 1.0]];
    let unit = Extent1d::from_min_max(0.0, 1.0);
    let at = |c: [f64; 2]| Point3::new(c[0], c[1], 0.0);
    let next = corners.iter().cycle().skip(1);
    let sides = corners
        .iter()
        .zip(next)
        .map(|(&from, &to)| {
            let line = Line::create_line_segment(3, at(from), at(to), Some(&unit));
            KernelCurve::from(line.unwrap())
        })
        .collect();
    let brep = solidcore::primitive::api_trim_ops::trim_surface_with_3d_curves(
        &mut k,
        Surface::from(plane),
        &[4],
        sides,
    )
    .unwrap();
    Body::from_kernel(brep)
}

/// #31023: a modelled unit square (tolerance 1e-5) and a trimmed one beside it (0.01) sew into
/// the same body, with the same face, edge and vertex tolerances, whichever comes first, and it
/// passes the check. With the trimmed sheet first the sewn body took its 0.01, which left the
/// modelled square's items far under it, and the check refused them (`SmBrep` Tests #6, #60,
/// #83).
#[test]
fn a_tight_and_a_loose_sheet_sew_the_same_in_either_order() {
    all_fixes();
    let (tight, loose) = (square(0.0, 1.0), trimmed_square(1.0));
    assert!(tight.tolerance().unwrap() < loose.tolerance().unwrap());
    // The sewn body's tolerance, and its faces', edges' and vertices' in order of size.
    let tolerances_of = |b: &Body| {
        let g = b.lock();
        let mut items: Vec<f64> = g.faces().iter().map(|(_, f)| f.tolerance).collect();
        items.extend(g.edges().iter().map(|(_, e)| e.tolerance));
        items.extend(g.vertices().iter().map(|(_, v)| v.tolerance));
        items.sort_by(f64::total_cmp);
        (g.tolerance(), items)
    };
    let mut tolerances = Vec::new();
    for (order, bodies) in [
        ("modelled first", [&tight, &loose]),
        ("trimmed first", [&loose, &tight]),
    ] {
        let sewn = sew(&bodies, 1e-6).unwrap();
        assert_eq!(sewn.body.counts().unwrap(), [2, 7, 6], "{order}");
        let check = sewn
            .body
            .check(solidcore_ops::check::CheckLevel::All)
            .unwrap();
        assert!(check.is_valid(), "{order}: {check}");
        tolerances.push(tolerances_of(&sewn.body));
    }
    assert_eq!(tolerances[0], tolerances[1]);
    assert!(tolerances[0].0 < 1e-4, "{tolerances:?}");
}

/// Every order of the numbers under `n`.
fn every_order(n: usize) -> Vec<Vec<usize>> {
    let mut orders = vec![Vec::new()];
    for next in 0..n {
        orders = orders
            .iter()
            .flat_map(|o: &Vec<usize>| {
                (0..=o.len()).map(move |at| {
                    let (before, after) = o.split_at(at);
                    [before, &[next], after].concat()
                })
            })
            .collect();
    }
    orders
}

/// A flat sheet from a line through the origin, 30 out in the direction (`x`, `y`), from `low` to
/// `high` up the line. The line goes `lean` in x for each unit up.
fn sheet_on_a_line([x, y]: [f64; 2], [low, high]: [f64; 2], lean: f64) -> Body {
    let at = |out: f64, up: f64| [out * x + lean * up, out * y, up];
    sheet(&[at(0.0, low), at(30.0, low), at(30.0, high), at(0.0, high)])
}

/// `sheets` sewn in each of `orders`: always one open body with these faces, edges, and vertices,
/// `open` of its edges on one face, in `shells` shells, that passes the check and whose faces face
/// one way.
fn sew_alike(
    sheets: &[Body],
    orders: &[Vec<usize>],
    counts: [usize; 3],
    open: usize,
    shells: usize,
) {
    for order in orders {
        let refs: Vec<&Body> = order.iter().filter_map(|&i| sheets.get(i)).collect();
        assert_eq!(refs.len(), sheets.len());
        let sewn = sew(&refs, 1e-5).unwrap_or_else(|e| panic!("{order:?}: {e}"));
        assert!(!sewn.closed, "{order:?}");
        assert_eq!(sewn.body.counts().unwrap(), counts, "{order:?}");
        assert_eq!(sewn.open_edges.len(), open, "{order:?}");
        let check = sewn
            .body
            .check(solidcore_ops::check::CheckLevel::All)
            .unwrap();
        assert!(check.is_valid(), "{order:?}: {check}");
        let (record, _) = sewn.body.to_record().unwrap();
        assert_eq!(record.shells.len(), shells, "{order:?}");
        let apart = solidcore_ops::record_check::faces_facing_apart(&record);
        assert_eq!(apart, None, "{order:?}");
    }
}

const FOUR_WAYS: [[f64; 2]; 4] = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];

/// Four sheets that start at one point of a line and end 11, 14, 20, and 24 up it, sewn in all 24
/// orders. The line has four stretches with 4, 3, 2, and 1 sheets on them. An edge takes two, so
/// they come to 2 + 2 + 1 + 1 = 6 edges, one of those above 11 and the one above 20 open. Each
/// sheet has 3 more edges, all open: 18 edges, 14 open. Vertices: 5 on the line, 2 more a sheet.
///
/// Paired in the order given, the sheets of the three lower stretches could be joined in a ring
/// of three, which has no one way to face.
#[test]
fn four_sheets_of_different_heights_on_a_line_sew_in_every_order() {
    all_fixes();
    let slanted = [[1.0, 0.0], [0.6, 0.8], [-0.8, 0.6], [-0.6, -0.8]];
    for (ways, lean) in [(FOUR_WAYS, 0.0), (slanted, 0.0), (FOUR_WAYS, 0.25)] {
        for tops in [
            [20.0, 14.0, 24.0, 11.0],
            [24.0, 20.0, 14.0, 11.0],
            [24.0, 14.0, 20.0, 11.0],
        ] {
            let sheets: Vec<Body> = ways
                .into_iter()
                .zip(tops)
                .map(|(way, top)| sheet_on_a_line(way, [0.0, top], lean))
                .collect();
            sew_alike(&sheets, &every_order(4), [4, 18, 13], 14, 1);
        }
    }
}

/// Four sheets that neither start nor end together: 0 to 20, 10 to 30, 5 to 25, and 0 to 30 up
/// the line. On its stretches, between 0, 5, 10, 20, 25, and 30, lie 2, 3, 4, 3, and 2 sheets:
/// 1 + 2 + 2 + 2 + 1 = 8 edges, 2 of them open, and 12 open ones besides. Vertices: 6 + 8.
#[test]
fn sheets_that_start_and_end_at_different_places_on_a_line_sew_in_every_order() {
    all_fixes();
    let spans = [[0.0, 20.0], [10.0, 30.0], [5.0, 25.0], [0.0, 30.0]];
    let sheets: Vec<Body> = FOUR_WAYS
        .into_iter()
        .zip(spans)
        .map(|(way, span)| sheet_on_a_line(way, span, 0.0))
        .collect();
    sew_alike(&sheets, &every_order(4), [4, 20, 14], 14, 1);
}

/// The four sheets of the first test with eight squares apart from them later in the list. A ring
/// that had no one way to face was not noticed then: the body was made with faces that faced
/// different ways. Each square adds a face, 4 open edges, 4 vertices, and a shell.
#[test]
fn sheets_on_a_line_face_one_way_with_others_after_them() {
    all_fixes();
    let mut sheets: Vec<Body> = FOUR_WAYS
        .into_iter()
        .zip([20.0, 14.0, 24.0, 11.0])
        .map(|(way, top)| sheet_on_a_line(way, [0.0, top], 0.0))
        .collect();
    sheets.extend((0..8).map(|i| square(100.0 + 2.0 * f64::from(i), 1.0)));
    let mut orders = every_order(4);
    for order in &mut orders {
        order.extend(4..12);
    }
    sew_alike(&sheets, &orders, [12, 18 + 32, 13 + 32], 14 + 32, 9);
}

/// Two rows of upright sheets 2 high crossing two rows 1 high, each cut at the crossings: 4 rows
/// of 3 sheets. On each of the 4 crossing lines, 4 sheets lie below 1 and 2 above: 3 edges, none
/// open, and 3 vertices. The 4 sheets between crossings have a foot and a top besides, the 8 at
/// the ends an upright edge as well: 8 + 24 = 32 edges, all open, and 16 more vertices.
///
/// The rings here close through four crossings, so each crossing must fit the ones before it.
#[test]
fn rows_of_two_heights_that_cross_sew_in_any_order() {
    all_fixes();
    let mut sheets = Vec::new();
    for across in [1.0, 2.0] {
        for (from, to) in [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0)] {
            sheets.push(sheet(&[
                [from, across, 0.0],
                [to, across, 0.0],
                [to, across, 2.0],
                [from, across, 2.0],
            ]));
            sheets.push(sheet(&[
                [across, from, 0.0],
                [across, to, 0.0],
                [across, to, 1.0],
                [across, from, 1.0],
            ]));
        }
    }
    // each start and each step that goes through all twelve
    let orders: Vec<Vec<usize>> = (0..12)
        .flat_map(|start| {
            [1, 5, 7, 11].map(|step| (0..12).map(|i| (start + i * step) % 12).collect())
        })
        .collect();
    sew_alike(&sheets, &orders, [12, 12 + 32, 12 + 16], 32, 1);
}

/// The sheets joined to each other on the line of [`FOUR_WAYS`], as their numbers there, for each
/// edge two of them share, from the lowest up.
fn joined_on_the_line(body: &Body) -> Vec<[usize; 2]> {
    let (record, _) = body.to_record().unwrap();
    let at = |v: u32| record.vertices.get(v as usize).unwrap().point;
    let off = |v: u32| at(v)[0].abs() + at(v)[1].abs() > 1.0;
    let sheet_of = |face: u32| {
        let far = record
            .edges
            .iter()
            .filter(|e| e.uses.iter().any(|u| u.face == face))
            .flat_map(|e| e.vertices)
            .find(|&v| off(v))
            .unwrap();
        FOUR_WAYS
            .iter()
            .position(|[x, y]| x * at(far)[0] + y * at(far)[1] > 1.0)
            .unwrap()
    };
    let mut joined: Vec<(f64, [usize; 2])> = record
        .edges
        .iter()
        .filter(|e| e.uses.len() == 2)
        .map(|e| {
            let mut sheets = [&e.uses[0], &e.uses[1]].map(|u| sheet_of(u.face));
            sheets.sort_unstable();
            (at(e.vertices[0])[2].min(at(e.vertices[1])[2]), sheets)
        })
        .collect();
    joined.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    joined.into_iter().map(|(_, sheets)| sheets).collect()
}

/// An order of the list that 0.72.0 sews right keeps the pairs it has there: up to 11 two pairs,
/// then one up to 14 and one up to 20. The pairs are read from 0.72.0's STEP files of the four
/// sheets, 20, 14, 24, and 11 high.
#[test]
fn an_order_that_was_right_keeps_its_pairs() {
    all_fixes();
    let sheets: Vec<Body> = FOUR_WAYS
        .into_iter()
        .zip([20.0, 14.0, 24.0, 11.0])
        .map(|(way, top)| sheet_on_a_line(way, [0.0, top], 0.0))
        .collect();
    for (order, pairs) in [
        ([0, 2, 3, 1], [[0, 3], [1, 2], [1, 2], [0, 2]]),
        ([1, 0, 2, 3], [[0, 1], [2, 3], [0, 2], [0, 2]]),
        ([2, 0, 3, 1], [[0, 1], [2, 3], [0, 1], [0, 2]]),
        ([1, 2, 0, 3], [[0, 3], [1, 2], [0, 2], [0, 2]]),
        ([3, 2, 1, 0], [[0, 1], [2, 3], [0, 1], [0, 2]]),
    ] {
        let sewn = sew(&order.map(|i| &sheets[i]), 1e-5).unwrap();
        assert_eq!(joined_on_the_line(&sewn.body), pairs, "{order:?}");
    }
}

/// Five and six sheets on a line that start and end at different places, at the angles given in
/// turns. The numbers of edges on the line are half the sheets on each stretch, rounded up.
///
/// - Five: 0 to 1 one sheet, to 2 four, to 4 five, to 6 four: 1 + 2 + 3 + 2 = 8 edges, 2 of them
///   open. With 3 more a sheet, 23 and 17; 5 + 10 vertices.
/// - Six: 0 to 2 three sheets, to 5 six, to 6 five, to 9 four, to 11 one: 2 + 3 + 3 + 2 + 1 = 11
///   edges, 3 open, so 29 and 21; 6 + 12 vertices.
///
/// Here a pair that is fine on its own stretch can leave a later one without partners.
#[test]
fn more_sheets_on_a_line_are_joined_as_far_as_they_can_be() {
    all_fixes();
    let five = [
        (1.0, 6.0, 0.30),
        (1.0, 6.0, 0.53),
        (0.0, 6.0, 0.46),
        (1.0, 4.0, 0.77),
        (2.0, 6.0, 0.60),
    ];
    let six = [
        (2.0, 9.0, 0.282),
        (0.0, 6.0, 0.583),
        (2.0, 11.0, 0.35),
        (0.0, 9.0, 0.771),
        (2.0, 9.0, 0.817),
        (0.0, 5.0, 0.356),
    ];
    let made = |spans: &[(f64, f64, f64)]| -> Vec<Body> {
        spans
            .iter()
            .map(|&(low, high, turns)| {
                let (s, c) = det::sin_cos(turns * std::f64::consts::TAU);
                sheet_on_a_line([c, s], [low, high], 0.0)
            })
            .collect()
    };
    sew_alike(&made(&five), &every_order(5), [5, 23, 15], 17, 1);
    let mut some: Vec<Vec<usize>> = every_order(6).into_iter().step_by(11).collect();
    some.push(vec![4, 2, 0, 1, 5, 3]);
    sew_alike(&made(&six), &some, [6, 29, 18], 21, 1);
}

/// Two walls and two flat rings on one arc of radius 40 that end 100, 120, 70, and 55 degrees
/// round it: the counts of four sheets of different heights on a straight line. 0.72.0 refused
/// every order.
#[test]
fn sheets_on_an_arc_sew_in_every_order() {
    all_fixes();
    let arc = |radius: f64, end: f64| Curve::Arc {
        center: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        reference: [1.0, 0.0, 0.0],
        radius,
        start: 0.0,
        end: end.to_radians(),
    };
    let wall = |end: f64, up: f64| {
        let along = [0.0, 0.0, up];
        extrude(
            &[arc(40.0, end)],
            along,
            20.0,
            0.0,
            DraftCorner::Curvature,
            false,
        )
        .unwrap()
    };
    let ring = |end: f64, other: f64| {
        let (s, c) = det::sin_cos(end.to_radians());
        let (inner, outer) = (other.min(40.0), other.max(40.0));
        // round the outer arc, in, back along the inner one turned over, and out
        let back = Curve::Arc {
            center: [0.0; 3],
            axis: [0.0, 0.0, -1.0],
            reference: [c, s, 0.0],
            radius: inner,
            start: 0.0,
            end: end.to_radians(),
        };
        planar_faces(&[
            arc(outer, end),
            Curve::Line {
                start: [outer * c, outer * s, 0.0],
                end: [inner * c, inner * s, 0.0],
            },
            back,
            Curve::Line {
                start: [inner, 0.0, 0.0],
                end: [outer, 0.0, 0.0],
            },
        ])
        .unwrap()
    };
    let sheets = [
        wall(100.0, 1.0),
        ring(120.0, 55.0),
        wall(70.0, -1.0),
        ring(55.0, 25.0),
    ];
    sew_alike(&sheets, &every_order(4), [4, 18, 13], 14, 1);
}

/// Two boxes 20 wide that share a wall, as 11 loose sheets, in orders that 0.72.0 sews into one
/// closed body, without the wall: 10 faces, 28 - 8 = 20 edges, and 12 vertices. In the first four
/// 0.72.0 refuses the same list without the two far ends (nothing closes then), and only with them
/// closes both spaces, so the pairs of the first pass alone don't tell whether an order is right.
#[test]
fn sheets_round_two_spaces_close_as_before() {
    all_fixes();
    let side = |x: f64, [a, b]: [[f64; 2]; 2]| {
        sheet(&[
            [x, a[0], a[1]],
            [x + 20.0, a[0], a[1]],
            [x + 20.0, b[0], b[1]],
            [x, b[0], b[1]],
        ])
    };
    let end = |x: f64| {
        sheet(&[
            [x, 0.0, 0.0],
            [x, 20.0, 0.0],
            [x, 20.0, 20.0],
            [x, 0.0, 20.0],
        ])
    };
    let round = [
        [[0.0, 0.0], [20.0, 0.0]],
        [[0.0, 20.0], [20.0, 20.0]],
        [[0.0, 0.0], [0.0, 20.0]],
        [[20.0, 0.0], [20.0, 20.0]],
    ];
    let mut sheets: Vec<Body> = round.iter().map(|&s| side(0.0, s)).collect();
    sheets.extend([end(0.0), end(20.0)]);
    sheets.extend(round.iter().map(|&s| side(20.0, s)));
    sheets.push(end(40.0));
    for order in [
        [0, 7, 5, 3, 4, 9, 8, 2, 1, 6, 10],
        [1, 9, 2, 5, 8, 0, 10, 4, 3, 7, 6],
        [10, 8, 7, 3, 4, 5, 0, 9, 2, 1, 6],
        [4, 3, 8, 7, 5, 2, 6, 1, 10, 0, 9],
        [2, 9, 1, 4, 0, 3, 5, 7, 10, 8, 6],
    ] {
        let sewn =
            sew(&order.map(|i| &sheets[i]), 1e-5).unwrap_or_else(|e| panic!("{order:?}: {e}"));
        assert!(sewn.closed, "{order:?}");
        assert_eq!(sewn.body.counts().unwrap(), [10, 20, 12], "{order:?}");
        let check = sewn
            .body
            .check(solidcore_ops::check::CheckLevel::All)
            .unwrap();
        assert!(check.is_valid(), "{order:?}: {check}");
    }
}
