//! Layouts by hand: which places hang together, asked at the middles of lines that cut nothing.

use super::super::sheet_contacts::Standing;
use super::*;
use crate::error::SolidError;
use crate::math::det::DetMath;

/// The sheet over `from..to`; its sides are 0 at the bottom, 1 on the right, 2 at the top, 3 on the
/// left.
fn rectangle([a, b]: Place, [c, d]: Place, keep: &[Place]) -> Laid {
    let ring = [[a, b], [c, b], [c, d], [a, d], [a, b]];
    let side = |(edge, (p, q)): (usize, (Place, Place))| Side {
        edge,
        line: vec![p, q],
        at: vec![0.0, 1.0],
        free: true,
        limit: f64::INFINITY,
    };
    Laid {
        charts: vec![Chart {
            outline: parts(&ring).enumerate().map(side).collect(),
            holes: Vec::new(),
            whole: None,
        }],
        keep: keep.iter().map(|p| (0, *p)).collect(),
        size: dist([a, b], [c, d]),
        near: 1e-6,
        one: true,
    }
}

/// A hole with these corners, in order, its edges numbered from `first`.
fn hole(corners: &[Place], first: usize) -> Vec<Side> {
    let next = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(next).enumerate();
    let mut hole: Vec<Side> = sides
        .map(|(i, (p, q))| Side {
            edge: first + i,
            line: vec![*p, *q],
            at: vec![0.0, 1.0],
            free: false,
            limit: f64::INFINITY,
        })
        .collect();
    // Drawn the way an outline runs; the face is outside it.
    hole.reverse();
    for side in &mut hole {
        side.line.reverse();
        side.at.reverse();
    }
    hole
}

/// A curve on sheet 0, chart `chart`, that it shares with `by`.
fn curve(by: usize, chart: usize, line: &[Place]) -> Shared {
    Shared {
        sheets: [0, by],
        charts: [chart, 0],
        chain: 0,
        line: line.iter().map(|p| [*p, [0.0; 2]]).collect(),
        within: 0.0,
        wide: true,
        past: [false; 2],
    }
}

/// Whether one of the two cells beside a curve stays.
fn on(staying: &BTreeSet<usize>, beside: [Option<usize>; 2]) -> bool {
    beside.iter().flatten().any(|c| staying.contains(c))
}

/// Whether the place of each of `asked`, each a chart and a place, stays: sheet 0 continued at
/// `sides` and cut by all the `curves`, of which those by a sheet of `stop` end within it.
fn stays(
    laid: &Laid,
    curves: &[Shared],
    stop: &[usize],
    sides: &[usize],
    asked: &[(usize, Place)],
) -> Vec<bool> {
    stays_between(laid, curves, &[], stop, sides, asked)
}

/// [`stays`], the `curves` with these `ends`.
fn stays_between(
    laid: &Laid,
    curves: &[Shared],
    ends: &[[CurveEnd; 2]],
    stop: &[usize],
    sides: &[usize],
    asked: &[(usize, Place)],
) -> Vec<bool> {
    // A short line at each place, by sheet 99, which cuts nothing.
    let mut all = curves.to_vec();
    all.extend(asked.iter().map(|(chart, [x, y])| Shared {
        within: 1e-9,
        ..curve(99, *chart, &[[x - 0.01, *y], [x + 0.01, *y]])
    }));
    let stops = |s: &Shared| s.sheets[1] == 99 || stop.contains(&s.sheets[1]);
    let (cells, beside) = cells(0, laid, &all, &[], ends, &stops, &mut || Ok(())).unwrap();
    let staying = cells.staying(|k| sides.contains(&k), |z| z != 99 && !stop.contains(&z));
    (curves.len()..all.len())
        .map(|of| on(&staying, cells_at(&beside, of, 0.5)))
        .collect()
}

/// A sheet over 0..40 by 0..30, cut at x = 10 and x = 30, keeps the part with the point: also where
/// that is a hair, a ten-thousandth, from the cut, and both parts with a point in each. Past its top
/// it goes on between the cuts, where it is continued there, without end.
#[test]
fn a_cut_parts_a_sheet_from_side_to_side() {
    let across = [
        curve(1, 0, &[[10.0, -100.0], [10.0, 100.0]]),
        curve(1, 0, &[[30.0, -100.0], [30.0, 100.0]]),
    ];
    let at = [5.0, 20.0, 35.0].map(|x| (0, [x, 15.0]));
    let of = |keep: &[Place]| {
        let laid = rectangle([0.0, 0.0], [40.0, 30.0], keep);
        stays(&laid, &across, &[], &[], &at)
    };
    assert_eq!(of(&[[20.0, 5.0]]), [false, true, false]);
    assert_eq!(of(&[[10.0 - 1e-4, 5.0]]), [true, false, false]);
    assert_eq!(of(&[[10.0 + 1e-4, 5.0]]), [false, true, false]);
    assert_eq!(of(&[[5.0, 5.0], [35.0, 25.0]]), [true, false, true]);
    // The middle of a part is on the line between two of its triangles.
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 15.0]]);
    let (found, _) = cells(0, &laid, &across, &[], &[], &|_| false, &mut || Ok(())).unwrap();
    assert_eq!(found.keep.len(), 1);
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 5.0]]);
    let over = [(0, [20.0, 50.0]), (0, [5.0, 50.0])];
    assert_eq!(stays(&laid, &across, &[], &[], &over), [false, false]);
    assert_eq!(stays(&laid, &across, &[], &[2], &over), [true, false]);
    let (cells, _) = cells(0, &laid, &across, &[], &[], &|_| false, &mut || Ok(())).unwrap();
    let staying = cells.staying(|k| k == 2, |_| true);
    let endless: BTreeSet<usize> = staying
        .iter()
        .flat_map(|c| cells.cells[*c].endless.iter().copied())
        .collect();
    assert_eq!(endless, BTreeSet::from([2]));
}

/// An arc unrolled, over -10..10 by 0..10, on a cylinder that ends at -30 and at 30, opposite its
/// middle, and cut along a curve from end to end of that: its two parts hang together nowhere, not
/// round the ends of the curve, where there is no more surface. A curve that ends at 20, short of the
/// surface's end, does lead round, once the arc is continued there.
#[test]
fn nothing_leads_round_a_curve_where_the_surface_ends() {
    let mut laid = rectangle([-10.0, 0.0], [10.0, 10.0], &[[0.0, 1.0]]);
    laid.charts[0].whole = Some([[-30.0, -500.0], [30.0, 500.0]]);
    let asked = [[0.0, 4.0], [0.0, 6.0], [-29.0, 2.0], [-29.0, 9.0]].map(|p| (0, p));
    let of = |to: Place| {
        let bow = Shared {
            within: 1e-6,
            ..curve(1, 0, &[[-30.0, 8.0], [0.0, 5.0], to])
        };
        stays(&laid, &[bow], &[], &[0, 1, 2, 3], &asked)
    };
    assert_eq!(of([30.0, 8.0]), [true, false, true, false]);
    assert_eq!(of([20.0, 6.0]), [true; 4]);
}

/// A sheet over -10..10 both ways, cut along a line at any angle, 2 from its middle, and continued at
/// every side: its two parts hang together nowhere, not round the end of the line far out either.
#[test]
fn nothing_leads_round_the_end_of_a_cut() {
    for i in 0..360 {
        let turn = (f64::from(i) + 0.37).to_radians();
        let (c, s) = (turn.det_cos(), turn.det_sin());
        let at = |along: f64, off: f64| [along * c - off * s, along * s + off * c];
        let cut = [curve(1, 0, &[at(-90.0, 2.0), at(90.0, 2.0)])];
        let laid = rectangle([-10.0, -10.0], [10.0, 10.0], &[[0.1, 0.2]]);
        let asked = [at(1.0, -3.0), at(1.0, 6.0), at(70.0, 1.0), at(70.0, 3.0)].map(|p| (0, p));
        let stay = stays(&laid, &cut, &[], &[0, 1, 2, 3], &asked);
        assert_eq!(stay, [true, false, true, false], "{i}");
    }
}

/// Continued below, where a cut 20 down closes it, and to the right, where nothing does: only the
/// right goes on without end, also past the corner between the two.
#[test]
fn only_the_side_nothing_closes_is_endless() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 5.0]]);
    let below = [curve(1, 0, &[[-100.0, -20.0], [100.0, -20.0]])];
    let (found, _) = cells(0, &laid, &below, &[], &[], &|_| false, &mut || Ok(())).unwrap();
    let staying = found.staying(|k| k < 2, |_| true);
    assert_eq!(staying.len(), 4);
    let endless = staying.iter().flat_map(|c| &found.cells[*c].endless);
    assert_eq!(endless.collect::<BTreeSet<_>>(), BTreeSet::from([&1]));
}

/// A curve that ends within the sheet, one that comes from the edge to a hole, and one that touches
/// the edge without crossing it leave the sheet in one. From edge to edge over the hole it is parted.
#[test]
fn a_curve_parts_a_sheet_only_right_across() {
    let mut laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 5.0]]);
    laid.charts[0].holes = vec![hole(
        &[[15.0, 10.0], [25.0, 10.0], [25.0, 20.0], [15.0, 20.0]],
        4,
    )];
    let over = [(0, [20.0, 25.0])];
    let ends = curve(1, 0, &[[-50.0, 15.0], [12.0, 15.0]]);
    assert_eq!(stays(&laid, &[ends], &[1], &[], &over), [true]);
    let mut slit = curve(1, 0, &[[-50.0, 15.0], [15.0, 15.0]]);
    slit.within = 1e-9;
    assert_eq!(stays(&laid, &[slit], &[], &[], &over), [true]);
    let touches = curve(1, 0, &[[-50.0, 30.0], [90.0, 30.0]]);
    assert_eq!(stays(&laid, &[touches], &[], &[], &over), [true]);
    let across = curve(1, 0, &[[-50.0, 15.0], [90.0, 15.0]]);
    assert_eq!(stays(&laid, &[across], &[], &[], &over), [false]);
}

/// An arch by sheet 1 with its feet within the sheet at y = 5, and a line by sheet 2 across it at
/// y = 10. Over the line the arch parts the sheet where that line cuts too, and only there: under it,
/// and without it, one can go round its feet.
#[test]
fn a_curve_that_ends_within_a_sheet_parts_what_another_closes() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 25.0]]);
    let arch = Shared {
        within: 1e-6,
        ..curve(
            1,
            0,
            &[[10.0, 5.0], [10.0, 20.0], [30.0, 20.0], [30.0, 5.0]],
        )
    };
    let line = curve(2, 0, &[[-50.0, 10.0], [90.0, 10.0]]);
    let stops = |s: &Shared| s.sheets[1] == 1;
    let all = [arch, line];
    let (cells, beside) = cells(0, &laid, &all, &[], &[], &stops, &mut || Ok(())).unwrap();
    let parted = |t: f64, by_the_line: bool| {
        let x = Standing {
            cells: cells_at(&beside, 0, t).into_iter().flatten().collect(),
            loose: true,
            ..Standing::default()
        };
        cells.closed_off(&x, 1, |z| z == 2 && by_the_line)
    };
    assert_eq!([parted(1.5, true), parted(1.5, false)], [true, false]);
    assert_eq!([parted(0.1, true), parted(0.1, false)], [false, false]);
    // What stays is what is over the line and outside the arch.
    let inside = cells_at(&beside, 0, 1.5).map(Option::unwrap);
    let staying = cells.staying(|_| false, |z| z == 1 || z == 2);
    assert_eq!(inside.map(|c| staying.contains(&c)), [true, false]);
    let staying = cells.staying(|_| false, |z| z == 1);
    assert!(inside.iter().all(|c| staying.contains(c)));
}

/// A sheet of two surfaces, folded at y = 15, cuts along x = 20 below the fold and along y = 15 to the
/// right of it. Its surfaces go on past the fold without it: the sheet keeps all but the corner that
/// the two cut off together.
#[test]
fn a_surface_that_goes_on_without_its_sheet_parts_nothing() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 5.0]]);
    let bent = [
        curve(1, 0, &[[20.0, -90.0], [20.0, 90.0]]),
        curve(1, 0, &[[-90.0, 15.0], [90.0, 15.0]]),
    ];
    let away: [Away; 2] = [
        [Vec::new(), vec![[105.0 / 180.0, f64::INFINITY]]],
        [Vec::new(), vec![[f64::NEG_INFINITY, 110.0 / 180.0]]],
    ];
    let mut probes = bent.to_vec();
    for [x, y] in [[10.0, 25.0], [30.0, 25.0], [30.0, 5.0]] {
        probes.push(Shared {
            within: 1e-9,
            ..curve(2, 0, &[[x - 0.01, y], [x + 0.01, y]])
        });
    }
    let stops = |s: &Shared| s.sheets[1] == 2;
    let (cells, beside) = cells(0, &laid, &probes, &away, &[], &stops, &mut || Ok(())).unwrap();
    let staying = cells.staying(|_| false, |z| z == 1);
    let stays = [2, 3, 4].map(|of| on(&staying, cells_at(&beside, of, 0.5)));
    assert_eq!(stays, [true, true, false]);
}

/// A sheet over 0..40 by 0..30 and a bent curve that ends within it at (20, 12): it parts the sheet
/// where the cut along it runs straight on from there, and then leaves by the left side at y = 14.
#[test]
fn a_curve_parts_a_sheet_where_its_cut_runs_on_past_its_end() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[35.0, 3.0]]);
    let asked = [[35.0, 25.0], [5.0, 3.0], [1.0, 13.0], [1.0, 15.0]].map(|p| (0, p));
    let of = |past: [bool; 2]| {
        let bow = Shared {
            within: 1e-6,
            past,
            ..curve(1, 0, &[[20.0, 12.0], [30.0, 11.0], [45.0, 12.0]])
        };
        stays(&laid, &[bow], &[], &[], &asked)
    };
    assert_eq!(of([true, false]), [false, true, true, false]);
    assert_eq!(of([false, true]), [true; 4]);
}

/// A closed curve parts what is within it from the rest.
#[test]
fn a_closed_curve_parts_its_inside() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 15.0]]);
    let mut ring = curve(
        1,
        0,
        &[
            [10.0, 5.0],
            [30.0, 5.0],
            [30.0, 25.0],
            [10.0, 25.0],
            [10.0, 5.0],
        ],
    );
    ring.within = 1e-6;
    let at = [(0, [25.0, 20.0]), (0, [35.0, 20.0])];
    assert_eq!(stays(&laid, &[ring], &[], &[], &at), [true, false]);
}

/// Two sheets that cut in one line, known to a millionth, or one a ten-millionth beside the other:
/// the line belongs to what stays, whichever of them is asked.
#[test]
fn lines_nearer_than_they_are_known_are_one() {
    for beside in [0.0, 1e-7, -1e-7] {
        let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 15.0]]);
        let one = curve(1, 0, &[[20.0, -90.0], [20.0, 90.0]]);
        let x = 20.0 + beside;
        let two = curve(2, 0, &[[x, -90.0], [x, 10.0], [x, 90.0]]);
        let stops = |_: &Shared| false;
        let (cells, along) =
            cells(0, &laid, &[one, two], &[], &[], &stops, &mut || Ok(())).unwrap();
        let staying = cells.staying(|_| false, |_| true);
        assert_eq!(staying.len(), 1);
        for (of, t) in [(0, 0.55), (1, 1.05)] {
            assert!(on(&staying, cells_at(&along, of, t)), "{beside}, {of}");
        }
    }
}

/// A pipe unrolled, 60 round and 20 high, its seam at 0 and 60, cut along it at 10 and at 40: a
/// point at 5 keeps 40 to 60 as well, over the seam, and so does one at 55. The same past its top,
/// between the seams carried on. A curve round it at half its height parts it across the seam too.
#[test]
fn a_sheet_closed_all_round_hangs_together_over_its_seam() {
    let pipe = |keep: Place| {
        let mut laid = rectangle([0.0, 0.0], [60.0, 20.0], &[keep]);
        let outline = &mut laid.charts[0].outline;
        // The left side is the right one's edge, run down.
        outline[3].edge = 1;
        outline[3].at = vec![1.0, 0.0];
        outline[1].free = false;
        outline[3].free = false;
        laid
    };
    let along = [
        curve(1, 0, &[[10.0, -100.0], [10.0, 100.0]]),
        curve(1, 0, &[[40.0, -100.0], [40.0, 100.0]]),
    ];
    let at = [5.0, 25.0, 55.0].map(|x| (0, [x, 12.0]));
    for x in [5.0, 55.0] {
        assert_eq!(
            stays(&pipe([x, 3.0]), &along, &[], &[], &at),
            [true, false, true]
        );
    }
    // The top part of what is past 40 is cut off from below, not from beside.
    let mut over = along.to_vec();
    over.push(curve(2, 0, &[[40.0, 20.0], [60.0, 20.0]]));
    over[2].within = 1e-9;
    let past = [(0, [5.0, 25.0]), (0, [55.0, 25.0]), (0, [25.0, 25.0])];
    let laid = pipe([5.0, 3.0]);
    assert_eq!(stays(&laid, &over, &[], &[2], &past), [true, true, false]);
    assert_eq!(stays(&laid, &over, &[], &[], &past), [false; 3]);
    let round = curve(1, 0, &[[0.0, 10.0], [60.0, 10.0]]);
    assert_eq!(stays(&laid, &[round], &[], &[], &at), [false; 3]);
}

/// Two charts folded along an edge, the second measured the other way round. A sheet that cuts both
/// across the fold parts them together, and one along the fold parts one from the other.
#[test]
fn two_charts_hang_together_along_their_fold() {
    let mut laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 5.0]]);
    let mut two = rectangle([0.0, 0.0], [20.0, 30.0], &[]).charts.remove(0);
    for (i, side) in two.outline.iter_mut().enumerate() {
        side.edge = if i == 3 { 1 } else { 10 + i };
    }
    // Its left side runs down, the first chart's right side up.
    two.outline[3].at = vec![1.0, 0.0];
    two.outline[3].free = false;
    laid.charts[0].outline[1].free = false;
    laid.charts.push(two);
    let across = [
        curve(1, 0, &[[-90.0, 12.0], [90.0, 12.0]]),
        curve(1, 1, &[[-90.0, 12.0], [90.0, 12.0]]),
    ];
    let at = [(0, [20.0, 20.0]), (1, [10.0, 6.0]), (1, [10.0, 20.0])];
    assert_eq!(stays(&laid, &[], &[], &[], &at), [true; 3]);
    assert_eq!(stays(&laid, &across, &[], &[], &at), [false, true, false]);
    let fold = [curve(1, 0, &[[40.0, -90.0], [40.0, 90.0]])];
    assert_eq!(stays(&laid, &fold, &[], &[], &at), [true, false, false]);
}

/// Many lines that nearly meet in one place, and polylines over each other: the net is made, and
/// each part of the sheet is on the side of every line that its middle is on.
#[test]
fn lines_through_nearly_one_place_are_joined() {
    let laid = rectangle([-20.0, -20.0], [20.0, 20.0], &[[19.0, 0.3]]);
    let mut lines = Vec::new();
    for i in 0..12_u32 {
        let a = f64::from(i) * std::f64::consts::PI / 12.0;
        let (c, s) = (crate::math::det::cos(a), crate::math::det::sin(a));
        let off = 1e-7 * f64::from(i * i % 7);
        let at = |t: f64| [t * c - off * s, t * s + off * c];
        lines.push(curve(1 + i as usize, 0, &[at(-70.0), at(0.1), at(70.0)]));
    }
    let wedge = |a: f64| {
        let r = a.to_radians();
        (
            0,
            [
                10.0 * crate::math::det::cos(r),
                10.0 * crate::math::det::sin(r),
            ],
        )
    };
    let at = [wedge(7.5), wedge(-7.5), wedge(22.5), wedge(187.5)];
    assert_eq!(
        stays(&laid, &lines, &[], &[], &at),
        [true, false, false, false]
    );
}

/// A stop asked for is passed on.
#[test]
fn a_stop_ends_the_joining() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 5.0]]);
    let across = [curve(1, 0, &[[10.0, -100.0], [10.0, 100.0]])];
    let mut poll = || Err(SolidError::cancelled("test"));
    let stopped = cells(0, &laid, &across, &[], &[], &|_| false, &mut poll);
    assert!(stopped.unwrap_err().is_cancelled());
}

/// A plate with a hole and a sheet that goes on from the hole's lower edge, 15 long: the two hang
/// together there, all of it or, cut across the hole's middle, the half with the point; past the
/// cut, on the sheet's own chart, nothing does.
#[test]
fn a_surface_joined_at_a_hole_hangs_together_with_the_sheet() {
    let mut laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[5.0, 5.0]]);
    laid.charts[0].holes = vec![hole(
        &[[15.0, 10.0], [25.0, 10.0], [25.0, 20.0], [15.0, 20.0]],
        4,
    )];
    let mut on = rectangle([15.0, 0.0], [25.0, 15.0], &[]).charts.remove(0);
    for (side, edge) in on.outline.iter_mut().zip([4, 10, 11, 12]) {
        side.edge = edge;
        side.free = edge != 4;
    }
    laid.charts.push(on);
    let at = [(1, [16.0, 7.0]), (1, [24.0, 7.0])];
    assert_eq!(stays(&laid, &[], &[], &[], &at), [true, true]);
    let across = [
        curve(1, 0, &[[20.0, -100.0], [20.0, 100.0]]),
        curve(1, 1, &[[20.0, -100.0], [20.0, 100.0]]),
    ];
    assert_eq!(stays(&laid, &across, &[], &[], &at), [true, false]);
}

/// Two straight lines come up through a sheet over 0..40 by 0..30 and end in one point, (20, 20), as
/// a flat sheet through a cone's tip has them. What lies between them below it goes, and the sheet
/// hangs together over it: neither line parts it past the point.
#[test]
fn two_lines_that_end_in_a_point_part_nothing_past_it() {
    let laid = rectangle([0.0, 0.0], [40.0, 30.0], &[[20.0, 25.0]]);
    let lines = [
        curve(1, 0, &[[0.0, -20.0], [20.0, 20.0]]),
        curve(1, 0, &[[40.0, -20.0], [20.0, 20.0]]),
    ];
    let tip = CurveEnd {
        joined: true,
        leaves: true,
    };
    let ends = [[CurveEnd::default(), tip]; 2];
    let at = [
        [2.0, 25.0],
        [38.0, 25.0],
        [2.0, 5.0],
        [38.0, 5.0],
        [20.0, 5.0],
    ]
    .map(|p| (0, p));
    assert_eq!(
        stays_between(&laid, &lines, &ends, &[], &[], &at),
        [true, true, true, true, false]
    );
}
