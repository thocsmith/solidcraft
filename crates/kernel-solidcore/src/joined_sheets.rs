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
//! A solid, and a surface body whose sheets share no corner, has nothing for either to do: its
//! record is returned untouched.

use std::collections::{BTreeMap, BTreeSet};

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
    fn history(&self, h: &History) -> Option<History> {
        let faces = self.faces.iter().map(|f| h.faces.get(*f).cloned()).collect::<Option<Vec<_>>>()?;
        let edges = self
            .edges
            .iter()
            .zip(crate::history::edge_faces(self.body.kernel_record()))
            .map(|(e, faces)| Some(EdgeProv { faces, origins: h.edges.get(*e)?.origins.clone() }))
            .collect::<Option<Vec<_>>>()?;
        Some(History { operands: h.operands, faces, edges })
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
    if !has_open_edge(body.kernel_record()) {
        return Ok(None);
    }
    let mut parts = parts_of(body)?;
    let sheets = parts.sheets()?;
    if parts.shells()?.len() == sheets.len() {
        return Ok(None);
    }
    // The first sheet at a vertex keeps it, every other sheet there takes a copy.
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
    let mut parts = parts_of(out)?;
    let mut up: Vec<usize> = (0..parts.vertices.len()).collect();
    for (operand, fans) in &held {
        // Each corner of what the fans became, with the fan it is of.
        let mut corners: BTreeSet<(u32, usize)> = BTreeSet::new();
        for (fan, faces) in fans.iter().enumerate() {
            for f in faces.iter().filter_map(|f| became.get(&(*operand, *f))).flatten() {
                let (face, _) = parts.faces.get(*f).ok_or_else(|| reference("a face"))?;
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
        return Ok(None);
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
    Rebuilt::of(parts.canonical()?).map(Some)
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
    // of a use to the start of the next use round its loop; the corners so joined are a fan.
    let mut fan: Vec<usize> = (0..2 * r.edges.len()).collect();
    let mut corners: Vec<(u32, usize, usize)> = Vec::new();
    for (f, face) in r.faces.iter().enumerate() {
        if !open.contains(&root(&mut sheet, f)) {
            continue;
        }
        for l in &face.loops {
            let b::Loop::Edges { edges } = l else { continue };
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

/// `sets` with those that share a member made one.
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
    out
}

#[cfg(test)]
mod tests {
    use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2};

    use super::*;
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

    fn at_height(z: f64) -> SplitTool {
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
