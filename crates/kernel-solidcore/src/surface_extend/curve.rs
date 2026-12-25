//! Extend up to a curve: the new edge is that curve, where it lies on the sheet's own extension.
//!
//! The curve becomes a tool, and the extension goes up to it by the one up-to-target path
//! ([`super::extend_surface_noted`] with [`ExtendLimit::UpTo`]): the same search, refusals and cut
//! back as up to a plane or a face. Only the tool is worked out here, and how far the new edge is from
//! the curve. The surface is never bent to reach it.
//!
//! The tool is the curve swept square to the extension, along the mean normal of the extension where
//! the curve lies over it ([`crate::splitface::curves3d_tool`], as Split Face sweeps a 3D curve): a
//! curve on the extension cuts it along itself, whatever sketch it was drawn in. Where the sweep would
//! meet the sheet as it was (the far side of a tube open along one side), it is kept to half way there. A
//! curve that goes round a sheet, closed (a tube's end) or more than half way, has no one normal: its
//! tool is the plane it lies in.
//!
//! The new edge is then measured against the curve, at the kernel's points of it. Where it is off
//! the curve by more than the kernel places a cut, that is said: how far, and where. An edge that runs on past
//! an end of the curve is told apart ([`ExtendNote::PassesCurveBy`], [`ExtendNote::RunsPastCurveEnd`]).

use solidcraft_geom::prelude::*;

use solidcore_ops::extend::FLAT_RUN_OFF_OF_A_TRIMMED_EDGE;
use solidcore_ops::measure::Toward;
use solidcore_ops::ruled_strip::Reach;
use solidcore_record::{Plane, Vec3, brep};

use super::{Attempted, ExtendLimit, ExtendMode, ExtendNote, ExtendOptions, FIRST_ROOM, GROW_SAMPLES, REACH, Refusal};
use super::{
    continued, edge_middle, extend_surface, extend_surface_noted, failed, grown_in, nearest_boundary_edge, off_seams, picked_edges, searched,
};
use crate::body::Body;
use crate::splitface::{ToolSide, curves3d_tool, sweep_clear_of, sweep_turns_back};
use crate::{KernelError, PathSeg, Result, SplitTool};

/// `body`'s boundary edges picked by `at` extended up to the curve `curves`, one or more pieces that
/// join end to end, in any order and either way round (`mode` and `neighbours` as [`ExtendOptions`]
/// give them): up to the curve swept square to the extension (see the module notes), with what is to
/// be said where the new edge is not the curve.
///
/// # Errors
/// [`KernelError::Invalid`] for no curve, pieces that don't join into one, a law extension (not
/// supported yet), a curve the extension never comes to lie under, one that crosses the sheet as it is, and
/// one round the sheet that lies in no plane; [`KernelError::Failed`] where the new edge could not be measured
/// against the curve; and [`super::extend_surface`]'s, up to that tool.
pub fn extend_up_to_curve(
    body: &Body,
    at: &[Vec3],
    curves: Vec<Vec<PathSeg>>,
    mode: ExtendMode,
    neighbours: bool,
) -> Result<(Body, Vec<ExtendNote>)> {
    body.require_brep("extend")?;
    if mode == ExtendMode::Law {
        return Err(KernelError::Invalid("not supported yet: an extension at an angle up to a curve (pick a plane or a face)".into()));
    }
    let chain = joined(curves)?;
    let tool = tool_of(body, at, &chain, mode)?;
    let (out, mut notes) = extend_surface_noted(body, at, &ExtendOptions { mode, limit: ExtendLimit::UpTo(&tool), neighbours, angle: 0.0 })?;
    notes.extend(off_the_curve(body, &out, &tool, &chain)?);
    Ok((out, notes))
}

/// How near two ends of the pieces of a curve are the same point: a hundred times the kernel's
/// working tolerance of 1e-5, as near as a sketch's ends that were drawn or linked to each other come.
const JOINS: f64 = 1e-3;

/// The pieces `curves` as one curve, end to end, each turned round where it runs the other way.
fn joined(mut curves: Vec<Vec<PathSeg>>) -> Result<Vec<PathSeg>> {
    let ends = |segs: &[PathSeg]| segs.first().zip(segs.last()).map(|(a, b)| [a.start(), b.end()]);
    if curves.iter().any(|segs| ends(segs).is_none_or(|[a, b]| !a.is_finite() || !b.is_finite())) {
        return Err(KernelError::Invalid("a curve to extend up to has no points".into()));
    }
    let turned = |segs: Vec<PathSeg>| -> Vec<PathSeg> { segs.iter().rev().map(PathSeg::reversed).collect() };
    let mut chain = curves.pop().ok_or_else(|| KernelError::Invalid("pick a curve to extend up to".into()))?;
    while !curves.is_empty() {
        let Some([start, end]) = ends(&chain) else { break };
        let next = curves.iter().enumerate().find_map(|(i, segs)| {
            let [a, b] = ends(segs)?;
            let meets = |p: Vec3, q: Vec3| p.dist(q) <= JOINS;
            // Whether it goes before the chain, and whether it is turned round for that.
            [(false, meets(end, a), false), (false, meets(end, b), true), (true, meets(start, b), false), (true, meets(start, a), true)]
                .into_iter()
                .find_map(|(before, joins, turn)| joins.then_some((i, before, turn)))
        });
        let Some((i, before, turn)) = next else {
            return Err(KernelError::Invalid("the curves to extend up to don't join end to end: pick those of one curve".into()));
        };
        let piece = curves.swap_remove(i);
        let piece = if turn { turned(piece) } else { piece };
        let rest = if before { std::mem::replace(&mut chain, piece) } else { piece };
        chain.extend(rest);
    }
    Ok(chain)
}

/// Whether the curve `chain` closes on itself.
fn closes(chain: &[PathSeg]) -> bool {
    let arr = |p: Vec3| [p.x, p.y, p.z];
    chain.first().zip(chain.last()).is_some_and(|(a, b)| solidcore_ops::curve_sweep::closes(arr(a.start()), arr(b.end())))
}

/// The tool the curve `chain` is for an extension of `body` past its edges picked by `at` (see the
/// module notes).
fn tool_of(body: &Body, at: &[Vec3], chain: &[PathSeg], mode: ExtendMode) -> Result<SplitTool<'static>> {
    if at.is_empty() || at.len() > super::MAX_PICKS || at.iter().any(|p| !p.is_finite()) {
        return Err(KernelError::Invalid("pick the edges to extend".into()));
    }
    let record = crate::native::brep_record(body)?;
    let at = &off_seams(&record, body.size(), at)?;
    let picked = picked_edges(&record, body.size(), at)?;
    let middles = picked.iter().map(|(e, _)| edge_middle(&record, *e)).collect::<Result<Vec<_>>>()?;
    if closes(chain)
        && let Some(plane) = plane_round(chain, &middles, body.size() * 1e-6)?
    {
        return Ok(SplitTool::Plane(plane));
    }
    // Long enough to lie under all of the curve that it can (a path on a surface runs longer than
    // the straight way), so its normals are read along the whole of it; one too long for the surface is shortened.
    let size = body.size().max(1e-6);
    let (lo, hi) = crate::splitface::bounds_of(chain).ok_or_else(|| KernelError::Invalid("the curve to extend up to has no points".into()))?;
    let far = middles
        .iter()
        .map(|p| solidcore_ops::measure::box_max_distance_to_point(lo, hi, [p.x, p.y, p.z]))
        .try_fold(0.0f64, |far, d| d.map(|d| far.max(d)))
        .map_err(|e| failed("curve distance", e.to_string()))?;
    let longest = size * REACH;
    let mut over_none = None;
    let found = searched((FIRST_ROOM * far).max(super::FIRST_REACH * size).min(longest), longest, "curve", |length| {
        let (long, faces) = lengthened(body, at, &picked, length, mode)?;
        match curves3d_tool(&long, &faces, vec![chain.to_vec()], None) {
            // Round most of a tube there is no one way to sweep the curve either: its plane, again.
            Ok(tool) => Ok(Some((!sweep_turns_back(&long, &faces, &tool)?).then_some(tool))),
            Err(e @ KernelError::Invalid(_)) => {
                over_none.get_or_insert(e);
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    })?;
    match found {
        Reach::Cut(Some(tool)) => sweep_clear_of(body, tool),
        Reach::Cut(None) => {
            let plane = plane_round(chain, &middles, body.size() * 1e-6)?;
            plane.map(SplitTool::Plane).ok_or_else(|| KernelError::Invalid(NO_PLANE.into()))
        }
        Reach::Missed => {
            let why = over_none.map(|e| format!(" ({})", why(&e))).unwrap_or_default();
            Err(KernelError::Invalid(format!("the extension never comes to lie under the curve{why}")))
        }
        Reach::Folded => Err(KernelError::Invalid("the extension folds over itself or leaves its surface before it reaches the curve".into())),
    }
}

/// Why a curve round the sheet is refused.
const NO_PLANE: &str = "not supported yet: extending up to a curve that goes round the sheet and lies in no plane";

/// The reason a refusal gives, alone.
fn why(e: &KernelError) -> String {
    match e {
        // An extension takes no direction to sweep the curve along: that advice is Split Face's.
        KernelError::Invalid(why) => why.trim_end_matches(": give a direction").to_string(),
        e => e.to_string(),
    }
}

/// The extension `length` long, to read where the curve lies over it, and its faces that grew. One
/// tangent off an edge trimmed within a curved surface runs off as its own strip, or grows along the
/// surface ([`super::extend_surface`]): all its faces.
fn lengthened(body: &Body, at: &[Vec3], picked: &[(usize, usize)], length: f64, mode: ExtendMode) -> Attempted<(Body, Vec<usize>)> {
    match continued(body, at, picked, length, mode, false) {
        Ok((long, grown, ..)) => {
            let faces = grown_in(&long, &grown)?.into_iter().collect();
            Ok((long, faces))
        }
        Err(Refusal::Other(KernelError::Invalid(m))) if mode == ExtendMode::Tangent && m.contains(FLAT_RUN_OFF_OF_A_TRIMMED_EDGE) => {
            let long = extend_surface(body, at, &ExtendOptions { mode, limit: ExtendLimit::Distance(length), neighbours: true, angle: 0.0 })?;
            let faces = (0..long.face_count()).collect();
            Ok((long, faces))
        }
        Err(e) => Err(e),
    }
}

/// The plane the curve `chain`, closed or round most of the sheet, lies in, where the sheet comes at it
/// from outside that plane: no middle of a picked edge (`middles`) lies in it, within `on`. So the curve
/// goes round the sheet's extension. `None` where one does: the curve lies round the edge on the sheet's
/// own plane, as a circle round a disc does.
///
/// # Errors
/// [`KernelError::Invalid`] where it lies in no plane.
fn plane_round(chain: &[PathSeg], middles: &[Vec3], on: f64) -> Result<Option<Plane>> {
    let curves: Vec<brep::Curve> = crate::point_path::record_curves(chain)?.into_iter().map(|(curve, _)| curve).collect();
    let found = solidcore_ops::curve_plane::plane_of(&curves).map_err(|e| failed("the curve's plane", e.to_string()))?;
    let plane =
        found.and_then(|p| Plane::from_normal(Vec3::from(p.origin), Vec3::from(p.normal))).ok_or_else(|| KernelError::Invalid(NO_PLANE.into()))?;
    Ok(middles.iter().all(|p| plane.height(*p).abs() > on).then_some(plane))
}

/// What is to be said of `out` (`body` extended up to `tool`, the curve `chain`'s): how far its new
/// edge is from the curve at the most, beside it and past its ends, where that is more than the
/// kernel places a cut.
///
/// # Errors
/// [`KernelError::Invalid`] where the new edge runs through the sheet as it was: the curve crosses it,
/// and an extension only ever extends. [`KernelError::Failed`] where no edge lies along the tool.
fn off_the_curve(body: &Body, out: &Body, tool: &SplitTool, chain: &[PathSeg]) -> Result<Vec<ExtendNote>> {
    let on = (10.0 * out.tolerance().max(body.tolerance())).max(out.size() * 1e-6);
    let new = points_along(out, tool, on)?;
    if new.is_empty() {
        return Err(KernelError::Failed("extend: the extension's new edge could not be found to measure it against the curve".into()));
    }
    for p in &new {
        if body.face_and_dist_at(*p, on).is_some() && nearest_boundary_edge(body, *p)?.is_some_and(|(_, d)| d > on) {
            return Err(KernelError::Invalid(format!(
                "the curve crosses the sheet as it is, near {p}: an extension only goes on past the picked edges (Trim cuts a sheet back to a curve)"
            )));
        }
    }
    let curves = crate::point_path::record_curves(chain)?;
    // The curve's ends, none for a closed one, and the way it is swept, none for its plane.
    let ends = chain.first().zip(chain.last()).filter(|_| !closes(chain)).map(|(a, b)| [a.start(), b.end()]);
    let along = match tool {
        SplitTool::Curves3d { wires } => wires.first().map(|w| w.along),
        _ => None,
    };
    let (mut beside, mut past): (Option<(f64, Vec3)>, Option<(f64, Vec3)>) = (None, None);
    let distance = |p: Vec3, curve: &brep::Curve, interval: [f64; 2]| -> Result<f64> {
        solidcore_ops::curve::closest_point_over(curve, interval, [p.x, p.y, p.z], (0.01 * on).max(1e-12))
            .map_err(|e| failed("the new edge's distance from the curve", e.to_string()))?
            .map(|c| c.distance)
            .ok_or_else(|| KernelError::Failed("extend: the new edge's distance from the curve could not be measured".into()))
    };
    for p in new {
        let mut nearest = f64::INFINITY;
        for (curve, interval) in &curves {
            nearest = nearest.min(distance(p, curve, *interval)?);
        }
        if nearest <= on {
            continue;
        }
        // Nearest an end of the curve: past it, by its distance from the line the end is swept along,
        // or on that line and so beside it.
        let mut run = 0.0;
        if let Some(end) = ends.iter().flatten().find(|e| e.dist(p) <= nearest + 0.1 * on) {
            run = match along {
                Some(along) => {
                    let [a, b] = [*end - along * (2.0 * nearest), *end + along * (2.0 * nearest)];
                    let line = brep::Curve::Line { start: [a.x, a.y, a.z], end: [b.x, b.y, b.z] };
                    distance(p, &line, [0.0, 1.0])?
                }
                None => nearest,
            };
        }
        let (most, by) = if run > on { (&mut past, run) } else { (&mut beside, nearest) };
        if most.is_none_or(|(d, _)| by > d) {
            *most = Some((by, p));
        }
    }
    let beside = beside.map(|(distance, at)| ExtendNote::PassesCurveBy { distance, at });
    let past = past.map(|(distance, at)| ExtendNote::RunsPastCurveEnd { distance, at });
    Ok(beside.into_iter().chain(past).collect())
}

/// Points along the boundary edges of `out` that lie on `tool` all along, within `on`: the kernel's
/// points of each edge, its ends included.
fn points_along(out: &Body, tool: &SplitTool, on: f64) -> Result<Vec<Vec3>> {
    let side = ToolSide::of(tool, out)?;
    let form = out.ops_body().ok_or_else(|| failed("the new edge", "the extension has no solidcore form"))?;
    let (ops, order) = &*form;
    let r = out.record();
    let mut points = Vec::new();
    for (i, e) in r.edges.iter().enumerate() {
        if e.uses.len() != 1 {
            continue;
        }
        let inside = ops.edge_points(order, i, GROW_SAMPLES).map_err(|err| failed("the new edge", err.to_string()))?;
        let ends = e.vertices.iter().filter_map(|v| r.vertices.get(*v as usize)).map(|v| v.point);
        let along: Vec<Vec3> = ends.chain(inside).map(Vec3::from).collect();
        if along.iter().all(|p| side.at(*p).abs() <= on) {
            points.extend(along);
        }
    }
    Ok(points)
}

/// Where the first extension up to a tool of 3D curves is measured to ([`super::toward_tool`]).
pub(super) fn toward_curves(tool: &SplitTool) -> Option<Toward> {
    let (lo, hi) = crate::splitface::bounds_of_curves(tool)?;
    Some(Toward::Box { lo, hi })
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
