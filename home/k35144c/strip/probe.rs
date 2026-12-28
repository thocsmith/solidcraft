
/// One strip 9e-6 off a line in two knot forms, on main alone.
#[test]
fn probe_strip_forms() {
    let off = 1.2e-5;
    let bare = |d: f64| Curve::Nurbs {
        degree: 3,
        points: vec![[d, 0.0, 0.0, 1.0], [d + 3.0, 0.0, off, 1.0], [d + 7.0, 0.0, off, 1.0], [d + 10.0, 0.0, 0.0, 1.0]],
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    };
    let halves = |d: f64| Curve::Nurbs {
        degree: 3,
        points: [[0.0, 0.0], [1.5, 0.5], [3.25, 0.75], [6.75, 0.75], [8.5, 0.5], [10.0, 0.0]]
            .iter()
            .map(|[x, z]| [d + x, 0.0, z * off, 1.0])
            .collect(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0],
    };
    let up = |d: f64| Curve::Nurbs {
        degree: 3,
        points: vec![[d + 10.0, 0.0, 0.0, 1.0], [d + 10.0, 2.0, 0.0, 1.0], [d + 11.0, 4.0, 0.0, 1.0], [d + 13.0, 6.0, 0.0, 1.0]],
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    };
    let forms: [(&str, [Vec<Curve>; 2]); 2] = [
        ("bare", [vec![bare(0.0), up(0.0)], vec![bare(10.0), up(10.0)]]),
        ("halves", [vec![halves(0.0), up(0.0)], vec![halves(10.0), up(10.0)]]),
    ];
    for (name, sections) in forms {
        match solidcore_ops::sweep::loft_sheet(&sections, 1) {
            Ok((b, sources)) => println!(
                "PROBE {name}: valid {}, area {:?}, {sources:?}",
                b.check(CheckLevel::All).unwrap().is_valid(),
                b.area(1e-9)
            ),
            Err(e) => println!("PROBE {name}: refused {e:?}"),
        }
    }
}
