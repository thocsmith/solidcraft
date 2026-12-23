//! The first half of a mutual trim of three or more sheets: which of them meet, and each continued
//! where it stops short ([`sheets_meeting`]). The second is a trim of each by those that cut it
//! ([`crate::trim_by_met_sheet`]). The decision is solidcore's
//! ([`solidcore_ops::sheets_meeting`]), made from the sheets as they are, so it doesn't depend on
//! their order; this file continues the bodies by the lengths it gives, and words what it notes.

use solidcraft_geom::prelude::*;
use solidcraft_smlib::sheets::{Kind, Listed, Meets, Note};

use crate::body::Body;
use crate::distance::Members;
use crate::surface_trim::{check_keep, distance_to, on_one_surface, point_words, touch_of};
use crate::{KernelError, Result, TrimKeep};

/// One sheet of a list trimmed by one another, over solidcore's body.
pub type ListedSheet<'a> = solidcraft_kernel_api::op_values::ListedSheet<'a, Body>;
/// How the sheets of a list meet ([`sheets_meeting`]), over solidcore's body.
pub type SheetsMeeting = solidcraft_kernel_api::op_values::SheetsMeeting<Body>;

/// How much farther than it has to a sheet is continued where cuts take the rest away: of the
/// length, and of its size.
const ROOM: [f64; 2] = [0.05, 0.01];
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
    let given: Vec<Listed> = breps.iter().map(|(body, keep, near)| Listed { body, keep, near: *near }).collect();
    let met =
        solidcraft_smlib::sheets::sheets_meeting(&given, extend).map_err(|e| KernelError::Failed(format!("trim: how the surfaces meet: {e}")))?;
    let mut grown = Vec::with_capacity(listed.len());
    for (sheet, meets) in listed.iter().zip(&met.sheets) {
        grown.push(if meets.lengths.is_empty() { None } else { Some(continued(sheet, meets)?) });
    }
    let name = |k: usize| listed.get(k).map_or("", |s| s.name);
    let mut notes: Vec<String> = met.notes.iter().map(|n| words(n, name, extend)).collect();
    let cut_by: Vec<Vec<usize>> = met.sheets.into_iter().map(|s| s.cut_by).collect();
    let alone: Vec<bool> = (0..listed.len()).map(|k| cut_by.get(k).is_some_and(Vec::is_empty) && !cut_by.iter().flatten().any(|l| *l == k)).collect();
    if alone.iter().all(|a| *a) {
        return Err(KernelError::Invalid("none of the surfaces meets another: bring them nearer".into()));
    }
    for (k, _) in alone.iter().enumerate().filter(|(_, a)| **a) {
        notes.push(format!("`{}` meets none of the other surfaces and is left as it is", name(k)));
    }
    Ok(SheetsMeeting { grown, cut_by, one_surface: listed.iter().map(|s| on_one_surface(s.body)).collect(), alone, notes })
}

/// `sheet` continued as `meets` says, and checked against it.
fn continued(sheet: &ListedSheet<'_>, meets: &Meets) -> Result<Body> {
    let size = sheet.body.size();
    let [part, whole] = if meets.closed { ROOM } else { [0.0; 2] };
    let least = touch_of(sheet.body);
    let sides: Vec<(Vec3, f64)> = meets.lengths.iter().map(|(at, by)| (Vec3::from(*at), (by * (1.0 + part) + whole * size).max(least))).collect();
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
