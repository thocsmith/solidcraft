//! Where two surfaces would meet if each ran on past its edges: Intersection Curve with `past_edge`.
//!
//! Each surface is continued as Mutual Trim's extend continues it, by the same function
//! ([`crate::surface_extend::continued_until`]: naturally, on its own surface), and the curve is the
//! imprint's, as without the option ([`crate::intersection::met`]). So it is the line the two meet at
//! once trimmed with extend. Neither surface is changed.
//!
//! What is continued is a side that faces the other surface: one the line runs along, within half a
//! right angle. A side the line runs out through (an upright side of a wall over a floor) is where the
//! surface ends beside it: the curve ends there, not at the end of a floor wider than the wall. A
//! continuation is long enough once the curve ends on none of its far edges, where a longer one would
//! give more of it.
//!
//! Nothing here asks which surface was picked first: each side of either that faces the other is
//! continued alone, up to the other as it is, and every line found is given; where none is, the two
//! sides nearest each other are continued together, as Mutual Trim does.

use std::rc::Rc;

use solidcore_record::Vec3;
use solidcraft_geom::prelude::*;

use crate::body::Body;
use crate::distance::Members;
use crate::intersection::{Met, lies_on, met, part};
use crate::surface_extend::{Common, Facing, Shown, continued_until, on_tolerance};
use crate::surface_trim::{Boundary, boundary, halted, joined_at_vertices, near_reach, nearest_pair, on_one_surface, run_from, said};
use crate::surface_trim::{sides_facing, sides_toward, touch_of};
use crate::{KernelError, Result};

pub use solidcraft_kernel_api::op_values::MeetingPast;

/// How often the ends of a line are looked at again for a side that stops it ([`Past::run_on`]): each
/// time takes in at least one side more, a line has two ends on two surfaces, and the last look
/// finds none.
const ROUNDS: usize = 5;

/// How much of the way along the curve a point of it may stand off a side the curve runs along: the
/// sine of half a right angle ([`Past::sides_at_ends`]).
const ALONG: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// The share of an edge of the curve, from its end, at which its direction there is read.
const NEAR_END: f64 = 1.0 / 64.0;

/// Where `a` (or its faces `a_face`) meets `b` (or its faces `b_face`), each continued past its edges
/// where it stops short of the other: [`crate::meeting_edges`]' edges, whole. Where they already meet,
/// what they meet along is part of the answer, run on where a side facing the other cut it short.
///
/// A solid has no edge to run on past: it is met as it is, and only the other is continued. One face
/// of a solid runs on as a surface of its own; the solid is not touched.
///
/// # Errors
/// [`KernelError::Invalid`] where they don't meet however far each is continued, with why where an
/// extension was refused; [`KernelError::Stopped`]; the kernel's failures.
pub fn meeting_edges_past(a: &Body, a_face: Option<&[usize]>, b: &Body, b_face: Option<&[usize]>, chord: f64) -> Result<MeetingPast> {
    for x in [a, b] {
        x.require_brep("intersection curve")?;
    }
    let (a, b) = (part(a, a_face)?, part(b, b_face)?);
    let mut past = Past::new([&a, &b])?;
    let as_is = met(&a, None, &b, None)?;
    if !as_is.is_empty() {
        past.run_on([Vec::new(), Vec::new()], as_is, f64::INFINITY)?;
    }
    // Sides that stop short though the two meet elsewhere (the other end of an arch) are looked at
    // no farther than Mutual Trim looks for them.
    let near = near_reach([&a, &b]);
    let within = if past.found.is_empty() { f64::INFINITY } else { near };
    for x in 0..2 {
        for side in past.facing(x)? {
            if !past.taken(x, &side) {
                past.extended_at(alone(x, side), within)?;
            }
        }
    }
    if past.found.is_empty() {
        let [mut of_a, mut of_b] = [past.sides(0)?, past.sides(1)?];
        let mut within = f64::INFINITY;
        while let Some(pair) = nearest_pair(&mut of_a, &mut of_b) {
            past.extended_at(pair, within)?;
            within = near;
        }
    }
    past.drawn(chord)
}

/// The sides to continue when it is `side` of surface `x` (0 or 1) alone.
fn alone(x: usize, side: Vec<Vec3>) -> [Vec<Vec3>; 2] {
    if x == 0 { [side, Vec::new()] } else { [Vec::new(), side] }
}

/// One edge of the curve: the imprinted body that holds it, and its index there.
struct Line {
    cut: Rc<Body>,
    edge: usize,
}

/// The curve of two surfaces as it is looked for.
struct Past<'a> {
    bodies: [&'a Body; 2],
    /// The boundary of each; no edges for a solid.
    rims: [Boundary; 2],
    /// Whether each lies on one surface.
    one: [bool; 2],
    found: Vec<Line>,
    /// The middles of the edges of each looked at already.
    taken: [Vec<Vec3>; 2],
    cut_short: bool,
    /// Why the first extension that was refused was.
    refused: Option<KernelError>,
}

impl<'a> Past<'a> {
    fn new(bodies: [&'a Body; 2]) -> Result<Self> {
        let [a, b] = bodies;
        Ok(Past {
            bodies,
            rims: [boundary(a)?, boundary(b)?],
            one: [on_one_surface(a), on_one_surface(b)],
            found: Vec::new(),
            taken: [Vec::new(), Vec::new()],
            cut_short: false,
            refused: None,
        })
    }

    /// The other surface of the two.
    fn other(x: usize) -> usize {
        1 - x
    }

    /// Whether surface `x` can be continued at all: a surface body with an edge to go past.
    fn runs_on(&self, x: usize) -> bool {
        self.bodies[x].is_surface() && !self.rims[x].edges.is_empty()
    }

    /// The sides of surface `x` that face the other ([`sides_facing`]).
    fn facing(&self, x: usize) -> Result<Vec<Vec<Vec3>>> {
        if !self.runs_on(x) {
            return Ok(Vec::new());
        }
        let y = Self::other(x);
        sides_facing(self.bodies[x], self.bodies[y], self.one[y])
    }

    /// The sides of surface `x` to continue together with one of the other: those that face it, or
    /// else those Mutual Trim takes (any that head toward it, or the nearest).
    fn sides(&self, x: usize) -> Result<Vec<Vec<Vec3>>> {
        let facing = self.facing(x)?;
        if !facing.is_empty() || !self.runs_on(x) {
            return Ok(facing);
        }
        let y = Self::other(x);
        sides_toward(self.bodies[x], self.bodies[y], self.one[y])
    }

    /// Whether `side` of surface `x` was looked at already.
    fn taken(&self, x: usize, side: &[Vec3]) -> bool {
        side.iter().any(|p| self.taken[x].contains(p))
    }

    /// The two surfaces continued at the sides `at`, no more than `within`, and what they then meet
    /// along run on ([`Past::run_on`]). A side that can't be continued, or doesn't reach, gives
    /// nothing.
    fn extended_at(&mut self, at: [Vec<Vec3>; 2], within: f64) -> Result<()> {
        match self.search(&at, within, &[]) {
            Ok(Some(set)) => self.run_on(at, set, within),
            Ok(None) => {
                self.take(&at);
                Ok(())
            }
            Err(e) => {
                self.take(&at);
                self.not_built(e)
            }
        }
    }

    fn take(&mut self, at: &[Vec<Vec3>; 2]) {
        for (taken, at) in self.taken.iter_mut().zip(at) {
            taken.extend(at);
        }
    }

    /// An extension refused: kept as the reason, for where nothing is found. A stop or a failure
    /// inside ([`halted`]) is passed on.
    fn not_built(&mut self, e: KernelError) -> Result<()> {
        if halted(&e) {
            return Err(e);
        }
        self.refused.get_or_insert(e);
        Ok(())
    }

    /// `set`, what the surfaces continued at `at` meet along, run on past each side that stops it: an
    /// end of the curve on a side that faces the other surface is that side stopping short, not the
    /// surface ending beside it. That side is continued too, all of them together, until no end is left
    /// on one; kept as far as it came, and told ([`MeetingPast::cut_short`]), where they can't be.
    fn run_on(&mut self, mut at: [Vec<Vec3>; 2], mut set: Vec<Met>, within: f64) -> Result<()> {
        let mut open = true;
        for _ in 0..ROUNDS {
            let mut wider = at.clone();
            for (x, wide) in wider.iter_mut().enumerate() {
                let stopped = self.sides_at_ends(x, &set, wide)?;
                wide.extend(stopped.into_iter().flatten());
            }
            if wider == at {
                open = false;
                break;
            }
            self.take(&wider);
            match self.search(&wider, within, &set) {
                Ok(Some(more)) => (at, set) = (wider, more),
                Ok(None) => break,
                Err(e) => {
                    self.not_built(e)?;
                    break;
                }
            }
        }
        self.cut_short |= open;
        self.take(&at);
        self.keep(set)
    }

    /// The surfaces continued at the sides `at` until they meet along something `known` doesn't
    /// hold, whose ends all lie off the far edges of what was continued; what they then meet along.
    fn search(&self, at: &[Vec<Vec3>; 2], within: f64, known: &[Met]) -> Result<Option<Vec<Met>>> {
        let ([a, b], [at_a, at_b]) = (self.bodies, at);
        let tol = on_tolerance(a, b).max(on_tolerance(b, a));
        continued_until([&Facing { body: a, at: at_a }, &Facing { body: b, at: at_b }], within, |shown| {
            let [sa, sb] = shown;
            let set = met(&sa.body, None, &sb.body, None)?;
            let mut lines = 0usize;
            for met in &set {
                for shown in shown {
                    if touches_far_edge(met, shown)? {
                        return Ok(Common::TooShort);
                    }
                }
                let mut fresh = Vec::new();
                for &edge in &met.edges {
                    if !covered(&met.cut, edge, known, tol)? && !self.holds(&met.cut, edge, tol)? {
                        let vertices = met.cut.record().edges.get(edge).map(|e| e.vertices).ok_or_else(|| lost(edge))?;
                        fresh.push((edge, vertices));
                    }
                }
                lines += joined_at_vertices(fresh).len();
            }
            Ok(match lines {
                0 => Common::TooShort,
                1 => Common::Once(set),
                _ => Common::More(set),
            })
        })
    }

    /// The sides of surface `x`, besides those at `at`, that an end of `set` lies on and that the curve
    /// runs along there: a point of it a little way in stands off the side by no more than
    /// [`ALONG`] of its way from the end. A side the curve itself lies on (the surface ends on the
    /// other there) stops nothing.
    fn sides_at_ends(&self, x: usize, set: &[Met], at: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
        let (body, rim) = (self.bodies[x], &self.rims[x]);
        let mut sides: Vec<Vec<Vec3>> = Vec::new();
        if !self.runs_on(x) {
            return Ok(sides);
        }
        for met in set {
            let touch = touch_of(body).max(touch_of(&met.cut));
            let record = met.cut.record();
            for &edge in &met.edges {
                let e = record.edges.get(edge).ok_or_else(|| lost(edge))?;
                let curve = solidcore_ops::eval_curve::ExactCurve::read(e.parameters())
                    .map_err(|err| KernelError::Failed(format!("intersection curve: an edge's curve: {err}")))?;
                let point = |fraction: f64| curve.at(e.interval, fraction).map(|(p, _)| p).ok_or_else(|| lost(edge));
                for (end, vertex) in [(0.0f64, e.vertices[0]), (1.0, e.vertices[1])] {
                    // Where two edges of the curve join, it goes on.
                    let joined = |other: &usize| *other != edge && record.edges.get(*other).is_some_and(|o| o.vertices.contains(&vertex));
                    if e.vertices[0] == e.vertices[1] || met.edges.iter().any(joined) {
                        continue;
                    }
                    let (p, inside, middle) = (point(end)?, point((end - NEAR_END).abs())?, point(0.5)?);
                    let way = (inside - p).len();
                    for (k, (mid, _)) in rim.edges.iter().enumerate() {
                        let Some(&id) = rim.edge_ids.get(k) else { continue };
                        if at.contains(mid) || sides.iter().any(|side| side.contains(mid)) {
                            continue;
                        }
                        let off = |q: Vec3| -> Result<f64> {
                            Ok(crate::distance::point_closest(q, body, Members::Edges(&[id]))?.ok_or_else(|| lost(edge))?.distance)
                        };
                        if off(p)? <= touch && off(middle)? > touch && off(inside)? <= ALONG * way {
                            sides.push(run_from(rim, k));
                        }
                    }
                }
            }
        }
        Ok(sides)
    }

    /// Whether edge `edge` of `cut` lies on one of the lines found, all along.
    fn holds(&self, cut: &Body, edge: usize, tol: f64) -> Result<bool> {
        for line in &self.found {
            if lies_on(cut, edge, &line.cut, &[line.edge], tol)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Takes the edges of `set` in, but for those a line found covers; a line one of them covers gives
    /// its place to it.
    fn keep(&mut self, set: Vec<Met>) -> Result<()> {
        let tol = on_tolerance(self.bodies[0], self.bodies[1]).max(on_tolerance(self.bodies[1], self.bodies[0]));
        for met in set {
            let cut = Rc::new(met.cut);
            for edge in met.edges {
                if self.holds(&cut, edge, tol)? {
                    continue;
                }
                let mut place = None;
                let mut kept = Vec::with_capacity(self.found.len() + 1);
                for line in std::mem::take(&mut self.found) {
                    if lies_on(&line.cut, line.edge, &cut, &[edge], tol)? {
                        place.get_or_insert(kept.len());
                    } else {
                        kept.push(line);
                    }
                }
                let place = place.unwrap_or(kept.len());
                kept.insert(place, Line { cut: Rc::clone(&cut), edge });
                self.found = kept;
            }
        }
        Ok(())
    }

    /// The curve found, or why there is none.
    fn drawn(self, chord: f64) -> Result<MeetingPast> {
        if self.found.is_empty() {
            let why = self.refused.map(|e| format!(": {}", said(&e))).unwrap_or_default();
            return Err(KernelError::Invalid(format!(
                "the two don't meet, and neither do they when continued past the edges that face each other{why}"
            )));
        }
        let mut edges = Vec::with_capacity(self.found.len());
        for line in &self.found {
            // One curve, whichever surface's imprint shows a part of it.
            edges.extend(crate::intersection::drawn(&line.cut, &[line.edge], chord, false)?);
        }
        Ok(MeetingPast { edges, cut_short: self.cut_short })
    }
}

/// Whether an end of an edge of `met` lies on a far edge of a surface as `shown`.
fn touches_far_edge(met: &Met, shown: &Shown) -> Result<bool> {
    if shown.far.is_empty() {
        return Ok(false);
    }
    let (record, touch) = (met.cut.record(), touch_of(&shown.body).max(touch_of(&met.cut)));
    for &edge in &met.edges {
        for v in record.edges.get(edge).ok_or_else(|| lost(edge))?.vertices {
            let p = record.vertices.get(v as usize).map(|v| Vec3::from(v.point)).ok_or_else(|| lost(edge))?;
            let off = crate::distance::point_closest(p, &shown.body, Members::Edges(&shown.far))?.ok_or_else(|| lost(edge))?;
            if off.distance <= touch {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether edge `edge` of `cut` lies on an edge of `known`, all along.
fn covered(cut: &Body, edge: usize, known: &[Met], tol: f64) -> Result<bool> {
    for met in known {
        if lies_on(cut, edge, &met.cut, &met.edges, tol)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn lost(edge: usize) -> KernelError {
    KernelError::Failed(format!("intersection curve: edge {edge} can't be read"))
}
