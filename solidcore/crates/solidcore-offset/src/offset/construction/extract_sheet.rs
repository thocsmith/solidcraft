//! The joined sheet offset (tangency-labs/solidcraft#32027): the faces of a sheet moved by a
//! distance `d` along their normals as one sheet, faces meeting across their sharp edges
//! extended until their offsets meet or trimmed where they cross.
//!
//! The model: the offset sheet `O(F, d)` is the `d` side of the one-sided thicken of the faces
//! `F` from `0` to `d` ([`OffsetSpec::Thicken`], S1 to S4): the pieces of the material's
//! boundary `∂M` that come from an offset sheet at displacement `d`. Each face of `O` lies on
//! its source face's exact or certified offset (S1); two faces sharing an edge share their
//! mitre (S2); a free edge, or one shared with an unpicked face, maps to the image of that
//! edge, extended to the mitre (S2's step-wall rails, PR #32027's lamina corners); and no
//! part of `O` lies past a face it has crossed (S4's winding labels, with the check below).
//! A closed set of faces (all of a block's) takes the same route: its thicken has no walls,
//! and its `d` side is the offset shell.
//!
//! **A face that vanishes.** An inward offset past a narrow face trims it away (S4 labels it
//! internal) or turns it inside out (a piece of it bounds the material on its wrong side). The
//! extraction holds: (i) every picked face keeps a piece, and (ii) every kept piece faces as its
//! sheet does. Either failing refuses, naming the face
//! ([`OffsetFailure::SheetFaceVanishes`]); every face failing refuses as
//! [`OffsetFailure::SheetOffsetEmpty`]. A body is never built without a face that was picked.
//! Two such faces are refused before S3, which cannot cut them: a sheet S1 found turned inside
//! out, and a face whose neighbours' mitres meet past one of its edges (that edge of its sheet
//! runs back against its input edge) so that its loop encloses its area the other way round.
//! An edge turned over in a face that keeps some of itself is not joined (below).
//!
//! **Leaving such faces out** ([`LostFaces::Drop`], tangency-labs/solidcraft#32961). The faces
//! that are left meet over a lost one: the moved side is followed from the sheet to `d`
//! (the `mitres::front` module), and at each distance on the way where an edge closes, the faces
//! round it that are left are given the edges and corners they share from there on. S2 then
//! builds `Σ` at `d` once more with those, so each corner is solved among the faces that meet in
//! it and the result is one sheet wherever its source is. No surface is made: each face of the
//! result lies on its own face's offset. The rounds end (that module says why).
//!
//! At the sheet's open rim a lost face can have no face on its far side to meet. It then stays
//! in `Σ`, turned over: S3 takes its loops as signed simple loops
//! ([`super::arrangement::ArrangementOptions::signed_loops`]), S4 counts them, and the face
//! beside it ends where the lost face's offset crosses it, the mitre the two had while both were
//! there. No piece of such a face is ever part of the result (a loop reflected through its
//! middle runs the right way round again, and is still nothing of the face).
//!
//! (i) and (ii) are not asked: a face without a piece is left out. In their place, (iii) no kept
//! piece ends at a piece that was taken away, other than one of a face lost at the rim: that
//! would be a gap between two faces, which is no result. Where (iii) fails, or the faces round a
//! closed one have no one place to meet, the faces are
//! not joined, and said so (below). The caller reads which faces went from the attributes: they
//! are the ones no face of the result carries.
//!
//! **Where the first edge closes** (tangency-labs/solidcraft#32962) is given with a refusal
//! ([`construct_offset_sheet_or_closing`]), read from the `Σ` already built: the image of an edge
//! between two input vertices is `1 - d/d*` times its input edge between plane faces, and round a
//! cylinder's arc, `d*` being where it closes. Nothing is built to find it.
//!
//! **Not joined.** Where Stage S2 cannot build or certify `Σ` closed (a gap its closedness
//! check finds, or a step of its own failing as the kernel's fault), or S3, S4 or the
//! extraction fail as the kernel's fault, the faces are not joined:
//! [`OffsetFailure::SheetNotJoined`] names what was found and the input face and edge beside it.
//! The kernel's caller moves those faces apart (each on its own offset, as corners "apart"
//! moves them) and says so, never silently; no refusal is made of input the face-by-face offset
//! builds.
//!
//! **Provenance.** Each face of the result is given its source face's attributes (all but
//! temporary ones), as a kernel edit hands an entity's attributes to what it makes of it:
//! an application's provenance (SolidCraft's history tags) rides from each picked face to its
//! offset. Pieces of one face merge back into one face (`finish_extracted`); pieces of two
//! faces never do, even on one surface (two coplanar faces): the edges between them are kept.
//!
//! Upstream: none (solidcore-native, tangency-labs/solidcraft#32027 on #13827's construction).
//!
//! | Rust                       | Upstream |
//! |----------------------------|----------|
//! | [`construct_offset_sheet`] | none (S1 -> S4 of the one-sided thicken, then [`extract_sheet`]) |
//! | [`construct_offset_sheet_or_closing`] | none (the same, with where the first edge closes, #32962) |
//! | [`extract_sheet`]          | none (the `d` side of `∂M`, its faces checked and given their sources' attributes) |
//!
//! Deviations: not upstream.

use std::collections::{BTreeMap, BTreeSet};

use solidcore_kernel::error::offset::OffsetFailure;
use solidcore_kernel::error::{EntityRef, Failure, Result, SolidError};
use solidcore_kernel::geom::attribute::Behavior;
use solidcore_kernel::geom::vector3d::{Point3, Vec3};
use solidcore_kernel::kernel::Kernel;
use solidcore_kernel::offset::construction::sheets::SheetClass;
use solidcore_kernel::query::api_queries::edge_closest_point;
use solidcore_kernel::surface::surface::p2::SurfaceKind;
use solidcore_kernel::topology::brep::p1 as bp1;
use solidcore_kernel::topology::brep::p5 as bp5;
use solidcore_kernel::topology::edgeuse::p1 as eu1;
use solidcore_kernel::topology::face::p1 as face1;
use solidcore_kernel::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};

use super::arrangement::{build_arrangement, Arrangement, ArrangementOptions};
use super::extract::{
    extract_material_mapped, finish_extracted, set_void_flags, ConstructionOptions, ExtractOptions,
    LostFaces,
};
use super::labels::{label_arrangement, LabelledArrangement};
use super::mitres::front::{Front, NO_MEETING};
use super::mitres::sheets::build_offset_sheets;
use super::mitres::{
    assemble_along_front, assemble_raw_offset_surface, ClosednessDefect, MitreEdgeId,
    MitreVertexId, OffsetSpec, RawOffsetSurface, SheetId, SheetRole, SheetSide, VertexGraphCorner,
    VertexProvenance, OP as MITRES_OP,
};

const OP: &str = "offset::construction::extract_sheet";

/// `reason` as this module's failure, with the reason's own status (an unresolved distance's
/// is `SM_ERR_INVALID_INPUT`, the joined sheet's own reasons' `SM_ERR`).
fn failed(reason: OffsetFailure) -> SolidError {
    Failure::new(OP, reason).into_error()
}

/// The edge of `brep` that three or more of its faces share, if any: which offsets would meet
/// across it is not decided.
///
/// # Errors
///
/// A cancellation (polled per edge); kernel topology errors.
fn non_manifold_edge(k: &Kernel, brep: &Brep) -> Result<Option<EdgeId>> {
    for e in bp1::edges(brep, None)? {
        k.check_cancelled(OP)?;
        if edge::faces(brep, e, None)?.len() > 2 {
            return Ok(Some(e));
        }
    }
    Ok(None)
}

/// Whether `brep` has a lamina edge (on the boundary of one face, two edge uses): an open
/// sheet, which bounds no material. A seam (one face on both sides of it, four uses) is not
/// one.
///
/// # Errors
///
/// A cancellation (polled per edge); kernel topology errors.
fn has_free_edge(k: &Kernel, brep: &Brep) -> Result<bool> {
    for e in bp1::edges(brep, None)? {
        k.check_cancelled(OP)?;
        if eu1::edge_is_lamina(brep, e)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A face of a closed set of `brep`'s faces (a component joined by shared edges with no
/// lamina edge) when another component is open, else `None`: the closed set's offset bounds
/// material and the open sheet's none, which one extraction does not decide for both.
///
/// # Errors
///
/// A cancellation (polled per edge and per face); kernel topology errors.
fn closed_beside_open(k: &Kernel, brep: &Brep) -> Result<Option<FaceId>> {
    fn root(parent: &[usize], mut i: usize) -> usize {
        while let Some(&p) = parent.get(i) {
            if p == i {
                break;
            }
            i = p;
        }
        i
    }
    let faces = bp1::faces(brep, None)?;
    let index: BTreeMap<FaceId, usize> = faces.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let mut open = BTreeSet::new();
    for e in bp1::edges(brep, None)? {
        k.check_cancelled(OP)?;
        let on: Vec<usize> = edge::faces(brep, e, None)?
            .iter()
            .filter_map(|f| index.get(f).copied())
            .collect();
        if eu1::edge_is_lamina(brep, e)? {
            open.extend(on.iter().copied());
        }
        if let Some((&first, rest)) = on.split_first() {
            for &other in rest {
                let (a, b) = (root(&parent, first), root(&parent, other));
                if let Some(slot) = parent.get_mut(a) {
                    *slot = b;
                }
            }
        }
    }
    let mut open_roots = BTreeSet::new();
    for &i in &open {
        k.check_cancelled(OP)?;
        open_roots.insert(root(&parent, i));
    }
    if open_roots.is_empty() {
        return Ok(None);
    }
    for (i, f) in faces.iter().enumerate() {
        k.check_cancelled(OP)?;
        if !open_roots.contains(&root(&parent, i)) {
            return Ok(Some(*f));
        }
    }
    Ok(None)
}

/// The faces of the sheet (or closed set of faces) `source` offset by `distance` along their
/// normals as one sheet: the module's model, S1 to S4 of the one-sided thicken
/// `Thicken { d1: 0, d2: distance }`, then [`extract_sheet`].
///
/// The caller gives faces that face one way across their shared edges (a thicken's own
/// precondition).
///
/// # Errors
///
/// [`OffsetFailure::DistanceUnresolved`] for a `distance` that is not finite or shorter than
/// the model tolerance (the two sides of the thicken would not part; the tolerance itself is
/// resolved, as the offset executive and ops' remedy take it);
/// [`OffsetFailure::SheetNonManifold`] for an edge three or more faces share;
/// [`OffsetFailure::SheetClosedBesideOpen`] for a closed set of the faces beside an open sheet;
/// [`OffsetFailure::SheetNotJoined`] where S2 cannot close the boundary the offset is cut from,
/// or a later step fails as the kernel's fault (what was found and where named; the caller
/// moves the faces apart instead, saying so);
/// [`OffsetFailure::SheetFaceVanishes`] or [`OffsetFailure::SheetOffsetEmpty`] as
/// [`extract_sheet`] (an empty material is the latter); the construction's refusals
/// (`Folds`, `Collapses`, `NotCertified`, ...) and kernel errors.
pub fn construct_offset_sheet(
    k: &mut Kernel,
    source: &mut Brep,
    distance: f64,
    options: &ConstructionOptions,
) -> Result<Brep> {
    construct_offset_sheet_or_closing(k, source, distance, options, &mut None)
}

/// [`construct_offset_sheet`], which where it refuses because an edge of a face closes on the
/// way to `distance` (a face vanishing, an edge turning over) puts in `closes` the distance,
/// signed as `distance`, at which the first edge does (tangency-labs/solidcraft#32962). It is
/// read from what was built, and left `None` where that does not give it exactly: it does where
/// the faces round that edge are planes, or cylinders whose axis the distance reaches.
///
/// # Errors
///
/// Those of [`construct_offset_sheet`].
pub fn construct_offset_sheet_or_closing(
    k: &mut Kernel,
    source: &mut Brep,
    distance: f64,
    options: &ConstructionOptions,
    closes: &mut Option<f64>,
) -> Result<Brep> {
    k.check_cancelled(OP)?;
    let resolution = source.tolerance();
    if !(distance.is_finite() && distance.abs() >= resolution) {
        return Err(failed(OffsetFailure::DistanceUnresolved {
            distance: distance.abs(),
            resolution,
        }));
    }
    if let Some(edge) = non_manifold_edge(k, source)? {
        return Err(failed(OffsetFailure::SheetNonManifold { edge }));
    }
    if let Some(face) = closed_beside_open(k, source)? {
        return Err(failed(OffsetFailure::SheetClosedBesideOpen { face }));
    }
    let spec = OffsetSpec::Thicken {
        d1: 0.0,
        d2: distance,
    };
    let built = thicken_and_extract(k, source, &spec, distance, options, closes);
    built.map_err(|e| {
        if matches!(
            e.offset_failure(),
            Some(OffsetFailure::ShellLeavesNoCavity { .. })
        ) {
            // The sheet's own reason and status (offset routines read no status), the
            // labelling's refusal kept as its cause.
            Failure::new(OP, OffsetFailure::SheetOffsetEmpty { distance })
                .caused_by(e)
                .into_error()
        } else {
            e
        }
    })
}

/// S1 to S4 of `spec` on `source`, then [`extract_sheet`] at `distance`. Where S2 cannot
/// close `Σ` (its closedness report has a defect, or a step of its own fails as the kernel's
/// fault), or S3, S4 or the extraction fail as the kernel's fault ([`not_joined`]),
/// [`OffsetFailure::SheetNotJoined`] says what was found and where: the faces are not joined,
/// and a caller moves them apart instead (#32027's fallback), never without saying so. A face
/// S3 cannot cut is answered first: turned inside out or trimmed away whole, refused by name;
/// an edge of it turned over, not joined there ([`turned_over`]).
fn thicken_and_extract(
    k: &mut Kernel,
    source: &mut Brep,
    spec: &OffsetSpec,
    distance: f64,
    options: &ConstructionOptions,
    closes: &mut Option<f64>,
) -> Result<Brep> {
    // S2's refusals of the input (a face that folds, a face not certified, ...) and a
    // cancellation stay as they are; any other failure of S2 is its own limit, which the
    // faces are moved apart for, said (the location best-effort: it only names the place)
    let (raw, lost_at_rim) = match options.lost_faces {
        LostFaces::Refuse => {
            let raw = assemble_raw_offset_surface(k, source, spec, &options.mitre)
                .map_err(|e| not_joined(S2_BUILD, Some(&*source), e))?;
            refuse_lost_faces(k, source, &raw, distance, closes)?;
            (raw, None)
        }
        LostFaces::Drop => {
            let (raw, front) = follow_closings(k, source, spec, distance, options)?;
            // a face past its axis whose edges are not followed (closed on itself): what its
            // neighbours do past it is not worked out
            for s in &raw.sheets {
                if let Some((face, true)) = d_side_source(&raw, s.id, distance) {
                    if !front.rim().contains(&face) {
                        return Err(failed(OffsetFailure::SheetFaceVanishes { face, distance }));
                    }
                }
            }
            (raw, Some(front.rim().clone()))
        }
    };
    // A lamina corner the convention could not solve is built by the vertex graph, the path
    // before it, whose free segment the convention exists to correct: not joined there, said
    // with the convention's cause, rather than a joined sheet whose corner went unchecked.
    if let Some(corner) = raw.vertex_graph_corners.first() {
        return Err(corner_not_joined(corner));
    }
    let report = raw
        .verify_closed(k)
        .map_err(|e| not_joined(S2_CHECK, None, e))?;
    if let Some(defect) = report.defects.first() {
        let (face, edge) = defect_place(source, &raw, defect).unwrap_or((None, None));
        return Err(failed(gap_not_joined(&raw, defect, face, edge)));
    }
    // S3 and S4 are the construction's own steps too: what they cannot do is its limit, said
    // as not joined, never as a bare kernel error; the extraction's refusals stay as they are.
    // (Their entities are the arrangement's, not the input's: no place is named.)
    let arrangement_options = ArrangementOptions {
        signed_loops: lost_at_rim.as_ref().is_some_and(|rim| !rim.is_empty()),
        ..options.arrangement
    };
    let arrangement = build_arrangement(k, None, &raw, &arrangement_options)
        .map_err(|e| not_joined(S3, None, e))?;
    let labelled = label_arrangement(k, &arrangement, Some(&raw), spec)
        .map_err(|e| not_joined(S4, None, e))?;
    extract_sheet(
        k,
        source,
        &raw,
        &arrangement,
        &labelled,
        distance,
        lost_at_rim.as_ref(),
        &options.extract,
    )
    .map_err(|e| not_joined(EXTRACTION, None, e))
}

/// The refusal of a face of `source` that `raw` leaves nothing of or an edge of which turns over
/// ([`LostFaces::Refuse`]), with where the first edge closes in `closes`; `Ok` where there is
/// none.
///
/// # Errors
///
/// [`OffsetFailure::SheetFaceVanishes`] and [`OffsetFailure::SheetNotJoined`] (above); a
/// cancellation and kernel topology errors.
fn refuse_lost_faces(
    k: &Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    distance: f64,
    closes: &mut Option<f64>,
) -> Result<()> {
    // A face whose `d`-side sheet S1 found turned inside out (past its centre of curvature)
    // keeps no piece: (ii) refuses every piece of that sheet, and (i) the face without one.
    // So it is refused here, as `extract_sheet` would refuse it, before S3 cuts the sheet up.
    if let Some(face) = turned_face(k, source, raw, distance)? {
        *closes = known_closing(k, source, raw, distance)?;
        return Err(failed(OffsetFailure::SheetFaceVanishes { face, distance }));
    }
    // Where its neighbours' mitres meet past an edge of a face, its loop runs back over
    // itself there, which S3 cannot cut: the face trimmed away whole is refused naming it, as
    // (i) refuses it; an edge turned over in a face that keeps some of itself is not joined.
    let over =
        turned_over(k, source, raw, distance).map_err(|e| not_joined(S2_BUILD, Some(source), e))?;
    let refusal = match over {
        None => return Ok(()),
        Some(TurnedOver::Face(face)) => OffsetFailure::SheetFaceVanishes { face, distance },
        Some(TurnedOver::Edge { face, edge }) => OffsetFailure::SheetNotJoined {
            defect: EDGE_TURNS_OVER,
            stage: S2_BUILD,
            cause: None,
            face: Some(face),
            edge,
            unextended: None,
        },
    };
    *closes = known_closing(k, source, raw, distance)?;
    Err(failed(refusal))
}

/// [`first_closing`] for a refusal, which it does not replace: where it cannot be read there is
/// no number, and only work given up is an error.
///
/// # Errors
///
/// A cancellation, and what [`SolidError::is_unported_or_cancelled`] names with it.
fn known_closing(
    k: &Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    distance: f64,
) -> Result<Option<f64>> {
    match first_closing(k, source, raw, distance) {
        Err(e) if !e.is_unported_or_cancelled() => Ok(None),
        read => read,
    }
}

/// `Σ` of the thicken `spec` of `source` with its moved side followed to `distance` over every
/// closing on the way ([`Front`]), and that front: S1 once, S2 at `distance` for the sheet as it
/// is, and S2 again with the closings taken in. The closings between those two are read without
/// S2 as long as the corners they make lie between planes ([`Front::carried`]); another kind of
/// corner is solved by S2 before the next closing is read.
///
/// # Errors
///
/// [`OffsetFailure::SheetNotJoined`] with [`NO_MEETING`] where the faces round a closed one do
/// not meet, S2 cannot build them meeting, or the closings are more than [`Front::rounds`];
/// [`OffsetFailure::SheetOffsetEmpty`] where every face closed; the refusals of S1 and S2 for the
/// sheet as it is; a cancellation.
fn follow_closings(
    k: &Kernel,
    source: &mut Brep,
    spec: &OffsetSpec,
    distance: f64,
    options: &ConstructionOptions,
) -> Result<(RawOffsetSurface, Front)> {
    let plan = build_offset_sheets(k, source, spec, &options.mitre)
        .map_err(|e| not_joined(S2_BUILD, Some(&*source), e))?;
    let mut front = Front::of(k, source, moved_side(distance), &plan)?;
    let far = distance.abs();
    let mut closings = 0..front.rounds();
    let mut as_it_is = true;
    loop {
        k.check_cancelled(OP)?;
        let built_at = front.now();
        let built =
            assemble_along_front(k, source, spec, &options.mitre, plan.clone(), Some(&front));
        let (raw, mut images) = built.map_err(|e| {
            if as_it_is {
                not_joined(S2_BUILD, Some(&*source), e)
            } else {
                no_meeting(NO_MEETING, Some(e))
            }
        })?;
        as_it_is = false;
        // whether the front has other edges than `raw`
        let mut changed = false;
        loop {
            k.check_cancelled(OP)?;
            if !front.fresh_edges_run_on(&images, far) {
                return Err(no_meeting(NO_MEETING, None));
            }
            let Some(closing) = front.first_closing(&images, far) else {
                break;
            };
            if closings.next().is_none() {
                return Err(no_meeting(NO_MEETING, None));
            }
            // (faces lost at the rim leave every edge where it was)
            if front
                .close(k, &closing, &images, far)?
                .map_err(|why| no_meeting(why, None))?
            {
                changed = true;
                if front.is_gone() {
                    return Err(failed(OffsetFailure::SheetOffsetEmpty { distance }));
                }
                match front.carried(&images, built_at, far) {
                    Some(carried) => images = carried,
                    None => break,
                }
            }
        }
        if !changed {
            return Ok((raw, front));
        }
    }
}

/// `why` as [`OffsetFailure::SheetNotJoined`] of the raw offset surface, with the failure it came
/// from; work given up stays as it is.
fn no_meeting(why: &'static str, cause: Option<SolidError>) -> SolidError {
    let failure = |kind| {
        Failure::new(
            OP,
            OffsetFailure::SheetNotJoined {
                defect: why,
                stage: S2_BUILD,
                cause: kind,
                face: None,
                edge: None,
                unextended: None,
            },
        )
    };
    match cause {
        None => failure(None).into_error(),
        Some(e) if e.is_unported_or_cancelled() => e,
        Some(e) => failure(Some(e.kind())).caused_by(e).into_error(),
    }
}

/// The side of the thicken from `0` to `distance` that lies at `distance`: its `max` side for
/// `distance > 0`, its `min` side for `distance < 0`.
const fn moved_side(distance: f64) -> SheetSide {
    if distance > 0.0 {
        SheetSide::Forward
    } else {
        SheetSide::Reversed
    }
}

/// The least distance short of `distance`, signed as it, at which an edge of a `d`-side sheet of
/// `raw` closes, taking each edge between two input vertices as shrinking in proportion to the
/// distance: its image at `distance` is `r` times its input edge (along it, so negative once
/// turned over), and it closes at `distance / (1 - r)`.
///
/// `None` where no edge closes, or where the corners of one that does do not surely move so (it
/// could be the first, whatever is read): they do where all the faces that meet there are planes,
/// or cylinders whose axis is reached where that edge closes.
///
/// # Errors
///
/// A cancellation (polled per sheet); kernel topology errors.
fn first_closing(
    k: &Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    distance: f64,
) -> Result<Option<f64>> {
    let mut first: Option<f64> = None;
    for sheet in &raw.sheets {
        k.check_cancelled(OP)?;
        if d_side_source(raw, sheet.id, distance).is_none() {
            continue;
        }
        for oe in sheet.loops.iter().flat_map(|l| &l.edges) {
            let Some(e) = raw.edges.get(oe.edge.0) else {
                continue;
            };
            let (Some((va, pa)), Some((vb, pb))) =
                (input_vertex(raw, e.start), input_vertex(raw, e.end))
            else {
                continue;
            };
            if va == vb {
                continue;
            }
            let along = source.vertex(vb)?.point - source.vertex(va)?.point;
            if along.length() <= raw.tolerance.max(e.tolerance) {
                continue;
            }
            let left = (pb - pa).dot(along) / along.length_squared();
            if left >= 0.0 {
                continue;
            }
            let closes = distance.abs() / (1.0 - left);
            if !(closes_exactly(source, va, closes)? && closes_exactly(source, vb, closes)?) {
                return Ok(None);
            }
            first = Some(first.map_or(closes, |least| least.min(closes)));
        }
    }
    Ok(first.map(|closes| closes.copysign(distance)))
}

/// Whether the corner of `source` at `v` moves in proportion to the distance up to `closes`: all
/// its faces are planes, or cylinders of that radius.
///
/// # Errors
///
/// Kernel topology errors.
fn closes_exactly(source: &Brep, v: VertexId, closes: f64) -> Result<bool> {
    for f in vertex::faces(source, v)? {
        let Some(surface) = source.face(f)?.surface.as_ref() else {
            return Ok(false);
        };
        let proportional = match surface.kind() {
            SurfaceKind::Plane(_) => true,
            SurfaceKind::Cone(cone) => [cone.bot_radius(), cone.top_radius()]
                .iter()
                .all(|r| (r.abs() - closes).abs() <= 1e-6 * closes),
            _ => false,
        };
        if !proportional {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The input vertex the mitre vertex `v` of `raw` is the image of, with where that image lies;
/// `None` for one that is no input vertex's.
fn input_vertex(raw: &RawOffsetSurface, v: MitreVertexId) -> Option<(VertexId, Point3)> {
    match raw.vertices.get(v.0).map(|m| (m.provenance, m.point)) {
        Some((VertexProvenance::InputVertex(of) | VertexProvenance::StepCorner(of), at)) => {
            Some((of, at))
        }
        _ => None,
    }
}

/// The first face of `source`, in its face order, whose `d`-side sheet in `raw` S1 found
/// turned inside out: one pass over the sheets (polling cancellation per sheet) collects their
/// source faces, then the face order picks the one named.
///
/// # Errors
///
/// A cancellation.
fn turned_face(
    k: &Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    distance: f64,
) -> Result<Option<FaceId>> {
    let mut turned = BTreeSet::new();
    for s in &raw.sheets {
        k.check_cancelled(OP)?;
        if let Some((of, true)) = d_side_source(raw, s.id, distance) {
            turned.insert(of);
        }
    }
    if turned.is_empty() {
        return Ok(None);
    }
    Ok(bp1::faces(source, None)?
        .into_iter()
        .find(|f| turned.contains(f)))
}

/// A gap S2's closedness check found in `raw`, at `face` and `edge` of the input, as
/// [`OffsetFailure::SheetNotJoined`]: the gap stays what was found (its kind), and where a
/// thicken's unmoved sheet at it kept its face's own domain because its extension failed, that
/// failure (its kind and operation) is said beside it, as context: the check does not prove it
/// caused the gap (an edge it cannot prove may be off another sheet at it, and an endpoint
/// mismatch tests no surface).
fn gap_not_joined(
    raw: &RawOffsetSurface,
    defect: &ClosednessDefect,
    face: Option<FaceId>,
    edge: Option<EdgeId>,
) -> OffsetFailure {
    let unextended = defect_sheets(raw, defect).iter().find_map(|sid| {
        let Some(SheetRole::OffsetFace {
            source: of, side, ..
        }) = raw.sheets.get(sid.0).map(|s| &s.role)
        else {
            return None;
        };
        raw.unextended
            .iter()
            .find(|(f, s, _, _)| f == of && s == side)
            .map(|&(_, _, kind, operation)| (kind, operation))
    });
    OffsetFailure::SheetNotJoined {
        defect: defect_kind(defect),
        stage: S2_CHECK,
        cause: None,
        face,
        edge,
        unextended,
    }
}

/// The steps of the construction, as [`OffsetFailure::SheetNotJoined`] names them.
const S2_BUILD: &str = "the raw offset surface (S2)";
const S2_CHECK: &str = "the closedness check (S2)";
const S3: &str = "the arrangement (S3)";
const S4: &str = "the winding labels (S4)";
const EXTRACTION: &str = "the extraction";

/// What [`OffsetFailure::SheetNotJoined`] says of a lamina corner the convention could not
/// solve ([`super::mitres::VertexGraphCorner`]).
const LAMINA_CORNER_UNSOLVED: &str = "a free corner the lamina convention could not solve";

/// A lamina corner the convention could not solve ([`VertexGraphCorner`]) as
/// [`OffsetFailure::SheetNotJoined`]: the convention's cause is kept as its cause (S2's own
/// failure, so its class is the cause's: a missing part of the corner stays a defect), and the
/// face it names (a rail missing that face's offset, or the first face where no mitre branch
/// holds both crossings) is the face beside the corner.
fn corner_not_joined(corner: &VertexGraphCorner) -> SolidError {
    let face = match corner.cause.entity() {
        Some(EntityRef::Face(f)) => Some(f),
        _ => None,
    };
    Failure::new(
        OP,
        OffsetFailure::SheetNotJoined {
            defect: LAMINA_CORNER_UNSOLVED,
            stage: S2_BUILD,
            cause: Some(corner.cause.kind()),
            face,
            edge: None,
            unextended: None,
        },
    )
    .caused_by(Failure::new(MITRES_OP, corner.cause).into_error())
    .into_error()
}

/// What [`OffsetFailure::SheetNotJoined`] says of an edge of a face whose neighbours' mitres
/// meet past it, the face keeping some of itself ([`turned_over`]).
const EDGE_TURNS_OVER: &str = "an edge's offset turns over: its neighbours' mitres meet past it";

/// A failure `e` of the step `stage` of the joined construction as
/// [`OffsetFailure::SheetNotJoined`]: the step, the kind of `e`, what it found (a defect's own
/// words, else the operation `e` came from) and, given the `source` its entities name (S2's),
/// where, best-effort. `e` is kept as its cause, so its class is `e`'s (a defect stays one);
/// its status is the reason's own (offset routines read no status, RFC 0024). Work given up (a cancellation, a spent work budget, an unported call:
/// [`SolidError::is_unported_or_cancelled`]) stays as it is, as every fallback leaves it. So
/// does a refusal of the input: from S2 (`source` given) any offset failure that is not a
/// defect (a face that folds, ...); after it, whose entities are the arrangement's, only the
/// extraction's own answers (a face vanishing, a gap, nothing left).
fn not_joined(stage: &'static str, source: Option<&Brep>, e: SolidError) -> SolidError {
    let refusal = e.offset_failure().is_some_and(|o| match source {
        Some(_) => !o.is_defect(),
        None => matches!(
            o,
            OffsetFailure::SheetFaceVanishes { .. }
                | OffsetFailure::SheetNotJoined { .. }
                | OffsetFailure::SheetOffsetEmpty { .. }
                | OffsetFailure::ShellLeavesNoCavity { .. }
        ),
    });
    if e.is_unported_or_cancelled() || refusal {
        return e;
    }
    let (face, edge) = match (source, e.entity()) {
        (Some(_), Some(EntityRef::Face(f))) => (Some(f), None),
        (Some(source), Some(EntityRef::Edge(x))) => (
            edge::faces(source, x, None)
                .ok()
                .and_then(|on| on.first().copied()),
            Some(x),
        ),
        _ => (None, None),
    };
    let defect = match e.offset_failure() {
        Some(OffsetFailure::Defect { why }) => *why,
        _ => e.operation(),
    };
    Failure::new(
        OP,
        OffsetFailure::SheetNotJoined {
            defect,
            stage,
            cause: Some(e.kind()),
            face,
            edge,
            unextended: None,
        },
    )
    .caused_by(e)
    .into_error()
}

/// What [`turned_over`] finds in a face's `d`-side sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TurnedOver {
    /// The face trimmed away whole: its sheet's outer loop, through the images of its input
    /// vertices, encloses its input loop's area the other way round.
    Face(FaceId),
    /// An edge of the face turned over, the face keeping some of itself (or its loop not
    /// decided by its vertices: a curved face, a seam): the input edge where it lies.
    Edge { face: FaceId, edge: Option<EdgeId> },
}

/// The first face of `source` whose `d`-side offset sheet (the thicken from `0` to
/// `distance`) has an edge turned over: an edge between the images of two input vertices
/// whose chord runs against the chord between those vertices. Its neighbours' mitres have met
/// past that edge (an inward offset past a narrow face: the L's short leg moved in past
/// `a tan(θ/2)`). Edges whose ends come from one input vertex (a mitre's rulings, a closed
/// edge's seam), or from input vertices within the tolerance of each other, say nothing and
/// are skipped. The face is trimmed away whole ([`TurnedOver::Face`]) when its sheet's outer
/// loop, taken through its vertices, encloses the area of its input loop through theirs the
/// other way round, or runs back along every edge of it (the loop reflected through its
/// middle: a cube's face moved in past its half-width, whose loop encloses its area the same
/// way round); otherwise the turned edge is named ([`TurnedOver::Edge`]).
///
/// # Errors
///
/// A cancellation (polled per sheet); kernel topology errors (an input vertex not in
/// `source`).
fn turned_over(
    k: &Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    distance: f64,
) -> Result<Option<TurnedOver>> {
    let input_vertex = |v: MitreVertexId| input_vertex(raw, v);
    // a face trimmed away whole is named before an edge turned over in a face that keeps
    // some of itself (a ridge between two faces that both stay), whichever sheet comes first
    let mut edge_turned = None;
    for sheet in &raw.sheets {
        k.check_cancelled(OP)?;
        let Some((face, _)) = d_side_source(raw, sheet.id, distance) else {
            continue;
        };
        let mut turned = None;
        for oe in sheet.loops.iter().flat_map(|l| &l.edges) {
            let Some(e) = raw.edges.get(oe.edge.0) else {
                continue;
            };
            let (Some((va, pa)), Some((vb, pb))) = (input_vertex(e.start), input_vertex(e.end))
            else {
                continue;
            };
            if va == vb {
                continue;
            }
            let chord = pb - pa;
            let along = source.vertex(vb)?.point - source.vertex(va)?.point;
            let tol = raw.tolerance.max(e.tolerance);
            if chord.length() > tol && along.length() > tol && chord.dot(along) < 0.0 {
                turned = Some((va, vb));
                break;
            }
        }
        let Some((va, vb)) = turned else {
            continue;
        };
        // the outer loop through its vertices' images, and through their input vertices, with
        // its edges between two input vertices apart, and how many of those run back
        let mut images = Vec::new();
        let mut inputs = Vec::new();
        let mut decided = true;
        let (mut chords, mut back) = (0_usize, 0_usize);
        for oe in sheet
            .loops
            .iter()
            .filter(|l| l.is_outer)
            .flat_map(|l| &l.edges)
        {
            let Some(e) = raw.edges.get(oe.edge.0) else {
                decided = false;
                break;
            };
            let (start, end) = e.ends(oe.direction);
            let Some((of, at)) = input_vertex(start) else {
                decided = false;
                break;
            };
            images.push(at);
            let was_at = source.vertex(of)?.point;
            inputs.push(was_at);
            if let Some((to, to_at)) = input_vertex(end) {
                let chord = to_at - at;
                let along = source.vertex(to)?.point - was_at;
                let tol = raw.tolerance.max(e.tolerance);
                if to != of && chord.length() > tol && along.length() > tol {
                    chords += 1;
                    if chord.dot(along) < 0.0 {
                        back += 1;
                    }
                }
            }
        }
        let (now, was) = (vector_area(&images), vector_area(&inputs));
        let tol = raw.tolerance;
        let reflected = chords >= 2 && back == chords;
        if decided && was.length() > tol * tol && (now.dot(was) <= 0.0 || reflected) {
            return Ok(Some(TurnedOver::Face(face)));
        }
        if edge_turned.is_none() {
            edge_turned = Some((face, va, vb));
        }
    }
    match edge_turned {
        Some((face, va, vb)) => Ok(Some(TurnedOver::Edge {
            face,
            edge: input_edge(source, face, va, vb)?,
        })),
        None => Ok(None),
    }
}

/// Twice the vector area of the closed polygon `points` (Newell's sum of `p_i × p_(i+1)`):
/// along the normal it turns about, as long as twice the area it encloses. Taken about the
/// first point, so the products stay the polygon's size wherever it lies (the area is the
/// same about any point).
fn vector_area(points: &[Point3]) -> Vec3 {
    let Some(&o) = points.first() else {
        return Vec3::ZERO;
    };
    let mut sum = Vec3::ZERO;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        sum += (*a - o).cross(*b - o);
    }
    sum
}

/// The edge of `face` in `source` between the input vertices `a` and `b`, if it has one.
///
/// # Errors
///
/// Kernel topology errors.
fn input_edge(source: &Brep, face: FaceId, a: VertexId, b: VertexId) -> Result<Option<EdgeId>> {
    for e in bp1::edges(source, None)? {
        let ends = edge::vertices(source, e, None)?;
        let joins = ends.contains(&Some(a)) && ends.contains(&Some(b));
        if joins && edge::faces(source, e, None)?.contains(&face) {
            return Ok(Some(e));
        }
    }
    Ok(None)
}

/// The kind of an S2 closedness defect, as the joined offset names it
/// ([`OffsetFailure::SheetNotJoined`]).
const fn defect_kind(defect: &ClosednessDefect) -> &'static str {
    match defect {
        ClosednessDefect::EmptySheet { .. } => "EmptySheet",
        ClosednessDefect::EmptyLoop { .. } => "EmptyLoop",
        ClosednessDefect::DanglingEdgeRef { .. } => "DanglingEdgeRef",
        ClosednessDefect::DanglingVertexRef { .. } => "DanglingVertexRef",
        ClosednessDefect::BrokenLoopChain { .. } => "BrokenLoopChain",
        ClosednessDefect::UnbalancedEdgeUse { .. } => "UnbalancedEdgeUse",
        ClosednessDefect::EndpointMismatch { .. } => "EndpointMismatch",
        ClosednessDefect::CurveOffSheet { .. } => "CurveOffSheet",
    }
}

/// The sheets of `raw` an S2 closedness defect touches: its own sheet, the sheets of a curve
/// off them, or the sheets whose loops use the edge it names.
fn defect_sheets(raw: &RawOffsetSurface, defect: &ClosednessDefect) -> Vec<SheetId> {
    let on_edge = |id: MitreEdgeId| -> Vec<SheetId> {
        raw.sheets
            .iter()
            .filter(|s| {
                s.loops
                    .iter()
                    .flat_map(|l| &l.edges)
                    .any(|oe| oe.edge == id)
            })
            .map(|s| s.id)
            .collect()
    };
    match defect {
        ClosednessDefect::EmptySheet { sheet }
        | ClosednessDefect::EmptyLoop { sheet, .. }
        | ClosednessDefect::DanglingEdgeRef { sheet, .. }
        | ClosednessDefect::BrokenLoopChain { sheet, .. } => vec![*sheet],
        ClosednessDefect::CurveOffSheet { sheets, .. } => sheets.clone(),
        ClosednessDefect::DanglingVertexRef { edge, .. }
        | ClosednessDefect::UnbalancedEdgeUse { edge, .. }
        | ClosednessDefect::EndpointMismatch { edge, .. } => on_edge(*edge),
    }
}

/// Where in `source` an S2 closedness defect of `raw` lies: a face beside it (an offset
/// sheet's source, else a face of a step wall's edge) and the input edge at it (a step wall's
/// edge, else the edge two offset sheets' source faces share), each where the sheets the
/// defect touches name one.
///
/// # Errors
///
/// Kernel topology errors.
fn defect_place(
    source: &Brep,
    raw: &RawOffsetSurface,
    defect: &ClosednessDefect,
) -> Result<(Option<FaceId>, Option<EdgeId>)> {
    let sheets = defect_sheets(raw, defect);
    let mut faces: Vec<FaceId> = Vec::new();
    let mut edge = None;
    for sid in &sheets {
        match raw.sheets.get(sid.0).map(|s| &s.role) {
            Some(SheetRole::OffsetFace { source: f, .. }) if !faces.contains(f) => faces.push(*f),
            Some(SheetRole::StepWall { edge: e, .. }) => edge = edge.or(Some(*e)),
            _ => {}
        }
    }
    if edge.is_none() {
        if let [a, b, ..] = faces.as_slice() {
            for e in bp1::edges(source, None)? {
                let on = edge::faces(source, e, None)?;
                if on.contains(a) && on.contains(b) {
                    edge = Some(e);
                    break;
                }
            }
        }
    }
    // the face named is one of the edge's, where the edge is named
    let face = match edge {
        Some(e) => {
            let on = edge::faces(source, e, None)?;
            on.iter()
                .find(|f| faces.contains(f))
                .or_else(|| on.first())
                .copied()
        }
        None => faces.first().copied(),
    };
    Ok((face, edge))
}

/// The source face of `sheet` when it is an offset sheet on the `d` side of the thicken from
/// `0` to `distance` (its `max` side, `Forward`, for `distance > 0`; its `min` side for
/// `distance < 0`), with whether S1 found it turned inside out ([`SheetClass::Inverted`]: past
/// the face's centre of curvature); else `None` (the `0` side, a step wall, a corner step).
fn d_side_source(raw: &RawOffsetSurface, sheet: SheetId, distance: f64) -> Option<(FaceId, bool)> {
    match raw.sheets.get(sheet.0)?.role {
        SheetRole::OffsetFace {
            source,
            class,
            side,
            ..
        } if side == moved_side(distance) => Some((source, class == SheetClass::Inverted)),
        _ => None,
    }
}

/// A kept `d`-side piece: its source face, and whether its surface's natural normal runs
/// along the source face's side (`Σ`'s offset sheet at `d` faces along it for `d > 0`, against
/// it for `d < 0`; the piece's sign against its sheet says the rest).
#[derive(Clone, Copy, Debug)]
struct KeptPiece {
    source: FaceId,
    along_source: bool,
}

/// The kept `d`-side pieces: each piece of `∂M` from an offset sheet at `distance` whose
/// outward side agrees with its sheet's (by the arrangement face), with the pieces that
/// disagree (turned inside out) by the arrangement face, each with its source face. A piece of a
/// face in `lost_at_rim` is one of those, whichever way it faces.
///
/// # Errors
///
/// A cancellation (polled per piece); [`OffsetFailure::Defect`] for a labelled piece the
/// arrangement does not hold.
fn d_side_pieces(
    k: &Kernel,
    raw: &RawOffsetSurface,
    arrangement: &Arrangement,
    labelled: &LabelledArrangement,
    distance: f64,
    lost_at_rim: Option<&BTreeSet<FaceId>>,
) -> Result<(BTreeMap<FaceId, KeptPiece>, BTreeMap<FaceId, FaceId>)> {
    let mut kept = BTreeMap::new();
    let mut inverted = BTreeMap::new();
    for (pid, flip_normal) in labelled.material_boundary_pieces() {
        k.check_cancelled(OP)?;
        let piece = arrangement.pieces.get(pid.0).ok_or_else(|| {
            failed(OffsetFailure::Defect {
                why: "labelled piece id out of bounds for arrangement",
            })
        })?;
        // `∂M`'s outward side against the piece's natural normal, as `sources_sigma` signs are
        // (against the sheet's side in `Σ`, which for an inverted sheet already faces against
        // its source: a piece of one bounds the material the wrong way round however it signs)
        let outward: i8 = if flip_normal { -1 } else { 1 };
        let mut source = None;
        let mut agrees = None;
        for &(sid, sign) in &piece.sources_sigma {
            // the part of a hole past its sheet's outer loop (a hole beside a mitre that trims
            // the face short of it) is no part of the sheet: the face is trimmed away there.
            // Where faces closed at the rim, a loop that crosses itself has such a part too, and
            // it is the face turned over (`ArrangementOptions::signed_loops`): taken away, and
            // (iii) looks at what is beside it. The two are not told apart there.
            let turned_part = match piece.sheet_winding(sid) {
                1 => false,
                -1 if lost_at_rim.is_some_and(|faces| !faces.is_empty()) => true,
                _ => continue,
            };
            if let Some((f, turned)) = d_side_source(raw, sid, distance) {
                source = Some(f);
                let lost = lost_at_rim.is_some_and(|faces| faces.contains(&f));
                if sign == outward && !turned && !lost && !turned_part {
                    agrees = Some(sign);
                    break;
                }
            }
        }
        match (source, agrees) {
            (Some(f), Some(sign)) => {
                kept.insert(
                    piece.face,
                    KeptPiece {
                        source: f,
                        along_source: (sign > 0) == (distance > 0.0),
                    },
                );
            }
            (Some(f), None) => {
                inverted.insert(piece.face, f);
            }
            (None, _) => {}
        }
    }
    Ok((kept, inverted))
}

/// (iii) of the module docs: where a kept piece and one that was taken away (`inverted`, not of a
/// face in `lost_at_rim`) meet, the source face of the kept one.
///
/// # Errors
///
/// A cancellation (polled per edge); kernel topology errors.
fn gap_beside_a_kept_piece(
    k: &Kernel,
    arrangement: &Arrangement,
    kept: &BTreeMap<FaceId, KeptPiece>,
    inverted: &BTreeMap<FaceId, FaceId>,
    lost_at_rim: &BTreeSet<FaceId>,
) -> Result<Option<FaceId>> {
    if inverted.values().all(|f| lost_at_rim.contains(f)) {
        return Ok(None);
    }
    for e in bp1::edges(&arrangement.complex, None)? {
        k.check_cancelled(OP)?;
        let on = edge::faces(&arrangement.complex, e, None)?;
        let taken = on
            .iter()
            .filter_map(|f| inverted.get(f))
            .any(|f| !lost_at_rim.contains(f));
        let mut left = on.iter().filter_map(|f| kept.get(f));
        // one kept piece alone there ends in the gap; two run on into each other
        if let (true, Some(piece), None) = (taken, left.next(), left.next()) {
            return Ok(Some(piece.source));
        }
    }
    Ok(None)
}

/// What [`OffsetFailure::SheetNotJoined`] says of (iii) failing.
const GAP: &str = "a face ends in a gap where one beside it is lost";

/// The `d` side of the thicken's material boundary as the offset sheet (module docs):
///
/// 1. the `d`-side pieces of `∂M` are found, each with its source face, and checked under
///    [`LostFaces::Refuse`] (`lost_at_rim` is `None`): every face of `source` keeps a piece (i)
///    and every kept piece faces as its sheet does (ii); under [`LostFaces::Drop`]
///    (`lost_at_rim` holds the faces that closed at the sheet's rim) a face without one is left
///    out, and no kept piece ends in a gap (iii);
/// 2. `∂M` is extracted (`extract_material_mapped`, `set_void_flags`) and every face but the
///    kept pieces removed;
/// 3. an open result (an edge on one face) bounds no material: its one region is void, and
///    each face whose surface's normal runs against its source face's side is turned over, so
///    every face faces as its source does; a closed set's offset shell has its void flags set
///    again (`set_void_flags`) and faces out of the material it bounds, its source's side;
/// 4. each face is given its source face's attributes, then `finish_extracted` merges the
///    pieces of one face (never across an edge between two sources' pieces), puts planar faces
///    on planes and makes analytic edges exact.
///
/// # Errors
///
/// [`OffsetFailure::SheetOffsetEmpty`] when no piece is kept;
/// under [`LostFaces::Refuse`], [`OffsetFailure::SheetFaceVanishes`] naming the first face (in
/// `source`'s face order) that keeps no piece or has a piece turned inside out; under
/// [`LostFaces::Drop`], [`OffsetFailure::SheetNotJoined`] where (iii) fails;
/// [`OffsetFailure::Defect`] for an
/// arrangement whose pieces or faces do not match; kernel errors.
#[allow(clippy::too_many_arguments)]
pub fn extract_sheet(
    k: &mut Kernel,
    source: &Brep,
    raw: &RawOffsetSurface,
    arrangement: &Arrangement,
    labelled: &LabelledArrangement,
    distance: f64,
    lost_at_rim: Option<&BTreeSet<FaceId>>,
    options: &ExtractOptions,
) -> Result<Brep> {
    k.check_cancelled(OP)?;
    let (kept, inverted) = d_side_pieces(k, raw, arrangement, labelled, distance, lost_at_rim)?;
    if kept.is_empty() {
        return Err(failed(OffsetFailure::SheetOffsetEmpty { distance }));
    }
    if let Some(lost_at_rim) = lost_at_rim {
        if let Some(face) = gap_beside_a_kept_piece(k, arrangement, &kept, &inverted, lost_at_rim)?
        {
            return Err(failed(OffsetFailure::SheetNotJoined {
                defect: GAP,
                stage: EXTRACTION,
                cause: None,
                face: Some(face),
                edge: None,
                unextended: None,
            }));
        }
    } else {
        let with_piece: BTreeSet<FaceId> = kept.values().map(|p| p.source).collect();
        let turned: BTreeSet<FaceId> = inverted.values().copied().collect();
        for f in bp1::faces(source, None)? {
            if turned.contains(&f) || !with_piece.contains(&f) {
                return Err(failed(OffsetFailure::SheetFaceVanishes {
                    face: f,
                    distance,
                }));
            }
        }
    }

    let (mut brep, copy_map) = extract_material_mapped(k, arrangement, labelled)?;
    set_void_flags(k, &mut brep)?;
    let mut keep: Vec<(FaceId, KeptPiece)> = Vec::new();
    let mut drop: Vec<FaceId> = Vec::new();
    for f in bp1::faces(&brep, None)? {
        k.check_cancelled(OP)?;
        let source_face = match copy_map.get_at(Some(EntityRef::Face(f)))? {
            Some(EntityRef::Face(orig)) => kept.get(&orig).copied(),
            _ => None,
        };
        match source_face {
            Some(s) => keep.push((f, s)),
            None => drop.push(f),
        }
    }
    if keep.is_empty() {
        return Err(failed(OffsetFailure::Defect {
            why: "the extracted boundary lost every kept offset piece",
        }));
    }

    let prev_edit = brep.editing_enabled();
    brep.set_editing_enabled(true);
    let removed = bp5::remove_faces(k, &mut brep, true, &drop);
    brep.set_editing_enabled(prev_edit);
    removed?;

    // A closed set's offset shell bounds the material between it and the regions' outside; an
    // open sheet's faces have both sides in the one region left (the infinite one, which
    // `remove_faces` keeps as it merges), which bounds nothing.
    if has_free_edge(k, &brep)? {
        for r in bp1::regions(&brep, None)? {
            brep.region_mut(r)?.is_void = 1;
        }
        for &(f, piece) in &keep {
            if !piece.along_source {
                face1::turn_over(k, &mut brep, f)?;
            }
        }
        brep.refresh_cached_topology();
    } else {
        set_void_flags(k, &mut brep)?;
    }

    // Pieces of two faces stay apart where they meet on one surface (two coplanar faces), so
    // each keeps its own source's attributes.
    let source_of: BTreeMap<FaceId, FaceId> = keep.iter().map(|&(f, p)| (f, p.source)).collect();
    let mut keep_edges = Vec::new();
    for e in bp1::edges(&brep, None)? {
        let sources: BTreeSet<FaceId> = edge::faces(&brep, e, None)?
            .iter()
            .filter_map(|f| source_of.get(f).copied())
            .collect();
        if sources.len() > 1 {
            keep_edges.push(e);
        }
    }

    for &(f, piece) in &keep {
        for (_, a) in source.entity_attributes(EntityRef::Face(piece.source)) {
            if !matches!(a.behavior(), Behavior::Temp) {
                brep.add_attribute(EntityRef::Face(f), a.make_copy())?;
            }
        }
    }

    finish_extracted(k, &mut brep, *options, Some(&keep_edges))?;
    brep.refresh_cached_topology();
    Ok(brep)
}

/// Gives each edge of `made` that lies on an edge of `source` (its two ends and its middle within
/// the bodies' tolerance) that edge's lasting attributes, as a kernel edit hands an entity's
/// attributes to what it keeps of it.
///
/// # Errors
///
/// Those of the topology queries, of evaluating an edge's curve and of adding an attribute.
pub fn carry_edge_attributes(k: &Kernel, source: &Brep, made: &mut Brep) -> Result<()> {
    let tolerance = source.tolerance().max(made.tolerance());
    let edges = made.edge_list().to_vec();
    for e in edges {
        let (Some(curve), Some(start), Some(end)) = (
            edge::curve(made, e)?,
            edge::start_vertex(made, e)?,
            edge::end_vertex(made, e)?,
        ) else {
            continue;
        };
        let points = [
            vertex::point(made, start)?,
            curve.evaluate_point(k, edge::interval(made, e)?.mid())?,
            vertex::point(made, end)?,
        ];
        let Some(&on) = source.edge_list().iter().find(|&&s| {
            points.iter().all(|&p| {
                edge_closest_point(k, source, s, p).is_ok_and(|c| c.closest.distance <= tolerance)
            })
        }) else {
            continue;
        };
        for (_, a) in source.entity_attributes(EntityRef::Edge(on)) {
            let has = made
                .entity_attributes(EntityRef::Edge(e))
                .iter()
                .any(|(_, held)| held.attribute_id() == a.attribute_id());
            if !has && !matches!(a.behavior(), Behavior::Temp) {
                made.add_attribute(EntityRef::Edge(e), a.make_copy())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 × 2 rectangle turns about +z with twice its area, 4, at the origin and 1e9 away
    /// alike: the products are taken about its first point, not the origin.
    #[test]
    fn a_polygons_vector_area_does_not_depend_on_where_it_lies() {
        for at in [0.0, 1e9] {
            let p = |x: f64, y: f64| Point3::new(at + x, at + y, at);
            let n = vector_area(&[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 2.0), p(0.0, 2.0)]);
            assert_eq!(n, Vec3::new(0.0, 0.0, 4.0), "at {at}");
        }
        assert_eq!(vector_area(&[]), Vec3::ZERO);
    }

    /// The turned-face check names the first face in the body's face order whose `d`-side
    /// sheet is turned inside out, whatever order the sheets come in, and ignores a turned
    /// sheet on the other side; it polls cancellation as it goes through the sheets.
    #[test]
    fn a_turned_face_is_the_first_in_face_order_and_its_scan_can_be_cancelled() {
        use solidcore_kernel::geom::extent2d::Extent2d;
        use solidcore_kernel::geom::vector2d::Vec2;
        use solidcore_kernel::kernel::CancelToken;
        use solidcore_kernel::surface::plane::Plane;
        use solidcore_kernel::surface::surface::p2::Surface;

        use super::super::mitres::TrimmedSheet;
        use crate::primitive::api_primitives::create_box;

        let mut k = Kernel::default();
        let block = create_box(&mut k, Point3::new(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).unwrap();
        let faces = bp1::faces(&block, None).unwrap();
        let domain = Extent2d::from_bounds(0.0, 0.0, 1.0, 1.0);
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec2::new(1.0, 1.0),
            &domain,
        );
        let sheet = |id: usize, face: FaceId, class: SheetClass, side: SheetSide| TrimmedSheet {
            id: SheetId(id),
            role: SheetRole::OffsetFace {
                source: face,
                displacement: 0.0,
                class,
                side,
            },
            surface: Surface::from(plane.clone()),
            uv_domain: domain,
            tolerance: 0.0,
            outward_reversed: false,
            loops: Vec::new(),
        };
        // d < 0: the `d` side is the reversed one. Face 0 is turned on the forward side only,
        // face 4 before face 2 among the sheets, face 1 not turned.
        let raw = RawOffsetSurface {
            tolerance: 1e-6,
            sheets: vec![
                sheet(0, faces[0], SheetClass::Inverted, SheetSide::Forward),
                sheet(1, faces[1], SheetClass::Regular, SheetSide::Reversed),
                sheet(2, faces[4], SheetClass::Inverted, SheetSide::Reversed),
                sheet(3, faces[2], SheetClass::Inverted, SheetSide::Reversed),
            ],
            edges: Vec::new(),
            vertices: Vec::new(),
            dropped_spines: Vec::new(),
            vertex_graph_corners: Vec::new(),
            unextended: Vec::new(),
        };
        assert_eq!(turned_face(&k, &block, &raw, -1.0).unwrap(), Some(faces[2]));
        // d > 0: only face 0's forward sheet is on the `d` side and turned
        assert_eq!(turned_face(&k, &block, &raw, 1.0).unwrap(), Some(faces[0]));
        let plain = RawOffsetSurface {
            sheets: vec![sheet(0, faces[1], SheetClass::Regular, SheetSide::Reversed)],
            ..raw.clone()
        };
        assert_eq!(turned_face(&k, &block, &plain, -1.0).unwrap(), None);
        // the first poll of the scan stops it
        k.set_cancel_token(CancelToken::after_polls(1));
        let error = turned_face(&k, &block, &raw, -1.0).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
    }

    /// A finite distance shorter than the body's tolerance (half a block's) is refused as
    /// [`OffsetFailure::DistanceUnresolved`] with that reason's own comparison status,
    /// `SM_ERR_INVALID_INPUT` (its row in the kernel's status table), not the joined sheet's
    /// `SM_ERR`.
    #[test]
    fn an_unresolved_distance_keeps_its_own_status() {
        use solidcore_kernel::error::SM_ERR_INVALID_INPUT;

        use crate::primitive::api_primitives::create_box;

        let mut k = Kernel::default();
        let mut block = create_box(&mut k, Point3::new(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).unwrap();
        let options = ConstructionOptions::default();
        let distance = block.tolerance() / 2.0;
        assert!(distance > 0.0);
        let error = construct_offset_sheet(&mut k, &mut block, distance, &options).unwrap_err();
        assert!(
            matches!(
                error.offset_failure(),
                Some(OffsetFailure::DistanceUnresolved { .. })
            ),
            "{error}"
        );
        assert_eq!(error.sm_status(), Some(SM_ERR_INVALID_INPUT));
    }

    /// The scans of the input before S2 (an edge three faces share, a closed set beside an
    /// open sheet) and of S2's sheets (an edge turned over) poll cancellation as they walk:
    /// uncancelled, a block has neither and its plain sheet nothing turned over; with the
    /// first poll cancelled, each stops on it.
    #[test]
    fn the_joined_sheets_scans_can_be_cancelled() {
        use solidcore_kernel::geom::extent2d::Extent2d;
        use solidcore_kernel::geom::vector2d::Vec2;
        use solidcore_kernel::kernel::CancelToken;
        use solidcore_kernel::surface::plane::Plane;
        use solidcore_kernel::surface::surface::p2::Surface;

        use super::super::mitres::TrimmedSheet;
        use crate::primitive::api_primitives::create_box;

        let mut k = Kernel::default();
        let block = create_box(&mut k, Point3::new(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).unwrap();
        let faces = bp1::faces(&block, None).unwrap();
        let domain = Extent2d::from_bounds(0.0, 0.0, 1.0, 1.0);
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec2::new(1.0, 1.0),
            &domain,
        );
        let raw = RawOffsetSurface {
            tolerance: 1e-6,
            sheets: vec![TrimmedSheet {
                id: SheetId(0),
                role: SheetRole::OffsetFace {
                    source: faces[0],
                    displacement: 1.0,
                    class: SheetClass::Regular,
                    side: SheetSide::Forward,
                },
                surface: Surface::from(plane),
                uv_domain: domain,
                tolerance: 0.0,
                outward_reversed: false,
                loops: Vec::new(),
            }],
            edges: Vec::new(),
            vertices: Vec::new(),
            dropped_spines: Vec::new(),
            vertex_graph_corners: Vec::new(),
            unextended: Vec::new(),
        };
        assert_eq!(non_manifold_edge(&k, &block).unwrap(), None);
        assert_eq!(closed_beside_open(&k, &block).unwrap(), None);
        assert_eq!(turned_over(&k, &block, &raw, 1.0).unwrap(), None);
        k.set_cancel_token(CancelToken::after_polls(1));
        let error = non_manifold_edge(&k, &block).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
        let error = closed_beside_open(&k, &block).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
        let error = turned_over(&k, &block, &raw, 1.0).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
    }

    /// A lamina corner the convention could not solve is not joined naming the face its cause
    /// names (a rail missing that face's offset: `FacesApart`), with that cause kept in the
    /// error's chain; a corner whose parts are missing (`Defect`) names no face and stays a
    /// defect through its cause.
    #[test]
    fn an_unsolved_lamina_corner_keeps_its_cause_and_face() {
        let face = FaceId::from_index(3);
        let apart = OffsetFailure::FacesApart { face };
        let error = corner_not_joined(&VertexGraphCorner {
            vertex: VertexId::from_index(0),
            cause: apart,
        });
        assert_eq!(
            error.offset_failure(),
            Some(&OffsetFailure::SheetNotJoined {
                defect: LAMINA_CORNER_UNSOLVED,
                stage: S2_BUILD,
                cause: Some(apart.kind()),
                face: Some(face),
                edge: None,
                unextended: None,
            })
        );
        assert_eq!(error.entity(), Some(EntityRef::Face(face)));
        assert_eq!(
            error.cause().and_then(SolidError::offset_failure),
            Some(&apart)
        );
        let missing = OffsetFailure::Defect {
            why: "a lamina corner's mitre has no curve",
        };
        let error = corner_not_joined(&VertexGraphCorner {
            vertex: VertexId::from_index(0),
            cause: missing,
        });
        assert_eq!(error.entity(), None);
        assert!(error.is_defect(), "{error}");
        assert_eq!(
            error.cause().and_then(SolidError::offset_failure),
            Some(&missing)
        );
    }

    /// A gap the closedness check finds stays the gap where an unmoved sheet at it kept its
    /// face's domain because its extension failed: the edge off that sheet is still
    /// `CurveOffSheet`, with the extension's failure beside it; a gap on no unextended sheet
    /// has nothing beside it.
    #[test]
    fn a_gap_beside_an_unextended_sheet_stays_the_gap() {
        use solidcore_kernel::error::ErrorKind;
        use solidcore_kernel::geom::extent2d::Extent2d;
        use solidcore_kernel::geom::vector2d::Vec2;
        use solidcore_kernel::surface::plane::Plane;
        use solidcore_kernel::surface::surface::p2::Surface;

        use super::super::mitres::{MitreEdgeId, TrimmedSheet};

        let domain = Extent2d::from_bounds(0.0, 0.0, 1.0, 1.0);
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec2::new(1.0, 1.0),
            &domain,
        );
        let face = FaceId::from_index(0);
        let sheet = |id: usize, side: SheetSide| TrimmedSheet {
            id: SheetId(id),
            role: SheetRole::OffsetFace {
                source: face,
                displacement: 0.0,
                class: SheetClass::Regular,
                side,
            },
            surface: Surface::from(plane.clone()),
            uv_domain: domain,
            tolerance: 0.0,
            outward_reversed: false,
            loops: Vec::new(),
        };
        let raw = RawOffsetSurface {
            tolerance: 1e-6,
            sheets: vec![sheet(0, SheetSide::Forward), sheet(1, SheetSide::Reversed)],
            edges: Vec::new(),
            vertices: Vec::new(),
            dropped_spines: Vec::new(),
            vertex_graph_corners: Vec::new(),
            unextended: vec![(face, SheetSide::Forward, ErrorKind::OffsetFolds, "extend")],
        };
        let gap = |sheet: usize| ClosednessDefect::CurveOffSheet {
            edge: MitreEdgeId(0),
            sheets: vec![SheetId(sheet)],
            limit: 1e-6,
        };
        assert_eq!(
            gap_not_joined(&raw, &gap(0), Some(face), None),
            OffsetFailure::SheetNotJoined {
                defect: "CurveOffSheet",
                stage: S2_CHECK,
                cause: None,
                face: Some(face),
                edge: None,
                unextended: Some((ErrorKind::OffsetFolds, "extend")),
            }
        );
        assert_eq!(
            gap_not_joined(&raw, &gap(1), None, None),
            OffsetFailure::SheetNotJoined {
                defect: "CurveOffSheet",
                stage: S2_CHECK,
                cause: None,
                face: None,
                edge: None,
                unextended: None,
            }
        );
    }
}
