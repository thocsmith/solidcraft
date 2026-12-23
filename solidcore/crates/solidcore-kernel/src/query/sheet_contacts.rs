//! Which sheets of a list cut which, where some of them stop short of the others: decided for all
//! of them together, before any is continued or cut.
//!
//! The caller continues every sheet as far as it may go, takes the curves two continued sheets
//! share, and splits each where it crosses a side of either sheet or a third sheet. What is left
//! is a list of [`Stretch`]es, each wholly on one side of everything. Nothing here reads geometry.
//!
//! A sheet is *cut by* another where a stretch of theirs lies on what stays of the first, and on
//! the other as drawn or on what stays of it. What stays depends on the cuts, and the cuts on what
//! stays. [`settle`] therefore keeps two sets: the cuts that hold whatever else is decided, which
//! only grows, and those that may still hold, which only shrinks. Where the two stop apart, cuts
//! exclude each other: the nearest is taken, with all as near as it, and the rest follows. The
//! result depends neither on the order of the sheets nor on sheets that reach none of the others.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Result;

/// A sheet, by its place in the list, and one of its sides; or a sheet and one that may cut it.
type Of = (usize, usize);

/// What a [`Stretch`] is to one of the two sheets it is shared by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Standing {
    /// The sheet's place in the list.
    pub sheet: usize,
    /// The sides beyond which the stretch lies; none where it is on the sheet as drawn.
    pub beyond: BTreeSet<usize>,
    /// Of those, the sides that head to the other sheet: which it is continued at to reach it.
    pub heads: BTreeSet<usize>,
    /// For each point to keep, the sheets which, cutting this one, would part the stretch from it.
    pub parted_by: Vec<BTreeSet<usize>>,
    /// Whether the curve ends within the sheet as drawn: it does not part it, and the sheet is not
    /// cut along it.
    pub ends_within: bool,
}

/// A part of a curve two continued sheets share, on one side of every side and every other sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    /// What it is to each of the two.
    pub on: [Standing; 2],
    /// How far beyond their sides the two are at its nearest place.
    pub gap: f64,
    /// Whether neither sheet goes farther to it than it is long that way.
    pub near: bool,
    /// Whether the two may go farther than that to each other.
    pub wide: bool,
}

/// How the sheets of a list cut each other ([`settle`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contacts {
    /// `(a, b)`: sheet `a` is cut by sheet `b`.
    pub cuts: BTreeSet<Of>,
    /// `(a, k)`: sheet `a` is continued at its side `k`.
    pub continued: BTreeSet<Of>,
    /// Of `cuts`, those taken because they were nearest among cuts that exclude each other.
    pub nearest: BTreeSet<Of>,
}

/// The nearest gap at which one sheet reaches what stays of another, and the sides continued for it.
type Reach = Option<(f64, BTreeSet<Of>)>;

struct List<'a> {
    /// By `(a, b)`, whether `a` is cut by `b`: what each stretch is to `a` and to `b`.
    stretches: BTreeMap<Of, Vec<(&'a Standing, &'a Standing, &'a Stretch)>>,
    /// Sheets that meet nothing within reach, and may therefore look farther.
    lone: BTreeSet<usize>,
}

impl<'a> List<'a> {
    fn new(all: &'a [Stretch]) -> Self {
        let mut list = List {
            stretches: BTreeMap::new(),
            lone: BTreeSet::new(),
        };
        for s in all {
            let [a, b] = &s.on;
            for (x, y) in [(a, b), (b, a)] {
                list.stretches
                    .entry((x.sheet, y.sheet))
                    .or_default()
                    .push((x, y, s));
            }
        }
        list
    }

    /// Whether what stays of `cut.0` is reached by `cut.1`, the sheets continued at `continued` and
    /// cut as `cuts` says.
    fn reach(&self, cut: Of, continued: &BTreeSet<Of>, cuts: &BTreeSet<Of>) -> Reach {
        let stays = |x: &Standing| {
            x.beyond
                .iter()
                .all(|k| x.heads.contains(k) || continued.contains(&(x.sheet, *k)))
                && x.parted_by
                    .iter()
                    .any(|by| by.iter().all(|z| !cuts.contains(&(x.sheet, *z))))
        };
        let looks_farther = self.lone.contains(&cut.0) || self.lone.contains(&cut.1);
        let mut found: Reach = None;
        for (x, y, s) in self.stretches.get(&cut).into_iter().flatten() {
            let within = s.near || s.wide || looks_farther;
            if !within || x.ends_within || !stays(x) || !(y.beyond.is_empty() || stays(y)) {
                continue;
            }
            let (gap, sides) = found.get_or_insert_with(|| (s.gap, BTreeSet::new()));
            *gap = gap.min(s.gap);
            for of in [x, y] {
                sides.extend(of.beyond.intersection(&of.heads).map(|k| (of.sheet, *k)));
            }
        }
        found
    }

    /// The sides the cuts `held` continue the sheets at, narrowed or widened from `from` until they
    /// ask for each other; `cuts` says what stays.
    fn sides(
        &self,
        held: &BTreeSet<Of>,
        cuts: &BTreeSet<Of>,
        from: BTreeSet<Of>,
        poll: &mut dyn FnMut() -> Result<()>,
    ) -> Result<BTreeSet<Of>> {
        let mut sides = from;
        loop {
            poll()?;
            let next: BTreeSet<Of> = held
                .iter()
                .filter_map(|c| self.reach(*c, &sides, cuts))
                .flat_map(|(_, s)| s)
                .collect();
            if next == sides {
                return Ok(sides);
            }
            sides = next;
        }
    }

    /// Of `asked`, the cuts whose sheets reach each other; those of `sure` stay.
    fn holding(
        &self,
        asked: &BTreeSet<Of>,
        sure: &BTreeSet<Of>,
        sides: &BTreeSet<Of>,
        cuts: &BTreeSet<Of>,
    ) -> BTreeSet<Of> {
        asked
            .iter()
            .filter(|c| sure.contains(c) || self.reach(**c, sides, cuts).is_some())
            .copied()
            .collect()
    }

    /// Settles which of `possible` hold beside `out.cuts`, which stay as they are.
    fn decide(
        &self,
        out: &mut Contacts,
        mut possible: BTreeSet<Of>,
        poll: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        loop {
            // Every side of either sheet that heads to the other where a cut is still possible: the
            // most any of them can be continued. `reach` gives no side but these, so the sides only
            // get fewer from here.
            let most = self
                .stretches
                .iter()
                .filter(|(c, _)| possible.contains(c))
                .flat_map(|(_, s)| {
                    s.iter()
                        .flat_map(|(x, y, _)| [*x, *y])
                        .flat_map(|z| z.heads.iter().map(|k| (z.sheet, *k)))
                })
                .collect();
            let widest = self.sides(&possible, &out.cuts, most, poll)?;
            let fewer = self.holding(&possible, &out.cuts, &widest, &out.cuts);
            let least = self.sides(&out.cuts, &fewer, BTreeSet::new(), poll)?;
            let more = self.holding(&fewer, &out.cuts, &least, &fewer);
            if more != out.cuts || fewer != possible {
                out.cuts = more;
                possible = fewer;
                continue;
            }
            let open: Vec<(Of, f64)> = possible
                .difference(&out.cuts)
                .filter_map(|c| self.reach(*c, &widest, &out.cuts).map(|(gap, _)| (*c, gap)))
                .collect();
            let Some(nearest) = open.iter().map(|(_, gap)| *gap).min_by(f64::total_cmp) else {
                out.continued = widest;
                return Ok(());
            };
            // As near as the nearest: symmetric sheets are treated alike, whatever their order.
            let taken = open
                .iter()
                .filter(|(_, gap)| *gap <= nearest + 1e-6 * (1.0 + nearest))
                .map(|(c, _)| *c);
            let taken: Vec<Of> = taken.collect();
            out.nearest.extend(&taken);
            out.cuts.extend(&taken);
        }
    }
}

/// Which of `sheets` sheets cut which, and the sides each is continued at to do so.
///
/// A sheet that cuts none and is cut by none is asked again, allowed to go as far as its stretches
/// do; what the others settled stays. One that still meets nothing is in no cut.
///
/// `poll` is asked before every pass over the stretches.
///
/// # Errors
/// Those of `poll`.
pub fn settle(
    sheets: usize,
    stretches: &[Stretch],
    poll: &mut dyn FnMut() -> Result<()>,
) -> Result<Contacts> {
    let mut list = List::new(stretches);
    let mut out = Contacts::default();
    list.decide(&mut out, list.stretches.keys().copied().collect(), poll)?;
    let met: BTreeSet<usize> = out.cuts.iter().flat_map(|(a, b)| [*a, *b]).collect();
    list.lone = (0..sheets).filter(|a| !met.contains(a)).collect();
    if !list.lone.is_empty() {
        let again = list
            .stretches
            .keys()
            .filter(|(a, b)| list.lone.contains(a) || list.lone.contains(b));
        let possible = again.chain(&out.cuts).copied().collect();
        list.decide(&mut out, possible, poll)?;
    }
    Ok(out)
}

#[cfg(test)]
#[path = "sheet_contacts_tests.rs"]
mod tests;
