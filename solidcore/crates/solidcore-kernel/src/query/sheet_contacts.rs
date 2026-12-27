//! Which sheets of a list cut which, where some of them stop short of the others: decided for all
//! of them together, before any is continued or cut.
//!
//! The caller continues every sheet as far as it may go, takes the curves two continued sheets
//! share, and splits each where it crosses a side of either sheet or a third sheet. What is left
//! is a list of [`Stretch`]es, each wholly on one side of everything, and what those lines part each
//! sheet into, its [`Cells`]. Nothing here reads geometry.
//!
//! What stays of a sheet is what the trim keeps of it ([`Cells::staying`]). With one point to keep
//! that is its side of every sheet that cuts it and lies on one surface, however many pieces of the
//! sheet as drawn that is; of any other, and with several points, what hangs together with a point.
//!
//! A sheet is *cut by* another where a stretch of theirs lies on what stays of the first, and on
//! the other as drawn or on what stays of it. What stays depends on the cuts, and the cuts on what
//! stays. [`settle`] therefore keeps two sets: the cuts that hold whatever else is decided, which
//! only grows, and those that may still hold, which only shrinks. Where the two stop apart, cuts
//! exclude each other: the nearest is taken, with all as near as it, and the rest follows. Where the
//! two sheets of that cut stop short of each other and what follows takes the place away where they
//! would have met, it joins nothing: it is left out, and all is decided again without it. The
//! result depends neither on the order of the sheets nor on sheets that reach none of the others.
//!
//! The curve along which a sheet cuts another is as long as the cut is: one on a single surface cuts
//! past its own edges. A curve that ends within a sheet all the same does not cut it, as one can go
//! round that end; where the other cuts take the end away, it does. Such a cut may hold while enough
//! others may, and holds once enough of them do. Several may each wait for the others, as two that
//! run a little past each other at a corner do: they close each other, and all of them hold.
//!
//! Two sheets that stop short of each other are continued till they meet, and so are two that touch
//! as drawn only on what doesn't stay of them. Two that touch on what stays are cut as they are, as a
//! trim of two cuts them. Where one of these comes to the other along a part of a side only, the wedge
//! left open is filled if the sheets that cut it close it all round before it has grown by its own
//! length that way; if not, the side stays as drawn. That is asked once the rest is settled, and a
//! wedge is filled only if every sheet is still cut by the same ones then.
//!
//! What stays of a sheet may lead away from another that the sheet, as drawn, runs toward and stops
//! short of. The second is cut by the first all the same, as it would be had the first been drawn that
//! far, where a third sheet that is joined to both takes that part of the first away
//! ([`Contacts::lent`]): the three stand round one place. Where the second stops short there as well,
//! it is continued to the first. That is asked of the list as it is settled,
//! every sheet continued to where it ends up, and not of what touches as drawn: a gap that is closed
//! changes nothing. All is then settled again with it. A sheet is not continued for such a cut where
//! that would leave more of it than the cuts bound; the two are told of instead
//! ([`Contacts::passed`]).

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
    /// Of those, the sides that head to the other sheet, which it is continued at to reach it; each
    /// with the cells beside the stretch toward that side. Between two sheets that touch there is a
    /// wedge at the side only where one of them stays: beyond the stretch the cut leads away.
    pub heads: BTreeMap<usize, BTreeSet<usize>>,
    /// The sheet's [`Cells`] on the stretch's two sides.
    pub cells: BTreeSet<usize>,
    /// Whether the sheet is not cut along it, nor parted by it: the other sheet has gone over to its
    /// next surface here.
    pub uncut: bool,
    /// Whether its curve ends within the sheet as drawn: the sheet is cut along it only where others
    /// cut that end off.
    pub loose: bool,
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
    /// Whether the two sheets touch as they are drawn, here or elsewhere.
    pub touch: bool,
}

/// A part of a sheet, as far as it can be continued, that no line runs through: neither one of its
/// sides carried on, nor a curve it shares with another sheet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    /// The sides the sheet is continued at to get there: any one of these sets will do. An empty
    /// one where it is on the sheet as drawn; none where no continuing gets there.
    pub beyond: BTreeSet<BTreeSet<usize>>,
    /// The cells beside it, each with the sheets that part the two where they cut this one.
    pub beside: BTreeSet<(usize, BTreeSet<usize>)>,
    /// The sides past which it goes on as far as the sheet may, with nothing to close it.
    pub endless: BTreeSet<usize>,
    /// The sides past which it goes on farther than the sheet is long that way, or as far as it may.
    pub long: BTreeSet<usize>,
}

/// What the curves a sheet shares with the others, and its own sides, part it into.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cells {
    /// The cells.
    pub cells: Vec<Cell>,
    /// The ones with the points to keep.
    pub keep: BTreeSet<usize>,
    /// The other sheets of which one side stays, in however many pieces: those on one surface,
    /// where there is one point to keep.
    pub sided: BTreeSet<usize>,
}

impl Cells {
    /// Whether some of the cell `i` is the sheet as drawn.
    fn drawn(&self, i: usize) -> bool {
        let cell = self.cells.get(i);
        cell.is_some_and(|c| c.beyond.contains(&BTreeSet::new()))
    }

    /// Whether the sheet as drawn, cut by the sheets `cut_by`, is parted by the sheet `by` along the
    /// stretch `x`, whose curve ends within it: whether no way leads from the one side of the stretch
    /// round that end to the other. A third sheet may run in the same line: each cuts along it.
    pub(super) fn closed_off(
        &self,
        x: &Standing,
        by: usize,
        cut_by: impl Fn(usize) -> bool,
    ) -> bool {
        let mut sides = x.cells.iter().copied();
        let (Some(from), Some(to), true) = (sides.next(), sides.next(), x.beyond.is_empty()) else {
            return false;
        };
        let borders = |i: usize| self.cells.get(i).into_iter().flat_map(|c| &c.beside);
        if !borders(from).any(|(cell, all)| *cell == to && all.contains(&by)) {
            return false;
        }
        let (mut seen, mut next) = (BTreeSet::from([from]), vec![from]);
        while let Some(i) = next.pop() {
            for (cell, all) in borders(i) {
                let shut = all.iter().any(|z| *z == by || cut_by(*z));
                if !shut && self.drawn(*cell) && seen.insert(*cell) {
                    next.push(*cell);
                }
            }
        }
        !seen.contains(&to)
    }

    /// Whether some of the sheet as drawn hangs together with one of the cells `from`, of the sheet
    /// continued at the sides `continued` and cut by the sheets `cut_by`.
    fn hangs_on_drawn(
        &self,
        from: &BTreeSet<usize>,
        continued: impl Fn(usize) -> bool,
        cut_by: impl Fn(usize) -> bool,
    ) -> bool {
        let there = |i: usize| {
            let cell = self.cells.get(i);
            cell.is_some_and(|c| c.beyond.iter().any(|b| b.iter().all(|k| continued(*k))))
        };
        let mut next: Vec<usize> = from.iter().copied().filter(|i| there(*i)).collect();
        let mut seen: BTreeSet<usize> = next.iter().copied().collect();
        while let Some(i) = next.pop() {
            if self.drawn(i) {
                return true;
            }
            for (cell, by) in self.cells.get(i).into_iter().flat_map(|c| &c.beside) {
                if there(*cell) && !by.iter().any(|z| cut_by(*z)) && seen.insert(*cell) {
                    next.push(*cell);
                }
            }
        }
        false
    }

    /// Which cells stay, of a sheet continued at the sides `continued` and cut by the sheets
    /// `cut_by`: the piece that hangs together with the points to keep, and, where only `sided` cut
    /// it, every other piece on its side of each of them. Which side that is, is told from piece to
    /// piece, over as few cuts as lead there. Another piece counts only where some of it is the sheet
    /// as drawn, so that no sheet is continued across a cut for what would lie beyond.
    #[must_use]
    pub fn staying(
        &self,
        continued: impl Fn(usize) -> bool,
        cut_by: impl Fn(usize) -> bool,
    ) -> BTreeSet<usize> {
        let there = |i: &usize| {
            let cell = self.cells.get(*i);
            cell.is_some_and(|c| c.beyond.iter().any(|b| b.iter().all(|k| continued(*k))))
        };
        let mut seen = self.keep.clone();
        // All of a piece from some cells of it, and what lies across its cuts, by the sheets that cut.
        let piece = |from: BTreeSet<usize>, seen: &mut BTreeSet<usize>| {
            let (mut found, mut across) = (from.clone(), Vec::new());
            let mut next: Vec<usize> = from.into_iter().collect();
            while let Some(cell) = next.pop().and_then(|i| self.cells.get(i)) {
                for (to, by) in cell.beside.iter().filter(|(to, _)| there(to)) {
                    let by: BTreeSet<usize> = by.iter().copied().filter(|z| cut_by(*z)).collect();
                    if !by.is_empty() {
                        across.push((*to, by));
                    } else if seen.insert(*to) {
                        found.insert(*to);
                        next.push(*to);
                    }
                }
            }
            (found, across)
        };
        let (mut stays, across) = piece(self.keep.clone(), &mut seen);
        let mut borders = self.cells.iter().flat_map(|c| &c.beside);
        if borders.any(|(_, by)| by.iter().any(|z| cut_by(*z) && !self.sided.contains(z))) {
            return stays;
        }
        // By the sheets on whose other side a piece is, what leads into it over one cut more.
        let mut next: BTreeSet<(BTreeSet<usize>, usize)> =
            across.into_iter().map(|(to, by)| (by, to)).collect();
        while !next.is_empty() {
            for (side, into) in std::mem::take(&mut next) {
                if !seen.insert(into) {
                    continue;
                }
                let (found, across) = piece(BTreeSet::from([into]), &mut seen);
                next.extend(across.into_iter().map(|(to, by)| (&side ^ &by, to)));
                if side.is_empty() && found.iter().any(|i| self.drawn(*i)) {
                    stays.extend(found);
                }
            }
        }
        stays
    }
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
    /// Of `cuts`, those by a part of the second sheet that a third takes away, which runs toward the
    /// first as drawn and is continued to it.
    pub lent: BTreeSet<Of>,
    /// Cuts that would be so and can't be made: what stays of the second sheet would go on with it,
    /// with nothing to end at, or the cut takes away what it is made for.
    pub passed: BTreeSet<Of>,
}

/// A cut by a part of a sheet that does not stay, with the sides that is continued at for it.
type Lent = (Of, BTreeSet<usize>);

/// The nearest gap at which one sheet reaches what stays of another, and the sides continued for it.
type Reach = Option<(f64, BTreeSet<Of>)>;

/// What stays of the sheets, continued at `continued` and cut as `cuts` says.
struct Stays<'a> {
    cells: &'a [Cells],
    continued: &'a BTreeSet<Of>,
    cuts: &'a BTreeSet<Of>,
    /// The cuts that may cut off the end of a curve within a sheet: the more of them the more is cut,
    /// where the more of `cuts` the less stays to be cut.
    ends: &'a BTreeSet<Of>,
    /// By sheet and the sides it is continued at beside `continued`, what [`Cells::staying`] gave.
    known: BTreeMap<(usize, BTreeSet<usize>), BTreeSet<usize>>,
}

impl<'a> Stays<'a> {
    fn new(
        cells: &'a [Cells],
        continued: &'a BTreeSet<Of>,
        cuts: &'a BTreeSet<Of>,
        ends: &'a BTreeSet<Of>,
    ) -> Self {
        Stays {
            cells,
            continued,
            cuts,
            ends,
            known: BTreeMap::new(),
        }
    }

    /// Whether the sheet of `x` can be cut by the sheet `by` along it.
    fn parts(&self, x: &Standing, by: usize) -> bool {
        let cut_by = |z: usize| self.ends.contains(&(x.sheet, z));
        let cells = self.cells.get(x.sheet);
        !x.uncut && (!x.loose || cells.is_some_and(|c| c.closed_off(x, by, cut_by)))
    }

    /// Whether a stretch is on what stays of its sheet, continued as well at the sides of it that
    /// head to the other and `may` be: then those sides.
    fn holds(&mut self, x: &Standing, touch: bool, may: impl Fn(Of) -> bool) -> Option<Vec<usize>> {
        let continued = self.continued;
        let on = |k: usize| continued.contains(&(x.sheet, k));
        let heads = |k: &usize| x.heads.contains_key(k) && may((x.sheet, *k));
        if !x.beyond.iter().all(|k| heads(k) || on(*k)) {
            return None;
        }
        let more = x.heads.keys().copied();
        let more: BTreeSet<usize> = more.filter(|k| heads(k) && !on(*k)).collect();
        let (cells, cuts) = (self.cells.get(x.sheet), self.cuts);
        let known = self.known.entry((x.sheet, more));
        let staying = known.or_insert_with_key(|(_, more)| {
            let cut_by = |z: usize| cuts.contains(&(x.sheet, z));
            let staying = cells.map(|c| c.staying(|k| on(k) || more.contains(&k), cut_by));
            staying.unwrap_or_default()
        });
        let asks = |k: &usize| {
            let from = x.heads.get(k).filter(|_| heads(k));
            from.is_some_and(|from| !touch || !staying.is_disjoint(from))
        };
        let there = x.beyond.iter().all(|k| on(*k) || asks(k)) && !staying.is_disjoint(&x.cells);
        there.then(|| x.beyond.iter().copied().filter(asks).collect())
    }
}

/// Those of `open`, cuts each with its gap, that are as near as the `nearest`.
fn as_near(open: &[(Of, f64)], nearest: f64) -> Vec<Of> {
    open.iter()
        .filter(|(_, gap)| *gap <= nearest + 1e-6 * (1.0 + nearest))
        .map(|(c, _)| *c)
        .collect()
}

/// Whether the sheet of `y`, continued at sides that head to the sheet of `x` alone, comes to it along
/// the stretch `s`, and the two do not touch as drawn.
fn lends(x: &Standing, y: &Standing, s: &Stretch) -> bool {
    let heads = |k: &usize| y.heads.contains_key(k);
    s.near && !s.touch && !x.uncut && !y.beyond.is_empty() && y.beyond.iter().all(heads)
}

struct List<'a> {
    cells: &'a [Cells],
    /// By `(a, b)`, whether `a` is cut by `b`: what each stretch is to `a` and to `b`.
    stretches: BTreeMap<Of, Vec<(&'a Standing, &'a Standing, &'a Stretch)>>,
    /// Sheets that meet nothing within reach, and may therefore look farther.
    lone: BTreeSet<usize>,
    /// The sides that may be continued to a sheet that theirs touches as drawn.
    filled: BTreeSet<Of>,
    /// Two that touch as drawn, but only on what doesn't stay: they are short of each other.
    apart: BTreeSet<Of>,
    /// The cuts taken as nearest over a gap, or for others that waited for them, since the list was
    /// last decided from the start.
    short: BTreeSet<Of>,
    /// Of those, the ones what followed took away again: left out.
    lost: BTreeSet<Of>,
    /// The cuts by a part of a sheet that doesn't stay ([`Contacts::lent`]).
    lent: BTreeSet<Lent>,
}

impl<'a> List<'a> {
    fn new(cells: &'a [Cells], all: &'a [Stretch]) -> Self {
        let mut list = List {
            cells,
            stretches: BTreeMap::new(),
            lone: BTreeSet::new(),
            filled: BTreeSet::new(),
            apart: BTreeSet::new(),
            short: BTreeSet::new(),
            lost: BTreeSet::new(),
            lent: BTreeSet::new(),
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

    /// Whether the two sheets of a stretch touch on what stays of them.
    fn touch(&self, s: &Stretch) -> bool {
        let [a, b] = &s.on;
        s.touch && !self.apart.contains(&(a.sheet, b.sheet))
    }

    /// Whether the side `of` may be continued for the stretch `s`.
    fn may(&self, s: &Stretch, of: Of) -> bool {
        !self.touch(s) || self.filled.contains(&of)
    }

    /// Whether what stays of `cut.0` is reached by `cut.1`.
    fn reach(&self, cut: Of, stays: &mut Stays) -> Reach {
        let looks_farther = self.lone.contains(&cut.0) || self.lone.contains(&cut.1);
        let mut found: Reach = None;
        for (x, y, s) in self.stretches.get(&cut).into_iter().flatten() {
            let within = s.near || s.wide || looks_farther;
            if !within || !stays.parts(x, y.sheet) {
                continue;
            }
            let may = |of: Of| self.may(s, of);
            let mut both = stays.holds(x, self.touch(s), may).and_then(|mine| {
                let theirs = if y.beyond.is_empty() {
                    Some(Vec::new())
                } else {
                    stays.holds(y, self.touch(s), may)
                };
                Some((mine, theirs?))
            });
            let lent = || self.lent.contains(&(cut, y.beyond.clone()));
            if both.is_none() && lends(x, y, s) && lent() {
                let mine = stays.holds(x, false, may);
                both = mine.map(|mine| (mine, y.beyond.iter().copied().collect()));
            }
            let Some((mine, theirs)) = both else {
                continue;
            };
            let (gap, sides) = found.get_or_insert_with(|| (s.gap, BTreeSet::new()));
            *gap = gap.min(s.gap);
            for (of, asked) in [(x, mine), (y, theirs)] {
                sides.extend(asked.into_iter().map(|k| (of.sheet, k)));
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
        let narrowed = !from.is_empty();
        let mut sides = from;
        loop {
            poll()?;
            let mut stays = Stays::new(self.cells, &sides, cuts, held);
            let next: BTreeSet<Of> = held
                .iter()
                .filter_map(|c| self.reach(*c, &mut stays))
                .flat_map(|(_, s)| s)
                .collect();
            // One way only, so that it ends.
            let next = if narrowed {
                &next & &sides
            } else {
                &next | &sides
            };
            if next == sides {
                return Ok(sides);
            }
            sides = next;
        }
    }

    /// Of `asked`, the cuts whose sheets reach each other, with `ends` to cut off the ends of curves
    /// within a sheet; those of `sure` stay.
    fn holding(
        &self,
        asked: &BTreeSet<Of>,
        sure: &BTreeSet<Of>,
        sides: &BTreeSet<Of>,
        [cuts, ends]: [&BTreeSet<Of>; 2],
    ) -> BTreeSet<Of> {
        let mut stays = Stays::new(self.cells, sides, cuts, ends);
        asked
            .iter()
            .filter(|c| sure.contains(c) || self.reach(**c, &mut stays).is_some())
            .copied()
            .collect()
    }

    /// Settles which of `possible` hold beside `out.cuts`, which stay as they are.
    fn decide(
        &mut self,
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
                        .flat_map(|(x, y, s)| [(*x, *s), (*y, *s)])
                        .flat_map(|(z, s)| z.heads.keys().map(move |k| (s, (z.sheet, *k))))
                })
                .filter(|(s, of)| self.may(s, *of))
                .map(|(_, of)| of)
                .collect();
            let widest = self.sides(&possible, &out.cuts, most, poll)?;
            let fewer = self.holding(&possible, &out.cuts, &widest, [&out.cuts, &possible]);
            let least = self.sides(&out.cuts, &fewer, BTreeSet::new(), poll)?;
            let more = self.holding(&fewer, &out.cuts, &least, [&fewer, &out.cuts]);
            if more != out.cuts || fewer != possible {
                out.cuts = more;
                possible = fewer;
                continue;
            }
            let mut stays = Stays::new(self.cells, &widest, &out.cuts, &out.cuts);
            let open: Vec<(Of, f64)> = possible
                .difference(&out.cuts)
                .filter_map(|c| self.reach(*c, &mut stays).map(|(gap, _)| (*c, gap)))
                .collect();
            let of = |open: &[(Of, f64)]| open.iter().map(|(_, gap)| *gap).min_by(f64::total_cmp);
            let Some(nearest) = of(&open) else {
                // Those left wait for each other to cut the ends of their curves off. Each is there
                // with the others, or `fewer` had left it out: the nearest of them are taken, and
                // bring the rest. One that what follows takes away again holds nothing off.
                let mut stays = Stays::new(self.cells, &widest, &out.cuts, &possible);
                let waiting: Vec<(Of, f64)> = possible
                    .difference(&out.cuts)
                    .filter_map(|c| self.reach(*c, &mut stays).map(|(gap, _)| (*c, gap)))
                    .collect();
                let Some(nearest) = of(&waiting) else {
                    out.continued = widest;
                    return Ok(());
                };
                let taken = as_near(&waiting, nearest);
                self.short.extend(&taken);
                out.cuts.extend(taken);
                continue;
            };
            // As near as the nearest: symmetric sheets are treated alike, whatever their order.
            let taken = as_near(&open, nearest);
            // Two that touch cut each other as they are drawn, whatever becomes of the place.
            if nearest > 0.0 {
                self.short.extend(&taken);
            }
            out.nearest.extend(&taken);
            out.cuts.extend(&taken);
        }
    }

    /// How the sheets cut each other, with the sides `filled` to continue where two touch. Every time
    /// it is decided again there are fewer cuts to decide on, so it ends.
    fn settled(&mut self, poll: &mut dyn FnMut() -> Result<()>) -> Result<Contacts> {
        loop {
            self.lone.clear();
            self.short.clear();
            let all = self.stretches.keys().copied();
            let all: BTreeSet<Of> = all.filter(|c| !self.lost.contains(c)).collect();
            let mut out = Contacts::default();
            self.decide(&mut out, all.clone(), poll)?;
            let met: BTreeSet<usize> = out.cuts.iter().flat_map(|(a, b)| [*a, *b]).collect();
            self.lone = (0..self.cells.len()).filter(|a| !met.contains(a)).collect();
            if !self.lone.is_empty() {
                let again = all
                    .iter()
                    .filter(|(a, b)| self.lone.contains(a) || self.lone.contains(b));
                let possible = again.chain(&out.cuts).copied().collect();
                self.decide(&mut out, possible, poll)?;
            }
            let mut stays = Stays::new(self.cells, &out.continued, &out.cuts, &out.cuts);
            let short = self.short.iter().copied();
            let lost: Vec<Of> = short
                .filter(|c| self.reach(*c, &mut stays).is_none())
                .collect();
            if lost.is_empty() {
                return Ok(out);
            }
            self.lost.extend(lost);
        }
    }

    /// The cuts by a part of a sheet that doesn't stay, which `met` leaves out or has as lent; and those
    /// that can't be made ([`Contacts::passed`]).
    ///
    /// The part of the sheet `b` of such a cut `(a, b)` runs toward what stays of `a`, or would stay of it
    /// past its sides that head to `b`, and hangs together with some of `b` as drawn, and one sheet that is joined to both parts it from all that stays of
    /// `b`. All of this is asked of the sheets as `met` continues and cuts them.
    fn lending(&self, met: &Contacts) -> (BTreeSet<Lent>, BTreeSet<Of>) {
        let mut stays = Stays::new(self.cells, &met.continued, &met.cuts, &met.cuts);
        let regular = &met.cuts - &met.lent;
        let asked = regular.iter().filter_map(|c| self.reach(*c, &mut stays));
        // The sides continued for a cut that isn't lent.
        let own: BTreeSet<Of> = asked.flat_map(|(_, sides)| sides).collect();
        let joined = |a: usize, z: usize| met.cuts.contains(&(a, z)) || met.cuts.contains(&(z, a));
        let (mut found, mut passed) = (BTreeSet::new(), BTreeSet::new());
        for (cut, all) in &self.stretches {
            let (a, b) = *cut;
            let Some(sheet) = self.cells.get(b).filter(|_| !regular.contains(cut)) else {
                continue;
            };
            let cut_by = |z: usize| met.cuts.contains(&(b, z));
            for (x, y, s) in all {
                let there = lends(x, y, s) && stays.parts(x, b);
                if !there || stays.holds(x, false, |_| true).is_none() {
                    continue;
                }
                let on = |k: usize| y.beyond.contains(&k) || met.continued.contains(&(b, k));
                let takes = |z: usize| {
                    let round = z != a && cut_by(z) && joined(a, z);
                    round && sheet.staying(on, |by| by == z).is_disjoint(&y.cells)
                };
                if !sheet.hangs_on_drawn(&y.cells, on, cut_by) || !(0..self.cells.len()).any(takes)
                {
                    continue;
                }
                // What stays of it past a side that nothing else continues ends nowhere there.
                let sides = y.beyond.iter().copied();
                let more: BTreeSet<usize> = sides.filter(|k| !own.contains(&(b, *k))).collect();
                let past = |i: &usize| {
                    let cell = sheet.cells.get(*i);
                    cell.is_some_and(|c| c.beyond.iter().all(|of| !of.is_disjoint(&more)))
                };
                if sheet.staying(on, cut_by).iter().any(past) {
                    passed.insert(*cut);
                } else {
                    found.insert((*cut, y.beyond.clone()));
                }
            }
        }
        (found, passed)
    }

    /// Takes the sheets that touch as drawn and that `met` cuts by neither the other for sheets short
    /// of each other: whether there are any more of them.
    fn part(&mut self, met: &Contacts) -> bool {
        let known = self.apart.len();
        let uncut = |(a, b): &Of| !met.cuts.contains(&(*a, *b)) && !met.cuts.contains(&(*b, *a));
        let touching = self.stretches.iter().filter(|(c, _)| uncut(c));
        let touching = touching.filter(|(_, s)| s.iter().any(|(.., s)| s.touch));
        self.apart.extend(touching.map(|(c, _)| *c));
        self.apart.len() > known
    }

    /// The sides past which what stays of the sheet `i`, continued at its sides `own` and cut by `met`,
    /// isn't closed: it goes on there for longer than the sheet is, or ends on another's surface where
    /// that sheet isn't, as drawn or continued at `sides`.
    fn open(
        &self,
        i: usize,
        own: &BTreeSet<usize>,
        sides: &BTreeSet<Of>,
        met: &Contacts,
    ) -> BTreeSet<usize> {
        let Some(sheet) = self.cells.get(i) else {
            return BTreeSet::new();
        };
        let staying = sheet.staying(|k| own.contains(&k), |z| met.cuts.contains(&(i, z)));
        let cells = staying.iter().filter_map(|c| sheet.cells.get(*c));
        let long = cells.flat_map(|c| &c.long);
        let cut = self
            .stretches
            .iter()
            .filter(|(c, _)| c.0 == i && met.cuts.contains(c));
        let ends = cut.flat_map(|(_, s)| s).filter(|(x, y, _)| {
            let there = y.beyond.iter().all(|k| sides.contains(&(y.sheet, *k)));
            !there
                && !x.uncut
                && !x.loose
                && x.beyond.is_subset(own)
                && !staying.is_disjoint(&x.cells)
        });
        long.chain(ends.flat_map(|(x, ..)| &x.beyond))
            .copied()
            .collect()
    }

    /// The sides, beside those `met` continues, at which a sheet comes in part only to one it touches,
    /// and at which the others close all it would gain before it has grown by its own length
    /// ([`List::open`]). None of `never`. First those go that are open with no other side of the sheet
    /// continued for a wedge, then all that are open together.
    fn wedges(
        &mut self,
        met: &Contacts,
        never: &BTreeSet<Of>,
        poll: &mut dyn FnMut() -> Result<()>,
    ) -> Result<BTreeSet<Of>> {
        let before = std::mem::take(&mut self.filled);
        let cut = self.stretches.iter().filter(|(c, _)| met.cuts.contains(c));
        let mut sides: BTreeSet<Of> = cut
            .flat_map(|(_, s)| s)
            .filter(|(.., s)| self.touch(s))
            .flat_map(|(x, y, _)| [*x, *y])
            .flat_map(|z| z.heads.keys().map(move |k| (z.sheet, *k)))
            .filter(|of| !never.contains(of))
            .chain(met.continued.iter().copied())
            .collect();
        let of = |i: usize, all: &BTreeSet<Of>| -> BTreeSet<usize> {
            all.iter()
                .filter(|(a, _)| *a == i)
                .map(|(_, k)| *k)
                .collect()
        };
        loop {
            poll()?;
            self.filled.clone_from(&sides);
            let mut stays = Stays::new(self.cells, &sides, &met.cuts, &met.cuts);
            let reached = met.cuts.iter().filter_map(|c| self.reach(*c, &mut stays));
            let mut next: BTreeSet<Of> = reached.flat_map(|(_, s)| s).collect();
            next.retain(|of| sides.contains(of));
            next.extend(&met.continued);
            let alone = |(i, k): &Of| {
                let mut own = of(*i, &met.continued);
                own.insert(*k);
                self.open(*i, &own, &next, met).contains(k)
            };
            let wedges = next.difference(&met.continued).copied();
            let mut open: BTreeSet<Of> = wedges.filter(alone).collect();
            if open.is_empty() {
                for i in 0..self.cells.len() {
                    let past = self.open(i, &of(i, &next), &next, met);
                    open.extend(past.into_iter().map(|k| (i, k)));
                }
            }
            next.retain(|of| met.continued.contains(of) || !open.contains(of));
            if next == sides {
                break;
            }
            sides = next;
        }
        self.filled = before;
        Ok(&sides - &met.continued)
    }
}

/// Which sheets, each parted into its `cells`, cut which, and the sides each is continued at to do
/// so.
///
/// A sheet that cuts none and is cut by none is asked again, allowed to go as far as its stretches
/// do; what the others settled stays. One that still meets nothing is in no cut.
///
/// Sheets that touch are continued to each other only at wedges the others close, and only where that
/// changes no cut: a side at which it would stays as drawn.
///
/// `poll` is asked before every pass over the stretches.
///
/// # Errors
/// Those of `poll`.
pub fn settle(
    cells: &[Cells],
    stretches: &[Stretch],
    poll: &mut dyn FnMut() -> Result<()>,
) -> Result<Contacts> {
    let (mut lent, mut never) = (BTreeSet::<Lent>::new(), BTreeSet::<Lent>::new());
    // Every pass either finds one more that can't be lent or lends one more, so it ends.
    loop {
        let mut list = List::new(cells, stretches);
        list.lent.clone_from(&lent);
        let mut met = settled_with_wedges(&mut list, poll)?;
        let of = |all: &BTreeSet<Lent>| -> BTreeSet<Of> { all.iter().map(|(c, _)| *c).collect() };
        met.lent = &of(&lent) & &met.cuts;
        let (now, passed) = list.lending(&met);
        let gone = &lent - &now;
        if !gone.is_empty() {
            lent.retain(|c| now.contains(c));
            never.extend(gone);
            continue;
        }
        let more = &(&now - &lent) - &never;
        if more.is_empty() {
            met.passed = &(&passed | &of(&now)) - &met.lent;
            return Ok(met);
        }
        lent.extend(more);
    }
}

/// [`settle`], with the cuts that `list` has lent.
fn settled_with_wedges(list: &mut List, poll: &mut dyn FnMut() -> Result<()>) -> Result<Contacts> {
    let mut met = list.settled(poll)?;
    while list.part(&met) {
        met = list.settled(poll)?;
    }
    let mut never = BTreeSet::new();
    loop {
        list.filled = list.wedges(&met, &never, poll)?;
        if list.filled.is_empty() {
            return Ok(met);
        }
        let with = list.settled(poll)?;
        if with.cuts == met.cuts {
            return Ok(with);
        }
        let other: BTreeSet<usize> = (&with.cuts ^ &met.cuts)
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .collect();
        let known = never.len();
        let filled = std::mem::take(&mut list.filled);
        never.extend(filled.iter().filter(|(a, _)| other.contains(a)));
        if never.len() == known {
            never.extend(filled);
        }
    }
}

#[cfg(test)]
#[path = "sheet_contacts_tests.rs"]
mod tests;
