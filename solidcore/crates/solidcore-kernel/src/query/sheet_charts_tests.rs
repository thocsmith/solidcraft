//! Curves on B-spline sheets carried on by up to two of their sizes.

use super::*;
use crate::geom::axis2_placement::Axis2Placement;
use crate::geom::extent2d::Extent2d;
use crate::nurbs::b_spline_surface::BSplineSurface;
use crate::nurbs::math::CPoint;
use crate::surface::cone::p1::Cone;
use crate::surface::plane::Plane;

/// The size of a sheet, along x and along y.
const SIZE: f64 = 30.0;

/// A cubic by cubic sheet over x and y in 0..30, with `n + 1` control points each way at their
/// even places, z = `z(i, j)`.
fn sheet(n: usize, z: impl Fn(usize, usize) -> f64) -> Surface {
    let spans = n - 2;
    let mut knots = vec![0.0; 4];
    knots.extend((1..spans).map(|i| i as f64 / spans as f64));
    knots.extend([1.0; 4]);
    let place: Vec<f64> = (0..=n)
        .map(|i| SIZE * (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0)
        .collect();
    let row = |i: usize| {
        let at = |j: usize| CPoint::new(place[i], place[j], z(i, j), 1.0);
        (0..=n).map(at).collect::<Vec<_>>()
    };
    let net: Vec<Vec<CPoint>> = (0..=n).map(row).collect();
    let r = knots.len() - 1;
    Surface::from(BSplineSurface::from_data(n, n, 3, 3, r, r, &net, &knots, &knots).unwrap())
}

/// The sheets tried: an extruded spline that ends in a hook, one that is an S, a loft that bends
/// both ways, and a shallow one of a single span.
fn sheets() -> Vec<(&'static str, Surface)> {
    const HOOK: [f64; 6] = [0.0, 2.0, 5.0, 4.0, 1.0, 4.0];
    const ESS: [f64; 6] = [0.0, 6.0, 6.0, -6.0, -6.0, 0.0];
    const HILL: [f64; 6] = [0.0, 1.0, 3.0, 3.0, 1.0, 0.0];
    const LOW: [f64; 4] = [0.0, 1.0, 1.0, 0.0];
    vec![
        ("hook", sheet(5, |i, _| HOOK[i])),
        ("ess", sheet(5, |i, _| ESS[i])),
        (
            "loft",
            sheet(5, |i, j| HOOK[i] * (1.0 + 0.1 * j as f64) + HILL[j]),
        ),
        ("shallow", sheet(3, |i, j| 2.0 * (LOW[i] + LOW[j]))),
    ]
}

/// The plane square to `out` through `at`, `half` each way.
fn plane(at: Point3, out: Vec3, half: f64) -> Surface {
    let side = Vec3::Z.cross(out).unitize().unwrap();
    let up = out.cross(side);
    let on = Extent2d::from_bounds(-half, -half, half, half);
    Surface::from(Plane::new(at, side, up, Point2::new(1.0, 1.0), &on))
}

/// The curve that crosses the whole strip out from `side`, if there is one and no other: from one
/// end of the side to the other, on both surfaces.
fn crosses_the_strip(found: &[Section], own: &Extent2d, side: BoxSide) -> bool {
    let along = |p: &[Point2; 2]| if side.is_u() { p[0].y } else { p[0].x };
    let past = |p: &[Point2; 2]| {
        let t = if side.is_u() { p[0].x } else { p[0].y };
        if side.is_high() {
            t > side.at(own)
        } else {
            t < side.at(own)
        }
    };
    // A part of it within the strip: a straight one has corners only at its ends.
    let strip = |s: &&Section| {
        s.params.windows(2).any(|w| {
            let (a, b) = (along(&w[0]), along(&w[1]));
            (past(&w[0]) || past(&w[1])) && a.min(b) < 1.0 && a.max(b) > 0.0
        })
    };
    let mut there = found.iter().filter(strip);
    let (Some(one), None) = (there.next(), there.next()) else {
        return false;
    };
    let ends = one.params.iter().map(along);
    let (lo, hi) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| {
        (a.min(t), b.max(t))
    });
    lo <= 1e-6 && hi >= 1.0 - 1e-6 && one.off < 1e-3
}

/// A plane a tenth, once and twice the sheet's size out from the middle of each side, and square
/// to the sheet there. Where the surface runs on at least as far as the plane is, the two share
/// one curve right across the strip out from that side: [`runs_on`] tells beforehand.
#[test]
fn a_sheet_that_runs_on_has_one_curve_across_what_it_gains() {
    let k = Kernel::default();
    let mut wrong = Vec::new();
    let mut reached = 0;
    for (name, s) in sheets() {
        let own = s.natural_uv_domain_with_nurb(&k).unwrap();
        for by in [0.1, 1.0, 2.0] {
            // The larger of the sheet's length and sqrt 2 times the diagonal round both.
            let gap = by * SIZE;
            let reach =
                std::f64::consts::SQRT_2 * ((SIZE + gap) * (SIZE + gap) + 2.0 * SIZE * SIZE).sqrt();
            let clock = std::time::Instant::now();
            let on = match carried_on(&k, &s, reach) {
                Ok(on) => on,
                Err(e) => {
                    wrong.push(format!("{name} by {reach}: {e}"));
                    continue;
                }
            };
            let runs = runs_on(&k, &on, &own).unwrap();
            let far = runs.far;
            println!(
                "{name} {by}: carried on in {:?}, runs on {far:.1?}",
                clock.elapsed()
            );
            for (side, far) in BoxSide::ALL.into_iter().zip(far) {
                let at = side.point(&own, 0.5);
                let out = ways(&k, &s, side, at).unwrap().0.unitize().unwrap();
                let middle = s.evaluate_point(&k, at).unwrap();
                let target = plane(middle + out * gap, out, 4.0 * reach);
                let whole = target.natural_uv_domain_with_nurb(&k).unwrap();
                let clock = std::time::Instant::now();
                let found = sections(&k, [&on, &target], [&runs.within, &whole], 1e-4, 0.01);
                let good = found
                    .as_ref()
                    .is_ok_and(|f| crosses_the_strip(f, &own, side));
                let read = match &found {
                    Ok(f) => format!(
                        "{} curves, off {:.1e}",
                        f.len(),
                        f.iter().map(|s| s.off).fold(0.0, f64::max)
                    ),
                    Err(e) => e.to_string(),
                };
                println!(
                    "  {side:?} gap {gap}: runs on {far:.1}, across {good}, {read}, {:?}",
                    clock.elapsed()
                );
                // A line out turns by 45 degrees at most, and comes to the plane in sqrt 2 times
                // the distance from where it leaves the side, the farthest place of it here.
                let from = |i: i32| {
                    let p = s.evaluate_point(&k, side.point(&own, f64::from(i) / 16.0));
                    gap - (p.unwrap() - middle).dot(out)
                };
                let most = (0..=16).map(from).fold(gap, f64::max);
                if far > std::f64::consts::SQRT_2 * most {
                    reached += 1;
                    if !good {
                        wrong.push(format!("{name} {side:?} gap {gap}: runs on {far}, {read}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(reached > 12, "{reached}");
}

/// A flat sheet runs on as far as it is carried. One bent like z = c x^3 past its side turns 45
/// degrees where 3 c x^2 is 1, whatever it was carried on by.
#[test]
fn how_far_a_sheet_runs_on() {
    let k = Kernel::default();
    let flat = sheet(3, |_, _| 0.0);
    let own = flat.natural_uv_domain_with_nurb(&k).unwrap();
    let on = carried_on(&k, &flat, 60.0).unwrap();
    for far in runs_on(&k, &on, &own).unwrap().far {
        assert!((far - 60.0).abs() < 1e-6, "{far}");
    }
    // z = x^3 / 30^2 over 0..30: its slope is 0 at x = 0, and -1 way out at x = -sqrt(300).
    let bent = sheet(3, |i, _| if i == 3 { 30.0 } else { 0.0 });
    let on = carried_on(&k, &bent, 60.0).unwrap();
    let runs = runs_on(&k, &on, &own).unwrap();
    let [low, _, side, _] = runs.far;
    // The arc's length there: between the chord and x plus the height.
    let x = 300.0_f64.sqrt();
    let z = x * x * x / 900.0;
    assert!(low < x + z && low > 0.9 * (x * x + z * z).sqrt(), "{low}");
    assert!((side - 60.0).abs() < 1e-6, "{side}");
}

/// A cylinder of radius 10 round z, and planes x = 6 and x = 10: the first crosses it along two of its
/// lines, the second only touches it along one, and neither is parted there.
#[test]
fn a_line_two_surfaces_touch_along_is_none_they_cross_at() {
    let k = Kernel::default();
    let frame = Axis2Placement::new(Point3::ZERO, Vec3::X, Vec3::Y);
    let round = Cone::create_canonical_bounded_cylinder(&k, &frame, 10.0, 0.0, 360.0, 40.0);
    let round = Surface::from(round.unwrap());
    let own = round.natural_uv_domain_with_nurb(&k).unwrap();
    for (x, lines) in [(6.0, 2), (10.0, 0)] {
        let flat = plane(Point3::new(x, 0.0, 20.0), Vec3::X, 60.0);
        let on = flat.natural_uv_domain_with_nurb(&k).unwrap();
        let found = sections(&k, [&round, &flat], [&own, &on], 1e-4, 0.01).unwrap();
        assert_eq!(found.len(), lines, "x = {x}");
    }
}
