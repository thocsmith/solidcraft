//! Lists of sheets by hand value: which is cut by which, and how far each side is continued. The
//! geometry under it is tested where it is computed (`query::sheet_layout`).

use solidcore::kernel::Kernel;
use solidcore::math::Point3;
use solidcore::primitive::api_curves::create_line_segment;
use solidcore::primitive::api_trim_ops::create_planar_faces;

use super::*;

type P3 = [f64; 3];
/// The middle of a side, and how far the sheet is continued there.
type Length = (P3, f64);

/// The flat sheet with these corners, in order.
fn flat(corners: &[P3]) -> Body {
    let mut k = Kernel::default();
    let ends = corners.iter().zip(corners.iter().cycle().skip(1));
    let sides: Vec<_> = ends
        .map(|(a, b)| create_line_segment(Point3::from(*a), Point3::from(*b)).unwrap())
        .map(solidcore::curve::curve::Curve::from)
        .collect();
    Body::new(create_planar_faces(&mut k, &sides).unwrap())
}

/// z = 0 over x 0..40 and y 0..30.
fn floor() -> Body {
    flat(&[
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [40.0, 30.0, 0.0],
        [0.0, 30.0, 0.0],
    ])
}

/// x = `x` over y 0..30, from z = `low` to 25.
fn wall(x: f64, low: f64) -> Body {
    flat(&[
        [x, 0.0, low],
        [x, 30.0, low],
        [x, 30.0, 25.0],
        [x, 0.0, 25.0],
    ])
}

fn meeting(list: &[(&Body, P3)], extend: bool) -> Meeting {
    let listed: Vec<Listed<'_>> = list
        .iter()
        .map(|(body, keep)| Listed {
            one: true,
            straight: false,
            body,
            keep: std::slice::from_ref(keep),
            near: 1e-6,
        })
        .collect();
    sheets_meeting(&listed, extend, None).unwrap()
}

/// Each sheet's cuts, and its lengths by the middle of the side.
fn check(met: &Meeting, want: &[(&[usize], &[Length])]) {
    assert_eq!(met.sheets.len(), want.len());
    for (i, (sheet, (cut_by, lengths))) in met.sheets.iter().zip(want).enumerate() {
        assert_eq!(sheet.cut_by, *cut_by, "sheet {i}");
        assert_eq!(sheet.lengths.len(), lengths.len(), "{:?}", sheet.lengths);
        for (at, by) in &sheet.lengths {
            let near = |p: &P3| Point3::from(*p).distance(Point3::from(*at)) < 1e-6;
            let found = lengths.iter().find(|(p, _)| near(p));
            let (_, long) = found.unwrap_or_else(|| panic!("sheet {i} continued at {at:?}"));
            // And the room a sheet closed by its cuts is given: 5 % and 1 % of a wall's size.
            let long = long * 1.05 + 0.01 * ((25.0 - long).powi(2) + 900.0).sqrt();
            assert!((by - long).abs() < 1e-5, "sheet {i} at {at:?}: {by}");
        }
    }
}

/// A wall 5 over the middle of a floor goes down 5.
/// Without `extend` the two are left apart, and a note says so.
#[test]
fn a_wall_comes_down_to_a_floor() {
    let (floor, wall) = (floor(), wall(20.0, 5.0));
    let list = [(&floor, [5.0, 15.0, 0.0]), (&wall, [20.0, 15.0, 20.0])];
    let met = meeting(&list, true);
    let down: &[(P3, f64)] = &[([20.0, 15.0, 5.0], 5.0)];
    check(&met, &[(&[1], &[]), (&[0], down)]);
    let places = &met.sheets[1].places;
    let on = |p: &P3| (p[0] - 20.0).abs() < 1e-6 && p[2].abs() < 1e-6;
    assert!(!places.is_empty() && places.iter().all(on), "{places:?}");
    assert!(met.notes.is_empty(), "{:?}", met.notes);

    let met = meeting(&list, false);
    check(&met, &[(&[], &[]), (&[], &[])]);
    let kinds: Vec<Kind> = met.notes.iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [Kind::Apart]);
}

/// Two walls over the floor, 5 and 3 short, and a sheet that meets nothing: the same in the other
/// order, and as without it.
#[test]
fn a_sheet_that_meets_nothing_changes_nothing() {
    let (floor, one, two) = (floor(), wall(10.0, 5.0), wall(30.0, 3.0));
    let far = flat(&[
        [100.0, 100.0, 300.0],
        [110.0, 100.0, 300.0],
        [110.0, 110.0, 300.0],
        [100.0, 110.0, 300.0],
    ]);
    let (low, high): (&[Length], &[Length]) =
        (&[([10.0, 15.0, 5.0], 5.0)], &[([30.0, 15.0, 3.0], 3.0)]);
    let on = (&floor, [20.0, 15.0, 0.0]);
    let (a, b) = ((&one, [10.0, 15.0, 20.0]), (&two, [30.0, 15.0, 20.0]));
    let c = (&far, [105.0, 105.0, 300.0]);
    let met = meeting(&[on, a, b, c], true);
    check(
        &met,
        &[(&[1, 2], &[]), (&[0], low), (&[0], high), (&[], &[])],
    );
    let met = meeting(&[c, b, a, on], true);
    check(
        &met,
        &[(&[], &[]), (&[3], high), (&[3], low), (&[1, 2], &[])],
    );
}

/// A base and two sheets that lean over it and stop short of it and of each other. Which is named
/// first changes neither what cuts what nor how far each is continued.
#[test]
fn the_order_of_the_list_changes_nothing() {
    let base = flat(&[
        [-14.908769, -22.790782, 0.0],
        [14.908769, -22.790782, 0.0],
        [14.908769, 22.790782, 0.0],
        [-14.908769, 22.790782, 0.0],
    ]);
    let one = flat(&[
        [6.550204, 11.863862, 10.047527],
        [-2.217018, 12.083957, 16.384266],
        [6.862163, -7.233772, 29.616772],
        [15.629385, -7.453867, 23.280033],
    ]);
    let two = flat(&[
        [8.146763, 25.651792, 5.556787],
        [-16.383207, 25.651792, 5.556787],
        [-16.383207, 26.755745, 25.975578],
        [8.146763, 26.755745, 25.975578],
    ]);
    let list = [
        (&base, [0.0, 0.0, 0.0]),
        (&one, [6.706183, 2.315045, 19.83215]),
        (&two, [-4.118222, 26.203769, 15.766182]),
    ];
    let first = meeting(&list, true);
    let other = [0, 2, 1];
    let again = meeting(&other.map(|i| list[i]), true);
    for (i, j) in other.into_iter().enumerate() {
        let (now, then) = (&again.sheets[i], &first.sheets[j]);
        let mut cut_by: Vec<usize> = now.cut_by.iter().map(|z| other[*z]).collect();
        cut_by.sort_unstable();
        assert_eq!(cut_by, then.cut_by, "sheet {j}");
        assert_eq!(
            now.lengths.len(),
            then.lengths.len(),
            "sheet {j}: {now:?} {then:?}"
        );
        for (at, by) in &now.lengths {
            let same = |(p, q): &&Length| {
                Point3::from(*p).distance(Point3::from(*at)) < 1e-6 && (q - by).abs() < 1e-6
            };
            assert!(
                then.lengths.iter().any(|l| same(&l)),
                "sheet {j}: {now:?} {then:?}"
            );
        }
    }
}

/// Three upright sheets 20 long, z 0..10, on the sides of the triangle (0, 0), (4, 0), (0, 3): on
/// y = 0 from x = 5, on x = 0 down from y = -1, and on 3x + 4y = 12 from 1 beyond (0, 3). No choice
/// joins all three: the second and the third are the nearest to each other, but the first, on its way
/// to the second, cuts off where they would meet. So the first goes 1 and the third 6, to (4, 0), and
/// the second stays as it is, with a note of where it would meet the third. The same in every order.
#[test]
fn of_three_sheets_round_a_triangle_the_one_left_out_is_named() {
    let upright = |[a, b]: [f64; 2], [c, d]: [f64; 2]| {
        flat(&[[a, b, 0.0], [c, d, 0.0], [c, d, 10.0], [a, b, 10.0]])
    };
    let sheets = [
        (upright([5.0, 0.0], [25.0, 0.0]), [15.0, 0.0, 5.0]),
        (upright([0.0, -1.0], [0.0, -21.0]), [0.0, -11.0, 5.0]),
        (upright([-0.8, 3.6], [-16.8, 15.6]), [-8.8, 9.6, 5.0]),
    ];
    let want = [
        Some(([5.0, 0.0, 5.0], 1.0)),
        None,
        Some(([-0.8, 3.6, 5.0], 6.0)),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let list = order.map(|i| (&sheets[i].0, sheets[i].1));
        let met = meeting(&list, true);
        for (i, sheet) in order.into_iter().zip(&met.sheets) {
            let cut_by: Vec<usize> = sheet.cut_by.iter().map(|z| order[*z]).collect();
            let Some((at, long)) = want[i] else {
                assert!(cut_by.is_empty() && sheet.lengths.is_empty(), "{order:?}");
                continue;
            };
            assert_eq!(cut_by, [2 - i], "{order:?}");
            let [(on, by)] = sheet.lengths[..] else {
                panic!("{order:?}: {:?}", sheet.lengths)
            };
            assert!(Point3::from(on).distance(Point3::from(at)) < 1e-6);
            // With its room: 5 % and 1 % of the sheet's size.
            let long = long * 1.05 + 0.01 * 500.0_f64.sqrt();
            assert!((by - long).abs() < 1e-5, "{order:?}: sheet {i} by {by}");
        }
        let apart = |n: &&Note| n.kind == Kind::Apart;
        let mut between: Vec<_> = met.notes.iter().filter(apart).collect();
        between.retain(|n| {
            let mut of = n.sheets.map(|z| order[z]);
            of.sort_unstable();
            of == [1, 2] && n.at[0].abs() < 1e-6 && (n.at[1] - 3.0).abs() < 1e-6
        });
        assert_eq!(between.len(), 1, "{order:?}: {:?}", met.notes);
    }
}

/// Three upright sheets 10 high that stand round the triangle (0, 0), (40, 0), (0, 40): A on y = 0,
/// x -10..30, 10 short of C; B on x = 0, y -10..50; C from (-8, 48) to (48, -8). A crosses B, and B
/// crosses C. Of A the part before B is kept, which leads away from C. The part that runs toward C
/// still goes the 10 to it and cuts it, as it would if A were drawn that far, and a note names the
/// edge C has there. A itself is cut by B alone. The same in every order; and where A is kept beyond
/// B, it is cut by C too, and nothing is open.
#[test]
fn a_part_that_goes_still_cuts_what_it_runs_toward() {
    let upright = |[a, b]: [f64; 2], [c, d]: [f64; 2]| {
        flat(&[[a, b, 0.0], [c, d, 0.0], [c, d, 10.0], [a, b, 10.0]])
    };
    let a = upright([-10.0, 0.0], [30.0, 0.0]);
    let b = upright([0.0, -10.0], [0.0, 50.0]);
    let c = upright([-8.0, 48.0], [48.0, -8.0]);
    for (keep, cuts_a) in [(-5.0, vec![1]), (20.0, vec![1, 2])] {
        let sheets = [
            (&a, [keep, 0.0, 4.0]),
            (&b, [0.0, 20.0, 4.0]),
            (&c, [20.0, 20.0, 4.0]),
        ];
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let met = meeting(&order.map(|i| sheets[i]), true);
            for (i, sheet) in order.into_iter().zip(&met.sheets) {
                let mut cut_by: Vec<usize> = sheet.cut_by.iter().map(|z| order[*z]).collect();
                cut_by.sort_unstable();
                let want = [cuts_a.clone(), vec![0, 2], vec![0, 1]];
                assert_eq!(cut_by, want[i], "{keep}, {order:?}: sheet {i}");
                if i > 0 {
                    assert!(sheet.lengths.is_empty(), "{:?}", sheet.lengths);
                    continue;
                }
                let [(at, by)] = sheet.lengths[..] else {
                    panic!("{keep}, {order:?}: {:?}", sheet.lengths)
                };
                assert!(Point3::from(at).distance(Point3::new(30.0, 0.0, 5.0)) < 1e-6);
                // With its room: 5 % and 1 % of the sheet's size.
                let long = 10.0 * 1.05 + 0.01 * 1700.0_f64.sqrt();
                assert!((by - long).abs() < 1e-5, "{keep}, {order:?}: {by}");
            }
            let open: Vec<_> = met.notes.iter().map(|n| (n.kind, n.sheets)).collect();
            let places = |[x, y]: [usize; 2]| [order[x], order[y]];
            let named: Vec<_> = open.iter().map(|(k, of)| (*k, places(*of))).collect();
            if keep > 0.0 {
                assert!(named.is_empty(), "{order:?}: {named:?}");
                continue;
            }
            assert_eq!(named, [(Kind::Open, [2, 0])], "{order:?}");
            let [x, y, _] = met.notes[0].at;
            assert!((x - 40.0).abs() < 1e-6 && y.abs() < 1e-6, "{:?}", met.notes);
        }
    }
}

/// The three of [`a_part_that_goes_still_cuts_what_it_runs_toward`] with B 2 short of C, of A and of both:
/// every sheet is cut by the same ones as with B through both. And two upright sheets on opposite sides
/// of a floor z = 0, b on x = 10 from y = 2 to 27, kept below, and a on y = 30, kept above. Where a goes
/// through the floor, b ends at it below, and its upper part still cuts a. Where a stands on the floor, b
/// would go on past its side with nothing to end at: a is left whole, and the two are told of.
#[test]
fn a_gap_elsewhere_changes_no_cut_by_a_part_that_goes() {
    let upright = |[a, b]: [f64; 2], [c, d]: [f64; 2], [low, high]: [f64; 2]| {
        flat(&[[a, b, low], [c, d, low], [c, d, high], [a, b, high]])
    };
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let cuts = |sheets: &[(&Body, [f64; 3]); 3], wanted: [&[usize]; 3], apart: bool| {
        for order in orders {
            let met = meeting(&order.map(|i| sheets[i]), true);
            for (i, sheet) in order.into_iter().zip(&met.sheets) {
                let mut cut_by: Vec<usize> = sheet.cut_by.iter().map(|z| order[*z]).collect();
                cut_by.sort_unstable();
                assert_eq!(cut_by, wanted[i], "{order:?}: sheet {i}");
            }
            let told = met.notes.iter().any(|n| n.kind == Kind::Apart);
            assert_eq!(told, apart, "{order:?}: {:?}", met.notes);
        }
    };
    let a = upright([-10.0, 0.0], [30.0, 0.0], [0.0, 10.0]);
    let c = upright([-8.0, 48.0], [48.0, -8.0], [0.0, 10.0]);
    for [from, to] in [[-10.0, 38.0], [2.0, 50.0], [2.0, 38.0]] {
        let b = upright([0.0, from], [0.0, to], [0.0, 10.0]);
        for (keep, cuts_a) in [(-5.0, &[1][..]), (20.0, &[1, 2][..])] {
            let sheets = [
                (&a, [keep, 0.0, 4.0]),
                (&b, [0.0, 20.0, 4.0]),
                (&c, [20.0, 20.0, 4.0]),
            ];
            cuts(&sheets, [cuts_a, &[0, 2], &[0, 1]], false);
        }
    }
    let floor = flat(&[
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [40.0, 40.0, 0.0],
        [0.0, 40.0, 0.0],
    ]);
    let b = upright([10.0, 2.0], [10.0, 27.0], [-10.0, 20.0]);
    let through = upright([0.0, 30.0], [40.0, 30.0], [-10.0, 20.0]);
    let above = upright([0.0, 30.0], [40.0, 30.0], [2.0, 20.0]);
    let of = |a| {
        [
            (&floor, [30.0, 10.0, 0.0]),
            (&b, [10.0, 15.0, -5.0]),
            (a, [30.0, 30.0, 10.0]),
        ]
    };
    cuts(&of(&through), [&[1, 2], &[0, 2], &[0, 1]], false);
    cuts(&of(&above), [&[1, 2], &[0], &[0]], true);
}

/// Three upright sheets round the triangle (0, 0), (40, 0), (0, 40): A on y = 0 from x = 3 to 50 and B on
/// x = 0 from y = 3 to 50, both 3 short of the corner between them, and C from (-8, 48) to (48, -8). Of A
/// the part past C is kept, which leads away from B. The part C takes away still goes the 3 to the
/// corner, B goes its 3 to it and ends there, and a note names the edge B has there. Where the part of A
/// before C is kept, each of the two ends at the other, and nothing is open.
#[test]
fn two_short_of_each_other_meet_where_the_part_between_goes() {
    let upright = |[a, b]: [f64; 2], [c, d]: [f64; 2]| {
        flat(&[[a, b, 0.0], [c, d, 0.0], [c, d, 10.0], [a, b, 10.0]])
    };
    let a = upright([3.0, 0.0], [50.0, 0.0]);
    let b = upright([0.0, 3.0], [0.0, 50.0]);
    let c = upright([-8.0, 48.0], [48.0, -8.0]);
    let short = [Some([3.0, 0.0, 5.0]), Some([0.0, 3.0, 5.0]), None];
    for (keep, cuts_a) in [(45.0, vec![2]), (20.0, vec![1, 2])] {
        let sheets = [
            (&a, [keep, 0.0, 4.0]),
            (&b, [0.0, 20.0, 4.0]),
            (&c, [20.0, 20.0, 4.0]),
        ];
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let met = meeting(&order.map(|i| sheets[i]), true);
            for (i, sheet) in order.into_iter().zip(&met.sheets) {
                let mut cut_by: Vec<usize> = sheet.cut_by.iter().map(|z| order[*z]).collect();
                cut_by.sort_unstable();
                let want = [cuts_a.clone(), vec![0, 2], vec![0, 1]];
                assert_eq!(cut_by, want[i], "{keep}, {order:?}: sheet {i}");
                let Some(side) = short[i] else {
                    assert!(sheet.lengths.is_empty(), "{:?}", sheet.lengths);
                    continue;
                };
                let [(at, by)] = sheet.lengths[..] else {
                    panic!("{keep}, {order:?}: {:?}", sheet.lengths)
                };
                assert!(Point3::from(at).distance(Point3::from(side)) < 1e-6);
                // With its room: 5 % and 1 % of the sheet's size.
                let long = 3.0 * 1.05 + 0.01 * 2309.0_f64.sqrt();
                assert!((by - long).abs() < 1e-5, "{keep}, {order:?}: {by}");
            }
            let of = met
                .notes
                .iter()
                .map(|n| (n.kind, n.sheets.map(|z| order[z])));
            let of: Vec<_> = of.collect();
            if keep < 40.0 {
                assert!(of.is_empty(), "{order:?}: {of:?}");
                continue;
            }
            assert_eq!(of, [(Kind::Open, [1, 0])], "{order:?}");
            let [x, y, _] = met.notes[0].at;
            assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "{:?}", met.notes);
        }
    }
}

/// Two upright sheets, z -10..20, both 3 short of the corner (0, 0) between them, on opposite sides of a
/// floor z = 0 through both: A on y = 0 is kept above it and B on x = 0 below. What stays of each would go
/// on past its side with nothing to end at, so both stay as they are, and a note names them.
#[test]
fn two_short_of_each_other_on_opposite_sides_of_a_floor_are_named() {
    let upright = |[a, b]: [f64; 2], [c, d]: [f64; 2]| {
        flat(&[[a, b, -10.0], [c, d, -10.0], [c, d, 20.0], [a, b, 20.0]])
    };
    let floor = flat(&[
        [-10.0, -10.0, 0.0],
        [40.0, -10.0, 0.0],
        [40.0, 40.0, 0.0],
        [-10.0, 40.0, 0.0],
    ]);
    let (a, b) = (
        upright([3.0, 0.0], [40.0, 0.0]),
        upright([0.0, 3.0], [0.0, 40.0]),
    );
    let sheets = [
        (&floor, [20.0, 20.0, 0.0]),
        (&a, [20.0, 0.0, 10.0]),
        (&b, [0.0, 20.0, -5.0]),
    ];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [2, 1, 0]] {
        let met = meeting(&order.map(|i| sheets[i]), true);
        for (i, sheet) in order.into_iter().zip(&met.sheets) {
            let cut_by = sheet.cut_by.iter().map(|z| order[*z]);
            assert_eq!(cut_by.filter(|z| i + z == 3).count(), 0, "{order:?}");
            assert!(sheet.lengths.is_empty(), "{order:?}: {:?}", sheet.lengths);
        }
        let mut apart = met.notes.iter().filter(|n| n.kind == Kind::Apart);
        let named = apart.next().map(|n| n.sheets.map(|z| order[z] + 1));
        assert!(
            named.is_some_and(|[i, j]| i * j == 6) && apart.next().is_none(),
            "{order:?}: {:?}",
            met.notes
        );
    }
}

/// Two walls through a floor, at x = 10 and x = 30, of which the part at x < 10 is kept: the first cuts
/// it, and what stays of it ends there; the second doesn't come to that, and is only cut by the floor
/// itself. All touch as drawn but the walls. Where only the floor and the second may cut each other, the
/// first is left alone, and where only the floor may be cut by it, so is the second.
#[test]
fn only_the_cuts_asked_for_are_made() {
    let (floor, one, two) = (floor(), wall(10.0, -5.0), wall(30.0, -5.0));
    let of = |body, keep| Listed {
        one: true,
        straight: false,
        body,
        keep,
        near: 1e-6,
    };
    let list = [
        of(&floor, &[[5.0, 15.0, 0.0]]),
        of(&one, &[[10.0, 15.0, 20.0]]),
        of(&two, &[[30.0, 15.0, 20.0]]),
    ];
    let of = |met: &Meeting, by: fn(&Meets) -> &Vec<usize>| -> Vec<Vec<usize>> {
        met.sheets.iter().map(|s| by(s).clone()).collect()
    };
    let met = sheets_meeting(&list, false, None).unwrap();
    assert_eq!(met.touching, [[0, 1], [0, 2]]);
    assert_eq!(of(&met, |s| &s.cut_by), [vec![1], vec![0], vec![0]]);
    assert_eq!(of(&met, |s| &s.ends_at), [vec![1], vec![0], vec![0]]);
    let met = sheets_meeting(&list, false, Some(&[[0, 2]])).unwrap();
    assert_eq!(of(&met, |s| &s.cut_by), [vec![2], vec![], vec![]]);
    let met = sheets_meeting(&list, false, Some(&[[0, 2], [2, 0]])).unwrap();
    assert_eq!(met.touching, [[0, 1], [0, 2]]);
    assert_eq!(of(&met, |s| &s.cut_by), [vec![2], vec![], vec![0]]);
    assert_eq!(of(&met, |s| &s.ends_at), [vec![2], vec![], vec![0]]);
}
