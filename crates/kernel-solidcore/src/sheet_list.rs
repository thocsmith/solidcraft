//! The first half of a mutual trim of three or more sheets: which of them meet, and each continued
//! where it stops short ([`sheets_meeting`]). The second is a trim of each by those that cut it
//! ([`crate::trim_by_met_sheet`]). The decision is solidcore's
//! ([`solidcore_ops::sheets_meeting`]), made from the sheets as they are, so it doesn't depend on
//! their order; this file continues the bodies by the lengths it gives, and words what it notes.
//!
//! A sheet cuts along its surface as far as that goes, and one that ends (a B-spline's) goes on as
//! itself only as far as the sheet was continued. So what cuts what is decided of the sheets as they
//! were continued ([`met_as_grown`]): the ones that are cut, and that cut.

use solidcore_record::Vec3;
use solidcraft_smlib::trim::{Kind, Listed, Meeting, Meets, Note};

use crate::body::Body;
use crate::distance::{Members, faces_closest};
use crate::splitface::{SplitTool, ToolSide};
use crate::surface_extend_beside::touching;
use crate::surface_trim::{check_keep, distance_to, on_one_surface, point_words, touch_of};
use crate::surface_untrim::face_points;
use crate::{KernelError, Result, TrimKeep};

/// One sheet of a list trimmed by one another, over solidcore's body.
pub type ListedSheet<'a> = solidcraft_kernel_api::op_values::ListedSheet<'a, Body>;
/// How the sheets of a list meet ([`sheets_meeting`]), over solidcore's body.
pub type SheetsMeeting = solidcraft_kernel_api::op_values::SheetsMeeting<Body>;

/// How near a continued sheet must come to the places it was continued for, in its size.
const REACHED: f64 = 2e-3;

/// How the sheets of a list trimmed by one another meet, and each sheet continued, with `extend`,
/// where it stops short of another it is to meet. The same in every order of the list. A sheet
/// that meets none of the others is cut by none, and a note names it.
///
/// # Errors
/// [`KernelError::Invalid`], naming the sheet: a solid; one that can't be continued.
/// [`KernelError::Internal`] for one that, continued, doesn't reach what it was continued for.
pub fn sheets_meeting(listed: &[ListedSheet<'_>], extend: bool) -> Result<SheetsMeeting> {
    for ListedSheet { name, body, keep } in listed {
        body.require_brep("trim")?;
        if !body.is_surface() {
            return Err(KernelError::Invalid(format!("`{name}` is a solid: a mutual trim takes surfaces")));
        }
        check_keep(&TrimKeep::Regions(keep))?;
    }
    let one_surface: Vec<bool> = listed.iter().map(|s| on_one_surface(s.body)).collect();
    let (met, grown) = met_as_grown(listed, &one_surface, extend)?;
    let name = |k: usize| listed.get(k).map_or("", |s| s.name);
    let mut notes: Vec<String> = Vec::new();
    // Two sides that end at one corner say the same.
    for note in met.notes.iter().map(|n| words(n, name, extend)) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    let sides = met.sheets.iter().map(|s| s.lengths.iter().map(|(at, _)| Vec3::from(*at)).collect()).collect();
    let (cut_by, ends_at): (Vec<Vec<usize>>, Vec<Vec<usize>>) = met.sheets.into_iter().map(|s| (s.cut_by, s.ends_at)).unzip();
    let alone: Vec<bool> = (0..listed.len()).map(|k| cut_by.get(k).is_some_and(Vec::is_empty) && !cut_by.iter().flatten().any(|l| *l == k)).collect();
    if alone.iter().all(|a| *a) {
        return Err(KernelError::Invalid("none of the surfaces meets another: bring them nearer".into()));
    }
    for (k, _) in alone.iter().enumerate().filter(|(_, a)| **a) {
        notes.push(format!("`{}` meets none of the other surfaces and is left as it is", name(k)));
    }
    Ok(SheetsMeeting { grown, sides, cut_by, one_surface, ends_at, alone, notes })
}

/// How the sheets `bodies`, to keep the points of `listed`, meet as solidcore decides it, with only the
/// cuts `among`: the sheet that is cut and the one that cuts it.
fn decided(listed: &[ListedSheet<'_>], bodies: &[&Body], one_surface: &[bool], extend: bool, among: &[[usize; 2]]) -> Result<Meeting> {
    let mut breps = Vec::with_capacity(bodies.len());
    for (sheet, body) in listed.iter().zip(bodies) {
        breps.push((crate::native::smlib_body(body)?, sheet.keep.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), touch_of(body)));
    }
    // The curve a sheet cuts along is the cutter's: it says which surfaces it continues.
    let straight = bodies.iter().map(|b| crate::splitface::tool_is_continued(b, 0));
    let given: Vec<Listed> = breps
        .iter()
        .zip(one_surface)
        .zip(straight)
        .map(|(((body, keep, near), one), straight)| Listed { body, keep, near: *near, one: *one, straight })
        .collect();
    solidcraft_smlib::trim::sheets_meeting(&given, extend, Some(among)).map_err(|e| crate::smlib_error("trim: how the surfaces meet", e))
}

/// The decision how the sheets `listed` meet, and each of them continued as it says; `None` for one that
/// isn't.
///
/// With `extend` it says first who is brought to whom, and how far. How a sheet on a surface that
/// ends then cuts is only known of the sheet as it was continued, so where there is one, the decision is
/// that of the continued sheets as they are. A sheet is continued a little farther than it has to, and
/// what it comes to there it isn't to cut. So only the cuts of the first may be made in it, and those by
/// a sheet that touches the other as listed and is as it was. Two that were brought to each other and
/// then don't meet are let go, and the rest is decided and continued without them.
fn met_as_grown(listed: &[ListedSheet<'_>], one_surface: &[bool], extend: bool) -> Result<(Meeting, Vec<Option<Body>>)> {
    let as_listed: Vec<&Body> = listed.iter().map(|s| s.body).collect();
    let ends = |(body, one): (&&Body, &bool)| *one && !crate::splitface::tool_runs_on(body, 0);
    let again = extend && as_listed.iter().zip(one_surface).any(ends);
    let n = listed.len();
    let mut among: Vec<[usize; 2]> = (0..n).flat_map(|i| (0..n).filter(move |j| *j != i).map(move |j| [i, j])).collect();
    loop {
        let met = decided(listed, &as_listed, one_surface, extend, &among)?;
        let mut grown = Vec::with_capacity(listed.len());
        for (sheet, meets) in listed.iter().zip(&met.sheets) {
            grown.push(if meets.lengths.is_empty() { None } else { Some(continued(sheet, meets)?) });
        }
        if !again {
            return Ok((met, grown));
        }
        let brought = cuts(&met);
        let touch = |[i, j]: &[usize; 2]| met.touching.contains(&[*i.min(j), *i.max(j)]);
        let as_it_was = |j: usize| grown.get(j).is_some_and(Option::is_none);
        let may: Vec<[usize; 2]> = among.iter().copied().filter(|c| brought.contains(c) || touch(c) && as_it_was(c[1])).collect();
        let now: Vec<&Body> = as_listed.iter().zip(&grown).map(|(b, g)| g.as_ref().unwrap_or(b)).collect();
        let mut last = decided(listed, &now, one_surface, false, &may)?;
        let made = cuts(&last);
        let either = |all: &[[usize; 2]], [i, j]: &[usize; 2]| all.contains(&[*i, *j]) || all.contains(&[*j, *i]);
        let let_go = |p: &[usize; 2]| either(&brought, p) && !touch(p) && !either(&made, p);
        if !among.iter().any(let_go) {
            // What stays apart, and what ends short, is what could not be brought together. Nor does a
            // sheet close an edge by being continued farther than it has to: one that the first
            // decision leaves open stays so, as long as that cut is made.
            last.notes.retain(|n| n.kind == Kind::Open);
            let named: Vec<[usize; 2]> = last.notes.iter().map(|n| n.sheets).collect();
            let still = |n: &Note| n.kind != Kind::Open || made.contains(&n.sheets) && !named.contains(&n.sheets);
            last.notes.extend(met.notes.into_iter().filter(still));
            // The sheets as continued are asked how they meet, not where they were.
            for (last, met) in last.sheets.iter_mut().zip(met.sheets) {
                last.lengths = met.lengths;
            }
            return Ok((last, grown));
        }
        among.retain(|p| !let_go(p));
    }
}

/// The cuts of `met`: the sheet that is cut, and the one that cuts it.
fn cuts(met: &Meeting) -> Vec<[usize; 2]> {
    let of = met.sheets.iter().enumerate().flat_map(|(i, s)| s.cut_by.iter().map(move |j| [i, *j]));
    of.collect()
}

/// `sheet` continued as `meets` says, and checked against it.
fn continued(sheet: &ListedSheet<'_>, meets: &Meets) -> Result<Body> {
    let size = sheet.body.size();
    let least = touch_of(sheet.body);
    let sides: Vec<(Vec3, f64)> = meets.lengths.iter().map(|(at, by)| (Vec3::from(*at), by.max(least))).collect();
    let long = crate::surface_extend::extend_each(sheet.body, &sides).map_err(|e| match e {
        KernelError::Invalid(why) => KernelError::Invalid(format!("`{}` can't be extended to meet the others: {why}", sheet.name)),
        e => e,
    })?;
    let faces: Vec<usize> = (0..long.face_count()).collect();
    for at in meets.places.iter().map(|p| Vec3::from(*p)) {
        let off = distance_to(at, &long, Members::Faces(&faces))?;
        if off > REACHED * size {
            return Err(KernelError::Internal(format!(
                "mutual trim: `{}` was extended to meet another surface at {} and ends {off} mm from there",
                sheet.name,
                point_words(at)
            )));
        }
    }
    Ok(long)
}

/// `cut`, cut from the sheet `drawn` continued, without the faces that are all new: a sheet is
/// continued a little farther than it has to, and a strip past the cut that hangs on a neighbour that
/// stays is no part of the sheet. `None` where there is none. A face that touches the face it was
/// continued from stays.
///
/// # Errors
/// A face that can't be measured, or can't be taken off; a stop.
pub fn without_added_pieces(cut: &Body, drawn: &Body) -> Result<Option<Body>> {
    if cut.face_count() < 2 || drawn.face_count() < 2 {
        return Ok(None);
    }
    let inside = face_points(cut)?;
    // The faces of `drawn` on the surface of each face of `cut`.
    let mut from: Vec<Vec<usize>> = vec![Vec::new(); cut.face_count()];
    for face in 0..drawn.face_count() {
        for f in on_surface_of(drawn, face, cut, &inside)? {
            if let Some(from) = from.get_mut(f) {
                from.push(face);
            }
        }
    }
    let mut added = Vec::new();
    for (f, from) in from.iter().enumerate().filter(|(_, from)| !from.is_empty()) {
        if faces_closest(cut, &[f], drawn, from)?.is_some_and(|d| d.distance > touch_of(drawn).max(touching(cut, drawn))) {
            added.push(f);
        }
    }
    if added.is_empty() || added.len() == cut.face_count() {
        return Ok(None);
    }
    crate::surfaces::faces_taken_away(cut, &added).map(Some)
}

/// The faces of `piece` whose points `inside` lie on the surface of the face `face` of `sheet`.
pub(crate) fn on_surface_of(sheet: &Body, face: usize, piece: &Body, inside: &[Vec3]) -> Result<Vec<usize>> {
    let surface = ToolSide::of_as_it_is(&SplitTool::Face { body: sheet, face }, piece)?;
    let near = touching(sheet, piece);
    // One whose side can't be told (not a number) is on another.
    Ok(inside.iter().enumerate().filter(|(_, p)| surface.at(**p).abs() <= near).map(|(f, _)| f).collect())
}

pub(crate) fn all_faces(b: &Body) -> Vec<usize> {
    (0..b.face_count()).collect()
}

/// A note in words.
fn words<'a>(note: &Note, name: impl Fn(usize) -> &'a str, extend: bool) -> String {
    let [a, b] = note.sheets.map(name);
    let at = point_words(Vec3::from(note.at));
    match note.kind {
        Kind::Open => format!("`{a}` is trimmed at {at} where `{b}` does not reach it: its edge there is left open"),
        Kind::Apart if extend => {
            format!("`{a}` and `{b}` would meet at {at} but are left apart: if they should meet, extend them first with Surface Extend")
        }
        Kind::Apart => format!("`{a}` and `{b}` stop short of each other and are not trimmed by each other: turn on Extend to close the gap"),
        Kind::Ends => format!("`{a}` can't be extended far enough at {at}: its surface turns away before that, and its edge there is left open"),
    }
}

#[cfg(test)]
mod tests {
    use solidcore_record::{Loop2, Plane, Region2, Vec2};
    use solidcraft_geom::PlaneGeom;

    use super::*;

    /// A rectangle on `plane` between two corners.
    fn rect(plane: &Plane, [u0, v0]: [f64; 2], [u1, v1]: [f64; 2]) -> Body {
        let outer = Loop2::polygon(&[Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)]);
        crate::patch_region(plane, &Region2 { outer, holes: vec![] }).unwrap()
    }

    /// Two walls 3 over a base: stopped at its first check for a stop, half way and at its last, the
    /// question how they meet ends as a stop, never as a refusal of the surfaces or as an answer.
    #[test]
    fn a_cancelled_meeting_is_a_stop() {
        let upright = |at: Vec3, along: Vec3| Plane::new(at, along, Vec3::new(0.0, 0.0, 1.0)).unwrap();
        let base = rect(&Plane::XY, [0.0, 0.0], [40.0, 30.0]);
        let first = rect(&upright(Vec3::new(20.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)), [0.0, 3.0], [30.0, 20.0]);
        let second = rect(&upright(Vec3::new(0.0, 15.0, 0.0), Vec3::new(1.0, 0.0, 0.0)), [0.0, 3.0], [40.0, 20.0]);
        let keeps = [Vec3::new(5.0, 5.0, 0.0), Vec3::new(20.0, 5.0, 10.0), Vec3::new(5.0, 15.0, 10.0)].map(|p| [p]);
        let bodies = [("Base", &base), ("First", &first), ("Second", &second)];
        let listed: Vec<ListedSheet> = bodies.iter().zip(&keeps).map(|((name, body), keep)| ListedSheet { name, body, keep }).collect();
        let met = |limit: u64| {
            let counted = || (sheets_meeting(&listed, true), solidcraft_smlib::stop::token().and_then(|t| t.polls()).unwrap());
            solidcraft_smlib::stop::within_polls(limit, counted).0
        };
        // What the bodies keep of the first time is not worked out again, so the checks of the second count.
        let (before, _) = met(u64::MAX);
        let (whole, checks) = met(u64::MAX);
        for got in [before, whole] {
            assert_eq!(got.unwrap().cut_by, [vec![1, 2], vec![0, 2], vec![0, 1]]);
        }
        assert!(checks > 2, "{checks}");
        for limit in [1, checks / 2, checks] {
            let e = met(limit).0.err().unwrap_or_else(|| panic!("{limit} of {checks}: an answer"));
            assert!(matches!(e, KernelError::Stopped(_)), "{limit} of {checks}: {e}");
        }
    }
}
