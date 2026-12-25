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
//! [`OneWay`] keeps a side for each such face on which the whole sewing works out: the faces joined
//! already agree, and every stretch can be joined up to its odd edge, for each joint takes one edge
//! that runs along the line and one that runs against it. A pair is turned down only where no such
//! sides are left with it, so a free pair can't leave a later stretch without partners.
//!
//! **Only faces that bound no closed space count.** Where the faces close up, a later pass joins
//! the faces left over onto shared edges, and which way the faces lie is decided on that: a first
//! pass that joins the wall between two rooms to one room here and to the other there has no one
//! way to face, and the two rooms come out right. A face that is the only one left at one of its
//! edges bounds no space: its two sides meet round that edge. Taken away, it leaves others the only
//! ones at their edges ([`open_faces`]). What is left at the end may close, and its lines are joined
//! as if this module were not there.
//!
//! **A sewing that is right without this is left as it was.** Among the open faces no edge gets a
//! third face later, so where the result is right its joints agree, and they are all the joints
//! each stretch can have. Its own sides then answer every question asked here on the way: none of
//! its pairs is turned down, and the pairs are taken in the same order.
//!
//! The search for sides is cut off after [`MOST_TURNS`] steps for one pair. The pair is then taken,
//! as without this module, and the stretches it upsets are not asked about any more.

use std::collections::{BTreeMap, BTreeSet};

use super::p2::RadialGlue;
use crate::kernel::Kernel;
use crate::nurbs::b_spline_surface_n_lib::p2::OrientType;
use crate::topology::brep::p1 as bp1;
use crate::topology::edgeuse::p1 as eu1;
use crate::topology::{edge, Brep, EdgeId, FaceId, VertexId};
use crate::Result;

/// How many groups of faces are turned over in the search for one pair's sides. Twelve rows of
/// sheets crossing twelve others, of four heights each, took up to 2746 in a model of the search.
const MOST_TURNS: usize = 5000;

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

/// Sides for the faces on which the sewing works out, and the stretches where it has a choice.
#[derive(Debug, Default)]
pub(super) struct OneWay {
    /// The faces tied to each other by the joints there are and those without a choice.
    sides: Sides,
    /// The faces turned over in the sides that work out.
    over: BTreeSet<FaceId>,
    /// The stretches three or more free edges lie on.
    stretches: Vec<Stretch>,
    /// Each edge on one of those, with the stretch it is on.
    at: BTreeMap<EdgeId, (usize, End)>,
    /// The stretches each face has an edge on.
    of_face: BTreeMap<FaceId, Vec<usize>>,
}

#[derive(Debug)]
struct Stretch {
    ends: Vec<End>,
    /// Whether [`OneWay::over`] works out here. Not where nothing does, or the search was cut off.
    asked: bool,
}

/// One bad stretch in the search ([`OneWay::work_out`]).
struct Level {
    /// The bad stretches there were.
    bad: Vec<usize>,
    /// The groups of which one must be turned over to mend it.
    ways: Vec<FaceId>,
    /// How many of them were tried; the last of those is turned over now.
    tried: usize,
}

impl OneWay {
    /// What is known before `b`'s free edges are joined at `tolerance`; `None` where no three of
    /// them lie on one curve between the same vertices on faces that bound no closed space, so no
    /// pair is asked about. The vertices are already joined, so the edges of a stretch share both
    /// ends. `fast` is [`Stitch::fast_edge_compare`](super::p1::Stitch), `strict` whether edges
    /// farther apart than `tolerance` stay apart whatever their own tolerances.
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
        let open = open_faces(b)?;
        let mut one_way = Self::default();
        let mut pairs = Vec::new();
        // The larger groups first: most bodies have such groups (the halves of a circle) and no
        // stretch with a choice, and are done without a look at the pairs.
        for larger in [true, false] {
            for group in groups.iter().filter(|g| (g.len() > 2) == larger) {
                if !larger && !on_faces_of(b, group, &open)? {
                    continue;
                }
                let mut left = group.clone();
                // Edges between the same vertices can lie on several curves.
                while let Some(&first) = left.first() {
                    let (on, off) = on_one_curve(k, b, first, &left, tolerance, fast, strict)?;
                    left = off;
                    if on.iter().any(|end| !open.contains(&end.face)) {
                        continue;
                    }
                    match on.as_slice() {
                        [] | [_] => {}
                        [x, y] => pairs.push((*x, *y)),
                        _ => one_way.add(on),
                    }
                }
            }
            if one_way.stretches.is_empty() {
                return Ok(None);
            }
        }
        for e in bp1::edges(b, None)? {
            if !edge::is_manifold(b, e)? {
                continue;
            }
            if let [(f, x), (g, y)] = upper_uses(b, e)?.as_slice() {
                if open.contains(f) && open.contains(g) {
                    one_way.tie(*f, *g, x == y);
                }
            }
        }
        for (x, y) in pairs {
            one_way.tie(x.face, y.face, x.along == y.along);
        }
        one_way.find_sides();
        Ok(Some(one_way))
    }

    /// Adds a stretch, not asked about yet.
    fn add(&mut self, ends: Vec<End>) {
        let i = self.stretches.len();
        for end in &ends {
            self.at.insert(end.edge, (i, *end));
            self.of_face.entry(end.face).or_default().push(i);
        }
        self.stretches.push(Stretch { ends, asked: false });
    }

    /// Finds sides that work out on every stretch, one stretch after the other. Where one can't be
    /// added to those before it, no sewing here is right, and it is left out.
    fn find_sides(&mut self) {
        for i in 0..self.stretches.len() {
            self.ask(i, true);
            if self.work_out(BTreeSet::new(), vec![i]) != Some(true) {
                self.ask(i, false);
            }
        }
    }

    fn ask(&mut self, i: usize, asked: bool) {
        if let Some(stretch) = self.stretches.get_mut(i) {
            stretch.asked = asked;
        }
    }

    /// Whether these two free edges may be joined: with their faces so, some sides still work out.
    /// Then [`Self::over`] is such sides, unless the search was cut off.
    pub(super) fn may_join(&mut self, e: EdgeId, other: EdgeId) -> bool {
        let (Some(&(i, x)), Some(&(j, y))) = (self.at.get(&e), self.at.get(&other)) else {
            return true;
        };
        if i != j {
            return true;
        }
        let turned = x.along == y.along;
        if let Some(known) = self.sides.turned(x.face, y.face) {
            return known == turned;
        }
        if (self.is_over(x.face) != self.is_over(y.face)) == turned {
            return true;
        }
        let (f, g) = (self.sides.group(x.face).0, self.sides.group(y.face).0);
        let smaller = self.sides.smaller(f, g);
        self.turn_over(smaller);
        let upset = self.stretches_of(smaller);
        match self.work_out(BTreeSet::from([f, g]), upset.clone()) {
            Some(true) => true,
            Some(false) => {
                self.turn_over(smaller);
                false
            }
            None => {
                for i in upset {
                    if self.is_bad(i) {
                        self.ask(i, false);
                    }
                }
                true
            }
        }
    }

    /// Takes note that the sewing joined these two edges.
    pub(super) fn joined(&mut self, e: EdgeId, other: EdgeId) {
        if let (Some(&(i, x)), Some(&(j, y))) = (self.at.get(&e), self.at.get(&other)) {
            if i == j {
                self.tie(x.face, y.face, x.along == y.along);
            }
        }
    }

    /// Ties two faces, one of them `turned` against the other. Where they were not tied and lie
    /// otherwise now, the smaller group is turned over (before [`Self::find_sides`] only: a pair
    /// [`Self::may_join`] let through lies so already).
    fn tie(&mut self, f: FaceId, g: FaceId, turned: bool) {
        let (a, b) = (self.sides.group(f).0, self.sides.group(g).0);
        if a != b && (self.is_over(f) != self.is_over(g)) != turned {
            self.turn_over(self.sides.smaller(a, b));
        }
        self.sides.join(f, g, turned);
    }

    fn is_over(&self, f: FaceId) -> bool {
        self.over.contains(&f)
    }

    /// Turns a group over, given by its first face.
    fn turn_over(&mut self, group: FaceId) {
        for f in self.sides.faces(group) {
            if !self.over.remove(&f) {
                self.over.insert(f);
            }
        }
    }

    /// The stretches a group has edges on.
    fn stretches_of(&self, group: FaceId) -> Vec<usize> {
        let on: BTreeSet<usize> = self
            .sides
            .faces(group)
            .iter()
            .filter_map(|f| self.of_face.get(f))
            .flatten()
            .copied()
            .collect();
        on.into_iter().collect()
    }

    /// 1 for an end that runs along the line on the side its face has now, -1 against it.
    fn way(&self, end: &End) -> i64 {
        if end.along == self.is_over(end.face) {
            -1
        } else {
            1
        }
    }

    /// The edges that run along stretch `i` less those that run against it, and what they come to
    /// where all but an odd one can be joined, 0 or 1.
    fn left_over(&self, stretch: &Stretch) -> (i64, u64) {
        let sum = stretch.ends.iter().map(|end| self.way(end)).sum();
        (sum, u64::from(stretch.ends.len() % 2 == 1))
    }

    /// Whether stretch `i` is asked about and the sides leave more edges open there than they must.
    fn is_bad(&self, i: usize) -> bool {
        self.stretches.get(i).is_some_and(|stretch| {
            let (sum, least) = self.left_over(stretch);
            stretch.asked && sum.unsigned_abs() > least
        })
    }

    /// Turns groups over until none of the stretches `bad`, or those upset on the way, is bad. The
    /// groups `held` stay. `Some(false)` where that can't be done, and `None` where the search was
    /// cut off; the sides are then as they were.
    ///
    /// A bad stretch has too many edges that run one way. One of the groups with edges to spare
    /// there must be turned over: each is tried, with those tried before it held as they were, so
    /// every choice of sides is met once.
    fn work_out(&mut self, mut held: BTreeSet<FaceId>, mut bad: Vec<usize>) -> Option<bool> {
        let mut levels: Vec<Level> = Vec::new();
        let mut turns = 0;
        loop {
            bad.retain(|&i| self.is_bad(i));
            if bad.is_empty() {
                return Some(true);
            }
            bad.sort_unstable();
            bad.dedup();
            let ways = self.fewest_ways_out(&bad, &held);
            levels.push(Level {
                bad: std::mem::take(&mut bad),
                ways,
                tried: 0,
            });
            // the next way at the deepest level that has one
            loop {
                let Some(mut level) = levels.pop() else {
                    return Some(false);
                };
                if let Some(&last) = level.tried.checked_sub(1).and_then(|t| level.ways.get(t)) {
                    self.turn_over(last);
                }
                let Some(&next) = level.ways.get(level.tried) else {
                    for way in &level.ways {
                        held.remove(way);
                    }
                    continue;
                };
                turns += 1;
                if turns > MOST_TURNS {
                    for level in &levels {
                        let last = level.tried.checked_sub(1).and_then(|t| level.ways.get(t));
                        if let Some(&last) = last {
                            self.turn_over(last);
                        }
                    }
                    return None;
                }
                held.insert(next);
                self.turn_over(next);
                level.tried += 1;
                bad.clone_from(&level.bad);
                bad.extend(self.stretches_of(next));
                levels.push(level);
                break;
            }
        }
    }

    /// The groups that can mend one of the `bad` stretches, of the stretch with the fewest; none
    /// where all of one stretch's turned over would not be enough.
    fn fewest_ways_out(&self, bad: &[usize], held: &BTreeSet<FaceId>) -> Vec<FaceId> {
        let mut fewest: Option<Vec<FaceId>> = None;
        for stretch in bad.iter().filter_map(|&i| self.stretches.get(i)) {
            let (sum, least) = self.left_over(stretch);
            let mut net: BTreeMap<FaceId, i64> = BTreeMap::new();
            for end in &stretch.ends {
                let (group, _) = self.sides.group(end.face);
                if !held.contains(&group) {
                    *net.entry(group).or_default() += self.way(end);
                }
            }
            net.retain(|_, n| *n != 0 && (*n > 0) == (sum > 0));
            let most: u64 = net.values().map(|n| 2 * n.unsigned_abs()).sum();
            if most + least < sum.unsigned_abs() {
                return Vec::new();
            }
            if fewest.as_ref().is_none_or(|f| net.len() < f.len()) {
                fewest = Some(net.into_keys().collect());
            }
        }
        fewest.unwrap_or_default()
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

    /// The faces of a group, given by its first face.
    fn faces(&self, group: FaceId) -> Vec<FaceId> {
        self.groups
            .get(&group)
            .cloned()
            .unwrap_or_else(|| vec![group])
    }

    /// The one of two groups with fewer faces, `b` where they have as many.
    fn smaller(&self, a: FaceId, b: FaceId) -> FaceId {
        let size = |group: FaceId| self.groups.get(&group).map_or(1, Vec::len);
        if size(a) < size(b) {
            a
        } else {
            b
        }
    }

    /// Whether one of the two faces must be turned over for them to agree; `None` where nothing
    /// ties them together.
    fn turned(&self, f: FaceId, g: FaceId) -> Option<bool> {
        let ((a, x), (b, y)) = (self.group(f), self.group(g));
        (a == b).then_some(x != y)
    }

    /// Ties the groups of `f` and `g` together, one of the two faces `turned` against the other.
    /// Nothing where the two are tied already, whichever way.
    fn join(&mut self, f: FaceId, g: FaceId, turned: bool) {
        let ((a, x), (b, y)) = (self.group(f), self.group(g));
        if a == b {
            return;
        }
        let gone = self.smaller(a, b);
        let keep = if gone == a { b } else { a };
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
    }
}

/// The vertices an edge runs between, in the ids' order; `None` for one without both.
fn between(b: &Brep, e: EdgeId) -> Result<Option<[VertexId; 2]>> {
    let (Some(v), Some(w)) = edge::start_end_vertices(b, e)? else {
        return Ok(None);
    };
    Ok(Some([v.min(w), v.max(w)]))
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
        let Some(ends) = between(b, e)? else {
            continue;
        };
        let next = groups.len();
        let i = *group_of.entry(ends).or_insert(next);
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

/// The faces of `b` that bound no closed space however its edges are joined: those that are the
/// only one at one of their edges, then those that are once these are taken away, and so on.
///
/// Edges between the same two vertices are taken for one here, on whatever curves they lie, and an
/// edge without vertices says nothing. Both only leave faces out.
fn open_faces(b: &Brep) -> Result<BTreeSet<FaceId>> {
    let mut uses: BTreeMap<[VertexId; 2], Vec<FaceId>> = BTreeMap::new();
    for e in bp1::edges(b, None)? {
        if let Some(ends) = between(b, e)? {
            let faces = upper_uses(b, e)?.into_iter().map(|(face, _)| face);
            uses.entry(ends).or_default().extend(faces);
        }
    }
    Ok(taken_away(uses.into_values().collect()))
}

/// [`open_faces`] of the faces listed for each edge, once for each use.
fn taken_away(mut edges: Vec<Vec<FaceId>>) -> BTreeSet<FaceId> {
    let mut of_face: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
    for (i, faces) in edges.iter().enumerate() {
        for &face in faces {
            of_face.entry(face).or_default().push(i);
        }
    }
    let mut open = BTreeSet::new();
    let mut look: Vec<usize> = (0..edges.len()).collect();
    while let Some(i) = look.pop() {
        let Some(&[alone]) = edges.get(i).map(Vec::as_slice) else {
            continue;
        };
        open.insert(alone);
        for &j in of_face.get(&alone).into_iter().flatten() {
            if let Some(faces) = edges.get_mut(j) {
                faces.retain(|&face| face != alone);
                look.push(j);
            }
        }
    }
    open
}

/// Whether each of these free edges is on one of `faces`.
fn on_faces_of(b: &Brep, edges: &[EdgeId], faces: &BTreeSet<FaceId>) -> Result<bool> {
    for &e in edges {
        if !upper_uses(b, e)?.iter().all(|(f, _)| faces.contains(f)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The edges of `left` on the curve of `first` (one of them), and the others, by the edge
/// gluing's own test at its own tolerance ([`RadialGlue::coincident_within`]).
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
            let within = if strict {
                tolerance
            } else {
                tolerance.max(edge::tolerance(b, first)? + edge::tolerance(b, e)?)
            };
            glue.coincident_within(k, b, (first, middle), e, within)?
        };
        let Some(t) = t else {
            off.push(e);
            continue;
        };
        let runs_with = glue.runs_along(k, b, (e, t))?;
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

    /// The stretches of a line on each of which these sheets have one edge, all running along it,
    /// and sides for them that work out. The edge of sheet `f` on stretch `i` is `edge(i, f)`.
    fn line(stretches: &[&[u32]]) -> OneWay {
        let mut one_way = OneWay::default();
        for (i, sheets) in (0..).zip(stretches) {
            let end = |&f: &u32| End {
                edge: edge(i, f),
                face: face(f),
                along: true,
            };
            match sheets {
                [x, y] => one_way.tie(face(*x), face(*y), true),
                _ => one_way.add(sheets.iter().map(end).collect()),
            }
        }
        one_way.find_sides();
        one_way
    }

    fn edge(stretch: u32, sheet: u32) -> EdgeId {
        EdgeId::from_index(100 * stretch + sheet)
    }

    /// Joins the first pair of each stretch that may be joined until none is left, the stretches in
    /// the order `visited`, as the sewing does; the edges left open on each, in the same order.
    fn sew(one_way: &mut OneWay, stretches: &[&[u32]], visited: &[usize]) -> Vec<usize> {
        let mut open = Vec::new();
        for &i in visited {
            let mut left: Vec<EdgeId> = stretches[i]
                .iter()
                .map(|&f| edge(u32::try_from(i).unwrap(), f))
                .collect();
            while let Some((x, y)) = first_pair(one_way, &left) {
                one_way.joined(x, y);
                left.retain(|&e| e != x && e != y);
            }
            open.push(left.len());
        }
        open
    }

    fn first_pair(one_way: &mut OneWay, left: &[EdgeId]) -> Option<(EdgeId, EdgeId)> {
        for (n, &x) in left.iter().enumerate() {
            for &y in left.iter().skip(n + 1) {
                if one_way.may_join(x, y) {
                    return Some((x, y));
                }
            }
        }
        None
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
                sides.join(face(f), face(g), turned);
            }
            assert_eq!(sides.turned(face(0), face(1)), Some(true));
            assert_eq!(sides.turned(face(0), face(2)), Some(false));
            assert_eq!(sides.turned(face(0), face(3)), Some(false));
            assert_eq!(sides.turned(face(1), face(3)), Some(true));
            sides.join(face(0), face(3), true);
            assert_eq!(sides.turned(face(0), face(3)), Some(false));
            assert_eq!(sides.turned(face(0), face(4)), None);
        }
    }

    /// Sheets 0, 1, 2 and 3 end at 20, 14, 24 and 11: 0 and 2 are alone above 14, so they are
    /// joined there and run opposite ways. Below 11 a joint of 0 to 1 leaves 2 to 3; between 11
    /// and 14 it is then 1 and 2 that must not be joined, for they run one way.
    #[test]
    fn three_sheets_are_not_joined_in_a_ring() {
        let stretches: [&[u32]; 3] = [&[0, 1, 2, 3], &[0, 1, 2], &[0, 2]];
        let mut one_way = line(&stretches);
        assert_eq!(one_way.stretches.len(), 2);
        assert!(one_way.may_join(edge(0, 0), edge(0, 1)));
        one_way.joined(edge(0, 0), edge(0, 1));
        assert!(!one_way.may_join(edge(1, 1), edge(1, 2)));
        assert!(one_way.may_join(edge(1, 0), edge(1, 1)));
        assert!(one_way.may_join(edge(0, 2), edge(0, 3)));
    }

    /// Six sheets on a line, from-to: 2-9, 0-6, 2-11, 0-9, 2-9, 0-5. Some pairs do no harm where
    /// they are but leave another stretch without partners. In whichever order the stretches come,
    /// each is joined up to its odd edge: 3, 6, 5 and 4 sheets leave 1, 0, 1 and 0.
    #[test]
    fn a_free_pair_leaves_partners_on_the_other_stretches() {
        let stretches: [&[u32]; 4] = [
            &[1, 3, 5],
            &[4, 2, 0, 1, 5, 3],
            &[4, 2, 0, 1, 3],
            &[4, 2, 0, 3],
        ];
        for (a, b, c, d) in [(0, 1, 2, 3), (3, 2, 1, 0), (1, 3, 0, 2), (2, 0, 3, 1)] {
            let visited = [a, b, c, d];
            let open = sew(&mut line(&stretches), &stretches, &visited);
            let least: Vec<usize> = visited.iter().map(|&i| stretches[i].len() % 2).collect();
            assert_eq!(open, least, "{visited:?}");
        }
    }

    /// Four sheets that are joined already so that all run one way along a line can't be joined
    /// there. The stretch is not asked about, so that the others still are.
    #[test]
    fn a_stretch_that_works_out_no_way_is_left_out() {
        let mut one_way = OneWay::default();
        one_way.tie(face(0), face(1), false);
        one_way.tie(face(1), face(2), false);
        one_way.tie(face(2), face(3), false);
        one_way.add(
            (0..4)
                .map(|f| End {
                    edge: edge(0, f),
                    face: face(f),
                    along: true,
                })
                .collect(),
        );
        one_way.find_sides();
        assert!(!one_way.stretches[0].asked);
        // known to run one way
        assert!(!one_way.may_join(edge(0, 0), edge(0, 1)));
        // an edge on no stretch with a choice
        assert!(one_way.may_join(edge(0, 0), edge(7, 1)));
    }

    /// Two rooms with a wall between them, a sheet standing on that wall's edge, and one on that
    /// sheet: the rooms may close, the two sheets can't. Without the far end of a room, that room
    /// is open too, one face after the other, and the other room stays.
    #[test]
    fn faces_round_a_space_are_not_open() {
        // faces 0 and 6 are the far ends, 3 the wall between; 1, 2 and 4, 5 the sides (a room seen
        // from above: each side meets both of its ends and the other side)
        let mut edges: Vec<Vec<FaceId>> = [
            vec![0, 1],
            vec![0, 2],
            vec![1, 2],
            vec![1, 3, 4, 7],
            vec![2, 3, 5],
            vec![4, 5],
            vec![4, 6],
            vec![5, 6],
            vec![7, 8],
            vec![7],
            vec![8],
        ]
        .into_iter()
        .map(|e| e.into_iter().map(face).collect())
        .collect();
        let open = |edges: &[Vec<FaceId>]| -> Vec<u32> {
            taken_away(edges.to_vec())
                .into_iter()
                .map(FaceId::index)
                .collect()
        };
        assert_eq!(open(&edges), [7, 8]);
        for faces in &mut edges {
            faces.retain(|&f| f != face(6));
        }
        assert_eq!(open(&edges), [4, 5, 7, 8]);
    }
}
