//! Sheets that meet at a line, kept one body whichever operation rebuilds it.
//!
//! An edge of a sheet joins at most two faces. Where three or more sheets meet at a line, two of
//! them share the edge there and every other has an edge of its own along it, held to the rest by
//! the line's end corners alone: the sheets share those vertices. A shell of the record is what
//! shared vertices connect, as solidcore's own shells are ([`Parts::shells`]), so such a body is
//! one shell as long as its corners stay shared.
//!
//! An operation may lose them in two ways, each put right here, once for all of them:
//!
//! - It makes the corner anew on each sheet. A cut across the line ends each sheet's edge at a
//!   vertex of its own, and a sheet taken out, changed and put back (Surface Extend) brings
//!   copies of the corners it had. [`rejoined`] shares them again: where two sheets of an operand
//!   shared a corner, what is left of the two shares every corner both have at one point. It
//!   reads which faces came from which in the operation's history, and pairs no edges, so the
//!   edge two sheets share, and which two, stays the operation's own.
//! - It takes only sheets joined by edges (a round or a chamfer of an edge that three sheets meet
//!   at). [`apart`] gives it each sheet on corners of its own, and [`rejoined`] shares again the
//!   ones it left in place.
//!
//! An edit that moves a face's corners where they are in the record (Edit Face) carries a sheet
//! held there along where it can. [`Rebuilt::left_behind`] finds the sheets it can't, [`apart_from`]
//! takes those alone off, and [`Rebuilt::put_back`] shares again every corner the edit left at one
//! point.
//!
//! A solid, and a surface body whose sheets share no corner, has nothing for either to do: its
//! record is returned untouched.

use std::collections::{BTreeMap, BTreeSet};

use solidcore_ops::eval_surface::ExactSurface;
use solidcore_record::Vec3;
use solidcore_record::brep::{self as b, Brep};
use solidcraft_geom::prelude::*;

use crate::body::Body;
use crate::history::{EdgeProv, History};
use crate::record;
use crate::surfaces::{Canonical, Parts, join, root};
use crate::{KernelError, Result};

fn reference(what: &str) -> KernelError {
    KernelError::Failed(format!("sheets joined at a corner: {what} reference"))
}

/// A body rebuilt with its faces and edges as they were, on other vertices: `faces[i]` and
/// `edges[i]` are the face and edge of the body before that its face and edge i are.
pub(crate) struct Rebuilt {
    pub body: Body,
    faces: Vec<usize>,
    edges: Vec<usize>,
}

impl Rebuilt {
    /// The record `c` as a body; `c`'s parts are the faces and edges of the body before, in order.
    fn of(c: Canonical) -> Result<Rebuilt> {
        Ok(Rebuilt { body: c.body()?, faces: c.faces, edges: c.edges })
    }

    /// `h`, the history of the body before, as this body's; `None` where it does not cover it.
    pub fn history(&self, h: &History) -> Option<History> {
        let faces = self.faces.iter().map(|f| h.faces.get(*f).cloned()).collect::<Option<Vec<_>>>()?;
        let edges = self
            .edges
            .iter()
            .zip(crate::history::edge_faces(self.body.kernel_record()))
            .map(|(e, faces)| Some(EdgeProv { faces, origins: h.edges.get(*e)?.origins.clone() }))
            .collect::<Option<Vec<_>>>()?;
        Some(History { operands: h.operands, faces, edges })
    }

    /// The face of the body before that face `face` is.
    pub fn face_before(&self, face: usize) -> Option<usize> {
        self.faces.get(face).copied()
    }

    /// The face that face `face` of the body before is here.
    pub fn face_after(&self, face: usize) -> Option<usize> {
        self.faces.iter().position(|f| *f == face)
    }

    /// The faces of `before` in sheets that stay where they are when an edit of this body's face
    /// `face` gives the face's corners the points they have in `edited` (the edit's record: this
    /// body's, its faces and their loops in place). `before` is the body that [`apart`] made this
    /// one of. A sheet held to the face's at such a corner follows it where each of its edges
    /// ending there can run on to the new point as the straight line between planar faces it is;
    /// a sheet with any other edge there, or whose plane does not hold the point, stays.
    pub fn left_behind(&self, before: &Body, face: usize, edited: &Brep) -> Result<BTreeSet<usize>> {
        let r: &Brep = before.kernel_record();
        let was = self.face_before(face).ok_or_else(|| reference("a face"))?;
        // Each corner of the face in `before`, with the point the edit gives it.
        let mut corners: BTreeMap<u32, Vec3> = BTreeMap::new();
        let loops = |r: &Brep, f: usize| r.faces.get(f).map(|f| f.loops.clone()).ok_or_else(|| reference("a face"));
        for (old, new) in loops(r, was)?.iter().zip(&loops(edited, face)?) {
            let (b::Loop::Edges { edges: old }, b::Loop::Edges { edges: new }) = (old, new) else { continue };
            for (u, w) in old.iter().zip(new) {
                let to = edited.vertices.get(start(edited, w)? as usize).ok_or_else(|| reference("a vertex"))?;
                corners.extend([(start(r, u)?, point(to))]);
            }
        }
        let sheets = parts_of(before)?.sheets()?;
        let mut left = BTreeSet::new();
        for sheet in sheets.iter().filter(|sheet| !sheet.contains(&was)) {
            let mut used: BTreeSet<u32> = BTreeSet::new();
            let mut stays = false;
            for f in sheet {
                let f = r.faces.get(*f).ok_or_else(|| reference("a face"))?;
                used.extend(Parts::uses_of(f));
                // The tip of a cone, say, is no line's end.
                stays |= f.loops.iter().any(|l| matches!(l, b::Loop::Vertex { vertex } if corners.contains_key(vertex)));
            }
            for e in used {
                let e = r.edges.get(e as usize).ok_or_else(|| reference("an edge"))?;
                stays |= e.vertices.iter().filter_map(|v| corners.get(v)).any(|to| !runs_on_to(r, e, *to));
            }
            if stays {
                left.extend(sheet.iter().copied());
            }
        }
        Ok(left)
    }

    /// `edited`, this body after an edit that left its faces and edges in place, as an edit of
    /// `before`, the body this one was made of: `before`'s faces in their order, and each corner
    /// its sheets shared shared again where they still have it at one point.
    pub fn put_back(&self, edited: &Body, before: &Body) -> Result<Rebuilt> {
        let r = edited.kernel_record();
        let order: Vec<(usize, bool)> = inverse(&self.faces).into_iter().map(|f| (f, false)).collect();
        let mut parts = Parts::of_body(edited, r, &order)?;
        share(&mut parts, &held_corners(before.kernel_record()).into_iter().collect::<Vec<_>>())?;
        let c = parts.canonical()?;
        let edges = c.edges.iter().map(|e| self.edges.get(*e).copied().ok_or_else(|| reference("an edge"))).collect::<Result<_>>()?;
        Ok(Rebuilt { body: c.body()?, faces: c.faces, edges })
    }

    /// `order`, SMLib's order of this body, as its order of the body before.
    pub fn order_before(&self, order: solidcraft_smlib::history::Order) -> solidcraft_smlib::history::Order {
        renumbered(order, &self.faces, &self.edges)
    }

    /// `order`, SMLib's order of the body before, as its order of this body.
    pub fn order_after(&self, order: solidcraft_smlib::history::Order) -> solidcraft_smlib::history::Order {
        renumbered(order, &inverse(&self.faces), &inverse(&self.edges))
    }
}

/// Where each index is in `list`, a permutation.
fn inverse(list: &[usize]) -> Vec<usize> {
    let mut at: Vec<(usize, usize)> = list.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    at.sort_unstable();
    at.into_iter().map(|(_, i)| i).collect()
}

/// `order` with the record's face f and edge e renumbered `faces[f]` and `edges[e]`.
fn renumbered(order: solidcraft_smlib::history::Order, faces: &[usize], edges: &[usize]) -> solidcraft_smlib::history::Order {
    // An empty list is the record's own order.
    let list = |order: Vec<usize>, to: &[usize]| {
        if order.is_empty() { to.to_vec() } else { order.into_iter().map(|i| to.get(i).copied().unwrap_or(i)).collect() }
    };
    let pieces = order
        .pieces
        .into_iter()
        .map(|p| {
            let mut of: Vec<usize> = p.faces.into_iter().map(|f| faces.get(f).copied().unwrap_or(f)).collect();
            of.sort_unstable();
            solidcraft_smlib::history::Piece { edge: p.edge, canonical: edges.get(p.canonical).copied().unwrap_or(p.canonical), faces: of }
        })
        .collect();
    solidcraft_smlib::history::Order { faces: list(order.faces, faces), edges: list(order.edges, edges), pieces }
}

/// Every face of `body`, on its own edges and vertices.
fn parts_of(body: &Body) -> Result<Parts> {
    let r = body.kernel_record();
    Parts::of_body(body, r, &(0..r.faces.len()).map(|f| (f, false)).collect::<Vec<_>>())
}

/// `body` with each sheet that a shared corner alone holds to another on corners of its own;
/// `None` where no sheet is held so. Its faces, edges and points are the body's.
pub(crate) fn apart(body: &Body) -> Result<Option<Rebuilt>> {
    apart_from(body, |_| true)
}

/// [`apart`], for the sheets that `leaves` picks by their faces: each of them is on corners of its
/// own, and the others stay as they are to each other. `None` where that parts nothing.
pub(crate) fn apart_from(body: &Body, leaves: impl Fn(&[usize]) -> bool) -> Result<Option<Rebuilt>> {
    if !has_open_edge(body.kernel_record()) {
        return Ok(None);
    }
    let mut parts = parts_of(body)?;
    let sheets = parts.sheets()?;
    if parts.shells()?.len() == sheets.len() {
        return Ok(None);
    }
    // The first sheet at a vertex keeps it, every other sheet there takes a copy. The sheets that
    // stay together are one to this.
    let mut owner: Vec<Option<usize>> = vec![None; parts.vertices.len()];
    let mut copies: BTreeMap<(u32, usize), u32> = BTreeMap::new();
    let Parts { faces, edges, vertices, .. } = &mut parts;
    let mut own = |v: &mut u32, sheet: usize| -> Result<()> {
        let kept = owner.get_mut(*v as usize).ok_or_else(|| reference("a vertex"))?;
        if *kept.get_or_insert(sheet) == sheet {
            return Ok(());
        }
        *v = match copies.get(&(*v, sheet)) {
            Some(copy) => *copy,
            None => {
                let copy = u32::try_from(vertices.len()).map_err(|_| KernelError::TooLarge("a record index".into()))?;
                let corner = vertices.get(*v as usize).cloned().ok_or_else(|| reference("a vertex"))?;
                vertices.push(corner);
                copies.extend([((*v, sheet), copy)]);
                copy
            }
        };
        Ok(())
    };
    for (sheet, members) in sheets.iter().enumerate() {
        let sheet = if leaves(members) { sheet } else { sheets.len() };
        // An edge is one sheet's: the faces it joins are in one.
        let mut used: BTreeSet<u32> = BTreeSet::new();
        for f in members {
            let (face, _) = faces.get_mut(*f).ok_or_else(|| reference("a face"))?;
            used.extend(Parts::uses_of(face));
            for l in &mut face.loops {
                if let b::Loop::Vertex { vertex } = l {
                    own(vertex, sheet)?;
                }
            }
        }
        for e in used {
            for v in &mut edges.get_mut(e as usize).ok_or_else(|| reference("an edge"))?.vertices {
                own(v, sheet)?;
            }
        }
    }
    if copies.is_empty() {
        return Ok(None);
    }
    Rebuilt::of(parts.canonical()?).map(Some)
}

/// `out`, made from `operands` as its history `h` says, with the corners its sheets shared there
/// shared again: where a vertex alone held two sheets of an operand together, the pieces of the
/// two in `out` (their offsets too) share every corner that both have at one point, within the
/// corners' own tolerances. `None` where that joins nothing: every solid, and every surface body
/// made of sheets that shared no corner.
fn rejoin(out: &Body, h: &History, operands: &[&Body]) -> Result<Option<Rebuilt>> {
    let mut held: BTreeSet<(usize, Vec<BTreeSet<usize>>)> = BTreeSet::new();
    for (k, operand) in operands.iter().enumerate() {
        held.extend(held_corners(operand.kernel_record()).into_iter().map(|fans| (k, fans)));
    }
    if held.is_empty() || !has_open_edge(out.kernel_record()) {
        return Ok(None);
    }
    // The faces of `out` that each operand face became.
    let mut became: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (f, prov) in h.faces.iter().enumerate() {
        for origin in &prov.origins {
            if let crate::history::FaceOrigin::Face { operand, face } | crate::history::FaceOrigin::Offset { operand, face } = *origin {
                became.entry((operand, face)).or_default().push(f);
            }
        }
    }
    let held: Vec<Vec<BTreeSet<usize>>> = held
        .iter()
        .map(|(operand, fans)| {
            fans.iter().map(|faces| faces.iter().filter_map(|f| became.get(&(*operand, *f))).flatten().copied().collect()).collect()
        })
        .collect();
    let mut parts = parts_of(out)?;
    if !share(&mut parts, &held)? {
        return Ok(None);
    }
    Rebuilt::of(parts.canonical()?).map(Some)
}

/// Shares the corners of `parts` that sheets `held` to each other both have at one point, within
/// the corners' own tolerances: each of `held` is what a vertex held together, by the faces here of
/// each fan there. Whether that joined any.
fn share(parts: &mut Parts, held: &[Vec<BTreeSet<usize>>]) -> Result<bool> {
    let mut up: Vec<usize> = (0..parts.vertices.len()).collect();
    for fans in held {
        // Each corner of what the fans became, with the fan it is of.
        let mut corners: BTreeSet<(u32, usize)> = BTreeSet::new();
        for (fan, faces) in fans.iter().enumerate() {
            for f in faces {
                let (face, _) = parts.faces.get(*f).ok_or_else(|| reference("a face"))?;
                corners.extend(face.loops.iter().filter_map(|l| if let b::Loop::Vertex { vertex } = l { Some((*vertex, fan)) } else { None }));
                for e in Parts::uses_of(face) {
                    let edge = parts.edges.get(e as usize).ok_or_else(|| reference("an edge"))?;
                    corners.extend(edge.vertices.map(|v| (v, fan)));
                }
            }
        }
        let mut corners = corners
            .into_iter()
            .map(|(v, fan)| {
                let vertex = parts.vertices.get(v as usize).ok_or_else(|| reference("a vertex"))?;
                Ok((point(vertex), vertex.tolerance, v as usize, fan))
            })
            .collect::<Result<Vec<_>>>()?;
        // In order along x, each corner with the ones after it that its reach can hold.
        corners.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.2.cmp(&b.2)));
        let widest = corners.iter().map(|c| c.1).fold(0.0, f64::max);
        for (i, (p, tolerance, v, fan)) in corners.iter().enumerate() {
            let last = p.x + (tolerance + widest);
            for (q, other_tolerance, w, other_fan) in corners.iter().skip(i + 1).take_while(|c| c.0.x <= last) {
                if fan != other_fan && v != w && p.dist(*q) <= tolerance + other_tolerance {
                    join(&mut up, *v, *w);
                }
            }
        }
    }
    // An edge as short as its corners' tolerances keeps its two ends: its corners are left as the
    // operation made them.
    for e in &parts.edges {
        let [a, z] = e.vertices.map(|v| v as usize);
        if a != z && root(&mut up, a) == root(&mut up, z) {
            let one = root(&mut up, a);
            let set: Vec<usize> = (0..up.len()).filter(|v| root(&mut up, *v) == one).collect();
            for v in set {
                if let Some(slot) = up.get_mut(v) {
                    *slot = v;
                }
            }
        }
    }
    let mut to: Vec<u32> = Vec::new();
    let mut joined = false;
    for v in 0..up.len() {
        let kept = root(&mut up, v);
        to.push(u32::try_from(kept).map_err(|_| KernelError::TooLarge("a record index".into()))?);
        if kept == v {
            continue;
        }
        joined = true;
        // The corner kept covers every corner it stands for.
        let gone = parts.vertices.get(v).cloned().ok_or_else(|| reference("a vertex"))?;
        let corner = parts.vertices.get_mut(kept).ok_or_else(|| reference("a vertex"))?;
        corner.tolerance = corner.tolerance.max(point(corner).dist(point(&gone)) + gone.tolerance);
    }
    if !joined {
        return Ok(false);
    }
    let kept = |v: &mut u32| -> Result<()> {
        *v = to.get(*v as usize).copied().ok_or_else(|| reference("a vertex"))?;
        Ok(())
    };
    for v in parts.edges.iter_mut().flat_map(|e| e.vertices.iter_mut()) {
        kept(v)?;
    }
    for l in parts.faces.iter_mut().flat_map(|(f, _)| f.loops.iter_mut()) {
        if let b::Loop::Vertex { vertex } = l {
            kept(vertex)?;
        }
    }
    Ok(true)
}

/// `out` (its history over `operands` being `h`) with the corners its sheets shared shared again
/// (`rejoin`), its history, and what became of it where that made another record. `out`'s colour,
/// split lines and the like are the caller's to set, after this.
pub(crate) fn rejoined(out: Body, h: History, operands: &[&Body]) -> Result<(Body, History, Option<Rebuilt>)> {
    let Some(rebuilt) = rejoin(&out, &h, operands)? else { return Ok((out, h, None)) };
    let h = rebuilt.history(&h).ok_or_else(|| reference("a face's or an edge's history"))?;
    Ok((rebuilt.body.clone(), h, Some(rebuilt)))
}

/// [`rejoined`] for a body that carries its history over `operands`; one without a history is as
/// it was.
pub(crate) fn rejoined_body(out: Body, operands: &[&Body]) -> Result<Body> {
    let Some(h) = out.history() else { return Ok(out) };
    let Some(rebuilt) = rejoin(&out, h, operands)? else { return Ok(out) };
    let h = rebuilt.history(h);
    Ok(rebuilt.body.with_checked_history(h, &record::counts(operands)))
}

fn point(v: &b::Vertex) -> Vec3 {
    let [x, y, z] = v.point;
    Vec3::new(x, y, z)
}

/// The vertex of `r` that the use `u` of one of its edges starts at.
fn start(r: &Brep, u: &b::OrientedEdge) -> Result<u32> {
    let [a, z] = r.edges.get(u.edge as usize).ok_or_else(|| reference("an edge"))?.vertices;
    Ok(if u.forward { a } else { z })
}

/// Whether the edge `e` of `r` is a straight line that can end at `to` instead, every face it
/// bounds as it is: a line between planes that hold the point. Half the tolerance, as a curve is
/// taken to lie on a face; a corner between that and the whole is shared again all the same.
fn runs_on_to(r: &Brep, e: &b::Edge, to: Vec3) -> bool {
    let holds = |u: &b::EdgeUseRef| {
        r.faces.get(u.face as usize).is_some_and(|f| {
            f.nurbs.is_none()
                && matches!(f.surface, b::Surface::Plane { .. } | b::Surface::PlaneThrough { .. })
                && ExactSurface::new(&f.surface).is_ok_and(|s| {
                    // A plane's `project` gives the foot of a point however far off it is.
                    s.project(to, None, 0.5 * r.tolerance).and_then(|uv| s.point(uv)).is_some_and(|foot| foot.dist(to) <= 0.5 * r.tolerance)
                })
        })
    };
    e.nurbs.is_none() && matches!(e.curve, b::Curve::Line { .. }) && e.uses.iter().all(holds)
}

/// Whether some edge of `r` bounds one face, once: the record of a sheet, not of solids.
fn has_open_edge(r: &Brep) -> bool {
    r.edges.iter().any(|e| e.uses.len() == 1)
}

/// The corners of `r` where a vertex alone holds sheets together: at each, its fans, a fan being
/// the faces round the vertex that edges ending there join. Fans with a face in common are one: a
/// face that touches itself at a point holds no other sheet there. A vertex of a closed part (every
/// edge of it used twice or more) holds nothing: that part is a shell of its own.
fn held_corners(r: &Brep) -> BTreeSet<Vec<BTreeSet<usize>>> {
    if !has_open_edge(r) {
        return BTreeSet::new();
    }
    // The faces that edges join, and which of those sets are open.
    let mut sheet: Vec<usize> = (0..r.faces.len()).collect();
    for e in &r.edges {
        for pair in e.uses.windows(2) {
            if let [u, v] = pair {
                join(&mut sheet, u.face as usize, v.face as usize);
            }
        }
    }
    let open: BTreeSet<usize> = r.edges.iter().filter_map(|e| if let [u] = e.uses.as_slice() { Some(u.face as usize) } else { None }).collect();
    let open: BTreeSet<usize> = open.into_iter().map(|f| root(&mut sheet, f)).collect();
    // Each end of each edge is a node (2 e + k: end k of edge e). A corner of a face joins the end
    // of a use to the start of the next use round its loop; the corners so joined are a fan. After
    // them each face is a node, for a loop that is a vertex alone.
    let mut fan: Vec<usize> = (0..2 * r.edges.len() + r.faces.len()).collect();
    let mut corners: Vec<(u32, usize, usize)> = Vec::new();
    for (f, face) in r.faces.iter().enumerate() {
        if !open.contains(&root(&mut sheet, f)) {
            continue;
        }
        for l in &face.loops {
            let edges = match l {
                b::Loop::Edges { edges } => edges,
                // The tip of a cone, say: a corner of this face alone.
                b::Loop::Vertex { vertex } => {
                    corners.extend([(*vertex, 2 * r.edges.len() + f, f)]);
                    continue;
                }
            };
            for (u, next) in edges.iter().zip(edges.iter().cycle().skip(1)) {
                let end = usize::from(u.forward);
                let (head, tail) = (2 * u.edge as usize + end, 2 * next.edge as usize + usize::from(!next.forward));
                join(&mut fan, head, tail);
                let vertex = r.edges.get(u.edge as usize).and_then(|e| e.vertices.get(end));
                corners.extend(vertex.map(|v| (*v, head, f)));
            }
        }
    }
    let mut at: BTreeMap<u32, BTreeMap<usize, BTreeSet<usize>>> = BTreeMap::new();
    for (v, node, f) in corners {
        at.entry(v).or_default().entry(root(&mut fan, node)).or_default().extend([f]);
    }
    at.into_values().filter(|fans| fans.len() > 1).map(|fans| disjoint(fans.into_values())).filter(|fans| fans.len() > 1).collect()
}

/// `sets` with those that share a member made one, in order.
fn disjoint(sets: impl Iterator<Item = BTreeSet<usize>>) -> Vec<BTreeSet<usize>> {
    let mut out: Vec<BTreeSet<usize>> = Vec::new();
    for set in sets {
        let (meet, mut rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|s| !s.is_disjoint(&set));
        rest.push(meet.into_iter().fold(set, |mut all, s| {
            all.extend(s);
            all
        }));
        out = rest;
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2};
    use solidcraft_kernel_api::ControlNets;
    use solidcraft_kernel_api::nets::{FieldLocks, PointMove};
    use solidcraft_kernel_api::op_values::UntrimOuter;

    use super::*;
    use crate::backend::Solidcore;
    use crate::history::FaceOrigin;
    use crate::surfaces::{extrude_sheet, offset_faces, patch_region, reverse_faces, stitch, unstitch, unstitch_edges};
    use crate::validation::{Validation, check_kept, validating};
    use crate::{SplitTool, TrimKeep, box_solid, measure};

    /// The tips of five walls 40 long from (0, 0), no two in line but the first and the last.
    const TIPS: [(f64, f64); 5] = [(40.0, 0.0), (0.0, 40.0), (-24.0, -32.0), (24.0, -32.0), (-40.0, 0.0)];

    fn wall(from: (f64, f64), to: (f64, f64), height: f64) -> Body {
        let line = Seg2::Line { a: Vec2::new(from.0, from.1), b: Vec2::new(to.0, to.1) };
        extrude_sheet(&Plane::XY, &[vec![line]], 0.0, height).unwrap()
    }

    /// The first `n` walls, 20 high, stitched along the line x = y = 0 they all end at.
    fn star(n: usize) -> Body {
        let walls: Vec<Body> = TIPS.iter().take(n).map(|tip| wall((0.0, 0.0), *tip, 20.0)).collect();
        stitch(&walls.iter().collect::<Vec<_>>(), 0.0).unwrap()
    }

    /// The first two walls stitched, and the third stitched to them: the first two share the edge
    /// on the line.
    fn third_onto_a_corner() -> Body {
        let [a, b, c] = [0, 1, 2].map(|k| wall((0.0, 0.0), TIPS[k], 20.0));
        stitch(&[&stitch(&[&a, &b], 0.0).unwrap(), &c], 0.0).unwrap()
    }

    fn square(x: f64, y: f64, size: f64) -> Body {
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(a, b)| Vec2::new(x + a * size, y + b * size));
        let segs = corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| Seg2::Line { a: *a, b: *b }).collect();
        patch_region(&Plane::XY, &Region2 { outer: Loop2 { segs }, holes: Vec::new() }).unwrap()
    }

    /// (shells, faces, vertices) of the record.
    fn counts(b: &Body) -> (usize, usize, usize) {
        let r = b.record();
        (r.shells.len(), r.faces.len(), r.vertices.len())
    }

    fn holds(b: &Body, want: (usize, usize, usize), area: f64, what: &str) {
        assert_eq!(counts(b), want, "{what}: (shells, faces, vertices)");
        let got = measure(b).unwrap().area;
        assert!((got - area).abs() < 1e-6 * area, "{what}: area {got}, want {area}");
        // the check a feature's body passes at its end
        validating(Validation::EachFeature, || check_kept(b)).0.unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(b.history().is_some(), "{what}: no history");
    }

    fn every(b: &Body) -> Vec<usize> {
        (0..b.face_count()).collect()
    }

    fn at_height(z: f64) -> SplitTool<'static> {
        SplitTool::Plane(Plane { origin: Vec3::new(0.0, 0.0, z), x: Vec3::X, y: Vec3::Y })
    }

    /// n walls 40 by 20 on one line: n faces, the line's two ends and two corners at each tip,
    /// 2 n + 2 vertices, 800 n mm². They are one shell, and stay it stitched again alone, turned
    /// over (one or all) and copied (offset by nothing).
    #[test]
    fn walls_on_one_line_stay_one_shell_when_rebuilt() {
        for n in [3, 4, 5] {
            let s = star(n);
            let (want, area) = ((1, n, 2 * n + 2), 800.0 * n as f64);
            holds(&s, want, area, &format!("{n} walls"));
            holds(&stitch(&[&s], 0.0).unwrap(), want, area, &format!("{n} walls stitched again"));
            holds(&reverse_faces(&s, &[]).unwrap(), want, area, &format!("{n} walls turned over"));
            holds(&reverse_faces(&s, &[Vec3::new(20.0, 0.0, 10.0)]).unwrap(), want, area, &format!("{n} walls, one turned over"));
            holds(&offset_faces(&s, &every(&s), 0.0, 0.01).unwrap(), want, area, &format!("{n} walls copied"));
        }
    }

    /// The same walls stitched one or two at a time, in any order, come to the same body: one
    /// shell, 2 n + 2 vertices, 800 n mm². (Which two share the edge on the line is the
    /// stitch's.)
    #[test]
    fn walls_stitched_step_by_step_come_to_one_shell() {
        let walls: Vec<Body> = TIPS.iter().map(|tip| wall((0.0, 0.0), *tip, 20.0)).collect();
        for order in [vec![0, 1, 2, 3, 4], vec![2, 0, 1], vec![4, 0, 1, 3], vec![3, 2, 1, 0]] {
            let mut so_far = walls[order[0]].clone();
            for &k in &order[1..] {
                so_far = stitch(&[&so_far, &walls[k]], 0.0).unwrap();
            }
            holds(&so_far, (1, order.len(), 2 * order.len() + 2), 800.0 * order.len() as f64, &format!("{order:?}"));
        }
        let pair = |a: usize, b: usize| stitch(&[&walls[a], &walls[b]], 0.0).unwrap();
        holds(&stitch(&[&pair(0, 1), &pair(2, 3)], 0.0).unwrap(), (1, 4, 10), 3200.0, "two pairs");
    }

    /// A cut across the line makes one corner there for all the walls. Split at half height, each
    /// of the n walls is two faces and the line has a corner at the cut: 2 n faces, 3 (n + 1)
    /// vertices. Trimmed to the part above z = 5: n walls 15 high, 2 (n + 1) vertices, 600 n mm².
    #[test]
    fn a_cut_across_the_line_leaves_one_corner_on_it() {
        for n in [3, 4, 5] {
            let s = star(n);
            let split = crate::split_faces(&s, &every(&s), &at_height(10.0)).unwrap();
            holds(&split, (1, 2 * n, 3 * (n + 1)), 800.0 * n as f64, &format!("{n} walls split"));
            let on_the_line = split.record().vertices.iter().filter(|v| point(v).dist(Vec3::new(0.0, 0.0, 10.0)) < 1e-6).count();
            assert_eq!(on_the_line, 1, "{n} walls: one corner where the cut crosses the line");
            // each half is half the wall it was cut from
            for f in &split.history().unwrap().faces {
                assert!(matches!(f.origins.as_slice(), [FaceOrigin::Face { operand: 0, .. }]), "{f:?}");
            }
            let above = crate::trim_keep(&s, &at_height(5.0), TrimKeep::Side(Vec3::new(20.0, 0.0, 10.0))).unwrap();
            holds(&above, (1, n, 2 * n + 2), 600.0 * n as f64, &format!("{n} walls trimmed"));
        }
    }

    /// Other ways three sheets meet, each turned over and one shell with every vertex it had:
    /// a wall that ends halfway up the line (the line's ends, its middle and two corners a wall:
    /// 9 vertices, 800 + 800 + 400 mm²); two lines that end at one point (three walls, and two
    /// squares on the ground, 40 by 40, that share the first wall's bottom edge: 11 vertices,
    /// 2400 + 3200 mm²); a tube of radius 10 with a wall on its seam (4 vertices,
    /// 2 pi 10 · 20 + 600 mm²).
    #[test]
    fn other_meetings_stay_one_shell_too() {
        let [a, b, _] = [0, 1, 2].map(|k| wall((0.0, 0.0), TIPS[k], 20.0));
        let low = wall((0.0, 0.0), TIPS[2], 10.0);
        let partway = stitch(&[&a, &b, &low], 0.0).unwrap();
        let two_lines = stitch(&[&star(3), &square(0.0, 0.0, 40.0), &square(0.0, -40.0, 40.0)], 0.0).unwrap();
        let circle = vec![Seg2::Arc { center: Vec2::ZERO, radius: 10.0, start: 0.0, sweep: std::f64::consts::TAU }];
        let tube = extrude_sheet(&Plane::XY, &[circle], 0.0, 20.0).unwrap();
        let seam = stitch(&[&tube, &wall((10.0, 0.0), (40.0, 0.0), 20.0)], 0.0).unwrap();
        for (what, body, faces, vertices, area) in [
            ("a wall ending partway", partway, 3, 9, 2000.0),
            ("two lines from one point", two_lines, 5, 11, 5600.0),
            ("a wall on a tube's seam", seam, 2, 4, 400.0 * std::f64::consts::PI + 600.0),
        ] {
            holds(&body, (1, faces, vertices), area, what);
            holds(&reverse_faces(&body, &[]).unwrap(), (1, faces, vertices), area, &format!("{what}, turned over"));
        }
    }

    /// Two squares that touch at a corner alone share that vertex once stitched, 7 for the two,
    /// and are one shell, as three walls on a line are; moved up by 1 they still touch there.
    /// Squares that touch nowhere are two shells of 4 vertices each, as before.
    #[test]
    fn sheets_that_touch_at_a_point_are_one_shell_and_sheets_apart_are_two() {
        let touching = stitch(&[&square(0.0, 0.0, 20.0), &square(-20.0, -20.0, 20.0)], 0.0).unwrap();
        holds(&reverse_faces(&touching, &[]).unwrap(), (1, 2, 7), 800.0, "touching");
        holds(&offset_faces(&touching, &[0, 1], 1.0, 0.01).unwrap(), (1, 2, 7), 800.0, "touching, moved");
        let apart = stitch(&[&square(0.0, 0.0, 20.0), &square(-30.0, -30.0, 20.0)], 0.0).unwrap();
        holds(&reverse_faces(&apart, &[]).unwrap(), (2, 2, 8), 800.0, "apart");
    }

    /// Taking a wall out leaves the others on the line one shell, whichever wall it is: of four
    /// walls, three faces with 8 vertices. Opening the one edge two of three walls share takes one
    /// of them off and leaves the third with the other.
    #[test]
    fn unstitching_leaves_the_other_walls_joined() {
        let s = star(4);
        for tip in TIPS.iter().take(4) {
            let (pieces, rest) = unstitch(&s, &[Vec3::new(0.5 * tip.0, 0.5 * tip.1, 10.0)]).unwrap();
            assert_eq!(pieces.len(), 1);
            holds(&rest.unwrap(), (1, 3, 8), 2400.0, "the walls left");
        }
        let (pieces, rest) = unstitch_edges(&third_onto_a_corner(), &[Vec3::new(0.0, 0.0, 10.0)]).unwrap();
        assert_eq!(pieces.len(), 1);
        holds(&pieces[0], (1, 1, 4), 800.0, "the wall opened off");
        holds(&rest.unwrap(), (1, 2, 6), 1600.0, "the two left");
    }

    /// The round takes two walls that share an edge, and the third wall on the line does not stop
    /// it: walls along x and y rounded by 2 where they meet lose 2 · 20 each and gain a quarter
    /// round of 2 · pi / 2 · 20, and the third wall, which now touches neither, is a shell of its
    /// own. A round on another corner (a fourth wall from the first one's tip, 30 long) leaves the
    /// line as it is: one shell, 10 vertices and two more at the round.
    #[test]
    fn a_round_builds_beside_a_third_wall() {
        let s = third_onto_a_corner();
        let gained = 20.0 * std::f64::consts::PI - 80.0;
        let on_the_line = crate::fillet(&s, &[Vec3::new(0.0, 0.0, 10.0)], 2.0).unwrap();
        holds(&on_the_line, (2, 4, 12), 2400.0 + gained, "rounded on the line");
        let longer = stitch(&[&s, &wall((40.0, 0.0), (40.0, 30.0), 20.0)], 0.0).unwrap();
        holds(&longer, (1, 4, 10), 3000.0, "with a fourth wall");
        let beside = crate::fillet(&longer, &[Vec3::new(40.0, 0.0, 10.0)], 2.0).unwrap();
        holds(&beside, (1, 5, 12), 3000.0 + gained, "rounded beside the line");
        // The curvature-continuous round counts the sheet's open runs before and after: the third
        // wall's own is one more once the round has left the line, and is no opening.
        let smooth = crate::fillet_g2(&s, &[Vec3::new(0.0, 0.0, 10.0)], 2.0).unwrap();
        assert_eq!(counts(&smooth), (2, 4, 12), "a G2 round on the line");
    }

    /// A wall 20 high on a cubic that bows to either side of the line from (0, 0) to `tip`.
    fn bowed(tip: (f64, f64)) -> Body {
        let at = |along: f64, side: f64| Vec2::new(along * tip.0 - side * tip.1, along * tip.1 + side * tip.0);
        let curve = Seg2::Cubic { p0: Vec2::ZERO, p1: at(0.3, 0.1), p2: at(0.7, -0.1), p3: at(1.0, 0.0) };
        extrude_sheet(&Plane::XY, &[vec![curve]], 0.0, 20.0).unwrap()
    }

    /// `body` with the wall under `on` edited: the corner of its net at `corner` moved by `by`.
    fn corner_moved(body: &Body, on: Vec3, corner: Vec3, by: [f64; 3]) -> Body {
        let face = crate::surfaces::nearest_face(body, on).unwrap();
        let net = Solidcore.edit_net(body, face, usize::MAX).unwrap();
        let near = |p: &[f64; 3]| Vec3::new(p[0], p[1], p[2]).dist(corner) < 1e-6;
        let k = net.points.iter().position(near).unwrap_or_else(|| panic!("no corner at {corner:?}: {:?}", net.points));
        let moves = [PointMove { at: [k / net.count[1], k % net.count[1]], by }];
        let field = Solidcore.face_field(body, face, &moves, FieldLocks::default()).unwrap();
        let out = Solidcore.field_face(body, face, &field).unwrap_or_else(|e| panic!("{corner:?} by {by:?}: {e}"));
        let h = out.history().unwrap();
        assert!(h.faces.iter().any(|f| f.origins == [FaceOrigin::Face { operand: 0, face }] && f.change == crate::history::Change::Modified));
        out
    }

    /// The faces that share an edge with the wall under `on`.
    fn beside(body: &Body, on: Vec3) -> Vec<usize> {
        let face = crate::surfaces::nearest_face(body, on).unwrap();
        let uses = body.record().edges.iter().filter(|e| e.uses.iter().any(|u| u.face as usize == face)).flat_map(|e| &e.uses);
        uses.map(|u| u.face as usize).filter(|f| *f != face).collect()
    }

    /// Edit Face takes a flat wall that ends on a line two or three bowed walls end on, each held
    /// to the others by the line's ends or by an edge there. The free top corner raised by 5 makes the
    /// wall (20 + 25) / 2 high on average: 40 · 2.5 = 100 mm² more, every vertex still shared. The corner
    /// on the line raised by 5 does the same to the area and leaves the line's top: one vertex more, the
    /// line's foot still shared, so still one shell. The bowed walls held by the ends alone stay, as no
    /// bowed edge runs on to the corner. One that shares its edge on the line with the flat wall (of four
    /// walls, two and two do) goes with it, as in any two walls stitched along an edge: the first point of
    /// its cubic top C rises by 5, so it gains the integral of 5 (1 - t)³ |C'(t)|.
    #[test]
    fn an_edited_wall_leaves_bowed_walls_only_where_its_corner_moves() {
        let flat = wall((0.0, 0.0), TIPS[0], 20.0);
        let on = Vec3::new(20.0, 0.0, 10.0);
        let pair = stitch(&[&bowed(TIPS[1]), &bowed(TIPS[2])], 0.0).unwrap();
        let three = stitch(&[&pair, &flat], 0.0).unwrap();
        let four = stitch(&[&three, &bowed(TIPS[3])], 0.0).unwrap();
        // The same for each bowed wall, which are one curve turned: C' = 3 (0.3, 0.1), 3 (0.4, -0.2), 3 (0.3, 0.1) as a
        // quadratic Bézier, in walls' lengths of 40.
        let speed = |t: f64| {
            let [a, b, c] = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
            let (along, side) = (0.3 * (a + c) + 0.4 * b, 0.1 * (a + c) - 0.2 * b);
            120.0 * (along * along + side * side).sqrt()
        };
        let raised =
            (0..4000).map(|i| (f64::from(i) + 0.5) / 4000.0).map(|t| 5.0 * (1.0 - t) * (1.0 - t) * (1.0 - t) * speed(t)).sum::<f64>() / 4000.0;
        for (n, body) in [(3, three), (4, four)] {
            assert_eq!(counts(&body), (1, n, 2 * n + 2), "{n} walls");
            let area = measure(&body).unwrap().area;
            let free = corner_moved(&body, on, Vec3::new(40.0, 0.0, 20.0), [0.0, 0.0, 5.0]);
            holds(&free, (1, n, 2 * n + 2), area + 100.0, &format!("{n} walls, the free corner raised"));
            let line = corner_moved(&body, on, Vec3::new(0.0, 0.0, 20.0), [0.0, 0.0, 5.0]);
            let with_it = beside(&body, on).len();
            assert!(with_it <= 1, "{n} walls: {with_it} share an edge with the flat one");
            holds(&line, (1, n, 2 * n + 3), area + 100.0 + with_it as f64 * raised, &format!("{n} walls, the corner on the line raised"));
        }
    }

    /// Flat walls follow a corner that stays in their planes and stay where they are when it
    /// leaves them. A wall's corner on the line raised by 5 takes the other two along: three walls of
    /// 40 · (20 + 25) / 2 = 900 mm². The one of the three that shares no edge moved 5 back along itself
    /// alone, its corner is in no other wall's plane: that wall is 20 · (40 + 35) / 2 = 750 mm², the
    /// other two as they were, and the line's top has a second vertex. One that shares its edge there
    /// can't be, as in any two walls stitched along an edge.
    #[test]
    fn flat_walls_follow_an_edited_corner_in_their_planes() {
        let s = third_onto_a_corner();
        let corner = Vec3::new(0.0, 0.0, 20.0);
        let mut alone = 0;
        for tip in TIPS.iter().take(3) {
            let on = Vec3::new(0.5 * tip.0, 0.5 * tip.1, 10.0);
            let raised = corner_moved(&s, on, corner, [0.0, 0.0, 5.0]);
            holds(&raised, (1, 3, 8), 2700.0, "the corner raised");
            if beside(&s, on).is_empty() {
                alone += 1;
                let back = corner_moved(&s, on, corner, [tip.0 / 8.0, tip.1 / 8.0, 0.0]);
                holds(&back, (1, 3, 9), 2350.0, "the corner moved along its wall");
            }
        }
        assert_eq!(alone, 1, "two of the three share the edge on the line");
    }

    /// Untrimmed in place, a wall that is its whole surface comes back as it was, on the corners
    /// it had: n walls, 2 n + 2 vertices, whichever wall it is.
    #[test]
    fn a_wall_untrimmed_in_place_stays_joined() {
        for n in [3, 4, 5] {
            let s = star(n);
            for f in every(&s) {
                let out = crate::untrim(&s, f, crate::UntrimHoles::All, UntrimOuter::Span, true).unwrap();
                holds(&out, (1, n, 2 * n + 2), 800.0 * n as f64, &format!("{n} walls, wall {f} untrimmed"));
            }
        }
    }

    /// A loop that is one vertex (a cone's tip, a pole) holds a sheet as an edge's end does: of two
    /// squares apart, the first given the second's corner as such a loop is one shell with it and
    /// the corner holds the two; with the loop on a copy of the corner, the two share it again.
    #[test]
    fn a_loop_of_one_vertex_holds_a_sheet_too() {
        let (mut parts, _) = Parts::joined(&[square(0.0, 0.0, 20.0).record(), square(-30.0, -30.0, 20.0).record()]).unwrap();
        let corner = parts.edges[4].vertices[0];
        parts.faces[0].0.loops.push(b::Loop::Vertex { vertex: corner });
        assert_eq!(parts.sheets().unwrap().len(), 2);
        assert_eq!(parts.shells().unwrap().len(), 1);
        let r = parts.canonical().unwrap().brep;
        let two = vec![BTreeSet::from([0]), BTreeSet::from([1])];
        assert_eq!(held_corners(&r), BTreeSet::from([two.clone()]));
        // the tip on a copy of its own, at the same point, is shared again
        let copy = u32::try_from(parts.vertices.len()).unwrap();
        parts.vertices.push(parts.vertices[corner as usize].clone());
        *parts.faces[0].0.loops.last_mut().unwrap() = b::Loop::Vertex { vertex: copy };
        assert_eq!(parts.shells().unwrap().len(), 2);
        assert!(share(&mut parts, &[two]).unwrap());
        assert_eq!(parts.shells().unwrap().len(), 1);
    }

    /// Solids and ordinary sheets have nothing to share again and nothing to take apart, and
    /// their shells are their sheets: a box, a sheet of two walls, a box open at the top, and two
    /// squares apart.
    #[test]
    fn solids_and_ordinary_sheets_are_left_alone() {
        let cube = box_solid(Vec3::ZERO, Vec3::new(20.0, 20.0, 20.0)).unwrap();
        let top = crate::surfaces::nearest_face(&cube, Vec3::new(10.0, 10.0, 20.0)).unwrap();
        let open = crate::surfaces::remove_faces(&cube, &[top]).unwrap();
        let bend = stitch(&[&wall((0.0, 0.0), TIPS[0], 20.0), &wall((0.0, 0.0), TIPS[1], 20.0)], 0.0).unwrap();
        let two = stitch(&[&square(0.0, 0.0, 20.0), &square(-30.0, -30.0, 20.0)], 0.0).unwrap();
        for (what, body) in [("a box", cube), ("an open box", open), ("two walls", bend), ("two squares", two)] {
            assert!(held_corners(body.record()).is_empty(), "{what}");
            assert!(apart(&body).unwrap().is_none(), "{what}");
            let parts = parts_of(&body).unwrap();
            assert_eq!(parts.shells().unwrap(), parts.sheets().unwrap(), "{what}");
        }
    }

    /// A closed box and a square that share a corner stay two shells, the box's its own: it bounds
    /// a region. The box open at the top and the square are one.
    #[test]
    fn a_closed_shell_stays_its_own_whatever_touches_it() {
        let cube = box_solid(Vec3::ZERO, Vec3::new(20.0, 20.0, 20.0)).unwrap();
        let top = crate::surfaces::nearest_face(&cube, Vec3::new(10.0, 10.0, 20.0)).unwrap();
        let open = crate::surfaces::remove_faces(&cube, &[top]).unwrap();
        let beside = square(-20.0, -20.0, 20.0);
        for (what, body, shells) in [("closed", &cube, 2), ("open", &open, 1)] {
            let (mut parts, _) = Parts::joined(&[body.record(), beside.record()]).unwrap();
            let at_origin: Vec<u32> = (0u32..).zip(&parts.vertices).filter(|(_, v)| point(v).dist(Vec3::ZERO) < 1e-9).map(|(i, _)| i).collect();
            let [kept, other] = at_origin.as_slice() else { panic!("{what}: {at_origin:?}") };
            for v in parts.edges.iter_mut().flat_map(|e| e.vertices.iter_mut()).filter(|v| **v == *other) {
                *v = *kept;
            }
            assert_eq!(parts.sheets().unwrap().len(), 2, "{what}");
            assert_eq!(parts.shells().unwrap().len(), shells, "{what}");
        }
    }

    /// Taken apart, three walls on a line are two shells (the pair that shares the edge, and the
    /// third on two corners of its own, 10 vertices in all), the faces and edges the ones named.
    #[test]
    fn apart_gives_each_sheet_its_own_corners() {
        let s = star(3);
        let two = apart(&s).unwrap().unwrap();
        assert_eq!(counts(&two.body), (2, 3, 10));
        let (before, after) = (s.record(), two.body.record());
        for (now, was) in after.faces.iter().zip(&two.faces) {
            assert_eq!(format!("{:?}", now.surface), format!("{:?}", before.faces[*was].surface));
        }
        for (now, was) in after.edges.iter().zip(&two.edges) {
            assert_eq!(format!("{:?}", now.curve), format!("{:?}", before.edges[*was].curve));
        }
        let own = solidcraft_smlib::history::Order::default();
        assert_eq!(two.order_after(two.order_before(own)).faces, vec![0, 1, 2], "there and back");
    }
}
