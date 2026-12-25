//! Lists of sheets by hand value: flat ones given by their planes and boxes, round ones unrolled.

use super::super::sheet_contacts::settle;
use super::*;
use crate::math::det::DetMath;

type P3 = [f64; 3];

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn on(o: P3, d: P3, t: f64) -> P3 {
    [o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]]
}

/// A flat sheet: the box `from..to` in the axes `x`, `y` (square to each other, unit) at `o`. Its
/// sides are 0 at the low y, 1 at the high x, 2 at the high y, 3 at the low x.
struct Flat {
    o: P3,
    x: P3,
    y: P3,
    from: Place,
    to: Place,
    keep: P3,
}

impl Flat {
    fn place(&self, p: P3) -> Place {
        let d = [p[0] - self.o[0], p[1] - self.o[1], p[2] - self.o[2]];
        [dot(d, self.x), dot(d, self.y)]
    }

    fn laid(&self) -> Laid {
        rectangle(self.from, self.to, self.place(self.keep))
    }
}

fn rectangle([a, b]: Place, [c, d]: Place, keep: Place) -> Laid {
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
        keep: vec![(0, keep)],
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

/// z = `z` over a box in x and y.
fn level(z: f64, x: [f64; 2], y: [f64; 2], keep: P3) -> Flat {
    Flat {
        o: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        from: [x[0], y[0]],
        to: [x[1], y[1]],
        keep,
    }
}

/// x = `x` over a box in y and z.
fn across_x(x: f64, y: [f64; 2], z: [f64; 2], keep: P3) -> Flat {
    Flat {
        o: [x, 0.0, 0.0],
        x: [0.0, 1.0, 0.0],
        y: [0.0, 0.0, 1.0],
        from: [y[0], z[0]],
        to: [y[1], z[1]],
        keep,
    }
}

/// y = `y` over a box in x and z.
fn across_y(y: f64, x: [f64; 2], z: [f64; 2], keep: P3) -> Flat {
    Flat {
        o: [0.0, y, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, 1.0],
        from: [x[0], z[0]],
        to: [x[1], z[1]],
        keep,
    }
}

/// The line two planes square to each other share, 1e4 each way; none where they are parallel.
fn shared(i: usize, a: &Flat, j: usize, b: &Flat) -> Option<Shared> {
    let (n, m) = (cross(a.x, a.y), cross(b.x, b.y));
    let d = cross(n, m);
    if dot(d, d) < 0.5 {
        return None;
    }
    let p = on(on([0.0; 3], n, dot(a.o, n)), m, dot(b.o, m));
    let line = [-1e4, 1e4]
        .map(|t| on(p, d, t))
        .map(|q| [a.place(q), b.place(q)]);
    Some(Shared {
        sheets: [i, j],
        charts: [0, 0],
        chain: 0,
        line: line.to_vec(),
        within: 0.0,
        wide: true,
        past: [false; 2],
    })
}

/// Sheet 0 of the round lists is unrolled from radius 10: 45 degrees of it is `10 pi / 4`.
fn decided(laid: &[Laid], all: &[Shared], round: bool) -> (Taken, Contacts) {
    let turned = |[p, q]: [Place; 2]| (p[0] - q[0]).abs() > 2.5 * std::f64::consts::PI;
    let straight =
        |sheet: usize, _: usize, way: [Place; 2]| Ok(!(round && sheet == 0 && turned(way)));
    let taken = stretches(laid, all, &straight, &mut || Ok(())).unwrap();
    let met = settle(&taken.cells, &taken.stretches, &mut || Ok(())).unwrap();
    (taken, met)
}

fn flat(list: &[Flat]) -> (Taken, Contacts) {
    let laid: Vec<Laid> = list.iter().map(Flat::laid).collect();
    let mut all = Vec::new();
    for (j, b) in list.iter().enumerate() {
        let before = list.iter().enumerate().take(j);
        all.extend(before.filter_map(|(i, a)| shared(i, a, j, b)));
    }
    decided(&laid, &all, false)
}

fn assert_lengths(taken: &Taken, met: &Contacts, want: &[((usize, usize), f64)]) {
    let got = taken.lengths(met);
    let sides: Vec<_> = want.iter().map(|w| w.0).collect();
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), sides, "{got:?}");
    for (side, by) in want {
        assert!((got[side] - by).abs() < 1e-3, "{side:?}: {got:?}, not {by}");
    }
}

/// Base z = 0, x 3..40, y 4..30; A on x = 0, y 5..30, z 2..20; B on y = 0, x 6..40, z 1..25: every
/// sheet is short of both others by a length of its own. Each side goes as far as its own gap.
#[test]
fn a_corner_of_uneven_gaps_takes_a_length_for_each_side() {
    let (taken, met) = flat(&[
        level(0.0, [3.0, 40.0], [4.0, 30.0], [20.0, 20.0, 0.0]),
        across_x(0.0, [5.0, 30.0], [2.0, 20.0], [0.0, 20.0, 10.0]),
        across_y(0.0, [6.0, 40.0], [1.0, 25.0], [20.0, 0.0, 10.0]),
    ]);
    assert_eq!(met.cuts.len(), 6);
    let want = [
        ((0, 0), 4.0),
        ((0, 3), 3.0),
        ((1, 0), 2.0),
        ((1, 3), 5.0),
        ((2, 0), 1.0),
        ((2, 3), 6.0),
    ];
    assert_lengths(&taken, &met, &want);
}

/// Floor z = 0 and shelf z = 5, x 0..40, y 0..30; X on x = 20, z 8..20; End on y = 30, z -1..25. X
/// comes down 3 to the shelf. The floor lies past the shelf and is not cut by X, nor X by it.
#[test]
fn a_sheet_over_a_shelf_does_not_cut_the_floor_below() {
    let (taken, met) = flat(&[
        level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]),
        level(5.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 5.0]),
        across_x(20.0, [0.0, 30.0], [8.0, 20.0], [20.0, 15.0, 12.0]),
        across_y(30.0, [0.0, 40.0], [-1.0, 25.0], [5.0, 30.0, 3.0]),
    ]);
    assert!(met.cuts.contains(&(1, 2)) && met.cuts.contains(&(2, 1)));
    assert!(!met.cuts.contains(&(0, 2)) && !met.cuts.contains(&(2, 0)));
    assert_lengths(&taken, &met, &[((2, 0), 3.0)]);
}

/// Wall y = 0, x 0..100, z 5..30; a strip z = 2, 4 wide, y -10..10. Wherever along the wall the
/// strip lies, the wall comes down 3 to it.
#[test]
fn a_narrow_sheet_is_met_wherever_it_lies_along_a_side() {
    for x in [0.5, 15.0, 18.0, 20.0, 47.3, 95.5] {
        let (taken, met) = flat(&[
            across_y(0.0, [0.0, 100.0], [5.0, 30.0], [50.0, 0.0, 20.0]),
            level(2.0, [x, x + 4.0], [-10.0, 10.0], [x + 2.0, 5.0, 2.0]),
        ]);
        assert_eq!(met.cuts.len(), 2, "at {x}");
        assert_eq!(
            taken.lengths(&met).get(&(0, 0)).map(|l| l.round()),
            Some(3.0)
        );
    }
}

/// Base x 0..40 or 20..40, y 0..30; a wall on y = 15, x 10..60 or 0..60, z 3..20 runs past the base's
/// edge at one end or at both. It is cut all along z = 0. That it is the longer of the two leaves
/// nothing open between them, as with two sheets of unequal height at a corner.
#[test]
fn a_wall_may_run_past_the_edge_of_a_base() {
    for (base, wall) in [([0.0, 40.0], [10.0, 60.0]), ([20.0, 40.0], [0.0, 60.0])] {
        let list = [
            level(0.0, base, [0.0, 30.0], [30.0, 5.0, 0.0]),
            across_y(15.0, wall, [3.0, 20.0], [30.0, 15.0, 10.0]),
        ];
        let (taken, met) = flat(&list);
        assert_lengths(&taken, &met, &[((1, 0), 3.0)]);
        let all = [shared(0, &list[0], 1, &list[1]).unwrap()];
        assert_eq!(taken.left(&met, &all), []);
    }
}

/// A box without its last two sides: base z = 0, x -5..40, y -5..30, a lid z = 20 over it, A on
/// y = 0, x -5..40, z -1..25, and B on x = 0, y -5..30, z -1..12, whose surface runs on only 3 more. A is
/// cut along B from the base to the lid, and B comes to it up to 12: from there to the lid is a
/// hole, named at (0, 0, 16). Without the lid A is the higher one, and nothing is said.
#[test]
fn a_hole_between_two_joints_is_named() {
    let list = [
        level(0.0, [-5.0, 40.0], [-5.0, 30.0], [20.0, 15.0, 0.0]),
        across_y(0.0, [-5.0, 40.0], [-1.0, 25.0], [20.0, 0.0, 10.0]),
        across_x(0.0, [-5.0, 30.0], [-1.0, 12.0], [0.0, 15.0, 6.0]),
        level(20.0, [-5.0, 40.0], [-5.0, 30.0], [20.0, 15.0, 20.0]),
    ];
    for sheets in [3, 4] {
        let list = &list[..sheets];
        let mut laid: Vec<Laid> = list.iter().map(Flat::laid).collect();
        laid[2].charts[0].outline[2].limit = 3.0;
        let mut all = Vec::new();
        for (j, b) in list.iter().enumerate() {
            let before = list.iter().enumerate().take(j);
            all.extend(before.filter_map(|(i, a)| shared(i, a, j, b)));
        }
        let (taken, met) = decided(&laid, &all, false);
        assert!(met.cuts.contains(&(1, 2)) && met.cuts.contains(&(2, 1)));
        let left = taken.left(&met, &all);
        if sheets == 3 {
            assert_eq!(left, []);
            continue;
        }
        let [Left::Open([1, 2], (of, t))] = left[..] else {
            panic!("{left:?}");
        };
        let p = all[of].place(0, t);
        assert!((p[0].abs() < 1e-6) && (p[1] - 16.0).abs() < 1e-3, "{p:?}");
    }
}

/// The ruling at `u` along a round sheet unrolled, met by a flat one at `x`.
fn ruling(sheets: [usize; 2], chain: usize, u: f64, x: impl Fn(f64) -> Place) -> Shared {
    Shared {
        sheets,
        charts: [0, 0],
        chain,
        line: [-1e4, 1e4].map(|y| [[u, y], x(y)]).to_vec(),
        within: 0.0,
        wide: true,
        past: [false; 2],
    }
}

/// A quarter arch, x = 10 cos a, z = 10 sin a, a 3..90 degrees, y 0..120; a floor z = 0; a wall
/// square to y, `gap` past the arch. The low side goes 10 (3 pi / 180) round, the far side `gap`
/// along: neither takes the other's length.
#[test]
fn a_round_sheet_takes_a_length_for_each_side() {
    let degree = 10.0 * std::f64::consts::PI / 180.0;
    for gap in [3.0, 30.0, 50.0] {
        let end = 120.0 + gap;
        let arch = rectangle(
            [3.0 * degree, 0.0],
            [90.0 * degree, 120.0],
            [45.0 * degree, 60.0],
        );
        let floor = level(0.0, [-20.0, 30.0], [-5.0, end + 5.0], [0.0, 60.0, 0.0]);
        let wall = across_y(end, [-20.0, 30.0], [-5.0, 30.0], [2.0, end, 3.0]);
        // The circle in the wall, an arc's length and its place there.
        let round: Vec<[Place; 2]> = (-90..=270)
            .map(|a| {
                let r = f64::from(a) * std::f64::consts::PI / 180.0;
                let at = [
                    10.0 * crate::math::det::cos(r),
                    10.0 * crate::math::det::sin(r),
                ];
                [[f64::from(a) * degree, end], at]
            })
            .collect();
        let circle = Shared {
            sheets: [0, 2],
            charts: [0, 0],
            chain: 0,
            line: round,
            within: 0.0,
            wide: true,
            past: [false; 2],
        };
        let all = [
            ruling([0, 1], 0, 0.0, |y| [10.0, y]),
            ruling([0, 1], 1, 180.0 * degree, |y| [-10.0, y]),
            circle,
            shared(1, &floor, 2, &wall).unwrap(),
        ];
        let (taken, met) = decided(&[arch, floor.laid(), wall.laid()], &all, true);
        assert!(
            met.cuts.contains(&(0, 1)) && met.cuts.contains(&(0, 2)),
            "{met:?}"
        );
        let got = taken.lengths(&met);
        assert!((got[&(0, 3)] - 3.0 * degree).abs() < 1e-3, "{got:?}");
        assert!((got[&(0, 2)] - gap).abs() < 1e-3, "{got:?}");
        assert!(!got.contains_key(&(0, 1)), "the top stays: {got:?}");
    }
}

/// An arch of radius 10, 20..160 degrees, 24.4 long; a floor 14.69 along it from either foot: more
/// than its radius, less than its length. Both feet come down to it.
#[test]
fn the_length_of_a_round_sheet_is_measured_along_it() {
    let degree = 10.0 * std::f64::consts::PI / 180.0;
    let foot = 84.158_067_f64;
    let arch = rectangle(
        [20.0 * degree, 0.0],
        [160.0 * degree, 30.0],
        [90.0 * degree, 15.0],
    );
    let floor = level(-9.0, [-20.0, 20.0], [0.0, 30.0], [0.0, 15.0, -9.0]);
    let x = 19.0_f64.sqrt();
    let mut all = [
        ruling([0, 1], 0, (20.0 - foot) * degree, move |y| [x, y]),
        ruling([0, 1], 1, (160.0 + foot) * degree, move |y| [-x, y]),
    ];
    for s in &mut all {
        s.wide = false;
    }
    let (taken, met) = decided(&[arch, floor.laid()], &all, true);
    assert_eq!(met.cuts.len(), 2);
    assert_lengths(
        &taken,
        &met,
        &[((0, 1), foot * degree), ((0, 3), foot * degree)],
    );
}

/// In the notch of an L either of the two sides gets to a place alone; past its outer corner both
/// are needed; a hole is out of reach.
#[test]
fn the_sides_a_place_lies_beyond() {
    let ring = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 10.0],
        [10.0, 10.0],
        [10.0, 20.0],
        [0.0, 20.0],
        [0.0, 0.0],
    ];
    let side = |(edge, (p, q))| Side {
        edge,
        line: vec![p, q],
        at: vec![0.0, 1.0],
        free: true,
        limit: f64::INFINITY,
    };
    let chart = Chart {
        outline: parts(&ring).enumerate().map(side).collect(),
        holes: vec![hole(&[[2.0, 2.0], [4.0, 2.0], [4.0, 4.0], [2.0, 4.0]], 6)],
        whole: None,
    };
    assert_eq!(chart.beyond([15.0, 5.0], 1e-6), Some(vec![]));
    assert_eq!(chart.beyond([17.0, 12.0], 1e-6), Some(vec![2]));
    assert_eq!(chart.beyond([12.0, 17.0], 1e-6), Some(vec![3]));
    assert_eq!(chart.beyond([25.0, -3.0], 1e-6), Some(vec![0, 1]));
    assert_eq!(chart.beyond([-1.0, -3.0], 1e-6), Some(vec![0, 5]));
    assert_eq!(chart.beyond([3.0, 3.0], 1e-6), None);
}

/// Sheet 1 on x = 20 stands 2 over the base, and its surface ends at y = 15, half way over: it
/// comes down to the base and does not cut it. Sheet 2 on x = 30 does, and what the base keeps
/// reaches it past the end of the first curve.
#[test]
fn a_curve_that_ends_within_a_sheet_does_not_cut_it() {
    let list = [
        level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]),
        across_x(20.0, [0.0, 12.0], [2.0, 20.0], [20.0, 6.0, 10.0]),
        across_x(30.0, [0.0, 30.0], [3.0, 20.0], [30.0, 15.0, 10.0]),
    ];
    let laid: Vec<Laid> = list.iter().map(Flat::laid).collect();
    let mut short = shared(0, &list[0], 1, &list[1]).unwrap();
    for p in &mut short.line {
        if p[0][1] > 15.0 {
            *p = [[20.0, 15.0], [15.0, 0.0]];
        }
    }
    let all = [short, shared(0, &list[0], 2, &list[2]).unwrap()];
    let (taken, met) = decided(&laid, &all, false);
    let cuts: Vec<_> = met.cuts.iter().copied().collect();
    assert_eq!(cuts, [(0, 2), (1, 0), (2, 0)]);
    assert_lengths(&taken, &met, &[((1, 0), 2.0), ((2, 0), 3.0)]);
}

/// A surface that starts within the base, at (10, 15), and turns along x = 45, 5 past the base's
/// side; the sheet on it stands there, over y 18..28 (38..48 along the curve). It is cut by the
/// base, which it does not cut: the base goes the 5 to it all the same.
#[test]
fn a_sheet_comes_to_the_one_it_cuts_where_it_is_not_cut_itself() {
    let base = level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]).laid();
    let sheet = rectangle([38.0, -5.0], [48.0, 5.0], [43.0, 3.0]);
    let curve = Shared {
        sheets: [0, 1],
        charts: [0, 0],
        chain: 0,
        line: vec![
            [[10.0, 15.0], [0.0, 0.0]],
            [[45.0, 15.0], [35.0, 0.0]],
            [[45.0, 60.0], [80.0, 0.0]],
        ],
        within: 0.0,
        wide: true,
        past: [false; 2],
    };
    let (taken, met) = decided(&[base, sheet], &[curve], false);
    assert_eq!(met.cuts.iter().copied().collect::<Vec<_>>(), [(1, 0)]);
    assert_lengths(&taken, &met, &[((0, 1), 5.0)]);
}

/// A sheet on x = 20 that narrows downward from y 0..10 at z = 21.05 to y 4.5..5.5 at z = 1.05: its
/// sides come together 20 / 9 below that. The floor is 1.05 below, and 5 % of that and 1 % of the
/// sheet's size fit. Over a floor 2.2 below they don't: it goes half way to where the sides meet.
#[test]
fn a_sheet_that_narrows_is_not_continued_to_its_point() {
    let sheet = |gap: f64| {
        let ring = [
            [4.5, gap],
            [5.5, gap],
            [10.0, gap + 20.0],
            [0.0, gap + 20.0],
            [4.5, gap],
        ];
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
            keep: vec![(0, [5.0, gap + 15.0])],
            size: 500.0_f64.sqrt(),
            near: 1e-6,
            one: true,
        }
    };
    let floor = level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]);
    let wall = across_x(20.0, [0.0, 10.0], [1.0, 20.0], [20.0, 5.0, 10.0]);
    let all = [shared(0, &floor, 1, &wall).unwrap()];
    for gap in [1.05, 2.2] {
        let laid = [floor.laid(), sheet(gap)];
        let (taken, met) = decided(&laid, &all, false);
        assert_lengths(&taken, &met, &[((1, 0), gap)]);
        let room = (0.05 * gap + 0.01 * 500.0_f64.sqrt()).min(0.5 * (20.0 / 9.0 - gap));
        let got = taken.roomy(&met, &laid)[&(1, 0)];
        assert!((got - gap - room).abs() < 1e-9, "{got}");
        assert!(got < 20.0 / 9.0);
        // Where its surface ends sooner, no farther than that.
        let mut ends = laid;
        for side in &mut ends[1].charts[0].outline {
            side.limit = gap + 1e-3;
        }
        let got = taken.roomy(&met, &ends)[&(1, 0)];
        assert!((got - gap - 1e-3).abs() < 1e-12, "{got}");
    }
}

/// A disc of radius 10, one closed side; a wall on x = 13, y -6..6, through its plane. The disc
/// goes on to the wall's ends, sqrt(13^2 + 6^2) - 10; nothing closes it past them or behind it.
/// At 21 from its side the disc would go farther than it is wide: it is not `near` there.
#[test]
fn a_disc_goes_on_past_its_one_side() {
    let turn = std::f64::consts::TAU / 720.0;
    let round = |i: i32| {
        let a = turn * f64::from(i % 720);
        [10.0 * a.det_cos(), 10.0 * a.det_sin()]
    };
    let disc = Laid {
        charts: vec![Chart {
            outline: vec![Side {
                edge: 0,
                line: (0..=720).map(round).collect(),
                at: (0..=720).map(|i| f64::from(i) / 720.0).collect(),
                free: true,
                limit: f64::INFINITY,
            }],
            holes: Vec::new(),
            whole: None,
        }],
        keep: vec![(0, [0.0, 0.0])],
        size: 800.0_f64.sqrt(),
        near: 1e-6,
        one: true,
    };
    let wall = |x: f64| across_x(x, [-6.0, 6.0], [-8.0, 8.0], [x, 0.0, 5.0]);
    let plane = level(0.0, [-10.0, 10.0], [-10.0, 10.0], [0.0; 3]);
    let of = |x: f64| {
        let w = wall(x);
        let all = [shared(0, &plane, 1, &w).unwrap()];
        decided(&[disc.clone(), w.laid()], &all, false)
    };
    let (taken, met) = of(13.0);
    assert_lengths(&taken, &met, &[((0, 0), 205.0_f64.sqrt() - 10.0)]);
    assert_eq!(taken.endless(&met), BTreeSet::from([(0, 0)]));
    assert!(taken.stretches.iter().any(|s| s.near));
    assert!(of(31.0).0.stretches.iter().all(|s| !s.near));
}

/// Base x and y -10..40 with a hole x 15..25, y -5..5; A on y = 0 and B on x = 0, both -10..40 long
/// and z 0..20. The hole is in the middle of what A shares with the base before B: beside it the two
/// meet, so that every sheet is cut by both others, and A stays open along the hole.
#[test]
fn a_curve_over_a_hole_is_in_reach_beside_it() {
    let list = [
        level(0.0, [-10.0, 40.0], [-10.0, 40.0], [30.0, 30.0, 0.0]),
        across_y(0.0, [-10.0, 40.0], [0.0, 20.0], [10.0, 0.0, 10.0]),
        across_x(0.0, [-10.0, 40.0], [0.0, 20.0], [0.0, 20.0, 10.0]),
    ];
    let mut laid = list.each_ref().map(Flat::laid);
    laid[0].charts[0].holes = vec![hole(
        &[[15.0, -5.0], [25.0, -5.0], [25.0, 5.0], [15.0, 5.0]],
        4,
    )];
    let curve = |i: usize, j: usize| shared(i, &list[i], j, &list[j]).unwrap();
    let all = [curve(0, 1), curve(0, 2), curve(1, 2)];
    let (taken, met) = decided(&laid, &all, false);
    let both = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    assert_eq!(met.cuts, BTreeSet::from(both));
    let left = taken.left(&met, &all);
    let open = left.iter().filter(|l| matches!(l, Left::Open([1, 0], _)));
    assert_eq!((open.count(), left.len()), (1, 1), "{left:?}");
}

/// A wall x -60..60, z 0..40, and a sheet that leans over it by 20 degrees, z = 20 - x tan 20: it leaves the
/// wall through its top at x = -20 / tan 20 = -54.9. Under it the wall goes up at that end to close the
/// corner, 60 tan 20 - 20 = 1.838; over it that corner goes, and going up would only lead away from
/// what stays.
#[test]
fn a_side_comes_only_to_what_lies_before_it() {
    let turn = 20.0_f64.to_radians();
    let (c, s) = (turn.det_cos(), turn.det_sin());
    for (keep, want) in [
        ([-55.0, 0.0, 10.0], Some(60.0 * s / c - 20.0)),
        ([45.0, 0.0, 30.0], None),
    ] {
        let list = [
            across_y(0.0, [-60.0, 60.0], [0.0, 40.0], keep),
            Flat {
                o: [0.0, 0.0, 20.0],
                x: [c, 0.0, -s],
                y: [0.0, 1.0, 0.0],
                from: [-90.0, -60.0],
                to: [90.0, 60.0],
                keep: [-80.0 * c, -50.0, 20.0 + 80.0 * s],
            },
        ];
        let (taken, met) = flat(&list);
        assert!(met.cuts.contains(&(0, 1)));
        let up = taken.lengths(&met).get(&(0, 2)).copied();
        if let (Some(up), Some(want)) = (up, want) {
            assert!(up > want - 1e-3, "{up}, not {want}");
        } else {
            assert_eq!(up, want);
        }
    }
}

/// A cylinder of radius 20 open for 90 degrees, a -135..135 degrees, z 0..40; a sheet that leans
/// through its axis by 50 degrees, z = 20 - x tan 50; a wall y = 3. What stays of the cylinder is
/// above the one and before the other. The leaning sheet runs below its bottom from a = -33 degrees
/// on, at 33 degrees to it: there it goes down to it, 20 tan 50 - 20 = 3.835 at most, up to the
/// wall, and all of that is closed. In the opening nothing closes what it would gain, so that it
/// doesn't grow there. What stays of the wall is below the leaning sheet. On
/// the line where the wall crosses the cylinder that is below z = 20 - sqrt 391 tan 50 = -3.565, and
/// the cylinder stays only above it: it doesn't cut the wall.
#[test]
fn only_a_wedge_that_the_cuts_close_is_filled() {
    let turn = 50.0_f64.to_radians();
    let (c, s) = (turn.det_cos(), turn.det_sin());
    let along = 20.0 * std::f64::consts::PI / 180.0;
    let mut round = rectangle([-135.0 * along, 0.0], [135.0 * along, 40.0], [-6.0, 2.0]);
    for side in [1, 3] {
        round.charts[0].outline[side].limit = 45.0 * along;
    }
    let leaning = Flat {
        o: [0.0, 0.0, 20.0],
        x: [c, 0.0, -s],
        y: [0.0, 1.0, 0.0],
        from: [-60.0, -60.0],
        to: [60.0, 60.0],
        keep: [27.5, -55.0, 20.0 - 27.5 * s / c],
    };
    let wall = across_y(3.0, [-60.0, 60.0], [-60.0, 90.0], [55.0, 3.0, -55.0]);
    let ellipse = (-720..=720).map(|i| {
        let a = f64::from(i) * 0.25;
        let (x, y) = (
            20.0 * a.to_radians().det_cos(),
            20.0 * a.to_radians().det_sin(),
        );
        [[a * along, 20.0 - x * s / c], [x / c, y]]
    });
    let ellipse = Shared {
        sheets: [0, 1],
        charts: [0, 0],
        chain: 0,
        line: ellipse.collect(),
        within: 1e-3,
        wide: true,
        past: [false; 2],
    };
    let a = 8.626_926_558_678_9;
    let x = 391.0_f64.sqrt();
    let all = [
        ellipse,
        ruling([0, 2], 0, a * along, |z| [x, z]),
        ruling([0, 2], 1, (180.0 - a) * along, |z| [-x, z]),
        shared(1, &leaning, 2, &wall).unwrap(),
    ];
    let (taken, met) = decided(&[round, leaning.laid(), wall.laid()], &all, false);
    let cuts = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 1)];
    assert_eq!(met.cuts, BTreeSet::from(cuts));
    let deep = 20.0 * s / c - 20.0;
    assert_lengths(&taken, &met, &[((0, 0), deep)]);
}

/// Base z = 0, x and y 3..45; A on y = 0, x 3..40, z 2..20; B on x = 0, a square of 12 round
/// (28, 9.5), turned by 40 degrees in its plane: every sheet is short of both others. B comes down to the
/// base and along to A past three of its sides, and the corner closes. Where it comes to A it lies
/// beyond its upper side too, which is continued for the base alone.
#[test]
fn a_turned_sheet_closes_a_corner() {
    let turn = 40.0_f64.to_radians();
    let (c, s) = (turn.det_cos(), turn.det_sin());
    let list = [
        level(0.0, [3.0, 45.0], [3.0, 45.0], [20.0, 20.0, 0.0]),
        across_y(0.0, [3.0, 40.0], [2.0, 20.0], [20.0, 0.0, 10.0]),
        Flat {
            o: [0.0, 28.0, 9.5],
            x: [0.0, c, s],
            y: [0.0, -s, c],
            from: [-6.0, -6.0],
            to: [6.0, 6.0],
            keep: [0.0, 28.0, 9.5],
        },
    ];
    let (taken, met) = flat(&list);
    let both = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    assert_eq!(met.cuts, BTreeSet::from(both));
    let all = [(0, 1), (0, 2), (1, 2)];
    let all = all.map(|(i, j)| shared(i, &list[i], j, &list[j]).unwrap());
    assert_eq!(taken.left(&met, &all), []);
}

/// A sheet of two surfaces: a floor z = 0, x 0..40, y 0..30, joined to a wall y = 0, x 0..25,
/// z 0..20 along the wall's foot; and B on x = 32, z 0..20, from y = 5. B stands on the floor, so the
/// two touch, but not on the wall: that goes on by 32 - 25 = 7 (its side is edge 5) and B by 5 (its
/// side 3) until they meet. With B from z = 4 it goes down 4 as well, and nothing else changes. On
/// x = 33 it is 8, still within 0.414 of the side's 20; on x = 34 and 37 it is more, and as drawn.
#[test]
fn a_wall_joined_to_a_floor_is_short_of_what_stands_on_the_floor() {
    let floor = level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]);
    let wall = across_y(0.0, [0.0, 25.0], [0.0, 20.0], [5.0, 0.0, 10.0]);
    let outline = |corners: &[Place], edges: &[usize]| -> Vec<Side> {
        let next = corners.iter().cycle().skip(1);
        let sides = corners.iter().zip(next).zip(edges);
        sides
            .map(|((p, q), edge)| Side {
                edge: *edge,
                line: vec![*p, *q],
                at: vec![0.0, 1.0],
                // The two share edge 0.
                free: *edge != 0,
                limit: f64::INFINITY,
            })
            .collect()
    };
    let chart = |outline| Chart {
        outline,
        holes: Vec::new(),
        whole: None,
    };
    let joined = Laid {
        charts: vec![
            chart(outline(
                &[
                    [0.0, 0.0],
                    [25.0, 0.0],
                    [40.0, 0.0],
                    [40.0, 30.0],
                    [0.0, 30.0],
                ],
                &[0, 1, 2, 3, 4],
            )),
            chart(outline(
                &[[0.0, 0.0], [25.0, 0.0], [25.0, 20.0], [0.0, 20.0]],
                &[0, 5, 6, 7],
            )),
        ],
        keep: vec![(0, [5.0, 15.0]), (0, [38.0, 15.0]), (1, [5.0, 10.0])],
        size: 2900.0_f64.sqrt(),
        near: 1e-6,
        one: false,
    };
    // How far x = `at` is from the wall, 20 high: up to 0.414 of that is a gap to close.
    for (low, at) in [
        (0.0, 32.0),
        (4.0, 32.0),
        (0.0, 33.0),
        (0.0, 34.0),
        (0.0, 37.0),
    ] {
        let b = across_x(at, [5.0, 30.0], [low, 20.0], [at, 25.0, 15.0]);
        let on_the_wall = Shared {
            charts: [1, 0],
            chain: 1,
            ..shared(0, &wall, 1, &b).unwrap()
        };
        let all = [shared(0, &floor, 1, &b).unwrap(), on_the_wall];
        let (taken, met) = decided(&[joined.clone(), b.laid()], &all, false);
        if at - 25.0 > 0.414 * 20.0 {
            assert!(met.cuts.contains(&(0, 1)));
            assert_lengths(&taken, &met, &[]);
            continue;
        }
        assert_eq!(met.cuts, BTreeSet::from([(0, 1), (1, 0)]));
        let mut want = vec![((0, 5), at - 25.0), ((1, 3), 5.0)];
        if low > 0.0 {
            want.insert(1, ((1, 0), low));
        }
        assert_lengths(&taken, &met, &want);
        assert_eq!(taken.left(&met, &all), []);
    }
}

/// Base z = 0; C on y = 0, x -10..40, z -10..45; A on x = 0, 40 by 40, its side toward C on y = (z + 5) / 10:
/// the two cross at z = -5, on what the base cuts off of both, and are short of each other above. A
/// is continued to C all the way up, by 35 / 10 = 3.5 at its top.
#[test]
fn sheets_that_touch_only_on_what_goes_are_short_of_each_other() {
    let c = 1.0 / 1.01_f64.sqrt();
    let s = 0.1 * c;
    let (taken, met) = flat(&[
        level(0.0, [-10.0, 40.0], [-10.0, 40.0], [20.0, 20.0, 0.0]),
        Flat {
            o: [0.0, 0.0, -5.0],
            x: [0.0, c, -s],
            y: [0.0, s, c],
            from: [0.0, -5.0],
            to: [40.0, 35.0],
            keep: [0.0, 20.0, 10.0],
        },
        across_y(0.0, [-10.0, 40.0], [-10.0, 45.0], [20.0, 0.0, 10.0]),
    ]);
    let both = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    assert_eq!(met.cuts, BTreeSet::from(both));
    assert_lengths(&taken, &met, &[((1, 3), 3.5)]);
}

/// A wall y = 0, x 0..100, z 0..50, on a floor, under a roof z = 40 + x / 5 that comes out over its
/// top at x = 50. Where the roof goes on past the wall's end, the wall goes up to it, 10 at most. Where
/// the roof ends at x = 52, only a part of that would be under it: the wall stays as drawn.
#[test]
fn a_wedge_is_filled_only_as_far_as_the_other_sheet_is_there() {
    let c = 1.0 / 1.04_f64.sqrt();
    let s = 0.2 * c;
    for (end, want) in [(110.0, vec![((0, 2), 10.0)]), (52.0, vec![])] {
        let (taken, met) = flat(&[
            across_y(0.0, [0.0, 100.0], [0.0, 50.0], [10.0, 0.0, 20.0]),
            level(0.0, [-10.0, 110.0], [-20.0, 20.0], [10.0, -10.0, 0.0]),
            Flat {
                o: [0.0, 0.0, 40.0],
                x: [c, 0.0, s],
                y: [0.0, 1.0, 0.0],
                from: [-10.0, -20.0],
                to: [end / c, 20.0],
                keep: [10.0, -10.0, 42.0],
            },
        ]);
        let both = [(0, 1), (0, 2), (1, 0), (2, 0)];
        assert_eq!(met.cuts, BTreeSet::from(both));
        assert_lengths(&taken, &met, &want);
    }
}

/// Two pieces of one curve between a sheet over 0..40 by 0..30 (50 across) and a larger one.
fn pieces(lines: [[Place; 2]; 2]) -> ([Laid; 2], [Shared; 2]) {
    let laid = [
        rectangle([0.0, 0.0], [40.0, 30.0], [20.0, 25.0]),
        rectangle([-50.0, -50.0], [50.0, 50.0], [0.0, 40.0]),
    ];
    let piece = |line: [Place; 2]| Shared {
        sheets: [0, 1],
        charts: [0, 0],
        chain: 0,
        line: line.map(|p| [p, p]).to_vec(),
        within: 0.0,
        wide: true,
        past: [false; 2],
    };
    (laid, lines.map(piece))
}

/// A curve runs across a sheet in two pieces, found one by one: their ends in its middle are apart by
/// no more than a curve is found to, and it goes through the sheet. Where they stay 0.1 apart, it
/// ends there.
#[test]
fn a_curve_in_two_pieces_goes_through_a_sheet() {
    for (apart, through) in [(0.0, true), (1e-4, true), (5e-3, true), (0.1, false)] {
        let (laid, all) = pieces([
            [[-10.0, 15.0], [20.0, 15.0]],
            [[20.0 + apart, 15.0], [60.0, 15.0]],
        ]);
        let ends = curve_ends(0, &laid, &all);
        let stops = stops(0, &laid[0], &all, &ends);
        assert_eq!(stops.is_empty(), through, "{apart}");
        assert!(!ends[0][0].joined && !ends[1][1].joined);
    }
}

/// A piece ends where the next one leaves another way or runs straight on, not where the same line is
/// found twice.
#[test]
fn a_piece_ends_where_the_next_one_leaves() {
    let found = |to: Place| {
        let (laid, all) = pieces([[[0.0, -20.0], [20.0, 20.0]], [to, [20.0, 20.0]]]);
        let ends = curve_ends(0, &laid, &all);
        [0, 1].map(|i| (ends[i][1].joined, ends[i][1].leaves))
    };
    assert_eq!(found([40.0, -20.0]), [(true, true); 2]);
    assert_eq!(found([40.0, 60.0]), [(true, true); 2]);
    assert_eq!(found([0.0, -20.0]), [(true, false); 2]);
}
