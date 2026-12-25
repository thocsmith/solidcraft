//! What the lines of a sheet's layout part it into: its [`Cells`], from which
//! [`super::sheet_contacts`] reads what hangs together with a point to keep.
//!
//! The lines are the outline and the holes of each chart, each side carried on straight past both
//! its ends (that is how far continuing the sheet at the next side goes), and every curve the sheet
//! shares with another. They are joined into a net without crossings ([`Net`]), and a constrained
//! triangulation of that is filled from line to line. Lines nearer to each other than they are known
//! become one there, so that three sheets through one line leave no sliver between two of them. A
//! curve is as long as the cut along it: a sheet on one surface cuts straight on past its own end
//! ([`Shared::past`]). A curve that ends inside the sheet all the same parts nothing by itself; one
//! round a hole or a closed sheet parts it only if it is closed too. One that ends where the sheet's
//! surface does, as a cylinder opposite an arc's middle, parts all there is: nothing leads round that
//! end. Where the other sheet has gone over to its next surface, the curve is
//! its surface's alone, and parts nothing either ([`Away`]).
//!
//! The charts of a sheet join along the edges they share, at a hole too, and a chart that is closed all round with
//! itself, along its seam: also past the ends of that edge, where both are continued.

use std::collections::{BTreeMap, BTreeSet};

use spade::{ConstrainedDelaunayTriangulation, Point2, PositionInTriangulation, Triangulation};

use super::planar_disjoint::{cross2, dot2, sub2};
use super::sheet_contacts::{Cell, Cells};
use super::sheet_stretches::{between, crossing, dist, length, parts, unit};
use super::sheet_stretches::{Chart, CurveEnd, Laid, Place, Shared, Side};
use crate::error::{Failure, Reason, Result};

const OP: &str = "query::sheet_cells";
/// The part of a shared edge two cells must have in common to hang together over it: where a curve
/// crosses the edge is not known better in two charts at once.
const JOINED: f64 = 1e-3;

/// What a line of the layout is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    /// A shared curve, by its place in the list of them, measured as [`super::sheet_stretches::OnCurve`].
    Curve(usize),
    /// A side of the outline or of a hole, by its place in [`Chart::sides`], measured along its
    /// edge ([`Side::at`]).
    Side(usize),
    /// The frame round everything.
    Frame,
}

/// A line along a part of the net, and its measure at the part's two ends.
#[derive(Debug, Clone, Copy)]
struct Mark {
    line: Line,
    at: [f64; 2],
}

/// A part of the net, by its two nodes, and the lines that run along it.
type Part = ((usize, usize), Vec<Mark>);

/// Lines joined into straight parts that meet only at their ends.
///
/// Nodes are more than two `near` apart, and no part passes within `near` of a node that isn't its
/// end. A part that would is led over that node; two that cross are led over the node nearest to the
/// crossing, or a new one there. Every such step replaces a part by two shorter ones, and there is
/// room for only so many nodes, so it ends.
struct Net {
    near: f64,
    nodes: Vec<Place>,
    parts: BTreeMap<(usize, usize), Vec<Mark>>,
    todo: Vec<Part>,
}

impl Net {
    fn new(near: f64) -> Self {
        Net {
            near,
            nodes: Vec::new(),
            parts: BTreeMap::new(),
            todo: Vec::new(),
        }
    }

    fn at(&self, node: usize) -> Place {
        self.nodes.get(node).copied().unwrap_or([0.0; 2])
    }

    /// Whether the part `a` to `b` passes within `near` of `p`, beside its ends.
    fn passes(&self, (a, b): (usize, usize), p: Place) -> bool {
        let (a, b, by) = (self.at(a), self.at(b), self.near);
        let clear = |i: usize| {
            let (a, b, p) = (a.get(i), b.get(i), p.get(i));
            let (Some(a), Some(b), Some(p)) = (a, b, p) else {
                return true;
            };
            *p < a.min(*b) - by || *p > a.max(*b) + by
        };
        if clear(0) || clear(1) {
            return false;
        }
        let (d, off) = (sub2(b, a), sub2(p, a));
        let (long, along) = (dot2(d, d), dot2(off, d));
        along > 0.0 && along < long && cross2(d, off).abs() <= by * long.sqrt()
    }

    /// The node at `p`: the nearest within two `near`, or a new one.
    fn node(&mut self, p: Place) -> usize {
        let near = (0..self.nodes.len())
            .map(|i| (dist(self.at(i), p), i))
            .filter(|(d, _)| *d <= 2.0 * self.near)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, found)) = near {
            return found;
        }
        let new = self.nodes.len();
        let beside = self.parts.keys().copied();
        let beside: Vec<_> = beside.filter(|of| self.passes(*of, p)).collect();
        for of in beside {
            if let Some(marks) = self.parts.remove(&of) {
                self.todo.push((of, marks));
            }
        }
        self.nodes.push(p);
        new
    }

    /// The two halves of a part led over the node `over`.
    fn led(&self, ((a, b), marks): Part, over: usize) -> [Part; 2] {
        let (from, to) = (self.at(a), self.at(b));
        let d = sub2(to, from);
        let long = dot2(d, d).max(f64::MIN_POSITIVE);
        let t = (dot2(sub2(self.at(over), from), d) / long).clamp(0.0, 1.0);
        let (mut one, mut two) = (marks.clone(), marks);
        for (x, y) in one.iter_mut().zip(&mut two) {
            let [u, v] = x.at;
            let middle = u + t * (v - u);
            x.at = [u, middle];
            y.at = [middle, v];
        }
        [((a, over), one), ((over, b), two)]
    }

    /// Adds a straight line, with its measure at both ends.
    fn add(&mut self, line: Line, ends: [(Place, f64); 2]) {
        let [a, b] = ends.map(|(p, _)| self.node(p));
        let at = ends.map(|(_, t)| t);
        self.todo.push(((a, b), vec![Mark { line, at }]));
        while let Some(((a, b), mut marks)) = self.todo.pop() {
            if a == b {
                continue;
            }
            if a > b {
                for m in &mut marks {
                    m.at.reverse();
                }
                self.todo.push(((b, a), marks));
                continue;
            }
            if let Some(known) = self.parts.get_mut(&(a, b)) {
                known.append(&mut marks);
                continue;
            }
            let ends = (a, b);
            let beside = |i: &usize| *i != a && *i != b && self.passes(ends, self.at(*i));
            if let Some(over) = (0..self.nodes.len()).find(beside) {
                let halves = self.led((ends, marks), over);
                self.todo.extend(halves);
                continue;
            }
            let Some((other, at)) = self.crossed(ends) else {
                self.parts.insert(ends, marks);
                continue;
            };
            let over = self.node(at);
            if let Some(theirs) = self.parts.remove(&other) {
                self.lead((other, theirs), over);
            }
            self.lead((ends, marks), over);
        }
    }

    fn lead(&mut self, part: Part, over: usize) {
        if part.0 .0 == over || part.0 .1 == over {
            self.todo.push(part);
        } else {
            let halves = self.led(part, over);
            self.todo.extend(halves);
        }
    }

    /// A part that crosses this one between the ends of both, and where.
    fn crossed(&self, (a, b): (usize, usize)) -> Option<((usize, usize), Place)> {
        let (p, q) = (self.at(a), self.at(b));
        self.parts.keys().find_map(|(c, d)| {
            if [a, b].contains(c) || [a, b].contains(d) {
                return None;
            }
            let (r, s) = (self.at(*c), self.at(*d));
            let apart = |i: usize| {
                let of = |x: Place| x.get(i).copied().unwrap_or(0.0);
                of(p).max(of(q)) < of(r).min(of(s)) || of(r).max(of(s)) < of(p).min(of(q))
            };
            if apart(0) || apart(1) {
                return None;
            }
            let t = crossing((p, q), (r, s), [false, false])?;
            Some(((*c, *d), between(p, q, t)))
        })
    }

    /// The net's triangles, none of which a part of it runs through.
    fn mesh(&self) -> Result<Mesh> {
        let point = |p: &Place| spade::mitigate_underflow(Point2::new(p[0], p[1]));
        let nodes = self.nodes.iter().map(point).collect();
        let parts = self.parts.keys().map(|(a, b)| [*a, *b]).collect();
        let mut crossed = false;
        let mesh = Mesh::try_bulk_load_cdt(nodes, parts, |_| crossed = true);
        match mesh {
            Ok(mesh) if !crossed => Ok(mesh),
            _ => {
                let why = "the lines of a sheet's layout could not be joined";
                Err(Failure::new(OP, Reason::Failed(why)).into_error())
            }
        }
    }
}

type Mesh = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// Where the way from `p` along `d` leaves the frame `low` to `high`, and how far that is.
fn to_frame(p: Place, d: Place, [low, high]: [Place; 2]) -> (Place, f64) {
    let ends = d.iter().zip(&p).zip(low.iter().zip(&high));
    let far = ends.filter_map(|((d, p), (low, high))| {
        let to = if *d > 0.0 { high } else { low };
        (*d != 0.0).then(|| (to - p) / d)
    });
    let t = far.fold(f64::INFINITY, f64::min);
    let t = if t.is_finite() { t.max(0.0) } else { 0.0 };
    ([p[0] + t * d[0], p[1] + t * d[1]], t)
}

/// A shared curve in one chart of a sheet: its place in the list, itself, its polyline there, and
/// where along it the other sheet is away.
struct Curve<'a> {
    of: usize,
    shared: &'a Shared,
    line: Vec<Place>,
    away: &'a [[f64; 2]],
    /// Its start and its end.
    ends: [CurveEnd; 2],
}

/// For each of a curve's two sheets, from where to where along it that sheet is not there: past an
/// edge where another of its surfaces goes on.
pub(super) type Away = [Vec<[f64; 2]>; 2];

/// The length under which two places of a sheet are one, beside these curves it shares: a curve is
/// known no better than its polyline.
pub(super) fn near<'a>(laid: &Laid, curves: impl Iterator<Item = &'a Shared>) -> f64 {
    curves.fold(laid.near, |near, s| near.max(2.0 * s.within))
}

/// Joins the lines of `chart` into a net. A curve that is one straight line parts all of the sheet:
/// it is carried on to the frame, unless it ends within the sheet (`stops`), and not past an end that
/// the next piece of it leaves from, as one of the two lines through a cone's tip does. So is any
/// other, straight out, at an end where the sheet's surface ends, and straight on at one where the cut
/// along it does ([`Shared::past`]). `poll` is asked before each curve.
fn net(
    laid: &Laid,
    chart: &Chart,
    curves: &[Curve],
    stops: &dyn Fn(&Shared) -> bool,
    poll: &mut dyn FnMut() -> Result<()>,
) -> Result<Net> {
    let near = near(laid, curves.iter().map(|c| c.shared));
    let mut frame = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    let sides = chart.outline.iter().flat_map(|s| &s.line);
    let curved = curves.iter().flat_map(|c| &c.line);
    let holes = chart.holes.iter().flatten().flat_map(|s| &s.line);
    for p in sides.chain(holes).chain(curved) {
        let [low, high] = &mut frame;
        for (x, (low, high)) in p.iter().zip(low.iter_mut().zip(high)) {
            *low = low.min(*x);
            *high = high.max(*x);
        }
    }
    let [[a, b], [c, d]] = frame;
    // Wide enough to tell what is closed from what goes on as far as the sheet may.
    let most = chart.outline.iter().map(|s| s.most(laid.size));
    let by = most.fold(0.0, f64::max) + laid.size.max(10.0 * near);
    let frame = [[a - by, b - by], [c + by, d + by]];
    let mut net = Net::new(near);
    let [[a, b], [c, d]] = frame;
    let corners = [[a, b], [c, b], [c, d], [a, d], [a, b]];
    for (p, q) in parts(&corners) {
        net.add(Line::Frame, [(p, 0.0), (q, 1.0)]);
    }
    for (i, side) in chart.sides().enumerate() {
        let on_outline = i < chart.outline.len();
        let along = |j: usize| side.at.get(j).copied().unwrap_or(0.0);
        let long = length(&side.line).max(f64::MIN_POSITIVE);
        for (j, ((p, q), ends)) in side.carried().enumerate() {
            let (s, t, d) = (along(j), along(j + 1), unit(sub2(q, p)));
            net.add(Line::Side(i), [(p, s), (q, t)]);
            // Past an end the edge is measured on in its own length.
            let on = if side.forward() { 1.0 } else { -1.0 };
            if !on_outline {
                continue;
            }
            if ends[0] {
                let (to, far) = to_frame(p, [-d[0], -d[1]], frame);
                net.add(Line::Side(i), [(to, s - on * far / long), (p, s)]);
            }
            if ends[1] {
                let (to, far) = to_frame(q, d, frame);
                net.add(Line::Side(i), [(q, t), (to, t + on * far / long)]);
            }
        }
    }
    for Curve {
        of,
        shared,
        line,
        away,
        ends: at_ends,
    } in curves
    {
        poll()?;
        for (j, (p, q)) in parts(line).enumerate() {
            // Parted where the other sheet leaves it, so that each part has it or not.
            let on = |t: &f64| *t > j as f64 && *t < (j + 1) as f64;
            let mut stops: Vec<f64> = away.iter().flatten().copied().filter(on).collect();
            stops.sort_by(f64::total_cmp);
            stops.push((j + 1) as f64);
            let mut from = (p, j as f64);
            for t in stops {
                let to = (between(p, q, t - j as f64), t);
                net.add(Line::Curve(*of), [from, to]);
                from = to;
            }
        }
        let (straight, whole) = (shared.within == 0.0, !stops(shared));
        let last = line.len() as f64 - 1.0;
        let first = parts(line).next().map(|(p, q)| (p, q, [0.0, -1.0]));
        let end = parts(&line.iter().rev().copied().collect::<Vec<_>>()).next();
        let end = end.map(|(p, q)| (p, q, [last, last + 1.0]));
        for ((runs_on, end), at_end) in shared.past.into_iter().zip([first, end]).zip(at_ends) {
            // The next piece of it goes on there, if there is one.
            if let (true, false, Some((p, q, [from, to]))) = (runs_on, at_end.joined, end) {
                let (far, _) = to_frame(p, unit(sub2(p, q)), frame);
                net.add(Line::Curve(*of), [(p, from), (far, to)]);
            }
        }
        if let (true, Some(p), Some(q)) = (whole, line.first(), line.last()) {
            let d = unit(sub2(*q, *p));
            let ends = [
                (*p, [-d[0], -d[1]], [0.0, -1.0]),
                (*q, d, [last, last + 1.0]),
            ];
            let rest = ends.into_iter().zip(at_ends).zip(shared.past);
            for (((end, d, [from, to]), at_end), _) in rest.filter(|(_, on)| !on) {
                let way = if straight {
                    (!at_end.leaves).then_some(d)
                } else {
                    chart.out_at(end, near)
                };
                if let Some(way) = way {
                    let (far, _) = to_frame(end, way, frame);
                    net.add(Line::Curve(*of), [(end, from), (far, to)]);
                }
            }
        }
    }
    Ok(net)
}

impl Chart {
    /// The way straight out of its surface at `p`, where that is within `near` of an end of it.
    fn out_at(&self, p: Place, near: f64) -> Option<Place> {
        let [low, high] = self.whole?;
        let ways = [
            (p[0] - low[0], [-1.0, 0.0]),
            (high[0] - p[0], [1.0, 0.0]),
            (p[1] - low[1], [0.0, -1.0]),
            (high[1] - p[1], [0.0, 1.0]),
        ];
        let at = ways.into_iter().filter(|(left, _)| *left <= near);
        at.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, way)| way)
    }
}

/// How far `p` is from the part `a` to `b`.
fn off(p: Place, a: Place, b: Place) -> f64 {
    let d = sub2(b, a);
    let t = dot2(sub2(p, a), d) / dot2(d, d).max(f64::MIN_POSITIVE);
    dist(p, between(a, b, t.clamp(0.0, 1.0)))
}

/// A part of an edge two charts share, as one of them has it: from where to where along the edge,
/// the cell on that chart's side of it, and the sheets that cut along it.
type Joint = ([f64; 2], usize, BTreeSet<usize>);

/// By shared curve, its parts from where to where along it, with the cells on their left and right.
pub(super) type Beside = BTreeMap<usize, Vec<([f64; 2], [Option<usize>; 2])>>;

/// The cells on the left and on the right of the curve `of` at `t` along it.
pub(super) fn cells_at(beside: &Beside, of: usize, t: f64) -> [Option<usize>; 2] {
    let away = |[a, b]: [f64; 2]| (a.min(b) - t).max(t - a.max(b)).max(0.0);
    let parts = beside.get(&of).into_iter().flatten();
    let nearest = parts.min_by(|a, b| away(a.0).total_cmp(&away(b.0)));
    nearest.map(|(_, cells)| *cells).unwrap_or_default()
}

/// The triangles of one chart, filled from line to line: the cell of each by its index, the cells
/// numbered on from `first`, and what is known of each.
fn filled(
    laid: &Laid,
    chart: &Chart,
    mesh: &Mesh,
    near: f64,
    first: usize,
) -> (BTreeMap<usize, usize>, Vec<Cell>) {
    let mut of: BTreeMap<usize, usize> = BTreeMap::new();
    let mut cells = Vec::new();
    let behind: Vec<f64> = chart.outline.iter().map(|s| chart.behind(s)).collect();
    for start in mesh.inner_faces() {
        if of.contains_key(&start.fix().index()) {
            continue;
        }
        let (mut cell, mut next) = (Cell::default(), vec![start]);
        of.insert(start.fix().index(), first + cells.len());
        // The widest triangle, should none be wide enough to tell.
        let mut widest: (f64, Option<Vec<usize>>) = (f64::NEG_INFINITY, None);
        let take = |cell: &mut Cell, sides: Option<Vec<usize>>, corners: &[Place]| {
            let Some(sides) = sides else { return };
            let sides = sides.iter();
            let sides = sides.filter_map(|i| chart.outline.get(*i).zip(behind.get(*i)));
            let sides: Vec<(&Side, &f64)> = sides.collect();
            cell.beyond
                .insert(sides.iter().map(|(s, _)| s.edge).collect());
            for (side, behind) in sides {
                let most = side.most(laid.size);
                let out = corners.iter().map(|p| side.foot(*p).out);
                let out = out.fold(f64::NEG_INFINITY, f64::max);
                if out > most + near {
                    cell.endless.insert(side.edge);
                }
                if out > most.min(*behind) + near {
                    cell.long.insert(side.edge);
                }
            }
        };
        while let Some(face) = next.pop() {
            let corners = face.positions().map(|p| [p.x, p.y]);
            let [a, b, c] = corners;
            let round = dist(a, b) + dist(b, c) + dist(c, a);
            let wide = cross2(sub2(b, a), sub2(c, a)) / round.max(f64::MIN_POSITIVE);
            if wide > near || wide > widest.0 {
                let middle = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
                let sides = chart.beyond(middle, laid.near);
                if wide > near {
                    take(&mut cell, sides.clone(), &corners);
                }
                if wide > widest.0 {
                    widest = (wide, sides);
                }
            }
            for edge in face.adjacent_edges() {
                let Some(beside) = edge.rev().face().as_inner() else {
                    continue;
                };
                let index = beside.fix().index();
                if !edge.is_constraint_edge() && !of.contains_key(&index) {
                    of.insert(index, first + cells.len());
                    next.push(beside);
                }
            }
        }
        if widest.0 <= near {
            take(&mut cell, widest.1, &[]);
        }
        cells.push(cell);
    }
    (of, cells)
}

/// What the curves `shared` and its own sides part the sheet `sheet`, laid out as `laid`, into, and
/// the cells beside each curve. `stops` says which curves end within it: those are not carried on. A
/// curve parts nothing where the other sheet is `away`. `ends`: by curve, its start and its end.
/// `poll` is asked before each curve.
///
/// # Errors
/// Those of `poll`; `Failed` where the lines can't be joined into a net.
pub(super) fn cells(
    sheet: usize,
    laid: &Laid,
    shared: &[Shared],
    away: &[Away],
    ends: &[[CurveEnd; 2]],
    stops: &dyn Fn(&Shared) -> bool,
    poll: &mut dyn FnMut() -> Result<()>,
) -> Result<(Cells, Beside)> {
    let (mut out, mut beside) = (Cells::default(), Beside::new());
    // By edge, the parts of it in each side that runs along it.
    let mut joints: BTreeMap<usize, Vec<Vec<Joint>>> = BTreeMap::new();
    let join = |cells: &mut Vec<Cell>, a: usize, b: usize, by: &BTreeSet<usize>| {
        for (from, to) in [(a, b), (b, a)].into_iter().filter(|_| a != b) {
            if let Some(cell) = cells.get_mut(from) {
                cell.beside.insert((to, by.clone()));
            }
        }
    };
    for (c, chart) in laid.charts.iter().enumerate() {
        if chart.outline.is_empty() {
            continue;
        }
        let here = shared.iter().enumerate().filter_map(|(of, s)| {
            let which = s.which(sheet)?;
            let theirs = away.get(of).and_then(|a| a.get(1 - which));
            (s.charts.get(which) == Some(&c)).then(|| Curve {
                of,
                shared: s,
                line: s.on(which),
                away: theirs.map_or(&[], Vec::as_slice),
                ends: ends.get(of).copied().unwrap_or_default(),
            })
        });
        let curves: Vec<_> = here.collect();
        let net = net(laid, chart, &curves, stops, poll)?;
        poll()?;
        let mesh = net.mesh()?;
        let (of, mut found) = filled(laid, chart, &mesh, net.near, out.cells.len());
        out.cells.append(&mut found);
        let mut sides: Vec<Vec<Joint>> = vec![Vec::new(); chart.sides().count()];
        let node = |i: usize| spade::handles::FixedVertexHandle::from_index(i);
        for ((a, b), marks) in &net.parts {
            let Some(edge) = mesh.get_edge_from_neighbors(node(*a), node(*b)) else {
                continue;
            };
            let cell = |f: Option<usize>| f.and_then(|f| of.get(&f)).copied();
            let left = cell(edge.face().as_inner().map(|f| f.fix().index()));
            let right = cell(edge.rev().face().as_inner().map(|f| f.fix().index()));
            let mut by = BTreeSet::new();
            for m in marks {
                let Line::Curve(i) = m.line else { continue };
                let forward = m.at[0] <= m.at[1];
                let both = if forward {
                    [left, right]
                } else {
                    [right, left]
                };
                beside.entry(i).or_default().push((m.at, both));
                let Some(curve) = curves.iter().find(|c| c.of == i) else {
                    continue;
                };
                let middle = 0.5 * (m.at[0] + m.at[1]);
                let gone = |[a, b]: &[f64; 2]| middle > *a && middle < *b;
                if !curve.away.iter().any(gone) {
                    by.extend(curve.shared.sheets.iter().filter(|x| **x != sheet));
                }
            }
            // Nothing is beyond the frame: a place on it may lie a rounding inside, and leaves a
            // sliver there that is no part of the sheet and leads round no line's end.
            let framed = marks.iter().any(|m| matches!(m.line, Line::Frame));
            if let (Some(left), Some(right), false) = (left, right, framed) {
                join(&mut out.cells, left, right, &by);
            }
            for m in marks {
                let Line::Side(i) = m.line else { continue };
                let (Some(side), Some(joints)) = (chart.sides().nth(i), sides.get_mut(i)) else {
                    continue;
                };
                // The face is on the left of its side.
                let [s, t] = m.at;
                let inner = if (t > s) == side.forward() {
                    left
                } else {
                    right
                };
                if let Some(cell) = inner {
                    joints.push(([s.min(t), s.max(t)], cell, by.clone()));
                }
            }
        }
        for (side, found) in chart.sides().zip(sides) {
            joints.entry(side.edge).or_default().push(found);
        }
        for (_, p) in laid.keep.iter().filter(|(on, _)| *on == c) {
            let mut take = |f: Option<usize>| {
                let cell = f.and_then(|f| of.get(&f));
                out.keep.extend(cell.copied());
            };
            match mesh.locate(Point2::new(p[0], p[1])) {
                PositionInTriangulation::OnFace(f) => take(Some(f.index())),
                // Between two triangles, as the middle of a rectangle is.
                PositionInTriangulation::OnEdge(e) => {
                    let e = mesh.directed_edge(e);
                    for e in [e, e.rev()] {
                        take(e.face().as_inner().map(|f| f.fix().index()));
                    }
                }
                // A corner of the net is on a line, and nothing is beyond the frame.
                _ => {}
            }
            // On a line, as near as that is known, it is on both sides of it.
            for (a, b) in net.parts.keys() {
                if off(*p, net.at(*a), net.at(*b)) > net.near {
                    continue;
                }
                let edge = mesh.get_edge_from_neighbors(node(*a), node(*b));
                for e in edge.into_iter().flat_map(|e| [e, e.rev()]) {
                    take(e.face().as_inner().map(|f| f.fix().index()));
                }
            }
        }
    }
    for uses in joints.values() {
        for (i, one) in uses.iter().enumerate() {
            for two in uses.iter().skip(i + 1) {
                for ([a, b], from, by) in one {
                    for ([c, d], to, also) in two {
                        if b.min(*d) - a.max(*c) > JOINED {
                            let by = by.union(also).copied().collect();
                            join(&mut out.cells, *from, *to, &by);
                        }
                    }
                }
            }
        }
    }
    Ok((out, beside))
}

#[cfg(test)]
#[path = "sheet_cells_tests.rs"]
mod tests;
