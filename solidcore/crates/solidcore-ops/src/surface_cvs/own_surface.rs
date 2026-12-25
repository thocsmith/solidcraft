//! Faces cut along parameter lines of their spline surface, each put on a surface of its own.
//!
//! A cut leaves a face the whole surface and a smaller loop, which the net edits refuse as
//! trimmed. Where the loop runs along parameter lines, the kernel cuts the net itself
//! ([`solidcore::eval::own_surface`]: the same surface at every parameter) and the face is then
//! the whole of its surface. Only the face's own surface, box and pcurves change: every edge with
//! its curve, every vertex, the other faces and the topology are the record's. Ops picks the faces
//! and puts the kernel's answer in the record.

use solidcore::eval::own_surface::{
    own_surface, parameter_line as line_of, past_line, reach_the_same, Held, LoopUse, NoLine,
};
use solidcore::eval::Curve2 as KernelCurve2;
use solidcore_convert::{curve2, record_curve2, record_surface, surface};
use solidcore_record::brep::{Brep, Face, Loop};

use super::{solid_verdict, stays_solid, untrimmed_face, Direction, Surface};
use crate::body::Body;
use crate::sweep::Curve;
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

/// A use of a loop: its pcurve, direction and its edge's tolerance.
type Use = (KernelCurve2, bool, f64);

/// The one edge loop of `face` for the kernel; `None` for a face with holes or none.
///
/// # Errors
/// [`Error::Argument`] for a use of an edge the record has not.
fn uses_of(body: &Brep, face: &Face) -> Result<Option<Vec<Use>>> {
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

fn loop_uses(uses: &[Use]) -> Vec<LoopUse<'_>> {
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
/// [`Error::Record`] for a record the kernel refuses or a net it cannot cut; [`Error::Argument`]
/// for a record whose loops name no edge of it.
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
    uses: Option<&[Use]>,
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

/// Why [`parameter_line`] has no line for a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineRefusal {
    /// The face is not on a B-spline surface of its own.
    NotSpline,
    /// The value is not strictly between the face's ends that way, which these are.
    Outside([f64; 2]),
}

/// The parameter `along` a knot vector, as the one its line holds.
///
/// # Errors
/// [`Error::Argument`] for both at once.
fn held(along: Direction) -> Result<Held> {
    match along {
        Direction::U => Ok(Held::U),
        Direction::V => Ok(Held::V),
        Direction::UV => Err(Error::Argument),
    }
}

/// The line on face `face` of `body` where its parameter `along` is `value`: a row of the
/// surface's own net ([`solidcore::eval::own_surface::parameter_line`]), as far as the face
/// reaches, for [`crate::trim::split_face_by_curves`] to split the face along.
///
/// # Errors
/// [`Error::Argument`] for a face the body has not, loops that name no edge of it or both ways at
/// once; [`Error::Record`] for a net the kernel cannot read or cut.
pub fn parameter_line(
    body: &Brep,
    face: usize,
    along: Direction,
    value: f64,
) -> Result<std::result::Result<Curve, LineRefusal>> {
    let face = body.faces.get(face).ok_or(Error::Argument)?;
    if face.nurbs.is_some() {
        return Ok(Err(LineRefusal::NotSpline));
    }
    let on = surface(&face.surface).map_err(|_| Error::Argument)?;
    // A face with holes is cut over its whole surface: the split keeps what lies in the face.
    let uses = uses_of(body, face)?.unwrap_or_default();
    Ok(
        match line_of(&on, &loop_uses(&uses), held(along)?, value).map_err(unmade)? {
            Ok(line) => Ok(Curve::Nurbs {
                degree: line.degree,
                points: line.points,
                knots: line.knots,
            }),
            Err(NoLine::NotSpline) => Err(LineRefusal::NotSpline),
            Err(NoLine::Outside(ends)) => Err(LineRefusal::Outside(ends)),
        },
    )
}

/// Which of `faces` of `body`, the pieces of a face split along [`parameter_line`], lie past the
/// line (the larger parameter), by place; `None` where a piece's loops do not tell.
///
/// # Errors
/// [`Error::Argument`] for a face the body has not, loops that name no edge of it or both ways at
/// once.
pub fn past_parameter_line(
    body: &Brep,
    faces: &[usize],
    along: Direction,
    value: f64,
) -> Result<Vec<Option<bool>>> {
    let held = held(along)?;
    faces
        .iter()
        .map(|&f| {
            let face = body.faces.get(f).ok_or(Error::Argument)?;
            let uses = uses_of(body, face)?;
            Ok(uses.and_then(|u| past_line(&loop_uses(&u), held, value)))
        })
        .collect()
}
