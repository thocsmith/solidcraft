//! How the sheets of a list trimmed by one another meet, decided for all of them together before
//! any is changed ([`sheets_meeting`]): which cut which, and how far each is continued first where
//! it stops short.
//!
//! It composes the kernel's own parts: each sheet laid out flat and the curves they share
//! ([`solidcore::query::sheet_layout`]), those curves in stretches
//! ([`solidcore::query::sheet_stretches`]), and the decision ([`solidcore::query::sheet_contacts`]).
//! It computes nothing. The caller continues each sheet by the lengths given, checks that it
//! reached the places named, and cuts.

use solidcore::math::Point3;
use solidcore::query::sheet_contacts::settle;
use solidcore::query::sheet_layout::{lay_out, point_at, shared, straight, Drawn};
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
}

/// What the caller is to tell the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The first sheet is cut here, and the second does not come to the cut.
    Open,
    /// The two would meet here if they were continued, and are not.
    Apart,
    /// The first sheet's surface runs on no farther than this past its side.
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
    /// A point on each side it is continued past, and by how much.
    pub lengths: Vec<([f64; 3], f64)>,
    /// Whether cuts close all it gains: it may then be continued farther than it has to.
    pub closed: bool,
    /// Places the continued sheet must reach.
    pub places: Vec<[f64; 3]>,
}

/// How the sheets of a list meet.
#[derive(Debug, Clone, Default)]
pub struct Meeting {
    /// Each sheet, in the order of the list.
    pub sheets: Vec<Meets>,
    /// What stays open or short.
    pub notes: Vec<Note>,
}

impl Answer for Drawn {}
impl Answer for Meeting {}

/// How the sheets `listed` meet; without `extend` as they are drawn. The answer is the same in
/// every order of the list.
///
/// # Errors
/// The kernel's: a face without a surface, a curve that can't be found, a stop.
pub fn sheets_meeting(listed: &[Listed<'_>], extend: bool) -> Result<Meeting> {
    const CALL: &str = "sheets_meeting";
    let mut drawn = Vec::with_capacity(listed.len());
    for sheet in listed {
        let keep: Vec<Point3> = sheet
            .keep
            .iter()
            .map(|[x, y, z]| Point3::new(*x, *y, *z))
            .collect();
        drawn.push(read_body(CALL, sheet.body, |k, b| {
            Drawn::read(k, b, &keep, sheet.near)
        })?);
    }
    run(CALL, |k| {
        lay_out(k, &mut drawn, extend)?;
        let curves = shared(k, &drawn)?;
        let laid: Vec<_> = drawn.iter().map(|d| d.laid.clone()).collect();
        let on = |sheet: usize, chart: usize, way| {
            let sheet = drawn.get(sheet);
            sheet.is_some_and(|d| straight(k, d, chart, way))
        };
        let mut poll = || k.check_cancelled(CALL);
        let taken = stretches(&laid, &curves, &on, &mut poll)?;
        let mut asked = taken.stretches.clone();
        asked.retain(|s| extend || s.on.iter().all(|x| x.beyond.is_empty()));
        let met = settle(laid.len(), &asked, &mut poll)?;
        let unclosed = taken.unclosed(&met);
        let mut out = Meeting::default();
        for i in 0..drawn.len() {
            let cut_by = met
                .cuts
                .iter()
                .filter(|(a, _)| *a == i)
                .map(|(_, b)| *b)
                .collect();
            out.sheets.push(Meets {
                cut_by,
                closed: !unclosed.contains(&i),
                ..Meets::default()
            });
        }
        let point = |of| point_at(k, &drawn, &curves, of).map(|p| p.to_array());
        for ((i, edge), by) in taken.lengths(&met) {
            let side = drawn.get(i).and_then(|d| d.edges.get(edge));
            if let (Some((_, middle)), Some(sheet)) = (side, out.sheets.get_mut(i)) {
                sheet.lengths.push((middle.to_array(), by));
            }
        }
        for (i, of) in taken.needed(&met) {
            if let Some(sheet) = out.sheets.get_mut(i) {
                sheet.places.push(point(of)?);
            }
        }
        for left in taken.left(&met) {
            let (kind, sheets, of) = match left {
                Left::Open(sheets, of) => (Kind::Open, sheets, of),
                Left::Apart(sheets, of) => (Kind::Apart, sheets, of),
                Left::Ends([i, edge], of) => {
                    if drawn.get(i).and_then(|d| d.limit(edge)).is_none() {
                        continue;
                    }
                    (Kind::Ends, [i, i], of)
                }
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
