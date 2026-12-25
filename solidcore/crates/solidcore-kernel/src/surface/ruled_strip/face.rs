//! Whether a ruling lies on a face beside the edge it leaves ([`ruling_copies_face`]): a strip
//! all of whose rulings do is a copy of the face, not an extension of it.
//!
//! - The ruling is read against the face at points of it ([`super::ruling_on_face`]), each where
//!   it drops square onto the surface ([`face_beside`]). A point that has left the face settles
//!   it.
//! - Points that all agree prove nothing of what lies between them, except on a plane or a
//!   quadric, whose equation along a line is a polynomial of degree 2 at most. A torus holds no
//!   straight line. On a spline or a surface of revolution the face between two feet is enclosed
//!   by control points: with all of them within the tolerance of a plane through the ruling, no
//!   part of the face there rises or falls away from it. A stretch not proved so is halved and
//!   read again, and one still not proved when no longer than the first read is out counts as
//!   left: what is not proved a copy is none.
//!
//! Not upstream: no counterpart in SMLib. Deviations: none. No recursion.

use super::{ruling_on_face, FaceBeside};
use crate::eval::normal_section::normal_section;
use crate::eval::query::bezier_spans;
use crate::eval::spline::{affine, linear};
use crate::eval::vec::VecExt;
use crate::eval::{uv, EvalCurve, EvalSurface, SurfaceEval};
use crate::geom::vector3d::Vec3;
use crate::math::det;

/// The most points of a ruling [`ruling_copies_face`] reads. Past it the ruling is not proved to
/// lie on the face.
pub const MOST_READS: usize = 1024;

/// The part of a surface's parameter range the box between two feet is widened by, so two feet
/// on one parameter line still enclose a piece of the surface.
const WIDENED: f64 = 1e-6;

/// The most half turn (radians) between two feet on a surface of revolution that is enclosed
/// whole.
const MOST_HALF_TURN: f64 = 1.0;

/// How a ruling is read against a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// How far out the first point is read, and the shortest stretch looked at: more than
    /// `within`, or the edge itself would be beside the face for a ruling that leaves it.
    pub clear: f64,
    /// How far sideways a point may lie from its foot, and the foot from the trimmed face.
    pub within: f64,
    /// How far out the face, to second order, is compared with the ruling.
    pub reach: f64,
    /// How far they may part by `reach` (past it, by the same angle).
    pub tol: f64,
}

/// A ruling's point dropped square onto a surface.
#[derive(Clone, Copy, Debug)]
struct Foot {
    uv: [f64; 2],
    at: Vec3,
    normal: Vec3,
    face: FaceBeside,
}

/// The foot on `surface` of the point `q` of a ruling along the unit `along`, `q` sideways of it
/// no more than `within`, and the surface's reading there. The curvature is 0 where it can't be
/// read or the ruling runs along the normal: its height and slope still count. `None` where `q`
/// has no foot, or the surface no normal there.
fn face_beside(surface: &SurfaceEval, q: Vec3, along: Vec3, within: f64) -> Option<Foot> {
    let uv = surface.project(q, None, f64::INFINITY)?;
    surface.is_foot(uv, q, within)?.then_some(())?;
    let (at, su, sv) = surface.derivs(uv[0], uv[1])?;
    let normal = su.cross(sv).normalized()?;
    let slope = along.dot(normal);
    let bend = |t: Vec3| normal_section(&surface.partials(uv[0], uv[1])?, normal, t);
    let curvature = (along - normal * slope)
        .normalized()
        .and_then(bend)
        .map_or(0.0, |s| s.curvature);
    let height = (q - at).dot(normal);
    let face = FaceBeside {
        height,
        slope,
        curvature,
    };
    Some(Foot {
        uv,
        at,
        normal,
        face,
    })
}

/// Whether the ruling from `p` along the unit `along`, `length` long, lies on the face of
/// `surface` that `on_face` says a point of it is on (as the face is trimmed), wherever it is
/// beside it. `Some(false)`: it leaves the face, or is not proved to stay on it; `Some(true)`: it
/// is a copy of a line of it; `None`: no point read is beside the face.
///
/// Where the face ends, or has a hole, between two points read, the end is found within
/// `look.clear`. A stretch with both its ends off the face is taken as off it. Nearer the edge
/// than `look.clear` nothing is read, nor past it for a `length` of 0 (not known): there the
/// first point alone answers.
///
/// # Errors
/// Those of `on_face`.
pub fn ruling_copies_face<E>(
    surface: &SurfaceEval,
    [p, along]: [Vec3; 2],
    length: f64,
    look: &Look,
    mut on_face: impl FnMut(Vec3) -> Result<bool, E>,
) -> Result<Option<bool>, E> {
    let &Look {
        clear,
        within,
        reach,
        tol,
    } = look;
    let mut foot = |s: f64| -> Result<Option<Foot>, E> {
        match face_beside(surface, p + along * s, along, within) {
            Some(f) if on_face(f.at)? => Ok(Some(f)),
            _ => Ok(None),
        }
    };
    let mut read: Vec<(f64, Option<Foot>)> = Vec::new();
    let on = ruling_on_face(clear, length, [reach, tol], |s| {
        let f = foot(s)?;
        read.push((s, f));
        Ok(f.map(|f| f.face))
    })?;
    if on != Some(true) {
        return Ok(on);
    }
    match surface {
        SurfaceEval::Eval(EvalSurface::Plane { .. }, _)
        | SurfaceEval::Cylinder { .. }
        | SurfaceEval::Cone { .. }
        | SurfaceEval::Sphere { .. } => return Ok(on),
        SurfaceEval::Torus { .. } => return Ok(Some(false)),
        SurfaceEval::Eval(..) => {}
    }
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reads = read.len();
    let mut open: Vec<[(f64, Option<Foot>); 2]> = read
        .iter()
        .zip(read.iter().skip(1))
        .map(|(a, b)| [*a, *b])
        .collect();
    while let Some([a, b]) = open.pop() {
        let off = |s: f64| tol * (s / reach).max(1.0);
        match (a.1, b.1) {
            (None, None) => continue,
            (Some(f), Some(g)) => {
                if lies_between(surface, [&f, &g], [p + along * a.0, along], off(b.0)) {
                    continue;
                }
                if b.0 - a.0 <= clear {
                    return Ok(Some(false));
                }
            }
            _ if b.0 - a.0 <= clear => continue,
            _ => {}
        }
        reads += 1;
        let s = 0.5 * (a.0 + b.0);
        let middle = foot(s)?;
        let leaves = |f: Foot| f.face.height.abs() > off(s) || f.face.parts(reach, tol);
        if reads > MOST_READS || middle.is_some_and(leaves) {
            return Ok(Some(false));
        }
        open.push([a, (s, middle)]);
        open.push([(s, middle), b]);
    }
    Ok(on)
}

/// Whether the part of `surface` between the feet `f` and `g` of two points of a ruling (the box
/// of their parameters) lies within `tol` of the plane through the ruling square to the normal at
/// `f`, proved on control points. `q` is a point of the ruling along the unit `along`.
fn lies_between(
    surface: &SurfaceEval,
    [f, g]: [&Foot; 2],
    [q, along]: [Vec3; 2],
    tol: f64,
) -> bool {
    let SurfaceEval::Eval(form, _) = surface else {
        return false;
    };
    let Some(normal) = (f.normal - along * f.normal.dot(along)).normalized() else {
        return false;
    };
    let domain = surface.domain();
    let [us, vs] = [0usize, 1].map(|d| {
        let of = |x: &[f64; 2]| x.get(d).copied().unwrap_or(f64::NAN);
        let range = domain.range.get(d).copied().flatten();
        let period = domain.period.get(d).copied().flatten();
        between(of(&f.uv), of(&g.uv), range, period)
    });
    let near = |c: &[f64; 4]| {
        let at = Vec3::new(c[0] / c[3], c[1] / c[3], c[2] / c[3]);
        (at - q).dot(normal).abs() <= tol
    };
    let boxes = |x: &[[f64; 2]], y: &[[f64; 2]], within: &dyn Fn([f64; 2], [f64; 2]) -> bool| {
        !x.is_empty() && !y.is_empty() && x.iter().all(|a| y.iter().all(|b| within(*a, *b)))
    };
    match form {
        EvalSurface::Plane { .. } => false,
        EvalSurface::Nurbs(n) => boxes(&us, &vs, &|u, v| {
            patch(n.knots(), n.count(), n.ctrl(), [u, v]).is_some_and(|c| c.iter().all(near))
        }),
        EvalSurface::Revolved {
            profile,
            origin,
            axis,
            transform,
            swap,
        } => {
            let (along, turns) = if *swap { (&vs, &us) } else { (&us, &vs) };
            boxes(along, turns, &|t, angles| {
                let turned = Turned {
                    origin: *origin,
                    axis: *axis,
                    transform,
                    angles,
                };
                turned.lies_within(profile, t, [q, normal], tol)
            })
        }
    }
}

/// The parameters from `a` to `b` one way of a surface, widened by [`WIDENED`] of its `range` and
/// kept in it: across the seam of a periodic one, the parts either side of it. None where they
/// leave the range.
fn between(a: f64, b: f64, range: Option<(f64, f64)>, period: Option<f64>) -> Vec<[f64; 2]> {
    let b = uv::unwrap(b, a, period);
    let Some((from, to)) = range else {
        return vec![[a.min(b), a.max(b)]];
    };
    let wider = WIDENED * (to - from);
    let (lo, hi) = (a.min(b) - wider, a.max(b) + wider);
    let turns = period.map_or(vec![0.0], |p| vec![-p, 0.0, p]);
    turns
        .iter()
        .map(|t| [(lo + t).max(from), (hi + t).min(to)])
        .filter(|[lo, hi]| lo < hi)
        .collect()
}

/// The Bézier control points (homogeneous) of the part over the box `u` × `v` of the tensor
/// spline on `knots` with `count` control points `ctrl` each way (u fastest). `None` where it is
/// no such spline, or a weight is not positive.
fn patch(
    knots: &[Vec<f64>; 2],
    [across, along]: [usize; 2],
    ctrl: &[[f64; 4]],
    [u, v]: [[f64; 2]; 2],
) -> Option<Vec<[f64; 4]>> {
    let [ku, kv] = knots;
    let points = |knots: &[f64], ctrl: &[[f64; 4]], range| -> Option<Vec<[f64; 4]>> {
        let spans = bezier_spans(knots, ctrl, range)?;
        (!spans.is_empty()).then(|| spans.into_iter().flat_map(|(_, c)| c).collect())
    };
    let columns: Vec<Vec<[f64; 4]>> = (0..across)
        .map(|i| {
            let column = (0..along).map(|j| ctrl.get(j * across + i).copied());
            points(kv, &column.collect::<Option<Vec<_>>>()?, v)
        })
        .collect::<Option<_>>()?;
    let mut out = Vec::new();
    for k in 0..columns.first()?.len() {
        let row: Vec<[f64; 4]> = columns
            .iter()
            .map(|c| c.get(k).copied())
            .collect::<Option<_>>()?;
        out.extend(points(ku, &row, u)?);
    }
    Some(out)
}

/// A surface of revolution over the `angles` of its turn.
struct Turned<'a> {
    origin: Vec3,
    axis: Vec3,
    transform: &'a [[f64; 4]; 3],
    angles: [f64; 2],
}

impl Turned<'_> {
    /// Whether `profile` over its parameters `t`, turned through the angles, stays within `tol`
    /// of the plane through `q` square to the unit `normal`. At every angle a point of it is a
    /// mean of the control points turned that far. Turned by `d` from the middle angle, one at
    /// `r` from the axis moves by `r (cos d − 1)` outward and `r sin d` along the turn.
    fn lies_within(
        &self,
        profile: &EvalCurve,
        t: [f64; 2],
        [q, normal]: [Vec3; 2],
        tol: f64,
    ) -> bool {
        let [from, to] = self.angles;
        let half = 0.5 * (to - from);
        if half.is_nan() || half > MOST_HALF_TURN {
            return false;
        }
        let (sin, cos) = det::sin_cos(0.5 * (from + to));
        let (aside, inward) = {
            let (s, c) = det::sin_cos(half);
            (s, 1.0 - c)
        };
        let near = |c: &[f64; 4]| {
            let from_axis = Vec3::new(c[0] / c[3], c[1] / c[3], c[2] / c[3]) - self.origin;
            let height = self.axis * from_axis.dot(self.axis);
            let radial = from_axis - height;
            let out = radial * cos + self.axis.cross(radial) * sin;
            let at = affine(self.transform, self.origin + height + out);
            let [out, turn] = [out, self.axis.cross(out)].map(|v| linear(self.transform, v));
            let moved = inward * out.dot(normal).abs() + aside * turn.dot(normal).abs();
            (at - q).dot(normal).abs() + moved <= tol
        };
        bezier_spans(profile.knots(), profile.ctrl(), t).is_some_and(|spans| {
            !spans.is_empty() && spans.iter().all(|(_, piece)| piece.iter().all(near))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{Axes, Domain};

    const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
    const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
    const Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);
    /// Off a body of size 50.
    const LOOK: Look = Look {
        clear: 0.004,
        within: 5e-4,
        reach: 2.5,
        tol: 5e-4,
    };

    fn copies(surface: &SurfaceEval, from: Vec3, along: Vec3, length: f64) -> Option<bool> {
        ruling_copies_face(surface, [from, along], length, &LOOK, |_| Ok::<_, ()>(true)).unwrap()
    }

    /// A wall over y 0…20 whose section is the clamped spline of `degree` on `knots` through the
    /// control points `(s, z)`, s along x: v runs along x.
    fn wall(degree: usize, knots: &[f64], section: &[[f64; 2]]) -> SurfaceEval {
        let row = |[s, z]: &[f64; 2]| [[*s, 0.0, *z, 1.0], [*s, 20.0, *z, 1.0]];
        let form = EvalSurface::nurbs(
            [1, degree],
            [vec![0.0, 0.0, 1.0, 1.0], knots.to_vec()],
            [2, section.len()],
            section.iter().flat_map(row).collect(),
        );
        let domain = uv::domain(&form);
        SurfaceEval::Eval(form, domain)
    }

    /// A cubic wall on knots every quarter from 0 to 8, its control points at the Greville points,
    /// so x is the parameter itself, all at z = 0 but those `lifted` gives.
    fn cubic(lifted: impl Fn(usize) -> f64) -> SurfaceEval {
        let inner = (0..=32).map(|k| f64::from(k) * 0.25);
        let knots: Vec<f64> = [0.0; 3].into_iter().chain(inner).chain([8.0; 3]).collect();
        let section: Vec<[f64; 2]> = (0..knots.len() - 4)
            .map(|i| {
                [
                    (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0,
                    lifted(i),
                ]
            })
            .collect();
        wall(3, &knots, &section)
    }

    /// A cylinder of radius 20 about y and the ruling along x touching it at (0, 0, 20). At s out
    /// the foot is at 20 · (s, 0, 20) / l, l = √(400 + s²): the height l − 20, the slope s / l,
    /// and the section across the axis bends 1/20 toward the axis, against the height. On a plane
    /// and square to it: the slope 1, no bend.
    #[test]
    fn a_face_is_read_at_the_foot_of_a_rulings_point() {
        let can = can();
        for s in [0.1, 3.0, 15.0] {
            let q = Vec3::new(s, 0.0, 20.0);
            let Foot { at, face, .. } = face_beside(&can, q, X, 1e-6).unwrap();
            let l = q.length();
            assert!((at - q * (20.0 / l)).length() < 1e-12, "{at:?}");
            assert!((face.height.abs() - (l - 20.0)).abs() < 1e-12, "{face:?}");
            assert!((face.slope.abs() - s / l).abs() < 1e-12, "{face:?}");
            assert!((face.curvature.abs() - 0.05).abs() < 1e-12, "{face:?}");
            assert!(face.height * face.slope > 0.0 && face.height * face.curvature < 0.0);
        }
        let Foot { at, face, .. } =
            face_beside(&flat(), Vec3::new(0.2, 0.3, 4.0), Z, 1e-6).unwrap();
        assert_eq!(at, Vec3::new(0.2, 0.3, 0.0));
        assert_eq!((face.height, face.slope, face.curvature), (4.0, 1.0, 0.0));
    }

    fn can() -> SurfaceEval {
        SurfaceEval::Cylinder {
            axes: Axes {
                o: Vec3::ZERO,
                x: Z,
                y: X,
                z: Y,
            },
            radius: 20.0,
        }
    }

    fn flat() -> SurfaceEval {
        let form = EvalSurface::Plane {
            origin: Vec3::ZERO,
            du: X,
            dv: Y,
        };
        let domain: Domain = uv::domain(&form);
        SurfaceEval::Eval(form, domain)
    }

    /// Along a plane and along a cylinder's axis a ruling is a copy whatever its length; across
    /// the axis, or 0.5° off the plane (0.022 at 2.5 out), it is none. On a torus no line lies.
    #[test]
    fn a_ruling_copies_a_plane_and_a_cylinders_line() {
        let top = Vec3::new(0.0, 0.0, 20.0);
        for length in [0.0, 0.1, 15.0, 1000.0] {
            assert_eq!(copies(&flat(), Vec3::ZERO, X, length), Some(true));
            assert_eq!(copies(&can(), top, Y, length), Some(true));
            assert_eq!(copies(&can(), top, X, length), Some(false));
            let turned = Vec3::new(det::sqrt(1.0 - 0.0087 * 0.0087), 0.0, 0.0087);
            assert_eq!(copies(&flat(), Vec3::ZERO, turned, length), Some(false));
        }
        let ring = SurfaceEval::Torus {
            axes: Axes {
                o: Vec3::ZERO,
                x: X,
                y: Y,
                z: Z,
            },
            major: 1e6,
            minor: 5.0,
            tube: 0.0,
        };
        assert_eq!(copies(&ring, Vec3::new(1e6, 0.0, 5.0), Y, 2.0), Some(false));
    }

    /// A spline wall 8 long, flat but for one control point 0.3 up: a smooth bump from 4 to 5 (its
    /// four spans), 0.2 high at 4.5. A ruling 8 long read at the whole numbers, at halvings of 1
    /// and at 0.004 finds the wall flat at every one: 4 and 5 are where the bump starts and ends,
    /// with no slope and no bend. It leaves the wall all the same. Up to 4 it lies on it, as it
    /// does all along the wall with no bump.
    #[test]
    fn a_bump_between_the_points_read_is_found() {
        // The spline on knots 4, 4.25, 4.5, 4.75, 5: the first of them is knot 3 + 16.
        let bump = cubic(|i| if i == 19 { 0.3 } else { 0.0 });
        let from = Vec3::new(0.0, 7.0, 0.0);
        let mut seen = Vec::new();
        let sampled = ruling_on_face(LOOK.clear, 8.0, [LOOK.reach, LOOK.tol], |s| {
            let f = face_beside(&bump, from + X * s, X, LOOK.within);
            seen.push(s);
            Ok::<_, ()>(f.map(|f| f.face))
        });
        assert_eq!(sampled, Ok(Some(true)), "{seen:?}");
        let top = bump.project(Vec3::new(4.5, 7.0, 0.0), None, f64::INFINITY);
        let top = bump.point(top.unwrap()).unwrap();
        assert!((top - Vec3::new(4.5, 7.0, 0.2)).length() < 0.05, "{top:?}");
        assert_eq!(copies(&bump, from, X, 8.0), Some(false));
        assert_eq!(copies(&bump, from, X, 4.0), Some(true));
        let level = cubic(|_| 0.0);
        assert_eq!(copies(&level, from, X, 8.0), Some(true));
        // Across its parameter lines too, 10 long at 3 : 4.
        let slanted = Vec3::new(0.6, 0.8, 0.0);
        assert_eq!(copies(&level, from, slanted, 10.0), Some(true));
        assert_eq!(copies(&bump, from, slanted, 10.0), Some(false));
    }

    /// A ruling that runs on past the end of a spline wall, at 3 here, is still a copy of it; with
    /// no point beside the wall there is no answer.
    #[test]
    fn a_ruling_past_the_end_of_a_spline_face_copies_it() {
        let level = cubic(|_| 0.0);
        let ends = |end: f64, length: f64| {
            let from = Vec3::new(0.0, 7.0, 0.0);
            ruling_copies_face(&level, [from, X], length, &LOOK, |q| Ok::<_, ()>(q.x < end))
        };
        for length in [2.0, 8.0, 500.0] {
            assert_eq!(ends(3.0, length), Ok(Some(true)), "{length}");
        }
        assert_eq!(ends(0.0, 8.0), Ok(None));
        let from = Vec3::new(0.0, 7.0, 0.0);
        let fails = ruling_copies_face(&level, [from, X], 8.0, &LOOK, |_| Err("no"));
        assert_eq!(fails, Err("no"));
    }

    /// A profile turned about z: straight up at 10 from the axis to z = 8, a cylinder, on which a
    /// ruling up is a copy and one along the turn is none; and one that is straight but for the
    /// bump of the wall above, which it leaves.
    #[test]
    fn a_ruling_on_a_turned_profile_is_proved_on_the_profile() {
        let turned = |lifted: &dyn Fn(usize) -> f64| {
            let SurfaceEval::Eval(EvalSurface::Nurbs(n), _) = cubic(lifted) else {
                panic!("a spline")
            };
            let section = n.ctrl().iter().step_by(2);
            let ctrl = section.map(|c| [10.0 + c[2], 0.0, c[0], 1.0]).collect();
            let form = EvalSurface::Revolved {
                profile: EvalCurve::new(3, n.knots()[1].clone(), ctrl),
                origin: Vec3::ZERO,
                axis: Z,
                transform: [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                ],
                swap: false,
            };
            let domain = uv::domain(&form);
            SurfaceEval::Eval(form, domain)
        };
        let from = Vec3::new(6.0, 8.0, 0.0);
        let level = turned(&|_| 0.0);
        assert_eq!(copies(&level, from, Z, 8.0), Some(true));
        let round = Vec3::new(-0.8, 0.6, 0.0);
        let up = Vec3::new(6.0, 8.0, 4.0);
        assert_eq!(copies(&level, up, round, 8.0), Some(false));
        let bump = turned(&|i| if i == 19 { 0.3 } else { 0.0 });
        assert_eq!(copies(&bump, from, Z, 8.0), Some(false));
        assert_eq!(copies(&bump, from, Z, 4.0), Some(true));
    }
}
