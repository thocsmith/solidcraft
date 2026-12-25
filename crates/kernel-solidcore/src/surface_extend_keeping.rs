//! The sides an extension keeps on what they lie on (#37159): a side of an extended sheet, beside a
//! picked edge, that lies on another body or on a face beside its own, goes on along that body or face
//! ([`Keeping`], which finds them), and one cut by a plane goes on in that plane. The curves are
//! the kernel's (`solidcore::topology::brep::trim_extend::beside`: the curve the two surfaces share,
//! face after face). Here is which side lies on what, and what is said of it after:
//!
//! - A side lies on a body where its end at the picked edge, and the quarter of it from there on, lie
//!   on the body's faces ([`lies_on`]) and the two cross there by more than a degree. Sheets that run
//!   on into one another share no one curve: that side goes on as it does without the option.
//! - A side it shares with a face of its own sheet that does not grow is kept on that face.
//! - Past the end of the body the side goes on over that body's last face, continued, and the
//!   caller is told where the body ended ([`ExtendNote::SidePastItsSheet`]). A side that comes back
//!   through the body, or goes on where the body turns away more sharply than it can follow, so that
//!   it is off the inside of a face, is refused ([`Keeping::notes`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use solidcore_record::Vec3;
use solidcore_record::brep::Brep;
use solidcraft_geom::prelude::*;
use solidcraft_kernel_api::op_values::ExtendNote;

use crate::body::Body;
use crate::distance::{Members, point_closest};
use crate::native::smlib_operand_ordered;
use crate::surface_extend::{CROSSING_COS, edge_middle, growing_edges, next_to, off_seams, on_tolerance, picked_edges};
use crate::surface_extend_beside::{TOUCH, ahead, lies_on, points, vertex};
use crate::{KernelError, Result};

/// The most bodies and faces the sides of one extension are kept on.
pub const MAX_SIDE_SHEETS: usize = 64;

/// Points read along an edge of the extension's new border, the first of which tells whether it
/// starts on the sheet.
const START_POINTS: usize = 63;

/// The most edges one side goes on by that are read for what is said of it.
const MAX_FOLLOWED: usize = 256;

/// What the sides of an extension are kept on. The default keeps none.
#[derive(Default)]
pub(crate) struct Keeping {
    /// The bodies the caller named, then the faces beside those that grow, as the kernel's bodies.
    sheets: Vec<Arc<solidcraft_smlib::Brep>>,
    sides: Vec<Side>,
    /// How near a plane a curved side lies that was cut by it, where such sides stay in theirs.
    planes: Option<f64>,
}

/// A side kept on a sheet.
struct Side {
    /// The picked (or growing) edge it is next to.
    edge: usize,
    /// Its middle, and its end at that edge.
    middle: Vec3,
    corner: Vec3,
    /// Which of [`Keeping::sheets`].
    sheet: usize,
    /// How near it lies to it.
    within: f64,
}

/// How near a side of `body` lies to a `sheet` that cut it.
fn touching(body: &Body, sheet: &Body) -> f64 {
    on_tolerance(body, sheet).max(TOUCH * body.size().max(sheet.size()))
}

/// The bodies and faces `sheets` names (a body, or one of its faces by its place in the body's face
/// order), as bodies.
fn taken_sheets(sheets: &[(&Body, Option<usize>)]) -> Result<Vec<Body>> {
    if sheets.len() > MAX_SIDE_SHEETS {
        return Err(KernelError::Invalid(format!("the sides of an extension are kept on at most {MAX_SIDE_SHEETS} bodies and faces")));
    }
    let taken = |(body, face): &(&Body, Option<usize>)| {
        if body.is_mesh() {
            return Err(KernelError::Invalid("not supported yet: keeping a side on a mesh body (pick a solid or surface body)".into()));
        }
        match face {
            Some(f) if *f >= body.face_count() => Err(KernelError::Invalid(format!("no face {f} on the body to keep a side on"))),
            Some(f) => crate::surfaces::taken(body, body.record(), &[(*f, false)]),
            None => Ok((*body).clone()),
        }
    };
    sheets.iter().map(taken).collect()
}

/// Whether face `f` of `body` crosses `sheet` by more than a degree beside `corner`, where its side
/// `side`, which lies on `sheet`, ends.
fn crosses(body: &Body, f: usize, side: usize, corner: Vec3, sheet: &Body, tol: f64) -> Result<bool> {
    let along = points(body, side, START_POINTS)?;
    let ends = [along.first(), along.last()];
    let Some(p) = ends.into_iter().flatten().min_by(|a, b| a.dist(corner).total_cmp(&b.dist(corner))) else { return Ok(false) };
    let Some(n) = body.face_normal_at(f, *p)? else { return Ok(false) };
    for (g, _) in sheet.faces_within(*p, tol)? {
        if let Some(m) = sheet.face_normal_at(g, *p)?
            && n.dot(m).abs() < CROSSING_COS
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The free sides beside the growing edges `grow` (by face) of `body`: each with its face, the
/// growing edge and its end there.
fn free_sides(body: &Body, r: &Brep, grow: &BTreeMap<usize, BTreeSet<usize>>) -> Result<Vec<(usize, usize, usize, Vec3)>> {
    let mut out = Vec::new();
    for (&f, edges) in grow {
        for &e in edges {
            for (side, v) in next_to(r, f, e)? {
                if !edges.contains(&side) && r.edges.get(side).is_some_and(|s| s.uses.len() == 1) {
                    out.push((f, e, side, vertex(body, v)?));
                }
            }
        }
    }
    Ok(out)
}

/// Whether `body`, extended past its edges at `at`, has a side that [`crate::extend_surface_keeping`]
/// would keep on `sheet` (or its face `face`): one beside a growing edge that lies on it and
/// crosses it.
///
/// # Errors
/// The edges can't be picked, a face the sheet does not have, or the kernel's.
pub fn side_lies_on(body: &Body, at: &[Vec3], sheet: &Body, face: Option<usize>) -> Result<bool> {
    if body.is_mesh() || sheet.is_mesh() || crate::apart(body, sheet)? {
        return Ok(false);
    }
    let taken = taken_sheets(&[(sheet, face)])?;
    let r = body.record();
    let picked = picked_edges(r, body.size(), &off_seams(r, body.size(), at)?)?;
    let sides = free_sides(body, r, &growing_edges(body, r, &picked)?)?;
    for sheet in &taken {
        let tol = touching(body, sheet);
        for &(f, _, side, corner) in &sides {
            if lies_on(body, side, corner, sheet, tol)? && crosses(body, f, side, corner, sheet, tol)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

impl Keeping {
    /// The sides of `body`, extended past its edges `picked`, that lie on one of `sheets` (of
    /// several, the first), or on a face of `body` beside them that does not grow; and, all the
    /// others that a plane cut, their planes. With `sheets` as bodies, for [`Keeping::notes`].
    ///
    /// # Errors
    /// One of `sheets` that no side lies on.
    pub(crate) fn of(body: &Body, picked: &[(usize, usize)], sheets: &[(&Body, Option<usize>)]) -> Result<(Self, Vec<Body>)> {
        let r = body.record();
        let named = taken_sheets(sheets)?;
        let grow = growing_edges(body, r, picked)?;
        let mut keep = Self { planes: Some((10.0 * body.tolerance()).max(TOUCH * body.size())), ..Self::default() };
        for sheet in &named {
            keep.sheets.push(smlib_operand_ordered(sheet)?.0);
        }
        let mut used = vec![false; named.len()];
        for (f, edge, side, corner) in free_sides(body, r, &grow)? {
            let mut on = None;
            for (i, sheet) in named.iter().enumerate() {
                let within = touching(body, sheet);
                if lies_on(body, side, corner, sheet, within)? && crosses(body, f, side, corner, sheet, within)? {
                    if let Some(used) = used.get_mut(i) {
                        *used = true;
                    }
                    on.get_or_insert((i, within));
                }
            }
            if let Some((sheet, within)) = on {
                keep.sides.push(Side { edge, middle: edge_middle(r, side)?, corner, sheet, within });
            }
        }
        if let Some(i) = used.iter().position(|used| !used) {
            return Err(KernelError::Invalid(format!(
                "no side beside the extended edges lies on number {} of the bodies to keep the sides on (a side lies on one where it was cut by it or ends on it, crossing it)",
                i + 1
            )));
        }
        keep.beside_its_faces(body, r, &grow)?;
        Ok((keep, named))
    }

    /// Adds the sides `body`'s growing faces (`grow`) share with a face of it that does not grow,
    /// each kept on that face.
    fn beside_its_faces(&mut self, body: &Body, r: &Brep, grow: &BTreeMap<usize, BTreeSet<usize>>) -> Result<()> {
        let mut taken: BTreeMap<usize, usize> = BTreeMap::new();
        for (&f, edges) in grow {
            for &e in edges {
                for (side, v) in next_to(r, f, e)? {
                    let Some([a, b]) = r.edges.get(side).map(|s| s.uses.as_slice()) else { continue };
                    let other = [a.face, b.face].into_iter().map(|g| g as usize).find(|g| *g != f && !grow.contains_key(g));
                    let Some(g) = other else { continue };
                    let sheet = match taken.get(&g) {
                        Some(&i) => i,
                        None => {
                            let face = crate::surfaces::taken(body, r, &[(g, false)])?;
                            self.sheets.push(smlib_operand_ordered(&face)?.0);
                            let i = self.sheets.len() - 1;
                            taken.insert(g, i);
                            i
                        }
                    };
                    self.sides.push(Side { edge: e, middle: edge_middle(r, side)?, corner: vertex(body, v)?, sheet, within: touching(body, body) });
                }
            }
        }
        Ok(())
    }

    /// The same for `part`, faces of `body` alone: each side beside the edge that is the one it was.
    pub(crate) fn on_part(&self, body: &Body, part: &Body) -> Result<Self> {
        let mut sides = Vec::with_capacity(self.sides.len());
        for s in &self.sides {
            for (edge, _) in picked_edges(part.record(), part.size(), &[edge_middle(body.record(), s.edge)?])? {
                sides.push(Side { edge, ..*s });
            }
        }
        Ok(Self { sheets: self.sheets.clone(), sides, planes: self.planes })
    }

    /// Whether any side is kept on a sheet.
    pub(crate) fn any(&self) -> bool {
        !self.sides.is_empty()
    }

    /// How near a plane a curved side lies that is kept in it, where those are.
    pub(crate) fn planes(&self) -> Option<f64> {
        self.planes
    }

    /// The sides beside `edge` kept on sheets, as SMLib's extension takes them.
    pub(crate) fn past(&self, edge: usize) -> Vec<([f64; 3], &solidcraft_smlib::Brep, f64)> {
        self.sides
            .iter()
            .filter(|s| s.edge == edge)
            .filter_map(|s| Some(([s.middle.x, s.middle.y, s.middle.z], &**self.sheets.get(s.sheet)?, s.within)))
            .collect()
    }

    /// What is said of `after` (`before` extended with these sides kept, those on the bodies
    /// `named`): each side that runs on past the end of its body, by how much.
    ///
    /// # Errors
    /// A side that is off the inside of a face of its body: the body turned away from it, or it
    /// comes back through the body.
    pub(crate) fn notes(&self, before: &Body, after: &Body, named: &[Body]) -> Result<Vec<ExtendNote>> {
        let mut out = Vec::new();
        for s in &self.sides {
            // the faces of its own sheet are sewn to it, and that is checked there
            let Some(sheet) = named.get(s.sheet) else { continue };
            let mut past: Option<(Vec3, f64)> = None;
            for p in new_stretch(before, after, s, sheet)? {
                let Some(near) = point_closest(p, sheet, Members::Faces(&all_faces(sheet)))? else { continue };
                // the new side's own curve is traced to within the sheet's tolerance of it
                if near.distance <= s.within {
                    continue;
                }
                if !on_an_edge(sheet, near.to, s.within)? {
                    return Err(KernelError::Invalid(format!(
                        "a side can't be kept on the body it lies on: past {} it would be {:.4} mm from it at {p} (the body turns away from it there more sharply than a side follows, or the side runs through it)",
                        s.corner, near.distance
                    )));
                }
                if past.is_none_or(|(_, by)| near.distance > by) {
                    past = Some((p, near.distance));
                }
            }
            out.extend(past.map(|(at, by)| ExtendNote::SidePastItsSheet { sheet: s.sheet, at, by }));
        }
        Ok(out)
    }
}

fn all_faces(b: &Body) -> Vec<usize> {
    (0..b.face_count()).collect()
}

/// Whether `p` is on an edge of `sheet`, between two of its faces or on its border, within `tol`.
fn on_an_edge(sheet: &Body, p: Vec3, tol: f64) -> Result<bool> {
    let edges: Vec<usize> = (0..sheet.edge_count()).collect();
    Ok(point_closest(p, sheet, Members::Edges(&edges))?.is_some_and(|c| c.distance <= tol))
}

/// Points along the new stretch of side `s`, from `before`'s corner to `after`'s new edge: the edge
/// that leaves the corner ([`ahead`]), and from its end each further edge that starts on `sheet`
/// (the side turned with the sheet there).
fn new_stretch(before: &Body, after: &Body, s: &Side, sheet: &Body) -> Result<Vec<Vec3>> {
    let mut out = ahead(before, after, s.corner, s.within)?;
    let r = after.record();
    let mut read = BTreeSet::new();
    // the far ends of the edges read so far
    let mut ends: Vec<Vec3> = Vec::new();
    for (i, e) in r.edges.iter().enumerate() {
        let of = [vertex(after, e.vertices[0])?, vertex(after, e.vertices[1])?];
        if of.iter().any(|v| out.contains(v)) && of.iter().any(|v| before.face_at(*v, s.within).is_some()) {
            read.insert(i);
            ends.extend(of.into_iter().filter(|v| out.contains(v)));
        }
    }
    while let Some(end) = ends.pop() {
        if read.len() > MAX_FOLLOWED {
            break;
        }
        for (i, e) in r.edges.iter().enumerate() {
            let [a, z] = [vertex(after, e.vertices[0])?, vertex(after, e.vertices[1])?];
            let far = if a.dist(end) <= s.within {
                z
            } else if z.dist(end) <= s.within {
                a
            } else {
                continue;
            };
            if read.contains(&i) || before.face_at(far, s.within).is_some() {
                continue;
            }
            let along = points(after, i, START_POINTS)?;
            let next = [along.first(), along.last()].into_iter().flatten().min_by(|p, q| p.dist(end).total_cmp(&q.dist(end)));
            if next.is_none_or(|p| sheet.face_at(*p, s.within).is_none()) {
                continue;
            }
            read.insert(i);
            out.push(far);
            out.extend(along);
            ends.push(far);
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "surface_extend_keeping_tests.rs"]
mod tests;
