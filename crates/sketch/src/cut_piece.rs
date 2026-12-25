//! Pieces cut from a linked spline, ellipse or conic (#40069).
//!
//! A piece is its hidden source's own curve between two places. Its two end points say where the
//! places are: they are ordinary points, each held on the source by a Point On Curve of its own
//! (the tie), so they drag along it and take constraints. Everything between them is computed from
//! the source ([`Sketch::refresh_cut_pieces`]) and stored as a control spline, so whatever reads a
//! sketch reads the exact curve.
//!
//! - The points between are fixed: the solver has no unknowns there, and a constraint on a piece
//!   reads the source ([`Sketch::cut_spline_source`]).
//! - How many there are depends only on the source, so an end that crosses one of its knots changes
//!   no point's index or id. Only an update of the link changes the count.
//! - [`Curve::cut_span`] tells which pass, turn or side of the source is meant. The end points win.
//! - A piece whose end has lost its tie is no longer on its source by anything: it is released
//!   ([`Sketch::settle_cut_pieces`]) and stays as an ordinary spline where it is.

use std::collections::{BTreeMap, BTreeSet};

use cad_values::{Seg2, Vec2, Vec3};
use solidcraft_geom::bspline::{self, HPoint};
use solidcraft_kernel::api::record::brep::Curve as RecordCurve;

use crate::link::LinkSource;
use crate::model::{ConstraintKind, Curve, CurveKind, Result, Sketch, SketchError};
use crate::nurbs::Nurbs;
use crate::solver::{Analysis, DrivingValues, Hold, SolveReport, solve_after_edit_with_analysis, solve_with};

/// How far from the source an end the solver holds on it may lie (it takes places about 1e-6 apart
/// as one). An end farther off is not solved yet, and its piece is left as it is.
const HELD: f64 = 1e-5;
/// Places of the source this much farther from an end than the nearest are as near to it.
const AS_NEAR: f64 = 1e-6;
/// Two shares of a length that are one place.
const SAME_SHARE: f64 = 1e-9;

/// Why a piece could not be computed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Why {
    /// An end is not on the source: the sketch is not solved.
    Off,
    /// The ends met or passed each other, or a piece of a closed curve went more than once round.
    Met,
    /// The curve has no such piece.
    Refused(String),
}

fn refused(e: impl ToString) -> Why {
    Why::Refused(e.to_string())
}

/// A linked curve as pieces are cut from it: a clamped B-spline over `[0, 1]`, one turn of a closed
/// curve, with its length.
#[derive(Clone, Debug)]
struct Source {
    degree: usize,
    knots: Vec<f64>,
    ctrl: Vec<HPoint>,
    /// Its weights differ. Rounding must not make a plain spline a weighted one.
    rational: bool,
    closed: bool,
    record: RecordCurve,
    length: f64,
}

/// A piece as it is stored.
#[derive(Clone, Debug)]
struct Piece {
    degree: u8,
    points: Vec<Vec2>,
    nurbs: Nurbs,
    span: [f64; 2],
}

fn flat(q: &HPoint) -> Option<Vec2> {
    q.project().map(|p| Vec2::new(p.x, p.y))
}

fn lifted(p: Vec2) -> Vec3 {
    Vec3::new(p.x, p.y, 0.0)
}

/// The clamped B-spline over `points`, its inner knots evenly spaced, as a control spline without
/// knots of its own is drawn ([`crate::bspline_beziers`]).
fn even_knots(points: usize, degree: usize) -> Vec<f64> {
    let spans = points - degree;
    let mut knots = vec![0.0; degree + 1];
    knots.extend((1..spans).map(|i| i as f64 / spans as f64));
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    knots
}

/// A Bézier span of the exact outline of a curve.
fn bezier_of(seg: &Seg2) -> Option<Vec<HPoint>> {
    let one = |p: &Vec2| HPoint::weighted(lifted(*p), 1.0);
    Some(match seg {
        Seg2::Conic { a, apex, b, w } => vec![one(a), HPoint::weighted(lifted(*apex), *w), one(b)],
        Seg2::Cubic { p0, p1, p2, p3 } => [p0, p1, p2, p3].map(one).to_vec(),
        Seg2::Bezier { n, p } => p.get(..=usize::from(*n))?.iter().map(one).collect(),
        Seg2::Line { .. } | Seg2::Arc { .. } => return None,
    })
}

impl Source {
    /// The free-form curve `ci`; `None` for any other curve, and one with no shape.
    fn of(sk: &Sketch, ci: usize) -> Option<Source> {
        let kind = &sk.curves.get(ci)?.kind;
        if !kind.is_freeform() {
            return None;
        }
        let own = |pts: &[usize]| pts.iter().map(|i| sk.point(*i)).collect::<Option<Vec<Vec2>>>();
        let one = |p: &Vec2| HPoint::weighted(lifted(*p), 1.0);
        let form = match kind {
            CurveKind::Spline { pts, control: true, periodic: true, degree, .. } => {
                let p = own(pts)?;
                let d = usize::from(*degree);
                let (knots, wrapped) = crate::nurbs::closed_control(&p, *degree)?;
                let (knots, ctrl) = bspline::segment(d, &knots, &wrapped, d as f64, (p.len() + d) as f64).ok()?;
                Some((d, knots, ctrl))
            }
            CurveKind::Spline { pts, control: true, degree, nurbs, .. } => {
                let p = own(pts)?;
                match nurbs {
                    Some(n) => Some((usize::from(*degree), n.knots.clone(), n.homogeneous(&p))),
                    None => {
                        let d = usize::from(*degree).min(p.len().checked_sub(1)?).max(1);
                        Some((d, even_knots(p.len(), d), p.iter().map(one).collect()))
                    }
                }
            }
            CurveKind::Spline { pts, control: false, handles, periodic, .. } if handles.is_empty() => {
                Nurbs::from_fit_points(&own(pts)?, *periodic).ok().and_then(|curves| {
                    let parts: Vec<(Vec<f64>, Vec<HPoint>)> = curves.iter().map(|(p, n)| (n.knots.clone(), n.homogeneous(p))).collect();
                    let cubic = parts.iter().all(|(k, c)| k.len() == c.len() + 4);
                    let (knots, ctrl) = cubic.then(|| bspline::joined(3, &parts).ok()).flatten()?;
                    Some((3, knots, ctrl))
                })
            }
            _ => None,
        };
        let (degree, knots, ctrl) = match form {
            Some(form) => form,
            None => {
                let spans: Vec<Vec<HPoint>> = sk.exact_segs(ci)?.iter().map(bezier_of).collect::<Option<_>>()?;
                let d = spans.first()?.len().checked_sub(1)?;
                let parts: Vec<(Vec<f64>, Vec<HPoint>)> =
                    spans.into_iter().map(|c| ([0.0, 1.0].into_iter().flat_map(|k| std::iter::repeat_n(k, d + 1)).collect(), c)).collect();
                let (knots, ctrl) = bspline::joined(d, &parts).ok()?;
                (d, knots, ctrl)
            }
        };
        let (lo, hi) = (*knots.first()?, *knots.last()?);
        if !(hi > lo) || ctrl.len() > crate::curves::MAX_SPLINE_POINTS {
            return None;
        }
        let knots: Vec<f64> = knots.iter().map(|k| if *k >= hi { 1.0 } else { (k - lo) / (hi - lo) }).collect();
        let rational = ctrl.windows(2).any(|w| matches!(w, [a, b] if a.w != b.w));
        let closed = flat(ctrl.first()?)?.dist(flat(ctrl.last()?)?) < 1e-9;
        let record = RecordCurve::RationalSpline { knots: knots.clone(), homogeneous: ctrl.iter().map(|q| [q.x, q.y, 0.0, q.w]).collect() };
        let length = solidcraft_kernel::curves::arc_length(&record, None).ok().filter(|l| l.is_finite() && *l > 0.0)?;
        Some(Source { degree, knots, ctrl, rational, closed, record, length })
    }

    /// The same curve, point for point and knot for knot.
    fn same(&self, other: &Source) -> bool {
        self.degree == other.degree && self.knots == other.knots && self.ctrl == other.ctrl
    }

    /// How many control points every piece has: those of the piece with the most of the source's
    /// inner knots, which for a closed source has a whole turn's and those of the seam.
    fn count(&self) -> usize {
        self.ctrl.len() + if self.closed { self.degree } else { 0 }
    }

    /// The share of the length up to the parameter `u` of one turn.
    fn share_at(&self, u: f64) -> Option<f64> {
        if u <= 0.0 {
            return Some(0.0);
        }
        if u >= 1.0 {
            return Some(1.0);
        }
        let before = solidcraft_kernel::curves::arc_length(&self.record, Some([0.0, u])).ok()?;
        Some((before / self.length).clamp(0.0, 1.0))
    }

    /// The parameter at a share of the length of one turn.
    fn at_share(&self, share: f64) -> Option<f64> {
        if share <= SAME_SHARE {
            return Some(0.0);
        }
        if share >= 1.0 - SAME_SHARE {
            return Some(1.0);
        }
        let at = solidcraft_kernel::curves::point_at_arc_length(&self.record, None, false, share * self.length).ok()?;
        Some(at.parameter.clamp(0.0, 1.0))
    }

    fn point(&self, u: f64) -> Option<Vec2> {
        solidcraft_kernel::curves::curve_point(&self.record, u).map(|p| Vec2::new(p.x, p.y))
    }

    /// The point at a share of the length; of a closed curve, on any turn.
    fn point_at_share(&self, share: f64) -> Option<Vec2> {
        self.point(self.at_share(if self.closed { share.rem_euclid(1.0) } else { share })?)
    }

    /// The parameter and the share of every place of the source `p` is at. Lifted onto the turn
    /// nearest the share `by`, where one is given and the source is closed.
    fn places(&self, p: Vec2, by: Option<f64>) -> std::result::Result<Vec<(f64, f64)>, Why> {
        let found = bspline::nearest_places(self.degree, &self.knots, &self.ctrl, lifted(p), AS_NEAR).map_err(refused)?;
        let mut out = Vec::new();
        for u in found {
            if !self.point(u).is_some_and(|q| q.dist(p) <= HELD) {
                return Err(Why::Off);
            }
            let share = self.share_at(u).ok_or_else(|| refused("the curve has no length"))?;
            let turns = by.filter(|_| self.closed).map_or(0.0, |by| (by - share).round());
            out.push((u + turns, share + turns));
        }
        Ok(out)
    }

    /// The place `p` is at, of several the one nearest the share `by`.
    fn place(&self, p: Vec2, by: f64) -> std::result::Result<(f64, f64), Why> {
        self.places(p, Some(by))?.into_iter().min_by(|a, b| (a.1 - by).abs().total_cmp(&(b.1 - by).abs())).ok_or(Why::Off)
    }

    /// The piece between two places, each a parameter and a share.
    fn between(&self, a: (f64, f64), b: (f64, f64)) -> std::result::Result<Piece, Why> {
        let along = b.1 - a.1;
        if along.abs() <= SAME_SHARE || (self.closed && along.abs() > 1.0 + SAME_SHARE) {
            return Err(Why::Met);
        }
        // A closed curve's piece starts in its first turn and ends in the second at the latest.
        let turn = if self.closed { a.0.min(b.0).floor() } else { 0.0 };
        let (from, to) = (a.0 - turn, b.0 - turn);
        let one = (self.knots.clone(), self.ctrl.clone());
        let (knots, ctrl) = if from.max(to) > 1.0 { bspline::joined(self.degree, &[one.clone(), one]).map_err(refused)? } else { one };
        let end = if from.max(to) > 1.0 { 2.0 } else { 1.0 };
        let (knots, ctrl) = bspline::part(self.degree, &knots, &ctrl, from.clamp(0.0, end), to.clamp(0.0, end), self.count()).map_err(refused)?;
        let points: Vec<Vec2> = ctrl.iter().map(flat).collect::<Option<_>>().ok_or_else(|| refused("a control point has no place"))?;
        let nurbs = Nurbs { knots, weights: if self.rational { ctrl.iter().map(|q| q.w).collect() } else { Vec::new() } };
        let degree = u8::try_from(self.degree).map_err(refused)?;
        nurbs.check(points.len(), degree).map_err(refused)?;
        Ok(Piece { degree, points, nurbs, span: [a.1 - turn, b.1 - turn] })
    }

    /// The piece between the ends `p` and `q`, on the pass, turn and side `span` names.
    fn piece(&self, p: Vec2, q: Vec2, span: [f64; 2]) -> std::result::Result<Piece, Why> {
        let (a, b) = (self.place(p, span[0])?, self.place(q, span[1])?);
        if (b.1 - a.1 > 0.0) != (span[1] - span[0] > 0.0) {
            return Err(Why::Met);
        }
        self.between(a, b)
    }

    /// Which way `new` reads this curve. A spline of another sketch keeps its own start and
    /// direction, so it runs the other way only where its ends changed places; one that is
    /// reversed and moved in one edit can't be told from one that was reshaped. A model edge and an
    /// ellipse (measured from its major axis, which can change ends when it is tilted) have none of
    /// their own: there the shapes are compared.
    fn read_as(&self, new: &Source, own_direction: bool) -> Option<bspline::Carried> {
        let ends = |s: &Source| Some((flat(s.ctrl.first()?)?, flat(s.ctrl.last()?)?));
        let ((a, b), (c, d)) = (ends(self)?, ends(new)?);
        if own_direction || self.closed != new.closed {
            let turned = !self.closed && !new.closed && a.dist(d) <= AS_NEAR && b.dist(c) <= AS_NEAR;
            return Some(bspline::Carried { reversed: turned, shift: if turned { 1.0 } else { 0.0 } });
        }
        bspline::carried(|s| self.point_at_share(s).map(lifted), |s| new.point_at_share(s).map(lifted), self.closed)
    }
}

/// Where the pieces of a link's curves were, from before an update of the link.
#[derive(Clone, Debug, Default)]
pub(crate) struct CutPlaces {
    /// Piece, its source and its places as shares of the source's length.
    pieces: Vec<(String, String, [f64; 2])>,
    sources: BTreeMap<String, Source>,
}

/// What [`Sketch::repair_cut_splines`] did to a design as it was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutRepair {
    /// Pieces that no longer follow their source.
    pub released: Vec<String>,
    /// Constraints on a piece's inner points, removed.
    pub dropped: Vec<String>,
    /// Guide lines of a piece's control points, removed.
    pub guides: Vec<String>,
    /// Curves that used a piece's inner point, which have a point of their own there now.
    pub parted: Vec<String>,
}

impl Sketch {
    /// The linked curve that curve `ci` is a piece of, for a piece of a spline, ellipse or conic.
    /// Lines, arcs and circles cut from a link are tied to it by constraints alone.
    pub fn cut_spline_source(&self, ci: usize) -> Option<usize> {
        let curve = self.curves.get(ci)?;
        let from = curve.cut_from.as_deref()?;
        matches!(curve.kind, CurveKind::Spline { .. }).then(|| self.curve_index(from)).flatten().filter(|s| *s != ci)
    }

    /// Whether curves `a` and `b` run on one and the same linked spline, ellipse or conic: pieces of
    /// it, or it projected a second time. Where they cross says nothing then, only where they end.
    pub fn on_same_linked_curve(&self, a: usize, b: usize) -> bool {
        let root = |c: usize| self.cut_spline_source(c).unwrap_or(c);
        let (a, b) = (root(a), root(b));
        if a == b {
            return true;
        }
        let from = |c: usize| self.curves.get(c).and_then(|c| self.link(c.link.as_deref()?)).map(|l| &l.source);
        from(a).is_some_and(|s| from(b) == Some(s)) && Source::of(self, a).zip(Source::of(self, b)).is_some_and(|(a, b)| a.same(&b))
    }

    /// Every piece of a spline, ellipse or conic, with its source.
    pub fn cut_splines(&self) -> Vec<(usize, usize)> {
        (0..self.curves.len()).filter_map(|ci| Some((ci, self.cut_spline_source(ci)?))).collect()
    }

    /// The piece whose inner point `p` is: computed from the source, so nothing may hold or move it.
    pub fn cut_piece_of_inner_point(&self, p: usize) -> Option<&str> {
        let curve = self.curves.iter().find(|c| {
            c.cut_from.is_some()
                && matches!(&c.kind, CurveKind::Spline { pts, .. } if pts.contains(&p))
                && c.kind.ends().is_some_and(|(a, b)| a != p && b != p)
        })?;
        Some(&curve.id)
    }

    /// Mark the points whose `fixed` flag is a piece's ([`Sketch::cut_piece_of_inner_point`]), not
    /// the user's, as [`Sketch::mark_offset_pinned_points`] does for an offset's.
    pub fn mark_cut_piece_points(&self, out: &mut [bool]) {
        for (ci, _) in self.cut_splines() {
            for p in self.inner_points(ci) {
                if let Some(slot) = out.get_mut(p) {
                    *slot = true;
                }
            }
        }
    }

    /// Why the sketch cannot stay as an edit left it: a constraint that is not among those `known`
    /// holds an inner point of a piece or its length, or another curve uses such a point. All of
    /// these are computed from the projected curve.
    pub fn cut_piece_misuse(&self, known: &[String]) -> Option<String> {
        let pieces = self.cut_splines();
        if pieces.is_empty() {
            return None;
        }
        let mut inner = vec![false; self.points.len()];
        self.mark_cut_piece_points(&mut inner);
        let is_inner = |p: &usize| inner.get(*p).copied().unwrap_or(false);
        let inside = |p: usize| {
            let (point, piece) = (self.points.get(p).map(|q| q.id.as_str())?, self.cut_piece_of_inner_point(p)?);
            Some(format!("`{point}` is inside `{piece}`, which follows a projected curve: use an end of `{piece}`, or Break Link on it first"))
        };
        for k in self.constraints.iter().filter(|k| !known.contains(&k.id)) {
            if let Some(p) = k.kind.indices().0.into_iter().find(is_inner) {
                return inside(p);
            }
            if let ConstraintKind::ArcLength { c, .. } | ConstraintKind::PointAlong { c, .. } = k.kind
                && self.cut_spline_source(c).is_some()
                && let Some(piece) = self.curves.get(c)
            {
                return Some(format!("`{}` follows a projected curve, which gives it its length: use Break Link on it first", piece.id));
            }
        }
        let of_a_piece: BTreeSet<usize> = pieces.into_iter().map(|(ci, _)| ci).collect();
        let user = self.curves.iter().enumerate().filter(|(ci, _)| !of_a_piece.contains(ci));
        user.flat_map(|(_, c)| c.kind.point_ids()).find(is_inner).and_then(inside)
    }

    fn inner_points(&self, ci: usize) -> Vec<usize> {
        let Some(CurveKind::Spline { pts, .. }) = self.curves.get(ci).map(|c| &c.kind) else { return Vec::new() };
        let inner = pts.len().saturating_sub(2);
        pts.iter().skip(1).take(inner).copied().collect()
    }

    /// Is `p` held on curve `c`?
    fn tied(&self, p: usize, c: usize) -> bool {
        self.constraints.iter().any(|k| !k.driven && k.kind == ConstraintKind::PointOnCurve { p, c })
    }

    /// The ends of every piece, each once.
    pub fn cut_piece_ends(&self) -> Vec<usize> {
        let ends: BTreeSet<usize> =
            self.cut_splines().into_iter().filter_map(|(ci, _)| self.curves.get(ci)?.kind.ends()).flat_map(|(a, b)| [a, b]).collect();
        ends.into_iter().collect()
    }

    /// Hold the ends of piece `ci` on its source, where they are not held yet.
    pub fn tie_cut_ends(&mut self, ci: usize) -> Result<()> {
        let (Some(source), Some((a, b))) = (self.cut_spline_source(ci), self.curves.get(ci).and_then(|c| c.kind.ends())) else { return Ok(()) };
        for p in [a, b] {
            if !self.tied(p, source) {
                self.add_constraint(ConstraintKind::PointOnCurve { p, c: source }, None)?;
            }
        }
        Ok(())
    }

    /// Cut a new piece out of the linked spline, ellipse or conic `source`, between the points
    /// `ends`, which lie on it. `span`: about where, as shares of its length ([`Curve::cut_span`]).
    /// The source stays whole in its link, hidden.
    pub fn add_cut_piece(&mut self, source: usize, ends: [usize; 2], span: [f64; 2]) -> Result<usize> {
        let invalid = SketchError::Invalid;
        let from = self.curves.get(source).filter(|c| c.link.is_some()).cloned().ok_or_else(|| invalid("no projected curve to cut".into()))?;
        let (Some(p), Some(q)) = (self.point(ends[0]), self.point(ends[1])) else { return Err(invalid("a piece's end is missing".into())) };
        let shape = Source::of(self, source).ok_or_else(|| invalid(format!("`{}` has no shape to cut", from.id)))?;
        let piece = shape.piece(p, q, span).map_err(|why| {
            invalid(match why {
                Why::Off => format!("the cut is not on `{}`", from.id),
                Why::Met => format!("the piece of `{}` would have no length", from.id),
                Why::Refused(why) => format!("`{}` cannot be cut there: {why}", from.id),
            })
        })?;
        let mut pts = vec![ends[0]];
        for at in inner(&piece.points) {
            let i = self.add_point(*at, None)?;
            if let Some(point) = self.points.get_mut(i) {
                point.fixed = true;
            }
            pts.push(i);
        }
        pts.push(ends[1]);
        let kind = CurveKind::Spline { pts, degree: piece.degree, control: true, periodic: false, handles: Vec::new(), nurbs: Some(piece.nurbs) };
        let ci = self.add_curve(kind, None)?;
        if let Some(c) = self.curves.get_mut(ci) {
            c.cut_from = Some(from.id);
            c.cut_span = Some(piece.span);
        }
        self.tie_cut_ends(ci)?;
        Ok(ci)
    }

    /// Curve `ci` as the piece it is between its ends now.
    fn piece_now(&self, ci: usize, source: &Source) -> std::result::Result<Piece, Why> {
        let curve = self.curves.get(ci).ok_or(Why::Off)?;
        let (a, b) = curve.kind.ends().ok_or(Why::Off)?;
        let (p, q) = self.point(a).zip(self.point(b)).ok_or(Why::Off)?;
        match curve.cut_span.filter(|[a, b]| a.is_finite() && b.is_finite() && a != b) {
            Some(span) => source.piece(p, q, span),
            None => self.piece_like_drawn(ci, source, p, q),
        }
    }

    /// The piece of `source` between `p` and `q` that runs most nearly as curve `ci` is drawn, for
    /// one that doesn't say which way it runs.
    fn piece_like_drawn(&self, ci: usize, source: &Source, p: Vec2, q: Vec2) -> std::result::Result<Piece, Why> {
        let Some(CurveKind::Spline { pts, degree, nurbs: Some(nurbs), .. }) = self.curves.get(ci).map(|c| &c.kind) else { return Err(Why::Off) };
        let drawn: Vec<Vec2> = pts.iter().map(|i| self.point(*i)).collect::<Option<_>>().ok_or(Why::Off)?;
        let miss = |piece: &Piece| -> Option<f64> {
            [0.25, 0.5, 0.75].into_iter().try_fold(0.0_f64, |worst, t| {
                Some(worst.max(nurbs.point(&drawn, *degree, t)?.dist(piece.nurbs.point(&piece.points, piece.degree, t)?)))
            })
        };
        let turns: &[f64] = if source.closed { &[-1.0, 0.0, 1.0] } else { &[0.0] };
        let mut best: Option<(f64, Piece)> = None;
        for a in source.places(p, None)? {
            for b in source.places(q, None)? {
                for turn in turns {
                    let Ok(piece) = source.between(a, (b.0 + turn, b.1 + turn)) else { continue };
                    if let Some(miss) = miss(&piece)
                        && best.as_ref().is_none_or(|(least, _)| miss < *least)
                    {
                        best = Some((miss, piece));
                    }
                }
            }
        }
        best.map(|(_, piece)| piece).ok_or(Why::Met)
    }

    /// Store `piece` as curve `ci`, whose ends stay. Without `resize` one of another count is not
    /// stored: whoever solves and drags refers to the points by index. False when it is not stored.
    fn put_piece(&mut self, ci: usize, piece: Piece, resize: bool) -> bool {
        let Some(CurveKind::Spline { pts, .. }) = self.curves.get(ci).map(|c| &c.kind) else { return false };
        let (Some(first), Some(last), have) = (pts.first().copied(), pts.last().copied(), self.inner_points(ci)) else { return false };
        let want: Vec<Vec2> = inner(&piece.points).to_vec();
        if have.len() != want.len() && !resize {
            return false;
        }
        let mut kept: Vec<usize> = have.iter().copied().take(want.len()).collect();
        for at in want.iter().skip(kept.len()) {
            let Ok(i) = self.add_point(*at, None) else { return false };
            kept.push(i);
        }
        for (i, at) in kept.iter().zip(&want) {
            if let Some(point) = self.points.get_mut(*i) {
                point.pos = *at;
                point.fixed = true;
            }
        }
        if let Some(c) = self.curves.get_mut(ci) {
            let all = std::iter::once(first).chain(kept).chain(std::iter::once(last)).collect();
            c.kind =
                CurveKind::Spline { pts: all, degree: piece.degree, control: true, periodic: false, handles: Vec::new(), nurbs: Some(piece.nurbs) };
            c.cut_span = Some(piece.span);
        }
        let surplus: Vec<usize> = have.into_iter().skip(want.len()).collect();
        self.remove_points(&surplus);
        true
    }

    /// Compute every piece again between its ends, wherever a solve or a drag has put them. The
    /// ends are not touched, no count or id changes, and a second run changes nothing. A piece
    /// whose ends are not on the source (the sketch isn't solved) stays as it is, and so does one
    /// whose ends met: those are returned, by id.
    pub fn refresh_cut_pieces(&mut self) -> Vec<String> {
        self.refresh_cut_pieces_with(false)
    }

    fn refresh_cut_pieces_with(&mut self, resize: bool) -> Vec<String> {
        let mut sources: BTreeMap<usize, Option<Source>> = BTreeMap::new();
        let mut stuck = Vec::new();
        for (ci, source) in self.cut_splines() {
            // By id: storing a piece of another count renumbers points, never curves.
            let Some(shape) = sources.entry(source).or_insert_with(|| Source::of(self, source)) else { continue };
            let stored = match self.piece_now(ci, shape) {
                Ok(piece) => self.put_piece(ci, piece, resize),
                Err(Why::Off) => true,
                Err(_) => false,
            };
            if !stored {
                stuck.extend(self.curves.get(ci).map(|c| c.id.clone()));
            }
        }
        stuck
    }

    /// Did a step from the positions `before`, at which the pieces were computed, bring the ends of
    /// a piece together, past each other or more than once round a closed curve? A drag
    /// stops before it, as it does before a line has no length. Only pieces with an end that moved
    /// are looked at.
    pub fn cut_pieces_met(&self, before: &[Vec2]) -> bool {
        self.cut_splines().into_iter().any(|(ci, source)| {
            let Some((a, b)) = self.curves.get(ci).and_then(|c| c.kind.ends()) else { return false };
            if self.point(a) == before.get(a).copied() && self.point(b) == before.get(b).copied() {
                return false;
            }
            Source::of(self, source).is_some_and(|shape| matches!(self.piece_now(ci, &shape), Err(Why::Met | Why::Refused(_))))
        })
    }

    /// Turn piece `ci` into an ordinary spline where it is: it names no source, its inner points are
    /// free, and its ends are no longer held on the source (unless another piece ends there).
    pub fn release_cut_piece(&mut self, ci: usize) {
        let source = self.cut_spline_source(ci);
        let ends = self.curves.get(ci).and_then(|c| c.kind.ends());
        for p in self.inner_points(ci) {
            if let Some(point) = self.points.get_mut(p) {
                point.fixed = false;
            }
        }
        if let Some(c) = self.curves.get_mut(ci) {
            c.cut_from = None;
            c.cut_span = None;
        }
        let (Some(source), Some((a, b))) = (source, ends) else { return };
        let shared: BTreeSet<usize> = self
            .cut_splines()
            .into_iter()
            .filter(|(_, s)| *s == source)
            .filter_map(|(other, _)| self.curves.get(other)?.kind.ends())
            .flat_map(|(a, b)| [a, b])
            .collect();
        self.constraints
            .retain(|k| !matches!(k.kind, ConstraintKind::PointOnCurve { p, c } if c == source && (p == a || p == b) && !shared.contains(&p)));
    }

    /// Release every piece that has lost its source, or whose end is no longer held on it: nothing
    /// would keep that end there, and the next refresh would pull the rest of the piece away from
    /// it. Returns the pieces, by id. Run after every edit, link update and load.
    pub fn settle_cut_pieces(&mut self) -> Vec<String> {
        let mut released = Vec::new();
        for ci in 0..self.curves.len() {
            let Some(curve) = self.curves.get(ci) else { continue };
            if curve.cut_from.is_none() || !matches!(curve.kind, CurveKind::Spline { .. }) {
                continue;
            }
            let live = self.cut_spline_source(ci).is_some_and(|source| {
                self.curves.get(source).is_some_and(|c| c.link.is_some() && c.kind.is_freeform())
                    && curve.kind.ends().is_some_and(|(a, b)| self.tied(a, source) && self.tied(b, source))
            });
            if !live {
                released.push(curve.id.clone());
                self.release_cut_piece(ci);
            }
        }
        released
    }

    /// Put a design's pieces right as it is read: an older release takes a piece for a spline with
    /// fixed points. It can move an end without the rest, free or constrain an inner point, draw
    /// from one, or delete what holds an end. Nothing here fails the sketch.
    pub fn repair_cut_splines(&mut self) -> CutRepair {
        let released = self.settle_cut_pieces();
        let mut inner = vec![false; self.points.len()];
        self.mark_cut_piece_points(&mut inner);
        let held = |k: &ConstraintKind| k.indices().0.iter().any(|p| inner.get(*p).copied().unwrap_or(false));
        let dropped: Vec<String> = self.constraints.iter().filter(|k| held(&k.kind)).map(|k| k.id.clone()).collect();
        self.constraints.retain(|k| !held(&k.kind));
        for (point, inner) in self.points.iter_mut().zip(&inner) {
            if *inner && !point.fixed {
                point.fixed = true;
            }
        }
        let (guides, parted) = self.part_from_inner_points(&inner);
        self.refresh_cut_pieces_with(true);
        CutRepair { released, dropped, guides, parted }
    }

    /// Take every other curve off the pieces' inner points `inner`: the guide lines between a
    /// piece's own control points go, any other curve gets a point of its own in the same place.
    /// Returns both, by id.
    fn part_from_inner_points(&mut self, inner: &[bool]) -> (Vec<String>, Vec<String>) {
        let pieces: BTreeSet<usize> = self.cut_splines().into_iter().map(|(ci, _)| ci).collect();
        let owners: BTreeSet<String> = pieces.iter().filter_map(|ci| self.curves.get(*ci)).map(|c| c.id.clone()).collect();
        let guides: Vec<usize> = (0..self.curves.len())
            .filter(|ci| self.curves.get(*ci).and_then(Curve::spline_guide_owner).is_some_and(|owner| owners.contains(owner)))
            .collect();
        let gone: Vec<String> = guides.iter().filter_map(|ci| self.curves.get(*ci)).map(|c| c.id.clone()).collect();
        let is_inner = |p: usize| inner.get(p).copied().unwrap_or(false);
        let mut parted = Vec::new();
        for ci in (0..self.curves.len()).filter(|ci| !pieces.contains(ci) && !guides.contains(ci)) {
            let Some(kind) = self.curves.get(ci).map(|c| c.kind.clone()) else { continue };
            let mut own: BTreeMap<usize, usize> = BTreeMap::new();
            for p in kind.point_ids().into_iter().filter(|p| is_inner(*p)) {
                if !own.contains_key(&p)
                    && let Some(at) = self.point(p)
                    && let Ok(new) = self.add_point(at, None)
                {
                    own.extend([(p, new)]);
                }
            }
            if let Some(c) = self.curves.get_mut(ci).filter(|_| !own.is_empty()) {
                c.kind.map_points(&|p| own.get(&p).copied().unwrap_or(p));
                parted.push(c.id.clone());
            }
        }
        // Last: removing a curve renumbers what follows it. A point the piece uses stays.
        if !guides.is_empty() {
            self.remove_curves(&guides);
        }
        (gone, parted)
    }

    /// Where the pieces cut from link `id`'s curves are, before the link is updated.
    pub(crate) fn cut_places(&self, id: &str) -> CutPlaces {
        let mut out = CutPlaces::default();
        for (ci, source) in self.cut_splines() {
            let (Some(piece), Some(from)) = (self.curves.get(ci), self.curves.get(source)) else { continue };
            if from.link.as_deref() != Some(id) {
                continue;
            }
            if !out.sources.contains_key(&from.id) {
                let Some(shape) = Source::of(self, source) else { continue };
                out.sources.insert(from.id.clone(), shape);
            }
            let Some(shape) = out.sources.get(&from.id) else { continue };
            // The share is that of the stored positions. The stored one may be older.
            let span = self.piece_now(ci, shape).map(|piece| piece.span).ok().or(piece.cut_span);
            if let Some(span) = span {
                out.pieces.push((piece.id.clone(), from.id.clone(), span));
            }
        }
        out
    }

    /// After an update of a link: every piece's ends go to the shares of the new source's length
    /// they had of the old one's, and the piece is computed there. A piece whose source is gone, is
    /// no spline, ellipse or conic any more, or no longer has that stretch (a closed curve opened
    /// inside it) is released. Returns those, by id.
    pub(crate) fn place_cut_pieces(&mut self, places: CutPlaces) -> Vec<String> {
        let mut read: BTreeMap<String, Option<(Source, bspline::Carried)>> = BTreeMap::new();
        for (piece, from, span) in &places.pieces {
            let Some(old) = places.sources.get(from) else { continue };
            let new = read.entry(from.clone()).or_insert_with(|| {
                let source = self.curve_index(from)?;
                let new = Source::of(self, source)?;
                let curve = self.curves.get(source)?;
                let sketch_curve = self.link(curve.link.as_deref()?).is_some_and(|l| matches!(l.source, LinkSource::SketchCurve { .. }));
                let own_direction = sketch_curve && !matches!(curve.kind, CurveKind::Ellipse { .. });
                let reading = if old.same(&new) { bspline::Carried::default() } else { old.read_as(&new, own_direction)? };
                Some((new, reading))
            });
            let Some(ci) = self.curve_index(piece) else { continue };
            let placed = new.as_ref().is_some_and(|(new, reading)| old.same(new) || self.place_cut_piece(ci, new, *reading, *span));
            if !placed {
                self.release_cut_piece(ci);
            }
        }
        self.settle_cut_pieces();
        let live: BTreeSet<&str> = self.curves.iter().filter(|c| c.cut_from.is_some()).map(|c| c.id.as_str()).collect();
        places.pieces.iter().map(|(id, ..)| id).filter(|id| !live.contains(id.as_str()) && self.curve_index(id).is_some()).cloned().collect()
    }

    fn place_cut_piece(&mut self, ci: usize, new: &Source, reading: bspline::Carried, span: [f64; 2]) -> bool {
        let on = |s: f64| if reading.reversed { reading.shift - s } else { reading.shift + s };
        let mut span = span.map(on);
        if !new.closed {
            if span.iter().any(|s| !(*s >= -SAME_SHARE && *s <= 1.0 + SAME_SHARE)) {
                return false;
            }
            span = span.map(|s| s.clamp(0.0, 1.0));
        }
        let place = |s: f64| {
            let turn = if new.closed { s.floor() } else { 0.0 };
            Some((new.at_share(s - turn)? + turn, s))
        };
        let Some((a, b)) = place(span[0]).zip(place(span[1])) else { return false };
        let Ok(piece) = new.between(a, b) else { return false };
        let Some((p, q)) = self.curves.get(ci).and_then(|c| c.kind.ends()) else { return false };
        // From the source itself, so that two pieces that share an end put it at one place.
        for (i, s) in [(p, span[0]), (q, span[1])] {
            if !self.point_locked(i)
                && let Some(at) = new.point_at_share(s)
                && let Some(point) = self.points.get_mut(i)
            {
                point.pos = at;
            }
        }
        self.put_piece(ci, piece, true)
    }

    /// After a solve that failed: every piece as it is in `solved`, ends, inside and all, so that
    /// both are of one state. A piece whose source was given another number of points has no place
    /// for the old shape and stays where the update of the link put it.
    pub fn restore_cut_pieces(&mut self, solved: &Sketch) {
        for (ci, _) in self.cut_splines() {
            let Some(id) = self.curves.get(ci).map(|c| c.id.clone()) else { continue };
            let Some(was) = solved.curve_index(&id).and_then(|i| solved.curves.get(i)).filter(|c| c.cut_from.is_some()) else { continue };
            let (CurveKind::Spline { pts: from, .. }, Some(CurveKind::Spline { pts: to, .. })) =
                (&was.kind, self.curves.get(ci).map(|c| c.kind.clone()))
            else {
                continue;
            };
            if from.len() != to.len() {
                continue;
            }
            for (i, j) in to.iter().zip(from) {
                if let (Some(point), Some(at)) = (self.points.get_mut(*i), solved.point(*j)) {
                    point.pos = at;
                }
            }
            self.adopt_cut_piece(ci, was);
        }
    }

    /// Give piece `ci` the knots, weights and span of `from`, the same piece of a solved copy of
    /// this sketch whose positions it has been given: they are one value with them.
    pub fn adopt_cut_piece(&mut self, ci: usize, from: &Curve) {
        let Some(c) = self.curves.get_mut(ci).filter(|c| c.cut_from.is_some() && c.cut_from == from.cut_from) else { return };
        if let (CurveKind::Spline { nurbs, degree, .. }, CurveKind::Spline { nurbs: n, degree: d, .. }) = (&mut c.kind, &from.kind) {
            nurbs.clone_from(n);
            *degree = *d;
            c.cut_span = from.cut_span;
        }
    }

    /// Is a piece's end `p`, or a point joined to it, held by more than its ties: a cutter, a
    /// dimension, a fixed point? Then those say where it is, and it can't be kept at its place.
    fn cut_end_placed(&self, p: usize) -> bool {
        let mut joined = BTreeSet::from([p]);
        loop {
            let more: Vec<usize> = self
                .constraints
                .iter()
                .filter(|k| !k.driven)
                .filter_map(|k| match k.kind {
                    ConstraintKind::Coincident { p, q } if joined.contains(&p) && !joined.contains(&q) => Some(q),
                    ConstraintKind::Coincident { p, q } if joined.contains(&q) && !joined.contains(&p) => Some(p),
                    _ => None,
                })
                .collect();
            if more.is_empty() {
                break;
            }
            joined.extend(more);
        }
        let own: Vec<usize> = self
            .cut_splines()
            .into_iter()
            .filter(|(ci, _)| self.curves.get(*ci).is_some_and(|c| c.kind.ends().is_some_and(|(a, b)| a == p || b == p)))
            .map(|(_, s)| s)
            .collect();
        joined.iter().any(|p| self.point_locked(*p))
            || self.constraints.iter().any(|k| {
                let tie = matches!(k.kind, ConstraintKind::Coincident { .. })
                    || matches!(k.kind, ConstraintKind::PointOnCurve { c, .. } if own.contains(&c));
                !k.driven && !tie && k.kind.indices().0.iter().any(|p| joined.contains(p))
            })
    }

    /// Solve with the ends of the pieces where they are, and where that fails with only those that
    /// nothing else places. A point slides along a curve for next to nothing, so in a plain solve a
    /// line joined to a free end pulls the end to the line instead of following it. `reference` as
    /// in [`solve_with`]. False, and nothing changed, where neither solves or there is no piece;
    /// the plain solve decides then, and it is what gives the report in any case.
    pub fn solve_holding_cut_ends(&mut self, reference: Option<&[Vec2]>) -> bool {
        let ends = self.cut_piece_ends();
        let free: Vec<usize> = ends.iter().copied().filter(|p| !self.cut_end_placed(*p)).collect();
        for points in [Some(&ends), Some(&free).filter(|free| free.len() < ends.len())].into_iter().flatten() {
            if points.is_empty() {
                continue;
            }
            let mut trial = self.clone();
            let hold = Hold { points: points.clone(), radii: Vec::new() };
            if solve_with(&mut trial, &hold, reference, Analysis::StatusOnly, None).keeps_orientation() {
                *self = trial;
                return true;
            }
        }
        false
    }

    /// This solved sketch with the ends of its pieces put at `ends` and solved holding them
    /// ([`Sketch::solve_holding_cut_ends`]), with the report of the whole sketch after it. `None`,
    /// and nothing changed, where that doesn't solve.
    pub fn solved_with_cut_ends_at(
        &mut self,
        ends: &[(usize, Vec2)],
        stored: &DrivingValues,
        reference: Option<&[Vec2]>,
        analysis: Analysis,
    ) -> Option<SolveReport> {
        let mut trial = self.clone();
        for (p, at) in ends {
            if let Some(point) = trial.points.get_mut(*p) {
                point.pos = *at;
            }
        }
        if !trial.solve_holding_cut_ends(reference) {
            return None;
        }
        let report = solve_after_edit_with_analysis(&mut trial, stored, reference, analysis);
        if !report.keeps_orientation() {
            return None;
        }
        *self = trial;
        Some(report)
    }
}

/// The points of a piece between its ends.
fn inner(points: &[Vec2]) -> &[Vec2] {
    points.get(1..points.len().saturating_sub(1)).unwrap_or(&[])
}
