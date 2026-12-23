//! The curves the sheets of a list share, taken apart into the [`Stretch`]es
//! [`super::sheet_contacts::settle`] decides on, and what its decision asks of each sheet: how far
//! each side is continued ([`Taken::lengths`]), and what stays open ([`Taken::open`]).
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
use super::sheet_contacts::{Contacts, Standing, Stretch};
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
/// The side no sheet is continued at: what lies beyond it is out of reach.
const NEVER: usize = usize::MAX;

/// An edge of a face, laid out in the face's chart.
#[derive(Debug, Clone)]
pub struct Side {
    /// The edge: one number for it in every chart of the sheet that has it.
    pub edge: usize,
    /// Its polyline, the way the outline runs, with the face on its left.
    pub line: Vec<Place>,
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
    /// The holes. Nothing is continued into one.
    pub holes: Vec<Vec<Place>>,
}

/// A sheet of the list, laid out.
#[derive(Debug, Clone, Default)]
pub struct Laid {
    /// Its surfaces.
    pub charts: Vec<Chart>,
    /// The points to keep: each the chart it is in, and its place there.
    pub keep: Vec<(usize, Place)>,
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
}

/// How far beyond sides of a sheet something lies, by edge.
type Past = BTreeMap<usize, f64>;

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
    /// Whether it ends where a sheet may be continued no farther.
    runs_out: bool,
}

impl Measured {
    /// Half way along it.
    fn middle(&self) -> OnCurve {
        (self.shared, 0.5 * (self.span[0] + self.span[1]))
    }

    /// Its end farther from where it is nearest to its sheets.
    fn far_end(&self) -> OnCurve {
        let ([a, b], near) = (self.span, self.nearest.0);
        (self.shared, if near - a > b - near { a } else { b })
    }
}

/// The stretches of a list, and where each lies.
#[derive(Debug, Clone, Default)]
pub struct Taken {
    /// What [`super::sheet_contacts::settle`] takes.
    pub stretches: Vec<Stretch>,
    measured: Vec<Measured>,
    /// By sheet and edge, how far the sheet runs back from that side.
    behind: BTreeMap<(usize, usize), f64>,
    /// By sheet, how near two places are one.
    near: Vec<f64>,
}

/// A place on a shared curve: the curve's place in the list, and the part of the polyline (whole
/// part) with the fraction of it.
pub type OnCurve = (usize, f64);

/// Something a decision leaves for the user to know.
#[derive(Debug, Clone, PartialEq)]
pub enum Left {
    /// The first sheet is cut along the second's surface here, and the second does not come to it.
    Open([usize; 2], OnCurve),
    /// The two would meet here, within the length of both, and are left as they are.
    Apart([usize; 2], OnCurve),
    /// The sheet is cut here past its side (the edge), whose surface runs on no farther.
    Ends([usize; 2], OnCurve),
}

fn dist(a: Place, b: Place) -> f64 {
    let d = sub2(a, b);
    dot2(d, d).sqrt()
}

fn between(a: Place, b: Place, t: f64) -> Place {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

/// The parts of a polyline.
fn parts(line: &[Place]) -> impl Iterator<Item = (Place, Place)> + '_ {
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
fn length(line: &[Place]) -> f64 {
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

fn unit(d: Place) -> Place {
    let l = dot2(d, d).sqrt();
    if l > 0.0 {
        [d[0] / l, d[1] / l]
    } else {
        [0.0; 2]
    }
}

/// Where two segments, `b` carried on without end past the ends `ends` says, cross: the fraction
/// of `a`. Parallel ones do not.
fn crossing(a: (Place, Place), b: (Place, Place), ends: [bool; 2]) -> Option<f64> {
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
struct Foot {
    /// How far the point lies outside the side; negative on the face's side of it.
    out: f64,
    /// The side's direction there.
    along: Place,
    /// The place itself.
    at: Place,
}

impl Side {
    /// The farthest a sheet of size `size` is continued past it.
    fn most(&self, size: f64) -> f64 {
        self.limit.min(FARTHEST * size)
    }

    /// Whether it comes back to its start: it is the whole outline, and has no ends to carry on.
    fn is_ring(&self) -> bool {
        match (self.line.first(), self.line.last()) {
            (Some(a), Some(b)) => dist(*a, *b) <= 1e-9 * length(&self.line),
            _ => false,
        }
    }

    /// Its parts, each with the ends at which it is carried on.
    fn carried(&self) -> impl Iterator<Item = ((Place, Place), [bool; 2])> + '_ {
        let (ring, last) = (self.is_ring(), self.line.len().saturating_sub(2));
        parts(&self.line)
            .enumerate()
            .map(move |(i, p)| (p, [i == 0 && !ring, i == last && !ring]))
    }

    fn foot(&self, p: Place) -> Foot {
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

    /// The place half way along it.
    fn middle(&self) -> Place {
        let mut left = 0.5 * length(&self.line);
        for (a, b) in parts(&self.line) {
            let l = dist(a, b);
            if left <= l && l > 0.0 {
                return between(a, b, left / l);
            }
            left -= l;
        }
        self.line.last().copied().unwrap_or([0.0; 2])
    }
}

impl Chart {
    fn rings(&self) -> Vec<Vec<Place>> {
        let ring = self.outline.iter().flat_map(|s| s.line.iter().copied());
        std::iter::once(ring.collect())
            .chain(self.holes.iter().cloned())
            .collect()
    }

    /// Whether a place lies within the outline, away from every side of it.
    fn holds(&self, p: Place, near: f64) -> bool {
        let clear = |s: &Side| s.apart(p) > near;
        point_in_polygon_2d(&self.rings(), p, near) == PolyClass::Inside
            && self.outline.iter().all(clear)
    }

    /// How far the sheet's own surface runs back from the side `side`: what it may be continued by.
    fn behind(&self, side: &Side) -> f64 {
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
    fn beyond(&self, p: Place, near: f64) -> Option<Vec<usize>> {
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
}

/// The chains of `shared` that end within the sheet `sheet` as drawn: the surface they are shared
/// with ends there, so they do not go through it. An end where another piece of its chain goes on
/// is none.
fn stops(sheet: usize, laid: &Laid, shared: &[Shared]) -> BTreeSet<(usize, usize)> {
    let mut ends = Vec::new();
    for s in shared {
        let Some(mine) = s.which(sheet) else { continue };
        let other = s.sheets.iter().copied().find(|x| *x != sheet);
        let line = s.on(mine);
        let of = other.zip(s.charts.get(mine).copied());
        if let (Some((other, chart)), Some(a), Some(b)) = (of, line.first(), line.last()) {
            ends.push(((other, s.chain), chart, *a));
            ends.push(((other, s.chain), chart, *b));
        }
    }
    let goes_on = |i: usize| {
        let Some((of, chart, p)) = ends.get(i) else {
            return false;
        };
        let mut others = ends.iter().enumerate().filter(|(j, _)| *j != i);
        others.any(|(_, e)| e.0 == *of && e.1 == *chart && dist(e.2, *p) <= 10.0 * laid.near)
    };
    let stop = ends.iter().enumerate().filter(|(i, (_, chart, p))| {
        let c = laid.charts.get(*chart);
        c.is_some_and(|c| c.holds(*p, laid.near)) && !goes_on(*i)
    });
    stop.map(|(_, (of, ..))| *of).collect()
}

impl Read<'_> {
    /// Straight ways inside the sheet from the place `keep` to `to`, over the edges its charts share.
    fn way(&self, keep: (usize, Place), to: (usize, Place)) -> Vec<(usize, Place, Place)> {
        let mut from: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        let mut next = vec![keep.0];
        while let (Some(c), false) = (next.pop(), from.contains_key(&to.0)) {
            let shared = self.laid.charts.get(c).into_iter().flat_map(|x| &x.outline);
            for side in shared.filter(|s| !s.free) {
                let joins = |d: &(usize, &Chart)| {
                    d.0 != c && d.1.outline.iter().any(|s| s.edge == side.edge)
                };
                for (d, _) in self.laid.charts.iter().enumerate().filter(joins) {
                    if d != keep.0 && !from.contains_key(&d) {
                        from.insert(d, (c, side.edge));
                        next.push(d);
                    }
                }
            }
        }
        let middle = |c: usize, edge: usize| {
            let chart = self.laid.charts.get(c)?;
            let side = chart.outline.iter().find(|s| s.edge == edge)?;
            Some(side.middle())
        };
        let (mut way, mut end) = (Vec::new(), to);
        while end.0 != keep.0 {
            let Some((c, edge)) = from.get(&end.0).copied() else {
                return way;
            };
            let (Some(here), Some(there)) = (middle(end.0, edge), middle(c, edge)) else {
                return way;
            };
            way.push((end.0, here, end.1));
            end = (c, there);
        }
        way.push((keep.0, keep.1, end.1));
        way
    }
}

/// Whether the straight way from `a` to `b` crosses a polyline an odd number of times. A line met
/// at one of its corners counts once.
fn crosses(line: &[Place], a: Place, b: Place) -> bool {
    let d = sub2(b, a);
    let over = |p: Place| cross2(d, sub2(p, a)) >= 0.0;
    let mut odd = false;
    for (p, q) in parts(line) {
        if over(p) != over(q) {
            let t = crossing((a, b), (p, q), [true, true]);
            odd ^= t.is_some();
        }
    }
    odd
}

impl Shared {
    /// The place `t` along it, in the chart of the first or the second of its sheets.
    #[must_use]
    pub fn place(&self, which: usize, t: f64) -> Place {
        at(&self.on(which), t)
    }

    /// Its polyline in the chart of the first or the second of its sheets.
    fn on(&self, which: usize) -> Vec<Place> {
        let of = |p: &[Place; 2]| p.get(which).copied();
        self.line.iter().filter_map(of).collect()
    }

    /// Which of its sheets `sheet` is.
    fn which(&self, sheet: usize) -> Option<usize> {
        self.sheets.iter().position(|s| *s == sheet)
    }
}

/// Where a curve (`line`, in `chart`) crosses a side of the sheet, the limit of one, or a hole.
fn crossings_of_sides(read: &Read, chart: usize, line: &[Place], found: &mut Vec<f64>) {
    let (Some(c), Some(behind)) = (read.laid.charts.get(chart), read.behind.get(chart)) else {
        return;
    };
    for (i, part) in parts(line).enumerate() {
        let edges = c.holes.iter().flat_map(|h| parts(h));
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
) -> Option<Stand> {
    let s = shared.get(of)?;
    let (sheet, chart) = (*s.sheets.get(which)?, *s.charts.get(which)?);
    let read = reads.get(sheet)?;
    let (c, behind) = (read.laid.charts.get(chart)?, read.behind.get(chart)?);
    let line = s.on(which);
    let p = at(&line, 0.5 * (span[0] + span[1]));
    let other = s.sheets.iter().copied().find(|x| *x != sheet)?;
    let mut out = Stand {
        standing: Standing {
            sheet,
            ends_within: read.stops.contains(&(other, s.chain)),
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
            let on: Vec<Place> = within.chain(span).map(|t| at(&line, t)).collect();
            for i in sides {
                let (Some(side), Some(behind)) = (c.outline.get(i), behind.get(i)) else {
                    continue;
                };
                let foot = side.foot(p);
                let far = on.iter().map(|q| side.foot(*q).out);
                out.standing.beyond.insert(side.edge);
                // Asked where the curve comes nearest to the side: that is where it is reached.
                let (t, at_side) = nearest_to(side, &line, span);
                if dot2(at_side.along, along(&line, t)).abs() > ACROSS {
                    out.standing.heads.insert(side.edge);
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
    for keep in &read.laid.keep {
        let ways = read.way(*keep, (chart, p));
        // Which curves of which sheet lie between, each counted over all the charts it runs through.
        let mut odd: BTreeSet<(usize, usize)> = BTreeSet::new();
        for z in shared {
            let Some(mine) = z.which(sheet) else { continue };
            let other = z.sheets.iter().copied().find(|x| *x != sheet)?;
            let itself = z.sheets == s.sheets && z.chain == s.chain;
            if itself || read.stops.contains(&(other, z.chain)) {
                continue;
            }
            let theirs = z.on(mine);
            // Two curves through one line are told apart no nearer than both are known.
            let near = read.laid.near.max(s.within + z.within);
            for (c, a, b) in ways.iter().filter(|w| z.charts.get(mine) == Some(&w.0)) {
                // A curve through the point to keep, or along the stretch itself, as where three
                // sheets meet in one line, has neither of them on its other side.
                let through = |of: usize, q: Place, end: (usize, Place)| {
                    (of, q) == end && off(&theirs, q) <= near
                };
                let on_it = through(*c, *a, *keep) || through(*c, *b, (chart, p));
                if !on_it && crosses(&theirs, *a, *b) && !odd.remove(&(other, z.chain)) {
                    odd.insert((other, z.chain));
                }
            }
        }
        out.standing
            .parted_by
            .push(odd.iter().map(|o| o.0).collect());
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
    let reads: Vec<Read> = laid
        .iter()
        .enumerate()
        .map(|(i, x)| Read {
            laid: x,
            behind: behind(x),
            stops: stops(i, x, shared),
        })
        .collect();
    let mut taken = Taken {
        near: laid.iter().map(|x| x.near).collect(),
        ..Taken::default()
    };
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
    for (of, s) in shared.iter().enumerate() {
        poll()?;
        let mut splits = vec![0.0, s.line.len().saturating_sub(1) as f64];
        let mut near = 0.0_f64;
        for (which, (sheet, chart)) in s.sheets.iter().zip(&s.charts).enumerate() {
            let Some(read) = reads.get(*sheet) else {
                continue;
            };
            near = near.max(read.laid.near);
            let line = s.on(which);
            crossings_of_sides(read, *chart, &line, &mut splits);
            for (k, z) in shared.iter().enumerate() {
                let Some(mine) = z.which(*sheet) else {
                    continue;
                };
                if k == of || z.charts.get(mine) != Some(chart) {
                    continue;
                }
                let theirs = z.on(mine);
                for (i, part) in parts(&line).enumerate() {
                    let on = parts(&theirs).filter_map(|t| crossing(part, t, [false, false]));
                    splits.extend(on.map(|t| i as f64 + t));
                }
            }
        }
        splits.sort_by(f64::total_cmp);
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
        let mut start = 0.0;
        for end in splits {
            // Shorter than this is one place: the next split decides.
            if long(start, end) <= 10.0 * near {
                continue;
            }
            let span = [start, end];
            start = end;
            let (Some(a), Some(b)) = (
                stands(&reads, shared, of, 0, span),
                stands(&reads, shared, of, 1, span),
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
                gap: nearest.1,
                on: [a.standing, b.standing],
            });
            taken.measured.push(Measured {
                shared: of,
                span,
                nearest,
                past: [a.past, b.past],
                runs_out: false,
            });
        }
        taken.mark_run_out(from, goes_on(laid, shared, of));
    }
    // Two that touch as they are drawn go no farther to each other than they are long.
    let of = |s: &Stretch| [s.on[0].sheet, s.on[1].sheet];
    let drawn = |s: &&Stretch| s.on.iter().all(|x| x.beyond.is_empty());
    let touch: BTreeSet<[usize; 2]> = taken.stretches.iter().filter(drawn).map(of).collect();
    for s in &mut taken.stretches {
        s.wide &= !touch.contains(&of(s));
    }
    Ok(taken)
}

/// Whether the curve `shared[of]` goes on at its start and at its end: another piece of its chain,
/// or its own other end, is there on one of the two sheets. On the other it may be parted, where
/// that is closed all round or goes over to its next surface.
fn goes_on(laid: &[Laid], shared: &[Shared], of: usize) -> [bool; 2] {
    let Some(s) = shared.get(of) else {
        return [false; 2];
    };
    let ends = |z: &Shared| [z.line.first().copied(), z.line.last().copied()];
    let size = s.sheets.iter().filter_map(|i| laid.get(*i)).map(|x| x.size);
    let near = 2e-4 * size.fold(f64::INFINITY, f64::min);
    let mine = ends(s);
    let mut found = [false; 2];
    for (here, found) in found.iter_mut().enumerate() {
        let Some(p) = mine.get(here).copied().flatten() else {
            continue;
        };
        let same = |z: &&Shared| z.sheets == s.sheets && z.chain == s.chain;
        let chain = shared.iter().enumerate();
        *found = chain.filter(|(_, z)| same(z)).any(|(k, z)| {
            let theirs = ends(z).into_iter().enumerate();
            let theirs = theirs.filter(|(there, _)| k != of || *there != here);
            theirs.filter_map(|(_, q)| q).any(|q| {
                let mut on = p.iter().zip(&q).zip(s.charts.iter().zip(&z.charts));
                on.any(|((a, b), (c, d))| c == d && dist(*a, *b) <= near)
            })
        });
    }
    found
}

/// Of a stretch a sheet is cut along: what it is to that sheet, what to the one that cuts it, its
/// measures, and how far beyond the first one's sides it goes.
type Cut<'a> = (&'a Standing, &'a Standing, &'a Measured, &'a Past);

/// Whether a stretch is on what stays of a sheet: all sides it is beyond are continued, and no cut
/// parts it from one of the points to keep.
fn stays(x: &Standing, met: &Contacts) -> bool {
    let reached = x
        .beyond
        .iter()
        .all(|k| met.continued.contains(&(x.sheet, *k)));
    let mut kept = x.parted_by.iter();
    reached && kept.any(|by| by.iter().all(|z| !met.cuts.contains(&(x.sheet, *z))))
}

/// Whether a stretch is on the sheet as drawn, or on what stays of it.
fn comes(y: &Standing, met: &Contacts) -> bool {
    y.beyond.is_empty() || stays(y, met)
}

/// Whether the sheet `x` is cut by `y` along a stretch that is this to it.
fn cut_along(x: &Standing, y: &Standing, met: &Contacts) -> bool {
    met.cuts.contains(&(x.sheet, y.sheet)) && !x.ends_within && stays(x, met)
}

impl Taken {
    /// Notes which of the stretches from `from` on, those of one curve, end where a sheet may be
    /// continued no farther: at the curve's end, unless it goes on there (`ends`: at its start and
    /// its end), or beside one out of reach.
    fn mark_run_out(&mut self, from: usize, ends: [bool; 2]) {
        let never = |s: &Stretch| s.on.iter().any(|x| x.beyond.contains(&NEVER));
        let out: Vec<bool> = self.stretches.iter().skip(from).map(never).collect();
        for (i, m) in self.measured.iter_mut().skip(from).enumerate() {
            let before = i.checked_sub(1).and_then(|k| out.get(k)).copied();
            let after = out.get(i + 1).copied();
            m.runs_out = before.unwrap_or(!ends[0]) || after.unwrap_or(!ends[1]);
        }
    }

    /// The stretches a sheet is cut along, with what each is to it and to the sheet that cuts it.
    fn cut<'a>(&'a self, met: &'a Contacts) -> impl Iterator<Item = Cut<'a>> {
        let all = self.stretches.iter().zip(&self.measured);
        all.flat_map(|(s, m)| {
            let ([a, b], [p, q]) = (&s.on, &m.past);
            [(a, b, m, p), (b, a, m, q)]
        })
        .filter(|(x, y, ..)| cut_along(x, y, met))
    }

    /// The sheets with a piece that no cut closes all round.
    #[must_use]
    pub fn unclosed(&self, met: &Contacts) -> BTreeSet<usize> {
        let runs_out = self
            .cut(met)
            .filter(|(x, _, m, _)| m.runs_out && !x.beyond.is_empty());
        runs_out.map(|(x, ..)| x.sheet).collect()
    }

    /// Where each two sheets that `met` brings to each other come nearest, and how far beyond their
    /// sides that is; by the sheet that is cut and the one that cuts it.
    fn contacts(&self, met: &Contacts) -> BTreeMap<(usize, usize), (OnCurve, f64)> {
        let mut found: BTreeMap<(usize, usize), (OnCurve, f64)> = BTreeMap::new();
        for (x, y, m, _) in self.cut(met).filter(|(_, y, ..)| comes(y, met)) {
            let (place, by) = m.nearest;
            let here = ((m.shared, place), by);
            let first = found.entry((x.sheet, y.sheet)).or_insert(here);
            if by < first.1 {
                *first = here;
            }
        }
        found
    }

    /// The places that a continued sheet must reach, by sheet: one on each stretch, or, of a sheet
    /// no cut closes, where it comes nearest to each it meets.
    #[must_use]
    pub fn needed(&self, met: &Contacts) -> Vec<(usize, OnCurve)> {
        let (unclosed, contacts) = (self.unclosed(met), self.contacts(met));
        let mut out = Vec::new();
        for (x, y, m, _) in self.cut(met).filter(|(_, y, ..)| comes(y, met)) {
            for z in [x, y] {
                if z.beyond.is_empty() || !stays(z, met) {
                    continue;
                }
                let nearest = contacts.get(&(x.sheet, y.sheet)).map(|c| c.0);
                let place = nearest.filter(|_| unclosed.contains(&z.sheet));
                out.push((z.sheet, place.unwrap_or_else(|| m.middle())));
            }
        }
        out
    }

    /// How far each side `met` continues has to go, by sheet and edge: as far as the piece that
    /// stays reaches. A piece no cut closes goes along what it meets no farther than it is long,
    /// or than it has to come to it.
    #[must_use]
    pub fn lengths(&self, met: &Contacts) -> BTreeMap<(usize, usize), f64> {
        let (unclosed, contacts) = (self.unclosed(met), self.contacts(met));
        let mut far: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        let mut least: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for (x, y, m, past) in self.cut(met) {
            let meets = comes(y, met);
            let mut goes = |sheet: usize, past: &Past| {
                let gap = contacts.get(&(x.sheet, y.sheet)).filter(|_| meets);
                for (edge, by) in past {
                    for (to, by) in [(&mut far, *by), (&mut least, gap.map_or(0.0, |c| c.1))] {
                        let most = to.entry((sheet, *edge)).or_insert(0.0);
                        *most = most.max(by);
                    }
                }
            };
            if meets || !unclosed.contains(&x.sheet) {
                goes(x.sheet, past);
            }
            // What cuts it comes to it, also where it is not cut itself.
            if let (true, [p, q]) = (meets, &m.past) {
                goes(y.sheet, if std::ptr::eq(p, past) { q } else { p });
            }
        }
        for (of, by) in far.iter_mut().filter(|(of, _)| unclosed.contains(&of.0)) {
            let at = |by: &BTreeMap<(usize, usize), f64>| by.get(of).copied().unwrap_or(0.0);
            *by = by.min(at(&self.behind).max(at(&least)));
        }
        far
    }

    /// [`Taken::lengths`], a little more where cuts close all the sheet `laid` gains, so that they
    /// run right across it; never as far as where the sides next to it come together.
    #[must_use]
    pub fn roomy(&self, met: &Contacts, laid: &[Laid]) -> BTreeMap<(usize, usize), f64> {
        let (mut far, unclosed) = (self.lengths(met), self.unclosed(met));
        let needed = far.clone();
        for ((i, edge), by) in far.iter_mut().filter(|((i, _), _)| !unclosed.contains(i)) {
            let Some(sheet) = laid.get(*i) else { continue };
            let lengths = |e: usize| needed.get(&(*i, e)).copied().unwrap_or(0.0);
            let mut most = f64::INFINITY;
            for c in &sheet.charts {
                let of = c
                    .outline
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.edge == *edge);
                most = of.map(|(k, _)| c.narrows(k, &lengths)).fold(most, f64::min);
            }
            let room = ROOM[0] * *by + ROOM[1] * sheet.size;
            *by += room.min(0.5 * (most - *by).max(0.0));
        }
        far
    }

    /// What `met` leaves open or apart: every open part of a border, each named once by its
    /// first stretch, and for two sheets left apart where they are nearest.
    #[must_use]
    pub fn left(&self, met: &Contacts) -> Vec<Left> {
        let mut open: Vec<Left> = Vec::new();
        // The stretch before, where it was open too: one part of the border runs on over both.
        let mut before: BTreeMap<[usize; 2], (usize, usize)> = BTreeMap::new();
        let (far, unclosed) = (self.lengths(met), self.unclosed(met));
        // Whether a piece no cut closes ends before the stretch does.
        let ends_before = |z: &Standing, past: &Past| {
            // A stretch is split `near` past the length, which is as good as at it.
            let near = self.near.get(z.sheet).copied().unwrap_or(0.0);
            let short = |(e, by): (&usize, &f64)| {
                let most = far.get(&(z.sheet, *e));
                most.is_some_and(|f| *by > f * (1.0 + 1e-9) + 2.0 * near)
            };
            unclosed.contains(&z.sheet) && past.iter().any(short)
        };
        for (i, (s, m)) in self.stretches.iter().zip(&self.measured).enumerate() {
            let ([a, b], [p, q]) = (&s.on, &m.past);
            for (x, y, mine, theirs) in [(a, b, p, q), (b, a, q, p)] {
                // Along a third sheet's edge the border is closed by nobody but `y`.
                if !cut_along(x, y, met) {
                    continue;
                }
                let place = if !comes(y, met) {
                    m.middle()
                } else if ends_before(y, theirs) && !ends_before(x, mine) {
                    m.far_end()
                } else {
                    continue;
                };
                let of = [x.sheet, y.sheet];
                if before.insert(of, (m.shared, i + 1)) != Some((m.shared, i)) {
                    open.push(Left::Open(of, place));
                }
            }
        }
        let mut ends: BTreeMap<[usize; 2], OnCurve> = BTreeMap::new();
        for (x, _, m, past) in self.cut(met).filter(|(_, _, m, _)| m.runs_out) {
            for edge in past.keys() {
                ends.entry([x.sheet, *edge]).or_insert_with(|| m.middle());
            }
        }
        open.extend(ends.into_iter().map(|(of, p)| Left::Ends(of, p)));
        let mut apart: BTreeMap<[usize; 2], (f64, OnCurve)> = BTreeMap::new();
        for (s, m) in self.stretches.iter().zip(&self.measured) {
            let [a, b] = &s.on;
            let met_already =
                met.cuts.contains(&(a.sheet, b.sheet)) || met.cuts.contains(&(b.sheet, a.sheet));
            let reached = |x: &Standing| {
                let mut kept = x.parted_by.iter();
                !x.beyond.contains(&NEVER)
                    && kept.any(|by| by.iter().all(|z| !met.cuts.contains(&(x.sheet, *z))))
            };
            if met_already || !s.near || !reached(a) || !reached(b) {
                continue;
            }
            let here = (s.gap, (m.shared, m.nearest.0));
            let first = apart.entry([a.sheet, b.sheet]).or_insert(here);
            if here.0 < first.0 {
                *first = here;
            }
        }
        open.extend(apart.into_iter().map(|(of, (_, p))| Left::Apart(of, p)));
        open
    }
}

#[cfg(test)]
#[path = "sheet_stretches_tests.rs"]
mod tests;
