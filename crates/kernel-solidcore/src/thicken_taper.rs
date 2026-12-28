//! Thicken with a thickness that changes across the sheet (tangency-labs/solidcraft#34045): the
//! thickness `from_thickness` at `from` changes at a constant rate to `to_thickness` at `to`
//! ([`cad_geom::thickness_ramp::ThicknessRamp`]), measured along the sheet's normal.
//!
//! The tapered slab is the constant slab ([`crate::thicken`]) at a thickness past the largest on
//! the sheet, trimmed back by the skin's own surface, the points `p + c·t(p)·n` (`c = 1`, or
//! `±½` half each way): each normal segment of the slab is cut exactly where the thickness asks.
//! On a flat sheet that surface is a plane ([`ThicknessRamp::skin_plane`]), so the cut is exact.
//! Every wall and the near skin are the constant slab's, and the cut face is recorded as the skin
//! it replaces, so the faces carry the names a constant Thicken gives them. A wall over several of
//! the sheet's edges on one line, which a constant Thicken leaves without an origin, is recorded
//! as made in place of each: the cut's history could not be told through a face from nothing.

use cad_geom::thickness_ramp::ThicknessRamp;
use cad_geom::vector::parallel_sense;
use solidcore_record::{Plane, Vec3};
use solidcraft_geom::PlaneGeom as _;

use crate::body::Body;
use crate::history::{BodyHistory as _, Change, FaceOrigin, FaceProv, History};
use crate::{KernelError, Result};

/// Below this magnitude (mm) a thickness is none: [`crate::thicken`]'s own floor.
const NO_THICKNESS: f64 = 1e-9;

/// The open sheet `body` thickened into a solid whose thickness is `from_thickness` at `from`
/// and changes at a constant rate to `to_thickness` at `to` (and on at that rate past them),
/// along the faces' normals (negative: against them), or half each way when `symmetric`. A
/// thickness the same everywhere on the sheet is [`crate::thicken`]'s at it, call for call.
///
/// # Errors
/// [`KernelError::Invalid`] for a point or thickness not finite, the two points one, a thickness
/// that reaches zero or changes sign on the sheet, one that changes so steeply across the sheet that it is
/// not known on it ([`ThicknessRamp::over_plane`]), and (not supported yet) a sheet whose faces
/// are not all on one plane; the constant slab's and the cut's refusals; [`KernelError::Failed`]
/// where part of the sheet would be missing from the wall, as [`crate::thicken`] has it.
pub fn thicken_tapered(body: &Body, from: Vec3, from_thickness: f64, to: Vec3, to_thickness: f64, symmetric: bool) -> Result<Body> {
    body.require_brep("thicken")?;
    let ramp = ThicknessRamp::new(from, from_thickness, to, to_thickness)
        .ok_or_else(|| KernelError::Invalid("Thicken: a thickness that varies needs two different points and finite thicknesses".into()))?;
    // On a flat sheet only the thickness along it counts, however steep the ramp is across it.
    let flat = flat_sheet_plane(body);
    let ramp = match &flat {
        Ok(plane) => ramp.over_plane(plane.origin, plane.normal(), &body.outline_bounds()).ok_or_else(|| {
            KernelError::Invalid(
                "Thicken: the thickness changes too steeply across the sheet to be told on it: give the two thicknesses at points on the sheet"
                    .into(),
            )
        })?,
        Err(_) => ramp,
    };
    let reach = match ramp.slope() {
        Some((dir, _)) => crate::measure::levels_along_direction(body, ramp.from(), dir)?,
        None => [0.0, 0.0],
    };
    let [low, high] = ramp.range(reach);
    if !(low > NO_THICKNESS || high < -NO_THICKNESS) {
        return Err(KernelError::Invalid(format!(
            "Thicken: the thickness runs from {} to {} mm across the sheet; it must stay on one side of zero everywhere on the sheet: \
             move the points or change the thicknesses",
            crate::blend::trimmed_mm(low),
            crate::blend::trimmed_mm(high)
        )));
    }
    // The thickness of largest magnitude on the sheet, with its sign.
    let largest = if low > 0.0 { high } else { low };
    if (high - low).abs() <= NO_THICKNESS {
        return crate::thicken(body, largest, symmetric);
    }
    let plane = flat?;
    let n = plane.normal();
    let slab = crate::surfaces::thicken_walls(body, slab_thickness(largest), symmetric, true)?;
    let mut made = slab;
    let faces = body.face_count();
    let cuts: &[f64] = if symmetric { &[0.5, -0.5] } else { &[1.0] };
    for &c in cuts {
        // A one-sided slab's far skin is the sheet's offset, as is the front one (along the
        // normal) of a slab half each way; the one behind it is the face itself, moved.
        let front = !symmetric || c * largest > 0.0;
        let (o, m) = ramp.skin_plane(plane.origin, n, c);
        let skin = Plane::from_normal(o, m).ok_or_else(|| KernelError::Failed("Thicken: the skin's plane has no normal".into()))?;
        // The sheet's points lie at s = 0, where (q − o)·m = −c·t(q): on the skin plane's negative
        // side when c·t > 0 (which keeps the material between the sheet and the skin).
        let keep_positive = c * largest < 0.0;
        made = cut_back(body, &made, &skin, keep_positive, &skin_origins(faces, front))?;
    }
    // The slab has every face of the sheet (`thicken_walls`); so must what the cuts leave of it.
    crate::surfaces::with_every_face(body, &|at| ramp.at(at), symmetric, made)
}

/// How thick the slab is that a wall of `largest` at its thickest is cut from: past it by as much
/// again, so that every cut crosses the walls between the near skin and the far one, clear of both,
/// but by no more than Thicken takes. At that limit itself the cut meets the far skin along the
/// wall's thickest side, and a wall past it is refused as one of that thickness is.
fn slab_thickness(largest: f64) -> f64 {
    let room = (crate::surfaces::MOST_THICKNESS - largest.abs()).max(0.0).min(largest.abs());
    largest + room.copysign(largest)
}

/// The plane of the open sheet `body` when every face lies on one plane (that of face 0, facing
/// as it faces); refused, not supported yet, otherwise.
fn flat_sheet_plane(body: &Body) -> Result<Plane> {
    let not_yet = |what: String| KernelError::Invalid(format!("not supported yet: a thickness that varies across {what}; give one thickness"));
    if !body.is_surface() {
        return Err(not_yet("a closed sheet".into()));
    }
    let flat = |f: usize| {
        let shape = if body.planar_face(f).is_some() { "a face that is flat only to within its tolerance" } else { "a curved face" };
        body.exact_plane(f).ok_or_else(|| not_yet(format!("{shape} (face {f})")))
    };
    let plane = flat(0)?;
    for f in 1..body.face_count() {
        let other = flat(f)?;
        // (two planes within the model's 1e-6 mm are one, as wherever faces are told coplanar)
        if !solidcore_ops::constraint::same_plane(&plane, &other) {
            return Err(not_yet(format!("faces on different planes (faces 0 and {f})")));
        }
        // Faces apart from each other can face opposite ways; each would grow its own way.
        // (The planes are parallel here, so any tolerance and zero that suit unit vectors do.)
        if parallel_sense(plane.normal().into(), other.normal().into(), 1.0, 1e-24).1 == Some(true) {
            return Err(not_yet(format!("faces turned opposite ways (faces 0 and {f})")));
        }
    }
    Ok(plane)
}

/// What a skin face of the sheet's `faces` faces came from: each one's offset for the skin in
/// front (`front`), or the face itself, moved, for the one behind a symmetric slab (as a
/// constant symmetric Thicken records it, `behind_keeps_source`). Over a sheet in several pieces
/// each piece's skin keeps those of its own ([`of_their_own_pieces`]).
fn skin_origins(faces: usize, front: bool) -> FaceProv {
    let origins: Vec<FaceOrigin> =
        (0..faces).map(|face| if front { FaceOrigin::Offset { operand: 0, face } } else { FaceOrigin::Face { operand: 0, face } }).collect();
    // As the constant slab records them: its far skin new (an offset), the face behind moved.
    let change = if front {
        Change::Generated
    } else if origins.len() > 1 {
        Change::Merged
    } else {
        Change::Modified
    };
    FaceProv { origins, change }
}

/// `made` (a slab of `sheet`, its history over the sheet) cut back to the side of `skin` it keeps
/// (`keep_positive`: the side the plane's normal points to), its cut face recorded as `skin`
/// (`origins`, over the sheet, those of its own piece), the rest as `made`'s. Where `made` has no history (the constant
/// slab's is left out where its faces can't be measured), or the two can't be composed, neither
/// has the part.
fn cut_back(sheet: &Body, made: &Body, skin: &Plane, keep_positive: bool, origins: &FaceProv) -> Result<Body> {
    // The skin lies inside the slab ([`slab_thickness`]). A slab all on one side of
    // it grew the other way: kept whole it would be a wall of the wrong thickness.
    let [low, high] = crate::measure::levels_along_direction(made, skin.origin, skin.normal())?;
    if !(low < 0.0 && high > 0.0) {
        return Err(KernelError::Failed("Thicken: the slab does not reach the skin of the varying thickness".into()));
    }
    let (part, tool) = crate::ops::half_space(made, skin, keep_positive)?;
    let part = part.ok_or_else(|| KernelError::Failed("Thicken: the skin's plane left nothing of the slab".into()))?;
    let history = made.history().zip(part.history()).and_then(|(made_history, cut)| {
        // The tool's faces, over the sheet: each one the skin (only its face in the plane
        // reaches the part); its edges, none (the box reaches past the slab on every side).
        let mut tool_history = History::identity(&tool);
        for face in &mut tool_history.faces {
            face.clone_from(origins);
        }
        for edge in &mut tool_history.edges {
            edge.origins.clear();
        }
        // The operands as the cut has them, [slab, tool], the later one first so that the
        // earlier keeps its place; then both over the one sheet.
        let over_sheet =
            cut.clone().substituted(1, &tool_history).and_then(|h| h.substituted(0, made_history)).and_then(|h| h.renumbered(&[Some(0), Some(0)], 1));
        crate::boolean_record::composed(over_sheet).map(|history| of_their_own_pieces(&part, history, origins))
    });
    Ok(part.with_checked_history(history, &crate::record::counts(&[sheet])))
}

/// `history` of the wall `part` with every face recorded as the whole `skin` left only the sheet's
/// faces that its own piece of the wall is made of, which the piece's other skin tells: one plane cuts
/// the skins of every piece, though each lies over its own. Pieces that only touch along an edge are
/// two. A piece whose other faces name none keeps them all.
fn of_their_own_pieces(part: &Body, mut history: History, skin: &FaceProv) -> History {
    if skin.origins.len() < 2 {
        return history;
    }
    // the faces in pieces, each called by its first face
    let mut piece: Vec<usize> = (0..history.faces.len()).collect();
    let first_of = |piece: &[usize], mut face: usize| {
        while let Some(&before) = piece.get(face).filter(|before| **before != face) {
            face = before;
        }
        face
    };
    for edge in &part.record().edges {
        let [one, other] = edge.uses.as_slice() else { continue };
        let (a, b) = (first_of(&piece, one.face as usize), first_of(&piece, other.face as usize));
        if let Some(later) = piece.get_mut(a.max(b)) {
            *later = a.min(b);
        }
    }
    let source = |origin: &FaceOrigin| match origin {
        FaceOrigin::Face { operand: 0, face } | FaceOrigin::Offset { operand: 0, face } => Some(*face),
        _ => None,
    };
    let is_skin = |face: &FaceProv| face.origins == skin.origins;
    let mut made_of: std::collections::BTreeMap<usize, std::collections::BTreeSet<usize>> = std::collections::BTreeMap::new();
    for (i, face) in history.faces.iter().enumerate().filter(|(_, face)| !is_skin(face)) {
        made_of.entry(first_of(&piece, i)).or_default().extend(face.origins.iter().filter_map(source));
    }
    for (i, face) in history.faces.iter_mut().enumerate().filter(|(_, face)| is_skin(face)) {
        let Some(own) = made_of.get(&first_of(&piece, i)).filter(|own| !own.is_empty()) else { continue };
        face.origins.retain(|origin| source(origin).is_some_and(|face| own.contains(&face)));
        if face.change == Change::Merged && face.origins.len() == 1 {
            face.change = Change::Modified;
        }
    }
    history
}

#[cfg(test)]
#[path = "thicken_taper_tests.rs"]
mod tests;
