//! Not upstream: a skin that closes back onto its first section (tangency-labs/solidcraft#34056).
//!
//! The open skin interpolates each column of the compatible sections' control points across
//! the sections at chord-length parameters. A closed skin through sections `s_0 .. s_{n-1}`
//! interpolates the same columns *periodically*: with `t_0 = 0 < t_1 < ... < t_{n-1} < t_n = 1`
//! the chord-length parameters of the closed chain `s_0, .., s_{n-1}, s_0` (the open skin's rule,
//! [`measured_params`], with the closing step counted), each column is the cubic spline on the
//! breaks `t_0 .. t_n` that passes through its points at `t_0 .. t_{n-1}` and whose value, first
//! and second derivative at 1 are those at 0 (Schoenberg's periodic interpolation at the knots,
//! which odd degrees always solve: de Boor, A Practical Guide to Splines, ch. IV;
//! [`Interpolant::periodic`]). The skin is then C2 across every section and across the seam at
//! `s_0`: curvature-continuous all round, with no start and no end.
//!
//! The steps between sections are always measured by points on them
//! ([`crate::sweep::skin_ends::SkinStarts::homogeneous_spacing`] has no effect here): there was no
//! closed skin before #33625, so there is no shape made with the older spacing to keep, and where
//! the sections lie does not change the skin.
//!
//! The sections are made compatible on the union of their knots, each the curve it was. Where two
//! of them have full breaks within a thousandth of the range of each other (a vertex, or the end of
//! an arc's quadratic, a hair round from the other sections'), those pair up at one parameter
//! first ([`share_full_breaks`]), as they do in the open skin without end
//! conditions; apart, each would crease the skin.
//!
//! The columns are interpolated in homogeneous coordinates, as the open skin interpolates them
//! (Piegl and Tiller, The NURBS Book, 10.3): sections with the same weights (circles) keep them
//! along the skin, since periodic interpolation of a constant is that constant. A net whose
//! interpolated weights are not all above 0 has no rational form and is refused.
//!
//! The spline is kept in the clamped form of its space, whose first and last control rows are
//! the seam's value: they are made the same row exactly, so the iso curves at both ends of the
//! skin are the same curve (the first section) and the faces' edges there stitch into one.

use crate::error::{sweep::SweepFailure, Result, SolidError};
use crate::geom::spline_space::{Interpolant, Space};
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::nurbs::b_spline_surface::BSplineSurface;
use crate::nurbs::b_spline_surface_n_lib::p1::create_nlib_curve;
use crate::nurbs::crv_basic::Curve;
use crate::nurbs::crv_tool::p2::{share_full_breaks, KnotMap};
use crate::nurbs::math::{CPoint, NOW};
use crate::nurbs::srf_basic::Surface;
use crate::sweep::skin_ends::{measured_params, prepared};

const OP: &str = "sweep::skin_closed::skinned_surface_closed";

/// The degree of a closed skin across its sections: cubic, the lowest odd degree that is
/// curvature-continuous (periodic interpolation at the knots is always solvable for odd
/// degrees).
pub const CLOSED_SKIN_DEGREE: usize = 3;

/// The fewest sections a closed skin takes: two sections close only onto themselves.
pub const CLOSED_SKIN_FEWEST_SECTIONS: usize = 3;

/// The skin through B-spline `cross_sections` that closes back onto the first one, periodic
/// across them (the module's construction), as [`BSplineSurface::create_skinned_surface`]'s
/// skin takes its sections (`SurfParamType::U` across them); with `want_maps` also where each
/// section's knots went in the skin's knots along the sections ([`KnotMap`], one per section).
///
/// # Errors
///
/// [`SweepFailure::LoftClosedSections`] for fewer than [`CLOSED_SKIN_FEWEST_SECTIONS`]
/// sections, [`SweepFailure::LoftClosedWeights`] for interpolated weights not all above 0;
/// those of the curves' conversion and compatibility, of the parameters (sections that
/// coincide) and of the interpolation.
pub(crate) fn skinned_surface_closed(
    cross_sections: &[BSplineCurve],
    want_maps: bool,
) -> Result<(BSplineSurface, Option<Vec<Option<KnotMap>>>)> {
    let sections = cross_sections.len();
    if sections < CLOSED_SKIN_FEWEST_SECTIONS {
        return Err(SolidError::sweep(
            OP,
            SweepFailure::LoftClosedSections { sections },
        ));
    }
    let mut curves: Vec<Curve> = cross_sections
        .iter()
        .map(create_nlib_curve)
        .collect::<Result<_>>()?;
    let mut maps: Option<Vec<Option<KnotMap>>> = want_maps.then(|| {
        curves
            .iter()
            .map(|c| Some(KnotMap::identity(c.knots())))
            .collect()
    });
    // Breaks of two sections a hair apart become one: the skin would have a crease at each.
    share_full_breaks(&mut curves, maps.as_deref_mut())?;
    // (the open parameters are not used: the closed chain has its own)
    prepared(
        &mut curves,
        None,
        maps.as_deref_mut(),
        &mut Vec::new(),
        true,
        false,
    )?;
    let skin = closed_skin(&curves)?;
    Ok((BSplineSurface::from_gw_nurb(&skin), maps))
}

/// The closed skin through compatible `curves` (at least three): the module's construction.
fn closed_skin(curves: &[Curve]) -> Result<Surface> {
    let bad = |reason: &'static str| SolidError::invalid_input(OP, reason);
    let first = curves.first().ok_or_else(|| bad("no sections"))?;
    let (nc, pc, uc) = (first.n(), first.degree(), first.knots().to_vec());
    if curves
        .iter()
        .any(|c| c.n() != nc || c.cpts().len() != nc + 1)
    {
        return Err(bad("the sections are not compatible"));
    }
    let rational = first.is_rational();
    // The closed chain's chord-length parameters: the open rule over the sections and the first
    // again, so the closing step counts as the others do.
    let mut chain = curves.to_vec();
    chain.push(first.clone());
    let breaks = measured_params(&chain)?;
    if breaks.len() != curves.len() + 1 || breaks.windows(2).any(|w| !matches!(w, [a, b] if b > a))
    {
        return Err(bad(
            "two neighbouring sections of the closed loft coincide: no parameter step between them",
        ));
    }
    let space = Space::with_breaks(CLOSED_SKIN_DEGREE, &breaks)?;
    let knots = space.knots().to_vec();
    let nodes = breaks.get(..curves.len()).unwrap_or_default().to_vec();
    let operator = Interpolant::periodic(space, nodes)?;
    let rows = operator.space().count();
    let mut net: Vec<Vec<CPoint>> = vec![Vec::new(); rows];
    for j in 0..=nc {
        let column: Vec<[f64; 4]> = curves
            .iter()
            .map(|c| {
                c.cpts()
                    .get(j)
                    .map(|p| [p.x, p.y, p.z, if rational { p.w } else { 1.0 }])
            })
            .collect::<Option<_>>()
            .ok_or_else(|| bad("the sections are not compatible"))?;
        let mut fitted = operator.fit(&column)?;
        // The clamped form's end rows are the seam's value, equal to rounding: made equal.
        let seam = fitted.first().copied();
        if let (Some(seam), Some(last)) = (seam, fitted.last_mut()) {
            *last = seam;
        }
        if fitted.len() != rows {
            return Err(bad(
                "the interpolation gave another number of control points",
            ));
        }
        for (row, [x, y, z, w]) in net.iter_mut().zip(fitted) {
            if rational && !(w > 0.0 && w.is_finite()) {
                return Err(SolidError::sweep(OP, SweepFailure::LoftClosedWeights));
            }
            row.push(CPoint {
                x,
                y,
                z,
                w: if rational { w } else { NOW },
            });
        }
    }
    let surface = Surface::new(net, CLOSED_SKIN_DEGREE, pc, knots, uc)?;
    surface.weights_are_valid()?;
    Ok(surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;
    use crate::nurbs::knots::Side;
    use crate::nurbs::nurbs_crv::crv_derivs_into;

    /// The circle of radius 5 at angle `turn` quarters round Z on a ring of radius 50, as four
    /// rational quadratics on `[0, 1]` that meet at `breaks`.
    fn circle(turn: usize, breaks: [f64; 3]) -> BSplineCurve {
        let (c, s) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][turn % 4];
        let around = [
            (1.0, 0.0),
            (1.0, -1.0),
            (0.0, -1.0),
            (-1.0, -1.0),
            (-1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (1.0, 0.0),
        ];
        let net = around
            .iter()
            .enumerate()
            .map(|(i, (out, up))| {
                let w = if i % 2 == 0 {
                    1.0
                } else {
                    std::f64::consts::FRAC_1_SQRT_2
                };
                let rho = w * (50.0 + 5.0 * out);
                CPoint::new(rho * c, rho * s, w * 5.0 * up, w)
            })
            .collect();
        let [a, b, d] = breaks;
        let knots = vec![0.0, 0.0, 0.0, a, a, b, b, d, d, 1.0, 1.0, 1.0];
        BSplineCurve::from_nurb(Curve::new(net, 2, knots).unwrap(), 3, false)
    }

    /// #34056: circles whose quarters end a hair apart make the skin of circles whose quarters
    /// end together: no span between the two ends, and every row of its net along the sections,
    /// a blend of all of them, runs straight on where its pieces meet. (With both breaks kept, a
    /// row jumped towards the odd section at each and turned by more than 80 degrees, however
    /// near they were.) The map of the odd section's knots says where its quarter went.
    #[test]
    fn breaks_a_hair_apart_do_not_crease_the_skin() {
        for by in [5e-8, -5e-8, 1e-6, -1e-5, 9e-4, -9e-4] {
            let even = [0.25, 0.5, 0.75];
            let odd = [0.25 + by, 0.5, 0.75];
            let sections = [
                circle(0, even),
                circle(1, odd),
                circle(2, even),
                circle(3, even),
            ];
            let (skin, maps) = skinned_surface_closed(&sections, true).unwrap();
            let net = skin.gw_nurb().unwrap();
            let knots = net.v_knots().to_vec();
            let quarter = 0.25_f64.min(0.25 + by);
            let mut distinct = knots.clone();
            distinct.dedup();
            assert_eq!(distinct, [0.0, quarter, 0.5, 0.75, 1.0], "{by:e}");
            let maps = maps.unwrap();
            assert_eq!(maps[0].as_ref().unwrap().get(0.25), Some(quarter));
            assert_eq!(maps[1].as_ref().unwrap().get(0.25 + by), Some(quarter));
            for (i, row) in net.cpts().into_iter().enumerate() {
                let row = Curve::new(row, 2, knots.clone()).unwrap();
                for at in [quarter, 0.5, 0.75] {
                    let along = |side: Side| {
                        let mut d = [Vec3::ZERO; 2];
                        crv_derivs_into(&row, at, side, &mut d).unwrap();
                        d[1] / d[1].length()
                    };
                    let turn = (along(Side::Left) - along(Side::Right)).length();
                    assert!(turn < 1e-9, "{by:e}: row {i} turns by {turn:e} at {at}");
                }
            }
        }
    }
}
