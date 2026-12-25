//! Faces cut along parameter lines of their spline surface, each put on a surface of its own.
//!
//! A cut leaves a face the whole surface and a smaller loop, which the net edits refuse as
//! trimmed. Where the loop runs along parameter lines, the kernel cuts the net itself
//! ([`solidcore::eval::own_surface`]: the same surface at every parameter) and the face is then
//! the whole of its surface. Only the face's own surface, box and pcurves change: every edge with
//! its curve, every vertex, the other faces and the topology are the record's. Ops picks the faces
//! and puts the kernel's answer in the record.

use solidcore::eval::own_surface::{own_surface, reach_the_same, LoopUse};
use solidcore::eval::Curve2 as KernelCurve2;
use solidcore_convert::{curve2, record_curve2, record_surface, surface};
use solidcore_record::brep::{Brep, Face, Loop};

use super::{solid_verdict, stays_solid, untrimmed_face, Surface};
use crate::body::Body;
use crate::{Error, Result};

/// What [`own_surfaces`] did, by face of the record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnSurfaces {
    /// The faces put on a surface of their own.
    pub made: Vec<usize>,
    /// The trimmed spline faces left on their whole surface: a side does not follow a parameter
    /// line, or the face has a hole.
    pub left: Vec<usize>,
}

/// The kernel's words for a surface it cannot read or cut.
fn unmade(e: solidcore::eval::pcurve::Error) -> Error {
    Error::Record(e.to_string())
}

/// A loop's uses: each one's pcurve, direction and its edge's tolerance.
type Uses = Vec<(KernelCurve2, bool, f64)>;

/// The one edge loop of `face` for the kernel; `None` for a face with holes or none.
///
/// # Errors
/// [`Error::Argument`] for a use of an edge the record has not.
fn uses_of(body: &Brep, face: &Face) -> Result<Option<Uses>> {
    let [Loop::Edges { edges }] = face.loops.as_slice() else {
        return Ok(None);
    };
    edges
        .iter()
        .map(|used| {
            let edge = usize::try_from(used.edge)
                .ok()
                .and_then(|e| body.edges.get(e))
                .ok_or(Error::Argument)?;
            Ok((curve2(&used.pcurve), used.forward, edge.tolerance))
        })
        .collect::<Result<_>>()
        .map(Some)
}

fn loop_uses(uses: &Uses) -> Vec<LoopUse<'_>> {
    uses.iter()
        .map(|(pcurve, forward, tolerance)| LoopUse {
            pcurve,
            forward: *forward,
            tolerance: *tolerance,
        })
        .collect()
}

/// Whether `face` lies on a spline surface it is not the whole of.
fn trimmed_spline(face: &Face) -> bool {
    face.nurbs.is_none()
        && matches!(
            face.surface,
            Surface::Spline { .. } | Surface::RationalSpline { .. }
        )
        && untrimmed_face(face).is_err()
}

/// `body` with every trimmed spline face that `before` does not have, and whose loop runs once
/// round a box of its surface's parameters, on the surface over that box: the same points at the
/// same parameters, a net of the face's own. Faces, edges, vertices and loops keep their places,
/// and every edge its curve. A face `before` has on the same surface, reaching as far in its
/// parameters, was not cut since and is left as it is, as is any face on another surface.
///
/// # Errors
/// [`Error::Record`] for a record the kernel refuses or a net it cannot cut; [`Error::Argument`] for a record whose loops name no edge of it.
pub fn own_surfaces(body: &Brep, before: &[&Brep]) -> Result<(Brep, OwnSurfaces)> {
    let mut out = body.clone();
    let mut done = OwnSurfaces::default();
    for (n, (face, slot)) in body.faces.iter().zip(&mut out.faces).enumerate() {
        if !trimmed_spline(face) {
            continue;
        }
        let on = surface(&face.surface).map_err(|_| Error::Argument)?;
        let Some(uses) = uses_of(body, face)? else {
            if !had(before, face, &on, None)? {
                done.left.push(n);
            }
            continue;
        };
        if had(before, face, &on, Some(&uses))? {
            continue;
        }
        let Some(own) = own_surface(&on, &loop_uses(&uses)).map_err(unmade)? else {
            done.left.push(n);
            continue;
        };
        slot.surface = record_surface(own.surface).map_err(|_| Error::Argument)?;
        slot.domain = own.domain;
        if let [Loop::Edges { edges }] = slot.loops.as_mut_slice() {
            for (used, pcurve) in edges.iter_mut().zip(own.pcurves) {
                used.pcurve = record_curve2(pcurve);
            }
        }
        done.made.push(n);
    }
    if !done.made.is_empty() {
        let was_solid = solid_verdict(&Body::from_record(body, true)?.0)?;
        stays_solid(was_solid, &Body::from_record(&out, true)?.0)?;
    }
    Ok((out, done))
}

/// Whether a body of `before` has `face`: a face on the same surface that reaches as far in its
/// parameters, or, for a face with holes (`uses` `None`), one with the same loops.
fn had(
    before: &[&Brep],
    face: &Face,
    on: &solidcore::eval::Surface,
    uses: Option<&Uses>,
) -> Result<bool> {
    for body in before {
        for old in body.faces.iter().filter(|f| f.surface == face.surface) {
            let same = match (uses, uses_of(body, old)?) {
                (Some(now), Some(then)) => {
                    reach_the_same(on, &loop_uses(now), &loop_uses(&then)).map_err(unmade)?
                }
                (None, None) => old.loops.len() == face.loops.len(),
                _ => false,
            };
            if same {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
