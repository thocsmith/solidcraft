//! What a mutual trim of two leaves open without knowing. The trim asks of each sheet as a whole
//! whether it is short of the other, so there are two holes it does not see:
//!
//! - A sheet of several surfaces that the other cuts on one of them may stop short of it on another
//!   ([`pair_left_open`]). Which sides are to be continued, and how far, is then the decision for a list
//!   of sheets ([`crate::sheets_meeting`]), asked for the two.
//! - A sheet continued to the other's surface may end where the other has nothing, in a notch of its
//!   side ([`notch_sides_left`]). The notch is closed up to it ([`notch_filled`]). A list can't decide
//!   that: the middle of a notch is as far beyond one side of it as beyond the other.
//!
//! Only a hole is told: a sheet that comes to the other on each of its surfaces, and is met where it
//! was continued, is as its sketch has it, notches and windows with it.

use solidcore_record::Vec3;
use solidcraft_kernel_api::op_values::SideLeft;

use crate::body::Body;
use crate::distance::{Members, faces_closest, point_closest};
use crate::sheet_list::{ListedSheet, SheetsMeeting, all_faces, on_surface_of, sheets_meeting};
use crate::splitface::{SplitTool, ToolSide};
use crate::surface_extend::{extend_each, failed, nearest_boundary_edge};
use crate::surface_extend_beside::{points, touching};
use crate::surface_trim::{MetCut, distance_to, on_one_surface, trim_by_met_sheet};
use crate::surface_untrim::face_points;
use crate::{KernelError, Result, TrimKeep};

/// The widest gap beside a side, in its length, that is taken for one to close: the share at which
/// solidcore's `query::open_slots` calls a gap narrow (the tangent of 22.5 degrees).
const NARROW: f64 = std::f64::consts::SQRT_2 - 1.0;
/// Points read along a side to find what is free of it.
const SIDE_POINTS: usize = 11;
/// Points read along the end of a continued sheet to tell whether the other sheet is there.
const END_POINTS: usize = 5;
/// How much nearer one end of a side may be to the sheet it faces than the other end: less is a side that
/// runs up to that sheet.
const FACING: f64 = 0.5;
/// Where on the way from a side to the sheet it faces to look for more of its own sheet: next to the side,
/// where one that runs along the way still has it, and half way.
const BETWEEN: [f64; 2] = [0.05, 0.5];
/// How much farther than to the sheet that ends in it the side of a notch is continued, the rest to be
/// cut away: of the way there, of the sheet's size, and at most of the way there.
const ROOM: [f64; 3] = [0.05, 0.01, 0.25];
/// The accuracy a side's length is read to.
const LENGTH_ACCURACY: f64 = 1e-6;

/// How the two sheets `listed` meet as a list, with the sides of them that `kept`, what a mutual trim
/// with extension kept of each, leaves short of each other ([`sides_left_short`]). `None` where there
/// is no such side; nothing is asked of two sheets of one surface each.
///
/// # Errors
/// Those of [`sheets_meeting`]; a piece that can't be measured; a stop.
pub fn pair_left_open(listed: &[ListedSheet<'_>], kept: &[&Body]) -> Result<Option<(SheetsMeeting, Vec<SideLeft>)>> {
    if listed.iter().all(|s| on_one_surface(s.body)) {
        return Ok(None);
    }
    let met = sheets_meeting(listed, true)?;
    let left = sides_left_short(listed, &met, kept)?;
    Ok((!left.is_empty()).then_some((met, left)))
}

/// The sides of the sheets `listed` that are to be continued to another (`met`), and are still free in
/// what is `kept` of them, short of it. Of these only those on a surface of the sheet that comes nowhere
/// to what is kept of the other, where the gap is narrow against the side ([`NARROW`]): they leave a hole.
///
/// # Errors
/// A piece that can't be measured; a stop.
pub fn sides_left_short(listed: &[ListedSheet<'_>], met: &SheetsMeeting, kept: &[&Body]) -> Result<Vec<SideLeft>> {
    let cuts = |k: usize, l: usize| met.cut_by.get(k).is_some_and(|by| by.contains(&l));
    let mut left = Vec::new();
    for (k, sheet) in listed.iter().enumerate() {
        let (Some(piece), Some(sides)) = (kept.get(k), met.sides.get(k)) else { continue };
        for at in sides {
            let Some((edge, _)) = nearest_boundary_edge(sheet.body, *at)? else { continue };
            let free = still_free(sheet.body, edge, piece)?;
            let Some(at) = free.get(free.len() / 2).copied() else { continue };
            let mut nearest: Option<(usize, f64)> = None;
            for (l, other) in listed.iter().enumerate().filter(|(l, _)| *l != k && (cuts(k, *l) || cuts(*l, k))) {
                let long = met.grown.get(l).and_then(Option::as_ref).unwrap_or(other.body);
                let gap = distance_to(at, long, Members::Faces(&all_faces(long)))?;
                if nearest.is_none_or(|(_, least)| gap < least) {
                    nearest = Some((l, gap));
                }
            }
            let Some((other, gap)) = nearest else { continue };
            let Some(theirs) = kept.get(other) else { continue };
            if gap > touching(sheet.body, theirs)
                && gap <= NARROW * edge_length(sheet.body, edge)?
                && !surface_comes_to(sheet.body, edge, piece, theirs)?
            {
                left.push(SideLeft { sheet: k, other, at, gap });
            }
        }
    }
    Ok(left)
}

/// The sides of the notches in the sheets `listed` that another was continued into, to end there on
/// nothing ([`ends_on_nothing`]), by what a mutual trim `kept` of each. Such a side is free, and faces that
/// end all along ([`gap_to_end`]).
///
/// # Errors
/// A piece that can't be measured; a stop.
pub fn notch_sides_left(listed: &[ListedSheet<'_>], kept: &[&Body]) -> Result<Vec<SideLeft>> {
    let mut left = Vec::new();
    for (l, end) in kept.iter().enumerate() {
        if !ends_on_nothing(listed, kept, l)? {
            continue;
        }
        for (k, (sheet, piece)) in listed.iter().zip(kept).enumerate().filter(|(k, _)| *k != l) {
            let sides = sides_facing(sheet.body, piece, end)?;
            left.extend(sides.into_iter().map(|(at, gap)| SideLeft { sheet: k, other: l, at, gap }));
        }
    }
    Ok(left)
}

/// `sheet` with the sides of its notch that `end` ends in ([`notch_sides_left`]) continued to it, `None`
/// where what `keep` keeps has no such side; and what is kept of that, cut by `end`, which must lie on
/// one surface. The first's history is over `[sheet]`, the second's over the first, or the sheet.
///
/// # Errors
/// [`KernelError::Invalid`] where a side can't be continued that far, or `end` doesn't cut the sheet;
/// those of [`trim_by_met_sheet`]; a stop.
pub fn notch_filled(sheet: &Body, end: &Body, keep: TrimKeep) -> Result<(Option<Body>, Body)> {
    let cut = |x: &Body| match trim_by_met_sheet(x, x, end, keep)? {
        MetCut::Cut(cut) => Ok(cut),
        _ => Err(KernelError::Invalid("the notch can't be closed: the sheet that ends in it doesn't cut the other through".into())),
    };
    if !on_one_surface(end) {
        return Err(KernelError::Invalid("the notch can't be closed up to a sheet of several surfaces".into()));
    }
    let piece = cut(sheet)?;
    let sides: Vec<(Vec3, f64)> = sides_facing(sheet, &piece, end)?
        .into_iter()
        .map(|(at, gap)| (at, gap + (ROOM[0] * gap + ROOM[1] * sheet.size()).min(ROOM[2] * gap)))
        .collect();
    if sides.is_empty() {
        return Ok((None, piece));
    }
    let long = extend_each(sheet, &sides)?;
    let filled = cut(&long)?;
    Ok((Some(long), filled))
}

/// The boundary edges of `sheet` that are free in `piece`, what is kept of it, and face `end` all along
/// ([`gap_to_end`]): a point on each, and how far `end` is from it.
fn sides_facing(sheet: &Body, piece: &Body, end: &Body) -> Result<Vec<(Vec3, f64)>> {
    let mut sides = Vec::new();
    for (edge, _) in sheet.record().edges.iter().enumerate().filter(|(_, e)| e.uses.len() == 1) {
        let free = still_free(sheet, edge, piece)?;
        if let Some(at) = free.get(free.len() / 2)
            && let Some(gap) = gap_to_end(&free, piece, end)?
        {
            sides.push((*at, gap));
        }
    }
    Ok(sides)
}

/// How far the points `free` of a side of `piece` are from `end` at most, where the side faces it all
/// along: each is as near to `end` as to all of its surface, on one side of it, none much nearer than
/// another ([`FACING`]), and there is nothing of `piece` between. A sheet narrower than the notch it ends
/// in was drawn apart from it: its end faces only some of the side.
fn gap_to_end(free: &[Vec3], piece: &Body, end: &Body) -> Result<Option<f64>> {
    let near = touching(piece, end);
    let surface = ToolSide::of(&SplitTool::Face { body: end, face: 0 }, piece)?;
    let (mine, theirs) = (all_faces(piece), all_faces(end));
    let (mut least, mut most) = (f64::INFINITY, 0.0_f64);
    let mut before = 0.0_f64;
    for p in free {
        let off = surface.at(*p);
        // One whose side can't be told (not a number) faces nothing.
        if !off.is_finite() || off.abs() <= near || off * before < 0.0 {
            return Ok(None);
        }
        before = off;
        let Some(to) = point_closest(*p, end, Members::Faces(&theirs))? else { return Ok(None) };
        if to.distance > off.abs() + near {
            return Ok(None);
        }
        for t in BETWEEN {
            let way = Vec3::new(p.x + t * (to.to.x - p.x), p.y + t * (to.to.y - p.y), p.z + t * (to.to.z - p.z));
            if distance_to(way, piece, Members::Faces(&mine))? <= near {
                return Ok(None);
            }
        }
        (least, most) = (least.min(to.distance), most.max(to.distance));
    }
    Ok((least >= FACING * most && least.is_finite()).then_some(most))
}

/// Of the points along the boundary edge `edge` of `sheet`, those on the boundary of `piece` (what is
/// kept of it) still: none where the side is continued or cut off.
fn still_free(sheet: &Body, edge: usize, piece: &Body) -> Result<Vec<Vec3>> {
    let near = touching(sheet, piece);
    let mut free = Vec::new();
    for p in points(sheet, edge, SIDE_POINTS)? {
        if nearest_boundary_edge(piece, p)?.is_some_and(|(_, d)| d <= near) {
            free.push(p);
        }
    }
    Ok(free)
}

/// Whether `kept[k]`, what is kept of the sheet `listed[k]`, was continued, and no edge it was continued
/// to lies on what is kept of any other: it ends where nothing is. A corner that touches is no end
/// that meets.
fn ends_on_nothing(listed: &[ListedSheet<'_>], kept: &[&Body], k: usize) -> Result<bool> {
    let (Some(sheet), Some(piece)) = (listed.get(k), kept.get(k)) else { return Ok(false) };
    let own = all_faces(sheet.body);
    let near = touching(sheet.body, piece);
    let off = |p: Vec3| Ok::<_, KernelError>(distance_to(p, sheet.body, Members::Faces(&own))? > near);
    let r = piece.record();
    let mut ends = false;
    for (i, e) in r.edges.iter().enumerate().filter(|(_, e)| e.uses.len() == 1) {
        let vertices = e.vertices.map(|v| r.vertices.get(v as usize).map(|v| Vec3::from(v.point)));
        let [Some(a), Some(b)] = vertices else { continue };
        // A side made longer has an end on the sheet as it was.
        if !off(a)? || !off(b)? {
            continue;
        }
        ends = true;
        for p in points(piece, i, END_POINTS)? {
            for (_, other) in kept.iter().enumerate().filter(|(l, _)| *l != k) {
                if distance_to(p, other, Members::Faces(&all_faces(other)))? <= touching(piece, other) {
                    return Ok(false);
                }
            }
        }
    }
    Ok(ends)
}

/// Whether what `piece` (kept of `sheet`) has on the surface that `edge` of `sheet` bounds comes to
/// `other`. Taken to, where none of `piece` is found on it.
fn surface_comes_to(sheet: &Body, edge: usize, piece: &Body, other: &Body) -> Result<bool> {
    let bounds = sheet.record().edges.get(edge).and_then(|e| e.uses.first()).map(|u| u.face as usize);
    let Some(face) = bounds else { return Ok(true) };
    let inside = face_points(piece)?;
    let mine = on_surface_of(sheet, face, piece, &inside)?;
    if mine.is_empty() {
        return Ok(true);
    }
    let apart = faces_closest(piece, &mine, other, &all_faces(other))?;
    Ok(apart.is_none_or(|d| d.distance <= touching(piece, other)))
}

fn edge_length(b: &Body, edge: usize) -> Result<f64> {
    let form = b.ops_body().ok_or_else(|| failed("trim", "the sheet has no solidcore form"))?;
    let (ops, order) = &*form;
    ops.edge_length(order, edge, LENGTH_ACCURACY).map_err(|err| failed("trim", err.to_string()))
}

#[cfg(test)]
mod tests {
    use solidcore_record::{Loop2, Plane, Region2, Vec2};
    use solidcraft_geom::PlaneGeom;

    use super::*;
    use crate::{ShortSides, measure, mutual_trim_noted, stitch, without_added_pieces};

    const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    /// The flat sheet on `plane` with these corners, in order.
    fn flat(plane: &Plane, corners: &[[f64; 2]]) -> Body {
        let outer = Loop2::polygon(&corners.iter().map(|[u, v]| Vec2::new(*u, *v)).collect::<Vec<_>>());
        crate::patch_region(plane, &Region2 { outer, holes: vec![] }).unwrap()
    }

    fn rect(plane: &Plane, [u0, v0]: [f64; 2], [u1, v1]: [f64; 2]) -> Body {
        flat(plane, &[[u0, v0], [u1, v0], [u1, v1], [u0, v1]])
    }

    /// x = `x`, with y across and z up; y = `y`, with x across and z up.
    fn across_x(x: f64) -> Plane {
        Plane::new(Vec3::new(x, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), UP).unwrap()
    }
    fn across_y(y: f64) -> Plane {
        Plane::new(Vec3::new(0.0, y, 0.0), Vec3::new(1.0, 0.0, 0.0), UP).unwrap()
    }

    fn area(b: &Body) -> f64 {
        measure(b).unwrap().area
    }

    /// What the trim of two keeps, how the two meet where a joined sheet stops short, and the sides of a
    /// notch one of them ends in.
    fn left(a: (&Body, &[Vec3]), b: (&Body, &[Vec3])) -> (Vec<Body>, Option<(SheetsMeeting, Vec<SideLeft>)>, Vec<SideLeft>) {
        let (ta, tb, ..) = mutual_trim_noted(a.0, b.0, TrimKeep::Regions(a.1), TrimKeep::Regions(b.1), true, ShortSides::Every, false).unwrap();
        let listed = [ListedSheet { name: "A", body: a.0, keep: a.1 }, ListedSheet { name: "B", body: b.0, keep: b.1 }];
        let found = pair_left_open(&listed, &[&ta, &tb]).unwrap();
        let notch = notch_sides_left(&listed, &[&ta, &tb]).unwrap();
        (vec![ta, tb], found, notch)
    }

    /// A floor 40 by 30 sewn to a wall y = 0, x 0..25, z 0..20, trimmed with a sheet x = 32, y 5..30,
    /// that stands on the floor or 4 over it: the wall's side at x = 25 stays 32 - 25 = 7 short of it, on
    /// a side of 20. Cut as a list of two, the wall gains the strip 25..32 and no more: the strip past
    /// the cut, which the sheet was continued by for room, goes though the floor there stays. So the first
    /// keeps 1200 + 32 * 20 and the second 30 * 20.
    #[test]
    fn a_wall_sewn_to_a_floor_is_continued_to_what_stands_on_the_floor() {
        let floor = rect(&Plane::XY, [0.0, 0.0], [40.0, 30.0]);
        let joined = stitch(&[&floor, &rect(&across_y(0.0), [0.0, 0.0], [25.0, 20.0])], 0.0).unwrap();
        let keep = [Vec3::new(5.0, 15.0, 0.0), Vec3::new(38.0, 15.0, 0.0), Vec3::new(5.0, 0.0, 10.0)];
        let keep_b = [Vec3::new(32.0, 25.0, 15.0)];
        for low in [0.0, 4.0] {
            let b_drawn = rect(&across_x(32.0), [5.0, low], [30.0, 20.0]);
            let (_, found, notch) = left((&joined, &keep), (&b_drawn, &keep_b));
            assert!(notch.is_empty(), "{notch:?}");
            let (met, sides) = found.unwrap();
            let [side] = sides.as_slice() else { panic!("{sides:?}") };
            assert_eq!((side.sheet, side.other), (0, 1));
            assert!((side.gap - 7.0).abs() < 1e-6 && (side.at.x - 25.0).abs() < 1e-6 && side.at.y.abs() < 1e-6, "{side:?}");
            assert!(met.notes.is_empty(), "{:?}", met.notes);
            let [ga, gb] = [met.grown[0].as_ref().unwrap(), met.grown[1].as_ref().unwrap()];
            let MetCut::Cut(right) = trim_by_met_sheet(ga, ga, gb, TrimKeep::Regions(&keep)).unwrap() else { panic!("not cut") };
            let right = without_added_pieces(&right, &joined).unwrap().unwrap();
            assert!((area(&right) - 1840.0).abs() < 1e-6, "{}", area(&right));
            let MetCut::Cut(b) = trim_by_met_sheet(gb, gb, ga, TrimKeep::Regions(&keep_b)).unwrap() else { panic!("not cut") };
            assert!((area(&b) - 600.0).abs() < 1e-6, "{}", area(&b));
            let listed = [ListedSheet { name: "A", body: &joined, keep: &keep }, ListedSheet { name: "B", body: &b_drawn, keep: &keep_b }];
            assert!(sides_left_short(&listed, &met, &[&right, &b]).unwrap().is_empty());
        }
    }

    /// A sheet y = 30, x 0..25, z 7..18, continued to x = 30, where the other sheet, y 0..60 and z 7..24, has a
    /// notch y 25..35, z 7..18 in its lower side: it ends there on nothing, 30 - 25 and 35 - 30 = 5 from the
    /// notch's sides. Each half of the other, closed up to it, is 30 by 17; so it is with the notch from 24
    /// to 37, not the same on both sides. With the notch y 25..35, z 7..14 the end meets the other over
    /// 14..18: a passage, left alone. So is the notch under a sheet over z 9..16 only, narrower than it.
    #[test]
    fn a_notch_a_sheet_ends_in_is_closed_and_a_passage_is_not() {
        let notched = |[from, to]: [f64; 2], top: f64| {
            flat(&across_x(30.0), &[[0.0, 7.0], [from, 7.0], [from, top], [to, top], [to, 7.0], [60.0, 7.0], [60.0, 24.0], [0.0, 24.0]])
        };
        let keep = [Vec3::new(5.0, 30.0, 12.0)];
        let keep_other = [Vec3::new(30.0, 5.0, 12.0), Vec3::new(30.0, 55.0, 12.0)];
        let sheet = |low: f64, high: f64| rect(&across_y(30.0), [0.0, low], [25.0, high]);
        for [from, to] in [[25.0, 35.0], [24.0, 37.0]] {
            let plate = notched([from, to], 18.0);
            let (kept, _, notch) = left((&sheet(7.0, 18.0), &keep), (&plate, &keep_other));
            let mut gaps: Vec<f64> = notch.iter().map(|s| s.gap).collect();
            gaps.sort_by(f64::total_cmp);
            assert!(notch.iter().all(|s| (s.sheet, s.other) == (1, 0)), "{notch:?}");
            assert!(gaps.len() == 2 && (gaps[0] - (30.0 - from)).abs() < 1e-6 && (gaps[1] - (to - 30.0)).abs() < 1e-6, "{notch:?}");
            for p in keep_other {
                let (long, half) = notch_filled(&plate, &kept[0], TrimKeep::Side(p)).unwrap();
                assert!(long.is_some() && (area(&half) - 510.0).abs() < 1e-6, "{from} {to}: {}", area(&half));
            }
        }
        for (low, high, top) in [(7.0, 18.0, 14.0), (9.0, 16.0, 18.0)] {
            let (_, _, notch) = left((&sheet(low, high), &keep), (&notched([25.0, 35.0], top), &keep_other));
            assert!(notch.is_empty(), "{low} {high} {top}: {notch:?}");
        }
    }

    /// Two sheets of one surface each that meet once continued: nothing is asked and nothing told.
    #[test]
    fn a_pair_that_closes_is_not_told() {
        let floor = rect(&Plane::XY, [0.0, 0.0], [40.0, 30.0]);
        let wall = rect(&across_x(20.0), [0.0, 5.0], [30.0, 20.0]);
        let (kept, found, notch) = left((&floor, &[Vec3::new(5.0, 15.0, 0.0)]), (&wall, &[Vec3::new(20.0, 15.0, 15.0)]));
        assert!(found.is_none() && notch.is_empty(), "{notch:?}");
        assert!((area(&kept[0]) - 600.0).abs() < 1e-6 && (area(&kept[1]) - 600.0).abs() < 1e-6);
    }
}
