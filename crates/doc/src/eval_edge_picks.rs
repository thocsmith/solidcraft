//! The edges a feature picks on a surface, after a change before it: found again, and whether each
//! is certainly the edge that was picked (#37158).
//!
//! A pick keeps the name of its edge ([`Feature::edge_names`]). The free edges of one sheet face
//! share a name and differ only by a number, counted along the axis their middles spread widest
//! on, so a change of the sheet's proportions or of its outline can give an edge another's number.
//! The number alone can't tell. So a pick also keeps where it was ([`Feature::edge_refs`]): the
//! way its edge ran, its body's box, and which it was of the edges of that name that run its way
//! ([`crate::naming::EdgeRank`]). Where the pick is no longer on the edge that has the number, that
//! last finds the edge ([`PickBody::find`]), unless the body may have been turned; a pick kept
//! without it goes by the number, as it did. Name and place agreeing is an edge found again.
//!
//! Some features follow the name ([`followed`], and a path along edges). Others take the edge at
//! the picked point, whatever it is now ([`own_doubts`]). Neither changes here: where the edge a
//! feature takes isn't the one name and place lead to, or they disagree, it is used as it always
//! was, and the feature says it may be another edge.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashSet;

use solidcraft_geom::Aabb3;

use super::surface::seam_point;
use super::*;
use crate::Position;
use crate::name_lookup::{EdgeHit, clear_of_ends, locate_edge, locate_projected_edge, lookup_stopped, pick_reach};
use crate::naming::{Axis, EdgeNameIndex, EdgeRank, edge_name_index, edge_names_at, middle_of};
use crate::piece_names::strip_edge_number;

/// How many picks a warning names; the rest are counted.
const NAMED_PICKS: usize = 4;

/// What a feature keeps of some of its edge picks, one slot a pick: empty for a design saved
/// before it was kept.
#[derive(Clone, Copy)]
pub(super) struct Held<'a> {
    names: &'a [String],
    refs: &'a [EdgeRef],
    /// Whether each pick has a value of its own, so it matters which of them is on which edge.
    each_its_own: bool,
}

impl<'a> Held<'a> {
    /// What is kept of picks that keep nothing.
    pub(super) const NOTHING: Held<'static> = Held { names: &[], refs: &[], each_its_own: false };

    /// What `f` keeps of the `count` picks from its pick `first` on, which together are one chain
    /// or one set of edges.
    pub(super) fn of(f: &'a Feature, first: usize, count: usize) -> Self {
        // Places that aren't one a name were kept for other picks (0.72.0 changes only the names).
        let refs = if f.edge_refs.len() == f.edge_names.len() { slots(&f.edge_refs, first, count) } else { &[] };
        Held { names: slots(&f.edge_names, first, count), refs, each_its_own: false }
    }

    /// The same, of picks that each have a value of their own.
    pub(super) fn each_its_own(self) -> Self {
        Held { each_its_own: true, ..self }
    }

    /// The name kept of pick `i`, where there is one, and its place.
    pub(super) fn pick(&self, i: usize) -> Option<(&'a str, Option<&'a EdgeRef>)> {
        let name = self.names.get(i).filter(|n| !n.is_empty())?;
        Some((name, self.refs.get(i)))
    }
}

fn slots<T>(list: &[T], first: usize, count: usize) -> &[T] {
    let from = list.get(first..).unwrap_or_default();
    from.get(..count.min(from.len())).unwrap_or_default()
}

/// The picks a feature can't be sure of, to be said in its result.
#[derive(Default)]
pub(super) struct Doubts {
    /// Where the edge was picked, and a point on the edge its name gives now when the pick is not
    /// on that one.
    another: Vec<(Vec3, Option<Vec3>)>,
    /// Where the edge was picked, when its name gives no edge now.
    lost: Vec<Vec3>,
}

impl Doubts {
    /// `hit` may not be the edge picked at `p`. An edge picked twice is said once.
    fn may_be_another(&mut self, p: Vec3, hit: &EdgeHit) {
        if !self.another.iter().any(|(was, _)| *was == p) {
            self.another.push((p, (!hit.on_point).then_some(hit.point)));
        }
    }

    /// The name of the edge picked at `p` gives none.
    fn is_lost(&mut self, p: Vec3) {
        if !self.lost.contains(&p) {
            self.lost.push(p);
        }
    }

    /// Adds what there is to say to the feature's `warning`.
    pub(super) fn say(self, warning: &mut Option<String>) {
        if !self.another.is_empty() {
            let each = self.another.iter().map(|(was, now)| match now {
                Some(now) => format!("{} (now the edge through {})", seam_point(*was), seam_point(*now)),
                None => seam_point(*was),
            });
            append_warning(warning, format!("may be on a different edge than was picked: {}; check it, or pick it again", listed(each.collect())));
        }
        if !self.lost.is_empty() {
            let each = self.lost.iter().map(|was| seam_point(*was)).collect();
            append_warning(
                warning,
                format!(
                    "the edge picked is no longer found by its name, so the edge at the point is used: {}; check it, or pick it again",
                    listed(each)
                ),
            );
        }
    }
}

/// The first few of `items`, and how many more there are.
fn listed(mut items: Vec<String>) -> String {
    let more = items.len().saturating_sub(NAMED_PICKS);
    items.truncate(NAMED_PICKS);
    let said = items.join(", ");
    if more > 0 { format!("{said} and {more} more") } else { said }
}

/// A body picks are looked for on, its exact box measured once, when a pick first needs it.
pub(super) struct PickBody<'a> {
    b: &'a ModelBody,
    bounds: OnceCell<Option<Aabb3>>,
    middles: OnceCell<Vec<Vec3>>,
}

/// How a feature looks for the edge of a name.
type ByName = fn(&ModelBody, &str, Vec3) -> std::result::Result<EdgeHit, String>;

impl<'a> PickBody<'a> {
    pub(super) fn of(b: &'a ModelBody) -> Self {
        PickBody { b, bounds: OnceCell::new(), middles: OnceCell::new() }
    }

    /// The edge picked at `p` that is kept by its name and its place: the one `by_name` finds, while
    /// the pick is still on it, else the one with its rank now ([`Self::ranked`]), else the one
    /// `by_name` finds after all.
    pub(super) fn find(&self, (name, place): (&str, Option<&EdgeRef>), p: Vec3, by_name: ByName) -> Option<EdgeHit> {
        let named = by_name(self.b, name, p).ok();
        let Some(held) = place.filter(|held| held.rank.is_some()) else { return named };
        let still_there = |hit: &EdgeHit| hit.on_point && away_from_ends(self.b, hit.edge, p) && runs_the_same_way(&self.b.body, hit.edge, held);
        if named.as_ref().is_some_and(still_there) {
            return named;
        }
        self.ranked(name, held).and_then(|edge| self.hit_alone(edge, p)).or(named)
    }

    /// Edge `edge` for the pick at `p`, with a point that picks no other edge: the pick while it is on
    /// the edge and clear of its ends, else the edge's middle. `None` where that can't be measured.
    fn hit_alone(&self, edge: usize, p: Vec3) -> Option<EdgeHit> {
        let on_point = kernel::edge_distance(&self.b.body, edge, p).ok()?? < pick_reach(self.b);
        let point = if on_point && away_from_ends(self.b, edge, p) { p } else { kernel::edge_middle(&self.b.body, edge).ok()?? };
        Some(EdgeHit { edge, point, verified: false, on_point })
    }

    /// The edges that share the name `name` but for its number.
    fn sharing(&self, name: &str) -> Vec<usize> {
        let shared = strip_edge_number(name);
        let names = edge_name_index(self.b);
        names.names.iter().enumerate().filter(|(_, n)| strip_edge_number(n) == shared).map(|(edge, _)| edge).collect()
    }

    /// Those of `edges` that run exactly as `held` says. One that runs nearly so isn't counted: a limit
    /// at any angle a sheet can have would leave the count to rounding.
    fn alike(&self, edges: &[usize], held: &EdgeRef) -> Vec<usize> {
        edges.iter().copied().filter(|edge| runs_the_same_way(&self.b.body, *edge, held)).collect()
    }

    /// The edge that now has the rank `held` keeps, among the edges like the one of that name
    /// `name`. `None` where no rank is kept or it no longer tells: there are more or fewer of them,
    /// none runs as it did, the name was given another number, or the body may have been turned.
    fn ranked(&self, name: &str, held: &EdgeRef) -> Option<usize> {
        let rank = held.rank.filter(|rank| edge_number(name) == Some(rank.number))?;
        let reach = pick_reach(self.b);
        if may_be_turned(held, &self.bounds()?, rank.along, reach) {
            return None;
        }
        rank.find(self.middles(), &self.alike(&self.sharing(name), held), reach)
    }

    /// Each edge's middle, by which edges of one name are put in order.
    fn middles(&self) -> &[Vec3] {
        self.middles.get_or_init(|| self.b.body.edge_faces_and_points().iter().map(|(_, points)| middle_of(points)).collect())
    }

    fn bounds(&self) -> Option<Aabb3> {
        *self.bounds.get_or_init(|| self.b.body.exact_bounds().ok())
    }

    /// The way edge `edge` runs, the body's box, and its rank where its name has a number, to know
    /// the edge by later.
    fn held(&self, edge: usize) -> EdgeRef {
        let dir = self.b.body.edge_line(edge).map_or(Vec3::ZERO, |line| line.direction);
        let Some(now) = self.bounds() else { return EdgeRef::NONE };
        let held = EdgeRef { dir, min: now.min, max: now.max, rank: None };
        EdgeRef { rank: self.rank(edge, &held), ..held }
    }

    /// The rank of edge `edge`, which runs as `held` says, among the edges of its name.
    fn rank(&self, edge: usize, held: &EdgeRef) -> Option<EdgeRank> {
        let names = edge_name_index(self.b);
        let name = names.names.get(edge)?;
        let number = edge_number(name)?;
        let sharing = self.sharing(name);
        EdgeRank::of(self.middles(), &sharing, &self.alike(&sharing, held), edge, held.dir, number, pick_reach(self.b))
    }

    /// Edge `edge` as the one taken for the pick at `p`: with a point on it, the pick itself while
    /// it lies on it.
    fn hit(&self, edge: usize, p: Vec3) -> EdgeHit {
        let on_point = kernel::edge_distance(&self.b.body, edge, p).ok().flatten().is_some_and(|d| d < pick_reach(self.b));
        let middle = || kernel::edge_middle(&self.b.body, edge).ok().flatten().unwrap_or(p);
        EdgeHit { edge, point: if on_point { p } else { middle() }, verified: false, on_point }
    }

    /// Whether the name of the edge picked at `p` still leads to that edge: whether `hit`, the edge
    /// it finds, is by its place too the one picked, which ran and lay as `same` holds. `None` where
    /// that can't be measured.
    fn name_leads_to_it(&self, hit: &EdgeHit, p: Vec3, same: &SameName) -> Option<bool> {
        if !same.like(hit.edge) {
            return Some(false);
        }
        // Away from its ends, the pick is on this edge and no other.
        if hit.on_point && away_from_ends(self.b, hit.edge, p) {
            return Some(true);
        }
        // A body moved or stretched as a whole carries the pick with it, onto its edge.
        let now = self.bounds()?;
        let carried = carried_in_box(same.held, &now, p);
        let off = same.distance(hit.edge, carried)?;
        if off <= pick_reach(self.b) {
            return Some(true);
        }
        // Else its outline changed. The pick may still lie where it was, on another of them.
        if edge_through(self.b, p).is_some_and(|there| there != hit.edge && same.edges().any(|edge| edge == there) && same.like(there)) {
            return Some(false);
        }
        // The number is the picked edge's while no edge like it lies nearer and it counts along the
        // same axis.
        let nearer = |edge: usize| edge != hit.edge && same.like(edge) && same.distance(edge, carried).is_some_and(|d| d < off);
        Some(same.numbered && !same.edges().any(nearer) && same.counts_as_it_did(&now))
    }

    /// Whether the edge a feature takes for the pick at `p` is by its place the edge picked, when
    /// the name doesn't lead there: of the edges that can have been it, none lies as near to the
    /// pick, where it was or where the body has carried it. Not where the number still tells and
    /// leads to another of them (`named`): then nothing says which of the two moved.
    fn place_leads_to_it(&self, taken: &Taken, named: Option<&EdgeHit>, p: Vec3, same: &SameName) -> bool {
        let ours = |e: &usize| taken.with.contains(e) && same.like(*e);
        if !same.numbered || !same.edges().any(|e| ours(&e)) {
            return false;
        }
        let Some(now) = self.bounds() else { return true };
        if named.is_some_and(|n| !taken.with.contains(&n.edge) && same.like(n.edge) && same.counts_as_it_did(&now)) {
            return false;
        }
        let carried = carried_in_box(same.held, &now, p);
        let strays = |e: usize| Some(same.distance(e, p)?.min(same.distance(e, carried)?));
        let Some(off) = same.edges().filter(ours).filter_map(strays).reduce(f64::min) else { return true };
        let off = off.max(pick_reach(self.b));
        !same.edges().any(|e| !taken.with.contains(&e) && same.like(e) && strays(e).is_some_and(|d| d < off))
    }

    /// Whether the body is as it was when an edge was picked at `p`, and an edge there (one of
    /// `taken`, where that is known) still runs as `held` says.
    fn unchanged_at(&self, p: Vec3, held: &EdgeRef, taken: Option<&[usize]>) -> bool {
        let reach = pick_reach(self.b);
        held.is_kept()
            && self.bounds().is_some_and(|now| now.min.dist(held.min) <= reach && now.max.dist(held.max) <= reach)
            && edge_through(self.b, p)
                .is_some_and(|there| taken.is_none_or(|edges| edges.contains(&there)) && runs_as_held(&self.b.body, there, held))
    }

    /// Whether the edge at `p` has the name `name` but for its number, and runs as the picked one did
    /// (`held`, where that is kept): a piece of that edge, cut in two since, or that edge numbered
    /// otherwise.
    fn has_piece_at(&self, p: Vec3, name: &str, held: Option<&EdgeRef>) -> bool {
        edge_through(self.b, p).is_some_and(|edge| {
            let now = edge_name_index(self.b);
            now.names.get(edge).is_some_and(|now| strip_edge_number(now) == strip_edge_number(name))
                && held.is_none_or(|r| !r.is_kept() || runs_like(&self.b.body, edge, r))
        })
    }

    /// Whether the pick at `p` lies on what is taken for it, on an edge that shares the picked one's
    /// name and runs as it did. Whatever became of the number, that is the edge picked: a hole or a
    /// notch added elsewhere on the face, or a face made longer, renumbers its edges and leaves this
    /// one where it was. (Another such edge that comes to lie on that very point can't be told from it.)
    fn lies_on(&self, taken: &Taken, p: Vec3, same: &SameName) -> bool {
        let on = |edge: usize| same.distance(edge, p).is_some_and(|d| d <= pick_reach(self.b)) && away_from_ends(self.b, edge, p);
        same.edges().any(|e| taken.with.contains(&e) && same.like(e) && on(e))
    }
}

/// The edges of a body with one name but for their numbers, one of which was picked and ran and lay
/// as `held` says: only they can have taken its number.
struct SameName<'b> {
    b: &'b ModelBody,
    held: &'b EdgeRef,
    all: std::sync::Arc<EdgeNameIndex>,
    /// The name without a number, and whether the edge asked for had one.
    name: String,
    numbered: bool,
    /// Whether none of them runs as the picked one did ([`Self::like`]), once asked.
    turned: OnceCell<bool>,
}

impl<'b> SameName<'b> {
    /// The edges of `b` that share `name`.
    fn of(b: &'b ModelBody, name: &str, held: &'b EdgeRef) -> Self {
        let shared = strip_edge_number(name);
        SameName { b, held, all: edge_name_index(b), name: shared.to_string(), numbered: shared.len() != name.len(), turned: OnceCell::new() }
    }

    /// The edges that share the name of edge `edge`, with [`Self::of`]. `None` past the edges.
    fn of_edge(b: &'b ModelBody, edge: usize, held: &'b EdgeRef) -> Option<Self> {
        edge_name_index(b).names.get(edge).map(|name| Self::of(b, name, held))
    }

    fn edges(&self) -> impl Iterator<Item = usize> + '_ {
        self.all.names.iter().enumerate().filter(move |(_, n)| strip_edge_number(n) == self.name.as_str()).map(|(edge, _)| edge)
    }

    /// Whether `edge` runs as the picked one did. Where none of them does the face was turned, and
    /// the way they run tells nothing: then every one does.
    fn like(&self, edge: usize) -> bool {
        let runs = |edge: usize| runs_like(&self.b.body, edge, self.held);
        runs(edge) || *self.turned.get_or_init(|| !self.edges().any(runs))
    }

    /// How far `at` is from `edge`; `None` where that can't be measured, which raises no doubt.
    fn distance(&self, edge: usize, at: Vec3) -> Option<f64> {
        kernel::edge_distance(&self.b.body, edge, at).ok().flatten()
    }

    /// Whether the numbers count along the axis they did, in the body's box `now`. Edges that all
    /// run one way are counted across it, whatever the body's box.
    fn counts_as_it_did(&self, now: &Aabb3) -> bool {
        widest(self.held.max - self.held.min) == widest(now.size()) || self.edges().all(|edge| self.like(edge))
    }
}

/// What a feature takes for one of its picks now.
struct Taken<'b, 'a> {
    on: &'b PickBody<'a>,
    /// The edge the pick is on, or nearest.
    hit: EdgeHit,
    /// Every edge the pick stands for: that one alone, or the whole outline of a hole.
    with: Vec<usize>,
    /// Whether the point alone gave it, whatever the name finds.
    by_point: bool,
}

/// One pick with a name, to be judged by what is kept of its edge.
struct Pick<'b, 'a> {
    at: Vec3,
    name: &'b str,
    place: Option<&'b EdgeRef>,
    /// The edge the name finds now.
    named: Option<EdgeHit>,
    taken: Taken<'b, 'a>,
}

impl Pick<'_, '_> {
    /// The pick's place, where one is kept that it can be judged by. One whose box doesn't hold the
    /// pick isn't: 0.72.0 takes an edge picked again and leaves the old place.
    fn place(&self) -> Option<&EdgeRef> {
        self.place.filter(|r| r.is_kept() && in_ref_box(r, self.at))
    }

    /// The edges that can have been the picked one.
    fn same_name<'s>(&'s self, held: &'s EdgeRef) -> Option<SameName<'s>> {
        let b = self.taken.on.b;
        match &self.named {
            Some(hit) => SameName::of_edge(b, hit.edge, held),
            None => Some(SameName::of(b, self.name, held)),
        }
    }

    /// Whether the edge taken is certainly the edge picked. An edge known by its faces' exact
    /// history alone needs no place; else a pick that keeps none has nothing to be judged by, and
    /// neither has one of which nothing can be measured.
    fn is_the_picked(&self) -> bool {
        let takes_the_named = self.named.as_ref().is_some_and(|n| self.taken.with.contains(&n.edge));
        let known = self.named.as_ref().is_some_and(|n| n.verified);
        if known && takes_the_named {
            return true;
        }
        let Some(held) = self.place() else { return true };
        if known {
            return false;
        }
        let Some(same) = self.same_name(held) else { return true };
        let on = self.taken.on;
        if let Some(named) = &self.named {
            match on.name_leads_to_it(named, self.at, &same) {
                Some(true) => return takes_the_named,
                Some(false) => {}
                None => return true,
            }
        }
        if on.lies_on(&self.taken, self.at, &same) {
            return true;
        }
        // The one edge of its name, found by the point as well.
        if self.taken.by_point && takes_the_named && !same.numbered && runs_like(&on.b.body, self.taken.hit.edge, held) {
            return true;
        }
        (self.named.is_none() && on.unchanged_at(self.at, held, Some(&self.taken.with)))
            || on.place_leads_to_it(&self.taken, self.named.as_ref(), self.at, &same)
    }

    /// Whether the picks take every edge that can have been this one (`taken`, each edge with its
    /// body), so it is among them whichever it is: all the edges of a sheet stay all its edges when
    /// they trade numbers.
    fn is_among(&self, taken: &HashSet<(*const ModelBody, usize)>) -> bool {
        let Some(same) = self.place().and_then(|held| self.same_name(held)) else { return false };
        let b: *const ModelBody = self.taken.on.b;
        same.numbered && same.edges().all(|e| taken.contains(&(b, e)) || !same.like(e))
    }
}

/// Puts into `doubts` each of `picks`, one chain or set of edges (unless `each_its_own`), whose edge
/// may not be the one picked.
fn judge(picks: &[Pick], each_its_own: bool, doubts: &mut Doubts) -> Result<()> {
    let taken: OnceCell<HashSet<(*const ModelBody, usize)>> = OnceCell::new();
    let all_taken = || picks.iter().flat_map(|p| p.taken.with.iter().map(move |e| (std::ptr::from_ref(p.taken.on.b), *e))).collect();
    for pick in picks {
        if pick.is_the_picked() {
            continue;
        }
        go_on()?;
        if pick.named.is_none() {
            doubts.is_lost(pick.at);
        } else if each_its_own || !pick.is_among(taken.get_or_init(all_taken)) {
            doubts.may_be_another(pick.at, &pick.taken.hit);
        }
    }
    Ok(())
}

/// Whether a pick at `p`, on edge `edge` of `b`, is on no other edge that meets it: clear of its
/// ends, or anywhere on an edge that closes on itself (a hole's rim), whose one vertex, often just
/// where a rim is picked, is no corner.
fn away_from_ends(b: &ModelBody, edge: usize, p: Vec3) -> bool {
    clear_of_ends(b, edge, p) || b.body.topology().edge_vertices(edge).is_some_and(|[start, end]| start == end)
}

/// The edge of `b` that `p` lies on, and no other that meets it there. `None` for a mesh body.
fn edge_through(b: &ModelBody, p: Vec3) -> Option<usize> {
    let (d, edge) = kernel::comb_edge_near(&b.body, p).ok().flatten()?;
    (d <= pick_reach(b) && away_from_ends(b, edge, p)).then_some(edge)
}

/// The axis (0 to 2) a box of size `size` is widest along, the first of equal ones. The edges of one
/// name are numbered along the axis their middles spread widest on ([`crate::naming`]): for a face
/// alone in its body mostly this one, for one face of several maybe another. How the middles
/// spread when the edge was picked isn't kept.
fn widest(size: Vec3) -> usize {
    if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    }
}

/// The number `name` gives its edge among those between the same faces (`~k`).
fn edge_number(name: &str) -> Option<u32> {
    name.get(strip_edge_number(name).len()..)?.strip_prefix('~')?.parse().ok()
}

/// Whether edge `edge` of `b` runs exactly the way the edge `held` was kept of did; a curved one, as a
/// curved one.
fn runs_the_same_way(b: &Body, edge: usize, held: &EdgeRef) -> bool {
    runs_like(b, edge, held) && runs_as_held(b, edge, held)
}

/// Whether the body whose box was `held`'s and is `now` may have been turned since, and not only
/// resized. Turned, its edges can run as others did, and the first of them along an axis can be the
/// last. A body only resized has one end of its box, or the middle, where it was along `along`, and of
/// any two axes it keeps one size, or an end along both. Sizes that come back on each other's axis
/// are a quarter turn's as well as a resize's. One moved along `along` and resized is taken for turned
/// too; one turned about the very middle of its box isn't always.
fn may_be_turned(held: &EdgeRef, now: &Aabb3, along: Axis, reach: f64) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() <= reach;
    // The size along an axis then and now, and whether the box begins or ends where it did.
    let axis = |min: f64, max: f64, now_min: f64, now_max: f64| (max - min, now_max - now_min, close(min, now_min) || close(max, now_max));
    let centred = |min: f64, max: f64, now_min: f64, now_max: f64| close(min + max, now_min + now_max);
    let x = axis(held.min.x, held.max.x, now.min.x, now.max.x);
    let y = axis(held.min.y, held.max.y, now.min.y, now.max.y);
    let z = axis(held.min.z, held.max.z, now.min.z, now.max.z);
    let stays = match along {
        Axis::X => x.2 || centred(held.min.x, held.max.x, now.min.x, now.max.x),
        Axis::Y => y.2 || centred(held.min.y, held.max.y, now.min.y, now.max.y),
        Axis::Z => z.2 || centred(held.min.z, held.max.z, now.min.z, now.max.z),
    };
    !stays
        || [(x, y), (y, z), (z, x)].into_iter().any(|((was_u, now_u, u_in_place), (was_v, now_v, v_in_place))| {
            let differ = !close(was_u, was_v);
            let exchanged = differ && (close(now_u, was_v) || close(now_v, was_u));
            let size_kept = differ && (close(now_u, was_u) || close(now_v, was_v));
            exchanged || !(size_kept || (u_in_place && v_in_place))
        })
}

/// Points on the edges picked at `picks`, where the edges are now (#33103). A pick whose edge
/// was named when it was picked is that edge wherever a change before the feature has moved it
/// ([`PickBody::find`]): the pick itself while it still lies on the edge, else the edge's middle.
/// A pick with no name, or whose name finds no edge of `bodies` now, is the point it was, and the
/// edge nearest that, as before names were kept. Every named pick that may not be the edge it was
/// goes into `doubts`, and changes no point.
///
/// # Errors
/// A lookup that was stopped: what it didn't find is no doubt.
pub(super) fn followed(bodies: &[&ModelBody], held: Held, picks: &[Position], doubts: &mut Doubts) -> Result<Vec<Vec3>> {
    let on: Vec<PickBody> = bodies.iter().map(|b| PickBody::of(b)).collect();
    let mut out = Vec::with_capacity(picks.len());
    let mut found = Vec::with_capacity(picks.len());
    for (i, at) in picks.iter().map(|p| p.0).enumerate() {
        let Some((name, place)) = held.pick(i) else {
            out.push(at);
            continue;
        };
        if let Some((on, hit)) = on.iter().find_map(|on| Some((on, on.find((name, place), at, locate_edge)?))) {
            out.push(hit.point);
            found.push(Pick { at, name, place, named: Some(hit), taken: Taken { on, hit, with: vec![hit.edge], by_point: false } });
            continue;
        }
        let still_there = |on: &PickBody| place.is_some_and(|r| on.unchanged_at(at, r, None)) || on.has_piece_at(at, name, place);
        if !on.iter().any(still_there) {
            go_on()?;
            doubts.is_lost(at);
        }
        out.push(at);
    }
    judge(&found, held.each_its_own, doubts)?;
    Ok(out)
}

/// `Err` when the evaluation is being stopped.
fn go_on() -> Result<()> {
    if lookup_stopped() { Err(kernel::KernelError::Stopped("edge lookup cancelled".into()).into()) } else { Ok(()) }
}

/// What is kept of each of the edges of `bodies` picked at `picks`: its name and where it is.
/// Nothing ([`EdgeRef::NONE`], an empty name) for a pick that lies on no edge with a name that
/// finds it again.
pub(super) fn kept_at(bodies: &[&ModelBody], picks: &[Position]) -> Vec<(EdgeRef, String)> {
    let on: Vec<PickBody> = bodies.iter().map(|b| PickBody::of(b)).collect();
    let kept = |on: &PickBody, at: Vec3| {
        let name = edge_names_at(on.b, &[at]).pop().filter(|n| !n.is_empty())?;
        let hit = locate_edge(on.b, &name, at).ok().filter(|hit| hit.on_point)?;
        Some((on.held(hit.edge), name))
    };
    picks.iter().map(|p| on.iter().find_map(|b| kept(b, p.0)).unwrap_or_else(nothing_kept)).collect()
}

fn nothing_kept() -> (EdgeRef, String) {
    (EdgeRef::NONE, String::new())
}

/// How a feature takes the edges of a list of picks.
#[derive(Clone, Copy)]
enum Takes {
    /// The edge nearest the point, as a chain of edges is picked ([`kernel::chain`]).
    Nearest,
    /// The edge a blend takes ([`kernel::blend_edges`]), as edges to open are picked.
    Blended,
    /// The hole of this face whose edges come nearest the point ([`kernel::untrim`]).
    Hole(usize),
    /// Each edge by its name, the point left where it finds none ([`edge_path_chain`]).
    Path,
}

/// A list of picks a feature finds the edges of itself, on the body as the feature reads it.
struct Own<'a> {
    body: Cow<'a, ModelBody>,
    picks: &'a [Position],
    takes: Takes,
    /// Whether each pick has a value of its own (a ruled surface's `far`).
    each_its_own: bool,
}

/// The lists of edge picks of a feature of `kind` in component `component` that takes its edges by
/// the points alone ([`FeatureKind::takes_edges_by_point`]) or follows them as a path, in `st`, the
/// model before it. Empty for any other, and for one whose body isn't there: that one says so itself.
fn own_picks<'a>(doc: &Document, st: &'a ModelState, component: u64, kind: &'a FeatureKind) -> Vec<Own<'a>> {
    let kept = |body: &crate::BodyName| st.body(&body.0).map(Cow::Borrowed);
    let shown = |body: &crate::BodyName| body_shown_in(doc, st, component, body).ok();
    let list = |body: Option<Cow<'a, ModelBody>>, picks: &'a [Position], takes| body.map(|body| Own { body, picks, takes, each_its_own: false });
    let lists = match kind {
        FeatureKind::SurfaceRuled { body, edges, far, shown_pick, .. } => {
            let own = list(if *shown_pick { shown(body) } else { kept(body) }, edges, Takes::Nearest);
            vec![own.map(|own| Own { each_its_own: far.iter().any(Option::is_some), ..own })]
        }
        FeatureKind::SurfaceBlend { from, to, .. } => {
            [from, to].map(|side| list(shown(&side.body), &side.edges, Takes::Nearest)).into_iter().collect()
        }
        FeatureKind::SurfaceMatch { target, edges, .. } => vec![list(kept(target), edges, Takes::Nearest)],
        FeatureKind::Unstitch { body, faces, edges } if faces.is_empty() => vec![list(kept(body), edges, Takes::Blended)],
        FeatureKind::SurfaceUntrim { face, holes: Some(holes), in_place, shown_pick, .. } => {
            // Untrimmed where it is, a surface is read in its own frame.
            let own = kept(&face.body);
            let stays = *in_place && own.as_ref().is_some_and(|b| b.body.is_surface());
            let body = if *shown_pick && !stays { shown(&face.body) } else { own };
            let on = body.as_ref().and_then(|b| crate::appearance::face_index_at(b, face.point.0));
            vec![on.and_then(|on| list(body, holes, Takes::Hole(on)))]
        }
        kind => kind.edge_path().map(|(body, edges)| list(shown(body), edges, Takes::Path)).into_iter().collect(),
    };
    lists.into_iter().collect::<Option<Vec<_>>>().unwrap_or_default()
}

impl Takes {
    /// The edge taken for a pick at `p` on `b`, and every edge that stands for. `None` where there is
    /// none near enough.
    fn at(self, b: &ModelBody, p: Vec3) -> Option<(usize, Vec<usize>)> {
        let one = |edge: usize| (edge, vec![edge]);
        match self {
            Takes::Nearest | Takes::Path => Some(one(kernel::chain(&b.body, &[p]).ok()?.first()?.0)),
            Takes::Blended => Some(one(*kernel::blend_edges(&b.body, &[p]).ok()?.first()?)),
            Takes::Hole(face) => {
                let loops = b.body.topology().face_edge_loops(face)?;
                let mut best: Option<(f64, usize, &Vec<(u32, bool)>)> = None;
                for hole in loops.get(1..)? {
                    for edge in hole.iter().map(|(edge, _)| *edge as usize) {
                        let Some(d) = kernel::edge_distance(&b.body, edge, p).ok().flatten() else { continue };
                        if best.is_none_or(|(least, ..)| d < least) {
                            best = Some((d, edge, hole));
                        }
                    }
                }
                best.map(|(_, edge, hole)| (edge, hole.iter().map(|(edge, _)| *edge as usize).collect()))
            }
        }
    }
}

/// What a feature that finds its edges itself ([`own_picks`]) keeps of each of its edge picks, in
/// order: where the edge it takes there is, and its name. Of a pick that isn't on its edge a path
/// keeps the name alone, which it follows; any other feature keeps nothing.
fn own_kept(doc: &Document, st: &ModelState, component: u64, kind: &FeatureKind) -> Vec<(EdgeRef, String)> {
    let mut kept = Vec::new();
    for Own { body, picks, takes, .. } in &own_picks(doc, st, component, kind) {
        let on = PickBody::of(body);
        let names = edge_name_index(body);
        kept.extend(picks.iter().map(|p| {
            let found = takes.at(body, p.0).and_then(|(edge, _)| Some((edge, names.names.get(edge).filter(|n| !n.is_empty())?)));
            let Some((edge, name)) = found else { return nothing_kept() };
            let on_it = on.hit(edge, p.0).on_point;
            if matches!(takes, Takes::Path) {
                return (if on_it { on.held(edge) } else { EdgeRef::NONE }, name.clone());
            }
            let found_again = || locate_projected_edge(body, name, p.0).is_ok_and(|hit| hit.edge == edge);
            if on_it && found_again() { (on.held(edge), name.clone()) } else { nothing_kept() }
        }));
    }
    kept
}

/// Whether the feature `kind` still takes, for each of its picks in order, the edge that what it keeps
/// of the pick (its place and its name, in `kept`) finds now. An edit that sends a pick as it was, a
/// little off its edge since that moved, keeps that name and its place. `kind` takes its edges by
/// the point ([`FeatureKind::takes_edges_by_point`]).
pub fn edge_names_still_taken(doc: &Document, st: &ModelState, component: u64, kind: &FeatureKind, kept: &[Option<(EdgeRef, String)>]) -> Vec<bool> {
    let lists = own_picks(doc, st, component, kind);
    let bodies: Vec<PickBody> = lists.iter().map(|own| PickBody::of(&own.body)).collect();
    let picks = lists.iter().zip(&bodies).flat_map(|(own, on)| own.picks.iter().map(move |p| (own, on, p.0)));
    picks
        .zip(kept)
        .map(|((own, on, p), kept)| {
            let Some((place, name)) = kept.as_ref().filter(|(_, name)| !name.is_empty()) else { return false };
            let taken = || own.takes.at(&own.body, p);
            let named = || on.find((name.as_str(), Some(place)), p, locate_projected_edge);
            taken().zip(named()).is_some_and(|((_, with), named)| with.contains(&named.edge))
        })
        .collect()
}

/// The picks of `f`, a feature that finds its edges itself ([`own_picks`]), whose edges in `st`, the
/// model before it, may not be the ones picked. It changes none of them.
///
/// # Errors
/// A lookup that was stopped: what it didn't find is no doubt.
pub(super) fn own_doubts(doc: &Document, st: &ModelState, f: &Feature) -> Result<Doubts> {
    let mut doubts = Doubts::default();
    if f.edge_names.iter().all(String::is_empty) {
        return Ok(doubts);
    }
    let lists = own_picks(doc, st, f.component, &f.kind);
    // Names that aren't one a pick were kept for other picks (0.72.0 leaves them when it changes the picks).
    if lists.iter().map(|own| own.picks.len()).sum::<usize>() != f.edge_names.len() {
        return Ok(doubts);
    }
    let mut first = 0;
    for Own { body, picks, takes, each_its_own } in &lists {
        let held = Held::of(f, first, picks.len());
        first += picks.len();
        let points: Vec<Vec3> = crate::plain(picks);
        // Where a path takes its edges now: with no chain there it can't be built, and says so.
        let taken_at = if matches!(takes, Takes::Path) {
            match edge_path_chain(body, &points, held) {
                Ok((at, _)) => at,
                Err(_) => continue,
            }
        } else {
            points.clone()
        };
        let on = PickBody::of(body);
        let mut judged = Vec::with_capacity(points.len());
        for (i, (at, taken_at)) in points.into_iter().zip(taken_at).enumerate() {
            let Some((name, place)) = held.pick(i) else { continue };
            let Some((edge, with)) = takes.at(body, taken_at) else { continue };
            let named = on.find((name, place), at, locate_projected_edge);
            // A path saved before places were kept follows a lost name to the point all the same.
            if named.is_none() && matches!(takes, Takes::Path) && !place.is_some_and(EdgeRef::is_kept) {
                if !on.has_piece_at(at, name, None) {
                    go_on()?;
                    doubts.is_lost(at);
                }
                continue;
            }
            judged.push(Pick {
                at,
                name,
                place,
                named,
                taken: Taken { on: &on, hit: on.hit(edge, at), with, by_point: !matches!(takes, Takes::Path) },
            });
        }
        judge(&judged, *each_its_own, &mut doubts)?;
    }
    Ok(doubts)
}

/// What `kind`, a feature added to component `component` in `st` (the model before it), keeps of the
/// edges picked for it: where each is ([`Feature::edge_refs`], #37158) and its name
/// ([`Feature::edge_names`]), one of each a pick, in the order it lists them. By the names a patch, a
/// boundary surface, an extension (#33103) and a path along edges (#35212) find their edges again
/// after a change before them; the features that take their edges by the points
/// ([`FeatureKind::takes_edges_by_point`]) only tell by both whether an edge is still the one
/// picked. Both empty for every other kind, and where no pick has a name.
pub fn surface_edge_picks(doc: &Document, st: &ModelState, component: u64, kind: &FeatureKind) -> (Vec<EdgeRef>, Vec<String>) {
    let mut kept = super::surface::followed_edges_kept(doc, st, component, kind);
    if kept.is_empty() {
        kept = own_kept(doc, st, component, kind);
    }
    if kept.iter().all(|(_, name)| name.is_empty()) { Default::default() } else { kept.into_iter().unzip() }
}
