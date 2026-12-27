//! Where a sheet that was extended to another runs off it: the parts of its new free edges that lie
//! on none of the sheets it was trimmed with ([`overhangs`]). Read-only, for an application that
//! tells its user that an edge stays open there.
//!
//! An edge counts as brought to another sheet where it lies on all of that one's surface as far as
//! it goes (a plane, a cylinder, a cone, a sphere or a torus), where a stretch of it lies on that
//! sheet, or where it goes smoothly on from an edge that does: a cut by a B-spline surface that was
//! continued past its box, or one in several pieces. The other new edges, at the sides of what was
//! added, only touch the other sheet at a point.
//!
//! Each edge is parted where the free edges of the other sheets meet it or end on it, and evenly
//! between, and each part is asked at its middle. The ends of what lies on nothing are halved to.
//!
//! Not upstream. No recursion.

use std::collections::BTreeSet;

use super::api_queries::{closest_to_points, curve_closest_point, get_edges, get_faces};
use super::tool_reach::listed_uses;
use crate::curve::curve::Curve;
use crate::error::{ignored, Result, SolidError};
use crate::geom::extent1d::Extent1d;
use crate::intersect::api_intersectors::curve_crossings;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3};
use crate::surface::implicit::{AnalyticSupport, Implicit};
use crate::topology::edge;
use crate::topology::face::p2::surface as face_surface;
use crate::topology::{Brep, BrepId};

const OP: &str = "query::sheet_overhang";
/// In how many parts an edge is looked at besides where the free edges of the others meet it.
const STEPS: u32 = 16;
/// The most halvings to an end that no free edge of the others gives.
const HALVES: usize = 40;
/// Two edges go smoothly on into each other where the sine between them is below this.
const SMOOTH: f64 = 0.02;
/// The accuracy of a length.
const LENGTH: f64 = 1e-9;
/// A part of a rim shorter than this many tolerances is one place.
const LEAST: f64 = 20.0;
/// Two places nearer than this many tolerances are one.
const NEAR: f64 = 4.0;
/// How many times the tolerance asked for the edges' own may make it.
const LOOSE: f64 = 10.0;

/// A part of the free edges of an extended sheet that lies on nothing ([`overhangs`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overhang {
    /// The sheet it was brought to, by its place among the others.
    pub on: usize,
    /// Where it leaves that sheet, of two such places the lower by x, y and z; `None` where it is
    /// on it nowhere.
    pub at: Option<Point3>,
    /// How long it is.
    pub long: f64,
}

/// A free edge of a sheet, over its interval.
struct Rim {
    curve: Curve,
    over: Extent1d,
    /// How far the curve may be from the surfaces it joins.
    tol: f64,
}

/// What a point of an edge lies on: the sheets by their places, and whether the sheet as drawn.
#[derive(Clone, Default)]
struct Lies {
    on: BTreeSet<usize>,
    drawn: bool,
}

impl Lies {
    fn hangs(&self) -> bool {
        self.on.is_empty() && !self.drawn
    }
}

/// An edge that is not all as drawn: what stretches of it lie on, and its parts that lie on nothing.
struct Looked {
    ends: [End; 2],
    /// The sheets it was brought to.
    to: BTreeSet<usize>,
    runs: Vec<Run>,
}

/// An end of an edge: where, and the unit way along the edge there.
#[derive(Clone, Copy)]
struct End {
    at: Point3,
    along: Option<Vec3>,
}

/// A part of an edge that lies on nothing.
struct Run {
    ends: [Point3; 2],
    long: f64,
    /// Whether a place that is told already lies on it.
    told: bool,
}

/// Runs that hang together at their ends.
struct Group {
    /// The sheets they were all brought to.
    to: BTreeSet<usize>,
    /// The ends at which none of them goes on.
    open: Vec<Point3>,
    long: f64,
    /// Whether one of them has a place on it that is told already.
    told: bool,
}

/// The free edges of `b`: those that its faces use once.
fn rims(b: &Brep) -> Result<Vec<Rim>> {
    let faces = get_faces(b)?;
    let mut out = Vec::new();
    for e in get_edges(b)? {
        if listed_uses(b, e, &faces)? != 1 {
            continue;
        }
        let over = edge::interval(b, e)?;
        if !(over.min().is_finite() && over.max().is_finite() && over.max() > over.min()) {
            continue;
        }
        if let Some(curve) = edge::evaluation_curve(b, e)? {
            let tol = edge::tolerance(b, e)?;
            out.push(Rim { curve, over, tol });
        }
    }
    Ok(out)
}

/// The analytic surface all faces of `b` lie on, within `near`; `None` where there is no such one.
/// Faces of one kind with all their edges on it are taken to lie on it.
fn whole_surface(k: &Kernel, b: &Brep, near: f64) -> Result<Option<Implicit>> {
    let mut whole: Option<Implicit> = None;
    for f in get_faces(b)? {
        let Some(own) = face_surface(b, f)?.and_then(AnalyticSupport::of) else {
            return Ok(None);
        };
        let own = own.implicit();
        let first = *whole.get_or_insert(own);
        if core::mem::discriminant(&first) != core::mem::discriminant(&own) {
            return Ok(None);
        }
    }
    let Some(surface) = whole else {
        return Ok(None);
    };
    for e in get_edges(b)? {
        let Some(curve) = edge::evaluation_curve(b, e)? else {
            continue;
        };
        let over = edge::interval(b, e)?;
        for t in [over.min(), over.mid(), over.max()] {
            if surface.distance(curve.evaluate_point(k, t)?) > near {
                return Ok(None);
            }
        }
    }
    Ok(whole)
}

/// The sheets an edge is asked against.
struct Asked<'a> {
    k: &'a mut Kernel,
    others: &'a mut [Brep],
    drawn: &'a mut Brep,
    /// The places told already.
    told: &'a [Point3],
    tol: f64,
}

impl Asked<'_> {
    /// What each of `points` lies on.
    fn lies(&mut self, points: &[Point3]) -> Result<Vec<Lies>> {
        let mut out = vec![Lies::default(); points.len()];
        for (place, other) in self.others.iter_mut().enumerate() {
            for (lies, near) in out.iter_mut().zip(near(self.k, other, points, self.tol)?) {
                if near {
                    lies.on.extend([place]);
                }
            }
        }
        for (lies, near) in out
            .iter_mut()
            .zip(near(self.k, self.drawn, points, self.tol)?)
        {
            lies.drawn = near;
        }
        Ok(out)
    }

    /// The places on `rim` it is parted at, in order: its ends, where the free edges `others` end on
    /// it or meet it, and evenly between; the first of those that lie at one place. With them those
    /// that aren't only between.
    fn places(&self, rim: &Rim, others: &[Rim]) -> Result<(Vec<f64>, Vec<Point3>)> {
        let (k, over) = (&*self.k, &rim.over);
        let near = NEAR * self.tol;
        let mut found: Vec<(f64, Point3)> = Vec::new();
        let mut add = |t: f64| -> Result<()> {
            let p = rim.curve.evaluate_point(k, t)?;
            // Of a closed edge both ends are kept.
            if found.len() < 2 || found.iter().all(|(_, q)| q.distance(p) > near) {
                found.push((t, p));
            }
            Ok(())
        };
        add(over.min())?;
        add(over.max())?;
        for other in others {
            for t in [other.over.min(), other.over.max()] {
                let end = other.curve.evaluate_point(k, t)?;
                let Some(foot) = ignored(curve_closest_point(k, &rim.curve, end))? else {
                    continue;
                };
                let inside = foot.parameter > over.min() && foot.parameter < over.max();
                if inside && foot.closest.distance <= near {
                    add(foot.parameter)?;
                }
            }
        }
        for other in others {
            k.check_cancelled(OP)?;
            let met = curve_crossings(
                k,
                &rim.curve,
                over,
                &other.curve,
                &other.over,
                None,
                self.tol,
            );
            // One that isn't found is halved to.
            for (t, _) in ignored(met)?.unwrap_or_default() {
                if t > over.min() && t < over.max() {
                    add(t)?;
                }
            }
        }
        let mut all: Vec<f64> = found.iter().map(|(t, _)| *t).collect();
        let known = found.iter().map(|(_, p)| *p).collect();
        for i in 1..STEPS {
            let t = over.min() + (over.max() - over.min()) * f64::from(i) / f64::from(STEPS);
            let p = rim.curve.evaluate_point(k, t)?;
            if found.iter().all(|(_, q)| q.distance(p) > near) {
                all.push(t);
            }
        }
        all.sort_by(f64::total_cmp);
        Ok((all, known))
    }

    /// Where on `curve` between `off`, which doesn't hang, and `on`, which does, that changes; one of
    /// the places `known` where it is that.
    fn change(
        &mut self,
        curve: &Curve,
        known: &[Point3],
        mut off: f64,
        mut on: f64,
    ) -> Result<(f64, Point3)> {
        let mut at = curve.evaluate_point(self.k, on)?;
        for _ in 0..HALVES {
            if curve.evaluate_point(self.k, off)?.distance(at) <= 0.1 * self.tol {
                break;
            }
            let half = off.midpoint(on);
            let p = curve.evaluate_point(self.k, half)?;
            if self.lies(&[p])?.iter().all(Lies::hangs) {
                (on, at) = (half, p);
            } else {
                off = half;
            }
        }
        // The end of a sheet is found a tolerance past it.
        let near = known
            .iter()
            .filter(|p| p.distance(at) <= NEAR * self.tol)
            .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)));
        Ok((on, near.copied().unwrap_or(at)))
    }

    /// Whether a place told already lies on `curve` from one parameter of `span` to the other, `ends`.
    fn is_told(&self, curve: &Curve, span: [f64; 2], ends: [Point3; 2]) -> Result<bool> {
        let near = NEAR * self.tol;
        for at in self.told {
            if ends.iter().any(|end| end.distance(*at) <= near) {
                return Ok(true);
            }
            let foot = ignored(curve_closest_point(self.k, curve, *at))?;
            let inside = |t: f64| t >= span[0] && t <= span[1];
            if foot.is_some_and(|f| f.closest.distance <= near && inside(f.parameter)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What `rim` lies on; `None` where it is all as drawn. `whole` are the surfaces of the sheets
    /// it may be brought to, by their places.
    fn looked(
        &mut self,
        rim: &Rim,
        others: &[Rim],
        whole: &[(usize, Option<Implicit>)],
    ) -> Result<Option<Looked>> {
        let Rim { curve, over, .. } = rim;
        let even = |i: u32| {
            over.min() + (over.max() - over.min()) * (f64::from(i) + 0.5) / f64::from(STEPS)
        };
        let points = (0..STEPS)
            .map(|i| curve.evaluate_point(self.k, even(i)))
            .collect::<Result<Vec<_>>>()?;
        // Most of a trimmed sheet's edges, and asked of one sheet only.
        if near(self.k, self.drawn, &points, self.tol)?
            .iter()
            .all(|on| *on)
        {
            return Ok(None);
        }
        let (stops, known) = self.places(rim, others)?;
        let spans: Vec<[f64; 2]> = stops
            .iter()
            .zip(stops.iter().skip(1))
            .map(|(a, b)| [*a, *b])
            .collect();
        let middles = spans
            .iter()
            .map(|[a, b]| curve.evaluate_point(self.k, a.midpoint(*b)))
            .collect::<Result<Vec<_>>>()?;
        let lies = self.lies(&middles)?;
        let mut to = BTreeSet::new();
        for (place, surface) in whole {
            let on_it = surface.is_some_and(|s| middles.iter().all(|p| s.distance(*p) <= self.tol));
            if on_it || lies.iter().any(|l| l.on.contains(place)) {
                to.extend([*place]);
            }
        }
        // The spans that hang, each run of them by its first and last.
        let mut hung: Vec<[usize; 2]> = Vec::new();
        for (i, _) in lies.iter().enumerate().filter(|(_, l)| l.hangs()) {
            match hung.last_mut().filter(|[_, last]| *last + 1 == i) {
                Some([_, last]) => *last = i,
                None => hung.push([i, i]),
            }
        }
        let middle = |i: usize| spans.get(i).map(|[a, b]| a.midpoint(*b));
        let (first, last) = (over.min(), over.max());
        let mut runs = Vec::new();
        for [i, j] in hung {
            let (Some(from), Some(till)) = (middle(i), middle(j)) else {
                continue;
            };
            let (a, p) = match i.checked_sub(1).and_then(middle) {
                Some(off) => self.change(curve, &known, off, from)?,
                None => (first, curve.evaluate_point(self.k, first)?),
            };
            let (b, q) = match middle(j + 1) {
                Some(off) => self.change(curve, &known, off, till)?,
                None => (last, curve.evaluate_point(self.k, last)?),
            };
            let long = curve.length(self.k, &Extent1d::from_min_max(a, b), LENGTH)?;
            // What was cut off to the known place, or added.
            let more = |t: f64, end: Point3, inner: f64| -> Result<f64> {
                let found = curve.evaluate_point(self.k, t)?;
                let within = curve.evaluate_point(self.k, inner)?;
                Ok(end.distance(within) - found.distance(within))
            };
            let long = long + more(a, p, from)? + more(b, q, till)?;
            if long > LEAST * self.tol {
                let told = self.is_told(curve, [a, b], [p, q])?;
                runs.push(Run {
                    ends: [p, q],
                    long,
                    told,
                });
            }
        }
        let end = |t: f64, from_left: bool| -> Result<End> {
            let way = ignored(curve.evaluate(self.k, t, 1, from_left, true))?;
            Ok(End {
                at: curve.evaluate_point(self.k, t)?,
                along: way
                    .and_then(|d| d.get(1)?.length_and_unit())
                    .map(|(_, way)| way),
            })
        };
        let ends = [end(first, false)?, end(last, true)?];
        Ok(Some(Looked { ends, to, runs }))
    }
}

/// Whether each of `points` lies on a face of `b`, within `tol`.
fn near(k: &mut Kernel, b: &mut Brep, points: &[Point3], tol: f64) -> Result<Vec<bool>> {
    let faces = get_faces(b)?;
    closest_to_points(k, b, BrepId::from_index(0), &faces, points)?
        .into_iter()
        .map(|found| Ok(found?.distance <= tol))
        .collect()
}

/// Gives each edge the sheets that one it goes smoothly on from was brought to, until none is new.
fn carried_on(edges: &mut [Looked], near: f64) {
    let goes_on = |a: &Looked, b: &Looked| {
        a.ends.iter().any(|p| {
            b.ends.iter().any(|q| match (p.along, q.along) {
                (Some(u), Some(v)) => p.at.distance(q.at) <= near && u.cross(v).length() <= SMOOTH,
                _ => false,
            })
        })
    };
    // Each round carries one edge farther.
    for _ in 0..edges.len() {
        let mut more: Vec<(usize, BTreeSet<usize>)> = Vec::new();
        for (i, a) in edges.iter().enumerate() {
            let to: BTreeSet<usize> = edges
                .iter()
                .enumerate()
                .filter(|(j, b)| *j != i && !b.to.is_subset(&a.to) && goes_on(a, b))
                .flat_map(|(_, b)| b.to.iter().copied())
                .collect();
            if !to.is_empty() {
                more.push((i, to));
            }
        }
        if more.is_empty() {
            break;
        }
        for (i, to) in more {
            if let Some(edge) = edges.get_mut(i) {
                edge.to.extend(to);
            }
        }
    }
}

/// The runs of `edges` that were brought to one sheet and hang together, each group of them.
fn joined(edges: Vec<Looked>, near: f64, tol: f64) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for Looked { to, runs, .. } in edges {
        for Run {
            ends: [p, q],
            long,
            told,
        } in runs
        {
            if to.is_empty() {
                continue;
            }
            // A closed run ends nowhere.
            let open = if p.distance(q) <= near {
                Vec::new()
            } else {
                vec![p, q]
            };
            let mut whole = Group {
                to: to.clone(),
                open,
                long,
                told,
            };
            let mut apart = Vec::new();
            for group in groups {
                let meet =
                    |at: &Point3, others: &[Point3]| others.iter().any(|o| o.distance(*at) <= near);
                let common: BTreeSet<usize> = group.to.intersection(&whole.to).copied().collect();
                if common.is_empty() || !group.open.iter().any(|at| meet(at, &whole.open)) {
                    apart.push(group);
                    continue;
                }
                let (mine, its) = (whole.open.clone(), group.open.clone());
                whole.open.retain(|at| !meet(at, &its));
                whole
                    .open
                    .extend(its.into_iter().filter(|at| !meet(at, &mine)));
                whole.to = common;
                whole.long += group.long;
                whole.told |= group.told;
            }
            apart.push(whole);
            groups = apart;
        }
    }
    let low = |p: &Point3, q: &Point3| {
        let axis = |a: f64, b: f64| {
            if (a - b).abs() <= tol {
                core::cmp::Ordering::Equal
            } else {
                a.total_cmp(&b)
            }
        };
        axis(p.x, q.x).then(axis(p.y, q.y)).then(axis(p.z, q.z))
    };
    for group in &mut groups {
        if let [p, q] = group.open.as_mut_slice() {
            if low(q, p).is_lt() {
                core::mem::swap(p, q);
            }
        }
    }
    groups
}

/// The parts of the free edges of `own`, what a trim left of `drawn` after it was extended, that were
/// brought to one of `others` (what the trim left of those), and lie on none of them within `tol`, nor
/// on `drawn`. `by` are the places of those it was trimmed by, in the order in which one is named where
/// several could be. Parts that meet at a corner are one, and one with a place of `told` on it is
/// left out. The tolerance of an edge that is larger counts, up to [`LOOSE`] times `tol`. By the sheet they are named with, in the order of `by`.
///
/// # Errors
/// [`crate::error::SolidError::InvalidInput`] for a `tol` that is not finite and positive; the kernel's:
/// a sheet without faces, a point it can't measure, a stop.
pub fn overhangs(
    k: &mut Kernel,
    own: &Brep,
    drawn: &mut Brep,
    others: &mut [Brep],
    by: &[usize],
    told: &[Point3],
    tol: f64,
) -> Result<Vec<Overhang>> {
    if !(tol.is_finite() && tol > 0.0) {
        return Err(SolidError::invalid_input(
            OP,
            "a tolerance that is finite and positive",
        ));
    }
    // A cut that was fitted is off both sheets by up to its edge's own tolerance.
    let own = rims(own)?;
    let loosest = own.iter().map(|rim| rim.tol).fold(tol, f64::max);
    let tol = loosest.min(LOOSE * tol);
    let (mut free, mut whole) = (rims(drawn)?, Vec::new());
    for (place, other) in others.iter().enumerate() {
        free.extend(rims(other)?);
        if by.contains(&place) {
            whole.push((place, whole_surface(k, other, tol)?));
        }
    }
    let mut asked = Asked {
        k,
        others,
        drawn,
        told,
        tol,
    };
    let mut edges = Vec::new();
    for rim in &own {
        asked.k.check_cancelled(OP)?;
        edges.extend(asked.looked(rim, &free, &whole)?);
    }
    let near = NEAR * tol;
    carried_on(&mut edges, near);
    let mut out = Vec::new();
    for group in joined(edges, near, tol) {
        if group.told {
            continue;
        }
        let lies = asked.lies(&group.open)?;
        let mut candidates = by.iter().copied().filter(|place| group.to.contains(place));
        let first = candidates.clone().next();
        let leaves = candidates.find_map(|place| {
            let mut ends = group.open.iter().zip(&lies);
            let (at, _) = ends.find(|(_, l)| l.on.contains(&place))?;
            Some((place, *at))
        });
        match (leaves, first) {
            (Some((on, at)), _) => out.push(Overhang {
                on,
                at: Some(at),
                long: group.long,
            }),
            (None, Some(on)) => out.push(Overhang {
                on,
                at: None,
                long: group.long,
            }),
            (None, None) => {}
        }
    }
    let order = |on: usize| by.iter().position(|place| *place == on);
    out.sort_by(|a, b| {
        let of = |o: &Overhang| o.at.map_or([f64::INFINITY; 3], Point3::to_array);
        let ([ax, ay, az], [bx, by, bz]) = (of(a), of(b));
        let places = ax
            .total_cmp(&bx)
            .then(ay.total_cmp(&by))
            .then(az.total_cmp(&bz));
        order(a.on).cmp(&order(b.on)).then(places)
    });
    Ok(out)
}

#[cfg(test)]
#[path = "sheet_overhang_tests.rs"]
mod tests;
