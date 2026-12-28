//! A thickness that changes at a constant rate along a line (tangency-labs/solidcraft#34045):
//! `from_thickness` at `from`, `to_thickness` at `to`, and at any point `p` the thickness at the
//! foot of `p` on the line through them, `t(p) = t_from + g·(p − from)` with the gradient
//! `g = (t_to − t_from)·(to − from)/|to − from|²`. Past the two points it changes at the same
//! rate, so `t` is affine in space.
//!
//! A sheet thickened by it is `{ p + s·n : p on the sheet, s between 0 and t(p) }`. On a flat
//! sheet (one plane, unit normal `n`) the skin `{ p + c·t(p)·n }` (`c = 1`, or `±½` for half
//! each way) is itself a plane, [`ThicknessRamp::skin_plane`], because `t` is affine.

use cad_values::Vec3;

use crate::values::Aabb3;
use crate::vec_geom::Vec3Geom as _;

/// A thickness `from_thickness` at `from` changing at a constant rate to `to_thickness` at `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThicknessRamp {
    from: Vec3,
    from_thickness: f64,
    /// The thickness's change per unit move, along `to − from`.
    gradient: Vec3,
}

impl ThicknessRamp {
    /// The ramp from `from_thickness` at `from` to `to_thickness` at `to`; `None` when a point or
    /// a thickness is not finite, the two points are one (no line to change along), or the rate is
    /// past the largest number.
    #[must_use]
    pub fn new(
        from: Vec3,
        from_thickness: f64,
        to: Vec3,
        to_thickness: f64,
    ) -> Option<ThicknessRamp> {
        let finite = |v: Vec3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
        if !(finite(from) && finite(to) && from_thickness.is_finite() && to_thickness.is_finite()) {
            return None;
        }
        let along = to - from;
        let len2 = along.dot(along);
        if !(len2 > 0.0 && len2.is_finite()) {
            return None;
        }
        let gradient = along * ((to_thickness - from_thickness) / len2);
        let ramp = ThicknessRamp {
            from,
            from_thickness,
            gradient,
        };
        // (the length of a gradient of finite parts can still be past the largest number)
        let rate = ramp.slope().map_or(0.0, |(_, rate)| rate);
        (finite(gradient) && rate.is_finite()).then_some(ramp)
    }

    /// The point the thickness is given at first.
    #[must_use]
    pub fn from(&self) -> Vec3 {
        self.from
    }

    /// The thickness at `p`.
    #[must_use]
    pub fn at(&self, p: Vec3) -> f64 {
        self.from_thickness + self.gradient.dot(p - self.from)
    }

    /// The unit direction the thickness grows along and how much it grows per unit length along
    /// it; `None` when it is the same everywhere (equal thicknesses).
    #[must_use]
    pub fn slope(&self) -> Option<(Vec3, f64)> {
        // Not `normalized`, whose floor is for lengths in mm: a rate of 5e-10 per mm is 1e-6 over 2 m.
        // By its largest part first: the square of a rate past 1e154 or under 1e-162 is no number.
        let g = self.gradient;
        let largest = g.x.abs().max(g.y.abs()).max(g.z.abs());
        (largest > 0.0).then(|| {
            let scaled = g / largest;
            let len = scaled.dot(scaled).sqrt();
            (scaled / len, largest * len)
        })
    }

    /// Whether `other` is the same thickness at every point, given at other places of one line or
    /// the other way round: as much at one point, and the same gradient, each to rounding. Far from
    /// the origin that is the rounding of the places' own coordinates, and no more.
    #[must_use]
    pub fn same_as(&self, other: &ThicknessRamp) -> bool {
        /// Some thousands of roundings, of what is compared.
        const ROUNDING: f64 = 1e-12;
        let rate = |r: &ThicknessRamp| r.slope().map_or(0.0, |(_, rate)| rate);
        let rates = rate(self) + rate(other);
        let turned = self.gradient - other.gradient;
        let apart = (other.from - self.from).len();
        let size = self.from_thickness.abs() + other.from_thickness.abs() + rates * apart;
        let held = 4.0 * f64::EPSILON * (self.from.len() + other.from.len());
        turned.len() <= ROUNDING * rates
            && (self.at(other.from) - other.from_thickness).abs() <= ROUNDING * size + rates * held
    }

    /// The thickness's least and greatest values over a set that reaches `[low, high]` along
    /// [`ThicknessRamp::slope`]'s direction, measured from [`ThicknessRamp::from`]: the
    /// thickness there is `t_from + rate·level`, which grows with the level. Equal thicknesses
    /// give `[t_from, t_from]` whatever the reach.
    #[must_use]
    pub fn range(&self, reach: [f64; 2]) -> [f64; 2] {
        match self.slope() {
            Some((_, rate)) => [
                self.from_thickness + rate * reach[0],
                self.from_thickness + rate * reach[1],
            ],
            None => [self.from_thickness, self.from_thickness],
        }
    }

    /// The ramp that is this one at every point of the plane through `origin` with unit normal
    /// `normal`, and the same all along that normal: its gradient is the part of this one's in the
    /// plane, and it is given at the foot of [`ThicknessRamp::from`] on the plane. Its slope lies in
    /// the plane, so what a flat sheet's thickness runs over is read there, however steep this ramp
    /// is across it: 1 at the origin to 1e13 at (−1e-12, 0, 10) is 1 − x/10 on XY.
    ///
    /// `None` where rounding may turn the thickness by more than 1e-6 on the part of the plane in
    /// `over`: the part of the gradient along the normal, taken away, leaves some roundings of the
    /// whole gradient behind, and the thickness at the foot is the difference of two that may be
    /// large. With a normal along an axis nothing is left behind (the gradient's other parts are
    /// not touched), so only the second counts.
    #[must_use]
    pub fn over_plane(&self, origin: Vec3, normal: Vec3, over: &Aabb3) -> Option<ThicknessRamp> {
        const MOST: f64 = 1e-6;
        const ROUNDINGS: f64 = 8.0;
        let height = (self.from - origin).dot(normal);
        let across = self.gradient.dot(normal);
        let along_an_axis = [normal.x, normal.y, normal.z]
            .iter()
            .all(|part| *part == 0.0 || part.abs() == 1.0);
        let taken_away = if along_an_axis {
            (height * across).abs()
        } else {
            let far = (over.min - origin).len().max((over.max - origin).len());
            let rate = self.slope().map_or(0.0, |(_, rate)| rate);
            // (a corner of the box is at most the two named ones' distances away)
            rate * (self.from.len() + origin.len() + 2.0 * far)
        };
        let known = ROUNDINGS * f64::EPSILON * taken_away <= MOST;
        known.then(|| ThicknessRamp {
            from: self.from - normal * height,
            from_thickness: self.from_thickness - height * across,
            gradient: self.gradient - normal * across,
        })
    }

    /// The skin over a flat sheet: the sheet's plane through `origin` with unit normal `normal`,
    /// each of its points `p` moved to `p + c·t(p)·normal`. Those points are a plane: writing
    /// `g = g_n·normal + g_P` (`g_P` in the sheet's plane), `t(p) = t(origin) + g_P·(p − origin)`
    /// for `p` in the plane, and a point `q = p + s·normal` is on the skin exactly when
    /// `(q − origin)·(normal − c·g_P) = c·t(origin)`. So the skin is the plane through
    /// `origin + c·t(origin)·normal` with normal `normal − c·g_P` (not of unit length; never zero,
    /// since its part along `normal` is 1). Returns that point and that normal.
    #[must_use]
    pub fn skin_plane(&self, origin: Vec3, normal: Vec3, c: f64) -> (Vec3, Vec3) {
        let in_plane = self.gradient - normal * self.gradient.dot(normal);
        (
            origin + normal * (c * self.at(origin)),
            normal - in_plane * c,
        )
    }

    /// The affine map that carries a flat sheet (the plane through `origin` with unit normal
    /// `normal`) onto its skin at `c = 1` ([`ThicknessRamp::skin_plane`]), each point `p` of the
    /// sheet to `p + t(p)·normal`: `x ↦ x + (t(origin) + g_P·(x − origin))·normal`, `g_P` the
    /// gradient's part in the plane. A shear along the normal and a move, of determinant
    /// `1 + g_P·normal = 1`: it keeps handedness and volume, lines stay lines and a conic a conic.
    /// The matrix is in the row-vector convention (`p' = p·A + b`): rows 0-2 the images of x, y
    /// and z, row 3 the move.
    #[must_use]
    pub fn skin_shear(&self, origin: Vec3, normal: Vec3) -> [[f64; 4]; 4] {
        let in_plane = self.gradient - normal * self.gradient.dot(normal);
        let row = |axis: Vec3| {
            let image = axis + normal * in_plane.dot(axis);
            [image.x, image.y, image.z, 0.0]
        };
        let by = normal * (self.at(origin) - in_plane.dot(origin));
        [
            row(Vec3::new(1.0, 0.0, 0.0)),
            row(Vec3::new(0.0, 1.0, 0.0)),
            row(Vec3::new(0.0, 0.0, 1.0)),
            [by.x, by.y, by.z, 1.0],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// 1 at the origin to 1e13 at (−1e-12, 0, 10): the gradient is (−1e-12, 0, 10)·1e13/100 =
    /// (−0.1, 0, 1e12), so on XY it is 1 − x/10, 1 to −1 over 0 to 20. On the plane z = 2 with the
    /// line from (0, 0, 2) the same. A ramp in the plane is itself there.
    #[test]
    fn a_ramp_over_a_plane_keeps_its_part_along_it() {
        let up = v(0.0, 0.0, 1.0);
        for z in [0.0, 2.0] {
            let steep =
                ThicknessRamp::new(v(0.0, 0.0, z), 1.0, v(-1e-12, 0.0, z + 10.0), 1e13).unwrap();
            let on = steep.over_plane(v(5.0, 5.0, z), up, &around()).unwrap();
            let (dir, rate) = on.slope().unwrap();
            assert!(
                (dir + v(1.0, 0.0, 0.0)).len() < 1e-15 && (rate - 0.1).abs() < 1e-12,
                "{dir} {rate}"
            );
            assert!((on.at(v(20.0, 7.0, z)) + 1.0).abs() < 1e-11);
        }
        let along = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(20.0, 0.0, 0.0), 3.0).unwrap();
        assert_eq!(
            along.over_plane(v(5.0, 5.0, 0.0), up, &around()),
            Some(along)
        );
    }

    /// The box from −20 to 20 each way.
    fn around() -> Aabb3 {
        Aabb3 {
            min: v(-20.0, -20.0, -20.0),
            max: v(20.0, 20.0, 20.0),
        }
    }

    /// On the plane through the origin with normal (0.6, 0.8, 0), which holds (8, −6, 0), the ramp
    /// from 1 there to 1 + r at (14, 2, 0), that point moved 10 along the normal, is 1 everywhere:
    /// all of its gradient is across the plane. For r = 999 it is found to be 1 at (8, −6, 7) and
    /// (−8, 6, 0). For r = 1e13 the rate is 1e12 per unit, and one rounding of it, 2e-4, makes some
    /// thousandths over the 20 units from one point to the other: refused. So is a point given 0.1 above
    /// XY with a rate of 1e12 along Z, whose thickness on XY is 1 − 1e11, known to about 1e-5 only.
    #[test]
    fn a_ramp_too_steep_across_a_plane_to_be_known_on_it_is_refused() {
        let (o, normal) = (v(0.0, 0.0, 0.0), v(0.6, 0.8, 0.0));
        let ramp = |r: f64| {
            ThicknessRamp::new(v(8.0, -6.0, 0.0), 1.0, v(14.0, 2.0, 0.0), 1.0 + r).unwrap()
        };
        let on = ramp(999.0).over_plane(o, normal, &around()).unwrap();
        for p in [v(8.0, -6.0, 7.0), v(-8.0, 6.0, 0.0)] {
            assert!((on.at(p) - 1.0).abs() < 1e-9, "{}", on.at(p));
        }
        assert_eq!(ramp(1e13).over_plane(o, normal, &around()), None);
        let above = ThicknessRamp::new(v(0.0, 0.0, 0.1), 1.0, v(0.0, 0.0, 10.1), 1e13).unwrap();
        assert_eq!(above.over_plane(o, v(0.0, 0.0, 1.0), &around()), None);
    }

    /// The issue's ramp: 1 at x = 0 rising to 3 at x = 20 grows by 2/20 = 0.1 per unit along +X,
    /// so it is 2 at x = 10, 5 at x = 40 and 1 at (0, 7, −3) (square to the line).
    #[test]
    fn a_ramp_changes_at_a_constant_rate_along_its_line() {
        let r = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(20.0, 0.0, 0.0), 3.0).unwrap();
        assert_eq!(r.at(v(10.0, 0.0, 0.0)), 2.0);
        assert_eq!(r.at(v(40.0, 0.0, 0.0)), 5.0);
        assert_eq!(r.at(v(0.0, 7.0, -3.0)), 1.0);
        let (dir, rate) = r.slope().unwrap();
        assert!(
            (dir - v(1.0, 0.0, 0.0)).len() < 1e-15 && (rate - 0.1).abs() < 1e-15,
            "{dir} {rate}"
        );
        // A sheet reaching 0..20 along +X from `from`: 1..3.
        let [low, high] = r.range([0.0, 20.0]);
        assert!(
            (low - 1.0).abs() < 1e-14 && (high - 3.0).abs() < 1e-14,
            "{low} {high}"
        );
    }

    /// One point twice, or a point not finite, gives no ramp; equal thicknesses a flat one.
    #[test]
    fn a_ramp_needs_two_points_and_finite_values() {
        assert_eq!(
            ThicknessRamp::new(v(1.0, 2.0, 3.0), 1.0, v(1.0, 2.0, 3.0), 3.0),
            None
        );
        assert_eq!(
            ThicknessRamp::new(v(f64::NAN, 0.0, 0.0), 1.0, v(1.0, 0.0, 0.0), 3.0),
            None
        );
        assert_eq!(
            ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(1.0, 0.0, 0.0), f64::INFINITY),
            None
        );
        let flat = ThicknessRamp::new(v(0.0, 0.0, 0.0), 2.0, v(5.0, 0.0, 0.0), 2.0).unwrap();
        assert_eq!(flat.slope(), None);
        assert_eq!(flat.range([-4.0, 9.0]), [2.0, 2.0]);
    }

    /// A slight ramp over a long sheet still varies: 1 at x = 0 to 1.000001 at x = 2000 grows by
    /// 1e-6/2000 = 5e-10 per unit, below the floor a length is normalized with, and runs 1 to
    /// 1.000001 over the sheet.
    #[test]
    fn a_slight_ramp_over_a_long_sheet_keeps_its_slope() {
        let r = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(2000.0, 0.0, 0.0), 1.000001).unwrap();
        let (dir, rate) = r.slope().unwrap();
        assert!(
            (dir - v(1.0, 0.0, 0.0)).len() < 1e-15 && (rate - 5e-10).abs() < 1e-18,
            "{dir} {rate}"
        );
        let [low, high] = r.range([0.0, 2000.0]);
        assert!(
            (low - 1.0).abs() < 1e-15 && (high - 1.000001).abs() < 1e-15,
            "{low} {high}"
        );
    }

    /// A rate whose square is no number still has a unit direction: 1 to 1e200 over 1 mm along +X
    /// grows by 1e200 per mm, and 0 to 1e-200 by 1e-200, along +X. At 45° in XY, 0 to 1e200 over
    /// (1, 1, 0) grows by 1e200/√2 along (1, 1, 0)/√2.
    #[test]
    fn a_very_steep_or_slight_ramp_keeps_its_slope() {
        for (to, first, last, along, want) in [
            (v(1.0, 0.0, 0.0), 1.0, 1e200, v(1.0, 0.0, 0.0), 1e200),
            (v(1.0, 0.0, 0.0), 0.0, 1e-200, v(1.0, 0.0, 0.0), 1e-200),
            (
                v(1.0, 1.0, 0.0),
                0.0,
                1e200,
                v(0.5f64.sqrt(), 0.5f64.sqrt(), 0.0),
                1e200 * 0.5f64.sqrt(),
            ),
        ] {
            let r = ThicknessRamp::new(v(0.0, 0.0, 0.0), first, to, last).unwrap();
            let (dir, rate) = r.slope().unwrap();
            assert!(
                (dir - along).len() < 1e-15 && (rate / want - 1.0).abs() < 1e-15,
                "{last}: {dir} {rate}"
            );
        }
    }

    /// A rate past the largest number is no ramp, even where every part of its gradient is one: 0
    /// to the largest over a line a hair (1.1e-4) off +X, whose length squared rounds to 1, has
    /// parts under the largest and a length that rounds past it. Over 2 mm along +X the rate is
    /// half the largest, and the range over no reach at all is the first thickness.
    #[test]
    fn a_rate_past_the_largest_number_is_no_ramp() {
        let o = v(0.0, 0.0, 0.0);
        let to = v(0.99999999395, 0.00010999999977816667, 0.0);
        let g = to * (f64::MAX / to.dot(to));
        assert!(g.x.is_finite() && g.y.is_finite());
        assert_eq!(ThicknessRamp::new(o, 0.0, to, f64::MAX), None);
        let r = ThicknessRamp::new(o, 0.0, v(2.0, 0.0, 0.0), f64::MAX).unwrap();
        let (dir, rate) = r.slope().unwrap();
        assert_eq!((dir, rate), (v(1.0, 0.0, 0.0), f64::MAX / 2.0));
        assert_eq!(r.range([0.0, 0.0]), [0.0, 0.0]);
    }

    /// 1 at x = 0 to 3 at x = 16 is 1 + x/8, as is 3 at x = 16 to 1 at x = 0, or 2 at x = 8 to 6 at
    /// x = 40. Another rate, the same rate from another thickness, and the same two thicknesses
    /// along another line are not it. 3x between 0.1 and 0.3, and between 0.2 and 0.7, agrees to
    /// rounding.
    #[test]
    fn a_ramp_is_the_same_from_whichever_places() {
        let along = |a: f64, ta: f64, b: f64, tb: f64| {
            ThicknessRamp::new(v(a, 0.0, 0.0), ta, v(b, 0.0, 0.0), tb).unwrap()
        };
        let ramp = along(0.0, 1.0, 16.0, 3.0);
        for same in [ramp, along(16.0, 3.0, 0.0, 1.0), along(8.0, 2.0, 40.0, 6.0)] {
            assert!(ramp.same_as(&same) && same.same_as(&ramp), "{same:?}");
        }
        assert!(along(0.1, 0.3, 0.3, 0.9).same_as(&along(0.2, 0.6, 0.7, 2.1)));
        let across = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(0.0, 16.0, 0.0), 3.0).unwrap();
        for other in [
            along(0.0, 1.0, 16.0, 3.000001),
            along(0.0, 1.000001, 16.0, 3.000001),
            across,
        ] {
            assert!(!ramp.same_as(&other) && !other.same_as(&ramp), "{other:?}");
        }
        // The same 1e9 along the line, where a coordinate holds 1e-7: 0.0001 more is another ramp.
        let far = 1e9;
        let ramp = along(far, 1.0, far + 16.0, 3.0);
        for same in [
            along(far + 16.0, 3.0, far, 1.0),
            along(far + 8.0, 2.0, far + 40.0, 6.0),
        ] {
            assert!(ramp.same_as(&same) && same.same_as(&ramp), "{same:?}");
        }
        let other = along(far, 1.0001, far + 16.0, 3.0001);
        assert!(!ramp.same_as(&other) && !other.same_as(&ramp));
    }

    /// The issue's ramp over the sheet on XY (normal +Z): the skin `p + t(p)·Z` is the plane
    /// through (0, 0, 1) with normal (−0.1, 0, 1); (20, 0, 3) and (20, 20, 3) lie on it
    /// ((20, 0, 2)·(−0.1, 0, 1) = 0). Half each way (c = ½): through (0, 0, 0.5), normal
    /// (−0.05, 0, 1), and (20, 0, 1.5) on it.
    #[test]
    fn the_skin_over_a_flat_sheet_is_a_plane() {
        let r = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(20.0, 0.0, 0.0), 3.0).unwrap();
        let (o, m) = r.skin_plane(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 1.0);
        assert_eq!((o, m), (v(0.0, 0.0, 1.0), v(-0.1, 0.0, 1.0)));
        for q in [v(20.0, 0.0, 3.0), v(20.0, 20.0, 3.0), v(10.0, 5.0, 2.0)] {
            assert!((q - o).dot(m).abs() < 1e-15, "{q}");
        }
        let (o, m) = r.skin_plane(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 0.5);
        assert_eq!((o, m), (v(0.0, 0.0, 0.5), v(-0.05, 0.0, 1.0)));
        assert!((v(20.0, 0.0, 1.5) - o).dot(m).abs() < 1e-15);
    }

    /// A ramp whose line is square to the sheet changes nothing on it: from z = 0 (1) to z = 10
    /// (3) the gradient (0, 0, 0.2) has no part in XY, so the skin over XY is z = 1, normal +Z.
    /// A ramp at 45° between the sheet and its normal acts on the sheet by its part in the
    /// plane alone: from the origin (1) to (10, 0, 10) (3), g = (0.1, 0, 0.1), the skin over
    /// the plane z = 0 has normal (−0.1, 0, 1) and passes through (20, 0, 3) (t = 3 there).
    #[test]
    fn only_the_ramps_part_along_the_sheet_tilts_the_skin() {
        let square = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(0.0, 0.0, 10.0), 3.0).unwrap();
        assert_eq!(
            square.skin_plane(v(4.0, 4.0, 0.0), v(0.0, 0.0, 1.0), 1.0),
            (v(4.0, 4.0, 1.0), v(0.0, 0.0, 1.0))
        );
        let slant = ThicknessRamp::new(v(0.0, 0.0, 0.0), 1.0, v(10.0, 0.0, 10.0), 3.0).unwrap();
        let (o, m) = slant.skin_plane(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 1.0);
        assert_eq!(m, v(-0.1, 0.0, 1.0));
        assert!((v(20.0, 0.0, 3.0) - o).dot(m).abs() < 1e-15);
    }

    /// The shear carries the sheet's points onto the skin plane. On XY with the ramp 3 at x = 40
    /// falling to 1.5 at x = 80 (−1.5/40 = −0.0375 per unit), (40, 0, 0) goes to z = 3,
    /// (60, 7, 0) to 3 − 20·0.0375 = 2.25 and (80, 20, 0) to 1.5, x and y as they were. On the
    /// slanted plane through (1, 2, 3) with normal (0, 0.6, 0.8) and a ramp not along it, each
    /// point `p` lands on `p + t(p)·n` and on `skin_plane`'s plane.
    #[test]
    fn the_shear_carries_a_flat_sheet_onto_its_skin() {
        let under = |m: &[[f64; 4]; 4], p: Vec3| {
            let c = |j: usize| p.x * m[0][j] + p.y * m[1][j] + p.z * m[2][j] + m[3][j];
            v(c(0), c(1), c(2))
        };
        let r = ThicknessRamp::new(v(40.0, 0.0, 0.0), 3.0, v(80.0, 0.0, 0.0), 1.5).unwrap();
        let m = r.skin_shear(v(10.0, 5.0, 0.0), v(0.0, 0.0, 1.0));
        for (p, z) in [
            (v(40.0, 0.0, 0.0), 3.0),
            (v(60.0, 7.0, 0.0), 2.25),
            (v(80.0, 20.0, 0.0), 1.5),
        ] {
            assert!((under(&m, p) - v(p.x, p.y, z)).len() < 1e-14, "{p}");
        }
        let (o, n) = (v(1.0, 2.0, 3.0), v(0.0, 0.6, 0.8));
        let r = ThicknessRamp::new(v(0.0, 0.0, 0.0), -1.0, v(10.0, 5.0, -4.0), 2.0).unwrap();
        let (m, (so, sn)) = (r.skin_shear(o, n), r.skin_plane(o, n, 1.0));
        // Two directions in the plane: X, and (0, 0.8, −0.6).
        for (a, b) in [(0.0, 0.0), (3.0, 0.0), (0.0, 5.0), (-7.0, 2.0)] {
            let p = o + v(1.0, 0.0, 0.0) * a + v(0.0, 0.8, -0.6) * b;
            let q = under(&m, p);
            assert!((q - (p + n * r.at(p))).len() < 1e-14, "{p}");
            assert!((q - so).dot(sn).abs() < 1e-14, "{p}");
        }
    }
}
