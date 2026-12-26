//! The moved side of a one-sided thicken as its faces close (tangency-labs/solidcraft#32961):
//! which edge lies between which faces and ends at which corner, once faces and edges that
//! closed on the way to the distance are taken away and the faces round them meet.
//!
//! S2 solves the corners at one distance from the sheet's own edges: right while each edge has
//! some length left. When an edge has closed, the two faces at its ends have met, and past that
//! distance they share an edge the sheet never had. The [`Front`] is the sheet's edges and
//! corners with that taken in, one closing at a time in the order of distance, as the moved faces
//! meet it:
//!
//! - **A face closes** when no more than two of its edges are left ([`Front::lose`]). With two,
//!   it has become a line: the faces across them share an edge there now ([`FrontEdge::source`]
//!   `None`). With none, it has become a point: one corner of the faces round it.
//! - **An edge closes** in faces that stay ([`Front::flip`]): the faces at its two ends share an
//!   edge now, from the corner on one side of it to the corner on the other.
//! - **A face closes at the sheet's rim** (one of the two edges left is free, or borders such a
//!   face; or none is left, some were free, and it had one neighbour): there is no face on its
//!   far side to meet. It stays in `Σ`, turned over, and its neighbour ends where its offset
//!   crosses it.
//!
//! Everything else (a corner of more than three edges beside an edge that closes, a corner at the
//! rim that a third face reaches, a loop inside a face closing, a line whose sides are not one
//! straight edge each) has no one answer here and is refused in words
//! ([`NO_MEETING`]); the caller keeps the faces apart.
//!
//! **When an edge closes.** Its length is read at two distances: where the last closing left it,
//! and at the distance asked, and it closes where the line through the two is 0. That is exact
//! where its ends move in proportion to the distance:
//!
//! - a corner of the sheet itself does between planes and along the arcs of a cylinder, from its
//!   own place;
//! - a corner made by a closing between planes is solved at both distances from what meets there
//!   ([`Front::solved`]): three faces in their common point, and at the rim each face's own free
//!   edge on the other face. Those two points are one only where the free edges are square to the
//!   faces' common line; an edge between the two faces is read to both;
//! - any other made corner (a curved face, more than three faces) is followed from where it was
//!   made to where S2 solves it: a reading for a curved face, not exact.
//!
//! So S2 is needed again after a closing only where a corner it made is one of the last kind, and
//! once at the end: a sheet of planes takes two builds however many of its faces close.
//!
//! **Not followed.** Two faces of one plane share no line, so nothing says where they meet over a
//! groove or a ridge between them that closed, and S2 refuses it. Two free edges of one face that
//! cross with no edge between them are not seen here.
//!
//! **It ends.** Each closing is at a larger distance than the one before, a face that closed
//! never comes back, and the rounds are bounded by the faces and edges of the sheet
//! ([`Front::rounds`]): past that the faces are kept apart.
//!
//! Upstream: none (solidcore-native, tangency-labs/solidcraft#32961).

use std::collections::{BTreeMap, BTreeSet};

use solidcore_kernel::error::Result;
use solidcore_kernel::geom::datum;
use solidcore_kernel::geom::vector3d::{Point3, Vec3};
use solidcore_kernel::kernel::Kernel;
use solidcore_kernel::topology::brep::p1 as bp1;
use solidcore_kernel::topology::{
    edge, edgeuse::p1 as eu1, loopuse, Brep, EdgeId, FaceId, VertexId,
};

use super::edges::datum_tolerances;
use super::sheets::{sheet_plane, SheetPlan};
use super::{SheetSide, OP};

/// What is said where the faces round a closed one have no one way to meet.
pub(crate) const NO_MEETING: &str = "the faces round one that closes have no one place to meet";

/// Where the ends of the moved sheet's edges lie at the distance asked, by the edge's index in
/// the [`Front`], in the order of its ends.
pub(crate) type FrontImages = BTreeMap<usize, [Point3; 2]>;

/// An edge of the moved sheet.
#[derive(Debug, Clone)]
pub(crate) struct FrontEdge {
    /// The sheet's edge it is the image of; `None` for one where two faces met over a closing.
    pub(crate) source: Option<EdgeId>,
    /// The faces it lies between: one at the sheet's rim (the same twice at a seam).
    pub(crate) faces: Vec<FaceId>,
    /// The corners it ends at (of a closed free edge: the corner its wall narrows to, twice).
    pub(crate) ends: [VertexId; 2],
    /// Whether the moved sheet still has it.
    pub(crate) open: bool,
    /// A place by it on the moved sheet, for one with no source.
    pub(crate) near: Point3,
    /// About how long it is, for one with no source.
    pub(crate) span: f64,
    source_ends: [VertexId; 2],
    straight: bool,
    /// The unit direction from its first end to its second, where it is straight: the moved edge
    /// keeps it between planes.
    way: Option<Vec3>,
    /// The sheet's edges in whose place it stands on its faces' loops, each with whether it runs
    /// the way that edge does. A face with none here has it between two of its edges.
    in_place_of: Vec<(FaceId, EdgeId, bool)>,
}

/// An edge made where a closed one was: from the corner at the far side of the closed edge to
/// the corner on the near side, with, per face beside it, the edge of that face that arrives at
/// its start and the one that leaves its end.
#[derive(Debug, Clone, Copy)]
struct Flipped {
    edge: usize,
    beside: [(usize, usize); 2],
}

/// The first closing after the distance the [`Front`] stands at: the distance, unsigned, and
/// every edge that is closed there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Closing {
    pub(crate) at: f64,
    pub(crate) edges: BTreeSet<usize>,
}

/// Where a corner was when it became the corner it is.
#[derive(Debug, Clone, Copy)]
struct Since {
    distance: f64,
    point: Point3,
}

/// The moved side's edges, corners and faces after the closings so far (module docs).
#[derive(Debug, Clone)]
pub(crate) struct Front {
    side: SheetSide,
    edges: Vec<FrontEdge>,
    of_source: BTreeMap<EdgeId, usize>,
    /// Per face, its edges that lie on a loop inside it.
    inner: BTreeMap<FaceId, BTreeSet<usize>>,
    faces: Vec<FaceId>,
    corners: BTreeMap<VertexId, Since>,
    /// Faces that closed and left the sheet.
    lost: BTreeSet<FaceId>,
    /// Faces that closed at the rim and stay in `Σ`, turned over.
    rim: BTreeSet<FaceId>,
    /// Free edges of holes in a lost face, which went with it.
    filled: BTreeSet<EdgeId>,
    /// Edges made by the last closings where one closed, until their direction is checked.
    fresh: Vec<Flipped>,
    /// The distance of the last closing.
    now: f64,
    tol: f64,
    /// The plane faces, unmoved, each normal the way its face moves.
    planes: BTreeMap<FaceId, datum::Plane>,
    datum_tol: datum::Tolerances,
}

impl Front {
    /// The sheet `brep` as it is, for its moved side `side` of S1's `plan`.
    ///
    /// # Errors
    ///
    /// A cancellation (polled per edge and face); kernel topology errors.
    pub(crate) fn of(k: &Kernel, brep: &Brep, side: SheetSide, plan: &SheetPlan) -> Result<Self> {
        let mut planes = BTreeMap::new();
        for sheet in plan.sheets.iter().filter(|s| s.side == side) {
            if let Some((origin, n)) = sheet_plane(sheet) {
                let unmoved = origin - n * sheet.displacement;
                let way = n * 1f64.copysign(sheet.displacement);
                planes.insert(sheet.source_face, datum::Plane::from_normal(unmoved, way)?);
            }
        }
        let mut front = Self {
            side,
            edges: Vec::new(),
            of_source: BTreeMap::new(),
            inner: BTreeMap::new(),
            faces: bp1::faces(brep, None)?,
            corners: BTreeMap::new(),
            lost: BTreeSet::new(),
            rim: BTreeSet::new(),
            filled: BTreeSet::new(),
            fresh: Vec::new(),
            now: 0.0,
            tol: brep.tolerance(),
            planes,
            datum_tol: datum_tolerances(k, brep.tolerance()),
        };
        for e in bp1::edges(brep, None)? {
            k.check_cancelled(OP)?;
            let ends: Vec<VertexId> = edge::vertices(brep, e, None)?
                .into_iter()
                .flatten()
                .collect();
            let (Some(&start), Some(&end)) = (ends.first(), ends.last()) else {
                continue;
            };
            let mut faces = edge::faces(brep, e, None)?;
            if let (&[one], false) = (faces.as_slice(), eu1::edge_is_lamina(brep, e)?) {
                faces.push(one);
            }
            let straight = runs_straight(k, brep, e)?;
            let along = brep.vertex(end)?.point - brep.vertex(start)?.point;
            for v in [start, end] {
                let point = brep.vertex(v)?.point;
                front.corners.entry(v).or_insert(Since {
                    distance: 0.0,
                    point,
                });
            }
            front.of_source.insert(e, front.edges.len());
            front.edges.push(FrontEdge {
                source: Some(e),
                faces,
                ends: [start, end],
                open: true,
                near: brep.vertex(start)?.point,
                span: 0.0,
                source_ends: [start, end],
                straight,
                way: along
                    .length_and_unit()
                    .map(|(_, unit)| unit)
                    .filter(|_| straight),
                in_place_of: Vec::new(),
            });
        }
        for &f in &front.faces {
            k.check_cancelled(OP)?;
            let Some(fu) = brep.face(f)?.faceuse else {
                continue;
            };
            for lu in brep.faceuse(fu)?.loopuses.clone() {
                let outer = brep
                    .loopuse(lu)?
                    .loop_
                    .map_or(Ok(true), |l| loopuse::is_outer_loop(brep, l))?;
                if outer || !loopuse::is_edge_loopuse(brep, lu)? {
                    continue;
                }
                for eu in eu1::loopuse_edgeuses(brep, lu)? {
                    if let Some(&i) = eu1::edge(brep, eu)?.and_then(|e| front.of_source.get(&e)) {
                        front.inner.entry(f).or_default().insert(i);
                    }
                }
            }
        }
        Ok(front)
    }

    /// The side of the thicken it is.
    pub(crate) const fn side(&self) -> SheetSide {
        self.side
    }

    /// The faces that closed and left the sheet.
    pub(crate) const fn lost(&self) -> &BTreeSet<FaceId> {
        &self.lost
    }

    /// The faces that closed at the sheet's rim.
    pub(crate) const fn rim(&self) -> &BTreeSet<FaceId> {
        &self.rim
    }

    /// Whether every face closed.
    pub(crate) fn is_gone(&self) -> bool {
        self.lost.len() == self.faces.len()
    }

    /// Whether anything has closed so far.
    pub(crate) const fn any_closed(&self) -> bool {
        self.now > 0.0
    }

    /// How many closings are followed at most: one for each face and edge of the sheet.
    pub(crate) fn rounds(&self) -> usize {
        self.faces.len() + self.of_source.len()
    }

    /// The index of the source edge `e` on the front.
    pub(crate) fn index(&self, e: EdgeId) -> Option<usize> {
        self.of_source.get(&e).copied()
    }

    /// The two source vertices of the edge `i`, as its image's ends are ordered.
    pub(crate) fn source_ends(&self, i: usize) -> Option<[VertexId; 2]> {
        self.edges.get(i).map(|e| e.source_ends)
    }

    fn source_edge(&self, e: EdgeId) -> Option<&FrontEdge> {
        self.edges.get(self.index(e)?)
    }

    /// Whether the moved side no longer has the source edge `e`.
    pub(crate) fn has_closed(&self, e: EdgeId) -> bool {
        self.source_edge(e).is_some_and(|x| !x.open)
    }

    /// Whether `e` bounded a hole of a lost face: neither side of the thicken has it.
    pub(crate) fn is_filled(&self, e: EdgeId) -> bool {
        self.filled.contains(&e)
    }

    /// Whether `e` is a free edge that closed: its wall narrows to one corner.
    pub(crate) fn narrows(&self, e: EdgeId) -> bool {
        !self.is_filled(e)
            && self
                .source_edge(e)
                .is_some_and(|x| !x.open && x.faces.len() == 1)
    }

    /// The corner the source edge `e` ends at, at its source vertex `v`.
    pub(crate) fn corner(&self, e: EdgeId, v: VertexId) -> VertexId {
        match self.source_edge(e) {
            Some(x) => {
                let [start, end] = x.source_ends;
                if v == start {
                    x.ends[0]
                } else if v == end {
                    x.ends[1]
                } else {
                    v
                }
            }
            None => v,
        }
    }

    /// The edges where faces met over a closing, with their indices.
    pub(crate) fn met(&self) -> impl Iterator<Item = (usize, &FrontEdge)> {
        self.edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.open && e.source.is_none())
    }

    /// The edge that stands in place of the closed source edge `e` on the loop of `f`, and
    /// whether it runs the way `e` does.
    pub(crate) fn in_place_of(&self, f: FaceId, e: EdgeId) -> Option<(usize, bool)> {
        self.met().find_map(|(i, x)| {
            x.in_place_of
                .iter()
                .find(|(face, edge, _)| (*face, *edge) == (f, e))
                .map(|&(_, _, same)| (i, same))
        })
    }

    /// The faces of the edge `i` whose loops have it between two of their edges, not in place of
    /// one.
    pub(crate) fn between(&self, i: usize) -> Vec<FaceId> {
        self.edges.get(i).map_or_else(Vec::new, |x| {
            x.faces
                .iter()
                .copied()
                .filter(|f| !x.in_place_of.iter().any(|(face, _, _)| face == f))
                .collect()
        })
    }

    /// The place a corner made by a closing was at when it became one, with that distance; `None`
    /// for a corner that still is the sheet's own.
    pub(crate) fn made_at(&self, corner: VertexId) -> Option<(Point3, f64)> {
        self.corners
            .get(&corner)
            .filter(|c| c.distance > 0.0)
            .map(|c| (c.point, c.distance))
    }

    /// The plane of the face `f` moved by `when`.
    fn plane(&self, f: FaceId, when: f64) -> Option<datum::Plane> {
        let p = self.planes.get(&f)?;
        Some(datum::Plane {
            origin: p.origin + p.normal * when,
            ..*p
        })
    }

    /// Where the end `end` of the edge `i` is at the distance `when`, for a corner made by a
    /// closing in which three plane faces meet, or two at the rim with a straight free edge each:
    /// the point of the three; at the rim, where the edge's own face's free edge crosses the other
    /// face, and for the edge between the two both crossings, the first face's first. As S2 solves
    /// it. `None` for any other corner, and where those have no one point.
    fn solved(&self, i: usize, end: usize, when: f64) -> Option<[Point3; 2]> {
        let edge = self.edges.get(i)?;
        let corner = *edge.ends.get(end)?;
        self.made_at(corner)?;
        let here: Vec<&FrontEdge> = self.at_corner(corner).map(|(_, e)| e).collect();
        let faces: BTreeSet<FaceId> = here.iter().flat_map(|e| e.faces.iter().copied()).collect();
        let faces: Vec<FaceId> = faces.into_iter().collect();
        match *faces.as_slice() {
            [a, b, c] => {
                let (a, b, c) = (
                    self.plane(a, when)?,
                    self.plane(b, when)?,
                    self.plane(c, when)?,
                );
                let point = datum::three_planes(&a, &b, &c, &self.datum_tol).ok()?;
                Some([point; 2])
            }
            [a, b] if here.len() == 3 => {
                let reach = |f: FaceId, other: FaceId| -> Option<Point3> {
                    let rail = here.iter().find(|e| e.faces.as_slice() == [f])?;
                    let line = datum::Line {
                        origin: rail.near + self.plane(f, when)?.normal * when,
                        direction: rail.way?,
                    };
                    datum::line_meets_plane(&line, &self.plane(other, when)?, &self.datum_tol).ok()
                };
                let (at_a, at_b) = (reach(a, b)?, reach(b, a)?);
                Some(match *edge.faces.as_slice() {
                    [one] if one == a => [at_a; 2],
                    [_] => [at_b; 2],
                    _ => [at_a, at_b],
                })
            }
            _ => None,
        }
    }

    /// The places of the end `end` of the edge `i` at the distance `when`, that at `distance`
    /// being `at` in S2: [`Front::solved`], or on the line from where its corner became one.
    fn places(
        &self,
        i: usize,
        end: usize,
        at: Point3,
        distance: f64,
        when: f64,
    ) -> Option<[Point3; 2]> {
        if let Some(solved) = self.solved(i, end, when) {
            return Some(solved);
        }
        let since = self.corners.get(self.edges.get(i)?.ends.get(end)?)?;
        let whole = distance - since.distance;
        if whole <= 0.0 {
            return Some([since.point; 2]);
        }
        let place = since.point + (at - since.point) * ((when - since.distance) / whole);
        Some([place; 2])
    }

    /// The way of the edge `i`, where it keeps it: straight, in plane faces only.
    fn way(&self, i: usize) -> Option<Vec3> {
        let e = self.edges.get(i)?;
        e.way
            .filter(|_| e.faces.iter().all(|f| self.planes.contains_key(f)))
    }

    /// The ends of the edge `i` at the distance `when`, its images at `distance` being `at`: of two
    /// places of an end the one nearer the other end, which is where both faces still reach.
    fn ends_at(&self, i: usize, at: [Point3; 2], distance: f64, when: f64) -> Option<[Point3; 2]> {
        let [a, b] = at;
        let [a0, a1] = self.places(i, 0, a, distance, when)?;
        let [b0, b1] = self.places(i, 1, b, distance, when)?;
        let way = self.way(i).unwrap_or(b0 - a0);
        Some([
            if a1.dot(way) > a0.dot(way) { a1 } else { a0 },
            if b1.dot(way) < b0.dot(way) { b1 } else { b0 },
        ])
    }

    /// The spans of the edge `i` at the distance `when`, from each place of its first end to each
    /// of its second, in one order at every distance.
    fn spans(&self, i: usize, at: [Point3; 2], distance: f64, when: f64) -> Option<[Vec3; 4]> {
        let [a, b] = at;
        let [a0, a1] = self.places(i, 0, a, distance, when)?;
        let [b0, b1] = self.places(i, 1, b, distance, when)?;
        Some([b0 - a0, b1 - a0, b0 - a1, b1 - a1])
    }

    /// The distance of the last closing.
    pub(crate) const fn now(&self) -> f64 {
        self.now
    }

    /// Where the ends of the edges lie at `distance` now, without S2: `images` are S2's or this
    /// function's, S2 having last been built when the last closing was at `built`. `None` where a
    /// corner made since then is not one [`Front::solved`] solves.
    pub(crate) fn carried(
        &self,
        images: &FrontImages,
        built: f64,
        distance: f64,
    ) -> Option<FrontImages> {
        let mut out = FrontImages::new();
        for (i, e) in self.edges.iter().enumerate() {
            if !e.open || e.ends[0] == e.ends[1] {
                continue;
            }
            let was = images.get(&i).copied();
            let mut known = true;
            for (end, corner) in e.ends.iter().enumerate() {
                if self.solved(i, end, distance).is_some() {
                    continue;
                }
                if self.corners.get(corner)?.distance > built {
                    return None;
                }
                known &= was.is_some();
            }
            let at = was.unwrap_or([e.near; 2]);
            if let Some(ends) = self.ends_at(i, at, distance, distance).filter(|_| known) {
                out.insert(i, ends);
            }
        }
        Some(out)
    }

    /// Whether the edge `i` is still followed: on the sheet, between two corners, and not beside
    /// a face that closed at the rim.
    fn is_followed(&self, i: usize) -> bool {
        self.edges.get(i).is_some_and(|e| {
            e.open && e.ends[0] != e.ends[1] && !e.faces.iter().any(|f| self.rim.contains(f))
        })
    }

    /// The first closing past the last one and short of `distance` (unsigned), whose corners lie
    /// at `images`; `None` where every edge still runs the way it did.
    pub(crate) fn first_closing(&self, images: &FrontImages, distance: f64) -> Option<Closing> {
        // per span of an edge, its length at the last closing and the rate it changes at, as a
        // part of that length over what is left of the distance
        let mut rates: Vec<(usize, f64, f64)> = Vec::new();
        for (&i, &at) in images {
            if !self.is_followed(i) {
                continue;
            }
            let (Some(was), Some(will)) = (
                self.spans(i, at, distance, self.now),
                self.spans(i, at, distance, distance),
            ) else {
                continue;
            };
            for (was, will) in was.into_iter().zip(will) {
                let Some(way) = self
                    .way(i)
                    .or_else(|| was.length_and_unit().map(|(_, unit)| unit))
                else {
                    continue;
                };
                let length = was.dot(way);
                // an edge that has just been made has no length yet, and grows
                if length <= self.tol {
                    continue;
                }
                rates.push((i, length, (will - was).dot(way) / length));
            }
        }
        let part = rates
            .iter()
            .filter(|(_, _, rate)| 1.0 + rate < 0.0)
            .map(|(_, _, rate)| -1.0 / rate)
            .fold(None, |least: Option<f64>, part| {
                Some(least.map_or(part, |l| l.min(part)))
            })?;
        // S2 builds no edge 10 tolerances long or shorter; one this short has closed too
        let edges = rates
            .iter()
            .filter(|(_, length, rate)| length * (1.0 + rate * part) <= 40.0 * self.tol)
            .map(|&(i, _, _)| i)
            .collect();
        Some(Closing {
            at: self.now + part * (distance - self.now),
            edges,
        })
    }

    /// The open edges that end at `corner`.
    fn at_corner(&self, corner: VertexId) -> impl Iterator<Item = (usize, &FrontEdge)> {
        self.edges
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.open && e.ends.contains(&corner))
    }

    /// Takes in `closing`, the corners of the sheet moved by `distance` lying at `images`. `Ok`
    /// says whether the moved sheet has other edges now (not where faces closed at the rim only).
    /// The inner `Err` is what stands in the way of the faces meeting.
    ///
    /// # Errors
    ///
    /// A cancellation (polled per face).
    pub(crate) fn close(
        &mut self,
        k: &Kernel,
        closing: &Closing,
        images: &FrontImages,
        distance: f64,
    ) -> Result<std::result::Result<bool, &'static str>> {
        // where each closing edge is as it closes: its middle, the place its corners become one
        let mut places = BTreeMap::new();
        for &i in &closing.edges {
            let ends = images
                .get(&i)
                .and_then(|&at| self.ends_at(i, at, distance, closing.at));
            let Some([a, b]) = ends else {
                return Ok(Err(NO_MEETING));
            };
            places.insert(i, a + (b - a) * 0.5);
        }
        let mut changed = false;
        for f in self.faces.clone() {
            k.check_cancelled(OP)?;
            if self.lost.contains(&f) || self.rim.contains(&f) {
                continue;
            }
            // (an edge of it may be gone already, with the face across it)
            let touched = closing
                .edges
                .iter()
                .any(|&i| self.edges.get(i).is_some_and(|e| e.faces.contains(&f)));
            if !touched {
                continue;
            }
            let (closed, left) = self.sides(f, &closing.edges);
            if left.len() > 2 {
                continue;
            }
            match self.lose(f, &closed, &left, &places, images, closing.at) {
                Ok(true) => changed = true,
                Ok(false) => {}
                Err(why) => return Ok(Err(why)),
            }
        }
        for &i in &closing.edges {
            k.check_cancelled(OP)?;
            if !self.is_followed(i) {
                continue;
            }
            // a loop inside a face that closes is no corner's turn: the face closes over there
            let inside = self.inner.values().any(|set| set.contains(&i));
            let Some(&place) = places.get(&i).filter(|_| !inside) else {
                return Ok(Err(NO_MEETING));
            };
            if let Err(why) = self.flip(i, place, images, closing.at) {
                return Ok(Err(why));
            }
            changed = true;
        }
        self.now = closing.at;
        Ok(Ok(changed))
    }

    /// The edges of `f` on its outer loop: those among `closing`, and the others.
    fn sides(&self, f: FaceId, closing: &BTreeSet<usize>) -> (Vec<usize>, Vec<usize>) {
        let inner = self.inner.get(&f);
        self.edges
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                e.open && e.faces.contains(&f) && !inner.is_some_and(|set| set.contains(i))
            })
            .map(|(i, _)| i)
            .partition(|i| closing.contains(i))
    }

    /// The face across the edge `i` from `f`.
    fn across(&self, i: usize, f: FaceId) -> Option<FaceId> {
        let e = self.edges.get(i)?;
        match *e.faces.as_slice() {
            [a, b] if a == f => Some(b),
            [a, b] if b == f => Some(a),
            _ => None,
        }
    }

    /// Makes the corners `a` and `b` one, at `place` at the distance `at`.
    fn join(&mut self, a: VertexId, b: VertexId, place: Point3, at: f64) {
        let (kept, gone) = if a <= b { (a, b) } else { (b, a) };
        for end in self.edges.iter_mut().flat_map(|e| &mut e.ends) {
            if *end == gone {
                *end = kept;
            }
        }
        self.corners.insert(
            kept,
            Since {
                distance: at,
                point: place,
            },
        );
    }

    /// The face `f` closes, `closed` of its edges having no length and `left` having some.
    /// Whether the moved sheet has other edges for it.
    fn lose(
        &mut self,
        f: FaceId,
        closed: &[usize],
        left: &[usize],
        places: &BTreeMap<usize, Point3>,
        images: &FrontImages,
        at: f64,
    ) -> std::result::Result<bool, &'static str> {
        let beyond = |front: &Self, i: usize| {
            front
                .across(i, f)
                .filter(|other| !front.rim.contains(other))
        };
        let sides = match left {
            [] => {
                // with free edges and one neighbour, it had no face on its far side
                let free = closed
                    .iter()
                    .any(|&i| self.edges.get(i).is_some_and(|e| e.faces.len() == 1));
                let beside: BTreeSet<FaceId> =
                    closed.iter().filter_map(|&i| beyond(&*self, i)).collect();
                if free && beside.len() < 2 {
                    self.rim.insert(f);
                    return Ok(false);
                }
                None
            }
            &[one, two] => match (beyond(&*self, one), beyond(&*self, two)) {
                (Some(a), Some(b)) if a != b && a != f && b != f => {
                    // between curved sides something is left when their ends have met
                    let straight = |i: usize| self.edges.get(i).is_some_and(|e| e.straight);
                    if !(straight(one) && straight(two)) {
                        return Err(NO_MEETING);
                    }
                    Some([(one, a), (two, b)])
                }
                (Some(_), Some(_)) => return Err(NO_MEETING),
                _ => {
                    self.rim.insert(f);
                    return Ok(false);
                }
            },
            _ => return Err(NO_MEETING),
        };
        // its holes go with it, where they are only holes
        for i in self.inner.get(&f).cloned().unwrap_or_default() {
            let Some(e) = self.edges.get_mut(i) else {
                continue;
            };
            let (&[_], Some(source)) = (e.faces.as_slice(), e.source) else {
                return Err(NO_MEETING);
            };
            e.open = false;
            self.filled.insert(source);
        }
        for i in closed {
            let (Some(&place), Some([a, b])) = (places.get(i), self.edges.get(*i).map(|e| e.ends))
            else {
                return Err(NO_MEETING);
            };
            self.join(a, b, place, at);
            if let Some(e) = self.edges.get_mut(*i) {
                e.open = false;
            }
        }
        if let Some([(one, a), (two, b)]) = sides {
            let (Some(e1), Some(e2)) = (self.edges.get(one), self.edges.get(two)) else {
                return Err(NO_MEETING);
            };
            let [from, to] = e1.ends;
            if from == to || !(e2.ends == [from, to] || e2.ends == [to, from]) {
                return Err(NO_MEETING);
            }
            let same = e2.ends == [from, to];
            let way = e1.way;
            // (an edge made by this same closing has no place of its own yet)
            let mut ends: Vec<Point3> = Vec::new();
            let mut span = 0.0_f64;
            let mut in_place_of = Vec::new();
            for (i, side, x, runs_same) in [(one, a, e1, true), (two, b, e2, same)] {
                if let Some(at) = images.get(&i) {
                    ends.extend(at);
                } else {
                    ends.push(x.near);
                    span = span.max(x.span);
                }
                match x.source {
                    Some(source) => in_place_of.push((side, source, runs_same)),
                    None => in_place_of.extend(
                        x.in_place_of
                            .iter()
                            .filter(|(face, _, _)| *face == side)
                            .map(|&(face, source, way)| (face, source, way == runs_same)),
                    ),
                }
            }
            let made = self.meet([a, b], [from, to], &ends);
            if let Some(e) = self.edges.get_mut(made) {
                e.span = e.span.max(span);
                e.in_place_of = in_place_of;
                e.way = way;
            }
            for (i, side) in [(one, a), (two, b)] {
                if let Some(inner) = self.inner.get_mut(&side).filter(|set| set.contains(&i)) {
                    inner.insert(made);
                }
            }
            for i in [one, two] {
                if let Some(e) = self.edges.get_mut(i) {
                    e.open = false;
                }
            }
        }
        self.lost.insert(f);
        Ok(true)
    }

    /// A new edge between the faces `faces` from the first of `ends` to the second, near `by`.
    fn meet(&mut self, faces: [FaceId; 2], ends: [VertexId; 2], by: &[Point3]) -> usize {
        let first = by
            .first()
            .copied()
            .unwrap_or_else(|| Point3::new(0.0, 0.0, 0.0));
        let count = by.len().max(1) as f64;
        let mut middle = Vec3::ZERO;
        let mut span = 0.0_f64;
        for &p in by {
            middle += (p - first) * (1.0 / count);
            span = span.max(p.distance(first));
        }
        self.edges.push(FrontEdge {
            source: None,
            faces: faces.to_vec(),
            ends,
            open: true,
            near: first + middle,
            span,
            source_ends: ends,
            straight: true,
            way: None,
            in_place_of: Vec::new(),
        });
        self.edges.len() - 1
    }

    /// The edge `i` closes at `place` in faces that stay: the faces at its ends meet along a new
    /// edge. The corner at its first end is then the one on the side of its second face (at the
    /// sheet's rim, for a free edge), the corner at its other end the one its first face keeps.
    fn flip(
        &mut self,
        i: usize,
        place: Point3,
        images: &FrontImages,
        at: f64,
    ) -> std::result::Result<(), &'static str> {
        let Some(e) = self.edges.get(i).cloned() else {
            return Err(NO_MEETING);
        };
        let Some(&f) = e.faces.first() else {
            return Err(NO_MEETING);
        };
        let free = e.faces.len() == 1;
        let [u, v] = e.ends;
        let others = |front: &Self, corner: VertexId| -> Vec<usize> {
            front
                .at_corner(corner)
                .map(|(j, _)| j)
                .filter(|&j| j != i)
                .collect()
        };
        let (at_u, at_v) = (others(&*self, u), others(&*self, v));
        // a free edge beside another of the same face only shortens the rim
        let only_f = |front: &Self, js: &[usize]| matches!(js, &[j] if front.edges.get(j).is_some_and(|x| x.faces == [f]));
        if free && (only_f(&*self, &at_u) || only_f(&*self, &at_v)) {
            self.join(u, v, place, at);
            if let Some(e) = self.edges.get_mut(i) {
                e.open = false;
            }
            return Ok(());
        }
        // at each end one edge between `f` and the face there, and one between that face and the
        // other side
        let pair = |front: &Self, js: &[usize]| -> Option<(FaceId, usize, usize)> {
            let &[x, y] = js else { return None };
            let (inside, beside) = match (front.across(x, f), front.across(y, f)) {
                (Some(_), None) => (x, y),
                (None, Some(_)) => (y, x),
                _ => return None,
            };
            let end = front.across(inside, f)?;
            let rest = front.edges.get(beside)?;
            let runs_on = match e.faces.get(1) {
                Some(&g) => front.across(beside, g) == Some(end) && end != g,
                None => rest.faces == [end],
            };
            (runs_on && end != f && !front.rim.contains(&end)).then_some((end, inside, beside))
        };
        let (Some((a, inside_a, beside_a)), Some((b, inside_b, beside_b))) =
            (pair(&*self, &at_u), pair(&*self, &at_v))
        else {
            return Err(NO_MEETING);
        };
        if a == b {
            return Err(NO_MEETING);
        }
        let mut put = |j: usize, from: VertexId, to: VertexId| {
            if let Some(end) = self
                .edges
                .get_mut(j)
                .and_then(|x| x.ends.iter_mut().find(|end| **end == from))
            {
                *end = to;
            }
        };
        put(inside_a, u, v);
        put(beside_b, v, u);
        put(i, v, u);
        if let Some(e) = self.edges.get_mut(i) {
            e.open = false;
        }
        if free {
            // free edges that closed at the other end earlier narrow to the rim's corner
            for x in self.edges.iter_mut().filter(|x| !x.open) {
                if x.faces.len() == 1 && x.ends == [v, v] {
                    x.ends = [u, u];
                }
            }
        }
        for corner in [u, v] {
            self.corners.insert(
                corner,
                Since {
                    distance: at,
                    point: place,
                },
            );
        }
        let ends: Vec<Point3> = images.get(&i).into_iter().flatten().copied().collect();
        let made = self.meet([a, b], [u, v], &ends);
        self.fresh.push(Flipped {
            edge: made,
            beside: [(beside_a, inside_a), (beside_b, inside_b)],
        });
        Ok(())
    }

    /// Whether every edge made where one closed runs the way its two faces need, now that its
    /// ends are solved (`images`, at `distance`): on each face's loop the edges before and after
    /// it do not cross each other ([`cross_beside`]). Where they do, it runs the other way round
    /// and is no edge of the moved sheet: the faces do not meet so.
    pub(crate) fn fresh_edges_run_on(&mut self, images: &FrontImages, distance: f64) -> bool {
        let fresh = std::mem::take(&mut self.fresh);
        // the way out of `corner` along the edge `i`, as it was when the edge was made
        let out = |i: usize, corner: VertexId| -> Option<Vec3> {
            let e = self.edges.get(i)?;
            let [a, b] = self.ends_at(i, *images.get(&i)?, distance, self.now)?;
            Some(if e.ends[0] == corner { b - a } else { a - b })
        };
        let run_on = fresh.iter().all(|flipped| {
            let Some(&[from, to]) = images.get(&flipped.edge) else {
                return false;
            };
            let Some([start, end]) = self.edges.get(flipped.edge).map(|e| e.ends) else {
                return false;
            };
            let made = to - from;
            flipped.beside.iter().all(|&(before, after)| {
                // (an edge that closed since says nothing of the way)
                let (Some(before), Some(after)) = (out(before, start), out(after, end)) else {
                    return true;
                };
                !cross_beside(before * -1.0, after, made, self.tol)
            })
        });
        for flipped in fresh {
            let way = images
                .get(&flipped.edge)
                .and_then(|&[from, to]| (to - from).length_and_unit())
                .filter(|(length, _)| *length > self.tol)
                .map(|(_, unit)| unit);
            if let Some(e) = self.edges.get_mut(flipped.edge) {
                e.way = way;
            }
        }
        run_on
    }
}

/// Whether two edges of a loop, one arriving along `before` and one leaving along `after`, cross
/// each other beside the short edge `made` between them. With `made = x before + y after`, the
/// first runs on past their lines' crossing where `x < 0` and the second starts short of it where
/// `y < 0`, so they cross where both are. Not where the two are along one line, or where one of
/// the three has no length to tell by.
fn cross_beside(before: Vec3, after: Vec3, made: Vec3, tol: f64) -> bool {
    if before.length() <= tol || after.length() <= tol || made.length() <= tol {
        return false;
    }
    let (bb, aa, ba) = (before.dot(before), after.dot(after), before.dot(after));
    let whole = bb * aa - ba * ba;
    if whole <= 1e-12 * bb * aa {
        return false;
    }
    let (mb, ma) = (made.dot(before), made.dot(after));
    mb * aa - ma * ba < 0.0 && ma * bb - mb * ba < 0.0
}

/// Whether the edge `e` runs straight between its ends, read at its quarters.
///
/// # Errors
///
/// Kernel topology and evaluation errors.
fn runs_straight(k: &Kernel, brep: &Brep, e: EdgeId) -> Result<bool> {
    let Some(curve) = edge::curve(brep, e)? else {
        return Ok(false);
    };
    let interval = edge::interval(brep, e)?;
    let start = curve.evaluate_point(k, interval.min())?;
    let along = curve.evaluate_point(k, interval.max())? - start;
    let Some((_, dir)) = along.length_and_unit() else {
        return Ok(false);
    };
    for s in [0.25, 0.5, 0.75] {
        let off = curve.evaluate_point(k, interval.evaluate(s))? - start;
        if off.cross(dir).length() > brep.tolerance() {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offset::construction::mitres::sheets::build_offset_sheets;
    use crate::offset::construction::mitres::{assemble_along_front, MitreOptions, OffsetSpec};
    use crate::primitive::api_primitives::create_box;

    /// The front of a block 4 × 10 × 20 moved in, with the block.
    fn block_moved_in(k: &mut Kernel) -> (Front, Brep) {
        let mut block = create_box(k, Point3::new(0.0, 0.0, 0.0), 4.0, 10.0, 20.0).unwrap();
        let spec = OffsetSpec::Thicken { d1: 0.0, d2: -1.0 };
        let plan = build_offset_sheets(k, &mut block, &spec, &MitreOptions::default()).unwrap();
        let front = Front::of(k, &block, SheetSide::Reversed, &plan).unwrap();
        (front, block)
    }

    /// The images of a block's edges moved in by `d`: each corner by `d` along the three axes.
    fn moved_in(front: &Front, block: &Brep, size: [f64; 3], d: f64) -> FrontImages {
        let into = |x: f64, whole: f64| if x < 0.5 * whole { x + d } else { x - d };
        front
            .edges
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let at = e.source_ends.map(|v| {
                    let p = block.vertex(v).unwrap().point;
                    Point3::new(into(p.x, size[0]), into(p.y, size[1]), into(p.z, size[2]))
                });
                (i, at)
            })
            .collect()
    }

    /// Before anything has closed, S2 gives with the front what it gives without: a block's sheets
    /// at 0 and moved in by 1, each reaching no further than its face, as an unmoved one does that
    /// could not be extended. The corners at 0 lie on the bounds of theirs, and it keeps them there.
    #[test]
    fn a_front_nothing_has_closed_on_gives_what_no_front_gives() {
        let mut k = Kernel::default();
        let mut block = create_box(&mut k, Point3::new(0.0, 0.0, 0.0), 4.0, 10.0, 20.0).unwrap();
        let spec = OffsetSpec::Thicken { d1: 0.0, d2: -1.0 };
        let options = MitreOptions::default();
        let mut plan = build_offset_sheets(&k, &mut block, &spec, &options).unwrap();
        let front = Front::of(&k, &block, SheetSide::Reversed, &plan).unwrap();
        assert!(!front.any_closed());
        for sheet in &mut plan.sheets {
            sheet.extended_surface = sheet.base_surface.clone();
        }
        let [without, with] = [None, Some(&front)].map(|front| {
            let (raw, _) =
                assemble_along_front(&k, &mut block, &spec, &options, plan.clone(), front).unwrap();
            let sheets = raw.sheets.iter().map(|s| (s.uv_domain, &s.loops));
            format!("{:?}", sheets.collect::<Vec<_>>())
        });
        assert_eq!(with, without);
    }

    /// Set in the corner of an edge along +x and one along +y, an edge cuts the corner off or
    /// leans out past one of the two; only one against both has the two cross beside it.
    #[test]
    fn an_edge_set_in_a_corner_the_wrong_way_round_is_told() {
        let (x, y) = (Vec3::new(3.0, 0.0, 0.0), Vec3::new(0.0, 5.0, 0.0));
        let made = |a: f64, b: f64| Vec3::new(a, b, 0.0);
        assert!(!cross_beside(x, y, made(1.0, 1.0), 1e-6));
        assert!(!cross_beside(x, y, made(1.0, -1.0), 1e-6));
        assert!(!cross_beside(x, y, made(-1.0, 2.0), 1e-6));
        assert!(cross_beside(x, y, made(-1.0, -1.0), 1e-6));
        assert!(!cross_beside(x, y, made(0.0, 0.0), 1e-6));
        assert!(!cross_beside(x, x, made(0.0, -1.0), 1e-6));
    }

    /// A 4 × 10 × 20 block moved in: nothing has closed by 1; by 3, its four edges 4 long closed at
    /// 2, half of that. The four faces they bound are lines then, so they are lost, and the two
    /// 10 × 20 faces share four edges round four corners.
    #[test]
    fn a_blocks_narrow_faces_close_at_half_its_width() {
        let mut k = Kernel::default();
        let size = [4.0, 10.0, 20.0];
        let (mut front, block) = block_moved_in(&mut k);
        assert_eq!((front.edges.len(), front.rounds()), (12, 18));
        let early = moved_in(&front, &block, size, 1.0);
        assert_eq!(front.first_closing(&early, 1.0), None);

        let images = moved_in(&front, &block, size, 3.0);
        let closing = front.first_closing(&images, 3.0).unwrap();
        assert!((closing.at - 2.0).abs() < 1e-12, "{closing:?}");
        assert_eq!(closing.edges.len(), 4, "{closing:?}");
        assert_eq!(front.close(&k, &closing, &images, 3.0).unwrap(), Ok(true));
        assert!(front.any_closed());
        assert_eq!(front.lost().len(), 4);
        assert!(front.rim().is_empty());
        let met: Vec<&FrontEdge> = front.met().map(|(_, e)| e).collect();
        assert_eq!(met.len(), 4);
        assert!(met.iter().all(|e| e.in_place_of.len() == 2));
        let corners: BTreeSet<VertexId> = met.iter().flat_map(|e| e.ends).collect();
        assert_eq!(corners.len(), 4);
        // two faces meet at each corner now, with no free edge there to say where
        assert_eq!(front.carried(&images, 0.0, 3.0), None);
        // each closed edge's middle moves in by 2 from the block's side
        for c in &corners {
            let p = front.corners[c].point;
            assert!((p.x - 2.0).abs() < 1e-12, "{p:?}");
            assert!(
                (p.y - 2.0).abs() < 1e-12 || (p.y - 8.0).abs() < 1e-12,
                "{p:?}"
            );
            assert!(
                (p.z - 2.0).abs() < 1e-12 || (p.z - 18.0).abs() < 1e-12,
                "{p:?}"
            );
        }
    }

    /// One edge of a block closing alone leaves all six faces: the two faces at its ends share a
    /// new edge and have five, each of its own two has one edge fewer, the two opposite those keep
    /// their four, and every corner still has three edges.
    #[test]
    fn an_edge_that_closes_hands_its_place_to_the_faces_at_its_ends() {
        let mut k = Kernel::default();
        let (mut front, block) = block_moved_in(&mut k);
        let images = moved_in(&front, &block, [4.0, 10.0, 20.0], 1.0);
        let e = front.edges[0].clone();
        let own: BTreeSet<FaceId> = e.faces.iter().copied().collect();
        let closing = Closing {
            at: 0.5,
            edges: BTreeSet::from([0]),
        };
        assert_eq!(front.close(&k, &closing, &images, 1.0).unwrap(), Ok(true));
        assert!(front.lost().is_empty() && front.rim().is_empty());
        let met: Vec<(usize, FrontEdge)> = front.met().map(|(i, e)| (i, e.clone())).collect();
        assert_eq!(met.len(), 1);
        assert!(met[0].1.faces.iter().all(|f| !own.contains(f)));
        assert_eq!(met[0].1.ends, e.ends);
        assert_eq!(front.between(met[0].0), met[0].1.faces);
        for &f in &front.faces {
            let (_, left) = front.sides(f, &BTreeSet::new());
            let want = if own.contains(&f) {
                3
            } else if met[0].1.faces.contains(&f) {
                5
            } else {
                4
            };
            assert_eq!(left.len(), want);
        }
        for c in e.ends {
            assert_eq!(front.at_corner(c).count(), 3);
        }
        // a block's faces at the ends of an edge are parallel, so no corner is on both
        assert_eq!(front.carried(&images, 0.0, 1.0), None);
        // one of them leaning towards the edge's own two instead, the two corners the closing made
        // are solved from the faces they lie on now, without S2
        let own_ways = own
            .iter()
            .fold(Vec3::ZERO, |sum, f| sum + front.planes[f].normal);
        let leaning = front.planes.get_mut(&met[0].1.faces[0]).unwrap();
        let way = leaning.normal + own_ways * 0.25;
        *leaning = datum::Plane::from_normal(leaning.origin, way).unwrap();
        let carried = front.carried(&images, 0.0, 1.0).unwrap();
        assert_eq!(carried.len(), 12);
        let mut solved = 0;
        for (i, ends) in carried {
            for (end, p) in ends.into_iter().enumerate() {
                let corner = front.edges[i].ends[end];
                if !e.ends.contains(&corner) {
                    continue;
                }
                solved += 1;
                let faces: BTreeSet<FaceId> = front
                    .at_corner(corner)
                    .flat_map(|(_, e)| e.faces.iter().copied())
                    .collect();
                assert_eq!(faces.len(), 3);
                for f in faces {
                    let plane = front.plane(f, 1.0).unwrap();
                    assert!((p - plane.origin).dot(plane.normal).abs() < 1e-12);
                }
            }
        }
        // three edges at each of the two
        assert_eq!(solved, 6);
    }
}
