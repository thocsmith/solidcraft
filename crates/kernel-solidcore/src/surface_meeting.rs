//! Which sheets of a list meet, each continued where it stops short of another (#37040): the
//! first half of a mutual trim of three or more sheets ([`sheets_meeting`]). The second is a trim
//! of each by those it meets alone ([`crate::trim_by_met_sheet`]).
//!
//! Everything is decided from the sheets as they are, before any is changed, so the answer
//! doesn't depend on the order they are listed in:
//!
//! 1. **Pairs that meet as they are** touch or cross ([`touching`]); so do two that cross only
//!    where one of them is continued ([`crossings`]).
//! 2. **A side faces a sheet** where, at some station along it, all of these hold ([`landing`]):
//!    - it is short of that sheet's surface there;
//!    - going on across the side, in its own surface, heads nearer straight at the line where the
//!      two surfaces meet than along it ([`ACROSS`]). A side that runs down to the line, like the
//!      end of a wall standing on a floor, does not face the floor; nor does one of a surface
//!      parallel to the other there ([`LEVEL`]);
//!    - it gets there within its own face's length in that direction, so that a face at most
//!      doubles; or it is to go farther ([`How::far`]), and the two surfaces run more across
//!      than beside each other there (45° or more apart), or one of the two would otherwise meet
//!      nothing. Two that touch as they are go no farther than that length. Two sheets on
//!      opposite sides of a base that lean toward each other a few degrees would meet too,
//!      hundreds of millimetres off: they are not meant to, and a note says they are left apart
//!      ([`left_apart`]);
//!    - it lands on that sheet, or past a side of it that is continued as well ([`settled`]), and
//!      that side would not go through this sheet first: two curved surfaces can meet twice, and
//!      all past the first place is cut away ([`landed`]).
//!
//!    A side is asked along all the length it will have, the stretch it gains past an end when the
//!    next side is continued included ([`lengthened`]).
//! 3. **What another sheet cuts away counts for nothing**: a station on the far side of a sheet
//!    this one meets, the one it faces included, seen from the points to keep, is left out
//!    ([`is_kept`]): a side never comes to a sheet from the side of it that goes. So is one that
//!    is to go far and would go through such a sheet on its way.
//! 4. **Each sheet is continued once**, at all its facing sides together and past all they face
//!    ([`continued_past`]). Continued to one sheet and cut, then to the next, the corner between
//!    the two would lie on the first cut's tangent, not on the sheet that made it (#37041).
//!
//! Lengths and angles are first order on a B-spline sheet beyond its own end, where its surface
//! is taken to go on straight. An analytic surface is followed as it is.

use std::collections::{BTreeMap, BTreeSet};

use solidcore_ops::eval_curve::ExactCurve;
use solidcore_ops::ruled_strip::far_tolerance;
use solidcore_record::{Vec3, brep};
use solidcraft_geom::prelude::*;

use crate::body::Body;
use crate::distance::Members;
use crate::splitface::{SplitTool, ToolSide};
use crate::surface_trim::{check_keep, distance_to, halted, said, touch_of, unmeasured};
use crate::{KernelError, Result, TrimKeep};

/// One sheet of a list trimmed by one another, over solidcore's body.
pub type ListedSheet<'a> = solidcraft_kernel_api::op_values::ListedSheet<'a, Body>;
/// How the sheets of a list meet ([`sheets_meeting`]), over solidcore's body.
pub type SheetsMeeting = solidcraft_kernel_api::op_values::SheetsMeeting<Body>;

/// Where a side is asked what it faces ([`stations`]): in the middles of this many equal parts of
/// its interval, and this fraction of it from each end, where it may be short in a corner alone.
/// Not at the ends themselves, which the next side shares.
const PARTS: usize = 9;
const FROM_END: f64 = 1e-4;
/// How many parts a side or a face's edge is traced in, for the direction out of it near a point and for how far the
/// face runs back from a side.
const TRACED: usize = 32;
/// The cosine of the angle within which going on across a side heads at the line where two
/// surfaces meet: half a right angle, which tells across it from along it. A side at exactly that
/// angle does not face it.
const ACROSS: f64 = std::f64::consts::FRAC_1_SQRT_2 + 1e-6;
/// The least slope at which one surface comes nearer another. Under it the two run level.
const LEVEL: f64 = 1e-3;
/// How far a side is asked for what it faces, in its sheet's size: as far as a mutual trim of two
/// extends one to the other.
const FARTHEST: f64 = 50.0;
/// Most steps on the way from a side to what it faces ([`way_to`]).
const STEPS: usize = 64;
/// Most halvings of a step that would pass through the surface it heads for.
const HALVINGS: usize = 40;
/// At how many places on its way a strip is asked what it goes through ([`crossings`]).
const LEVELS: usize = 4;
/// How far a sheet is continued, in the longest way any of its sides has to go, each tried in
/// turn until its far edges lie past what it faces ([`continued_past`]). The first is twice the
/// room an extension up to a target starts with (1.25: a path on a curved surface is longer than
/// it is straight), because the corner beyond the end of a side has farther to go than any point
/// of the side. Shorter, where that ran through a narrow sheet and out behind it, or was more than
/// the surface carries; longer, where a far edge still falls short.
const ROOMS: [f64; 4] = [2.5, 1.25, 5.0, 10.0];
/// The least a sheet is continued, in its size: a gap a little over the tolerance is no distance
/// to continue a surface by.
const LEAST: f64 = 1e-3;

/// A point of an edge of a face: the unit direction out of the face across the edge, and the
/// normal of the face's surface.
#[derive(Clone, Copy)]
struct Station {
    at: Vec3,
    out: Vec3,
    normal: Vec3,
}

/// The fractions of an interval at which a side is asked what it faces.
fn stations() -> impl Iterator<Item = f64> {
    let middles = (0..PARTS).map(|i| (i as f64 + 0.5) / PARTS as f64);
    std::iter::once(FROM_END).chain(middles).chain(std::iter::once(1.0 - FROM_END))
}

/// An end of a side where the next side of its face, a free one, meets it. The side grows longer
/// there when that one is continued.
struct End {
    at: Vec3,
    /// The unit direction along the side, on past its end.
    on: Vec3,
    /// The next side, by its place in [`Sheet::sides`].
    next: usize,
}

/// An edge of a face, as that face has it.
struct Side {
    edge: usize,
    face: usize,
    /// On the outer boundary of the sheet: it can be continued.
    free: bool,
    middle: Vec3,
    stations: Vec<Station>,
    traced: Vec<Station>,
    /// Where it starts and stops, each with the direction along it on past there; none where the
    /// curve has no direction.
    limits: [Option<(Vec3, Vec3)>; 2],
    ends: Vec<End>,
}

impl Side {
    /// The direction out of the face across this edge, near `p`.
    fn out_near(&self, p: Vec3) -> Option<Vec3> {
        self.nearest(p).map(|s| s.out)
    }

    /// The place along this side nearest to `p`.
    fn nearest(&self, p: Vec3) -> Option<&Station> {
        self.traced.iter().min_by(|a, b| a.at.dist(p).total_cmp(&b.at.dist(p)))
    }
}

/// A sheet of the list, read once.
struct Sheet<'a> {
    name: &'a str,
    body: &'a Body,
    keep: &'a [Vec3],
    touch: f64,
    /// The surface of each face, continued.
    faces: Vec<ToolSide>,
    sides: Vec<Side>,
}

impl<'a> Sheet<'a> {
    fn read(listed: &ListedSheet<'a>) -> Result<Sheet<'a>> {
        let ListedSheet { name, body, keep } = *listed;
        body.require_brep("trim")?;
        if !body.is_surface() {
            return Err(KernelError::Invalid(format!("`{name}` is a solid: a mutual trim takes surfaces")));
        }
        check_keep(&TrimKeep::Regions(keep))?;
        let faces: Vec<ToolSide> =
            (0..body.face_count()).map(|face| ToolSide::of_as_it_is(&SplitTool::Face { body, face }, body)).collect::<Result<_>>()?;
        let mut sides = Vec::new();
        for (edge, e) in body.record().edges.iter().enumerate() {
            for u in &e.uses {
                // A seam of one face (a tube's) is no side of it.
                if e.uses.iter().filter(|v| v.face == u.face).count() > 1 {
                    continue;
                }
                let face = u.face as usize;
                let Some(surface) = faces.get(face) else { continue };
                let free = e.uses.len() == 1 && u.r#loop == 0;
                sides.extend(side(body, surface, e, [edge, face], free)?);
            }
        }
        let touch = touch_of(body);
        let ends: Vec<Vec<End>> = (0..sides.len()).map(|k| ends_of(&sides, k, touch)).collect();
        for (side, ends) in sides.iter_mut().zip(ends) {
            side.ends = ends;
        }
        Ok(Sheet { name, body, keep, touch, faces, sides })
    }

    /// How far face `face` runs back from `p`, against the direction `out`.
    fn behind(&self, face: usize, p: &Station) -> f64 {
        let back = |s: &Station| (p.at - s.at).dot(p.out);
        self.sides.iter().filter(|s| s.face == face).flat_map(|s| &s.traced).map(back).fold(0.0, f64::max)
    }

    /// Which sides of this sheet `q`, a point of the surface of its face `face` continued, lies
    /// past, by their places in `sides`, and how far past each: none where it is on the face.
    /// `None` where it lies past a join of two faces, or in a hole: no side can be continued to it.
    fn past(&self, face: usize, q: Vec3, tol: f64) -> Result<Option<Vec<(usize, f64)>>> {
        let foot = crate::distance::point_closest(q, self.body, Members::Faces(&[face]))?.ok_or_else(unmeasured)?;
        if foot.distance <= tol {
            return Ok(Some(Vec::new()));
        }
        let mut past = Vec::new();
        for (k, side) in self.sides.iter().enumerate().filter(|(_, s)| s.face == face) {
            if distance_to(foot.to, self.body, Members::Edges(&[side.edge]))? > tol {
                continue;
            }
            let Some(out) = side.out_near(foot.to) else { return Ok(None) };
            let by = (q - foot.to).dot(out);
            if by > tol {
                if !side.free {
                    return Ok(None);
                }
                past.push((k, by));
            }
        }
        Ok((!past.is_empty()).then_some(past))
    }
}

/// The ends of side `k` at which the next side of its face can be continued as well.
fn ends_of(sides: &[Side], k: usize, touch: f64) -> Vec<End> {
    let Some(side) = sides.get(k).filter(|s| s.free) else { return Vec::new() };
    let meets = |other: &Side, at: Vec3| other.limits.iter().flatten().any(|(p, _)| p.dist(at) <= 2.0 * touch);
    let next = |at: Vec3| sides.iter().enumerate().position(|(l, s)| l != k && s.free && s.face == side.face && meets(s, at));
    side.limits.iter().flatten().filter_map(|(at, on)| Some(End { at: *at, on: *on, next: next(*at)? })).collect()
}

/// Edge `edge` of face `face` of `body` (`e` in its record), whose surface is `surface`. `None`
/// for one with no direction out of the face (a pole).
fn side(body: &Body, surface: &ToolSide, e: &brep::Edge, [edge, face]: [usize; 2], free: bool) -> Result<Option<Side>> {
    let inward = match body.edge_inward(edge, face) {
        Ok(v) => Vec3::from(v),
        Err(e) if halted(&e) => return Err(e),
        Err(_) => return Ok(None),
    };
    let curve = ExactCurve::read(e.parameters()).map_err(|err| KernelError::Failed(format!("trim: an edge's curve: {err}")))?;
    let station = |fraction: f64| -> Option<Station> {
        let (at, along) = curve.at(e.interval, fraction)?;
        let normal = surface.foot(at)?.normal;
        Some(Station { at, out: normal.cross(along).normalized()?, normal })
    };
    let Some(middle) = station(0.5) else { return Ok(None) };
    // Which of the two ways across the edge is out is the same all along it.
    let turned = if middle.out.dot(inward) > 0.0 { -1.0 } else { 1.0 };
    let at = |fraction: f64| station(fraction).map(|s| Station { out: s.out * turned, ..s });
    // An end, with the direction along the edge on past it: away from the point `inner` of it.
    let limit = |end: f64, inner: f64| -> Option<(Vec3, Vec3)> {
        let ((p, along), (q, _)) = (curve.at(e.interval, end)?, curve.at(e.interval, inner)?);
        Some((p, along.normalized()? * if along.dot(p - q) < 0.0 { -1.0 } else { 1.0 }))
    };
    Ok(Some(Side {
        edge,
        face,
        free,
        middle: middle.at,
        stations: stations().filter_map(at).collect(),
        traced: (0..=TRACED).filter_map(|i| at(i as f64 / TRACED as f64)).collect(),
        limits: [limit(0.0, FROM_END), limit(1.0, 1.0 - FROM_END)],
        ends: Vec::new(),
    }))
}

/// A station of a side that faces another sheet, and where it lands.
struct Landing {
    /// The sheet and its side, by their places.
    from: (usize, usize),
    /// Where the station is past the end of its side: what has to hold for it to be there.
    with: Option<Next>,
    at: Vec3,
    /// The sheet it faces, and the face of it.
    to: usize,
    face: usize,
    /// Which side of that face's surface the station is on: 1 or -1.
    sign: f64,
    /// How far it has to go: nowhere where its side goes through the sheet.
    gap: f64,
    /// The sides of that sheet it lands past, by their places, and how far past each.
    past: Vec<(usize, f64)>,
    /// Where it lands.
    lands: Vec3,
    how: How,
}

/// The next side of a face, continued to face `face` of sheet `to`: the side before it gains a
/// stretch by that ([`lengthened`]).
type Next = (usize, usize, usize);

/// A stretch a side gains past an end: the sheet and the side, what it takes, and where the side is
/// asked along it, from that end on.
struct Stretch {
    from: (usize, usize),
    with: Next,
    stations: Vec<Station>,
}

/// What a sheet gains where a side of it is continued to the sheet it faces, all of it and not
/// its outline alone: a low sheet standing on a floor can lie wholly within what a higher one
/// gains on its way down.
struct Strip {
    from: (usize, usize),
    /// The side, and what it is continued to.
    with: Next,
    /// Lines over it: along the side, at [`LEVELS`] places on the way, the last where it lands;
    /// and the way at each end.
    lines: Vec<Vec<Vec3>>,
}

/// How a station comes to the sheet it faces.
#[derive(Clone, Copy)]
struct How {
    /// Its side goes through that sheet there, and need not be continued to it ([`crossings`]).
    crosses: bool,
    /// It, or a side it lands past, has farther to go than its own face is long that way.
    far: bool,
    /// The two surfaces run more across than beside each other where it lands: 45° or more apart.
    across: bool,
}

impl Landing {
    /// Whether it counts however far it is: the two close a corner. Two that run beside each other
    /// are far apart where they meet because they are nearly parallel, not because either stops
    /// short.
    fn meant(&self) -> bool {
        !self.how.far || self.how.across
    }
}

/// A way from a side to a surface it heads for ([`way_to`]).
struct Way {
    /// How long it is, and where it ends.
    gone: f64,
    at: Vec3,
    /// Which side of the other surface it comes from: 1 or -1.
    sign: f64,
    /// [`How::across`].
    across: bool,
}

/// The way from `p`, a station of a face whose surface is `own`, across its side in that surface
/// to `other`. `None` where it does not head there, or it is farther than `longest`. `length` is
/// how long the face is that way.
fn way_to(own: &ToolSide, p: &Station, other: &ToolSide, touch: f64, length: f64, longest: f64) -> Option<Way> {
    let foot = other.foot(p.at)?;
    let sign = if foot.offset < 0.0 { -1.0 } else { 1.0 };
    let mut left = foot.offset * sign;
    if left <= touch {
        return None;
    }
    // Straight at the line where the surfaces meet: down the slope of the distance to the other,
    // within this one's tangent plane.
    let mut up = foot.normal * sign;
    let straight = p.normal * up.dot(p.normal) - up;
    let slope = straight.len();
    if slope <= LEVEL || p.out.dot(straight) <= ACROSS * slope {
        return None;
    }
    let (mut at, mut heading, mut gone) = (p.at, p.out, 0.0);
    for _ in 0..STEPS {
        let falls = -heading.dot(up);
        if falls <= LEVEL {
            return None;
        }
        // As far as the other would be if both were flat, in steps short enough to follow a
        // curved one (longer ones far out, or a long way would take too many), and never through
        // the other.
        let mut step = (left / falls).min(if gone > length { gone / 4.0 } else { length / 8.0 });
        let mut ahead = None;
        for _ in 0..HALVINGS {
            let q = at + heading * step;
            let on = own.foot(q)?;
            let q = q - on.normal * on.offset;
            let foot = other.foot(q)?;
            if foot.offset * sign >= -touch {
                ahead = Some((q, on.normal, foot));
                break;
            }
            step *= 0.5;
        }
        let (q, normal, foot) = ahead?;
        gone += (q - at).len();
        if gone > longest {
            return None;
        }
        (at, left, up) = (q, foot.offset * sign, foot.normal * sign);
        if left <= touch {
            return Some(Way { gone, at, sign, across: normal.dot(up).abs() <= ACROSS });
        }
        heading = (heading - normal * heading.dot(normal)).normalized()?;
    }
    None
}

/// Where station `p` of side `k` of sheet `from` lands on face `face` of sheet `to`, if it faces
/// it (see the module's rule); whether the sides it lands past are continued too is for
/// [`settled`].
fn landing(sheets: &[Sheet], (from, k): (usize, usize), with: Option<Next>, p: &Station, to: usize, face: usize) -> Result<Option<Landing>> {
    let (Some(x), Some(y)) = (sheets.get(from), sheets.get(to)) else { return Ok(None) };
    let (Some(side), Some(other)) = (x.sides.get(k), y.faces.get(face)) else { return Ok(None) };
    let Some(own) = x.faces.get(side.face) else { return Ok(None) };
    // Short by its own measure, as its cut asks it: a small sheet can be short of a large one by
    // less than what counts as touching for the large one.
    let length = x.behind(side.face, p) + x.touch;
    let Some(way) = way_to(own, p, other, x.touch, length, length.max(FARTHEST * x.body.size())) else { return Ok(None) };
    let (gap, q, mut far) = (way.gone, way.at, way.gone > length);
    let Some((past, short)) = landed(x, side.face, y, face, q)? else { return Ok(None) };
    far |= short;
    let how = How { crosses: false, far, across: way.across };
    Ok(Some(Landing { from: (from, k), with, at: p.at, to, face, sign: way.sign, gap, past, lands: q, how }))
}

/// Which sides of `y` the point `q` of the surface of its face `face` lies past, where face `own`
/// of `x` comes to it ([`past_no_more_than_far`]). `None` where no side can be continued to it, or
/// one would go through `x` on its way there: two curved surfaces can meet twice, and of a sheet
/// continued to the second place all past the first is cut away.
fn landed(x: &Sheet, own: usize, y: &Sheet, face: usize, q: Vec3) -> Result<Option<(Vec<(usize, f64)>, bool)>> {
    let touch = x.touch.max(y.touch);
    let Some((past, far)) = past_no_more_than_far(y, face, q, touch)? else { return Ok(None) };
    let (Some(cuts), Some(surface)) = (x.faces.get(own), y.faces.get(face)) else { return Ok(None) };
    for (l, _) in &past {
        let Some(start) = y.sides.get(*l).and_then(|side| side.nearest(q)) else { return Ok(None) };
        let Some(through) = first_through(cuts, surface, start.at, q, touch) else { continue };
        if past_no_more_than_far(x, own, through, touch)?.is_some_and(|(_, far)| !far) {
            return Ok(None);
        }
    }
    Ok(Some((past, far)))
}

/// Which sides of sheet `y` the point `q` of the surface of its face `face` lies past
/// ([`Sheet::past`]), and whether it is past one by more than the face is long that way. `None`
/// where no side can be continued to it.
fn past_no_more_than_far(y: &Sheet, face: usize, q: Vec3, touch: f64) -> Result<Option<(Vec<(usize, f64)>, bool)>> {
    let Some(past) = y.past(face, q, 2.0 * touch)? else { return Ok(None) };
    let mut far = false;
    for (l, by) in &past {
        let Some(nearest) = y.sides.get(*l).and_then(|side| side.nearest(q)) else { return Ok(None) };
        let length = y.behind(face, nearest) + touch;
        if *by > length.max(FARTHEST * y.body.size()) {
            return Ok(None);
        }
        far |= *by > length;
    }
    Ok(Some((past, far)))
}

/// Where the way from `a` to `b` along `surface` first goes through the surface `cuts`, `None`
/// where it stays on one side of it. One that starts on it goes through nothing.
fn first_through(cuts: &ToolSide, surface: &ToolSide, a: Vec3, b: Vec3, touch: f64) -> Option<Vec3> {
    let start = cuts.at(a);
    if start.abs() <= touch {
        return None;
    }
    let on = |t: f64| on_surface(surface, a + (b - a) * t);
    let past = |t: f64| cuts.at(on(t)) * start.signum() < -touch;
    let first = (1..TRACED).map(|i| i as f64 / TRACED as f64).find(|t| past(*t))?;
    let (mut low, mut high) = (first - 1.0 / TRACED as f64, first);
    for _ in 0..HALVINGS {
        let middle = 0.5 * (low + high);
        if past(middle) { high = middle } else { low = middle }
    }
    Some(on(low))
}

/// The strips sheets gain where a side is continued to what it lands on (`landings`), one for each
/// side, or stretch it gains, and face.
fn strips<'l>(sheets: &[Sheet], landings: impl Iterator<Item = &'l Landing>) -> Vec<Strip> {
    type Toward = ((usize, usize), Option<Next>, usize, usize);
    let mut ways: BTreeMap<Toward, Vec<[Vec3; 2]>> = BTreeMap::new();
    for l in landings.filter(|l| !l.how.crosses) {
        ways.entry((l.from, l.with, l.to, l.face)).or_default().push([l.at, l.lands]);
    }
    let strip = |((from, _, to, face), ways): (Toward, Vec<[Vec3; 2]>)| {
        let own = sheets.get(from.0).and_then(|x| x.faces.get(x.sides.get(from.1)?.face))?;
        let place = |[a, b]: &[Vec3; 2], level: usize| on_surface(own, *a + (*b - *a) * (level as f64 / LEVELS as f64));
        let mut lines: Vec<Vec<Vec3>> = (1..=LEVELS).map(|level| ways.iter().map(|way| place(way, level)).collect()).collect();
        lines.extend([ways.first(), ways.last()].into_iter().flatten().map(|way| (0..=LEVELS).map(|level| place(way, level)).collect()));
        Some(Strip { from, with: (from.1, to, face), lines })
    };
    ways.into_iter().filter_map(strip).collect()
}

/// `p` moved straight onto `surface`.
fn on_surface(surface: &ToolSide, p: Vec3) -> Vec3 {
    surface.foot(p).map_or(p, |foot| p - foot.normal * foot.offset)
}

/// Where `strip` goes through face `face` of sheet `to`, continued or not, added to `found`: the
/// two meet there, and no side need go on for it. A line of the strip that only comes to the
/// surface, and leaves it on the side it came from, does not go through.
fn crossings(sheets: &[Sheet], strip: &Strip, to: usize, face: usize, found: &mut Vec<Landing>) -> Result<()> {
    let (Some(x), Some(y)) = (sheets.get(strip.from.0), sheets.get(to)) else { return Ok(()) };
    let (Some(side), Some(other)) = (x.sides.get(strip.from.1), y.faces.get(face)) else { return Ok(()) };
    let Some(own) = x.faces.get(side.face) else { return Ok(()) };
    for line in &strip.lines {
        let mut last: Option<(Vec3, f64)> = None;
        for &b in line {
            let at_b = other.at(b);
            if at_b.abs() <= x.touch {
                continue;
            }
            let Some((a, at_a)) = last.replace((b, at_b)).filter(|(_, at_a)| (*at_a > 0.0) != (at_b > 0.0)) else { continue };
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let middle = 0.5 * (low + high);
                if (other.at(on_surface(own, a + (b - a) * middle)) > 0.0) == (at_a > 0.0) { low = middle } else { high = middle }
            }
            let q = on_surface(own, a + (b - a) * low);
            let (Some((past, far)), Some(on), Some(foot)) = (landed(x, side.face, y, face, q)?, own.foot(q), other.foot(q)) else { continue };
            // Nothing else has to hold for it: the other lines would say no more.
            let certain = past.is_empty() && !far;
            let how = How { crosses: true, far, across: on.normal.dot(foot.normal).abs() <= ACROSS };
            found.push(Landing { from: strip.from, with: Some(strip.with), at: q, to, face, sign: at_a.signum(), gap: 0.0, past, lands: q, how });
            if certain {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Whether the straight way from `a` to `b` goes through a sheet of several faces, `but` left out:
/// one that would cut it off, and that [`is_kept`], which asks sides, can't tell of. On a curved
/// sheet the way is taken as its chord.
fn through_a_bent_sheet(sheets: &[Sheet], but: [usize; 2], a: Vec3, b: Vec3) -> Result<bool> {
    for (_, sheet) in sheets.iter().enumerate().filter(|(z, s)| !but.contains(z) && s.faces.len() > 1) {
        for (face, surface) in sheet.faces.iter().enumerate() {
            let (from, to) = (surface.at(a), surface.at(b));
            if from.abs() <= sheet.touch || to.abs() <= sheet.touch || (from > 0.0) == (to > 0.0) {
                continue;
            }
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let middle = 0.5 * (low + high);
                if (surface.at(a + (b - a) * middle) > 0.0) == (from > 0.0) { low = middle } else { high = middle }
            }
            if distance_to(a + (b - a) * low, sheet.body, Members::Faces(&[face]))? <= 2.0 * sheet.touch {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Every station of every side that faces another sheet, however far ([`How::far`]), up to
/// [`FARTHEST`], those a side gains when the next one is continued among them ([`lengthened`]).
/// Of a pair that touches finely as it is (`touching`), only those that are not far: a side of it
/// may still be short in part.
fn landings(sheets: &[Sheet], touching: &BTreeMap<[usize; 2], bool>) -> Result<Vec<Landing>> {
    let boxes: Vec<_> = sheets.iter().map(|s| s.body.outline_bounds()).collect();
    let within = |(from, x): (usize, &Sheet)| -> Vec<usize> {
        let near = |to: usize, y: &Sheet| {
            let (Some(a), Some(b)) = (boxes.get(from), boxes.get(to)) else { return false };
            a.distance_to_box(b) <= FARTHEST * (x.body.size() + y.body.size())
        };
        sheets.iter().enumerate().filter(|(to, y)| *to != from && near(*to, y)).map(|(to, _)| to).collect()
    };
    let others: Vec<Vec<usize>> = sheets.iter().enumerate().map(within).collect();
    // Where station `p` of side `k` of sheet `from` lands on each of the others.
    let ask = |(from, k): (usize, usize), with: Option<Next>, p: &Station, found: &mut Vec<Landing>| -> Result<()> {
        if crate::surface_extend::stopped() {
            return Err(KernelError::Stopped("trim: stopped".into()));
        }
        for &to in others.get(from).into_iter().flatten() {
            let met = touching.get(&pair(from, to)).copied().unwrap_or(false);
            for face in 0..sheets.get(to).map_or(0, |y| y.faces.len()) {
                let Some(l) = landing(sheets, (from, k), with, p, to, face)? else { continue };
                if !l.how.far || (!met && !through_a_bent_sheet(sheets, [from, to], l.at, l.lands)?) {
                    found.push(l);
                }
            }
        }
        Ok(())
    };
    let mut found = Vec::new();
    for (from, x) in sheets.iter().enumerate() {
        for (k, side) in x.sides.iter().enumerate().filter(|(_, s)| s.free) {
            for p in &side.stations {
                ask((from, k), None, p, &mut found)?;
            }
        }
    }
    // A side that gains a length may face a sheet there alone, and so lengthen the next in turn:
    // until none is new. Each end is asked once for each face the next side heads for.
    let (mut asked, mut seen) = (BTreeSet::new(), 0);
    while seen < found.len() {
        let gained = lengthened(sheets, &found, seen, &mut asked);
        let before = seen;
        seen = found.len();
        for Stretch { from, with, stations } in &gained {
            for p in stations {
                ask(*from, Some(*with), p, &mut found)?;
            }
        }
        for strip in strips(sheets, found.iter().skip(before).take(seen - before)) {
            let from = strip.from.0;
            for &to in others.get(from).into_iter().flatten().filter(|to| !touching.contains_key(&pair(from, **to))) {
                for face in 0..sheets.get(to).map_or(0, |y| y.faces.len()) {
                    crossings(sheets, &strip, to, face, &mut found)?;
                }
            }
        }
    }
    Ok(found)
}

/// The stretches sides gain where the next side of their face is continued to what it faces
/// (`landings`, those from place `new` on). A side that ends past a leaning sheet, all of it, comes
/// short of it farther down once its sheet is continued down, and a corner is left open there if it
/// isn't asked. The side is taken to go on
/// straight, and how far the next one goes is read where it is nearest the end they share; what
/// goes too far is cut away, and left out as any station is ([`is_kept`]).
fn lengthened(sheets: &[Sheet], landings: &[Landing], new: usize, asked: &mut BTreeSet<(usize, usize, usize, usize, usize)>) -> Vec<Stretch> {
    let mut gained = Vec::new();
    let mut alike: BTreeMap<((usize, usize), usize, usize), Vec<&Landing>> = BTreeMap::new();
    for l in landings.iter().filter(|l| !l.how.crosses) {
        alike.entry((l.from, l.to, l.face)).or_default().push(l);
    }
    for l in landings.iter().skip(new).filter(|l| !l.how.crosses) {
        let (from, next) = l.from;
        let Some(x) = sheets.get(from) else { continue };
        for (k, side) in x.sides.iter().enumerate() {
            for (e, end) in side.ends.iter().enumerate().filter(|(_, end)| end.next == next) {
                if !asked.insert((from, k, e, l.to, l.face)) {
                    continue;
                }
                let same = alike.get(&(l.from, l.to, l.face)).into_iter().flatten();
                let nearest = same.min_by(|a, b| a.at.dist(end.at).total_cmp(&b.at.dist(end.at)));
                let across = x.sides.get(next).and_then(|s| s.out_near(end.at)).map_or(0.0, |out| out.dot(end.on));
                let (Some(own), Some(out), Some(nearest)) = (x.faces.get(side.face), side.out_near(end.at), nearest) else { continue };
                if across <= LEVEL {
                    continue;
                }
                let along = stations().filter_map(|f| {
                    let q = end.at + end.on * (f * nearest.gap / across);
                    let on = own.foot(q)?;
                    let heads = on.normal.cross(end.on).normalized()?;
                    let turned = if heads.dot(out) < 0.0 { -1.0 } else { 1.0 };
                    Some(Station { at: q - on.normal * on.offset, out: heads * turned, normal: on.normal })
                });
                gained.push(Stretch { from: (from, k), with: (next, l.to, l.face), stations: along.collect() });
            }
        }
    }
    gained
}

/// Of `landings`, which hold among those `counts` lets in: a landing past a side of the other
/// sheet holds only while that side is continued, which takes a landing of its own that holds, and
/// one past the end of its own side only while the next side is. The most that hold together, whatever their order.
fn settled(landings: &[Landing], counts: impl Fn(&Landing) -> bool) -> Vec<&Landing> {
    let mut held: Vec<&Landing> = landings.iter().filter(|l| counts(l)).collect();
    loop {
        let going = || held.iter().filter(|l| !l.how.crosses);
        let continued: BTreeSet<(usize, usize)> = going().map(|l| l.from).collect();
        let next: BTreeSet<(usize, Next)> = going().map(|l| (l.from.0, (l.from.1, l.to, l.face))).collect();
        let before = held.len();
        let goes_on = |l: &Landing| l.with.is_none_or(|with| next.contains(&(l.from.0, with)));
        held.retain(|l| goes_on(l) && l.past.iter().all(|(k, _)| continued.contains(&(l.to, *k))));
        if held.len() == before {
            return held;
        }
    }
}

/// Two places in the list, the lower first.
fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// Whether `p`, a point of sheet `x`, is on the part of it that is kept once each sheet that meets
/// it (`pairs`), and the one it is on its way `to`, has cut it: for one of its points to keep, on
/// the same side of all of them. A sheet of several faces has no one side, and is not asked.
fn is_kept(sheets: &[Sheet], pairs: &BTreeSet<[usize; 2]>, x: usize, to: Option<usize>, p: Vec3) -> bool {
    let Some(sheet) = sheets.get(x) else { return false };
    let cuts: Vec<(&ToolSide, f64)> = sheets
        .iter()
        .enumerate()
        .filter(|(z, _)| *z != x && (to == Some(*z) || pairs.contains(&pair(x, *z))))
        .filter_map(|(_, s)| match s.faces.as_slice() {
            [one] => Some((one, s.touch.max(sheet.touch))),
            _ => None,
        })
        .collect();
    let same = |a: f64, b: f64, touch: f64| !(a.abs() > touch && b.abs() > touch) || (a > 0.0) == (b > 0.0);
    sheet.keep.iter().any(|k| cuts.iter().all(|(surface, touch)| same(surface.at(p), surface.at(*k), *touch)))
}

/// The pairs of sheets that touch or cross as they are, by the exact distance between them, each
/// with whether they do by the finer measure of the two as well: a large sheet's takes in a gap
/// that a small one is short by.
fn touching(sheets: &[Sheet]) -> Result<BTreeMap<[usize; 2], bool>> {
    let mut pairs = BTreeMap::new();
    for (i, a) in sheets.iter().enumerate() {
        for (j, b) in sheets.iter().enumerate().skip(i + 1) {
            let within = |touch: f64| match a.body.touches_within(b.body, touch)? {
                Some(met) => Ok::<bool, KernelError>(met),
                None => Ok(apart(a, b)? <= touch),
            };
            if within(a.touch.max(b.touch))? {
                pairs.insert([i, j], within(a.touch.min(b.touch))?);
            }
        }
    }
    Ok(pairs)
}

/// The pairs of sheets `held` brings together.
fn pairs_of(held: &[&Landing]) -> BTreeSet<[usize; 2]> {
    held.iter().map(|l| pair(l.from.0, l.to)).collect()
}

/// Which of the landings that `count` hold, and the pairs of sheets that meet, those `touching`
/// among them. What a sheet cuts away of another depends on which meet, and which meet on what is
/// left: from all that face each other, until the two agree.
fn agreed<'a>(
    sheets: &[Sheet],
    touching: &BTreeMap<[usize; 2], bool>,
    landings: &'a [Landing],
    count: impl Fn(&Landing) -> bool,
) -> (Vec<&'a Landing>, BTreeSet<[usize; 2]>) {
    let of = |held: &[&Landing]| -> BTreeSet<[usize; 2]> { touching.keys().copied().chain(pairs_of(held)).collect() };
    let mut held = settled(landings, &count);
    let mut pairs = of(&held);
    for _ in 0..=sheets.len() {
        let kept = |l: &Landing, p: Vec3| is_kept(sheets, &pairs, l.from.0, Some(l.to), p);
        let left = |l: &Landing| kept(l, l.at) && (!l.how.far || kept(l, l.lands));
        held = settled(landings, |l| count(l) && left(l));
        let now = of(&held);
        if now == pairs {
            break;
        }
        pairs = now;
    }
    (held, pairs)
}

/// How far apart two sheets are, exactly.
fn apart(a: &Sheet, b: &Sheet) -> Result<f64> {
    let all = |x: &Sheet| (0..x.body.face_count()).collect::<Vec<usize>>();
    Ok(crate::distance::faces_closest(a.body, &all(a), b.body, &all(b))?.ok_or_else(unmeasured)?.distance)
}

/// How the sheets of a list trimmed by one another meet: the pairs that do, and each sheet
/// continued, with `extend`, where it stops short of another it would meet (the module
/// says when, and by how much). Only a pair named here is to be cut; the other sheets of the list
/// leave each other alone. A sheet continued is still the sheet it was: its history is over
/// `[body]`. The answer is the same in every order of the list.
///
/// Without `extend` nothing is continued, only sheets that touch or cross meet, and a note names
/// each pair that stops short. With it, a note names each two left apart that lean toward each
/// other ([`left_apart`]).
///
/// The answer covers a list each sheet of which meets another. Where one meets none, only
/// [`SheetsMeeting::apart`] is set.
///
/// # Errors
/// [`KernelError::Invalid`], naming the sheet: a solid; one that can't be continued past what it
/// faces. Any failure of the kernel's.
pub fn sheets_meeting(listed: &[ListedSheet<'_>], extend: bool) -> Result<SheetsMeeting> {
    let sheets: Vec<Sheet> = listed.iter().map(Sheet::read).collect::<Result<_>>()?;
    let touching = touching(&sheets)?;
    let landings = landings(&sheets, &touching)?;
    let (mut held, mut pairs) = agreed(&sheets, &touching, &landings, Landing::meant);
    // A sheet that meets nothing so goes as far as it takes, as one of two would.
    let alone: BTreeSet<usize> = (0..sheets.len()).filter(|k| !pairs.iter().any(|p| p.contains(k))).collect();
    if !alone.is_empty() {
        (held, pairs) = agreed(&sheets, &touching, &landings, |l| l.meant() || alone.contains(&l.from.0) || alone.contains(&l.to));
    }
    let mut notes = Vec::new();
    if !extend {
        // Sheets that touch by the larger one's measure alone, while a side of one is short of the
        // other, stop short.
        // Only those close by are worth a word.
        let short = pairs_of(&held.iter().copied().filter(|l| !l.how.far).collect::<Vec<_>>());
        let touching: BTreeSet<[usize; 2]> = touching.iter().filter(|(p, finely)| **finely || !short.contains(*p)).map(|(p, _)| *p).collect();
        for [a, b] in short.difference(&touching) {
            let (Some(a), Some(b)) = (sheets.get(*a), sheets.get(*b)) else { continue };
            notes.push(format!(
                "`{}` and `{}` stop short of each other and are not trimmed by each other: turn on Extend to close the gap",
                a.name, b.name
            ));
        }
        pairs = touching;
    }
    for (k, sheet) in sheets.iter().enumerate() {
        if !pairs.iter().any(|p| p.contains(&k)) {
            let short = !extend && held.iter().any(|l| l.from.0 == k || l.to == k);
            let apart = Some(meets_nothing(&sheets, k, sheet, short)?);
            return Ok(SheetsMeeting { grown: Vec::new(), pairs: Vec::new(), one_surface: Vec::new(), notes: Vec::new(), apart });
        }
    }
    if extend {
        notes.extend(left_apart(&sheets, &landings, &pairs));
    }
    let mut grown = Vec::with_capacity(sheets.len());
    for (k, sheet) in sheets.iter().enumerate() {
        grown.push(if extend { continued_past(&sheets, k, sheet, &held, &pairs)? } else { None });
    }
    let one_surface = sheets.iter().map(|s| crate::surface_trim::on_one_surface(s.body)).collect();
    Ok(SheetsMeeting { grown, pairs: pairs.into_iter().collect(), one_surface, notes, apart: None })
}

/// The two sheets of each pair that lean toward each other and are not to meet (`pairs` do), named
/// in a note: a side of one faces the other, and what lies between is kept, but they would meet
/// only farther off than one of them is long, less than 45° apart ([`Landing::meant`]). Whoever
/// wanted them closed is told.
fn left_apart(sheets: &[Sheet], landings: &[Landing], pairs: &BTreeSet<[usize; 2]>) -> Option<String> {
    let kept = |l: &Landing| [l.at, l.lands].iter().all(|p| is_kept(sheets, pairs, l.from.0, Some(l.to), *p));
    let leaning = pairs_of(&settled(landings, kept));
    let named: Vec<String> =
        leaning.difference(pairs).filter_map(|[a, b]| Some(format!("`{}` and `{}`", sheets.get(*a)?.name, sheets.get(*b)?.name))).collect();
    (!named.is_empty()).then(|| {
        format!(
            "{} lean toward each other but would meet only farther off than they are long, so they are not extended to meet: \
             if they should, extend them first with Surface Extend",
            named.join(", ")
        )
    })
}

/// What is said of sheet `k` of the list, which meets none of the others: `short` where Extend
/// would bring it to one. A distance that can't be measured is left out of it.
fn meets_nothing(sheets: &[Sheet], k: usize, sheet: &Sheet, short: bool) -> Result<String> {
    let mut nearest: Option<(f64, &str)> = None;
    for (_, other) in sheets.iter().enumerate().filter(|(l, _)| *l != k) {
        match apart(sheet, other) {
            Ok(d) if nearest.is_none_or(|(least, _)| d < least) => nearest = Some((d, other.name)),
            Err(e) if halted(&e) => return Err(e),
            _ => {}
        }
    }
    let away = nearest.map(|(d, name)| format!(" (`{name}`, the nearest, is {d:.3} mm away)")).unwrap_or_default();
    let name = sheet.name;
    Ok(if short {
        format!("`{name}` does not reach any of the other surfaces{away}: extend it to meet, or take it off the list")
    } else {
        format!("`{name}` meets none of the other surfaces{away}, and no side of it faces one: bring it nearer, or take it off the list")
    })
}

/// Sheet `k` continued at every side of it that faces another (`held`), or lies short of where
/// another lands, in one extension past all of them; `None` where no side does. The length is
/// [`ROOMS`] times the longest way any side has to go, all along it ([`way_all_along`]): the first
/// at which the cuts take every far edge away ([`ends_past`]). A sheet none of them does it for is
/// refused.
fn continued_past(sheets: &[Sheet], k: usize, sheet: &Sheet, held: &[&Landing], pairs: &BTreeSet<[usize; 2]>) -> Result<Option<Body>> {
    let mut sides: BTreeMap<usize, f64> = BTreeMap::new();
    let mut need = |side: usize, by: f64| {
        let longest = sides.entry(side).or_insert(0.0);
        *longest = longest.max(by);
    };
    for l in held {
        if l.from.0 == k && !l.how.crosses {
            need(l.from.1, l.gap.max(way_all_along(sheets, l)));
        }
        if l.to == k {
            l.past.iter().for_each(|(side, by)| need(*side, *by));
        }
    }
    if sides.is_empty() {
        return Ok(None);
    }
    let at: Vec<Vec3> = sides.keys().filter_map(|s| sheet.sides.get(*s)).map(|s| s.middle).collect();
    let longest = sides.values().copied().fold(0.0, f64::max);
    // The surfaces it faces, each with the side of it the sheet is on and the distance within
    // which it is on the surface.
    let mut seen = BTreeSet::new();
    let mut faced: Vec<(&ToolSide, f64, f64)> = Vec::new();
    for l in held.iter().filter(|l| l.from.0 == k && !l.how.crosses) {
        if seen.insert((l.to, l.face, l.sign > 0.0))
            && let Some(y) = sheets.get(l.to)
            && let Some(surface) = y.faces.get(l.face)
        {
            faced.push((surface, l.sign, sheet.touch));
        }
    }
    let past_faced = |p: Vec3| faced.iter().any(|(surface, sign, touch)| surface.at(p) * sign < -touch);
    let mut refused = None;
    for room in ROOMS {
        let length = (room * longest).max(LEAST * sheet.body.size());
        match crate::surface_extend::extend_by_at_most(sheet.body, &at, length) {
            Ok(long) if ends_past(sheet.body, &long, |p| past_faced(p) || !is_kept(sheets, pairs, k, None, p))? => return Ok(Some(long)),
            Ok(_) => {}
            Err(e) if halted(&e) => return Err(e),
            Err(e) => refused = refused.or(Some(e)),
        }
        // A stopped query can read as "no".
        if crate::surface_extend::stopped() {
            return Err(KernelError::Stopped("trim: stopped".into()));
        }
    }
    let to: BTreeSet<&str> = held.iter().filter(|l| l.from.0 == k && !l.how.crosses).filter_map(|l| sheets.get(l.to)).map(|s| s.name).collect();
    let to: Vec<String> = to.into_iter().map(|name| format!("`{name}`")).collect();
    let why = refused.map_or_else(|| "its extension does not end past what it faces at any length tried".into(), |e| said(&e));
    Err(KernelError::Invalid(format!("`{}` can't be extended to meet {}: {why}", sheet.name, to.join(" and "))))
}

/// The longest way from the side of `l` to the face it lands on, wherever along the side it starts
/// and whatever lies there: the whole side goes on, also where no part of the other sheet is in
/// front of it. A side that heads within 45° of straight at the other ([`ACROSS`]) has nowhere
/// farther to go than `l` does by more than the way along it from there.
fn way_all_along(sheets: &[Sheet], l: &Landing) -> f64 {
    let own = sheets.get(l.from.0).and_then(|x| Some((x, x.sides.get(l.from.1)?)));
    let (Some((x, side)), Some(other)) = (own, sheets.get(l.to).and_then(|y| y.faces.get(l.face))) else { return 0.0 };
    let Some(surface) = x.faces.get(side.face) else { return 0.0 };
    let ways = side.stations.iter().filter_map(|p| {
        let length = x.behind(side.face, p) + x.touch;
        way_to(surface, p, other, x.touch, length, l.gap + p.at.dist(l.at) + x.touch)
    });
    ways.map(|way| way.gone).fold(0.0, f64::max)
}

/// Whether every far edge of `long`, `body` continued, lies on what the cuts take away (`past`),
/// all along it: past a surface it faces, or past another that cuts the sheet. A far edge has
/// neither end nor its middle on `body`.
fn ends_past(body: &Body, long: &Body, past: impl Fn(Vec3) -> bool) -> Result<bool> {
    let tol = far_tolerance(body.size(), long.size());
    for e in long.edges(tol)? {
        let (Some(a), Some(b)) = (e.points.first(), e.points.last()) else { continue };
        if [*a, *b, e.mid].iter().any(|p| body.face_at(*p, tol).is_some()) {
            continue;
        }
        if !e.points.iter().chain([&e.mid]).all(|p| past(*p)) {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use cad_geom::det::DetMath;

    use super::*;
    use crate::{extrude_sheet, measure, patch_region};
    use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2};

    /// A flat sheet `size` on the plane at `origin` along `x` and `y`.
    fn flat(origin: Vec3, x: Vec3, y: Vec3, size: [f64; 2]) -> Body {
        let outer = Loop2::polygon(&[Vec2::ZERO, Vec2::new(size[0], 0.0), Vec2::new(size[0], size[1]), Vec2::new(0.0, size[1])]);
        patch_region(&Plane::new(origin, x, y).unwrap(), &Region2 { outer, holes: vec![] }).unwrap()
    }

    /// An upright sheet from `p` to `q` on plan, `z` low to high.
    fn upright(p: [f64; 2], q: [f64; 2], z: [f64; 2]) -> Body {
        let along = Vec3::new(q[0] - p[0], q[1] - p[1], 0.0);
        flat(Vec3::new(p[0], p[1], z[0]), along.normalized().unwrap(), Vec3::Z, [along.len(), z[1] - z[0]])
    }

    fn base(x: [f64; 2], y: [f64; 2]) -> Body {
        flat(Vec3::new(x[0], y[0], 0.0), Vec3::X, Vec3::Y, [x[1] - x[0], y[1] - y[0]])
    }

    /// The sheets by name, each with one point to keep, and how they meet.
    fn meeting(sheets: &[(&str, &Body, [f64; 3])], extend: bool) -> Result<SheetsMeeting> {
        let keeps: Vec<[Vec3; 1]> = sheets.iter().map(|s| [Vec3::from(s.2)]).collect();
        let listed: Vec<ListedSheet> = sheets.iter().zip(&keeps).map(|((name, body, _), keep)| ListedSheet { name, body, keep }).collect();
        let met = sheets_meeting(&listed, extend)?;
        met.apart.clone().map_or(Ok(met), |why| Err(KernelError::Invalid(why)))
    }

    /// Low and high corner of the sheet at `k` as continued.
    fn span(met: &SheetsMeeting, k: usize) -> [Vec3; 2] {
        let b = measure(met.grown[k].as_ref().unwrap()).unwrap().bbox;
        [b.min, b.max]
    }

    fn close(a: Vec3, b: [f64; 3]) -> bool {
        a.dist(Vec3::from(b)) < 1e-6
    }

    /// Two sheets standing 3 above a 40 × 30 base, at x = 5 and x = 35, up to z = 20 (#37040):
    /// each meets the base alone and is continued down only, by two and a half times the 3 it is
    /// short, to z = -4.5; the base is left as it is. The same with the second turned by 2 over
    /// its length of 30 (3.8°), which meets the first's plane some 420 mm past its end, against
    /// the 30 a side may go: left apart the same, and a note names the two.
    #[test]
    fn sheets_on_opposite_sides_of_a_base_meet_it_alone() {
        let floor = base([0.0, 40.0], [0.0, 30.0]);
        let a = upright([5.0, 0.0], [5.0, 30.0], [3.0, 20.0]);
        for end in [35.0, 33.0] {
            let b = upright([35.0, 0.0], [end, 30.0], [3.0, 20.0]);
            let keep_b = [(35.0 + end) / 2.0, 15.0, 10.0];
            let met = meeting(&[("Base", &floor, [20.0, 15.0, 0.0]), ("A", &a, [5.0, 15.0, 10.0]), ("B", &b, keep_b)], true).unwrap();
            assert_eq!(met.pairs, [[0, 1], [0, 2]], "ending at {end}");
            assert!(met.grown[0].is_none(), "ending at {end}");
            let named = |note: &String| note.contains("`A` and `B` lean toward each other") && !note.contains("`Base`");
            assert!(
                if end == 35.0 { met.notes.is_empty() } else { met.notes.len() == 1 && met.notes.iter().all(named) },
                "ending at {end}: {:?}",
                met.notes
            );
            let [low, high] = span(&met, 1);
            assert!(close(low, [5.0, 0.0, -4.5]) && close(high, [5.0, 30.0, 20.0]), "{low} {high}");
            let [low, high] = span(&met, 2);
            assert!(close(low, [f64::min(35.0, end), 0.0, -4.5]) && close(high, [35.0, 30.0, 20.0]), "{low} {high}");
            // The other way round, the same pairs and the same sheets.
            let turned = meeting(&[("B", &b, keep_b), ("A", &a, [5.0, 15.0, 10.0]), ("Base", &floor, [20.0, 15.0, 0.0])], true).unwrap();
            assert_eq!(turned.pairs, [[0, 2], [1, 2]], "ending at {end}");
            assert_eq!(span(&turned, 0), span(&met, 2), "ending at {end}");
            assert_eq!(span(&turned, 1), span(&met, 1), "ending at {end}");
        }
    }

    /// A corner of three, each 3 short of the other two: a base on x, y 3…40, and sheets on
    /// y = 0 and x = 0 from 3 to 40, z 3…20. Each lands past the sides of the others, which are
    /// continued as well, so all three pairs meet, and each sheet is continued at both its short
    /// sides, by 7.5. Take the sheet on x = 0 off the list, and nothing lands on the base's side
    /// there: the base and the sheet on y = 0 are continued to each other alone.
    #[test]
    fn short_sides_that_face_each_other_are_all_continued() {
        let floor = base([3.0, 40.0], [3.0, 40.0]);
        let a = upright([3.0, 0.0], [40.0, 0.0], [3.0, 20.0]);
        let b = upright([0.0, 3.0], [0.0, 40.0], [3.0, 20.0]);
        let (floor, a, b) = (("Base", &floor, [20.0, 20.0, 0.0]), ("A", &a, [20.0, 0.0, 10.0]), ("B", &b, [0.0, 20.0, 10.0]));
        let met = meeting(&[floor, a, b], true).unwrap();
        assert_eq!(met.pairs, [[0, 1], [0, 2], [1, 2]]);
        for (k, low, high) in
            [(0, [-4.5, -4.5, 0.0], [40.0, 40.0, 0.0]), (1, [-4.5, 0.0, -4.5], [40.0, 0.0, 20.0]), (2, [0.0, -4.5, -4.5], [0.0, 40.0, 20.0])]
        {
            let got = span(&met, k);
            assert!(close(got[0], low) && close(got[1], high), "{k}: {got:?}");
        }
        let two = meeting(&[floor, a], true).unwrap();
        assert_eq!(two.pairs, [[0, 1]]);
        let (floor, a) = (span(&two, 0), span(&two, 1));
        assert!(close(floor[0], [3.0, -4.5, 0.0]) && close(a[0], [3.0, 0.0, -4.5]), "{floor:?} {a:?}");
    }

    /// Sides farther from what they face than their sheet is long. Two sheets that lean toward each
    /// other over a base, x = ∓15 at z = 0, drawn from z = 2 to 5: leaning 45° each they are 90°
    /// apart and close at z = 15; leaning 14° they are 28° apart, would close at z = 60, and are
    /// left alone. A strip 5 high, 20 above a base, lands on the base as it is, and one that meets
    /// nothing else nearer is continued as well; but none goes through a sheet that cuts it: with a
    /// shelf between, across the strip's foot, only the shelf and the strip meet.
    #[test]
    fn a_side_goes_farther_than_its_sheet_is_long_to_close_a_corner() {
        let floor = base([-20.0, 20.0], [0.0, 30.0]);
        for (degrees, pairs) in [(45.0_f64, vec![[0, 1], [0, 2], [1, 2]]), (14.0, vec![[0, 1], [0, 2]])] {
            let (sin, cos) = (degrees.to_radians().sin(), degrees.to_radians().cos());
            let tan = sin / cos;
            let leaning = |s: f64| flat(Vec3::new(s * (15.0 - 2.0 * tan), 0.0, 2.0), Vec3::Y, Vec3::new(-s * sin, 0.0, cos), [30.0, 3.0 / cos]);
            let (l, r) = (leaning(-1.0), leaning(1.0));
            let at = 15.0 - 3.5 * tan;
            let met = meeting(&[("Base", &floor, [0.0, 15.0, 0.0]), ("L", &l, [-at, 15.0, 3.5]), ("R", &r, [at, 15.0, 3.5])], true).unwrap();
            assert_eq!(met.pairs, pairs, "leaning {degrees}");
            let named = met.notes.iter().any(|note| note.contains("`L` and `R` lean toward each other but would meet only farther off"));
            assert_eq!(named, pairs.len() == 2, "leaning {degrees}: {:?}", met.notes);
        }
        let strip = upright([0.0, 0.0], [0.0, 30.0], [20.0, 25.0]);
        let (floor, strip) = (("Base", &floor, [10.0, 15.0, 0.0]), ("Strip", &strip, [0.0, 15.0, 24.0]));
        assert_eq!(meeting(&[floor, strip], true).unwrap().pairs, [[0, 1]]);
        let shelf = flat(Vec3::new(-20.0, 0.0, 18.0), Vec3::X, Vec3::Y, [40.0, 30.0]);
        let end = upright([-20.0, 30.0], [20.0, 30.0], [0.0, 30.0]);
        let met = meeting(&[floor, strip, ("Shelf", &shelf, [10.0, 15.0, 18.0]), ("End", &end, [10.0, 30.0, 10.0])], true).unwrap();
        assert_eq!(met.pairs, [[0, 3], [1, 2], [1, 3], [2, 3]]);
    }

    /// A side is asked along the stretch it gains when the next one is continued. An upright sheet
    /// on y = 15 from x = 2, 5 above the base, is past the leaning x = z / 2 all along its side as
    /// drawn, and short of it below z = 4 once it is continued to the base: by 2 there, against the
    /// 5 to the base, so both sides go on by 12.5. Without the base nothing is continued.
    #[test]
    fn a_side_is_asked_where_its_sheet_is_continued_too() {
        let floor = base([-20.0, 40.0], [0.0, 30.0]);
        let wall = upright([2.0, 15.0], [40.0, 15.0], [5.0, 20.0]);
        let h = 1.25_f64.sqrt();
        let leaning = flat(Vec3::new(2.5, 0.0, 5.0), Vec3::Y, Vec3::new(0.5 / h, 0.0, 1.0 / h), [30.0, 15.0 * h]);
        let (wall, leaning) = (("Wall", &wall, [20.0, 15.0, 10.0]), ("Leaning", &leaning, [6.0, 5.0, 12.0]));
        let met = meeting(&[("Base", &floor, [20.0, 5.0, 0.0]), wall, leaning], true).unwrap();
        assert_eq!(met.pairs, [[0, 1], [0, 2], [1, 2]]);
        let [low, high] = span(&met, 1);
        assert!(close(low, [-10.5, 15.0, -7.5]) && close(high, [40.0, 15.0, 20.0]), "{low} {high}");
        let two = meeting(&[wall, leaning], true).unwrap();
        assert!(two.pairs == [[0, 1]] && two.grown.iter().all(Option::is_none));
    }

    /// What a far side is not continued for, with a base x, y 0…250, 0…30 and a web on it at
    /// x = 0, z 0…20:
    ///
    /// - A flange 20 long from the web's top, drooping 5°: it would come down on the base some
    ///   209 past its end, but the two surfaces run beside each other. Sheets of their own, or
    ///   web and flange one sheet that touches the base: neither is continued.
    /// - The same one sheet with the flange drooping 50° over 5 long: its end is 16.2 above the
    ///   base and closes a corner with it, but the sheet touches the base already.
    /// - A sheet at x = 100 beyond a wall of two faces at x = 30: the web's shelf, level, 10 long
    ///   at z = 10, meets the wall and not what stands behind it.
    #[test]
    fn a_far_side_is_not_continued_beside_a_sheet_or_through_one() {
        let floor = base([0.0, 250.0], [0.0, 30.0]);
        let web = upright([0.0, 0.0], [0.0, 30.0], [0.0, 20.0]);
        let flange = |degrees: f64, long: f64| {
            let (sin, cos) = (degrees.to_radians().sin(), degrees.to_radians().cos());
            flat(Vec3::new(0.0, 0.0, 20.0), Vec3::new(cos, 0.0, -sin), Vec3::Y, [long, 30.0])
        };
        let on = ("Base", &floor, [100.0, 15.0, 0.0]);
        let droops = flange(5.0, 20.0);
        let met = meeting(&[on, ("Web", &web, [0.0, 15.0, 10.0]), ("Flange", &droops, [10.0, 15.0, 19.0])], true).unwrap();
        assert_eq!(met.pairs, [[0, 1], [1, 2]]);
        assert!(met.grown.iter().all(Option::is_none));
        for flange in [droops, flange(50.0, 5.0)] {
            let bent = crate::stitch(&[&web, &flange], 0.0).unwrap();
            assert_eq!(bent.face_count(), 2);
            let met = meeting(&[on, ("Bent", &bent, [0.0, 15.0, 10.0])], true).unwrap();
            assert!(met.pairs == [[0, 1]] && met.grown.iter().all(Option::is_none));
        }
        let shelf = flat(Vec3::new(0.0, 0.0, 10.0), Vec3::X, Vec3::Y, [10.0, 30.0]);
        let (low, high) = (upright([30.0, 0.0], [30.0, 30.0], [0.0, 20.0]), flat(Vec3::new(25.0, 0.0, 20.0), Vec3::X, Vec3::Y, [5.0, 30.0]));
        let wall = crate::stitch(&[&low, &high], 0.0).unwrap();
        let far = upright([100.0, 0.0], [100.0, 30.0], [0.0, 20.0]);
        let sheets = [on, ("Shelf", &shelf, [5.0, 15.0, 10.0]), ("Wall", &wall, [30.0, 15.0, 5.0]), ("Far", &far, [100.0, 15.0, 5.0])];
        assert_eq!(meeting(&sheets, true).unwrap().pairs, [[0, 2], [0, 3], [1, 2]]);
    }

    /// A side that another sheet cuts away faces nothing: `A` stands across the base from z = -20
    /// to 20 and keeps its upper half, so `Under`, level at z = -25, 5 below its lower side,
    /// meets nothing and is refused by name, 5 away from it. Keeping `A`'s lower half, the two
    /// meet.
    #[test]
    fn a_side_that_is_cut_away_faces_nothing() {
        let floor = base([0.0, 40.0], [0.0, 30.0]);
        let a = upright([20.0, 0.0], [20.0, 30.0], [-20.0, 20.0]);
        let under = flat(Vec3::new(0.0, 0.0, -25.0), Vec3::X, Vec3::Y, [40.0, 30.0]);
        let kept = |z: f64| meeting(&[("Base", &floor, [30.0, 15.0, 0.0]), ("A", &a, [20.0, 15.0, z]), ("Under", &under, [30.0, 15.0, -25.0])], true);
        let e = kept(10.0).unwrap_err().to_string();
        assert!(e.contains("`Under` meets none of the other surfaces (`A`, the nearest, is 5.000 mm away)"), "{e}");
        assert_eq!(kept(-10.0).unwrap().pairs, [[0, 1], [1, 2]]);
    }

    /// Without `extend`, sheets that cross or touch meet, none is continued, and a note names the
    /// two that stop short: a sheet through the base, one standing on it, and those two 3 apart
    /// at the corner. With `extend` they meet too.
    #[test]
    fn without_extend_only_sheets_that_touch_or_cross_meet() {
        let floor = base([-10.0, 40.0], [-10.0, 40.0]);
        let a = upright([3.0, 0.0], [40.0, 0.0], [-5.0, 20.0]);
        let b = upright([0.0, 3.0], [0.0, 40.0], [0.0, 20.0]);
        let sheets = [("Base", &floor, [20.0, 20.0, 0.0]), ("A", &a, [20.0, 0.0, 10.0]), ("B", &b, [0.0, 20.0, 10.0])];
        let met = meeting(&sheets, false).unwrap();
        assert_eq!(met.pairs, [[0, 1], [0, 2]]);
        assert!(met.grown.iter().all(Option::is_none));
        assert!(matches!(met.notes.as_slice(), [one] if one.contains("`A` and `B` stop short of each other")), "{:?}", met.notes);
        let met = meeting(&sheets, true).unwrap();
        assert_eq!(met.pairs, [[0, 1], [0, 2], [1, 2]]);
        assert!(met.grown[0].is_none() && met.notes.is_empty(), "{:?}", met.notes);
    }

    /// A curved sheet is followed along its own surface: a cylinder of radius 10 about the y axis,
    /// y 0…10, from 0.05 radians above the base at x = 10 to its top at (0, y, 10). It stops
    /// short of the base at its lower side, 0.5 along the arc; its top side is level with the
    /// base, and faces nothing.
    #[test]
    fn a_curved_sheet_faces_the_base_at_its_lower_side_alone() {
        let floor = base([-20.0, 20.0], [-5.0, 15.0]);
        let arc = Seg2::Arc { center: Vec2::ZERO, radius: 10.0, start: 0.05, sweep: std::f64::consts::FRAC_PI_2 - 0.05 };
        let quarter = extrude_sheet(&Plane::new(Vec3::ZERO, Vec3::X, Vec3::Z).unwrap(), &[vec![arc]], -10.0, 0.0).unwrap();
        let keep = [7.071, 5.0, 7.071];
        let met = meeting(&[("Base", &floor, [0.0, 5.0, 0.0]), ("Arch", &quarter, keep)], true).unwrap();
        assert_eq!(met.pairs, [[0, 1]]);
        assert!(met.grown[0].is_none());
        // By two and a half times 0.5, 1.25 along the arc: 0.75 past the base.
        let [low, high] = span(&met, 1);
        assert!((low.z + 0.75).abs() < 0.01 && (high.z - 10.0).abs() < 1e-6 && low.x.abs() < 1e-6, "{low} {high}");
    }

    /// Two that cross only where one is continued: a high sheet, 10 above a base, goes down to it
    /// through a low one, which stands on the base, floats 1 above it, or leans across at 45° (x + z = 7,
    /// so that the high one's end at x = 2 meets it exactly halfway down). No side of either faces
    /// the other.
    #[test]
    fn a_sheet_continued_through_a_lower_one_meets_it() {
        let floor = base([0.0, 40.0], [0.0, 30.0]);
        let high = upright([2.0, 15.0], [40.0, 15.0], [10.0, 20.0]);
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let lows = [
            (upright([20.0, 0.0], [20.0, 30.0], [0.0, 5.0]), [20.0, 5.0, 3.0]),
            (upright([20.0, 0.0], [20.0, 30.0], [1.0, 5.0]), [20.0, 5.0, 3.0]),
            (flat(Vec3::new(7.0, 0.0, 0.0), Vec3::Y, Vec3::new(-r, 0.0, r), [30.0, 7.0 / r]), [5.0, 5.0, 2.0]),
        ];
        for (k, (low, keep)) in lows.iter().enumerate() {
            let sheets = [("Base", &floor, [30.0, 5.0, 0.0]), ("Low", low, *keep), ("High", &high, [30.0, 15.0, 15.0])];
            assert_eq!(meeting(&sheets, true).unwrap().pairs, [[0, 1], [0, 2], [1, 2]], "{k}");
            // Not continued, the high one is above the low one.
            assert!(meeting(&sheets[1..], false).is_err(), "{k}");
        }
    }

    /// Two arcs of radius 39 from the origin to (30, 0) and to (0, 30), upright, each 3 short of
    /// the origin, where they cross square. Their circles cross again at (51, -21), 30.5 along the
    /// first past its far end, less than its own length: the second would come to it only through
    /// the first, so each is continued at the origin alone.
    #[test]
    fn curved_sheets_that_would_cross_twice_are_continued_to_the_first_place_alone() {
        let arc = |center: Vec2, from: f64| {
            let sweep = 2.0 * (15.0_f64 / 39.0).det_asin() - 3.0 / 39.0;
            let arc = Seg2::Arc { center, radius: 39.0, start: from - 3.0 / 39.0, sweep: -sweep };
            extrude_sheet(&Plane::new(Vec3::ZERO, Vec3::X, Vec3::Y).unwrap(), &[vec![arc]], 0.0, 20.0).unwrap()
        };
        let east = arc(Vec2::new(15.0, -36.0), 36.0_f64.det_atan2(-15.0));
        let north = arc(Vec2::new(36.0, 15.0), (-15.0_f64).det_atan2(-36.0));
        let met = meeting(&[("East", &east, [15.0, 3.0, 10.0]), ("North", &north, [-3.0, 15.0, 10.0])], true).unwrap();
        assert_eq!(met.pairs, [[0, 1]]);
        let ([low, high], [low_n, high_n]) = (span(&met, 0), span(&met, 1));
        assert!((high.x - 30.0).abs() < 1e-6 && low.x < -1.0 && low.x > -10.0, "{low} {high}");
        assert!((high_n.y - 30.0).abs() < 1e-6 && low_n.y < -1.0 && low_n.y > -10.0, "{low_n} {high_n}");
    }

    /// How far a sheet goes is asked all along its side, not only where the other sheet lies in
    /// front of it. A sheet on x = 0 whose lower side runs from (y, z) = (0, 1) to (40, 31): the
    /// base, y -5…10, is in front of its first 7.4 alone, at most 6.8 away square to the side, but
    /// the other end of the side is 38.75 from the base's plane. Continued by two and a half times
    /// that, its lowest corner is at z = 1 - 0.8 · 96.875 = -76.5 and no far edge is above the base.
    #[test]
    fn a_side_goes_on_past_what_it_faces_all_along_it() {
        let floor = base([-20.0, 20.0], [-5.0, 10.0]);
        let slanted = flat(Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.8, 0.6), Vec3::new(0.0, -0.6, 0.8), [50.0, 20.0]);
        let met = meeting(&[("Base", &floor, [10.0, 0.0, 0.0]), ("Slanted", &slanted, [0.0, 14.0, 24.0])], true).unwrap();
        assert_eq!(met.pairs, [[0, 1]]);
        let [low, _] = span(&met, 1);
        assert!((low.z + 76.5).abs() < 0.05, "{low:?}");
    }

    /// A side never comes to a sheet from the side of it that is cut away. An upright sheet on
    /// y = 0, x 0…34, z 0…9, and one on the plane z = 0.18 (x - 10), x 0…8, that stops 3 short of
    /// it: that plane runs through the first sheet from (10, 0) up. Keeping what lies over it, the
    /// lower side is short of it where x < 10 and both are continued. Keeping what lies under it,
    /// that part of the side goes, and the two don't meet.
    #[test]
    fn a_side_on_the_part_that_goes_faces_nothing() {
        let wall = upright([0.0, 0.0], [34.0, 0.0], [0.0, 9.0]);
        let ramp = flat(Vec3::new(0.0, 3.0, -1.8), Vec3::new(1.0, 0.0, 0.18).normalized().unwrap(), Vec3::Y, [8.0 * 1.0324_f64.sqrt(), 17.0]);
        let on = |keep: [f64; 3]| meeting(&[("Wall", &wall, keep), ("Ramp", &ramp, [4.0, 10.0, -1.08])], true);
        let over = on([2.0, 0.0, 5.0]).unwrap();
        assert!(over.grown.iter().all(Option::is_some));
        assert!(on([30.0, 0.0, 1.0]).is_err());
    }

    /// A flat sheet whose sides run together: 40 wide at the base and 10 at z = 30, so that they
    /// meet 10 past its top. A lid 5 above it calls for two and a half times that, 12.5, where
    /// the sides would have crossed; it is continued as far as they stay apart, a hundredth short
    /// of 10. Trimmed by the lid it is 40 wide to 5, over 35: 787.5.
    #[test]
    fn a_sheet_whose_sides_run_together_is_not_continued_past_where_they_meet() {
        let outer = Loop2::polygon(&[Vec2::ZERO, Vec2::new(40.0, 0.0), Vec2::new(25.0, 30.0), Vec2::new(15.0, 30.0)]);
        let tapered = patch_region(&Plane::new(Vec3::ZERO, Vec3::X, Vec3::Z).unwrap(), &Region2 { outer, holes: vec![] }).unwrap();
        let lid = flat(Vec3::new(0.0, -20.0, 35.0), Vec3::X, Vec3::Y, [40.0, 40.0]);
        let keep = [20.0, 0.0, 10.0];
        let met = meeting(&[("Tapered", &tapered, keep), ("Lid", &lid, [20.0, 10.0, 35.0])], true).unwrap();
        assert_eq!(met.pairs, [[0, 1]]);
        let [low, high] = span(&met, 0);
        assert!(close(low, [0.0, 0.0, 0.0]) && close(high, [40.0, 0.0, 39.9]), "{low} {high}");
        let cut = crate::trim_by_met_sheet(met.grown[0].as_ref().unwrap(), &lid, TrimKeep::Side(Vec3::from(keep))).unwrap();
        assert!((measure(&cut).unwrap().area - 787.5).abs() < 1e-6, "{}", measure(&cut).unwrap().area);
    }

    /// A small sheet 0.002 above a large base, less than a millionth of the base's size and far
    /// more than one of its own: it is short of the base, as its own cut would find it. It is
    /// continued through it with `extend`, and cut to 40 × 20.002; without, it meets nothing.
    #[test]
    fn a_small_sheet_is_short_by_its_own_measure() {
        let floor = base([0.0, 3000.0], [0.0, 3000.0]);
        let a = upright([1000.0, 1480.0], [1000.0, 1520.0], [0.002, 20.002]);
        let keep = [1000.0, 1500.0, 10.0];
        let sheets = [("Base", &floor, [1500.0, 1500.0, 0.0]), ("A", &a, keep)];
        let met = meeting(&sheets, true).unwrap();
        assert_eq!(met.pairs, [[0, 1]]);
        assert!(met.grown[0].is_none());
        let cut = crate::trim_by_met_sheet(met.grown[1].as_ref().unwrap(), &floor, TrimKeep::Side(Vec3::from(keep))).unwrap();
        assert!((measure(&cut).unwrap().area - 800.08).abs() < 1e-6, "{}", measure(&cut).unwrap().area);
        let e = meeting(&sheets, false).unwrap_err().to_string();
        assert!(e.contains("does not reach any of the other surfaces") && e.contains("extend it to meet"), "{e}");
    }
}
