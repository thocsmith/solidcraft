//! The first half of a mutual trim of three or more sheets: which of them meet, and each continued
//! where it stops short ([`sheets_meeting`]). The second is a trim of each by those that cut it
//! ([`crate::trim_by_met_sheet`]). The decision is solidcore's
//! ([`solidcore_ops::sheets_meeting`]), made from the sheets as they are, so it doesn't depend on
//! their order; this file continues the bodies by the lengths it gives, and words what it notes.

use solidcore_record::Vec3;
use solidcraft_smlib::trim::{Kind, Listed, Meets, Note};

use crate::body::Body;
use crate::distance::Members;
use crate::surface_trim::{check_keep, distance_to, on_one_surface, point_words, touch_of};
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
    let mut breps = Vec::with_capacity(listed.len());
    for ListedSheet { name, body, keep } in listed {
        body.require_brep("trim")?;
        if !body.is_surface() {
            return Err(KernelError::Invalid(format!("`{name}` is a solid: a mutual trim takes surfaces")));
        }
        check_keep(&TrimKeep::Regions(keep))?;
        breps.push((crate::native::smlib_body(body)?, keep.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), touch_of(body)));
    }
    let one_surface: Vec<bool> = listed.iter().map(|s| on_one_surface(s.body)).collect();
    // The curve a sheet cuts along is the cutter's: it says which surfaces it continues.
    let straight = listed.iter().map(|s| crate::splitface::tool_is_continued(s.body, 0));
    let given: Vec<Listed> = breps
        .iter()
        .zip(&one_surface)
        .zip(straight)
        .map(|(((body, keep, near), one), straight)| Listed { body, keep, near: *near, one: *one, straight })
        .collect();
    let met = solidcraft_smlib::trim::sheets_meeting(&given, extend).map_err(|e| crate::smlib_error("trim: how the surfaces meet", e))?;
    let mut grown = Vec::with_capacity(listed.len());
    for (sheet, meets) in listed.iter().zip(&met.sheets) {
        grown.push(if meets.lengths.is_empty() { None } else { Some(continued(sheet, meets)?) });
    }
    let name = |k: usize| listed.get(k).map_or("", |s| s.name);
    let mut notes: Vec<String> = Vec::new();
    // Two sides that end at one corner say the same.
    for note in met.notes.iter().map(|n| words(n, name, extend)) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    let cut_by: Vec<Vec<usize>> = met.sheets.into_iter().map(|s| s.cut_by).collect();
    let alone: Vec<bool> = (0..listed.len()).map(|k| cut_by.get(k).is_some_and(Vec::is_empty) && !cut_by.iter().flatten().any(|l| *l == k)).collect();
    if alone.iter().all(|a| *a) {
        return Err(KernelError::Invalid("none of the surfaces meets another: bring them nearer".into()));
    }
    for (k, _) in alone.iter().enumerate().filter(|(_, a)| **a) {
        notes.push(format!("`{}` meets none of the other surfaces and is left as it is", name(k)));
    }
    Ok(SheetsMeeting { grown, cut_by, one_surface, alone, notes })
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
