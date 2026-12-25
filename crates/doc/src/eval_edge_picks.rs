//! The edges a surface feature picks, found again after a change before it, and whether each is
//! certainly the edge that was picked (#37158).
//!
//! A pick keeps the name of its edge ([`Feature::edge_names`]). The free edges of one sheet face
//! share a name and differ only by a number, counted along the axis their middles spread widest
//! on, so a change of the sheet's proportions or of its outline can give an edge another's number.
//! The number alone can't tell. So a pick also keeps where it was ([`Feature::edge_refs`]): the
//! way its edge ran and its body's box. Name and place agreeing is an edge found again; where they
//! disagree the edge the name gives is used, as it always was, and the feature says it may be
//! another edge.

use std::cell::OnceCell;

use solidcraft_geom::Aabb3;

use super::surface::seam_point;
use super::*;
use crate::Position;
use crate::name_lookup::{EdgeHit, clear_of_ends, exact_edge_through, locate_edge, pick_reach};
use crate::naming::{edge_name_index, edge_names_at};
use crate::piece_names::strip_edge_number;

/// How many picks a warning names; the rest are counted.
const NAMED_PICKS: usize = 4;

/// What a feature keeps of some of its edge picks, one slot a pick: empty for a design saved
/// before it was kept.
#[derive(Clone, Copy)]
pub(super) struct Held<'a> {
    names: &'a [String],
    refs: &'a [EdgeRef],
}

impl<'a> Held<'a> {
    /// What `f` keeps of the `count` picks from its pick `first` on.
    pub(super) fn of(f: &'a Feature, first: usize, count: usize) -> Self {
        Held { names: slots(&f.edge_names, first, count), refs: slots(&f.edge_refs, first, count) }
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
struct PickBody<'a> {
    b: &'a ModelBody,
    bounds: OnceCell<Option<Aabb3>>,
}

impl<'a> PickBody<'a> {
    fn all(bodies: &[&'a ModelBody]) -> Vec<Self> {
        bodies.iter().map(|b| PickBody { b, bounds: OnceCell::new() }).collect()
    }

    fn bounds(&self) -> Option<Aabb3> {
        *self.bounds.get_or_init(|| self.b.body.exact_bounds().ok())
    }

    /// The way edge `edge` runs and the body's box, to know the edge by later.
    fn held(&self, edge: usize) -> EdgeRef {
        let dir = self.b.body.edge_line(edge).map_or(Vec3::ZERO, |line| line.direction);
        self.bounds().map_or(EdgeRef::NONE, |now| EdgeRef { dir, min: now.min, max: now.max })
    }

    /// Whether the edge `hit`, found by `name`, is by its place too the edge picked at `p`, which
    /// ran and lay as `held` says. An edge known by its faces' exact history alone needs no place,
    /// and a pick that keeps none (a design saved before) has nothing to be judged by.
    fn is_the_picked(&self, name: &str, hit: &EdgeHit, p: Vec3, held: Option<&EdgeRef>) -> bool {
        // Clear of its ends, the pick is on this edge and no other.
        if hit.verified || (hit.on_point && clear_of_ends(self.b, hit.edge, p)) {
            return true;
        }
        let Some(held) = held.filter(|r| r.is_kept()) else { return true };
        let Some(now) = self.bounds() else { return true };
        let distance = |edge: usize, at: Vec3| kernel::edge_distance(&self.b.body, edge, at).ok().flatten().unwrap_or(f64::INFINITY);
        // A body moved or stretched as a whole carries the pick with it, onto its edge.
        let carried = carried_in_box(held, &now, p);
        let off = distance(hit.edge, carried);
        if off <= pick_reach(self.b) {
            return true;
        }
        // Else its outline changed. The pick may still lie where it was, on another edge that runs
        // as the picked one did.
        let runs = |edge: usize| runs_as_held(&self.b.body, edge, held);
        if exact_edge_through(self.b, p).is_some_and(|there| there != hit.edge && runs(there)) {
            return false;
        }
        // The number is the picked edge's while it counts along the same axis, the widest, and no
        // edge it counts that runs as the picked one did lies nearer.
        let counted = strip_edge_number(name);
        let all = edge_name_index(self.b);
        counted.len() != name.len()
            && widest(held.max - held.min) == widest(now.size())
            && !all
                .names
                .iter()
                .enumerate()
                .any(|(edge, n)| edge != hit.edge && strip_edge_number(n) == counted && runs(edge) && distance(edge, carried) < off)
    }

    /// Whether the body is as it was when an edge was picked at `p`, and an edge there still runs
    /// as `held` says.
    fn unchanged_at(&self, p: Vec3, held: &EdgeRef) -> bool {
        let reach = pick_reach(self.b);
        held.is_kept()
            && self.bounds().is_some_and(|now| now.min.dist(held.min) <= reach && now.max.dist(held.max) <= reach)
            && exact_edge_through(self.b, p).is_some_and(|edge| runs_as_held(&self.b.body, edge, held))
    }
}

/// The axis (0 to 2) a box of size `size` is widest along, the first of equal ones, as the edges
/// of one name are numbered ([`crate::naming`]).
fn widest(size: Vec3) -> usize {
    if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    }
}

/// Points on the edges picked at `picks`, where the edges are now (#33103). A pick whose edge
/// was named when it was picked is that edge wherever a change before the feature has moved it:
/// the pick itself while it still lies on the edge, else the edge's middle. A pick with no name,
/// or whose name finds no edge of `bodies` now, is the point it was, and the edge nearest that, as
/// before names were kept. Every named pick that may not be the edge it was goes into `doubts`,
/// and changes no point.
pub(super) fn followed(bodies: &[&ModelBody], held: Held, picks: &[Position], doubts: &mut Doubts) -> Vec<Vec3> {
    let on = PickBody::all(bodies);
    let mut out = Vec::with_capacity(picks.len());
    for (i, p) in picks.iter().map(|p| p.0).enumerate() {
        let Some(name) = held.names.get(i).filter(|n| !n.is_empty()) else {
            out.push(p);
            continue;
        };
        let place = held.refs.get(i);
        let found = on.iter().find_map(|b| locate_edge(b.b, name, p).ok().map(|hit| (b, hit)));
        out.push(match found {
            Some((b, hit)) => {
                if !b.is_the_picked(name, &hit, p, place) {
                    doubts.may_be_another(p, &hit);
                }
                hit.point
            }
            None => {
                if place.is_none_or(|r| !on.iter().any(|b| b.unchanged_at(p, r))) {
                    doubts.is_lost(p);
                }
                p
            }
        });
    }
    out
}

/// What is kept of each of the edges of `bodies` picked at `picks`: its name and where it is.
/// Nothing ([`EdgeRef::NONE`], an empty name) for a pick that lies on no edge with a name that
/// finds it again.
pub(super) fn kept_at(bodies: &[&ModelBody], picks: &[Position]) -> Vec<(EdgeRef, String)> {
    let on = PickBody::all(bodies);
    let kept = |b: &PickBody, at: Vec3| {
        let name = edge_names_at(b.b, &[at]).pop().filter(|n| !n.is_empty())?;
        let hit = locate_edge(b.b, &name, at).ok().filter(|hit| hit.on_point)?;
        Some((b.held(hit.edge), name))
    };
    picks.iter().map(|p| on.iter().find_map(|b| kept(b, p.0)).unwrap_or((EdgeRef::NONE, String::new()))).collect()
}
