//! The curves the sheets of a list share, taken apart into the [`Stretch`]es
//! [`super::sheet_contacts::settle`] decides on, and what its decision asks of each sheet: how far
//! each side is continued ([`Taken::lengths`]), and what stays open ([`Taken::left`]). What the
//! curves part each sheet into is [`super::sheet_cells`]'s.
//!
//! Each sheet is laid out flat: every surface of it is a [`Chart`], a map of the surface in
//! lengths along it, so that a plane is itself and a cylinder is unrolled. A side is the polyline
//! of its edge in the chart, the shared curves are polylines in the charts of both sheets, and all
//! that is asked is where lines cross. Nothing is asked at places chosen beforehand: a curve is
//! split where it crosses a side, a side's limit or another sheet's curve, however narrow what
//! lies between is, and each part is then on one side of all of them. A straight side and a straight
//! curve are exact; a curved one is as good as its polyline.
//!
//! A sheet goes on past a side in a strip between the two next sides, each carried on straight in
//! the chart (on a surface: along its geodesic, near enough to tell which side of it a curve is).
//! So a place outside the outline is reached by continuing the sides round the nearest place of it
//! that the place lies beyond, and no other ([`Chart::beyond`]).

use std::collections::{BTreeMap, BTreeSet};

use super::planar_disjoint::{cross2, dot2, point_in_polygon_2d, sub2, PolyClass};
use super::sheet_cells::{cells, cells_at, near, Away, Beside};
use super::sheet_contacts::{Cells, Contacts, Standing, Stretch};
use crate::error::Result;

/// A place in a chart, in lengths along the surface.
pub type Place = [f64; 2];

/// How far a sheet is ever continued, in its own size: as far as a mutual trim of two continues one.
pub const FARTHEST: f64 = 50.0;
/// The cosine of half a right angle: a side that turns less than that from the curve it is to come
/// to heads to it; one at exactly that angle does not.
const ACROSS: f64 = std::f64::consts::FRAC_1_SQRT_2 + 1e-6;
/// Halvings that place a side's limit on a curve.
const HALVINGS: usize = 60;
/// How much farther than it has to a sheet is continued where cuts take the rest away: of the
/// length, and of its size.
const ROOM: [f64; 2] = [0.05, 0.01];
/// How much of a side's limit is all of it: a curve is split at the limit, near enough.
const SPENT: f64 = 1.0 - 1e-6;
/// How near in space, in the size of the smaller of its two sheets, the ends of two pieces of a
/// shared curve are one place: well over what a curve is found to.
pub(super) const MEETS: f64 = 1e-4;
/// The side no sheet is continued at: what lies beyond it is out of reach.
const NEVER: usize = usize::MAX;

/// An edge of a face, laid out in the face's chart.
#[derive(Debug, Clone)]
pub struct Side {
    /// The edge: one number for it in every chart of the sheet that has it.
    pub edge: usize,
    /// Its polyline, the way the outline runs, with the face on its left.
    pub line: Vec<Place>,
    /// How far along the edge each corner of the polyline is, in its length: from 0 to 1, or back.
    /// The same place of the edge has the same measure in every chart.
    pub at: Vec<f64>,
    /// Whether the sheet can be continued past it: no other face shares it.
    pub free: bool,
    /// How far its surface runs on past it.
    pub limit: f64,
}

/// One surface of a sheet, laid out flat.
#[derive(Debug, Clone, Default)]
pub struct Chart {
    /// The outline, in order: each side starts where the one before it ends.
    pub outline: Vec<Side>,
    /// The holes, each its edges in order, with the face on their left. Nothing is continued into
    /// one; another surface may go on from its edge.
    pub holes: Vec<Vec<Side>>,
    /// The lowest and the highest place its surface has, along each of its two directions; none
    /// where it goes on without end.
    pub whole: Option<[Place; 2]>,
}

/// A sheet of the list, laid out.
#[derive(Debug, Clone, Default)]
pub struct Laid {
    /// Its surfaces.
    pub charts: Vec<Chart>,
    /// The points to keep: each the chart it is in, and its place there.
    pub keep: Vec<(usize, Place)>,
    /// Whether all of it is on one surface: that cuts others as a whole, past the sheet's edges.
    pub one: bool,
    /// Its size.
    pub size: f64,
    /// The length under which two of its places are one.
    pub near: f64,
}

/// A curve that a surface of one sheet and a surface of another share, as far as both go.
#[derive(Debug, Clone)]
pub struct Shared {
    /// The two sheets, by their places in the list.
    pub sheets: [usize; 2],
    /// The chart of each.
    pub charts: [usize; 2],
    /// Which curve of the two sheets it is part of, where it runs on over several surfaces of one.
    pub chain: usize,
    /// Its polyline, in the charts of both.
    pub line: Vec<[Place; 2]>,
    /// How far the polyline may lie from the curve it stands for: 0 where it is that curve.
    pub within: f64,
    /// Whether the two may go farther to each other than they are long: their surfaces are 45
    /// degrees or more apart here, and the two do not touch as they are.
    pub wide: bool,
    /// Whether it runs straight on past its start and past its end, as a cut along it does.
    pub past: [bool; 2],
}

/// How far beyond sides of a sheet something lies, by edge.
type Past = BTreeMap<usize, f64>;
/// How far sheets are continued, by sheet and edge.
type Far = BTreeMap<(usize, usize), f64>;

/// A stretch's own measures, beside what [`Stretch`] says of it.
#[derive(Debug, Clone)]
struct Measured {
    /// The curve it is on, by its place in the list of them, and its two ends on that curve.
    shared: usize,
    span: [f64; 2],
    /// Its place nearest to the two sheets on that curve, and how far beyond their sides it is.
    nearest: (f64, f64),
    /// For each of the two sheets, how far beyond its sides the stretch goes.
    past: [Past; 2],
    /// What is at its two ends.
    ends: [End; 2],
    /// Where it runs in the chart of each of the two sheets.
    lines: [Run; 2],
}

/// A stretch in a chart of a sheet: the chart, and the corners of its polyline there.
#[derive(Debug, Clone, Default)]
struct Run {
    chart: usize,
    on: Vec<Place>,
}

/// What is at an end of a stretch.
#[derive(Debug, Clone, Default)]
struct End {
    /// The stretch its curve goes on with, and at which end of that.
    next: Option<(usize, usize)>,
    /// For each of the two sheets, the other sheets whose curves on it pass here, but for those that
    /// run along the stretch itself.
    through: [BTreeSet<usize>; 2],
    /// For each of the two sheets, its sides past which its surface runs on no farther than here.
    spent: [BTreeSet<usize>; 2],
}

impl Measured {
    /// Half way along it.
    fn middle(&self) -> OnCurve {
        (self.shared, 0.5 * (self.span[0] + self.span[1]))
    }

    /// Its place nearest to the two sheets; half way along it where all of it is as near, so that it
    /// does not depend on which way the curve runs.
    fn near_place(&self) -> OnCurve {
        let (at, by) = self.nearest;
        let past = self.past.iter().flat_map(BTreeMap::values);
        let farthest = past.fold(0.0_f64, |most, by| most.max(*by));
        if farthest <= by + 1e-9 * (1.0 + by) {
            self.middle()
        } else {
            (self.shared, at)
        }
    }
}

/// The stretches of a list, and where each lies.
#[derive(Debug, Clone, Default)]
pub struct Taken {
    /// What [`super::sheet_contacts::settle`] takes.
    pub stretches: Vec<Stretch>,
    /// What each sheet is parted into, which it takes too.
    pub cells: Vec<Cells>,
    measured: Vec<Measured>,
    /// By sheet and edge, how far the sheet runs back from that side.
    behind: Far,
    /// By sheet, how near two places are one.
    near: Vec<f64>,
}

/// A place on a shared curve: the curve's place in the list, and the part of the polyline (whole
/// part) with the fraction of it.
pub type OnCurve = (usize, f64);

/// A shared curve's polylines, in the charts of its two sheets.
type Lines = [Vec<Place>; 2];

/// Something a decision leaves for the user to know.
#[derive(Debug, Clone, PartialEq)]
pub enum Left {
    /// The first sheet is cut along the second's surface here, and the second does not come to it:
    /// between places where the border is closed, or nowhere along it.
    Open([usize; 2], OnCurve),
    /// The two would meet here, within the length of both, and are left as they are: also where only
    /// a part of one that is trimmed away would come to the other ([`Contacts::passed`]).
    Apart([usize; 2], OnCurve),
    /// The sheet ends here past its side (the edge), whose surface runs on no farther, short of the
    /// end of what it meets.
    Ends([usize; 2], OnCurve),
}

pub(super) fn dist(a: Place, b: Place) -> f64 {
    let d = sub2(a, b);
    dot2(d, d).sqrt()
}

pub(super) fn between(a: Place, b: Place, t: f64) -> Place {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

/// The parts of a polyline.
pub(super) fn parts(line: &[Place]) -> impl Iterator<Item = (Place, Place)> + '_ {
    line.iter().copied().zip(line.iter().copied().skip(1))
}

/// How far a place is from a polyline.
fn off(line: &[Place], p: Place) -> f64 {
    let near = parts(line).map(|(a, b)| {
        let d = sub2(b, a);
        let t = dot2(sub2(p, a), d) / dot2(d, d).max(f64::MIN_POSITIVE);
        dist(p, between(a, b, t.clamp(0.0, 1.0)))
    });
    near.fold(f64::INFINITY, f64::min)
}

/// The length of a polyline.
pub(super) fn length(line: &[Place]) -> f64 {
    parts(line).map(|(a, b)| dist(a, b)).sum()
}

/// The place `t` along a polyline: its whole part names the part of the line.
fn at(line: &[Place], t: f64) -> Place {
    let last = line.len().saturating_sub(2);
    let i = (t.max(0.0).floor() as usize).min(last);
    match (line.get(i), line.get(i + 1)) {
        (Some(a), Some(b)) => between(*a, *b, t - i as f64),
        (Some(a), None) => *a,
        _ => [0.0; 2],
    }
}

/// The direction of a polyline at `t`.
fn along(line: &[Place], t: f64) -> Place {
    let last = line.len().saturating_sub(2);
    let i = (t.max(0.0).floor() as usize).min(last);
    match (line.get(i), line.get(i + 1)) {
        (Some(a), Some(b)) => unit(sub2(*b, *a)),
        _ => [0.0; 2],
    }
}

pub(super) fn unit(d: Place) -> Place {
    let l = dot2(d, d).sqrt();
    if l > 0.0 {
        [d[0] / l, d[1] / l]
    } else {
        [0.0; 2]
    }
}

/// Where two segments, `b` carried on without end past the ends `ends` says, cross: the fraction
/// of `a`. Parallel ones do not.
pub(super) fn crossing(a: (Place, Place), b: (Place, Place), ends: [bool; 2]) -> Option<f64> {
    let (u, v) = (sub2(a.1, a.0), sub2(b.1, b.0));
    let turn = cross2(u, v);
    if turn.abs() <= 1e-12 * dot2(u, u).sqrt() * dot2(v, v).sqrt() {
        return None;
    }
    let off = sub2(b.0, a.0);
    let (t, s) = (cross2(off, v) / turn, cross2(off, u) / turn);
    let on = (0.0..=1.0).contains(&t) && (ends[0] || s >= 0.0) && (ends[1] || s <= 1.0);
    on.then_some(t)
}

/// Of a side carried on straight past both its ends, the place nearest to a point.
pub(super) struct Foot {
    /// How far the point lies outside the side; negative on the face's side of it.
    pub(super) out: f64,
    /// The side's direction there.
    along: Place,
    /// The place itself.
    at: Place,
}

impl Side {
    /// The farthest a sheet of size `size` is continued past it.
    pub(super) fn most(&self, size: f64) -> f64 {
        self.limit.min(FARTHEST * size)
    }

    /// Whether its polyline runs the way its edge is measured.
    pub(super) fn forward(&self) -> bool {
        self.at.first() <= self.at.last()
    }

    /// Whether it comes back to its start: it is the whole outline, and has no ends to carry on.
    fn is_ring(&self) -> bool {
        match (self.line.first(), self.line.last()) {
            (Some(a), Some(b)) => dist(*a, *b) <= 1e-9 * length(&self.line),
            _ => false,
        }
    }

    /// Its parts, each with the ends at which it is carried on.
    pub(super) fn carried(&self) -> impl Iterator<Item = ((Place, Place), [bool; 2])> + '_ {
        let (ring, last) = (self.is_ring(), self.line.len().saturating_sub(2));
        parts(&self.line)
            .enumerate()
            .map(move |(i, p)| (p, [i == 0 && !ring, i == last && !ring]))
    }

    pub(super) fn foot(&self, p: Place) -> Foot {
        let mut best = (f64::INFINITY, 0.0);
        let mut found = Foot {
            out: f64::INFINITY,
            along: [0.0; 2],
            at: p,
        };
        for ((a, b), ends) in self.carried() {
            let d = unit(sub2(b, a));
            let s = dot2(sub2(p, a), d);
            let s = if ends[0] { s } else { s.max(0.0) };
            let s = if ends[1] { s } else { s.min(dist(a, b)) };
            let at = [a[0] + s * d[0], a[1] + s * d[1]];
            let off = sub2(p, at);
            let (away, side) = (dot2(off, off).sqrt(), cross2(off, d));
            // At a corner of the polyline both parts are as near: the one it lies more beside says
            // which side of the line it is on.
            let nearer = away < best.0 * (1.0 - 1e-12) - f64::MIN_POSITIVE;
            if nearer || away <= best.0 * (1.0 + 1e-12) && side.abs() > best.1 {
                best = (away, side.abs());
                found = Foot {
                    out: away.copysign(side),
                    along: d,
                    at,
                };
            }
        }
        found
    }

    /// How far a point is from the side itself, not carried on.
    fn apart(&self, p: Place) -> f64 {
        off(&self.line, p)
    }
}

/// The corners of these sides, one after the other.
fn corners(sides: &[Side]) -> Vec<Place> {
    sides.iter().flat_map(|s| s.line.iter().copied()).collect()
}

impl Chart {
    fn rings(&self) -> Vec<Vec<Place>> {
        let holes = self.holes.iter().map(|h| corners(h));
        std::iter::once(corners(&self.outline))
            .chain(holes)
            .collect()
    }

    /// The sides of the outline, then those of the holes.
    pub(super) fn sides(&self) -> impl Iterator<Item = &Side> {
        self.outline.iter().chain(self.holes.iter().flatten())
    }

    /// Whether the sheet goes over to another of its surfaces before the place `p`: past a side of
    /// the outline, or in a hole, that is one of the edges `joined`.
    fn left_for_another(&self, p: Place, joined: &BTreeSet<usize>, near: f64) -> bool {
        if self.beyond(p, near).is_some() {
            return false;
        }
        let inside =
            |h: &&Vec<Side>| point_in_polygon_2d(&[corners(h)], p, near) == PolyClass::Inside;
        if let Some(hole) = self.holes.iter().find(inside) {
            let nearest = hole.iter().min_by(|a, b| a.apart(p).total_cmp(&b.apart(p)));
            return nearest.is_some_and(|s| joined.contains(&s.edge));
        }
        let mut folds = self.outline.iter().filter(|f| joined.contains(&f.edge));
        folds.any(|f| f.foot(p).out > near)
    }

    /// Whether a place lies within the outline, away from every side of it; in a hole too: a curve
    /// that ends there does not go through the sheet either.
    fn holds(&self, p: Place, near: f64) -> bool {
        let clear = |s: &Side| s.apart(p) > near;
        point_in_polygon_2d(&[corners(&self.outline)], p, near) == PolyClass::Inside
            && self.outline.iter().all(clear)
    }

    /// How far the sheet's own surface runs back from the side `side`: what it may be continued by.
    pub(super) fn behind(&self, side: &Side) -> f64 {
        let all = || self.outline.iter().flat_map(|s| s.line.iter());
        if side.is_ring() {
            // All round, it runs back as far as it is wide.
            let across = side.line.iter().map(|p| all().map(move |q| dist(*p, *q)));
            return across.map(|d| d.fold(0.0, f64::max)).fold(0.0, f64::max);
        }
        all().map(|p| -side.foot(*p).out).fold(0.0, f64::max)
    }

    /// How far the side `i` can be continued before the sides next to it, each carried on straight
    /// where the sheet is continued past it by its own of `lengths` (by edge), come together and
    /// leave nothing of it; without end where they don't.
    fn narrows(&self, i: usize, lengths: &dyn Fn(usize) -> f64) -> f64 {
        let n = self.outline.len();
        let next = |by: usize| self.outline.get((i + by).checked_rem(n)?);
        let (Some(side), Some(before), Some(after)) = (next(0), next(n.saturating_sub(1)), next(1))
        else {
            return f64::INFINITY;
        };
        let (Some(a), Some(b)) = (side.line.first(), side.line.last()) else {
            return f64::INFINITY;
        };
        if side.is_ring() || n < 3 {
            return f64::INFINITY;
        }
        let d = unit(sub2(*b, *a));
        let out = |d: Place| [d[1], -d[0]];
        // Where along the side's line, `x` farther out, the side `of` meets it, from `corner`.
        let meets = |of: &Side, at_end: bool, corner: Place, x: f64| {
            let t = if at_end { of.line.len() as f64 } else { 0.0 };
            let (e, w) = (along(&of.line, t), lengths(of.edge));
            let turn = cross2(d, e);
            let from = dot2(sub2(corner, *a), d);
            if turn.abs() <= 1e-9 {
                return from;
            }
            let (o, q) = (out(d), out(e));
            let off = [w * q[0] - x * o[0], w * q[1] - x * o[1]];
            from + cross2(off, e) / turn
        };
        let wide = |x: f64| meets(after, false, *b, x) - meets(before, true, *a, x);
        let (here, less) = (wide(0.0), wide(0.0) - wide(1.0));
        if less > 1e-12 * here.abs() {
            here / less
        } else {
            f64::INFINITY
        }
    }

    /// Whether the outline turns back into the face where the side `i` starts.
    fn turns_back_before(&self, i: usize) -> bool {
        let n = self.outline.len();
        let before = self
            .outline
            .get(if i == 0 { n.saturating_sub(1) } else { i - 1 });
        let (Some(a), Some(b)) = (before, self.outline.get(i)) else {
            return false;
        };
        let end = along(&a.line, a.line.len() as f64);
        cross2(end, along(&b.line, 0.0)) < -1e-9
    }

    /// The sides the sheet must be continued at to reach `p`, by their places in the outline: none
    /// where it is on the sheet, `None` where no continuing reaches it (a hole, or past a side
    /// that another face shares).
    pub(super) fn beyond(&self, p: Place, near: f64) -> Option<Vec<usize>> {
        if point_in_polygon_2d(&self.rings(), p, near) != PolyClass::Outside {
            return Some(Vec::new());
        }
        let n = self.outline.len();
        let past = |i: usize| self.outline.get(i).is_some_and(|s| s.foot(p).out > near);
        let first = (0..n).min_by(|a, b| {
            let d = |i: usize| self.outline.get(i).map_or(f64::INFINITY, |s| s.apart(p));
            d(*a).total_cmp(&d(*b))
        })?;
        let mut sides = BTreeSet::new();
        if past(first) {
            sides.insert(first);
        }
        // Round the outline both ways from there, as far as each next side is one it lies beyond.
        // At a corner that turns back into the face either of the two sides gets there alone.
        let others = n.saturating_sub(1);
        let onward = (0..n).cycle().skip(first + 1).take(others);
        sides.extend(onward.take_while(|i| past(*i) && !self.turns_back_before(*i)));
        let back = (0..n).rev().cycle().skip(n - first).take(others);
        let mut after = first;
        for i in back {
            if !past(i) || self.turns_back_before(after) {
                break;
            }
            sides.insert(i);
            after = i;
        }
        let free = |i: &usize| self.outline.get(*i).is_some_and(|s| s.free);
        (!sides.is_empty() && sides.iter().all(free)).then(|| sides.into_iter().collect())
    }
}

/// How a sheet is laid out, with what is asked of it again and again.
struct Read<'a> {
    laid: &'a Laid,
    /// For each chart, how far the sheet runs back from each side of the outline.
    behind: Vec<Vec<f64>>,
    /// The curves that end within the sheet, each by the sheet it is shared with and its chain.
    stops: BTreeSet<(usize, usize)>,
    /// The cells beside each curve.
    beside: Beside,
}

/// An end of a piece of a shared curve, on one of its sheets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CurveEnd {
    /// Whether another piece of its chain goes on there, or its own other end.
    pub joined: bool,
    /// Whether one does so from this very place of the chart, and not back along the piece itself.
    pub leaves: bool,
}

/// By shared curve, its start and its end on the sheet `sheet`.
fn curve_ends(sheet: usize, laid: &[Laid], shared: &[Shared]) -> Vec<[CurveEnd; 2]> {
    let near = laid.get(sheet).map_or(0.0, |x| x.near);
    let end = |i: usize, s: &Shared, which: usize, n: usize| {
        let mut end = CurveEnd::default();
        for (j, z) in shared.iter().enumerate() {
            if z.sheets != s.sheets || z.chain != s.chain {
                continue;
            }
            for m in (0..2).filter(|m| i != j || *m != n) {
                let (one, two) = ((s, s.end(n)), (z, z.end(m)));
                end.joined |= goes_on(laid, one, two);
                end.leaves |= apart_on(which, one, two).is_some_and(|d| d <= near)
                    && dot2(s.way(which, n), z.way(which, m)) < 1.0 - 1e-6;
            }
        }
        end
    };
    let of = |(i, s): (usize, &Shared)| match s.which(sheet) {
        Some(which) => [0, 1].map(|n| end(i, s, which, n)),
        None => [CurveEnd::default(); 2],
    };
    shared.iter().enumerate().map(of).collect()
}

/// The chains of `shared` that end within the sheet `sheet` as drawn: the surface they are shared
/// with ends there, so they do not go through it. An end where another piece of its chain goes on
/// ([`curve_ends`]) is none.
fn stops(
    sheet: usize,
    laid: &Laid,
    shared: &[Shared],
    ends: &[[CurveEnd; 2]],
) -> BTreeSet<(usize, usize)> {
    let mut out = BTreeSet::new();
    for (s, ends) in shared.iter().zip(ends) {
        let other = s.sheets.iter().find(|x| **x != sheet);
        let (Some(which), Some(other)) = (s.which(sheet), other) else {
            continue;
        };
        let chart = s.charts.get(which).and_then(|c| laid.charts.get(*c));
        let stop = |(n, end): (usize, &CurveEnd)| {
            let p = s.place(which, s.end(n));
            !end.joined && chart.is_some_and(|c| c.holds(p, laid.near))
        };
        if ends.iter().enumerate().any(stop) {
            out.insert((*other, s.chain));
        }
    }
    out
}

impl Shared {
    /// The place `t` along it, in the chart of the first or the second of its sheets.
    #[must_use]
    pub fn place(&self, which: usize, t: f64) -> Place {
        at(&self.on(which), t)
    }

    /// Its start (0) or its end (1), along it.
    fn end(&self, n: usize) -> f64 {
        if n == 0 {
            0.0
        } else {
            self.line.len().saturating_sub(1) as f64
        }
    }

    /// The way it runs from its start (0) or back from its end (1), in the chart of the first or the
    /// second of its sheets.
    fn way(&self, which: usize, n: usize) -> Place {
        let line = self.on(which);
        let mut from: Vec<Place> = if n == 0 {
            line.iter().take(2).copied().collect()
        } else {
            line.iter().rev().take(2).copied().collect()
        };
        match (from.pop(), from.pop()) {
            (Some(q), Some(p)) => unit(sub2(q, p)),
            _ => [0.0; 2],
        }
    }

    /// Its polyline in the chart of the first or the second of its sheets.
    pub(super) fn on(&self, which: usize) -> Vec<Place> {
        let of = |p: &[Place; 2]| p.get(which).copied();
        self.line.iter().filter_map(of).collect()
    }

    /// The part between `span`, in the chart of the first or the second (`which`) of its sheets.
    fn run(&self, which: usize, [from, to]: [f64; 2]) -> Run {
        let line = self.on(which);
        let inside = line.iter().enumerate().map(|(i, p)| (i as f64, *p));
        let inside = inside.filter(|(t, _)| *t > from && *t < to);
        let mut on = vec![at(&line, from)];
        on.extend(inside.map(|(_, p)| p));
        on.push(at(&line, to));
        Run {
            chart: self.charts.get(which).copied().unwrap_or(0),
            on,
        }
    }

    /// Which of its sheets `sheet` is.
    pub(super) fn which(&self, sheet: usize) -> Option<usize> {
        self.sheets.iter().position(|s| *s == sheet)
    }
}

/// Where a curve (`line`, in `chart`) crosses a side of the sheet, the limit of one, or a hole.
fn crossings_of_sides(read: &Read, chart: usize, line: &[Place], found: &mut Vec<f64>) {
    let (Some(c), Some(behind)) = (read.laid.charts.get(chart), read.behind.get(chart)) else {
        return;
    };
    for (i, part) in parts(line).enumerate() {
        let edges = c.holes.iter().flatten().flat_map(|s| parts(&s.line));
        let on = edges.filter_map(|e| crossing(part, e, [false, false]));
        found.extend(on.map(|t| i as f64 + t));
    }
    for (side, behind) in c.outline.iter().zip(behind) {
        let crossed: Vec<f64> = parts(line)
            .enumerate()
            .flat_map(|(i, part)| {
                let on = side.carried().map(move |(s, ends)| crossing(part, s, ends));
                on.flatten().map(move |t| i as f64 + t)
            })
            .collect();
        // Between these the distance from the side has no turning point that could hide two
        // crossings of a limit: its corners, its nearest places to the side's own corners, and
        // where it crosses the side.
        let mut turns: Vec<f64> = (0..line.len()).map(|i| i as f64).collect();
        turns.extend(&crossed);
        for (i, (a, b)) in parts(line).enumerate() {
            let d = sub2(b, a);
            let feet = side.line.iter().map(|p| dot2(sub2(*p, a), d) / dot2(d, d));
            turns.extend(
                feet.filter(|t| (0.0..1.0).contains(t))
                    .map(|t| i as f64 + t),
            );
        }
        turns.sort_by(f64::total_cmp);
        found.extend(crossed);
        for limit in [behind + read.laid.near, side.most(read.laid.size)] {
            let over = |t: f64| side.foot(at(line, t)).out > limit;
            for (u, v) in turns.iter().zip(turns.iter().skip(1)) {
                let (mut u, mut v) = (*u, *v);
                let end = over(v);
                if over(u) == end {
                    continue;
                }
                for _ in 0..HALVINGS {
                    let m = 0.5 * (u + v);
                    if over(m) == end {
                        v = m;
                    } else {
                        u = m;
                    }
                }
                found.push(0.5 * (u + v));
            }
        }
    }
}

/// What a stretch is to one of its sheets, and how far beyond its sides it goes.
struct Stand {
    standing: Standing,
    past: Past,
    near: bool,
    /// The ways from the sides to it, in the sheet's chart.
    ways: Vec<[Place; 2]>,
    out: bool,
}

/// Where the part of a curve between `span` comes nearest to a side, and the side's place there:
/// at an end or a corner of it, or beside a corner of the side.
fn nearest_to(side: &Side, line: &[Place], span: [f64; 2]) -> (f64, Foot) {
    let within = |t: &f64| *t > span[0] && *t < span[1];
    let middle = 0.5 * (span[0] + span[1]);
    let mut found = (middle, side.foot(at(line, middle)));
    let corners = (0..line.len()).map(|i| i as f64);
    let beside = parts(line).enumerate().flat_map(|(i, (a, b))| {
        let d = sub2(b, a);
        let feet = side.line.iter().map(move |p| dot2(sub2(*p, a), d));
        let long = dot2(d, d).max(f64::MIN_POSITIVE);
        let feet = feet.map(move |f| f / long);
        feet.filter(|t| (0.0..1.0).contains(t))
            .map(move |t| i as f64 + t)
    });
    for t in corners.chain(beside).filter(within).chain(span) {
        let foot = side.foot(at(line, t));
        if foot.out < found.1.out - 1e-9 * found.1.out.abs() {
            found = (t, foot);
        }
    }
    found
}

/// What the part of `shared[of]` between `span` is to the first or second (`which`) of its sheets.
fn stands(
    reads: &[Read],
    shared: &[Shared],
    of: usize,
    which: usize,
    span: [f64; 2],
    away: &Away,
) -> Option<Stand> {
    let s = shared.get(of)?;
    let (sheet, chart) = (*s.sheets.get(which)?, *s.charts.get(which)?);
    let read = reads.get(sheet)?;
    let (c, behind) = (read.laid.charts.get(chart)?, read.behind.get(chart)?);
    let line = s.on(which);
    let p = at(&line, 0.5 * (span[0] + span[1]));
    let other = s.sheets.iter().copied().find(|x| *x != sheet)?;
    let middle = 0.5 * (span[0] + span[1]);
    let mut gone = away.get(1 - which).into_iter().flatten();
    let beside = cells_at(&read.beside, of, middle);
    let mut out = Stand {
        standing: Standing {
            sheet,
            cells: beside.into_iter().flatten().collect(),
            uncut: gone.any(|[a, b]| middle > *a && middle < *b),
            loose: read.stops.contains(&(other, s.chain)),
            ..Standing::default()
        },
        past: Past::new(),
        near: true,
        ways: Vec::new(),
        out: false,
    };
    match c.beyond(p, read.laid.near) {
        None => {
            out.standing.beyond.insert(NEVER);
        }
        Some(sides) => {
            // A curve may run deepest between its ends.
            let corners = (0..line.len()).map(|i| i as f64);
            let within = corners.filter(|t| *t > span[0] && *t < span[1]);
            let mut stops = vec![span[0]];
            stops.extend(within);
            stops.push(span[1]);
            let on: Vec<Place> = stops.iter().map(|t| at(&line, *t)).collect();
            for i in sides {
                let (Some(side), Some(behind)) = (c.outline.get(i), behind.get(i)) else {
                    continue;
                };
                let foot = side.foot(p);
                let far = on.iter().map(|q| side.foot(*q).out);
                out.standing.beyond.insert(side.edge);
                // Asked where the curve comes nearest to the side: that is where it is reached. One
                // that is still away there may bend to run along the side farther on, as the bottom
                // of a trough does under a sheet as wide.
                let runs_along =
                    |t: f64, foot: &Foot| dot2(foot.along, along(&line, t)).abs() > ACROSS;
                let (t, nearest) = nearest_to(side, &line, span);
                let mut middles = stops.iter().zip(stops.iter().skip(1));
                let away = nearest.out > read.laid.near;
                if runs_along(t, &nearest)
                    || away
                        && middles.any(|(a, b)| {
                            let t = 0.5 * (a + b);
                            runs_along(t, &side.foot(at(&line, t)))
                        })
                {
                    // The side comes to the curve from where it lies.
                    let turn = cross2(along(&line, middle), sub2(foot.at, p));
                    let [left, right] = beside;
                    let from = if turn > 0.0 { left } else { right };
                    out.standing
                        .heads
                        .insert(side.edge, from.into_iter().collect());
                }
                out.near &= foot.out <= behind + read.laid.near;
                out.ways.push([foot.at, p]);
                out.out |= foot.out > side.most(read.laid.size);
                out.past.insert(side.edge, far.fold(0.0, f64::max));
            }
            if out.out {
                out.standing.beyond.insert(NEVER);
            }
        }
    }
    Some(out)
}

/// Where the part of a curve between `span` comes nearest to the sheets it is shared by, and how far
/// that is: the farther beyond its sides of the two.
fn nearest(reads: &[Read], s: &Shared, span: [f64; 2], beyond: &[&BTreeSet<usize>]) -> (f64, f64) {
    let far = |t: f64| {
        let mut most = 0.0_f64;
        for (which, sides) in beyond.iter().enumerate() {
            let read = s.sheets.get(which).and_then(|x| reads.get(*x));
            let chart = s.charts.get(which);
            let Some(c) = read.zip(chart).and_then(|(r, c)| r.laid.charts.get(*c)) else {
                continue;
            };
            let p = at(&s.on(which), t);
            for side in c.outline.iter().filter(|x| sides.contains(&x.edge)) {
                most = most.max(side.foot(p).out);
            }
        }
        most
    };
    let corners = (0..s.line.len()).map(|i| i as f64);
    let inside = corners.filter(|t| *t > span[0] && *t < span[1]);
    let mut found = (span[0], far(span[0]));
    let mut take = |t: f64| {
        let by = far(t);
        if by < found.1 {
            found = (t, by);
        }
    };
    let several = beyond.iter().map(|b| b.len()).sum::<usize>() > 1;
    let mut from = span[0];
    for to in inside.chain(std::iter::once(span[1])) {
        take(to);
        // Beside one side the nearest is at an end; the farther of several first comes nearer and
        // then goes away again.
        if several {
            let (mut u, mut v) = (from, to);
            for _ in 0..HALVINGS {
                let third = (v - u) / 3.0;
                if far(u + third) <= far(v - third) {
                    v -= third;
                } else {
                    u += third;
                }
            }
            take(0.5 * (u + v));
        }
        from = to;
    }
    found
}

/// How far off along the part `a` of a polyline its crossing with the part `b` of another may be, the two
/// lying up to `within` from the curves they stand for: the flatter they cross, the farther, but no
/// farther than the shorter of the two parts is long.
fn off_along((a, b): (Place, Place), (c, d): (Place, Place), within: f64) -> f64 {
    let across = cross2(unit(sub2(b, a)), unit(sub2(d, c))).abs();
    let along = within / across.max(f64::MIN_POSITIVE);
    along.min(dist(a, b)).min(dist(c, d)).max(within)
}

/// The places where a curve is split, in order along it, each with how far off it may be: those that
/// may be one place, or are nearer to each other than `near`, once, where it is known best. So it is
/// the same place whichever way the curve runs, and on each of the curves that cross there.
fn one_each(splits: Vec<(f64, f64)>, long: &dyn Fn(f64, f64) -> f64, near: f64) -> Vec<f64> {
    let mut found: Vec<(f64, f64)> = Vec::new();
    for (at, off) in splits {
        match found.last_mut() {
            Some(last) if long(last.0, at) <= near.max(last.1 + off) => {
                if off < last.1 {
                    *last = (at, off);
                }
            }
            _ => found.push((at, off)),
        }
    }
    found.into_iter().map(|(at, _)| at).collect()
}

/// Whether a way in a chart of a sheet (the sheet, the chart, from where to where) runs straight on
/// in space: at its end it is turned less than 45 degrees from where it started.
pub type Straight<'a> = &'a dyn Fn(usize, usize, [Place; 2]) -> Result<bool>;

/// Every stretch of the curves `shared` by the sheets `laid`. A sheet goes farther than it is long
/// only where that is `straight` on: an arch does not come round to the floor from its top.
/// `poll` is asked before each curve.
///
/// # Errors
/// Those of `poll` and of `straight`.
pub fn stretches(
    laid: &[Laid],
    shared: &[Shared],
    straight: Straight,
    poll: &mut dyn FnMut() -> Result<()>,
) -> Result<Taken> {
    let behind = |x: &Laid| {
        let of = |c: &Chart| c.outline.iter().map(|s| c.behind(s)).collect();
        x.charts.iter().map(of).collect()
    };
    let mut taken = Taken {
        near: laid
            .iter()
            .enumerate()
            .map(|(i, x)| near(x, shared.iter().filter(|s| s.which(i).is_some())))
            .collect(),
        ..Taken::default()
    };
    let away: Vec<Away> = shared.iter().map(|s| away(laid, s)).collect();
    let mut reads: Vec<Read> = Vec::new();
    for (i, x) in laid.iter().enumerate() {
        let ends = curve_ends(i, laid, shared);
        let stops = stops(i, x, shared, &ends);
        let within = |s: &Shared| {
            let other = s.sheets.iter().find(|z| **z != i);
            other.is_some_and(|z| stops.contains(&(*z, s.chain)))
        };
        let (mut cells, beside) = cells(i, x, shared, &away, &ends, &within, poll)?;
        if x.keep.len() == 1 {
            let one = laid.iter().enumerate().filter(|(_, z)| z.one);
            cells.sided = one.map(|(z, _)| z).filter(|z| *z != i).collect();
        }
        taken.cells.push(cells);
        reads.push(Read {
            laid: x,
            behind: behind(x),
            stops,
            beside,
        });
    }
    for (i, read) in reads.iter().enumerate() {
        for (c, behind) in read.laid.charts.iter().zip(&read.behind) {
            let sides = c
                .outline
                .iter()
                .map(|s| (i, s.edge))
                .zip(behind.iter().copied());
            taken.behind.extend(sides);
        }
    }
    // By curve, its first stretch and the one after its last.
    let mut on_curve: Vec<[usize; 2]> = Vec::new();
    let lines: Vec<Lines> = shared.iter().map(|s| [s.on(0), s.on(1)]).collect();
    for (of, s) in shared.iter().enumerate() {
        poll()?;
        // Each with how far off it may be: a curve is known no better than its polyline, and the two
        // sheets have a third one's curves by polylines of their own.
        let mut splits = vec![(0.0, 0.0), (s.line.len().saturating_sub(1) as f64, 0.0)];
        let mut near = 0.0_f64;
        for (which, (sheet, chart)) in s.sheets.iter().zip(&s.charts).enumerate() {
            let Some(read) = reads.get(*sheet) else {
                continue;
            };
            near = near.max(read.laid.near);
            let line = s.on(which);
            let mut sides = Vec::new();
            crossings_of_sides(read, *chart, &line, &mut sides);
            splits.extend(sides.into_iter().map(|t| (t, 0.0)));
            for (k, z) in shared.iter().enumerate() {
                let Some(mine) = z.which(*sheet) else {
                    continue;
                };
                if k == of || z.charts.get(mine) != Some(chart) {
                    continue;
                }
                let Some(theirs) = lines.get(k).and_then(|l| l.get(mine)) else {
                    continue;
                };
                for (i, part) in parts(&line).enumerate() {
                    let on = parts(theirs).filter_map(|t| {
                        let at = crossing(part, t, [false, false])?;
                        Some((i as f64 + at, off_along(part, t, s.within + z.within)))
                    });
                    splits.extend(on);
                }
            }
        }
        splits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = s.on(0);
        let long = |u: f64, v: f64| {
            let corners = (0..first.len()).map(|i| i as f64);
            let inside = corners.filter(|t| *t > u && *t < v);
            let way: Vec<Place> = std::iter::once(u)
                .chain(inside)
                .chain(std::iter::once(v))
                .map(|t| at(&first, t))
                .collect();
            length(&way)
        };
        let from = taken.stretches.len();
        let splits = one_each(splits, &long, 10.0 * near);
        for (start, end) in splits.iter().zip(splits.iter().skip(1)) {
            let span = [*start, *end];
            let Some(gone) = away.get(of) else { continue };
            let (Some(a), Some(b)) = (
                stands(&reads, shared, of, 0, span, gone),
                stands(&reads, shared, of, 1, span, gone),
            ) else {
                continue;
            };
            let nearest = nearest(&reads, s, span, &[&a.standing.beyond, &b.standing.beyond]);
            let on = |which: usize, x: &Stand| -> Result<bool> {
                let of = s.sheets.get(which).zip(s.charts.get(which));
                let Some((sheet, chart)) = of else {
                    return Ok(false);
                };
                for w in &x.ways {
                    if !straight(*sheet, *chart, *w)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            };
            let wide = s.wide && on(0, &a)? && on(1, &b)?;
            taken.stretches.push(Stretch {
                near: a.near && b.near,
                wide,
                touch: false,
                gap: nearest.1,
                on: [a.standing, b.standing],
            });
            taken.measured.push(Measured {
                shared: of,
                span,
                nearest,
                past: [a.past, b.past],
                ends: span.map(|t| end_at(laid, shared, &lines, of, (t, 0.5 * (start + end)))),
                lines: [0, 1].map(|which| s.run(which, span)),
            });
        }
        on_curve.push([from, taken.stretches.len()]);
    }
    taken.join(&on_curve, laid, shared);
    // Two that touch as they are drawn go no farther to each other than they are long.
    let of = |s: &Stretch| [s.on[0].sheet, s.on[1].sheet];
    let drawn = |s: &&Stretch| s.on.iter().all(|x| x.beyond.is_empty());
    let touch: BTreeSet<[usize; 2]> = taken.stretches.iter().filter(drawn).map(of).collect();
    for s in &mut taken.stretches {
        s.touch = touch.contains(&of(s));
        s.wide &= !s.touch;
    }
    Ok(taken)
}

/// Where along the curve `s` each of its sheets is away: its surface there goes on past an edge at
/// which the sheet goes over to another. A sheet on one surface is taken to go on with it, as it
/// cuts.
fn away(laid: &[Laid], s: &Shared) -> Away {
    let mut found = Away::default();
    for (which, found) in found.iter_mut().enumerate() {
        let (Some(sheet), Some(on)) = (s.sheets.get(which), s.charts.get(which)) else {
            continue;
        };
        let Some(x) = laid.get(*sheet).filter(|x| !x.one) else {
            continue;
        };
        let others = x.charts.iter().enumerate().filter(|(i, _)| i != on);
        let joined: BTreeSet<usize> = others
            .flat_map(|(_, c)| c.sides().map(|side| side.edge))
            .collect();
        let Some(chart) = x.charts.get(*on) else {
            continue;
        };
        if !chart.sides().any(|f| joined.contains(&f.edge)) {
            continue;
        }
        let line = s.on(which);
        let last = line.len().saturating_sub(1) as f64;
        let mut stops = vec![0.0, last];
        for (i, part) in parts(&line).enumerate() {
            let sides = chart.outline.iter().flat_map(Side::carried);
            let holes = chart.holes.iter().flatten().flat_map(|s| parts(&s.line));
            let sides = sides.chain(holes.map(|s| (s, [false, false])));
            let on = sides.filter_map(|(side, ends)| crossing(part, side, ends));
            stops.extend(on.map(|t| i as f64 + t));
        }
        stops.sort_by(f64::total_cmp);
        for (a, b) in stops.iter().zip(stops.iter().skip(1)) {
            let p = at(&line, 0.5 * (a + b));
            if a < b && chart.left_for_another(p, &joined, x.near) {
                // A curve carried on past its end is as it is there.
                let a = if *a <= 0.0 { f64::NEG_INFINITY } else { *a };
                let b = if *b >= last { f64::INFINITY } else { *b };
                found.push([a, b]);
            }
        }
    }
    found
}

/// What passes the place `t` of the curve `shared[of]`, an end of the stretch whose middle is at
/// `middle`; what the curve goes on with is not known yet. A curve that passes the middle too runs along
/// the stretch, and so closes nothing across it.
fn end_at(
    laid: &[Laid],
    shared: &[Shared],
    lines: &[Lines],
    of: usize,
    (t, middle): (f64, f64),
) -> End {
    let mut end = End::default();
    let Some(s) = shared.get(of) else { return end };
    for (which, (through, spent)) in end.through.iter_mut().zip(&mut end.spent).enumerate() {
        let (Some(sheet), Some(chart)) = (s.sheets.get(which), s.charts.get(which)) else {
            continue;
        };
        let Some(x) = laid.get(*sheet) else { continue };
        let (p, inside) = (s.place(which, t), s.place(which, middle));
        let others = shared.iter().enumerate().filter(|(k, _)| *k != of);
        for (k, z) in others {
            let Some(mine) = z.which(*sheet).filter(|m| z.charts.get(*m) == Some(chart)) else {
                continue;
            };
            let Some(line) = lines.get(k).and_then(|l| l.get(mine)) else {
                continue;
            };
            let near = (10.0 * x.near).max(s.within + z.within);
            if off(line, p) <= near && off(line, inside) > near {
                through.extend(z.sheets.iter().filter(|o| *o != sheet));
            }
        }
        let sides = x.charts.get(*chart).into_iter().flat_map(|c| &c.outline);
        let limited = sides.filter(|side| side.limit.is_finite() && side.limit > 0.0);
        let at_limit = limited.filter(|side| side.foot(p).out >= SPENT * side.most(x.size));
        spent.extend(at_limit.map(|side| side.edge));
    }
    end
}

/// Whether the end `t` of the curve `s` is the end `u` of `z`, another piece of its chain or itself,
/// on one of the two sheets. On the other it may be parted, where that is closed all round or goes
/// over to its next surface.
///
/// The pieces are taken for one curve by how near they come in space; a chart may show that up to
/// twice as wide.
fn goes_on(laid: &[Laid], one: (&Shared, f64), two: (&Shared, f64)) -> bool {
    let sheets = one.0.sheets.iter();
    let sizes = sheets.filter_map(|i| laid.get(*i)).map(|x| x.size);
    let near = 2.0 * MEETS * sizes.fold(f64::INFINITY, f64::min);
    let mut apart = (0..2).filter_map(|which| apart_on(which, one, two));
    apart.any(|d| d <= near)
}

/// How far apart the place `t` of the curve `s` and the place `u` of `z` are in the chart of the first
/// or the second of their sheets; none where they are in two charts of it.
fn apart_on(which: usize, (s, t): (&Shared, f64), (z, u): (&Shared, f64)) -> Option<f64> {
    let same = s.charts.get(which)? == z.charts.get(which)?;
    same.then(|| dist(s.place(which, t), z.place(which, u)))
}

/// Of a stretch a sheet is cut along: what it is to that sheet, what to the one that cuts it, its
/// measures, and how far beyond the first one's sides it goes.
type Cut<'a> = (&'a Standing, &'a Standing, &'a Measured, &'a Past);

/// What a decision leaves of each sheet.
struct Kept<'a> {
    met: &'a Contacts,
    /// What each sheet is parted into.
    sheets: &'a [Cells],
    /// By sheet, the cells that stay.
    cells: Vec<BTreeSet<usize>>,
    /// The sides, by sheet, past which what stays goes on with no cut to close it.
    endless: BTreeSet<(usize, usize)>,
}

impl Kept<'_> {
    /// Whether a stretch is on what stays of its sheet.
    fn stays(&self, x: &Standing) -> bool {
        let on = |k: &usize| self.met.continued.contains(&(x.sheet, *k));
        let cells = self.cells.get(x.sheet);
        x.beyond.iter().all(on) && cells.is_some_and(|c| !c.is_disjoint(&x.cells))
    }

    /// Whether a stretch is on the sheet as drawn, or on what stays of it.
    fn comes(&self, y: &Standing) -> bool {
        y.beyond.is_empty() || self.stays(y)
    }

    /// Whether the sheet of `y` is continued to the sheet `cut` for the stretch, or there already
    /// ([`Kept::comes`]): also with a part that does not stay ([`Contacts::lent`]).
    fn is_brought(&self, cut: usize, y: &Standing) -> bool {
        let on = |k: &usize| self.met.continued.contains(&(y.sheet, *k));
        self.comes(y) || self.met.lent.contains(&(cut, y.sheet)) && y.beyond.iter().all(on)
    }

    /// Whether the sheet `x` is cut by `y` along a stretch that is this to it.
    fn cut_along(&self, x: &Standing, y: &Standing) -> bool {
        let cut_by = |z: usize| self.met.cuts.contains(&(x.sheet, z));
        let ends_off = || {
            let cells = self.sheets.get(x.sheet);
            cells.is_some_and(|c| c.closed_off(x, y.sheet, cut_by))
        };
        cut_by(y.sheet) && !x.uncut && self.stays(x) && (!x.loose || ends_off())
    }

    /// Whether a stretch lies past a side with nothing to close what stays there.
    fn is_endless(&self, x: &Standing) -> bool {
        let mut beyond = x.beyond.iter();
        beyond.any(|k| self.endless.contains(&(x.sheet, *k)))
    }
}

impl Taken {
    /// Links the stretches one after the other along each curve, and over the ends of its pieces.
    fn join(&mut self, on_curve: &[[usize; 2]], laid: &[Laid], shared: &[Shared]) {
        let mut links: Vec<[(usize, usize); 2]> = Vec::new();
        for [from, to] in on_curve {
            links.extend((*from..*to).skip(1).map(|i| [(i - 1, 1), (i, 0)]));
        }
        // The ends of the curves: the curve, the place on it, and the stretch that ends there.
        let mut ends = Vec::new();
        for (s, [from, to]) in shared.iter().zip(on_curve) {
            if let (true, Some(last)) = (from < to, to.checked_sub(1)) {
                ends.push((s, 0.0, (*from, 0)));
                ends.push((s, s.line.len().saturating_sub(1) as f64, (last, 1)));
            }
        }
        for (i, (s, t, one)) in ends.iter().enumerate() {
            for (z, u, two) in ends.iter().skip(i + 1) {
                let same = z.sheets == s.sheets && z.chain == s.chain;
                if same && goes_on(laid, (s, *t), (z, *u)) {
                    links.push([*one, *two]);
                }
            }
        }
        for [one, two] in links {
            for ((i, end), to) in [(one, two), (two, one)] {
                let end = self.measured.get_mut(i).and_then(|m| m.ends.get_mut(end));
                if let Some(end) = end {
                    end.next = Some(to);
                }
            }
        }
    }

    /// What `met` leaves of each sheet.
    fn kept<'a>(&'a self, met: &'a Contacts) -> Kept<'a> {
        let (mut cells, mut endless) = (Vec::new(), BTreeSet::new());
        for (i, sheet) in self.cells.iter().enumerate() {
            let on = |k: usize| met.continued.contains(&(i, k));
            let staying = sheet.staying(on, |z| met.cuts.contains(&(i, z)));
            for cell in staying.iter().filter_map(|c| sheet.cells.get(*c)) {
                let open = cell.endless.iter().filter(|k| on(**k));
                endless.extend(open.map(|k| (i, *k)));
            }
            cells.push(staying);
        }
        Kept {
            met,
            sheets: &self.cells,
            cells,
            endless,
        }
    }

    /// The stretches a sheet is cut along, with what each is to it and to the sheet that cuts it.
    fn cut<'a>(&'a self, kept: &'a Kept<'a>) -> impl Iterator<Item = Cut<'a>> {
        let all = self.stretches.iter().zip(&self.measured);
        all.flat_map(|(s, m)| {
            let ([a, b], [p, q]) = (&s.on, &m.past);
            [(a, b, m, p), (b, a, m, q)]
        })
        .filter(move |(x, y, ..)| kept.cut_along(x, y))
    }

    /// The sides, by sheet and edge, past which a continued sheet has nothing to close it.
    #[must_use]
    pub fn endless(&self, met: &Contacts) -> BTreeSet<(usize, usize)> {
        self.kept(met).endless
    }

    /// The cuts of `met`, the sheet that is cut first, along which what stays of it ends: the others
    /// only take away what these do.
    #[must_use]
    pub fn ends_at(&self, met: &Contacts) -> BTreeSet<(usize, usize)> {
        let kept = self.kept(met);
        let of = |(x, y, ..): Cut| (x.sheet, y.sheet);
        self.cut(&kept).map(of).collect()
    }

    /// Where each two sheets that are brought to each other come nearest, and how far beyond their
    /// sides that is; by the sheet that is cut and the one that cuts it.
    fn contacts(&self, kept: &Kept) -> BTreeMap<(usize, usize), (OnCurve, f64)> {
        let mut found: BTreeMap<(usize, usize), (OnCurve, f64)> = BTreeMap::new();
        for (x, y, m, _) in self.cut(kept).filter(|(_, y, ..)| kept.comes(y)) {
            let (place, by) = m.nearest;
            let here = ((m.shared, place), by);
            let first = found.entry((x.sheet, y.sheet)).or_insert(here);
            if by < first.1 {
                *first = here;
            }
        }
        found
    }

    /// The places that a continued sheet must reach, by sheet: one on each stretch, or, past a side
    /// with nothing to close it, where the sheet comes nearest to each it meets.
    #[must_use]
    pub fn needed(&self, met: &Contacts) -> Vec<(usize, OnCurve)> {
        let kept = self.kept(met);
        let contacts = self.contacts(&kept);
        let mut out = Vec::new();
        for (x, y, m, _) in self.cut(&kept) {
            if !kept.is_brought(x.sheet, y) {
                continue;
            }
            // What is cut stays, and what cuts it is brought there.
            for z in [x, y].into_iter().filter(|z| !z.beyond.is_empty()) {
                let nearest = contacts.get(&(x.sheet, y.sheet)).map(|c| c.0);
                let place = nearest.filter(|_| kept.is_endless(z));
                out.push((z.sheet, place.unwrap_or_else(|| m.middle())));
            }
        }
        out
    }

    /// How far each side `met` continues has to go, by sheet and edge: as far as the piece that
    /// stays reaches. Past a side with nothing to close it a sheet goes along what it meets no
    /// farther than it is long, or than it has to come to it.
    #[must_use]
    pub fn lengths(&self, met: &Contacts) -> Far {
        self.far(&self.kept(met))
    }

    fn far(&self, kept: &Kept) -> Far {
        let contacts = self.contacts(kept);
        let mut far: Far = BTreeMap::new();
        let mut least: Far = BTreeMap::new();
        for (x, y, m, past) in self.cut(kept) {
            let meets = kept.is_brought(x.sheet, y);
            let mut goes = |sheet: usize, past: &Past| {
                let gap = contacts.get(&(x.sheet, y.sheet)).filter(|_| meets);
                for (edge, by) in past {
                    for (to, by) in [(&mut far, *by), (&mut least, gap.map_or(0.0, |c| c.1))] {
                        let most = to.entry((sheet, *edge)).or_insert(0.0);
                        *most = most.max(by);
                    }
                }
            };
            if meets || !kept.is_endless(x) {
                goes(x.sheet, past);
            }
            // What cuts it comes to it, also where it is not cut itself.
            if let (true, [p, q]) = (meets, &m.past) {
                goes(y.sheet, if std::ptr::eq(p, past) { q } else { p });
            }
        }
        for (of, by) in far.iter_mut().filter(|(of, _)| kept.endless.contains(*of)) {
            let at = |by: &Far| by.get(of).copied().unwrap_or(0.0);
            *by = by.min(at(&self.behind).max(at(&least)));
        }
        far
    }

    /// [`Taken::lengths`], a little more where cuts close all the sheet `laid` gains, so that they
    /// run right across it; never as far as where the sides next to it come together, nor past
    /// where its surface ends.
    #[must_use]
    pub fn roomy(&self, met: &Contacts, laid: &[Laid]) -> Far {
        let kept = self.kept(met);
        let mut far = self.far(&kept);
        let needed = far.clone();
        let closed = far.iter_mut().filter(|(of, _)| !kept.endless.contains(*of));
        for ((i, edge), by) in closed {
            let Some(sheet) = laid.get(*i) else { continue };
            let lengths = |e: usize| needed.get(&(*i, e)).copied().unwrap_or(0.0);
            let (mut most, mut limit) = (f64::INFINITY, f64::INFINITY);
            for c in &sheet.charts {
                let of = c
                    .outline
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.edge == *edge);
                for (k, side) in of {
                    most = most.min(c.narrows(k, &lengths));
                    limit = limit.min(side.limit);
                }
            }
            let room = ROOM[0] * *by + ROOM[1] * sheet.size;
            let left = (0.5 * (most - *by)).min(limit - *by);
            *by += room.min(left.max(0.0));
        }
        far
    }

    /// Whether the sheet `cut.0`, cut by `cut.1` along the stretch `i`, has that or others that cut
    /// it in the same line there; `None` where it is not cut along that.
    fn closed(&self, kept: &Kept, far: &Far, cut: (usize, usize), i: usize) -> Option<bool> {
        let closed = self.closed_by(kept, far, cut, i)?;
        Some(closed || self.open_beside(kept, far, cut, i).is_empty())
    }

    /// The parts of the stretch `i`, by their ends on its curve, along which no third sheet that cuts
    /// `cut.0` runs and is there: one may end half way along it. Lines nearer to each other than
    /// they are known are one ([`super::sheet_cells`]): a flat sheet across the last few degrees of a
    /// round one closes them, though the round one ends short of them.
    fn open_beside(&self, kept: &Kept, far: &Far, cut: (usize, usize), i: usize) -> Vec<[f64; 2]> {
        let of = |i: usize| {
            let (s, m) = (self.stretches.get(i)?, self.measured.get(i)?);
            let which = s.on.iter().position(|x| x.sheet == cut.0)?;
            let other = s.on.get(1 - which)?.sheet;
            Some((other, m.lines.get(which)?, m.span))
        };
        let Some((_, line, [from, to])) = of(i) else {
            return Vec::new();
        };
        let near = 2.0 * self.near.get(cut.0).copied().unwrap_or(0.0);
        let beside: Vec<&[Place]> = (0..self.stretches.len())
            .filter_map(|j| {
                let (z, theirs, _) = of(j)?;
                let there = z != cut.1
                    && line.chart == theirs.chart
                    && self.closed_by(kept, far, (cut.0, z), j) == Some(true);
                there.then_some(theirs.on.as_slice())
            })
            .collect();
        // By places on its own polyline: its corners, and where a line beside it ends.
        let last = line.on.len().saturating_sub(1) as f64;
        let mut stops: Vec<f64> = (0..line.on.len()).map(|k| k as f64).collect();
        for q in beside.iter().flat_map(|l| [l.first(), l.last()]).flatten() {
            for (k, (a, b)) in parts(&line.on).enumerate() {
                let d = sub2(b, a);
                let t = dot2(sub2(*q, a), d) / dot2(d, d).max(f64::MIN_POSITIVE);
                // One as near to a corner as places are known ends at that.
                let between_them = dist(*q, a) > near && dist(*q, b) > near;
                if t > 0.0 && t < 1.0 && between_them && dist(*q, between(a, b, t)) <= near {
                    stops.push(k as f64 + t);
                }
            }
        }
        stops.sort_by(f64::total_cmp);
        // Its corners are those of the curve between its ends.
        let on_curve = |u: f64| {
            let first = from.floor() + 1.0;
            let corner = |k: f64| match k {
                k if k <= 0.0 => from,
                k if k >= last => to,
                k => first + k - 1.0,
            };
            let k = u.floor();
            corner(k) + (u - k) * (corner(k + 1.0) - corner(k))
        };
        let mut open: Vec<[f64; 2]> = Vec::new();
        for (u, v) in stops.iter().zip(stops.iter().skip(1)) {
            let ends = [at(&line.on, *u), at(&line.on, *v)];
            let covered = |l: &&[Place]| ends.iter().all(|p| off(l, *p) <= near);
            if u >= v || beside.iter().any(covered) {
                continue;
            }
            let [a, b] = [on_curve(*u), on_curve(*v)];
            match open.last_mut().filter(|[_, end]| *end >= a) {
                Some([_, end]) => *end = b,
                None => open.push([a, b]),
            }
        }
        open
    }

    /// [`Taken::closed`] by the sheet `cut.1` alone.
    fn closed_by(&self, kept: &Kept, far: &Far, cut: (usize, usize), i: usize) -> Option<bool> {
        let (s, m) = (self.stretches.get(i)?, self.measured.get(i)?);
        let which = s.on.iter().position(|x| x.sheet == cut.0)?;
        let (x, y) = (s.on.get(which)?, s.on.get(1 - which)?);
        if y.sheet != cut.1 || !kept.cut_along(x, y) {
            return None;
        }
        // Whether what stays of a sheet ends before the stretch does.
        let short = |z: &Standing, past: &Past| {
            // A stretch is split `near` past the length, which is as good as at it.
            let near = self.near.get(z.sheet).copied().unwrap_or(0.0);
            let mut past = past.iter();
            past.any(|(edge, by)| {
                let most = far.get(&(z.sheet, *edge));
                most.is_some_and(|f| *by > f * (1.0 + 1e-9) + 2.0 * near)
            })
        };
        let (mine, theirs) = (m.past.get(which)?, m.past.get(1 - which)?);
        Some(kept.comes(y) && (!short(y, theirs) || short(x, mine)))
    }

    /// The stretches round `i` on which the border of `cut.0` along `cut.1` is open, and whether it
    /// is closed again where they end, at both ends: by `cut.1`, or by another sheet that cuts it.
    /// Else it runs out to the sheet's own edge, as where one of two sheets is the higher.
    fn hole(
        &self,
        kept: &Kept,
        far: &Far,
        cut: (usize, usize),
        i: usize,
    ) -> (BTreeSet<usize>, bool) {
        let (mut run, mut closed) = (BTreeSet::from([i]), true);
        // Whether a stretch is open up to its start (0) or its end (1).
        let open_at = |k: usize, n: usize| {
            let (open, m) = (self.open_beside(kept, far, cut, k), self.measured.get(k));
            m.is_some_and(|m| match n {
                0 => open.first().is_some_and(|[a, _]| *a <= m.span[0]),
                _ => open.last().is_some_and(|[_, b]| *b >= m.span[1]),
            })
        };
        for way in [0, 1] {
            let (mut here, mut out) = (i, way);
            while open_at(here, out) {
                let end = self.measured.get(here).and_then(|m| m.ends.get(out));
                let next = end.and_then(|e| e.next);
                match next.map(|(k, _)| self.closed(kept, far, cut, k)) {
                    Some(Some(false)) => {}
                    Some(Some(true)) => break,
                    _ => {
                        let on = self.stretches.get(here).map(|s| &s.on);
                        let which = on.and_then(|on| on.iter().position(|x| x.sheet == cut.0));
                        let through = end.zip(which).and_then(|(e, w)| e.through.get(w));
                        closed &= through
                            .into_iter()
                            .flatten()
                            .any(|z| *z != cut.1 && kept.met.cuts.contains(&(cut.0, *z)));
                        break;
                    }
                }
                let Some((k, at)) = next.filter(|(k, at)| open_at(*k, *at) && run.insert(*k))
                else {
                    break;
                };
                (here, out) = (k, 1 - at);
            }
        }
        (run, closed)
    }

    /// The parts of the stretches `run` along which the border of `cut.0` is open, each with its curve.
    fn open_parts(
        &self,
        kept: &Kept,
        far: &Far,
        cut: (usize, usize),
        run: &BTreeSet<usize>,
    ) -> Vec<(usize, [f64; 2])> {
        let of = run
            .iter()
            .filter_map(|i| Some((*i, self.measured.get(*i)?.shared)));
        of.flat_map(|(i, shared)| {
            let open = self.open_beside(kept, far, cut, i);
            open.into_iter().map(move |span| (shared, span))
        })
        .collect()
    }

    /// The middle of the longest part of these parts of curves that is on one curve, in one piece: of a
    /// closed curve they may be its start and its end, with all between them left out.
    fn middle(mut spans: Vec<(usize, [f64; 2])>, shared: &[Shared]) -> Option<OnCurve> {
        spans.sort_by(|(i, [a, _]), (j, [b, _])| i.cmp(j).then(a.total_cmp(b)));
        let mut pieces: Vec<(usize, [f64; 2])> = Vec::new();
        for (of, [a, b]) in spans {
            match pieces.last_mut() {
                Some((last, [_, end])) if *last == of && a <= *end => *end = end.max(b),
                _ => pieces.push((of, [a, b])),
            }
        }
        let long = |(of, span): &(usize, [f64; 2])| {
            let on = shared.get(*of).map(|s| s.run(0, *span).on);
            on.map_or(0.0, |on| length(&on))
        };
        let longest = pieces.iter().max_by(|a, b| long(a).total_cmp(&long(b)));
        longest.map(|(of, [a, b])| (*of, 0.5 * (a + b)))
    }

    /// What `met` leaves for the user to know: where a joint was asked for and stays open. That one
    /// sheet goes on past the end of another that it is cut along is not such a place.
    #[must_use]
    pub fn left(&self, met: &Contacts, shared: &[Shared]) -> Vec<Left> {
        let kept = self.kept(met);
        let (far, contacts) = (self.far(&kept), self.contacts(&kept));
        let mut left: Vec<Left> = Vec::new();
        for cut in &met.cuts {
            let of = [cut.0, cut.1];
            let mut open: Vec<BTreeSet<usize>> = Vec::new();
            for i in 0..self.stretches.len() {
                if open.iter().any(|run| run.contains(&i))
                    || self.closed(&kept, &far, *cut, i) != Some(false)
                {
                    continue;
                }
                let (run, hole) = self.hole(&kept, &far, *cut, i);
                if hole && contacts.contains_key(cut) {
                    let parts = self.open_parts(&kept, &far, *cut, &run);
                    left.extend(Self::middle(parts, shared).map(|p| Left::Open(of, p)));
                }
                open.push(run);
            }
            if !contacts.contains_key(cut) {
                let all = open.into_iter().flatten().collect();
                let parts = self.open_parts(&kept, &far, *cut, &all);
                left.extend(Self::middle(parts, shared).map(|p| Left::Open(of, p)));
            }
        }
        let mut ends: BTreeMap<[usize; 2], OnCurve> = BTreeMap::new();
        for (s, m) in self.stretches.iter().zip(&self.measured) {
            for (which, x) in s.on.iter().enumerate() {
                let Some(y) = s.on.get(1 - which) else {
                    continue;
                };
                if !kept.cut_along(x, y) || !kept.comes(y) {
                    continue;
                }
                for (t, end) in m.span.iter().zip(&m.ends) {
                    // The other sheet goes on where this one can't.
                    let next = end.next.and_then(|(k, _)| self.stretches.get(k));
                    let theirs = next.map(|n| n.on.iter().filter(|z| z.sheet == y.sheet));
                    if theirs.is_some_and(|mut z| !z.any(|z| kept.comes(z))) {
                        continue;
                    }
                    let spent = end.spent.get(which).into_iter().flatten();
                    for edge in spent.filter(|e| x.beyond.contains(e)) {
                        ends.entry([x.sheet, *edge]).or_insert((m.shared, *t));
                    }
                }
            }
        }
        left.extend(ends.into_iter().map(|(of, p)| Left::Ends(of, p)));
        let anywhere: Vec<BTreeSet<usize>> = self
            .cells
            .iter()
            .enumerate()
            .map(|(i, c)| c.staying(|_| true, |z| met.cuts.contains(&(i, z))))
            .collect();
        // By the two sheets, the smallest gap between them, how long the stretch is, and its place.
        let mut apart: BTreeMap<[usize; 2], (f64, f64, OnCurve)> = BTreeMap::new();
        for (s, m) in self.stretches.iter().zip(&self.measured) {
            let [a, b] = &s.on;
            let met_already =
                met.cuts.contains(&(a.sheet, b.sheet)) || met.cuts.contains(&(b.sheet, a.sheet));
            let reached = |x: &Standing| {
                let cells = anywhere.get(x.sheet);
                !x.beyond.contains(&NEVER) && cells.is_some_and(|c| !c.is_disjoint(&x.cells))
            };
            // One sheet would cut the other here with a part that goes, and can't be brought there. The
            // other may stop short of this place itself, at a side that heads to the first.
            let heads = |x: &Standing| {
                !x.beyond.is_empty() && x.beyond.iter().all(|k| x.heads.contains_key(k))
            };
            let passed = |x: &Standing, y: &Standing| {
                let there = kept.stays(x) || heads(x) && reached(x);
                met.passed.contains(&(x.sheet, y.sheet)) && there && !kept.comes(y)
            };
            let both = !met_already && reached(a) && reached(b);
            if !s.near || !(both || passed(a, b) || passed(b, a)) {
                continue;
            }
            let long = m.lines.first().map_or(0.0, |l| length(&l.on));
            let here = (s.gap, long, m.near_place());
            let first = apart.entry([a.sheet, b.sheet]).or_insert(here);
            // Of several as near, the longest, whichever way the curve runs.
            let as_near = (here.0 - first.0).abs() <= 1e-9 * (1.0 + first.0);
            if as_near && here.1 > first.1 || !as_near && here.0 < first.0 {
                *first = here;
            }
        }
        left.extend(apart.into_iter().map(|(of, (.., p))| Left::Apart(of, p)));
        left
    }
}

#[cfg(test)]
#[path = "sheet_stretches_tests.rs"]
mod tests;
