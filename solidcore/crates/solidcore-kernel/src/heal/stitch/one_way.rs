//! Which free edges a sewing may join where more than two end on one curve, so that the faces it
//! joins can all face one way.
//!
//! Upstream: none (not in SMLib). `DoStitching` joins two free edges at a time, the first two a
//! vertex lists, one stretch of a line after the other. Sheets that end at different places on a
//! line make several stretches of it, each with sheets of its own. Two sheets joined on a line
//! run opposite ways along it, so where the stretches join A to B, B to C and C to A, no way of
//! turning the three faces agrees with all three joints. The faces then can't be oriented
//! ([`TopologyFailure::GatheredBothSides`](crate::error::topology::TopologyFailure)), or come out
//! facing different ways, and which happened depended on the order the sheets came in.
//!
//! [`OneWay`] holds which faces are known to agree, and turns down a pair that contradicts it.
//! Known, in this order:
//! - faces already joined where the sewing starts;
//! - faces whose free edges are the only two on a stretch: they are joined whatever else is;
//! - what follows from those where three or more end ([`implied`]): of two ways to turn one group
//!   of faces against another, the one that leaves fewer edges without a partner there;
//! - each joint the sewing makes, and what follows from it.
//!
//! **A sewing whose faces agree is left as it was.** It pairs all the edges of every stretch but
//! an odd one, so all that is known here is true of it, whichever way its separate parts are
//! turned, and none of its pairs is turned down. A ring of sheets with only two edges on every
//! stretch (a twisted band) has no other pairs to take: it is joined, and found not to be
//! orientable, as before.

use std::collections::{BTreeMap, BTreeSet};

use super::p2::RadialGlue;
use crate::kernel::Kernel;
use crate::nurbs::b_spline_surface_n_lib::p2::OrientType;
use crate::topology::brep::p1 as bp1;
use crate::topology::edgeuse::p1 as eu1;
use crate::topology::{edge, Brep, EdgeId, FaceId, VertexId};
use crate::Result;

/// A free edge on a stretch of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct End {
    edge: EdgeId,
    /// The face the edge is on.
    face: FaceId,
    /// Whether the use of the edge on the face's upper side runs along the line (the way the
    /// stretch's first edge's curve runs).
    along: bool,
}

/// What is known of the faces' sides, and the stretches where the sewing has a choice.
#[derive(Debug, Default)]
pub(super) struct OneWay {
    sides: Sides,
    /// The stretches three or more free edges lie on.
    stretches: Vec<Vec<End>>,
    /// Each edge on one of those, with the stretch it is on.
    at: BTreeMap<EdgeId, (usize, End)>,
    /// The stretches each face has an edge on.
    of_face: BTreeMap<FaceId, Vec<usize>>,
}

impl OneWay {
    /// What is known before `b`'s free edges are joined at `tolerance`; `None` where no three of
    /// them lie on one curve between the same vertices, so no pair is a choice. The vertices are
    /// already joined, so the edges of a stretch share both ends. `fast` is
    /// [`Stitch::fast_edge_compare`](super::p1::Stitch), `strict` whether edges farther apart
    /// than `tolerance` stay apart whatever their own tolerances.
    ///
    /// # Errors
    ///
    /// Those of the topology queries and of the edge gluing's own coincidence test.
    pub(super) fn before_joining(
        k: &mut Kernel,
        b: &Brep,
        tolerance: f64,
        fast: bool,
        strict: bool,
    ) -> Result<Option<Self>> {
        let groups = free_edges_between_the_same_vertices(b)?;
        if groups.iter().all(|g| g.len() < 3) {
            return Ok(None);
        }
        let mut one_way = Self::default();
        let mut pairs = Vec::new();
        for mut left in groups {
            // Edges between the same vertices can lie on several curves (two halves of a circle).
            while let Some(&first) = left.first() {
                let (on, off) = on_one_curve(k, b, first, &left, tolerance, fast, strict)?;
                match on.as_slice() {
                    [] | [_] => {}
                    [x, y] => pairs.push((*x, *y)),
                    _ => one_way.stretches.push(on),
                }
                left = off;
            }
        }
        if one_way.stretches.is_empty() {
            return Ok(None);
        }
        for (i, stretch) in one_way.stretches.iter().enumerate() {
            for end in stretch {
                one_way.at.insert(end.edge, (i, *end));
                one_way.of_face.entry(end.face).or_default().push(i);
            }
        }
        for e in bp1::edges(b, None)? {
            if !edge::is_manifold(b, e)? {
                continue;
            }
            if let [(f, x), (g, y)] = upper_uses(b, e)?.as_slice() {
                one_way.sides.join(*f, *g, x == y);
            }
        }
        for (x, y) in pairs {
            one_way.sides.join(x.face, y.face, x.along == y.along);
        }
        one_way.settle((0..one_way.stretches.len()).collect());
        Ok(Some(one_way))
    }

    /// Whether joining these two free edges contradicts what is known: their faces are known to
    /// lie the other way round to each other.
    pub(super) fn contradicts(&self, e: EdgeId, other: EdgeId) -> bool {
        let (Some((i, x)), Some((j, y))) = (self.at.get(&e), self.at.get(&other)) else {
            return false;
        };
        i == j
            && self
                .sides
                .turned(x.face, y.face)
                .is_some_and(|turned| turned != (x.along == y.along))
    }

    /// Takes note that the sewing joined these two edges.
    pub(super) fn joined(&mut self, e: EdgeId, other: EdgeId) {
        let (Some(&(_, x)), Some(&(_, y))) = (self.at.get(&e), self.at.get(&other)) else {
            return;
        };
        let moved = self.sides.join(x.face, y.face, x.along == y.along);
        self.settle(self.stretches_of(&moved));
    }

    fn stretches_of(&self, faces: &[FaceId]) -> Vec<usize> {
        faces
            .iter()
            .filter_map(|f| self.of_face.get(f))
            .flatten()
            .copied()
            .collect()
    }

    /// Adds what follows at the stretches `open`, and at those it bears on in turn. Each finding
    /// makes one group of two, so there are fewer of them than faces.
    fn settle(&mut self, mut open: Vec<usize>) {
        while let Some(i) = open.pop() {
            let Some(stretch) = self.stretches.get(i) else {
                continue;
            };
            if let Some((f, g, turned)) = implied(&self.sides, stretch) {
                let moved = self.sides.join(f, g, turned);
                open.push(i);
                open.extend(self.stretches_of(&moved));
            }
        }
    }
}

/// Faces in groups, each with whether it must be turned over to agree with its group's first face.
#[derive(Debug, Default)]
struct Sides {
    /// The group of each face that is not alone in its own, by its first face.
    of: BTreeMap<FaceId, (FaceId, bool)>,
    /// The faces of each group of two or more.
    groups: BTreeMap<FaceId, Vec<FaceId>>,
}

impl Sides {
    fn group(&self, f: FaceId) -> (FaceId, bool) {
        self.of.get(&f).copied().unwrap_or((f, false))
    }

    /// Whether one of the two faces must be turned over for them to agree; `None` where nothing
    /// ties them together.
    fn turned(&self, f: FaceId, g: FaceId) -> Option<bool> {
        let ((a, x), (b, y)) = (self.group(f), self.group(g));
        (a == b).then_some(x != y)
    }

    /// Ties the groups of `f` and `g` together, one of the two faces `turned` against the other;
    /// the faces whose group is another now (those of the smaller one). Nothing where the two are
    /// tied already, whichever way.
    fn join(&mut self, f: FaceId, g: FaceId, turned: bool) -> Vec<FaceId> {
        let ((a, x), (b, y)) = (self.group(f), self.group(g));
        if a == b {
            return Vec::new();
        }
        let size = |r: FaceId| self.groups.get(&r).map_or(1, Vec::len);
        let (keep, gone) = if size(a) < size(b) { (b, a) } else { (a, b) };
        let across = x ^ y ^ turned;
        let moved = self.groups.remove(&gone).unwrap_or_else(|| vec![gone]);
        for &m in &moved {
            let (_, own) = self.group(m);
            self.of.insert(m, (keep, own ^ across));
        }
        self.groups
            .entry(keep)
            .or_insert_with(|| vec![keep])
            .extend(&moved);
        moved
    }
}

/// Two groups of faces on `stretch` that nothing ties together yet, though only one way round
/// leaves as few edges open there as can be: a face of each, and whether one is turned.
///
/// Each joint takes one edge that runs along the line and one that runs against it, so a group
/// counts here as its edges along less its edges against, and what is left open is the sum of
/// the groups' counts, each taken either way round. Sheets of the heights 20 and 24 joined above
/// 14 count 0 below it. Two more sheets there then have to run opposite ways, before either is
/// joined to anything.
fn implied(sides: &Sides, stretch: &[End]) -> Option<(FaceId, FaceId, bool)> {
    let mut count: BTreeMap<FaceId, i64> = BTreeMap::new();
    for end in stretch {
        let (group, turned) = sides.group(end.face);
        *count.entry(group).or_default() += if end.along == turned { -1 } else { 1 };
    }
    count.retain(|_, n| *n != 0);
    let groups: Vec<(FaceId, i64)> = count.into_iter().collect();
    // (groups of the same counts have the same answer)
    let mut asked = BTreeSet::new();
    for (i, &(f, m)) in groups.iter().enumerate() {
        for (j, &(g, n)) in groups.iter().enumerate().skip(i + 1) {
            if !asked.insert((m.unsigned_abs(), n.unsigned_abs())) {
                continue;
            }
            let others = || {
                groups
                    .iter()
                    .enumerate()
                    .filter(|&(l, _)| l != i && l != j)
                    .map(|(_, &(_, n))| n.unsigned_abs())
            };
            let as_they_are = fewest_open((m + n).unsigned_abs(), others());
            let one_turned = fewest_open((m - n).unsigned_abs(), others());
            if as_they_are != one_turned {
                return Some((f, g, one_turned < as_they_are));
            }
        }
    }
    None
}

/// The least a sum of `first` and `others` comes to, each of the others added or taken away.
fn fewest_open(first: u64, others: impl Iterator<Item = u64>) -> u64 {
    let mut sums = BTreeSet::from([first]);
    for n in others {
        sums = sums
            .iter()
            .flat_map(|&sum| [sum + n, sum.abs_diff(n)])
            .collect();
    }
    sums.first().copied().unwrap_or(0)
}

/// The free edges of `b` that share both end vertices with another one, a list for each two
/// vertices, in the edge order.
fn free_edges_between_the_same_vertices(b: &Brep) -> Result<Vec<Vec<EdgeId>>> {
    let mut groups: Vec<Vec<EdgeId>> = Vec::new();
    let mut group_of: BTreeMap<[VertexId; 2], usize> = BTreeMap::new();
    for e in bp1::edges(b, None)? {
        if !edge::is_lamina(b, e)? {
            continue;
        }
        let (Some(v), Some(w)) = edge::start_end_vertices(b, e)? else {
            continue;
        };
        let next = groups.len();
        let i = *group_of.entry([v.min(w), v.max(w)]).or_insert(next);
        if i == next {
            groups.push(Vec::new());
        }
        if let Some(group) = groups.get_mut(i) {
            group.push(e);
        }
    }
    groups.retain(|g| g.len() > 1);
    Ok(groups)
}

/// The edges of `left` on the curve of `first` (one of them), and the others, by the edge
/// gluing's own test ([`RadialGlue::coincident`]).
fn on_one_curve(
    k: &mut Kernel,
    b: &Brep,
    first: EdgeId,
    left: &[EdgeId],
    tolerance: f64,
    fast: bool,
    strict: bool,
) -> Result<(Vec<End>, Vec<EdgeId>)> {
    let middle = edge::interval(b, first)?.evaluate(0.5);
    let glue = RadialGlue::at(k, b, first, middle, tolerance, fast)?;
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for &e in left {
        let t = if e == first {
            Some(middle)
        } else {
            glue.coincident(k, b, (first, middle), e)?
        };
        let Some(t) = t else {
            off.push(e);
            continue;
        };
        let (distance, runs_with) = glue.meets(k, b, (e, t))?;
        if strict && distance > tolerance {
            off.push(e);
            continue;
        }
        // (a free edge has one use on its face's upper side)
        if let [(face, along)] = upper_uses(b, e)?.as_slice() {
            on.push(End {
                edge: e,
                face: *face,
                along: *along == runs_with,
            });
        }
    }
    Ok((on, off))
}

/// The faces of `e` by its uses on their upper sides, each with whether the use runs the way the
/// edge's curve does. Two faces joined at an edge face the same way where these run opposite
/// ways: an edge use's radial partner runs against it.
fn upper_uses(b: &Brep, e: EdgeId) -> Result<Vec<(FaceId, bool)>> {
    let mut uses = Vec::new();
    for eu in edge::edgeuses(b, e, None, None)? {
        let Some(fu) = eu1::faceuse(b, eu)? else {
            continue;
        };
        if eu1::faceuse_orientation(b, fu)? != OrientType::Same {
            continue;
        }
        if let Some(face) = eu1::faceuse_face(b, fu)? {
            uses.push((face, eu1::orientation(b, eu)? == OrientType::Same));
        }
    }
    Ok(uses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(i: u32) -> FaceId {
        FaceId::from_index(i)
    }

    /// A stretch of a line where these faces have one edge each, running along it or against it.
    fn stretch(ends: &[(u32, bool)]) -> Vec<End> {
        ends.iter()
            .map(|&(f, along)| End {
                edge: EdgeId::from_index(f),
                face: face(f),
                along,
            })
            .collect()
    }

    /// 0 turned against 1 and 1 against 2 leaves 0 and 2 agreeing, in whichever order the three
    /// are tied and groups are merged; a tie that is there already is not made twice.
    #[test]
    fn faces_tied_through_others_know_how_they_lie() {
        for ties in [
            [(0, 1, true), (1, 2, true), (2, 3, false)],
            [(2, 3, false), (1, 2, true), (0, 1, true)],
            [(3, 2, false), (1, 0, true), (2, 1, true)],
        ] {
            let mut sides = Sides::default();
            assert_eq!(sides.turned(face(0), face(3)), None);
            for (f, g, turned) in ties {
                assert!(!sides.join(face(f), face(g), turned).is_empty());
            }
            assert_eq!(sides.turned(face(0), face(1)), Some(true));
            assert_eq!(sides.turned(face(0), face(2)), Some(false));
            assert_eq!(sides.turned(face(0), face(3)), Some(false));
            assert_eq!(sides.turned(face(1), face(3)), Some(true));
            assert!(sides.join(face(0), face(3), true).is_empty());
            assert_eq!(sides.turned(face(0), face(3)), Some(false));
            assert_eq!(sides.turned(face(0), face(4)), None);
        }
    }

    /// Sheets 0 and 1 are joined further up the line, so they run opposite ways along it. Below,
    /// 2 and 3 end there too: four edges leave none open only where 2 and 3 run opposite ways as
    /// well. With all edges stored as running along the line, that means turned against each
    /// other. A fifth sheet leaves one edge open whichever way it lies, so nothing follows of it.
    #[test]
    fn two_joined_sheets_tell_how_two_more_beside_them_lie() {
        let mut sides = Sides::default();
        sides.join(face(0), face(1), true);
        let four = stretch(&[(0, true), (1, true), (2, true), (3, true)]);
        let (f, g, turned) = implied(&sides, &four).unwrap();
        assert_eq!((f, g, turned), (face(2), face(3), true));
        let four = stretch(&[(2, true), (0, true), (3, false), (1, true)]);
        assert_eq!(implied(&sides, &four), Some((face(2), face(3), false)));
        sides.join(face(2), face(3), false);
        assert_eq!(implied(&sides, &four), None);

        let five = stretch(&[(0, true), (1, true), (2, true), (4, true), (5, true)]);
        assert_eq!(implied(&sides, &five), None);
        // three sheets, or four with nothing known, can be paired in any way
        assert_eq!(
            implied(
                &Sides::default(),
                &stretch(&[(0, true), (1, true), (2, true)])
            ),
            None
        );
        let four = stretch(&[(6, true), (7, true), (8, true), (9, true)]);
        assert_eq!(implied(&Sides::default(), &four), None);
    }

    /// Two sheets that run the same way along the line (joined to a third elsewhere) and two
    /// more: each of the two takes one of the others, so both others run against them. Joining
    /// the others to each other would leave two edges open.
    #[test]
    fn two_sheets_that_run_one_way_need_two_that_run_against_them() {
        let mut sides = Sides::default();
        sides.join(face(0), face(1), false);
        let ends = stretch(&[(2, true), (3, true), (0, true), (1, true)]);
        while let Some((f, g, turned)) = implied(&sides, &ends) {
            assert!(!sides.join(f, g, turned).is_empty());
        }
        for f in [2, 3] {
            assert_eq!(sides.turned(face(0), face(f)), Some(true), "{f}");
        }
        assert_eq!(sides.turned(face(2), face(3)), Some(false));
    }

    /// 3 and 2, 1 either way: 3 - 2 - 1 = 0; 5 and 1: 4.
    #[test]
    fn the_fewest_open_edges_are_the_least_sum() {
        assert_eq!(fewest_open(3, [2, 1].into_iter()), 0);
        assert_eq!(fewest_open(5, [1].into_iter()), 4);
        assert_eq!(fewest_open(1, [1, 1].into_iter()), 1);
        assert_eq!(fewest_open(2, std::iter::empty()), 2);
    }
}
