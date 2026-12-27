//! Where a sheet that was extended to another runs off it: the parts of its new free edges that lie
//! on none of the sheets it was trimmed with ([`overhangs`]). Read-only, for an application that
//! tells its user that an edge stays open there.
//!
//! An edge counts as brought to another sheet where it lies on all of that one's surface as far as
//! it goes (a plane, a cylinder, a cone, a sphere or a torus), where a stretch of it lies on that
//! sheet, or where it goes smoothly on from an edge that does: a cut by a B-spline surface that was
//! continued past its box, or one in several pieces. The other new edges, at the sides of what was
//! added, run from the sheet as it was drawn to the other sheet and only touch that. One tangent to the
//! cut there goes smoothly on from it, or lies on the other sheet for a little: so a part that comes to
//! the sheet as drawn counts only where its edge lies on the other's surface, or on that sheet for a
//! good part of it.
//!
//! Each edge is parted where the free edges of the other sheets meet it or end on it, and evenly
//! between, and each part is asked at its middle. What lies on nothing ends at such a meeting, or
//! where none was found, at a point that is halved to.
//!
//! What it costs: the points of all edges are asked together, once of the sheet as drawn, and those of
//! the edges that aren't on it once of each other sheet. Such an edge is intersected only with the
//! free edges whose boxes come near its own.
//!
//! Not upstream. No recursion.

use std::collections::BTreeSet;

use super::api_queries::{closest_to_points, curve_closest_point, get_edges, get_faces};
use crate::curve::curve::Curve;
use crate::error::{ignored, Result, SolidError};
use crate::geom::extent1d::Extent1d;
use crate::geom::extent3d::Extent3d;
use crate::intersect::api_intersectors::curve_crossings;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3};
use crate::nurbs::b_spline_curve::p2::BoundingBoxRequest;
use crate::surface::implicit::{AnalyticSupport, Implicit};
use crate::topology::edge;
use crate::topology::edgeuse::p1::edge_is_lamina;
use crate::topology::face::p2::surface as face_surface;
use crate::topology::{Brep, BrepId};

const OP: &str = "query::sheet_overhang";
/// In how many parts an edge is looked at besides where the free edges of the others meet it.
const STEPS: u32 = 16;
/// The most rounds in which an end is come nearer to that no free edge of the others gives, each to
/// one of [`STEPS`] parts.
const ROUNDS: usize = 10;
/// An edge that lies on a sheet for this share of its interval was brought to it, and doesn't only
/// touch it.
const FIRM: f64 = 0.25;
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
    /// A box around it, where the kernel has one.
    around: Option<Extent3d>,
}

impl Rim {
    /// The point in the middle of each of [`STEPS`] even parts.
    fn even(&self, k: &Kernel) -> Result<Vec<Point3>> {
        let (from, wide) = (self.over.min(), self.over.max() - self.over.min());
        (0..STEPS)
            .map(|i| {
                let t = from + wide * (f64::from(i) + 0.5) / f64::from(STEPS);
                self.curve.evaluate_point(k, t)
            })
            .collect()
    }

    /// Whether `other` may come within `reach` of it, by their boxes.
    fn may_meet(&self, other: &Self, reach: f64) -> bool {
        match (&self.around, &other.around) {
            (Some(a), Some(b)) => a.min_distance(b) <= reach,
            _ => true,
        }
    }
}

/// A place at which an edge is parted.
#[derive(Clone, Copy)]
struct Stop {
    t: f64,
    /// Where it is, of an end of the edge or a place where a free edge of the others meets it; `None`
    /// of one that is only between.
    known: Option<Point3>,
}

/// An edge parted at its stops, with the middle of each part.
struct Parted<'a> {
    rim: &'a Rim,
    stops: Vec<Stop>,
    middles: Vec<Point3>,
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
    /// Whether it lies on the surface of one of them, or on the sheet for [`FIRM`] of it.
    firm: bool,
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

/// The free edges of `b`: those on the boundary of one face, which uses them once from either side.
fn rims(k: &Kernel, b: &Brep) -> Result<Vec<Rim>> {
    let asked = BoundingBoxRequest {
        normal: true,
        ..BoundingBoxRequest::default()
    };
    let mut out = Vec::new();
    for e in get_edges(b)? {
        if !edge_is_lamina(b, e)? {
            continue;
        }
        let over = edge::interval(b, e)?;
        if !(over.min().is_finite() && over.max().is_finite() && over.max() > over.min()) {
            continue;
        }
        if let Some(curve) = edge::evaluation_curve(b, e)? {
            let tol = edge::tolerance(b, e)?;
            let boxes = ignored(curve.calculate_bounding_box(k, &over, asked, true))?;
            let around = boxes.and_then(|b| b.normal);
            out.push(Rim {
                curve,
                over,
                tol,
                around,
            });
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
    /// What each of `points` lies on, `within` that distance.
    fn lies(&mut self, points: &[Point3], within: f64) -> Result<Vec<Lies>> {
        let mut out = vec![Lies::default(); points.len()];
        if points.is_empty() {
            return Ok(out);
        }
        for (place, other) in self.others.iter_mut().enumerate() {
            for (lies, near) in out.iter_mut().zip(near(self.k, other, points, within)?) {
                if near {
                    lies.on.extend([place]);
                }
            }
        }
        for (lies, near) in out
            .iter_mut()
            .zip(near(self.k, self.drawn, points, within)?)
        {
            lies.drawn = near;
        }
        Ok(out)
    }

    /// Each of `groups` with what its open ends lie on, `within` that distance.
    fn with_ends(&mut self, groups: Vec<Group>, within: f64) -> Result<Vec<(Group, Vec<Lies>)>> {
        let open: Vec<Point3> = groups.iter().flat_map(|g| g.open.iter().copied()).collect();
        let mut lies = self.lies(&open, within)?.into_iter();
        let with = |group: Group| {
            let its = lies.by_ref().take(group.open.len()).collect();
            (group, its)
        };
        Ok(groups.into_iter().map(with).collect())
    }

    /// `rim` parted at its ends, where the free edges `others` end on it or meet it, and evenly
    /// between; at the first of those that lie at one place.
    fn parted<'r>(&self, rim: &'r Rim, others: &[Rim]) -> Result<Parted<'r>> {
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
        let others: Vec<&Rim> = others.iter().filter(|o| rim.may_meet(o, near)).collect();
        for other in &others {
            for t in [other.over.min(), other.over.max()] {
                let end = other.curve.evaluate_point(k, t)?;
                if rim.around.is_some_and(|b| !b.may_reach_point(end, near)) {
                    continue;
                }
                let Some(foot) = ignored(curve_closest_point(k, &rim.curve, end))? else {
                    continue;
                };
                let inside = foot.parameter > over.min() && foot.parameter < over.max();
                if inside && foot.closest.distance <= near {
                    add(foot.parameter)?;
                }
            }
        }
        for other in &others {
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
            // One that isn't found is come nearer to.
            for (t, _) in ignored(met)?.unwrap_or_default() {
                if t > over.min() && t < over.max() {
                    add(t)?;
                }
            }
        }
        let known = |(t, p): &(f64, Point3)| Stop {
            t: *t,
            known: Some(*p),
        };
        let mut stops: Vec<Stop> = found.iter().map(known).collect();
        for i in 1..STEPS {
            let t = over.min() + (over.max() - over.min()) * f64::from(i) / f64::from(STEPS);
            let p = rim.curve.evaluate_point(k, t)?;
            if found.iter().all(|(_, q)| q.distance(p) > near) {
                stops.push(Stop { t, known: None });
            }
        }
        stops.sort_by(|a, b| a.t.total_cmp(&b.t));
        let middles = stops
            .iter()
            .zip(stops.iter().skip(1))
            .map(|(a, b)| rim.curve.evaluate_point(k, a.t.midpoint(b.t)))
            .collect::<Result<_>>()?;
        Ok(Parted {
            rim,
            stops,
            middles,
        })
    }

    /// Where on the edge of `parted` between `off`, which doesn't hang, and `on`, which does, that
    /// changes: at `stop` between them where a free edge meets it there, else at the last point found
    /// that doesn't hang, or a known stop that is that.
    fn change(
        &mut self,
        parted: &Parted<'_>,
        stop: Stop,
        mut off: f64,
        mut on: f64,
    ) -> Result<(f64, Point3)> {
        if let Some(p) = stop.known {
            return Ok((stop.t, p));
        }
        let curve = &parted.rim.curve;
        let mut at = curve.evaluate_point(self.k, off)?;
        for _ in 0..ROUNDS {
            if curve.evaluate_point(self.k, on)?.distance(at) <= 0.1 * self.tol {
                break;
            }
            let ts: Vec<f64> = (1..STEPS)
                .map(|i| off + (on - off) * f64::from(i) / f64::from(STEPS))
                .collect();
            let points = ts
                .iter()
                .map(|t| curve.evaluate_point(self.k, *t))
                .collect::<Result<Vec<_>>>()?;
            for ((t, p), lies) in ts.iter().zip(&points).zip(self.lies(&points, self.tol)?) {
                if lies.hangs() {
                    on = *t;
                    break;
                }
                (off, at) = (*t, *p);
            }
        }
        // The end of a sheet is found a tolerance past it.
        let near = parted
            .stops
            .iter()
            .filter_map(|s| s.known)
            .filter(|p| p.distance(at) <= NEAR * self.tol)
            .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)));
        Ok((off, near.unwrap_or(at)))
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

    /// What the edge of `parted` was brought to and what of it hangs, where its parts lie on `lies`.
    /// `whole` are the surfaces of the sheets it may be brought to, by their places.
    fn looked(
        &mut self,
        parted: &Parted<'_>,
        lies: &[Lies],
        whole: &[(usize, Option<Implicit>)],
    ) -> Result<Looked> {
        let Rim { curve, over, .. } = parted.rim;
        let spans: Vec<[Stop; 2]> = parted
            .stops
            .iter()
            .zip(parted.stops.iter().skip(1))
            .map(|(a, b)| [*a, *b])
            .collect();
        let (mut to, mut firm) = (BTreeSet::new(), false);
        for (place, surface) in whole {
            let on_it = surface.is_some_and(|s| {
                let mut points = parted.middles.iter();
                points.all(|p| s.distance(*p) <= self.tol)
            });
            let on_sheet: f64 = spans
                .iter()
                .zip(lies)
                .filter(|(_, l)| l.on.contains(place))
                .map(|([a, b], _)| b.t - a.t)
                .sum();
            if on_it || on_sheet > 0.0 {
                to.extend([*place]);
            }
            firm |= on_it || on_sheet >= FIRM * (over.max() - over.min());
        }
        // The spans that hang, each run of them by its first and last.
        let mut hung: Vec<[usize; 2]> = Vec::new();
        for (i, _) in lies.iter().enumerate().filter(|(_, l)| l.hangs()) {
            match hung.last_mut().filter(|[_, last]| *last + 1 == i) {
                Some([_, last]) => *last = i,
                None => hung.push([i, i]),
            }
        }
        let middle = |i: usize| spans.get(i).map(|[a, b]| a.t.midpoint(b.t));
        let (first, last) = (over.min(), over.max());
        let mut runs = Vec::new();
        // Beside a part as drawn that lies on nothing either, the edge was open already and only goes on.
        let open_as_drawn = |i: Option<usize>| {
            let beside = i.and_then(|i| lies.get(i));
            beside.is_some_and(|l| l.drawn && l.on.is_empty())
        };
        for [i, j] in hung {
            if open_as_drawn(i.checked_sub(1)) || open_as_drawn(Some(j + 1)) {
                continue;
            }
            let (Some(from), Some(till)) = (middle(i), middle(j)) else {
                continue;
            };
            let before = i.checked_sub(1).and_then(middle).zip(spans.get(i));
            let (a, p) = match before {
                Some((off, [stop, _])) => self.change(parted, *stop, off, from)?,
                None => (first, curve.evaluate_point(self.k, first)?),
            };
            let (b, q) = match middle(j + 1).zip(spans.get(j)) {
                Some((off, [_, stop])) => self.change(parted, *stop, off, till)?,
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
        Ok(Looked {
            ends,
            to,
            firm,
            runs,
        })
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
    // The ends are compared once, not again in each round.
    let beside: Vec<Vec<usize>> = edges
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let all = edges.iter().enumerate();
            all.filter(|(j, b)| *j != i && goes_on(a, b))
                .map(|(j, _)| j)
                .collect()
        })
        .collect();
    let mut left: Vec<usize> = (0..edges.len()).collect();
    while let Some(from) = left.pop() {
        let Some(to) = edges.get(from).map(|e| e.to.clone()) else {
            continue;
        };
        for next in beside.get(from).into_iter().flatten() {
            if let Some(edge) = edges.get_mut(*next).filter(|e| !to.is_subset(&e.to)) {
                edge.to.extend(to.iter().copied());
                left.push(*next);
            }
        }
    }
}

/// Each run of `edges` that were brought to a sheet, for itself, and whether its edge is
/// [`Looked::firm`].
fn alone(edges: Vec<Looked>, near: f64) -> Vec<(bool, Group)> {
    let mut out = Vec::new();
    for edge in edges.into_iter().filter(|e| !e.to.is_empty()) {
        for run in edge.runs {
            let [p, q] = run.ends;
            // A closed run ends nowhere.
            let open = if p.distance(q) <= near {
                Vec::new()
            } else {
                vec![p, q]
            };
            let group = Group {
                to: edge.to.clone(),
                open,
                long: run.long,
                told: run.told,
            };
            out.push((edge.firm, group));
        }
    }
    out
}

/// Those of `runs` that were brought to one sheet and hang together, each group of them as one.
fn joined(runs: Vec<Group>, near: f64, tol: f64) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for mut whole in runs {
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
/// left out, as is one that comes to the sheet as drawn along edges that only touch the other, the side
/// of what was added, and one that only lengthens a part of its edge that was open as drawn. The
/// tolerance of an edge that is larger counts, up to [`LOOSE`] times `tol`. By the sheet they are named
/// with, in the order of `by`.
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
    if by.is_empty() {
        return Ok(Vec::new());
    }
    // A cut that was fitted is off both sheets by up to its edge's own tolerance.
    let mut own = rims(k, own)?;
    let loosest = own.iter().map(|rim| rim.tol).fold(tol, f64::max);
    let tol = loosest.min(LOOSE * tol);
    // Most edges of a trimmed sheet are as drawn, and nothing more is asked of those.
    let mut points = Vec::new();
    for rim in &own {
        points.extend(rim.even(k)?);
    }
    if points.is_empty() {
        return Ok(Vec::new());
    }
    let mut on_drawn = near(k, drawn, &points, tol)?.into_iter();
    // Each edge takes all of its points, also those past the first that is off.
    own.retain(|_| {
        let its = on_drawn.by_ref().take(STEPS as usize);
        its.filter(|on| !on).count() > 0
    });
    if own.is_empty() {
        return Ok(Vec::new());
    }
    let (mut free, mut whole) = (rims(k, drawn)?, Vec::new());
    for (place, other) in others.iter().enumerate() {
        free.extend(rims(k, other)?);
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
    let mut parted = Vec::new();
    for rim in &own {
        asked.k.check_cancelled(OP)?;
        parted.push(asked.parted(rim, &free)?);
    }
    let middles: Vec<Point3> = parted
        .iter()
        .flat_map(|p| p.middles.iter().copied())
        .collect();
    let mut lies = asked.lies(&middles, tol)?.into_iter();
    let mut edges = Vec::new();
    for edge in &parted {
        asked.k.check_cancelled(OP)?;
        let its: Vec<Lies> = lies.by_ref().take(edge.middles.len()).collect();
        edges.push(asked.looked(edge, &its, &whole)?);
    }
    let near = NEAR * tol;
    carried_on(&mut edges, near);
    let (firm, sides): (Vec<_>, Vec<_>) = alone(edges, near).into_iter().partition(|r| r.0);
    // Those that only touch the other sheet, less the sides of what was added.
    let sides = joined(sides.into_iter().map(|r| r.1).collect(), near, tol);
    let mut runs: Vec<Group> = firm.into_iter().map(|r| r.1).collect();
    for (run, lies) in asked.with_ends(sides, near)? {
        if !lies.iter().any(|l| l.drawn) {
            runs.push(run);
        }
    }
    let mut groups = joined(runs, near, tol);
    groups.retain(|group| !group.told);
    let mut out = Vec::new();
    // A place where a free edge ends beside the edge is up to `near` from the sheet.
    for (group, lies) in asked.with_ends(groups, near)? {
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
        // To the tolerance, so that places on a line across an axis go along it.
        let of = |o: &Overhang| {
            o.at.map_or([f64::INFINITY; 3], Point3::to_array)
                .map(|x| (x / tol).round())
        };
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
