//! A sheet body laid out flat for a mutual trim of a list ([`Drawn`]), and the curves two sheets
//! share as polylines in both layouts ([`shared`]): what [`super::sheet_stretches`] works on.
//!
//! Faces on one plane that hang together by their edges are one [`Chart`]. A chart measures the
//! surface along its two parameter lines through the middle of the face: a plane is itself, a
//! cylinder is unrolled, a cone too, as wide all along as at the middle; a B-spline surface is as
//! true as its lines are evenly spaced. A place of a surface closed all round is the copy nearest
//! the outline's middle. A point a surface closes to (a cone's tip, the top of a dome) is a line
//! there, along which all its places are that point: the outline runs across it by a side of its
//! own, past which nothing is continued.
//!
//! A sheet cuts another along a curve of its surface *as the cutter takes that*, and that is the curve
//! the two share here ([`shared`]). A plane, a cylinder and a cone are asked for curves all over, a
//! cylinder and a cone all round, whether their sheets may be continued or not; a sphere and a torus
//! too, where all of the sheet is on it. A sheet on any other one surface cuts by the whole box of
//! that, and a B-spline one straight on past each side at which the cut would end inside the other sheet
//! ([`reached`], which the cutter asks too).
//!
//! Where sheets may be continued, that box is first carried on as the surface itself, by what the
//! sheets near it can ask of it, and only as far as it runs on ([`runs_on`]): that is how a sheet is
//! continued to one it stops short of, and a cut runs straight on only past that. How far each is then
//! continued is not known here, so what the sheets do once they are is asked again of the continued ones
//! as they are drawn. A surface that can't be carried on keeps its drawn outline: its sheet is cut, and
//! not continued.
//!
//! What a cylinder or cone leaves of a turn is shared by the two ends of the sheet on it, in however
//! many faces that is drawn, and no end is given more than the extension itself allows, which is asked
//! the same question (`trim_extend::turn`).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::planar_disjoint::cross2;
use super::sheet_charts::{carried_on, runs_on, sections};
use super::sheet_stretches::{Chart, Laid, OnCurve, Place, Shared, Side, FARTHEST, MEETS};
use super::tool_reach::{faces_box, reached, Reached, Target};
use crate::blend::fillet_section::station::as_b_spline;
use crate::error::{Result, SolidError};
use crate::geom::axis2_placement::Axis2Placement;
use crate::geom::extent2d::Extent2d;
use crate::kernel::Kernel;
use crate::math::{Point2, Point3, Vec3};
use crate::nurbs::b_spline_surface_n_lib::p2::EvaluateFlags;
use crate::surface::cone::Cone;
use crate::surface::plane::Plane;
use crate::surface::side::BoxSide;
use crate::surface::sphere::Sphere;
use crate::surface::surface::p4::NoObject;
use crate::surface::surface::p5::DropPointOptions;
use crate::surface::surface::{Surface, SurfaceKind};
use crate::surface::torus::{Torus, TorusOptions};
use crate::topology::brep::p1::faces;
use crate::topology::brep::side_extend::faces_of;
use crate::topology::brep::trim_extend::loops_of;
use crate::topology::brep::trim_extend::turn::room_beside;
use crate::topology::face::p2::{surface as face_surface, uv_domain};
use crate::topology::{Brep, EdgeId, FaceId};

const OP: &str = "query::sheet_layout";
/// The parts a parameter line is measured in.
const PARTS: u32 = 128;
/// The most steps to the place of a length: each at least halves where it is.
const STEPS: usize = 60;
/// The most an edge's polyline turns at a corner, in degrees.
const TURN: f64 = 5.0;
/// How far from its surfaces a shared curve may be, in the size of the smaller sheet.
const OFF: f64 = 1e-3;
/// How near its point a cone is asked for curves, in the length of its sheet.
const TIP: f64 = 1e-3;
/// How long a line of a surface is at most, all of it one point, in the length under which two
/// places are one.
const CLOSED: f64 = 1e-2;
/// What two sides that go round to each other leave open of the way between them: the surface
/// can't come round to itself.
const APART: f64 = 1e-3;
/// The most sizes a B-spline surface is asked to run on: past two or three it has turned away.
const SPLINE: f64 = 3.0;

/// A part of a parameter line, over which its speed is a quadratic: the one through the speeds at
/// the three Gauss places, so that its whole length is exact up to degree 5.
#[derive(Debug, Clone, Copy)]
struct Part {
    from: f64,
    long: f64,
    /// The length along the line at its middle, and the speed there, in parts of -1 to 1: constant,
    /// linear and square terms.
    middle: f64,
    speed: [f64; 3],
}

impl Part {
    /// The square of the outer Gauss places, in -1 to 1.
    const GAUSS: f64 = 0.6;

    /// Part `from` to `to` of a line with this speed, `before` of it already behind.
    fn new([from, to]: [f64; 2], before: f64, speed: &dyn Fn(f64) -> Result<f64>) -> Result<Part> {
        let (long, g) = (to - from, Self::GAUSS.sqrt());
        let at = |x: f64| speed(from + 0.5 * (x + 1.0) * long).map(|w| 0.5 * long * w);
        let (a, b, c) = (at(-g)?, at(0.0)?, at(g)?);
        let mut part = Part {
            from,
            long,
            middle: 0.0,
            speed: [
                b,
                (c - a) / (2.0 * g),
                (a + c - 2.0 * b) / (2.0 * Self::GAUSS),
            ],
        };
        part.middle = before - part.length(-1.0);
        Ok(part)
    }

    fn speed(&self, x: f64) -> f64 {
        let [a, b, c] = self.speed;
        a + x * (b + x * c)
    }

    /// The length at `x`, in -1 to 1; past them as fast as at the end.
    fn length(&self, x: f64) -> f64 {
        let ([a, b, c], on) = (self.speed, x.clamp(-1.0, 1.0));
        let within = on * (a + on * (0.5 * b + on * c / 3.0));
        self.middle + within + (x - on) * self.speed(on)
    }

    /// Where the length is `l`: by Newton's steps, each kept between the places that hold it.
    fn place(&self, l: f64) -> f64 {
        for end in [-1.0, 1.0] {
            let past = (l - self.length(end)) / self.speed(end).max(f64::MIN_POSITIVE);
            if past * end >= 0.0 {
                return end + past;
            }
        }
        let (mut low, mut high, mut x) = (-1.0, 1.0, 0.0);
        for _ in 0..STEPS {
            let by = self.length(x) - l;
            if by == 0.0 {
                break;
            }
            (low, high) = if by > 0.0 { (low, x) } else { (x, high) };
            let next = x - by / self.speed(x).max(f64::MIN_POSITIVE);
            x = if next > low && next < high {
                next
            } else {
                0.5 * (low + high)
            };
        }
        x
    }
}

/// Lengths along a parameter line, in parts one after the other; carried on evenly past both ends.
#[derive(Debug, Clone, Default)]
struct Scale(Vec<Part>);

impl Scale {
    /// The first part of which `holds` is true, or the last.
    fn part(&self, holds: impl Fn(&Part) -> bool) -> Option<&Part> {
        self.0.iter().find(|p| holds(p)).or_else(|| self.0.last())
    }

    fn length(&self, t: f64) -> f64 {
        let part = self.part(|p| t <= p.from + p.long);
        part.map_or(t, |p| p.length(2.0 * (t - p.from) / p.long - 1.0))
    }

    fn param(&self, l: f64) -> f64 {
        let part = self.part(|p| l <= p.length(1.0));
        part.map_or(l, |p| p.from + 0.5 * (p.place(l) + 1.0) * p.long)
    }
}

/// An edge as one face runs it: its number in the sheet, and its corners in space and on the
/// surface; with how far along the edge each is, in its length.
#[derive(Debug, Clone)]
struct Run {
    edge: usize,
    line: Vec<Point3>,
    on: Vec<Point2>,
    at: Vec<f64>,
}

/// From this number on an edge is none of the sheet's, but a point one of its surfaces closes to.
const POINTS: usize = 0x4000_0000;

impl Run {
    /// Whether it is a point the surface closes to.
    fn is_point(&self) -> bool {
        self.edge >= POINTS
    }

    /// The point `p`, the `n`th of its sheet that a surface closes to.
    fn point(n: usize, p: Point3) -> Run {
        Run {
            edge: POINTS + n,
            line: vec![p, p],
            on: vec![Point2::new(0.0, 0.0); 2],
            at: vec![0.0, 1.0],
        }
    }
}

/// How long the lines of `s` through its place `uv` are over the box `on`, the one along u first,
/// were they as wide all along as there. Nothing where the surface closes to a point.
fn long_at(k: &Kernel, s: &Surface, on: &Extent2d, uv: Point2) -> Result<[f64; 2]> {
    let [u, v] = ways(k, s, uv)?;
    let (low, high) = (on.min(), on.max());
    Ok([u.length() * (high.x - low.x), v.length() * (high.y - low.y)])
}

/// `uv`, a place where a surface closes to a point, moved along the line that is that point, the
/// shorter of the two through it (`long`), to beside `to`.
fn along_the_point(uv: Point2, long: [f64; 2], to: Point2) -> Point2 {
    if long[0] <= long[1] {
        Point2::new(to.x, uv.y)
    } else {
        Point2::new(uv.x, to.y)
    }
}

/// Gives each corner of `runs`, one loop round a face, its place on `s` over the box `on`, a copy
/// near the one before it; the first near `from`. Where the loop comes to a point the surface
/// closes to, it goes on where the next run starts, and the point's own run leads across. A loop
/// with such a point starts with one.
fn follow(
    k: &Kernel,
    s: &Surface,
    on: &Extent2d,
    period: [f64; 2],
    from: Option<Point2>,
    runs: &mut [Run],
) -> Result<()> {
    let points: Vec<bool> = runs.iter().map(Run::is_point).collect();
    let after = |i: usize| points.get(i + 1).or_else(|| points.first()).copied();
    let mut last = from;
    let (mut started, mut parted) = (false, false);
    for (i, run) in runs.iter_mut().enumerate() {
        if run.is_point() {
            parted = true;
            continue;
        }
        let mut at = Vec::new();
        for p in &run.line {
            let (uv, _) = foot(k, s, on, *p)?.ok_or_else(|| missing("an edge off its surface"))?;
            at.push(uv);
        }
        // A point's foot is any place of its line: it is where the run comes from or goes to.
        let mut settle = |of: Option<usize>, next: Option<usize>| -> Result<()> {
            let (Some(of), Some(next)) = (of, next) else {
                return Ok(());
            };
            let (Some(uv), Some(to)) = (at.get(of).copied(), at.get(next).copied()) else {
                return Ok(());
            };
            let moved = along_the_point(uv, long_at(k, s, on, uv)?, to);
            at.get_mut(of).into_iter().for_each(|uv| *uv = moved);
            Ok(())
        };
        if parted {
            settle(Some(0), Some(1))?;
        }
        if after(i) == Some(true) {
            let ends = run.line.len();
            settle(ends.checked_sub(1), ends.checked_sub(2))?;
        }
        if let (true, true, Some(l), Some(first)) = (parted, started, last, at.first()) {
            // Back the way it came it would enclose nothing: it is the copy a whole turn on.
            let round = |x: f64, l: f64, period: f64| {
                if (x - l).abs() < 1e-6 * period {
                    x + period
                } else {
                    x
                }
            };
            last = Some(Point2::new(
                round(first.x, l.x, period[0]),
                round(first.y, l.y, period[1]),
            ));
        }
        run.on.clear();
        for mut uv in at {
            if let Some(l) = last {
                uv = Point2::new(
                    copy_near(uv.x, period[0], l.x),
                    copy_near(uv.y, period[1], l.y),
                );
            }
            last = Some(uv);
            run.on.push(uv);
        }
        (started, parted) = (true, false);
    }
    let ends: Vec<[Option<Point2>; 2]> = runs
        .iter()
        .map(|r| [r.on.first(), r.on.last()].map(Option::<&_>::copied))
        .collect();
    for (i, run) in runs.iter_mut().enumerate().filter(|(_, r)| r.is_point()) {
        let before = i
            .checked_sub(1)
            .map_or_else(|| ends.last(), |j| ends.get(j));
        let next = ends.get(i + 1).or_else(|| ends.first());
        if let (Some([_, Some(a)]), Some([Some(b), _])) = (before, next) {
            run.on = vec![*a, *b];
        }
    }
    Ok(())
}

/// How far along a line each of its corners is, in its length.
fn fractions(line: &[Point3]) -> Vec<f64> {
    let mut far = vec![0.0];
    let mut long = 0.0;
    for (p, q) in line.iter().zip(line.iter().skip(1)) {
        long += p.distance(*q);
        far.push(long);
    }
    let whole = long.max(f64::MIN_POSITIVE);
    far.into_iter().map(|l| l / whole).collect()
}

/// One surface of a sheet, and the faces on it.
#[derive(Debug, Clone)]
struct Own {
    surface: Surface,
    /// The box round the faces, and the one curves are asked for over.
    drawn: Extent2d,
    over: Extent2d,
    loops: Vec<Vec<Run>>,
    /// The parameters it takes to come round to the same place, 0 where it doesn't.
    period: [f64; 2],
    scale: [Scale; 2],
    /// How far it runs on past each side of `drawn`, in [`BoxSide::ALL`]'s order.
    far: [f64; 4],
    /// Its B-spline surface over the box curves are asked for over, where a cut by the sheet runs
    /// straight on past that ([`Drawn::straight`]).
    tool: Option<Surface>,
}

/// A sheet read off its body, and laid out by [`lay_out`].
#[derive(Debug, Clone)]
pub struct Drawn {
    /// The layout; its edges are places in `edges`.
    pub laid: Laid,
    /// Each edge, and a point half way along it.
    pub edges: Vec<(EdgeId, Point3)>,
    /// Whether the caller cuts with its one surface continued straight past its box, where the cut
    /// would end inside what it cuts ([`reached`]).
    pub straight: bool,
    owns: Vec<Own>,
    keep: Vec<Point3>,
    low: Point3,
    high: Point3,
    /// The body it was read off.
    brep: Rc<Brep>,
}

/// A surface of a sheet as it cuts another.
struct Cutting<'a> {
    surface: Cow<'a, Surface>,
    /// The box curves are asked for over.
    over: Extent2d,
    /// Where it was continued straight, its box before that.
    from: Option<Extent2d>,
}

impl Cutting<'_> {
    /// Whether it is continued straight at `uv`.
    fn is_past(&self, uv: Point2) -> bool {
        let past = |on: &Extent2d| {
            let (a, b) = (on.min(), on.max());
            uv.x < a.x || uv.x > b.x || uv.y < a.y || uv.y > b.y
        };
        self.from.as_ref().is_some_and(past)
    }
}

fn missing(what: &'static str) -> SolidError {
    SolidError::invalid_input(OP, what)
}

fn foot(k: &Kernel, s: &Surface, on: &Extent2d, p: Point3) -> Result<Option<(Point2, f64)>> {
    let d = s.drop_point::<NoObject>(k, p, on, &DropPointOptions::default())?;
    Ok(d.success.then_some((d.result_uv, d.gap)))
}

/// The copy of `x`, `period` apart, nearest to `to`.
fn copy_near(x: f64, period: f64, to: f64) -> f64 {
    if period > 0.0 {
        x + period * ((to - x) / period).round()
    } else {
        x
    }
}

/// The derivatives along u and v.
fn ways(k: &Kernel, s: &Surface, uv: Point2) -> Result<[Vec3; 2]> {
    let d = s.evaluate(k, uv, 1, 1, EvaluateFlags::default())?;
    let at = |i: usize, j: usize| d.get(i).and_then(|r| r.get(j)).copied();
    match (at(1, 0), at(0, 1)) {
        (Some(u), Some(v)) => Ok([u, v]),
        _ => Err(missing("a surface's derivatives")),
    }
}

fn normal(k: &Kernel, s: &Surface, uv: Point2) -> Result<Vec3> {
    let [u, v] = ways(k, s, uv)?;
    let n = u.cross(v);
    Ok(n * (1.0 / n.length().max(f64::MIN_POSITIVE)))
}

/// The parameters a surface closed all round takes to come back to the same place, 0 where it
/// isn't closed.
fn period_of(k: &Kernel, s: &Surface) -> Result<[f64; 2]> {
    let whole = s.natural_uv_domain_with_nurb(k)?;
    let (a, b) = (whole.min(), whole.max());
    let middle = whole.mid();
    let mut found = [b.x - a.x, b.y - a.y];
    let ends = [
        [Point2::new(a.x, middle.y), Point2::new(b.x, middle.y)],
        [Point2::new(middle.x, a.y), Point2::new(middle.x, b.y)],
    ];
    for (period, [p, q]) in found.iter_mut().zip(ends) {
        let (p, q) = (s.evaluate_point(k, p)?, s.evaluate_point(k, q)?);
        let far = s.evaluate_point(k, middle)?.distance(p);
        if p.distance(q) > 1e-9 * far {
            *period = 0.0;
        }
    }
    Ok(found)
}

/// Whether every place of the surface's plane is one of it.
fn is_plain(s: &Surface) -> bool {
    matches!(s.kind(), SurfaceKind::Plane(_))
}

/// `s` over the box `over` where it is a plane, its parameters as they were: a plane ends at the box
/// it was made over, and has no place and no curve past it.
fn widened(s: &Surface, over: &Extent2d) -> Surface {
    let SurfaceKind::Plane(p) = s.kind() else {
        return s.clone();
    };
    let at = p.position();
    Surface::from(Plane::new(
        at.origin(),
        at.x_axis(),
        at.y_axis(),
        p.uv_scale(),
        over,
    ))
}

/// The axis of `at`, with the way opposite `middle` for where a turn round it starts, so that a sheet
/// round `middle` is in one part.
fn opposite(at: &Axis2Placement, middle: Point3) -> Axis2Placement {
    let (origin, axis) = (at.origin(), at.z_axis());
    let out = middle - origin;
    let back = axis * out.dot(axis) - out;
    let long = back.length();
    let back = if long > 0.0 {
        back * (1.0 / long)
    } else {
        at.x_axis()
    };
    Axis2Placement::new(origin, back, axis.cross(back))
}

/// The cylinder or cone `c` over its whole turn, and along its axis `far` past the places `on`; a
/// cone short of its point. It starts [`opposite`] `middle`, a place of it. With it, how far it goes
/// past the places at its low and its high end, along itself.
fn whole_turn(
    k: &Kernel,
    c: &Cone,
    on: impl Iterator<Item = Point3>,
    middle: Point3,
    far: f64,
) -> Result<(Surface, [f64; 2])> {
    let at = c.rev().position();
    let (origin, axis) = (at.origin(), at.z_axis());
    let (low, high) = on
        .map(|p| (p - origin).dot(axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| {
            (a.min(t), b.max(t))
        });
    let (mut from, mut to) = (low - far, high + far);
    let mut past = [f64::INFINITY; 2];
    let slope = c.tan_semi_angle();
    if !c.is_cylinder() && slope != 0.0 {
        let point = -c.radius(0.0) / slope;
        let along = crate::math::det::hypot(1.0, slope);
        let least = TIP * (high - low);
        if point < high && from < point + least {
            from = low.min(point + least);
            past[0] = along * (low - from);
        } else if point > low && to > point - least {
            to = high.max(point - least);
            past[1] = along * (to - high);
        }
    }
    let turned = opposite(at, middle);
    let frame = Axis2Placement::new(origin + axis * from, turned.x_axis(), turned.y_axis());
    let ends = [from, to].map(|h| c.radius(h));
    let whole = Cone::create_canonical(k, &frame, ends[0], ends[1], to - from, false, false)?;
    Ok((Surface::from(whole), past))
}

impl Drawn {
    /// The sheet `b`, to keep the pieces with the points `keep`. `near` is the length under which
    /// two of its places are one.
    ///
    /// # Errors
    /// `InvalidInput` for a face without a surface or a point with no foot; the kernel's.
    pub fn read(k: &Kernel, b: &Brep, keep: &[Point3], near: f64) -> Result<Drawn> {
        let (mut ids, mut points): (Vec<EdgeId>, usize) = (Vec::new(), 0);
        let (mut edges, mut owns): (Vec<(EdgeId, Point3)>, Vec<Own>) = (Vec::new(), Vec::new());
        for f in faces(b, None)? {
            let own = Self::face(k, b, f, near, &mut ids, &mut edges, &mut points)?;
            // It may be what joins several.
            let (mut apart, mut whole): (Vec<Own>, Option<Own>) = (Vec::new(), None);
            for o in std::mem::take(&mut owns) {
                if !o.shares_an_edge(&own) || !o.has(k, &own, near)? {
                    apart.push(o);
                } else if let Some(w) = &mut whole {
                    w.join(k, o)?;
                } else {
                    let mut o = o;
                    o.join(k, own.clone())?;
                    whole = Some(o);
                }
            }
            apart.push(whole.unwrap_or(own));
            owns = apart;
        }
        let all = || {
            let runs = owns.iter().flat_map(|o| o.loops.iter().flatten());
            runs.flat_map(|r| r.line.iter().copied())
        };
        let far = Point3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let low = all().fold(far, |a, p| {
            Point3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z))
        });
        let less = Point3::new(-far.x, -far.y, -far.z);
        let high = all().fold(less, |a, p| {
            Point3::new(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z))
        });
        Ok(Drawn {
            laid: Laid {
                size: low.distance(high),
                near,
                ..Laid::default()
            },
            edges,
            straight: false,
            owns,
            keep: keep.to_vec(),
            low,
            high,
            brep: Rc::new(b.clone_standing_for_self()?),
        })
    }

    fn face(
        k: &Kernel,
        b: &Brep,
        f: FaceId,
        near: f64,
        ids: &mut Vec<EdgeId>,
        edges: &mut Vec<(EdgeId, Point3)>,
        points: &mut usize,
    ) -> Result<Own> {
        let surface = face_surface(b, f)?
            .ok_or_else(|| missing("a face without its surface"))?
            .clone();
        let (drawn, period) = (uv_domain(b, f)?, period_of(k, &surface)?);
        let mut loops = Vec::new();
        for uses in loops_of(k, b, f)? {
            let mut runs: Vec<Run> = Vec::new();
            for u in uses {
                let t = u.curve.tessellate(k, &u.interval, 100.0 * near, TURN, 1)?;
                let mut line = t.points;
                let mut at = fractions(&line);
                if !u.same {
                    line.reverse();
                    at.reverse();
                }
                let edge = ids.iter().position(|e| *e == u.edge).unwrap_or(ids.len());
                if edge == ids.len() {
                    ids.push(u.edge);
                    let middle = u
                        .curve
                        .evaluate_point(k, 0.5 * (u.interval.min() + u.interval.max()))?;
                    edges.push((u.edge, middle));
                }
                if let Some(p) = line.first() {
                    let (uv, _) = foot(k, &surface, &drawn, *p)?
                        .ok_or_else(|| missing("an edge off its surface"))?;
                    let long = long_at(k, &surface, &drawn, uv)?;
                    if !is_plain(&surface) && long[0].min(long[1]) <= CLOSED * near {
                        runs.push(Run::point(*points, *p));
                        *points += 1;
                    }
                }
                runs.push(Run {
                    edge,
                    line,
                    on: Vec::new(),
                    at,
                });
            }
            if let Some(i) = runs.iter().position(Run::is_point) {
                runs.rotate_left(i);
            }
            follow(k, &surface, &drawn, period, None, &mut runs)?;
            loops.push(runs);
        }
        Ok(Own {
            surface,
            drawn,
            over: drawn,
            loops,
            period,
            scale: Default::default(),
            far: [0.0; 4],
            tool: None,
        })
    }

    /// Lays the sheet out, its surfaces carried on by up to `reach`, `far` for a B-spline one.
    fn lay_out(&mut self, k: &Kernel, reach: f64, far: f64) -> Result<()> {
        let rooms = self.rooms(k)?;
        // Each as it was read: one that is carried on lies on another surface.
        let is_round = |o: &Own| matches!(o.surface.kind(), SurfaceKind::Cone(_));
        let several = self.owns.iter().filter(|o| is_round(o)).count() > 1;
        let all = if several {
            self.owns.clone()
        } else {
            Vec::new()
        };
        for (i, own) in self.owns.iter_mut().enumerate() {
            if self.laid.one {
                own.whole_box(k, self.straight)?;
            }
            own.carry(k, (reach, far), (i, &all), self.laid.near)?;
            if self.laid.one {
                own.all_round(k)?;
            }
        }
        let owns = &self.owns;
        let uses = |e: usize| {
            let runs = owns.iter().flat_map(|o| o.loops.iter().flatten());
            runs.filter(|r| r.edge == e).count()
        };
        self.laid.charts = owns
            .iter()
            .map(|o| o.chart(&uses, self.laid.near))
            .collect();
        for side in self.laid.charts.iter_mut().flat_map(|c| &mut c.outline) {
            if let Some(room) = rooms.get(&side.edge) {
                side.limit = side.limit.min((1.0 - APART) * room);
            }
        }
        self.laid.keep.clear();
        for p in &self.keep {
            let mut nearest: Option<(f64, usize, Point2)> = None;
            for (i, o) in owns.iter().enumerate() {
                let Some((uv, gap)) = foot(k, &o.surface, &o.drawn, *p)? else {
                    continue;
                };
                if nearest.is_none_or(|n| gap < n.0) {
                    nearest = Some((gap, i, uv));
                }
            }
            let (_, i, uv) = nearest.ok_or_else(|| missing("a point to keep off its sheet"))?;
            let own = owns
                .get(i)
                .ok_or_else(|| missing("a surface of the sheet"))?;
            self.laid.keep.push((i, own.place(own.nearest_copy(uv))));
        }
        Ok(())
    }

    /// By edge, how far its extension lets each free side of a cylinder go before it comes round to
    /// the sheet, or to another side that comes to meet it; none of an edge it can't tell that of.
    fn rooms(&self, k: &Kernel) -> Result<BTreeMap<usize, f64>> {
        let round = |o: &&Own| matches!(o.surface.kind(), SurfaceKind::Cone(_));
        let runs = self.owns.iter().filter(round);
        let runs = runs.flat_map(|o| o.loops.iter().flatten());
        let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
        for r in runs.filter(|r| !r.is_point()) {
            *uses.entry(r.edge).or_default() += 1;
        }
        let mut sides = Vec::new();
        for edge in uses.iter().filter(|(_, n)| **n == 1).map(|(e, _)| *e) {
            let Some((id, _)) = self.edges.get(edge) else {
                continue;
            };
            if let [f] = faces_of(&self.brep, *id)?.as_slice() {
                sides.push((edge, (*f, *id)));
            }
        }
        let picked: Vec<_> = sides.iter().map(|(_, of)| *of).collect();
        let mut found = BTreeMap::new();
        for (edge, of) in sides {
            if let Some((room, _)) = room_beside(k, &self.brep, of, &picked)? {
                found.insert(edge, room);
            }
        }
        Ok(found)
    }
}

impl Own {
    fn shares_an_edge(&self, other: &Own) -> bool {
        let mut mine = self.loops.iter().flatten();
        let theirs = || other.loops.iter().flatten();
        mine.any(|r| theirs().any(|s| s.edge == r.edge))
    }

    /// Whether the faces of `other` lie on this surface: an analytic one of the same kind.
    fn has(&self, k: &Kernel, other: &Own, near: f64) -> Result<bool> {
        let kinds = [&self.surface, &other.surface].map(|s| std::mem::discriminant(s.kind()));
        if kinds[0] != kinds[1] || !is_plain(&self.surface) {
            return Ok(false);
        }
        let whole = self.ample(&other.loops);
        let surface = widened(&self.surface, &whole);
        for r in other.loops.iter().flatten() {
            for (p, uv) in r.line.iter().zip(&r.on) {
                let Some((here, gap)) = foot(k, &surface, &whole, *p)? else {
                    return Ok(false);
                };
                let turn = normal(k, &surface, here)?.dot(normal(k, &other.surface, *uv)?);
                if gap > near || turn.abs() < 1.0 - 1e-9 {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// A box of an analytic surface that holds these loops as well: every place of it is one.
    fn ample(&self, loops: &[Vec<Run>]) -> Extent2d {
        let all = || {
            loops
                .iter()
                .chain(&self.loops)
                .flatten()
                .flat_map(|r| &r.line)
        };
        let first = all().next().copied().unwrap_or_default();
        let far = all().map(|p| p.distance(first)).fold(1.0, f64::max);
        self.wider(4.0 * far)
    }

    /// The box round the faces, `by` wider all round.
    fn wider(&self, by: f64) -> Extent2d {
        let (a, b) = (self.drawn.min(), self.drawn.max());
        // In parameters: a plane's may be longer or shorter than its lengths.
        let by = match self.surface.kind() {
            SurfaceKind::Plane(p) => by / p.uv_scale().x.abs().min(p.uv_scale().y.abs()),
            _ => by,
        };
        Extent2d::from_bounds(a.x - by, a.y - by, b.x + by, b.y + by)
    }

    /// Takes in the faces of `other`, which lie on this surface: an edge both have is no side.
    fn join(&mut self, k: &Kernel, other: Own) -> Result<()> {
        let whole = self.ample(&other.loops);
        self.surface = widened(&self.surface, &whole);
        let mut loops = other.loops;
        self.feet(k, &whole, &mut loops)?;
        let has = |of: &[Vec<Run>], e: usize| of.iter().flatten().any(|r| r.edge == e);
        let kept = |of: &[Vec<Run>], other: &[Vec<Run>]| -> Vec<Run> {
            of.iter()
                .flatten()
                .filter(|r| !has(other, r.edge))
                .cloned()
                .collect()
        };
        let mut open = kept(&self.loops, &loops);
        // The other face may run the other way round: its edges are chained by their ends.
        let theirs = kept(&loops, &self.loops);
        let turned = |mut r: Run| {
            r.line.reverse();
            r.on.reverse();
            r.at.reverse();
            r
        };
        let same = {
            let ways = |of: &[Vec<Run>]| -> Vec<(usize, Option<Point3>)> {
                of.iter()
                    .flatten()
                    .map(|r| (r.edge, r.line.first().copied()))
                    .collect()
            };
            let (a, b) = (ways(&self.loops), ways(&loops));
            let both = a
                .iter()
                .find_map(|(e, p)| b.iter().find(|(d, _)| d == e).map(|(_, q)| (*p, *q)));
            // An edge both have runs one way in one and the other way in the other.
            !matches!(both, Some((Some(p), Some(q))) if p.distance(q) < 1e-9)
        };
        open.extend(theirs.into_iter().map(|r| if same { r } else { turned(r) }));
        self.loops.clear();
        while let Some(first) = open.pop() {
            let mut ring = vec![first];
            while let Some(end) = ring.last().and_then(|r| r.line.last().copied()) {
                let start = |r: &Run| r.line.first().map_or(f64::INFINITY, |p| p.distance(end));
                let next = (0..open.len()).min_by(|a, b| {
                    let d = |i: usize| open.get(i).map_or(f64::INFINITY, start);
                    d(*a).total_cmp(&d(*b))
                });
                let home = ring.first().map_or(f64::INFINITY, start);
                match next.filter(|i| open.get(*i).map_or(f64::INFINITY, start) < home) {
                    Some(i) => ring.push(open.swap_remove(i)),
                    None => break,
                }
            }
            self.loops.push(ring);
        }
        self.drawn = self.round();
        Ok(())
    }

    /// The places of `loops` on this surface, over `whole`.
    fn feet(&self, k: &Kernel, whole: &Extent2d, loops: &mut [Vec<Run>]) -> Result<()> {
        for runs in loops {
            let from = Some(self.middle());
            follow(k, &self.surface, whole, self.period, from, runs)?;
        }
        Ok(())
    }

    /// The box round the faces' edges.
    fn round(&self) -> Extent2d {
        let on = || self.loops.iter().flatten().flat_map(|r| &r.on);
        let ends = |f: fn(&Point2) -> f64| {
            on().map(f)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                    (a.min(x), b.max(x))
                })
        };
        let ((a, b), (c, d)) = (ends(|p| p.x), ends(|p| p.y));
        Extent2d::from_bounds(a, c, b, d)
    }

    /// The middle of that box.
    fn middle(&self) -> Point2 {
        self.round().mid()
    }

    /// The middle of the sheet, as the surface's own box has it.
    fn nearest_own(&self, k: &Kernel) -> Result<Point2> {
        let middle = self.middle();
        let own = self.surface.natural_uv_domain_with_nurb(k)?.mid();
        Ok(Point2::new(
            copy_near(middle.x, self.period[0], own.x),
            copy_near(middle.y, self.period[1], own.y),
        ))
    }

    /// Carries the cylinder or cone `c` on by `reach` along its axis, and round it. How far that
    /// is past its low and its high end.
    fn turn(&mut self, k: &Kernel, c: &Cone, reach: f64) -> Result<[f64; 2]> {
        let middle = self.surface.evaluate_point(k, self.nearest_own(k)?)?;
        let runs = self.loops.iter().flatten();
        let on = runs.flat_map(|r| r.line.iter().copied());
        let (whole, past) = whole_turn(k, c, on, middle, reach)?;
        // It is made with the sheet's middle at its own.
        self.lie_on(k, whole, None)?;
        Ok(past)
    }

    /// Takes the whole of a sphere or a torus, as it cuts, however little of it the sheet covers. How
    /// far the sheet may be continued on it stays as it is.
    fn all_round(&mut self, k: &Kernel) -> Result<()> {
        let from = self.nearest_own(k)?;
        let middle = self.surface.evaluate_point(k, from)?;
        let whole = match self.surface.kind() {
            SurfaceKind::Sphere(s) => {
                let frame = opposite(s.base().position(), middle);
                Surface::from(Sphere::create_canonical(k, &frame, s.radius())?)
            }
            // One that passes through its own axis isn't whole as a surface to be laid out.
            SurfaceKind::Torus(t) if t.major_radius() > t.minor_radius() => {
                let frame = opposite(t.base().position(), middle);
                let (major, minor) = (t.major_radius(), t.minor_radius());
                let how = TorusOptions::default();
                Surface::from(Torus::create_canonical(k, &frame, major, minor, how, None)?)
            }
            _ => return Ok(()),
        };
        let before = ways(k, &self.surface, from)?;
        self.lie_on(k, whole, Some(middle))?;
        // Its two directions may be the other way about, or run the other way.
        let [a, b, c, d] = self.far;
        let far = |way: Vec3| {
            let along = before.map(|w| w.dot(way) / w.length().max(f64::MIN_POSITIVE));
            let (ends, by) = if along[0].abs() >= along[1].abs() {
                ([a, b], along[0])
            } else {
                ([c, d], along[1])
            };
            if by < 0.0 {
                [ends[1], ends[0]]
            } else {
                ends
            }
        };
        let [[u0, u1], [v0, v1]] = ways(k, &self.surface, self.middle())?.map(far);
        self.far = [u0, u1, v0, v1];
        self.measure(k)
    }

    /// Has the sheet lie on `whole`, which holds the surface it is on: its loops are followed on that
    /// from `middle`, the middle of the sheet, or from the middle of `whole`.
    fn lie_on(&mut self, k: &Kernel, whole: Surface, middle: Option<Point3>) -> Result<()> {
        self.over = whole.natural_uv_domain_with_nurb(k)?;
        self.period = period_of(k, &whole)?;
        self.surface = whole;
        let found = match middle {
            Some(p) => foot(k, &self.surface, &self.over, p)?,
            None => None,
        };
        let centre = found.map_or_else(|| self.over.mid(), |(uv, _)| uv);
        let mut loops = std::mem::take(&mut self.loops);
        for r in loops.iter_mut().flatten() {
            r.on = vec![centre; r.line.len()];
        }
        self.loops.clone_from(&loops);
        self.feet(k, &self.over, &mut loops)?;
        self.loops = loops;
        // A sheet all round may have been followed into the next turn.
        let now = self.middle();
        let by = Point2::new(
            copy_near(0.0, self.period[0], centre.x - now.x),
            copy_near(0.0, self.period[1], centre.y - now.y),
        );
        for uv in self.loops.iter_mut().flatten().flat_map(|r| &mut r.on) {
            uv.x += by.x;
            uv.y += by.y;
        }
        self.drawn = self.round();
        Ok(())
    }

    /// Takes all of its surface's box, by which it cuts, and, where the cut is continued `straight`,
    /// keeps that surface: what it runs straight on from, where it isn't carried on.
    fn whole_box(&mut self, k: &Kernel, straight: bool) -> Result<()> {
        self.over = self.surface.natural_uv_domain_with_nurb(k)?;
        if straight {
            self.tool = as_b_spline(k, &self.surface)?.map(|net| Surface::from(net.into_owned()));
        }
        Ok(())
    }

    /// Takes back what the surface was carried on past a point it closes to: there is nothing.
    fn stop_at_points(&mut self) {
        let (drawn, within) = (self.drawn, self.over);
        let is_point = |side: BoxSide| {
            let end = side.at(&drawn);
            let at = |uv: &Point2| if side.is_u() { uv.x } else { uv.y };
            let near = 1e-6 * (at(&drawn.max()) - at(&drawn.min()));
            let mut points = self.loops.iter().flatten().filter(|r| r.is_point());
            points.any(|r| r.on.iter().all(|uv| (at(uv) - end).abs() <= near))
        };
        let ends = BoxSide::ALL.map(|side| {
            let on = if is_point(side) { &drawn } else { &within };
            side.at(on)
        });
        for (side, far) in BoxSide::ALL.into_iter().zip(&mut self.far) {
            if is_point(side) {
                *far = 0.0;
            }
        }
        let [u0, u1, v0, v1] = ends;
        self.over = Extent2d::from_bounds(u0, v0, u1, v1);
    }

    fn nearest_copy(&self, uv: Point2) -> Point2 {
        let m = self.middle();
        Point2::new(
            copy_near(uv.x, self.period[0], m.x),
            copy_near(uv.y, self.period[1], m.y),
        )
    }

    fn place(&self, uv: Point2) -> Place {
        let [u, v] = &self.scale;
        [u.length(uv.x), v.length(uv.y)]
    }

    fn params(&self, p: Place) -> Point2 {
        let [u, v] = &self.scale;
        Point2::new(u.param(p[0]), v.param(p[1]))
    }

    /// The parameters of a place, on the box curves are asked for over, and whether it is one of
    /// that: past it is only what a cut runs straight on over.
    fn held(&self, p: Place) -> (Point2, bool) {
        let (uv, low, high) = (self.params(p), self.over.min(), self.over.max());
        let on = Point2::new(uv.x.max(low.x).min(high.x), uv.y.max(low.y).min(high.y));
        let near = |off: f64, long: f64| off.abs() <= 1e-9 * long;
        let there = near(uv.x - on.x, high.x - low.x) && near(uv.y - on.y, high.y - low.y);
        (on, there)
    }

    /// How much of a turn, in its parameter round, the sheet covers with the faces on this cylinder or
    /// cone: with those of `all` joined to the `me`th, which this is, by edges they share. The surface
    /// is taken all round already.
    fn round_with(&self, k: &Kernel, (me, all): (usize, &[Own]), near: f64) -> Result<f64> {
        let (low, high, turn) = (self.drawn.min().x, self.drawn.max().x, self.period[0]);
        if turn <= 0.0 {
            return Ok(high - low);
        }
        let (mut joined, mut parts) = (vec![me], vec![[0.0, (high - low).min(turn)]]);
        let mut next = 0;
        while let Some(from) = joined.get(next).and_then(|i| all.get(*i)) {
            next += 1;
            for (i, o) in all.iter().enumerate() {
                if joined.contains(&i) || !from.shares_an_edge(o) {
                    continue;
                }
                let Some([a, b]) = self.turned_over(k, o, near)? else {
                    continue;
                };
                joined.push(i);
                let start = (a - low).rem_euclid(turn);
                let end = start + (b - a).min(turn);
                // What goes on past the turn is at its start.
                parts.push([start, end.min(turn)]);
                parts.push([0.0, end - turn]);
            }
        }
        parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let (mut covered, mut to) = (0.0, 0.0_f64);
        for [a, b] in parts {
            covered += (b - a.max(to)).max(0.0);
            to = to.max(b);
        }
        Ok(covered)
    }

    /// From where to where round this whole cylinder or cone the faces of `other` go; `None` where
    /// they don't lie on it.
    fn turned_over(&self, k: &Kernel, other: &Own, near: f64) -> Result<Option<[f64; 2]>> {
        if !matches!(other.surface.kind(), SurfaceKind::Cone(_)) {
            return Ok(None);
        }
        for p in other.loops.iter().flatten().flat_map(|r| &r.line) {
            let on = foot(k, &self.surface, &self.over, *p)?;
            if on.is_none_or(|(_, gap)| gap > near) {
                return Ok(None);
            }
        }
        let mut loops = other.loops.clone();
        self.feet(k, &self.over, &mut loops)?;
        let on = loops.iter().flatten().flat_map(|r| &r.on).map(|uv| uv.x);
        let (a, b) = on.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        });
        Ok((a <= b).then_some([a, b]))
    }

    /// Carries the surface on: an analytic one by `reach`, a B-spline one by `far` and only as far
    /// as it runs on. It is the one at the place `of.0` of `of.1`, all of the sheet's as they were
    /// read, where several are round; `near` is the length under which two places are one.
    fn carry(
        &mut self,
        k: &Kernel,
        (reach, far): (f64, f64),
        of: (usize, &[Own]),
        near: f64,
    ) -> Result<()> {
        if is_plain(&self.surface) {
            self.over = self.wider(reach);
            self.surface = widened(&self.surface, &self.over);
            self.far = [f64::INFINITY; 4];
        } else if let SurfaceKind::Cone(c) = self.surface.kind() {
            let c = c.clone();
            let [low, high] = self.turn(k, &c, reach)?;
            self.measure(k)?;
            // A side goes round at most half of what the sheet leaves of the turn, however many faces
            // it is drawn in: there it would come to the other side.
            let covered = self.round_with(k, of, near)?;
            let [u, _] = &self.scale;
            let whole = u.length(self.over.max().x) - u.length(self.over.min().x);
            let from = self.drawn.min().x;
            let own = u.length(from + covered) - u.length(from);
            let left = 0.5 * (1.0 - APART) * (whole - own).max(0.0);
            self.far = [left, left, low, high];
            return Ok(());
        } else if far > 0.0 {
            match carried_on(k, &self.surface, far) {
                Ok(on) => {
                    let runs = runs_on(k, &on, &self.drawn)?;
                    // As far as it runs on, and all of its own box where it cuts by that.
                    self.over = self.over.union(&runs.within);
                    (self.surface, self.far) = (on, runs.far);
                    self.stop_at_points();
                    if self.tool.is_some() {
                        let net = as_b_spline(k, &self.surface)?;
                        let over = net.map(|net| net.copy_sub_patch(&self.over)).transpose()?;
                        self.tool = over.map(Surface::from);
                    }
                }
                // Closed all round, or no way on past it: it stays as drawn.
                Err(SolidError::ExtendRefused { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        self.measure(k)
    }

    /// The knots along its `i`th parameter, where it is worked out on a net.
    fn knots(&self, k: &Kernel, i: usize) -> Result<Vec<f64>> {
        let net = self.surface.certified_net(k)?;
        let net = net.as_ref().and_then(|n| n.gw_nurb());
        Ok(net.map_or_else(Vec::new, |n| {
            if i == 0 { n.u_knots() } else { n.v_knots() }.to_vec()
        }))
    }

    /// Measures the surface along its two parameter lines through the middle of the sheet.
    fn measure(&mut self, k: &Kernel) -> Result<()> {
        let middle = self.middle();
        let (low, high) = (self.over.min(), self.over.max());
        let mut scales: [Scale; 2] = Default::default();
        let ends = [
            (low.x, high.x, self.drawn.min().x),
            (low.y, high.y, self.drawn.min().y),
        ];
        for (i, (scale, (a, b, zero))) in scales.iter_mut().zip(ends).enumerate() {
            let parts = if is_plain(&self.surface) { 1 } else { PARTS };
            let even = (0..=parts).map(|j| a + (b - a) * f64::from(j) / f64::from(parts));
            let mut ends: Vec<f64> = even.collect();
            // Its speed is smooth between two knots.
            ends.extend(self.knots(k, i)?.into_iter().filter(|t| *t > a && *t < b));
            ends.sort_by(f64::total_cmp);
            ends.dedup_by(|t, s| *t - *s <= 1e-9 * (b - a));
            let speed = |t: f64| {
                let at = if i == 0 {
                    Point2::new(t, middle.y)
                } else {
                    Point2::new(middle.x, t)
                };
                let way = ways(k, &self.surface, at)?;
                Ok(way.get(i).map_or(0.0, |w| w.length()))
            };
            let mut long = 0.0;
            for (s, t) in ends.iter().zip(ends.iter().skip(1)) {
                let part = Part::new([*s, *t], long, &speed)?;
                long = part.length(1.0);
                scale.0.push(part);
            }
            let from = scale.length(zero);
            scale.0.iter_mut().for_each(|p| p.middle -= from);
        }
        self.scale = scales;
        Ok(())
    }

    fn chart(&self, uses: &dyn Fn(usize) -> usize, near: f64) -> Chart {
        let mut rings: Vec<Vec<Side>> = Vec::new();
        for runs in &self.loops {
            let side = |r: &Run| {
                let on = r.on.iter().map(|uv| self.place(*uv));
                let mut line: Vec<(Place, f64)> = on.zip(r.at.iter().copied()).collect();
                line.dedup_by(|(a, _), (b, _)| {
                    crate::math::det::hypot(a[0] - b[0], a[1] - b[1]) <= near
                });
                let (line, at) = line.into_iter().unzip();
                Side {
                    edge: r.edge,
                    line,
                    at,
                    free: !r.is_point() && uses(r.edge) == 1 && self.far.iter().any(|f| *f > 0.0),
                    limit: f64::INFINITY,
                }
            };
            rings.push(runs.iter().map(side).filter(|s| s.line.len() > 1).collect());
        }
        let area = |ring: &[Side]| -> f64 {
            let all: Vec<Place> = ring.iter().flat_map(|s| s.line.iter().copied()).collect();
            0.5 * all
                .iter()
                .zip(all.iter().cycle().skip(1))
                .map(|(a, b)| cross2(*a, *b))
                .sum::<f64>()
        };
        let Some(outer) = (0..rings.len()).max_by(|a, b| {
            let size = |i: usize| rings.get(i).map_or(0.0, |r| area(r).abs());
            size(*a).total_cmp(&size(*b))
        }) else {
            return Chart::default();
        };
        let mut outline = rings.swap_remove(outer);
        // The face is on the left of its outline.
        if area(&outline) < 0.0 {
            turn_round(&mut outline);
        }
        for side in &mut outline {
            let (Some(a), Some(b)) = (side.line.first(), side.line.last()) else {
                continue;
            };
            let out = [b[1] - a[1], a[0] - b[0]];
            let past = BoxSide::ALL
                .into_iter()
                .zip(self.far)
                .max_by(|(x, _), (y, _)| {
                    let along = |s: &BoxSide| {
                        let d = if s.is_u() { out[0] } else { out[1] };
                        if s.is_high() {
                            d
                        } else {
                            -d
                        }
                    };
                    along(x).total_cmp(&along(y))
                });
            let point = side.edge >= POINTS;
            side.limit = past.map_or(f64::INFINITY, |(_, far)| if point { 0.0 } else { far });
        }
        for ring in &mut rings {
            if area(ring) > 0.0 {
                turn_round(ring);
            }
            for side in ring {
                side.free = false;
            }
        }
        Chart {
            outline,
            holes: rings,
            whole: Some([self.over.min(), self.over.max()].map(|uv| self.place(uv))),
        }
    }
}

/// Has the sides of a ring run the other way round.
fn turn_round(ring: &mut [Side]) {
    ring.reverse();
    for side in ring {
        side.line.reverse();
        side.at.reverse();
    }
}

/// Lays the sheets out, each carried on as far as the others can ask of it, or as drawn.
///
/// # Errors
/// The kernel's.
pub fn lay_out(k: &Kernel, sheets: &mut [Drawn], carried: bool) -> Result<()> {
    lay_out_as(k, sheets, carried, carried)
}

/// The curves a list laid out shares ([`laid_out`]).
#[derive(Debug)]
pub struct LaidOut {
    /// The curves, each between two of its sheets.
    pub curves: Vec<Shared>,
    /// The sheets on a B-spline surface, where those had to stay as drawn, and why: how far such a
    /// sheet stops short of one it isn't cut with is not known.
    pub as_drawn: Option<(Vec<usize>, SolidError)>,
}

/// Lays `sheets` out as [`lay_out`] does, and finds the curves they share ([`shared`]). A B-spline
/// surface carried on can pass so near itself that such a curve isn't found on it: then those
/// surfaces stay as drawn, and their sheets are cut and not continued.
///
/// # Errors
/// Those of both.
pub fn laid_out(k: &mut Kernel, sheets: &mut [Drawn], carried: bool) -> Result<LaidOut> {
    let read = sheets.to_vec();
    lay_out(k, sheets, carried)?;
    let (curves, as_drawn) = match shared(k, sheets) {
        Err(why @ SolidError::InvalidInput { .. }) if carried => {
            sheets.iter_mut().zip(read).for_each(|(s, r)| *s = r);
            lay_out_as(k, sheets, carried, false)?;
            let round = |o: &Own| matches!(o.surface.kind(), SurfaceKind::Cone(_));
            let bent = |s: &Drawn| s.owns.iter().any(|o| !is_plain(&o.surface) && !round(o));
            let on = sheets.iter().enumerate().filter(|(_, s)| bent(s));
            let on = on.map(|(i, _)| i).collect();
            (shared(k, sheets)?, Some((on, why)))
        }
        found => (found?, None),
    };
    Ok(LaidOut { curves, as_drawn })
}

/// [`lay_out`], the B-spline surfaces `bent` or as drawn.
fn lay_out_as(k: &Kernel, sheets: &mut [Drawn], carried: bool, bent: bool) -> Result<()> {
    let boxes: Vec<(Point3, Point3)> = sheets.iter().map(|s| (s.low, s.high)).collect();
    let all = boxes.iter().flat_map(|(a, b)| {
        boxes
            .iter()
            .map(move |(c, d)| a.distance(*d).max(b.distance(*c)))
    });
    let whole = all.fold(0.0, f64::max);
    for (i, sheet) in sheets.iter_mut().enumerate() {
        k.check_cancelled(OP)?;
        let size = sheet.laid.size;
        let mut far = 0.0_f64;
        for (_, (low, high)) in boxes.iter().enumerate().filter(|(j, _)| *j != i) {
            let gap = |a: f64, b: f64, c: f64, d: f64| (c - b).max(a - d).max(0.0);
            let apart = Vec3::new(
                gap(sheet.low.x, sheet.high.x, low.x, high.x),
                gap(sheet.low.y, sheet.high.y, low.y, high.y),
                gap(sheet.low.z, sheet.high.z, low.z, high.z),
            );
            let round = sheet.low.distance(*high).max(sheet.high.distance(*low));
            // Farther than its own length a sheet goes only to a surface 45 degrees or more off.
            let ask = size
                .max(std::f64::consts::SQRT_2 * round)
                .min(SPLINE * size);
            if apart.length() <= ask {
                far = far.max(ask);
            }
        }
        let reach = (FARTHEST + 1.0) * size + whole;
        sheet.lay_out(
            k,
            if carried { reach } else { size + whole },
            if bent { far } else { 0.0 },
        )?;
    }
    Ok(())
}

/// The parts of a polyline of parameters, each within one period of the middle of its outline, all
/// in the chart of `on`.
type Split = Vec<[Point2; 2]>;

/// `line` with the places of the surface `own`, the `which`th of each, moved to the copies nearest
/// its outline along u (`way` 0) or v (1), and parted where it runs past half a turn from there.
fn unrolled(own: &Own, which: usize, way: usize, line: Split) -> Vec<Split> {
    let period = own.period.get(way).copied().unwrap_or(0.0);
    if period <= 0.0 {
        return vec![line];
    }
    let along = |q: Point2| if way == 0 { q.x } else { q.y };
    let low = along(own.middle()) - 0.5 * period;
    let u = |p: &[Point2; 2]| p.get(which).map_or(0.0, |q| along(*q));
    let with = |p: &[Point2; 2], x: f64| {
        let mut p = *p;
        if let Some(q) = p.get_mut(which) {
            *(if way == 0 { &mut q.x } else { &mut q.y }) = x;
        }
        p
    };
    let mut out: Vec<Split> = vec![Vec::new()];
    let mut turn = 0.0;
    for (i, p) in line.iter().enumerate() {
        let x = u(p);
        let Some(before) = i.checked_sub(1).and_then(|j| line.get(j)) else {
            let mid = line
                .get(1)
                .map_or(x, |q| 0.5 * (x + copy_near(u(q), period, x)));
            turn = ((low - mid) / period).ceil();
            out.last_mut()
                .into_iter()
                .for_each(|l| l.push(with(p, x + turn * period)));
            continue;
        };
        let from = u(before) + turn * period;
        let mut to = copy_near(x, period, from);
        let end = if to > low + period { low + period } else { low };
        if to > low + period || to < low {
            let t = if to == from {
                0.0
            } else {
                (end - from) / (to - from)
            };
            let part =
                |a: Point2, b: Point2| Point2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            let cut = [part(before[0], p[0]), part(before[1], p[1])];
            out.last_mut()
                .into_iter()
                .for_each(|l| l.push(with(&cut, end)));
            let shift = if to > low + period { -period } else { period };
            to += shift;
            out.push(vec![with(&cut, end + shift)]);
        }
        turn = ((to - x) / period).round();
        out.last_mut().into_iter().for_each(|l| l.push(with(p, to)));
    }
    out.retain(|l| l.len() > 1);
    out
}

/// `line` parted where it goes through a point the surface `own`, which cuts as `by`, closes to, the
/// `which`th of each: its place there is beside the one it comes from, or goes on to. `near`: how
/// wide that point is at most.
fn through_points(
    k: &Kernel,
    (own, by): (&Own, &Cutting),
    which: usize,
    line: Split,
    near: f64,
) -> Result<Vec<Split>> {
    // A sphere has its two points also where the sheet ends before them.
    let sphere = matches!(own.surface.kind(), SurfaceKind::Sphere(_));
    if !sphere && !own.loops.iter().flatten().any(Run::is_point) {
        return Ok(vec![line]);
    }
    let mut out: Vec<Split> = vec![Vec::new()];
    let place = |i: Option<usize>| line.get(i?)?.get(which).copied();
    for (i, p) in line.iter().enumerate() {
        let Some(uv) = place(Some(i)) else { continue };
        let long = long_at(k, &by.surface, &by.over, uv)?;
        let ends = [place(i.checked_sub(1)), place(Some(i + 1))];
        if long[0].min(long[1]) > near {
            out.last_mut().into_iter().for_each(|l| l.push(*p));
            continue;
        }
        for (after, to) in ends.into_iter().enumerate() {
            let Some(to) = to else { continue };
            let mut p = *p;
            if let Some(q) = p.get_mut(which) {
                *q = along_the_point(uv, long, to);
            }
            if after == 1 {
                out.push(Vec::new());
            }
            out.last_mut().into_iter().for_each(|l| l.push(p));
        }
    }
    out.retain(|l| l.len() > 1);
    Ok(out)
}

impl Drawn {
    /// Its surfaces, in the order of its charts, as they cut the sheet `target`.
    fn cutting<'a>(&'a self, k: &mut Kernel, target: &Drawn) -> Result<Vec<Cutting<'a>>> {
        let mut found = Vec::new();
        for own in &self.owns {
            let as_it_is = Cutting {
                surface: Cow::Borrowed(&own.surface),
                over: own.over,
                from: None,
            };
            let continued = match &own.tool {
                Some(tool) => straight_into(k, tool, target)?,
                None => None,
            };
            found.push(continued.unwrap_or(as_it_is));
        }
        Ok(found)
    }
}

/// The B-spline surface `tool` continued straight, where a cut by it would end inside the sheet
/// `target`; none where it doesn't, and where it can't be continued: it cuts as far as it goes then.
/// So it does for the cutter, too, where the question itself fails.
fn straight_into(
    k: &mut Kernel,
    tool: &Surface,
    target: &Drawn,
) -> Result<Option<Cutting<'static>>> {
    let mut brep = target.brep.clone_standing_for_self()?;
    let all = faces(&brep, None)?;
    let Some(region) = faces_box(k, &mut brep, &all)? else {
        return Ok(None);
    };
    let tol = brep.tolerance();
    let mut into = Target {
        brep: &mut brep,
        faces: &all,
        solid: false,
    };
    let c = match reached(k, tool, &mut into, &region, tol) {
        Ok(Reached::Continued(c)) => *c,
        Err(e) if e.is_cancelled() => return Err(e),
        Ok(Reached::AsItIs | Reached::Refused(_)) | Err(_) => return Ok(None),
    };
    Ok(Some(Cutting {
        over: c.surface.natural_uv_domain_with_nurb(k)?,
        surface: Cow::Owned(c.surface),
        from: Some(tool.natural_uv_domain_with_nurb(k)?),
    }))
}

/// The curves each two of `sheets`, laid out, share: each of the two surfaces as it cuts the other
/// sheet (`Cutting`).
///
/// # Errors
/// `InvalidInput` where a curve can't be found close enough to its surfaces; the kernel's.
pub fn shared(k: &mut Kernel, sheets: &[Drawn]) -> Result<Vec<Shared>> {
    let mut out: Vec<Shared> = Vec::new();
    for (i, a) in sheets.iter().enumerate() {
        for (j, b) in sheets.iter().enumerate().skip(i + 1) {
            k.check_cancelled(OP)?;
            let size = a.laid.size.min(b.laid.size);
            // The ends in space of each piece so far, with its place in `out`.
            let mut ends: Vec<(usize, [Point3; 2])> = Vec::new();
            let (on_b, on_a) = (a.cutting(k, b)?, b.cutting(k, a)?);
            for (c, (x, by_x)) in a.owns.iter().zip(&on_b).enumerate() {
                for (d, (y, by_y)) in b.owns.iter().zip(&on_a).enumerate() {
                    let near = 3e-6 * size;
                    let chord = 30.0 * near;
                    let both = [&*by_x.surface, &*by_y.surface];
                    for s in sections(k, both, [&by_x.over, &by_y.over], near, chord)? {
                        if s.off > OFF * size {
                            return Err(missing(
                                "a shared curve not found close enough to its surfaces",
                            ));
                        }
                        let at = s
                            .params
                            .get(s.params.len() / 2)
                            .ok_or_else(|| missing("a shared curve"))?;
                        let turn = normal(k, both[0], at[0])?.dot(normal(k, both[1], at[1])?);
                        let wide = turn.abs() <= std::f64::consts::FRAC_1_SQRT_2 + 1e-6;
                        // A straight one is found as it is.
                        let within = if s.params.len() > 2 {
                            near + chord
                        } else {
                            0.0
                        };
                        // Asked before it is parted: only its own two ends run on.
                        let past = [s.params.first(), s.params.last()]
                            .map(|p| p.is_some_and(|[p, q]| by_x.is_past(*p) || by_y.is_past(*q)));
                        let mut parts = Vec::new();
                        for l in through_points(k, (x, by_x), 0, s.params, near)? {
                            parts.extend(through_points(k, (y, by_y), 1, l, near)?);
                        }
                        let mut parted = parts;
                        for (own, which) in [(x, 0), (y, 1)] {
                            for way in [0, 1] {
                                let all = parted.into_iter();
                                parted = all.flat_map(|l| unrolled(own, which, way, l)).collect();
                            }
                        }
                        let last = parted.len().saturating_sub(1);
                        for (n, line) in parted.into_iter().enumerate() {
                            let end = |p: Option<&[Point2; 2]>| match p {
                                Some(p) => both[0].evaluate_point(k, p[0]),
                                None => Err(missing("a shared curve")),
                            };
                            ends.push((out.len(), [end(line.first())?, end(line.last())?]));
                            let line = line
                                .iter()
                                .map(|p| [x.place(p[0]), y.place(p[1])])
                                .collect();
                            out.push(Shared {
                                sheets: [i, j],
                                charts: [c, d],
                                chain: out.len(),
                                line,
                                within,
                                wide,
                                past: [n == 0 && past[0], n == last && past[1]],
                            });
                        }
                    }
                }
            }
            // Pieces that meet at their ends are one curve.
            for (n, (p, of)) in ends.iter().enumerate() {
                for (q, to) in ends.iter().skip(n + 1) {
                    let meet = of
                        .iter()
                        .any(|e| to.iter().any(|f| e.distance(*f) <= MEETS * size));
                    let chain = |i: usize| out.get(i).map(|s| s.chain);
                    if let (true, Some(one), Some(other)) = (meet, chain(*p), chain(*q)) {
                        out.iter_mut()
                            .filter(|s| s.chain == other)
                            .for_each(|s| s.chain = one);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Whether the straight way in chart `chart` of `sheet` ends turned less than 45 degrees from where
/// it starts; not where there is no such chart, nor past where the sheet's surface runs on.
///
/// # Errors
/// The evaluation's.
pub fn straight(k: &Kernel, sheet: &Drawn, chart: usize, [from, to]: [Place; 2]) -> Result<bool> {
    let Some(own) = sheet.owns.get(chart) else {
        return Ok(false);
    };
    let [(start, one), (end, two)] = [from, to].map(|p| own.held(p));
    if !one || !two {
        return Ok(false);
    }
    let way = |at: Point2| -> Result<Vec3> {
        let [u, v] = ways(k, &own.surface, at)?;
        let unit = |w: Vec3| w * (1.0 / w.length().max(f64::MIN_POSITIVE));
        Ok(unit(u) * (to[0] - from[0]) + unit(v) * (to[1] - from[1]))
    };
    let (a, b) = (way(start)?, way(end)?);
    Ok(a.dot(b) >= std::f64::consts::FRAC_1_SQRT_2 * a.length() * b.length())
}

impl Drawn {
    /// How far the length `by`, past the side `edge`, is at the middle of that edge, where a sheet's
    /// extension is measured: a cone is not as wide there as where it is unrolled. With it, whether
    /// the side goes round a cylinder or cone. Those are continued first: past an end of it the
    /// middle of the edge moves, and with it the length.
    ///
    /// # Errors
    /// The evaluation's.
    pub fn at_the_edge(&self, k: &Kernel, edge: usize, by: f64) -> Result<(bool, f64)> {
        let runs = |o: &Own| o.loops.iter().flatten().position(|r| r.edge == edge);
        let found = self.owns.iter().find_map(|o| {
            let run = o.loops.iter().flatten().nth(runs(o)?)?;
            Some((o, run))
        });
        let Some((own, run)) = found.filter(|(o, _)| !is_plain(&o.surface)) else {
            return Ok((false, by));
        };
        let half = |(_, [a, b]): &(_, [f64; 2])| (a - 0.5) * (b - 0.5) <= 0.0;
        let on = run.on.iter().zip(run.on.iter().skip(1));
        let at = run.at.iter().zip(run.at.iter().skip(1));
        let mut parts = on.zip(at.map(|(a, b)| [*a, *b]));
        let (Some(((p, q), [a, b])), Some(first), Some(last)) =
            (parts.find(half), run.on.first(), run.on.last())
        else {
            return Ok((false, by));
        };
        let t = if a == b { 0.0 } else { (0.5 - a) / (b - a) };
        let here = Point2::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y));
        let (from, to) = (own.place(*first), own.place(*last));
        let across = (to[0] - from[0]).abs() < (to[1] - from[1]).abs();
        let middle = own.middle();
        let (i, unrolled) = if across {
            (0, Point2::new(here.x, middle.y))
        } else {
            (1, Point2::new(middle.x, here.y))
        };
        let speed = |uv: Point2| -> Result<f64> {
            let ways = ways(k, &own.surface, uv)?;
            Ok(ways.get(i).map_or(0.0, |w| w.length()))
        };
        let wide = speed(unrolled)?.max(f64::MIN_POSITIVE);
        let round = across && matches!(own.surface.kind(), SurfaceKind::Cone(_));
        Ok((round, by * speed(here)? / wide))
    }
}

/// The point in space of a place on a shared curve.
///
/// # Errors
/// `InvalidInput` where there is no such curve; the evaluation's.
pub fn point_at(
    k: &Kernel,
    sheets: &[Drawn],
    shared: &[Shared],
    (of, t): OnCurve,
) -> Result<Point3> {
    let s = shared
        .get(of)
        .ok_or_else(|| missing("a place on a shared curve"))?;
    // One of the two may run straight on there, past its surface.
    let mut found = Vec::new();
    for (which, (sheet, chart)) in s.sheets.iter().zip(&s.charts).enumerate() {
        let own = sheets.get(*sheet).and_then(|x| x.owns.get(*chart));
        let own = own.ok_or_else(|| missing("a place on a shared curve"))?;
        found.push((own, own.held(s.place(which, t))));
    }
    let on = found.iter().find(|(_, (_, there))| *there);
    let (own, (uv, _)) = on
        .or_else(|| found.first())
        .ok_or_else(|| missing("a place on a shared curve"))?;
    own.surface.evaluate_point(k, *uv)
}

#[cfg(test)]
#[path = "sheet_layout_tests.rs"]
mod tests;
