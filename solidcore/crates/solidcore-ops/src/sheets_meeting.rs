//! How the sheets of a list trimmed by one another meet, decided for all of them together before
//! any is changed ([`sheets_meeting`]): which cut which, and how far each is continued first where
//! it stops short.
//!
//! It composes the kernel's own parts: each sheet laid out flat and the curves they share
//! ([`solidcore::query::sheet_layout`]), those curves in stretches
//! ([`solidcore::query::sheet_stretches`]), and the decision ([`solidcore::query::sheet_contacts`]).
//! It computes nothing. The caller continues each sheet by the lengths given, checks that it
//! reached the places named, and cuts.
//!
//! How a sheet cuts depends on how far it was continued where its surface ends, as a B-spline one's
//! does. So the caller asks again of the continued sheets, as they then are and without `extend`, and
//! only of the cuts that were to be made (`among`): that answer is about the very sheets that are cut.

use std::collections::BTreeSet;

use solidcore::math::Point3;
use solidcore::query::sheet_contacts::{settle, Stretch};
use solidcore::query::sheet_layout::{laid_out, point_at, straight, Drawn, LaidOut};
use solidcore::query::sheet_stretches::{stretches, Left};

use crate::body::Body;
use crate::session::{read_body, run, Answer};
use crate::Result;

/// A sheet of the list: its body, the points to keep, and the length under which two of its places
/// are one.
#[derive(Debug, Clone, Copy)]
pub struct Listed<'a> {
    /// The sheet.
    pub body: &'a Body,
    /// The points to keep.
    pub keep: &'a [[f64; 3]],
    /// The length.
    pub near: f64,
    /// Whether the caller cuts with it as one surface, past its edges, and keeps one side.
    pub one: bool,
    /// Whether the caller cuts with that surface over its whole box, continued straight past it where
    /// the cut would end inside what it cuts ([`crate::split::face_tool`]).
    pub straight: bool,
}

/// What the caller is to tell the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The first sheet is cut here, and the second does not come to the cut: between places where
    /// it does, or nowhere.
    Open,
    /// The two would meet here if they were continued, and are not.
    Apart,
    /// The first sheet's surface runs on no farther than this past its side, short of what it
    /// meets.
    Ends,
}

/// A place left open or short.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// What it is.
    pub kind: Kind,
    /// The two sheets, by their places in the list; the same twice for [`Kind::Ends`].
    pub sheets: [usize; 2],
    /// Where.
    pub at: [f64; 3],
}

/// What becomes of one sheet.
#[derive(Debug, Clone, Default)]
pub struct Meets {
    /// The sheets that cut it, by their places in the list: none where it meets nothing.
    pub cut_by: Vec<usize>,
    /// A point on each side it is continued past, and by how much, in the order to continue it in:
    /// a little farther than it has to where cuts take the rest away.
    pub lengths: Vec<([f64; 3], f64)>,
    /// Places the continued sheet must reach.
    pub places: Vec<[f64; 3]>,
    /// Those of `cut_by` along which what stays of it ends: a cut by another only takes away what
    /// these do.
    pub ends_at: Vec<usize>,
}

/// How the sheets of a list meet.
#[derive(Debug, Clone, Default)]
pub struct Meeting {
    /// Each sheet, in the order of the list.
    pub sheets: Vec<Meets>,
    /// What stays open or short.
    pub notes: Vec<Note>,
    /// The pairs that touch as they are drawn, the lower place first.
    pub touching: Vec<[usize; 2]>,
}

impl Answer for Drawn {}
impl Answer for Meeting {}

/// How the sheets `listed` meet; without `extend` as they are drawn. With `among`, a sheet may only be
/// cut by another where that names the two, the one that is cut first. The answer is the same in every
/// order of the list.
///
/// # Errors
/// The kernel's: a face without a surface, a curve that can't be found, a stop.
pub fn sheets_meeting(
    listed: &[Listed<'_>],
    extend: bool,
    among: Option<&[[usize; 2]]>,
) -> Result<Meeting> {
    const CALL: &str = "sheets_meeting";
    let mut drawn = Vec::with_capacity(listed.len());
    for sheet in listed {
        let keep: Vec<Point3> = sheet
            .keep
            .iter()
            .map(|[x, y, z]| Point3::new(*x, *y, *z))
            .collect();
        let mut read = read_body(CALL, sheet.body, |k, b| {
            Drawn::read(k, b, &keep, sheet.near)
        })?;
        read.laid.one = sheet.one;
        read.straight = sheet.one && sheet.straight;
        drawn.push(read);
    }
    run(CALL, |k| {
        let LaidOut { curves, as_drawn } = laid_out(k, &mut drawn, extend)?;
        let laid: Vec<_> = drawn.iter().map(|d| d.laid.clone()).collect();
        let on = |sheet: usize, chart: usize, way| {
            let sheet = drawn.get(sheet);
            sheet.map_or(Ok(false), |d| straight(k, d, chart, way))
        };
        let mut poll = || k.check_cancelled(CALL);
        let taken = stretches(&laid, &curves, &on, &mut poll)?;
        let pair = |s: &Stretch| {
            let [a, b] = [s.on[0].sheet, s.on[1].sheet];
            [a.min(b), a.max(b)]
        };
        let as_they_are = |s: &Stretch| s.on.iter().all(|x| x.beyond.is_empty());
        let mut asked = taken.stretches.clone();
        asked.retain(|s| extend || as_they_are(s));
        if let Some(among) = among {
            for s in &mut asked {
                let [a, b] = &mut s.on;
                a.uncut |= !among.contains(&[a.sheet, b.sheet]);
                b.uncut |= !among.contains(&[b.sheet, a.sheet]);
            }
            asked.retain(|s| s.on.iter().any(|x| !x.uncut));
        }
        let met = settle(&taken.cells, &asked, &mut poll)?;
        // One that isn't cut with another may stop short of it, and no note could say so.
        if let Some((on, why)) = as_drawn {
            let cut = |i: usize, j: usize| met.cuts.contains(&(i, j)) || met.cuts.contains(&(j, i));
            if on
                .iter()
                .any(|i| (0..drawn.len()).any(|j| j != *i && !cut(*i, j)))
            {
                return Err(why);
            }
        }
        let mut out = Meeting::default();
        let touching = taken.stretches.iter().filter(|s| s.touch).map(pair);
        out.touching.extend(touching.collect::<BTreeSet<_>>());
        let ends_at = taken.ends_at(&met);
        for i in 0..drawn.len() {
            let cut_by = met
                .cuts
                .iter()
                .filter(|(a, _)| *a == i)
                .map(|(_, b)| *b)
                .collect();
            let ends_at = ends_at.iter().filter(|(a, _)| *a == i);
            out.sheets.push(Meets {
                cut_by,
                ends_at: ends_at.map(|(_, b)| *b).collect(),
                ..Meets::default()
            });
        }
        let point = |of| point_at(k, &drawn, &curves, of).map(Point3::to_array);
        let mut lengths = Vec::new();
        for ((i, edge), by) in taken.roomy(&met, &laid) {
            let sheet = drawn.get(i);
            let side = sheet.and_then(|d| Some((d, d.edges.get(edge)?)));
            if let Some((d, (_, middle))) = side {
                let (round, by) = d.at_the_edge(k, edge, by)?;
                lengths.push((!round, i, (middle.to_array(), by)));
            }
        }
        // The sides that go round come first (`at_the_edge`).
        lengths.sort_by_key(|(after, ..)| *after);
        for (_, i, length) in lengths {
            if let Some(sheet) = out.sheets.get_mut(i) {
                sheet.lengths.push(length);
            }
        }
        for (i, of) in taken.needed(&met) {
            if let Some(sheet) = out.sheets.get_mut(i) {
                sheet.places.push(point(of)?);
            }
        }
        for left in taken.left(&met, &curves) {
            let (kind, sheets, of) = match left {
                Left::Open(sheets, of) => (Kind::Open, sheets, of),
                Left::Apart(sheets, of) => (Kind::Apart, sheets, of),
                Left::Ends([i, _], of) => (Kind::Ends, [i, i], of),
            };
            out.notes.push(Note {
                kind,
                sheets,
                at: point(of)?,
            });
        }
        Ok(out)
    })
}

#[cfg(test)]
#[path = "sheets_meeting_tests.rs"]
// Closed forms of the tests, not ops geometry.
#[allow(clippy::disallowed_methods)]
mod tests;
