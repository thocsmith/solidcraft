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
//!   caller is told where it left the body ([`ExtendNote::SidePastItsSheet`]). The same where the body
//!   turns away from the sheet by more than a side follows (84°: a plate's edge turned down). Where
//!   it turns toward the sheet as sharply (a wall standing on the plate), or the side meets the body
//!   again farther on, the sheet would run through the body: refused, saying where ([`Keeping::notes`]).
//! - Of several bodies a side lies on, it is kept on the one that carries it furthest, whatever their
//!   order ([`furthest`]). Where two carry it as far, on different ways, there is no telling which is
//!   meant: refused.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use cad_geom::vector::{cross, direction_cosine, directions_aligned, length_and_unit};
use solidcore_record::Vec3;
use solidcore_record::brep::Brep;
use solidcraft_geom::prelude::*;
use solidcraft_kernel_api::op_values::{ExtendNote, SideMeets};

use crate::body::Body;
use crate::distance::{Members, point_closest};
use crate::native::smlib_operand_ordered;
use crate::surface_extend::{CROSSING_COS, edge_middle, failed, growing_edges, next_to, off_seams, on_tolerance, picked_edges, was_stopped};
use crate::surface_extend_beside::{TOUCH, lies_on, new_sides, points, vertex};
use crate::{KernelError, Result};

/// The most bodies and faces the sides of one extension are kept on.
pub const MAX_SIDE_SHEETS: usize = 64;

/// Points read along a side, and along an edge of the extension's new border.
const START_POINTS: usize = 63;

/// The most edges one side goes on by that are read for what is said of it.
const MAX_FOLLOWED: usize = 256;

/// The cosine of the largest angle a side turns by where it goes on (84 degrees): the one the walk
/// that carries it on follows (`LEAST_TURN_COS` of solidcore's `trim_extend/beside.rs`).
const LEAST_TURN_COS: f64 = 0.1;

/// How far a side is followed to tell which of two bodies carries it further, in sizes of the largest
/// body: past that they carry it as far.
const FURTHEST_REACH: f64 = 4.0;

/// Two ways are as long where the shorter is more than this share of the longer: lengths are added
/// up from chords.
const AS_FAR: f64 = 0.99;

/// Steps from a side to a sheet's edges and back, to find where the two meet.
const MEETING_STEPS: usize = 64;

/// How far into the extended sheet, as a share of the smaller body's size, is asked on which side of
/// it a face lies.
const INWARD: f64 = 1e-3;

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
    /// Its middle, a point of it next to its end at that edge, and that end.
    middle: Vec3,
    next: Vec3,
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
            && !directions_aligned(n.into(), m.into(), CROSSING_COS, true)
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

/// How side `side` of face `f` of `body`, which ends at `corner`, meets `sheet`, `tol` apart at most.
fn meets(body: &Body, f: usize, side: usize, corner: Vec3, sheet: &Body, tol: f64) -> Result<SideMeets> {
    Ok(if !lies_on(body, side, corner, sheet, tol)? {
        SideMeets::Not
    } else if crosses(body, f, side, corner, sheet, tol)? {
        SideMeets::Crossing
    } else {
        SideMeets::Along
    })
}

/// How the sides of `body` that [`crate::extend_surface_keeping`], extending it past its edges at
/// `at`, could keep on `sheet` (or its face `face`) meet it: the one that meets it best.
///
/// # Errors
/// The edges can't be picked, a face the sheet does not have, or the kernel's.
pub fn side_meets(body: &Body, at: &[Vec3], sheet: &Body, face: Option<usize>) -> Result<SideMeets> {
    if body.is_mesh() || sheet.is_mesh() || crate::apart(body, sheet)? {
        return Ok(SideMeets::Not);
    }
    let taken = taken_sheets(&[(sheet, face)])?;
    let r = body.record();
    let mut best = SideMeets::Not;
    for (f, _, side, corner) in free_sides(body, r, &growing_at(body, at)?)? {
        for sheet in &taken {
            best = best.max(meets(body, f, side, corner, sheet, touching(body, sheet))?);
        }
    }
    Ok(best)
}

/// The edges each face of `body` grows past, extended past its edges at `at`.
fn growing_at(body: &Body, at: &[Vec3]) -> Result<BTreeMap<usize, BTreeSet<usize>>> {
    let r = body.record();
    growing_edges(body, r, &picked_edges(r, body.size(), &off_seams(r, body.size(), at)?)?)
}

/// Whether a side of `body`, extended past its edges at `at`, is shared with a face of `body` that
/// does not grow, on which [`crate::extend_surface_keeping`] keeps it.
///
/// # Errors
/// The edges can't be picked.
pub fn side_on_own_face(body: &Body, at: &[Vec3]) -> Result<bool> {
    if body.is_mesh() || body.face_count() < 2 {
        return Ok(false);
    }
    Ok(!own_sides(body, body.record(), &growing_at(body, at)?)?.is_empty())
}

/// The sides beside the growing edges `grow` of `body` that a growing face shares with one that does
/// not grow: each growing edge, its side, their corner and that other face.
fn own_sides(body: &Body, r: &Brep, grow: &BTreeMap<usize, BTreeSet<usize>>) -> Result<Vec<(usize, usize, Vec3, usize)>> {
    let mut out = Vec::new();
    for (&f, edges) in grow {
        for &e in edges {
            for (side, v) in next_to(r, f, e)? {
                let Some([a, b]) = r.edges.get(side).map(|s| s.uses.as_slice()) else { continue };
                let other = [a.face, b.face].into_iter().map(|g| g as usize).find(|g| *g != f && !grow.contains_key(g));
                if let Some(g) = other {
                    out.push((e, side, vertex(body, v)?, g));
                }
            }
        }
    }
    Ok(out)
}

/// The first two of `sheets` that carry a side of `body`, extended past its edges at `at`, as far as
/// each other on different ways, and where the side ends that lies on both: there is no telling which
/// of them it is to be kept on ([`furthest`]). `None` where every side has one to be kept on.
///
/// # Errors
/// The edges can't be picked, a face a sheet does not have, or the kernel's.
pub fn side_between(body: &Body, at: &[Vec3], sheets: &[(&Body, Option<usize>)]) -> Result<Option<(usize, usize, Vec3)>> {
    let named = taken_sheets(sheets)?;
    for side in free_sides(body, body.record(), &growing_at(body, at)?)? {
        if let Choice::Between(a, b) = furthest(body, side, &named, &lying_on(body, side, &named)?)? {
            return Ok(Some((a, b, side.3)));
        }
    }
    Ok(None)
}

/// Those of `named` that the side `side` ([`free_sides`]) of `body` can be kept on, and how near it
/// lies to each.
fn lying_on(body: &Body, (f, _, side, corner): (usize, usize, usize, Vec3), named: &[Body]) -> Result<Vec<(usize, f64)>> {
    let mut on = Vec::new();
    for (i, sheet) in named.iter().enumerate() {
        let within = touching(body, sheet);
        if meets(body, f, side, corner, sheet, within)? == SideMeets::Crossing {
            on.push((i, within));
        }
    }
    Ok(on)
}

/// Which of the bodies a side lies on it is kept on.
enum Choice {
    /// It lies on none.
    None,
    One(usize, f64),
    /// These two carry it as far, on different ways.
    Between(usize, usize),
}

/// Which of `on` ([`lying_on`]) the side `side` ([`free_sides`]) of `body` is kept on: the body that
/// carries it furthest before it ends. That does not depend on their order, nor on how far the
/// surface is extended. Two that carry it as far along one way are as good as each other.
fn furthest(body: &Body, (f, edge, side, _): (usize, usize, usize, Vec3), named: &[Body], on: &[(usize, f64)]) -> Result<Choice> {
    match on {
        [] => return Ok(Choice::None),
        [(i, within)] => return Ok(Choice::One(*i, *within)),
        _ => {}
    }
    let r = body.record();
    let alone = if body.face_count() == 1 { body.clone() } else { crate::surfaces::taken(body, r, &[(f, false)])? };
    let sheet = smlib_operand_ordered(&alone)?.0;
    let as_array = |p: Vec3| [p.x, p.y, p.z];
    let (at, beside) = (as_array(edge_middle(r, edge)?), as_array(edge_middle(r, side)?));
    let sizes = on.iter().filter_map(|(i, _)| named.get(*i)).map(Body::size);
    let reach = FURTHEST_REACH * sizes.fold(body.size(), f64::max);
    let mut ways: Vec<(usize, f64, f64, Vec<Vec3>)> = Vec::with_capacity(on.len());
    for &(i, within) in on {
        let Some(body_on) = named.get(i) else { continue };
        let on = smlib_operand_ordered(body_on)?.0;
        let (length, along) = match sheet.side_carried(at, (beside, &*on, within), within, reach) {
            Ok(found) => found,
            // one it can't be followed over carries it nowhere
            Err(e) => {
                let e = failed("side", e);
                if was_stopped(&e) {
                    return Err(e);
                }
                (0.0, Vec::new())
            }
        };
        ways.push((i, within, length.min(reach), along.into_iter().map(Vec3::from).collect()));
    }
    let Some((best, within, length, _)) = ways.iter().max_by(|a, b| a.2.total_cmp(&b.2)) else { return Ok(Choice::None) };
    for (i, near, other, along) in &ways {
        if i == best || *other < AS_FAR * length {
            continue;
        }
        // on the extended surface and on the best's body too, it is the same way
        let near = 10.0 * within.max(*near);
        let same = !along.is_empty() && named.get(*best).is_some_and(|b| along.iter().all(|p| b.face_at(*p, near).is_some()));
        if !same {
            return Ok(Choice::Between(*best.min(i), *best.max(i)));
        }
    }
    Ok(Choice::One(*best, *within))
}

impl Keeping {
    /// The sides of `body`, extended past its edges `picked`, that lie on one of `sheets` (of
    /// several, the one that carries it [`furthest`]), or on a face of `body` beside them that does
    /// not grow; and, all the others that a plane cut, their planes. With `sheets` as bodies, for
    /// [`Keeping::notes`].
    ///
    /// # Errors
    /// One of `sheets` that no side lies on, or two between which there is no choosing.
    pub(crate) fn of(body: &Body, picked: &[(usize, usize)], sheets: &[(&Body, Option<usize>)]) -> Result<(Self, Vec<Body>)> {
        let r = body.record();
        let named = taken_sheets(sheets)?;
        let grow = growing_edges(body, r, picked)?;
        let mut keep = Self { planes: Some((10.0 * body.tolerance()).max(TOUCH * body.size())), ..Self::default() };
        for sheet in &named {
            keep.sheets.push(smlib_operand_ordered(sheet)?.0);
        }
        let mut used = vec![false; named.len()];
        for found in free_sides(body, r, &grow)? {
            let on = lying_on(body, found, &named)?;
            for (i, _) in &on {
                if let Some(used) = used.get_mut(*i) {
                    *used = true;
                }
            }
            let (_, edge, side, corner) = found;
            match furthest(body, found, &named, &on)? {
                Choice::None => {}
                Choice::One(sheet, within) => {
                    keep.sides.push(Side { edge, middle: edge_middle(r, side)?, next: beside_end(body, side, corner)?, corner, sheet, within });
                }
                Choice::Between(a, b) => {
                    return Err(KernelError::Invalid(format!(
                        "the side that ends at {corner} lies on numbers {} and {} of the bodies to keep the sides on, which carry it on as far on different ways (give one of them)",
                        a + 1,
                        b + 1
                    )));
                }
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
        for (edge, side, corner, g) in own_sides(body, r, grow)? {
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
            let next = beside_end(body, side, corner)?;
            self.sides.push(Side { edge, middle: edge_middle(r, side)?, next, corner, sheet, within: touching(body, body) });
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
    /// `named`): each side that runs on past where its body ends or turns away.
    ///
    /// # Errors
    /// A side past which `after` runs through its body: the body turns toward it, or is met again.
    pub(crate) fn notes(&self, before: &Body, after: &Body, named: &[Body]) -> Result<Vec<ExtendNote>> {
        let mut out = Vec::new();
        for s in &self.sides {
            // the faces of its own sheet are sewn to it, and that is checked there
            let Some(sheet) = named.get(s.sheet) else { continue };
            out.extend(Past { s, after, sheet, edges: (0..sheet.edge_count()).collect() }.read(&new_stretch(before, after, s, sheet)?)?);
        }
        Ok(out)
    }
}

/// The point of side `side` of `body` nearest its end `corner`, of those read along it.
fn beside_end(body: &Body, side: usize, corner: Vec3) -> Result<Vec3> {
    let along = points(body, side, START_POINTS)?;
    let near = along.into_iter().min_by(|a, b| a.dist(corner).total_cmp(&b.dist(corner)));
    near.ok_or_else(|| failed("side", "no points along a side"))
}

/// The new stretch of side `s`, read against the body `sheet` it is kept on.
struct Past<'a> {
    s: &'a Side,
    after: &'a Body,
    sheet: &'a Body,
    /// All of the body's edges.
    edges: Vec<usize>,
}

impl Past<'_> {
    /// What is said of the points `stretch` along the side, from its corner on, each with its edge of
    /// the extended sheet: nothing where they are all on the body.
    fn read(&self, stretch: &[(usize, Vec3)]) -> Result<Option<ExtendNote>> {
        let within = self.s.within;
        let faces = all_faces(self.sheet);
        let mut off = Vec::with_capacity(stretch.len());
        for (_, p) in stretch {
            off.push(point_closest(*p, self.sheet, Members::Faces(&faces))?.map_or(0.0, |c| c.distance));
        }
        // the new side's own curve is traced to within the body's tolerance of it
        let away = |i: usize| off.get(i).is_some_and(|d| *d > within);
        let mut on: Vec<Vec3> = vec![self.s.next];
        let mut left: Option<(Vec3, bool)> = None;
        let mut gap = false;
        let mut far: Option<(Vec3, f64)> = None;
        for (i, ((edge, p), by)) in stretch.iter().zip(&off).enumerate() {
            let before = i.checked_sub(1);
            let was_away = before.is_some_and(away);
            let next = stretch.get(i + 1).filter(|_| away(i + 1));
            let along = || match (before.and_then(|b| stretch.get(b)), next) {
                (Some((_, a)), Some((_, z))) => *z - *a,
                _ => Vec3::ZERO,
            };
            if !away(i) {
                if left.is_some() {
                    // back on it: along it, or through it
                    if was_away && next.is_some() && self.runs_across(*p, along())? {
                        return Err(through(*p));
                    }
                    gap |= !was_away || next.is_some();
                }
                on.push(*p);
                continue;
            }
            if !was_away {
                let Some(from) = self.meeting(*edge, *p, Members::Edges(&self.edges))? else {
                    return Err(KernelError::Invalid(format!(
                        "a side can't be kept on the body it lies on: at {p} it is {by:.4} mm off it, and it left it at none of its edges"
                    )));
                };
                let turns = self.turns_at(*edge, from, &on, gap)?;
                left.get_or_insert((from, turns));
            } else if let (Some(b), Some(_)) = (before, next)
                && off.get(b).is_some_and(|d| d >= by)
                && off.get(i + 1).is_some_and(|d| d >= by)
                && let Some(met) = self.meeting(*edge, *p, Members::Faces(&faces))?
                && self.runs_across(met, along())?
            {
                return Err(through(met));
            }
            if far.is_none_or(|(_, most)| *by > most) {
                far = Some((*p, *by));
            }
        }
        let (Some((from, turns)), Some((at, by))) = (left, far) else { return Ok(None) };
        Ok(Some(ExtendNote::SidePastItsSheet { sheet: self.s.sheet, from, turns, gap, at, by }))
    }

    /// Where the extended sheet's edge `edge` meets the body's faces or edges `to` near `p`: from the
    /// one to the nearest point of the other and back until the two are one point. `None` where they
    /// come to rest apart.
    fn meeting(&self, edge: usize, p: Vec3, to: Members) -> Result<Option<Vec3>> {
        let mut at = p;
        for _ in 0..MEETING_STEPS {
            let Some(foot) = point_closest(at, self.sheet, to)? else { return Ok(None) };
            if foot.distance <= 0.1 * self.s.within {
                return Ok(Some(foot.to));
            }
            let Some(back) = point_closest(foot.to, self.after, Members::Edges(&[edge]))? else { return Ok(None) };
            at = back.to;
        }
        let last = point_closest(at, self.sheet, to)?;
        Ok(last.filter(|c| c.distance <= self.s.within).map(|c| c.to))
    }

    /// Whether a side running `along` at `p`, on the body, crosses it there by more than a degree.
    fn runs_across(&self, p: Vec3, along: Vec3) -> Result<bool> {
        let least = (1.0 - CROSSING_COS * CROSSING_COS).sqrt();
        for (f, _) in self.sheet.faces_within(p, 2.0 * self.s.within)? {
            if let Some(n) = self.sheet.face_normal_at(f, p)?
                && direction_cosine(n.into(), along.into(), 0.0).is_some_and(|cos| cos.abs() > least)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the body goes on at `at`, where the side, its last points on the body `on`, leaves it by
    /// the extended sheet's edge `edge`: other faces than the one it came by start there. `gap`: the
    /// side has crossed a gap in the body before.
    ///
    /// # Errors
    /// One of those faces lies on the extended sheet's side: that sheet runs through it.
    fn turns_at(&self, edge: usize, at: Vec3, on: &[Vec3], gap: bool) -> Result<bool> {
        let within = self.s.within;
        let came_by = on.iter().rev().find(|p| p.dist(at) > 100.0 * within).unwrap_or(&self.s.next);
        let came: Vec<usize> = self.sheet.faces_within(*came_by, within)?.into_iter().map(|(f, _)| f).collect();
        let others: Vec<usize> = self.sheet.faces_within(at, 2.0 * within)?.into_iter().map(|(f, _)| f).filter(|f| !came.contains(f)).collect();
        if others.is_empty() {
            return Ok(false);
        }
        // a point of the extended sheet beside the side there
        let Some(f) = self.after.record().edges.get(edge).and_then(|e| e.uses.first()).map(|u| u.face as usize) else { return Ok(true) };
        let deep = (INWARD * self.after.size().min(self.sheet.size())).max(100.0 * within);
        let across = self.after.face_normal_at(f, at)?.and_then(|n| length_and_unit(cross(n.into(), (at - *came_by).into())));
        let Some(across) = across.map(|(_, unit)| Vec3::from(unit)) else { return Ok(true) };
        let mut inside: Option<(f64, Vec3)> = None;
        for p in [at + across * deep, at - across * deep] {
            if let Some(foot) = point_closest(p, self.after, Members::Faces(&[f]))?
                && inside.is_none_or(|(d, _)| foot.distance < d)
            {
                inside = Some((foot.distance, foot.to));
            }
        }
        let Some((_, inside)) = inside else { return Ok(true) };
        let r = self.sheet.record();
        for g in others {
            // its nearest point is on the edge it turns by where it turns away, inside it where it
            // turns toward the extended sheet
            let Some(foot) = point_closest(inside, self.sheet, Members::Faces(&[g]))? else { continue };
            let shared = r.edges.iter().enumerate().filter(|(_, e)| {
                let of = |f: usize| e.uses.iter().any(|u| u.face as usize == f);
                of(g) && came.iter().any(|c| of(*c))
            });
            let shared: Vec<usize> = shared.map(|(i, _)| i).collect();
            let deeper = if shared.is_empty() {
                foot.to.dist(at)
            } else {
                point_closest(foot.to, self.sheet, Members::Edges(&shared))?.map_or(0.0, |c| c.distance)
            };
            if deeper > 0.01 * deep {
                let after_gap = if gap { ", behind a gap the side crosses," } else { "" };
                return Err(KernelError::Invalid(format!(
                    "a side can't be kept on the body it lies on: at {at}{after_gap} that body turns toward the extended surface more sharply than a side follows, and the surface would run through it (extend it up to there)"
                )));
            }
        }
        Ok(true)
    }
}

/// The refusal of a side that has left its body and runs through it at `p`.
fn through(p: Vec3) -> KernelError {
    KernelError::Invalid(format!(
        "a side can't be kept on the body it lies on: past the end of that body's face the side meets the body again and runs through it at {p} (extend the surface up to there)"
    ))
}

fn all_faces(b: &Body) -> Vec<usize> {
    (0..b.face_count()).collect()
}

/// Points along the new stretch of side `s`, from `before`'s corner to `after`'s new edge, in that
/// order, each with its edge of `after`: along the edge that leaves the corner ([`new_sides`]), and from
/// its end along each further edge that starts on `sheet`, as long as the side is on it (it
/// turned with the sheet there). The extension's new edge is none of them, though it can start on
/// the sheet too (it was extended up to a wall that stands on it): it ends where another side does,
/// or turns by more than a side follows.
fn new_stretch(before: &Body, after: &Body, s: &Side, sheet: &Body) -> Result<Vec<(usize, Vec3)>> {
    let mut out: Vec<(usize, Vec3)> = Vec::new();
    let mut read = BTreeSet::new();
    let mut end = None;
    for (i, far) in new_sides(before, after, s.corner, s.within)? {
        let new = toward(after, i, far)?.into_iter().filter(|p| before.face_at(*p, s.within).is_none());
        out.extend(new.map(|p| (i, p)));
        read.insert(i);
        end = Some(far);
    }
    let r = after.record();
    let others = other_ends(before, after, &read, s.within)?;
    while let Some(at) = end.take() {
        if read.len() > MAX_FOLLOWED || out.iter().any(|(_, p)| sheet.face_at(*p, s.within).is_none()) {
            break;
        }
        for (i, e) in r.edges.iter().enumerate() {
            let [a, z] = [vertex(after, e.vertices[0])?, vertex(after, e.vertices[1])?];
            let far = if a.dist(at) <= s.within {
                z
            } else if z.dist(at) <= s.within {
                a
            } else {
                continue;
            };
            if read.contains(&i) || before.face_at(far, s.within).is_some() {
                continue;
            }
            if others.iter().any(|p| p.dist(far) <= s.within) {
                continue;
            }
            let along = toward(after, i, far)?;
            if along.first().is_none_or(|p| sheet.face_at(*p, s.within).is_none()) {
                continue;
            }
            let came = out.iter().rev().map(|(_, p)| *p).find(|p| p.dist(at) > s.within);
            let goes = along.iter().copied().find(|p| p.dist(at) > s.within);
            let turn = came.zip(goes).and_then(|(came, goes)| direction_cosine((at - came).into(), (goes - at).into(), 0.0));
            if turn.is_some_and(|cos| cos <= LEAST_TURN_COS) {
                continue;
            }
            read.insert(i);
            out.extend(along.into_iter().map(|p| (i, p)));
            end = Some(far);
            break;
        }
    }
    Ok(out)
}

/// Where the sides of `after` that start on `before` end off it, but for the edges in `read`.
fn other_ends(before: &Body, after: &Body, read: &BTreeSet<usize>, tol: f64) -> Result<Vec<Vec3>> {
    let mut out = Vec::new();
    for (_, e) in after.record().edges.iter().enumerate().filter(|(i, _)| !read.contains(i)) {
        let [a, z] = [vertex(after, e.vertices[0])?, vertex(after, e.vertices[1])?];
        match (before.face_at(a, tol), before.face_at(z, tol)) {
            (None, Some(_)) => out.push(a),
            (Some(_), None) => out.push(z),
            _ => {}
        }
    }
    Ok(out)
}

/// Points along edge `e` of `b` toward its end `far`, that end the last.
fn toward(b: &Body, e: usize, far: Vec3) -> Result<Vec<Vec3>> {
    let mut along = points(b, e, START_POINTS)?;
    if let (Some(first), Some(last)) = (along.first(), along.last())
        && first.dist(far) < last.dist(far)
    {
        along.reverse();
    }
    along.push(far);
    Ok(along)
}

#[cfg(test)]
#[path = "surface_extend_keeping_tests.rs"]
mod tests;
