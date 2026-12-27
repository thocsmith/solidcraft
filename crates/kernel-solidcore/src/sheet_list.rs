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
use solidcraft_kernel_api::op_values::{EndShort, RunsOff};
use solidcraft_smlib::trim::{Kind, Listed, Meeting, Meets, Note};

use crate::body::Body;
use crate::distance::Members;
use crate::surface_trim::{check_keep, distance_to, ends_turned_away, on_one_surface, point_words, short_of, stops_short, touch_of, work_stopped};
use crate::{KernelError, Result, TrimKeep};

/// One sheet of a list trimmed by one another, over solidcore's body.
pub type ListedSheet<'a> = solidcraft_kernel_api::op_values::ListedSheet<'a, Body>;
/// How the sheets of a list meet ([`sheets_meeting`]), over solidcore's body.
pub type SheetsMeeting = solidcraft_kernel_api::op_values::SheetsMeeting<Body>;

/// How near a continued sheet must come to the places it was continued for, in its size.
const REACHED: f64 = 2e-3;

/// How the sheets of a list trimmed by one another meet, and each sheet continued, with `extend`,
/// where it stops short of another it is to meet. The same in every order of the list. A sheet
/// that meets none of the others is cut by none, and a note names it. With `extend` it also says
/// which ends of a sheet of several surfaces head toward another sheet but turn away before it
/// ([`ends_turned_away`]): the decision, which goes by the lines two sheets share, knows nothing there.
/// Without `extend` two that it would bring together are refused, as a trim of the two alone is
/// ([`refuse_short`]).
///
/// # Errors
/// [`KernelError::Invalid`], naming the sheet: a solid; one that can't be continued; without `extend`
/// one that stops short of another it would meet.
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
    if !extend {
        refuse_short(listed, &one_surface, &met)?;
    }
    let name = |k: usize| listed.get(k).map_or("", |s| s.name);
    // The pairs a note says stay apart already.
    let apart: Vec<[usize; 2]> = met.notes.iter().filter(|n| n.kind != Kind::Open).map(|n| n.sheets).collect();
    let open = met.notes.iter().filter(|n| n.kind == Kind::Open).map(|n| (n.sheets[0], Vec3::from(n.at))).collect();
    let mut notes: Vec<String> = Vec::new();
    // Two sides that end at one corner say the same.
    for note in met.notes.iter().map(|n| words(n, name, extend)) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    let (cut_by, ends_at): (Vec<Vec<usize>>, Vec<Vec<usize>>) = met.sheets.into_iter().map(|s| (s.cut_by, s.ends_at)).unzip();
    let alone: Vec<bool> = (0..listed.len()).map(|k| cut_by.get(k).is_some_and(Vec::is_empty) && !cut_by.iter().flatten().any(|l| *l == k)).collect();
    if alone.iter().all(|a| *a) {
        return Err(KernelError::Invalid("none of the surfaces meets another: bring them nearer".into()));
    }
    for (k, _) in alone.iter().enumerate().filter(|(_, a)| **a) {
        notes.push(format!("`{}` meets none of the other surfaces and is left as it is", name(k)));
    }
    let mut short = Vec::new();
    // One on a single surface cuts with all of it, so a side of it that ends short leaves no cut out.
    let folded = |of: usize| extend && one_surface.get(of) == Some(&false) && alone.get(of) == Some(&false);
    for (of, sheet) in listed.iter().enumerate().filter(|(of, _)| folded(*of)) {
        for (toward, other) in listed.iter().enumerate() {
            let noted = apart.contains(&[of, toward]) || apart.contains(&[toward, of]);
            if toward == of || noted || alone.get(toward) != Some(&false) {
                continue;
            }
            let ends = told(ends_turned_away(sheet.body, other.body, one_surface.get(toward) == Some(&true)))?;
            short.extend(ends.into_iter().map(|side| EndShort { of, toward, side }));
        }
    }
    Ok(SheetsMeeting { grown, cut_by, one_surface, ends_at, alone, notes, open, short })
}

/// What was `asked` only to tell the user more, or nothing where the question failed: that is no
/// reason to refuse the trim. A stop is passed on.
fn told<T: Default>(asked: Result<T>) -> Result<T> {
    match asked {
        Err(e) if !work_stopped(&e) => Ok(T::default()),
        asked => asked,
    }
}

/// Where `own`, what a trim left of `drawn` after it was extended, runs off those of `others` it was trimmed
/// by (`by`, by their places, the first to name first): the parts of its free edges that the extension
/// brought to one of them and that lie on none of the others, but for those with a place of `told` on
/// them. Asked only to tell the user.
///
/// Two things are taken for one within the bodies' own tolerance and 4e-6 of the size of `own`, not of the
/// others: a small sheet on a large one is asked as closely as on a small one.
///
/// # Errors
/// A sheet that is a mesh or has no faces, a point the kernel can't measure; a stop.
pub fn sheet_runs_off(own: &Body, drawn: &Body, others: &[&Body], by: &[usize], told: &[Vec3]) -> Result<Vec<RunsOff>> {
    let near = others.iter().copied().chain([own, drawn]).map(Body::tolerance).fold(1e-9_f64.max(4e-6 * own.size()), f64::max);
    let sheets = others.iter().map(|b| crate::native::smlib_body(b)).collect::<Result<Vec<_>>>()?;
    let told: Vec<[f64; 3]> = told.iter().map(|p| [p.x, p.y, p.z]).collect();
    let (own, drawn) = (crate::native::smlib_body(own)?, crate::native::smlib_body(drawn)?);
    let sheets: Vec<&solidcraft_smlib::Brep> = sheets.iter().collect();
    let found = solidcraft_smlib::trim::sheet_overhangs(&own, &drawn, &sheets, by, &told, near);
    let found = found.map_err(|e| crate::smlib_error("trim: where a surface runs off the others", e))?;
    Ok(found.into_iter().map(|o| RunsOff { on: o.on, at: o.at.map(Vec3::from), long: o.long }).collect())
}

/// Without Extend, refuses two of `listed` that stop short of each other where `met` leaves them apart
/// and Extend would bring them together, also only one of them to the other: so does a trim of the two
/// alone. Two that never come to each other, like sheets on opposite sides of a base, are no such two.
/// Nor are two of which each runs through the surface of the other, beside it, which cut each other
/// so in a trim of two: a note names them.
///
/// # Errors
/// [`KernelError::Invalid`] with the first such two by name; a stop. A question that fails refuses nothing.
fn refuse_short(listed: &[ListedSheet<'_>], one_surface: &[bool], met: &Meeting) -> Result<()> {
    let (n, bodies): (usize, Vec<&Body>) = (listed.len(), listed.iter().map(|s| s.body).collect());
    let brought = cuts(&told(decided(listed, &bodies, one_surface, true, &every_two(n)))?);
    let apart = met.notes.iter().filter(|m| m.kind == Kind::Apart).map(|m| m.sheets);
    let made = cuts(met);
    let mut pairs: Vec<[usize; 2]> =
        apart.chain(brought.into_iter().filter(|[i, j]| !made.contains(&[*i, *j]) && !made.contains(&[*j, *i]))).collect();
    let name = |k: usize| listed.get(k).map_or("", |s| s.name);
    for p in &mut pairs {
        p.sort_by_key(|k| name(*k));
    }
    pairs.sort_by_key(|p| p.map(name));
    pairs.dedup();
    for [i, j] in pairs {
        if met.touching.contains(&[i.min(j), i.max(j)]) {
            continue;
        }
        for (which, x, y) in [("first", i, j), ("second", j, i)] {
            let (Some(sheet), Some(other)) = (bodies.get(x), bodies.get(y)) else { continue };
            if told(stops_short(sheet, other, one_surface.get(y) == Some(&true), false))? {
                return Err(match short_of(which) {
                    KernelError::Invalid(why) => KernelError::Invalid(format!("`{}` and `{}`: {why}", name(i), name(j))),
                    e => e,
                });
            }
        }
    }
    Ok(())
}

/// Every two of `n` sheets, each way round.
fn every_two(n: usize) -> Vec<[usize; 2]> {
    (0..n).flat_map(|i| (0..n).filter(move |j| *j != i).map(move |j| [i, j])).collect()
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
    let mut among = every_two(listed.len());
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

/// A note in words.
fn words<'a>(note: &Note, name: impl Fn(usize) -> &'a str, extend: bool) -> String {
    let [a, b] = note.sheets.map(name);
    let at = point_words(Vec3::from(note.at));
    match note.kind {
        Kind::Open => format!("`{a}` is trimmed at {at} where `{b}` does not reach it: its edge there is left open"),
        Kind::Apart if extend => {
            format!("`{a}` and `{b}` would meet at {at} but are left apart: if they should meet, extend them first with Surface Extend")
        }
        Kind::Apart => format!("`{a}` and `{b}` stop beside each other and are not trimmed by each other: turn on Extend to close the gap"),
        Kind::Ends => format!("`{a}` can't be extended far enough at {at}: its surface turns away before that, and its edge there is left open"),
    }
}

#[cfg(test)]
mod tests {
    use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2};
    use solidcraft_geom::{PlaneGeom, Vec3Geom};

    use super::*;

    /// A rectangle on `plane` between two corners.
    fn rect(plane: &Plane, [u0, v0]: [f64; 2], [u1, v1]: [f64; 2]) -> Body {
        let outer = Loop2::polygon(&[Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)]);
        crate::patch_region(plane, &Region2 { outer, holes: vec![] }).unwrap()
    }

    /// An end that turns away before it gets to the sheet it heads toward is told, one that gets there
    /// isn't: in x and z, a sheet from (−7, 1) to (0, 8) and on along the arc about (3, 5) of radius
    /// 3√2 to (6, 2). The circle's lowest place is z = 5 − 3√2 = 0.757, so over a floor at z = 0 the
    /// arc's end is told, by its middle, and over one at z = 0.8 it isn't. The line's end reaches
    /// both. A sheet of flat faces alone is told of nowhere.
    #[test]
    fn an_end_that_turns_away_before_the_sheet_it_heads_toward_is_told() {
        let across = Plane::new(Vec3::new(0.0, 8.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)).unwrap();
        let line = |a: [f64; 2], b: [f64; 2]| Seg2::Line { a: Vec2::new(a[0], a[1]), b: Vec2::new(b[0], b[1]) };
        let turn = std::f64::consts::PI;
        let arc = Seg2::Arc { center: Vec2::new(3.0, 5.0), radius: 3.0 * 2f64.sqrt(), start: 0.75 * turn, sweep: -turn };
        let hook = crate::extrude_sheet(&across, &[vec![line([-7.0, 1.0], [0.0, 8.0]), arc]], 0.0, 6.0).unwrap();
        let bent = crate::extrude_sheet(&across, &[vec![line([-7.0, 1.0], [0.0, 8.0]), line([0.0, 8.0], [6.0, 2.0])]], 0.0, 6.0).unwrap();
        let floor = |z: f64| {
            rect(&Plane::new(Vec3::new(0.0, 0.0, z), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)).unwrap(), [-20.0, 2.0], [20.0, 8.0])
        };
        let told = ends_turned_away(&hook, &floor(0.0), true).unwrap();
        let [end] = told.as_slice() else { panic!("{told:?}") };
        assert!(end.at.is_some_and(|p| (p - Vec3::new(6.0, 5.0, 2.0)).len() < 1e-9), "{end:?}");
        assert!(end.left_short.as_ref().is_some_and(|why| why.starts_with("it can't be continued to the other: ")), "{end:?}");
        for (sheet, z) in [(&hook, 0.8), (&bent, 0.0)] {
            let told = ends_turned_away(sheet, &floor(z), true).unwrap();
            assert!(told.is_empty(), "z = {z}: {told:?}");
        }
    }

    /// A question asked only to tell more that fails, or that the kernel fails inside, tells nothing and
    /// refuses nothing. A stop is one still, and an answer is passed on.
    #[test]
    fn a_failed_question_for_a_warning_refuses_nothing() {
        let failed = [KernelError::Invalid("an end".into()), KernelError::Failed("an end".into()), KernelError::Internal("an end".into())];
        for e in failed {
            assert!(told::<Vec<usize>>(Err(e)).unwrap().is_empty());
        }
        let e = told::<Vec<usize>>(Err(KernelError::Stopped("cancelled".into()))).unwrap_err();
        assert!(matches!(e, KernelError::Stopped(_)), "{e}");
        assert_eq!(told(Ok(vec![3])).unwrap(), [3]);
    }

    /// A wall 40 wide brought down 3 to a base 25 wide runs 15 past it. Stopped at its first check for a stop,
    /// half way and at its last, the question ends as a stop.
    #[test]
    fn a_wall_past_the_side_of_a_base_is_found_and_a_stop_is_one() {
        let upright = Plane::new(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)).unwrap();
        let base = rect(&Plane::XY, [0.0, -5.0], [25.0, 5.0]);
        let (own, drawn) = (rect(&upright, [0.0, 0.0], [40.0, 20.0]), rect(&upright, [0.0, 3.0], [40.0, 20.0]));
        let asked = |limit: u64| {
            let counted = || (sheet_runs_off(&own, &drawn, &[&base], &[0], &[]), solidcraft_smlib::stop::token().and_then(|t| t.polls()).unwrap());
            solidcraft_smlib::stop::within_polls(limit, counted).0
        };
        let (before, _) = asked(u64::MAX);
        let (whole, checks) = asked(u64::MAX);
        for got in [before, whole] {
            let got = got.unwrap();
            let [RunsOff { on: 0, at: Some(at), long }] = got.as_slice() else { panic!("{got:?}") };
            assert!((*at - Vec3::new(25.0, 0.0, 0.0)).len() < 1e-6 && (long - 15.0).abs() < 1e-6, "{got:?}");
        }
        // Over a base ten metres long, of which the wall is 0.05 past the side.
        let large = rect(&Plane::XY, [-10_000.0, -5000.0], [39.95, 5000.0]);
        let got = sheet_runs_off(&own, &drawn, &[&large], &[0], &[]).unwrap();
        let [RunsOff { on: 0, at: Some(at), long }] = got.as_slice() else { panic!("{got:?}") };
        assert!((*at - Vec3::new(39.95, 0.0, 0.0)).len() < 1e-6 && (long - 0.05).abs() < 1e-6, "{got:?}");
        assert!(checks > 2, "{checks}");
        for limit in [1, checks / 2, checks] {
            let e = asked(limit).0.err().unwrap_or_else(|| panic!("{limit} of {checks}: an answer"));
            assert!(matches!(e, KernelError::Stopped(_)), "{limit} of {checks}: {e}");
        }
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
