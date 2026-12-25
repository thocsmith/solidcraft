//! Evaluation of the control-net features: Rebuild Surface (`FeatureKind::SurfaceRebuild`,
//! `kernel::nets::edit_nets`), whose body keeps its name, its faces, edges and their names (only
//! the surfaces of the picked faces, and the trims of the faces beside them, are made again); and
//! Surface from Net (`FeatureKind::SurfaceFromNet`, `kernel::nets::sheet_from_net`), a new sheet
//! of one face on a given net.

use super::*;
use crate::{NetContinuity, NetCounts, NetData, NetKnots, NetMadeOn};
use kernel::nets::{Continuity, EditLimits, FaceEdit, FaceNet, NetEdit, NetEditRefused, NetInput, NetSheetRefused};

/// The largest tolerance a rebuild takes, in mm: a refit that may move a face farther is not a
/// rebuild of it.
pub(crate) const MAX_REBUILD_TOLERANCE_MM: f64 = 100.0;

/// The highest degree a rebuild asks for along u or v.
pub(crate) const MAX_REBUILD_DEGREE: u32 = 16;

/// The most control points along u or v a rebuild asks for (spans plus degree).
pub(crate) const MAX_REBUILD_POINTS: u32 = 4096;

/// Why `degree` and `spans` cannot make a net, or `None` when they can: each degree 1 to
/// [`MAX_REBUILD_DEGREE`], each span count at least 1, and spans plus degree at most
/// [`MAX_REBUILD_POINTS`] each way.
pub(crate) fn net_counts_problem(degree: NetCounts, spans: NetCounts) -> Option<&'static str> {
    let ok_degree = |d: u32| (1..=MAX_REBUILD_DEGREE).contains(&d);
    if !ok_degree(degree.u) || !ok_degree(degree.v) {
        return Some("each degree must be 1 to 16");
    }
    if spans.u < 1 || spans.v < 1 {
        return Some("each span count must be at least 1");
    }
    let fits = |s: u32, d: u32| s.checked_add(d).is_some_and(|n| n <= MAX_REBUILD_POINTS);
    if !fits(spans.u, degree.u) || !fits(spans.v, degree.v) {
        return Some("spans plus degree must be at most 4096 each way");
    }
    None
}

/// The kernel's continuity for the design's.
pub(crate) fn kernel_continuity(c: NetContinuity) -> Continuity {
    match c {
        NetContinuity::Keep => Continuity::Keep,
        NetContinuity::G0 => Continuity::G0,
    }
}

/// The edits a rebuild asks of the kernel: one per face, each to `degree` and `spans`.
pub(crate) fn rebuild_edits(faces: &[usize], degree: NetCounts, spans: NetCounts) -> Vec<FaceEdit> {
    faces
        .iter()
        .map(|&face| FaceEdit {
            face,
            edit: NetEdit::Rebuild { degree: [degree.u as usize, degree.v as usize], spans: [spans.u as usize, spans.v as usize] },
        })
        .collect()
}

/// The kernel's refusal of a rebuild as the design's error: work that was stopped (cancelled, out
/// of fuel) is the kernel's stopped work, [`DocError::Kernel`], passed on as other features pass
/// it on, never as an answer; a refusal is [`DocError::Invalid`], with its code.
pub(crate) fn refused(why: NetEditRefused) -> DocError {
    match why {
        NetEditRefused::Stopped(words) => DocError::Kernel(kernel::KernelError::Stopped(format!("Rebuild Surface: {words}"))),
        why => DocError::Invalid(format!("Rebuild Surface: {why} ({})", why.code())),
    }
}

/// `SurfaceRebuild`: the faces of `body` at the feature's picks rebuilt in place.
pub(super) fn eval(vals: &BTreeMap<String, Value>, f: &Feature, st: &mut ModelState, warning: &mut Option<String>) -> Result<()> {
    let FeatureKind::SurfaceRebuild { body, faces, degree, spans, tolerance, continuity } = &f.kind else {
        return Err(DocError::Invalid("Rebuild Surface: not a rebuild".into()));
    };
    let tol = val(vals, tolerance, Kind::Length)?;
    if !(tol.is_finite() && tol > 0.0 && tol <= MAX_REBUILD_TOLERANCE_MM) {
        return Err(DocError::Invalid(format!("Rebuild Surface: the tolerance must be greater than 0 and at most 100 mm, not {tol}")));
    }
    if let Some(why) = net_counts_problem(*degree, *spans) {
        return Err(DocError::Invalid(format!("Rebuild Surface: {why}")));
    }
    let i = st.bodies.iter().position(|b| &b.name == body).ok_or_else(|| DocError::Unknown(format!("body `{body}`")))?;
    let Some(mb) = st.bodies.get(i).cloned() else { return Err(DocError::Invalid("body".into())) };
    // The faces at the picks (each moved onto its named face before the feature is evaluated),
    // each once, in the order they were picked: a pick names one face exactly, never by the
    // display mesh's order.
    let mut picked: Vec<usize> = Vec::new();
    for p in faces {
        let fi = crate::appearance::one_face_at(&mb, p.0)
            .map_err(|held| DocError::Invalid(format!("Rebuild Surface: {}", crate::appearance::one_face_problem(body, p.0, &held))))?;
        if !picked.contains(&fi) {
            picked.push(fi);
        }
    }
    if picked.is_empty() {
        return Err(DocError::Invalid("Rebuild Surface: pick the faces to rebuild".into()));
    }
    let edits = rebuild_edits(&picked, *degree, *spans);
    let limits = EditLimits { tolerance: tol, continuity: kernel_continuity(*continuity) };
    let (rebuilt, report) = kernel::nets::edit_nets(&mb.body, &edits, &limits).map_err(refused)?;
    let points = |n: [usize; 2]| n[0].saturating_mul(n[1]);
    let larger = report.faces.iter().filter(|e| points(e.after.count) > points(e.before.count)).count();
    if larger > 0 {
        let note = format!("the rebuilt net is larger than its input on {larger} of {} face(s)", report.faces.len());
        // after any note the picks left (a face found by its geometry), as other features join theirs
        *warning = Some(match warning.take() {
            Some(prior) => format!("{prior}; {note}"),
            None => note,
        });
    }
    // The kernel's history maps every face and edge to the one it was, so the body keeps its
    // names.
    let remade = mb.remade(mb.traced().then(rebuilt));
    if let Some(slot) = st.bodies.get_mut(i) {
        *slot = remade;
    }
    st.net_edits.insert(f.id, report);
    Ok(())
}

impl From<&FaceNet> for NetMadeOn {
    fn from(net: &FaceNet) -> Self {
        let counts = |c: [usize; 2]| NetCounts { u: u32::try_from(c[0]).unwrap_or(u32::MAX), v: u32::try_from(c[1]).unwrap_or(u32::MAX) };
        let [u, v] = net.knots.clone();
        NetMadeOn { degree: counts(net.degree), count: counts(net.count), same_sense: net.same_sense, knots: NetKnots { u, v } }
    }
}

/// How a face's u and v lie now against the net an edit was made on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetRuns {
    /// As they were.
    AsMade,
    /// The two swapped: the u of the net the edit was made on is the face's v now.
    Transposed,
}

/// How `now` runs against `made_on`, or `None` where that can't be told.
///
/// An edit upstream can hand a face on with its u and v swapped (solidcraft#36719: a loft's face
/// after another edit of its net, an Extend or a Trim), so what was read as u then is v now. The
/// nets say it: the degrees, counts and knots of the one are the other's, or the other's swapped.
/// The sense doesn't: a swap turns it, but so does Reverse Normal, which keeps u and v. It only
/// decides where the net can't, one that reads the same both ways (a square net) or one an
/// edit upstream changed: with the sense it had, the face runs as it did; with the other, or with
/// the degrees or counts of the swapped net, it can't be told.
pub(crate) fn net_runs(made_on: &NetMadeOn, now: &NetMadeOn) -> Option<NetRuns> {
    // Knots within rounding of each other, on the larger span.
    let near = |a: &[f64], b: &[f64]| {
        let span = |k: &[f64]| k.first().zip(k.last()).map_or(0.0, |(a, b)| b - a);
        let slack = 1e-9 * span(a).max(span(b));
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= slack)
    };
    let swapped = |c: NetCounts| NetCounts { u: c.v, v: c.u };
    let (then, is) = (&made_on.knots, &now.knots);
    let as_made = now.degree == made_on.degree && now.count == made_on.count && near(&then.u, &is.u) && near(&then.v, &is.v);
    let transposed = now.degree == swapped(made_on.degree) && now.count == swapped(made_on.count) && near(&then.u, &is.v) && near(&then.v, &is.u);
    // The one is the other's swap, and not the same both ways.
    let turned = |then: NetCounts, is: NetCounts| is == swapped(then) && is != then;
    match (as_made, transposed) {
        (true, false) => Some(NetRuns::AsMade),
        (false, true) => Some(NetRuns::Transposed),
        _ if now.same_sense != made_on.same_sense => None,
        _ if turned(made_on.degree, now.degree) || turned(made_on.count, now.count) => None,
        _ => Some(NetRuns::AsMade),
    }
}

/// A saved net as the kernel takes it: the points' coordinates and everything else as saved.
pub(crate) fn net_input(net: &NetData) -> NetInput {
    NetInput {
        degree: [net.degree.u as usize, net.degree.v as usize],
        knots: net.knots.as_ref().map(|k| [k.u.clone(), k.v.clone()]),
        points: net.control_points.iter().map(|row| row.iter().map(|p| [p.x, p.y, p.z]).collect()).collect(),
        weights: net.weights.clone(),
    }
}

/// A refused sheet as the feature's error: the design's invalid input, with the kernel's stable
/// code, or the kernel's stopped work passed on as a stop (as [`refused`] passes on a rebuild's),
/// so a cancelled job is not read as a net the kernel refused.
pub(crate) fn sheet_refused(why: NetSheetRefused) -> DocError {
    match why {
        NetSheetRefused::Stopped(words) => DocError::Kernel(kernel::KernelError::Stopped(format!("Surface from Net: {words}"))),
        why => DocError::Invalid(format!("Surface from Net: {why} ({})", why.code())),
    }
}

/// `SurfaceFromNet`: a new sheet body of one face on the saved net's surface, its face named by
/// its place (`face:0`) so its name holds when the net is edited. A refusal is the feature's
/// error, with the kernel's stable code.
pub(super) fn eval_from_net(f: &Feature, st: &mut ModelState) -> Result<()> {
    let FeatureKind::SurfaceFromNet { net } = &f.kind else {
        return Err(DocError::Invalid("Surface from Net: not a net".into()));
    };
    // A saved net past the kernel's sizes is refused before it is copied for the kernel (a
    // design file is input like any other); the kernel checks the same sizes again.
    let total = net.control_points.iter().fold(0usize, |n, row| n.saturating_add(row.len()));
    let longest = net.control_points.iter().map(Vec::len).max().unwrap_or(0);
    if total > kernel::nets::MAX_NET_POINTS
        || net.control_points.len() > kernel::nets::MAX_NET_LINE_POINTS
        || longest > kernel::nets::MAX_NET_LINE_POINTS
    {
        return Err(DocError::Invalid(format!(
            "Surface from Net: a net of {total} control points, more than {} in all or {} along u or v (too_many_points)",
            kernel::nets::MAX_NET_POINTS,
            kernel::nets::MAX_NET_LINE_POINTS
        )));
    }
    let (body, sheet) = kernel::nets::sheet_from_net(&net_input(net)).map_err(sheet_refused)?;
    let traced = crate::lineage::Traced::made(body, Some(vec![vec!["face:0".to_owned()]]));
    let name = new_name(st, f, 0);
    st.bodies.push(ModelBody::traced_new(name, traced, f.id));
    st.net_sheets.insert(f.id, sheet);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{DocError, FeatureKind};
    use solidcraft_kernel::KernelError;
    use solidcraft_kernel::nets::{NetEditRefused, NetSheetRefused};

    /// Which way a net runs against the one an edit was made on, from the two alone. A loft's
    /// 2 x 4 net (degree 1 x 3) read as 4 x 2 is that net swapped, whatever the sense; read as it
    /// was with the other sense it was only reversed. A knot more each way of it tells the two
    /// apart too. A square net reads the same swapped, so there the sense decides: the same, as it
    /// was; the other, unknown. So for a net an edit upstream changed, which is also unknown where
    /// its degrees or counts are the old ones swapped.
    #[test]
    fn a_net_s_u_and_v_are_told_apart_or_not_at_all() {
        use super::{NetRuns, net_runs};
        use crate::{NetCounts, NetKnots, NetMadeOn};
        // clamped on [0, 1], with `inner` knots
        let knots = |d: u32, inner: &[f64]| -> Vec<f64> {
            let ends = |x: f64| std::iter::repeat_n(x, d as usize + 1);
            ends(0.0).chain(inner.iter().copied()).chain(ends(1.0)).collect()
        };
        let net = |(p, u): (u32, &[f64]), (q, v): (u32, &[f64]), sense: bool| NetMadeOn {
            degree: NetCounts { u: p, v: q },
            count: NetCounts { u: p + 1 + u.len() as u32, v: q + 1 + v.len() as u32 },
            same_sense: Some(sense),
            knots: NetKnots { u: knots(p, u), v: knots(q, v) },
        };
        let none: &[f64] = &[];
        let loft = net((1, none), (3, none), false);
        let square = net((3, none), (3, none), true);
        let uneven = net((3, &[0.5]), (3, &[0.25]), true);
        for (what, then, now, want) in [
            ("the loft as it was", &loft, net((1, none), (3, none), false), Some(NetRuns::AsMade)),
            ("the loft swapped", &loft, net((3, none), (1, none), true), Some(NetRuns::Transposed)),
            ("the loft swapped and reversed", &loft, net((3, none), (1, none), false), Some(NetRuns::Transposed)),
            ("the loft reversed", &loft, net((1, none), (3, none), true), Some(NetRuns::AsMade)),
            ("knots within rounding", &uneven, net((3, &[0.5 + 1e-12]), (3, &[0.25]), true), Some(NetRuns::AsMade)),
            ("told by its knots alone", &uneven, net((3, &[0.25]), (3, &[0.5]), true), Some(NetRuns::Transposed)),
            ("a square net as it was", &square, square.clone(), Some(NetRuns::AsMade)),
            ("a square net turned", &square, net((3, none), (3, none), false), None),
            ("a refined loft", &loft, net((1, none), (3, &[0.5]), false), Some(NetRuns::AsMade)),
            ("a refined loft turned", &loft, net((1, none), (3, &[0.5]), true), None),
            ("a refined loft with its degrees swapped", &loft, net((3, &[0.5]), (1, none), false), None),
            ("a square net refined", &square, net((3, &[0.5]), (3, none), true), Some(NetRuns::AsMade)),
        ] {
            assert_eq!(net_runs(then, &now), want, "{what}");
        }
    }

    /// solidcraft#32569's review: a stopped rebuild is passed on as the kernel's stopped work, as
    /// midsurface passes it on; a refusal stays the design's invalid input, with its code.
    #[test]
    fn a_stopped_rebuild_is_the_kernel_s_stop() {
        assert_eq!(
            super::refused(NetEditRefused::Stopped("cancelled".into())),
            DocError::Kernel(KernelError::Stopped("Rebuild Surface: cancelled".into()))
        );
        let refusal = super::refused(NetEditRefused::Argument("no face"));
        assert!(matches!(&refusal, DocError::Invalid(w) if w.contains("(argument)")), "{refusal:?}");
    }

    /// solidcraft#32946's review: a stopped sheet is passed on as the kernel's stopped work, as a
    /// stopped rebuild is; a refusal or a failure stays the design's invalid input, with its code.
    #[test]
    fn a_stopped_sheet_is_the_kernel_s_stop() {
        assert_eq!(
            super::sheet_refused(NetSheetRefused::Stopped("cancelled".into())),
            DocError::Kernel(KernelError::Stopped("Surface from Net: cancelled".into()))
        );
        let refusal = super::sheet_refused(NetSheetRefused::Degenerate("flat".into()));
        assert!(matches!(&refusal, DocError::Invalid(w) if w.contains("(degenerate)")), "{refusal:?}");
        let failure = super::sheet_refused(NetSheetRefused::Failed("why".into()));
        assert!(matches!(&failure, DocError::Invalid(w) if w.contains("(failed)")), "{failure:?}");
    }

    /// solidcraft#32569's review: a rebuild's picks are named, and moved back on replay, on its
    /// own body only, so a face of another body touching the pick never takes its name.
    #[test]
    fn a_rebuild_s_picks_are_scoped_to_its_body() {
        let kind: FeatureKind = serde_json::from_value(serde_json::json!({"type": "surface_rebuild", "body": "Panel", "faces": [[1.0, 2.0, 3.0]], "degree": {"u": 3, "v": 3}, "spans": {"u": 4, "v": 4}, "tolerance": "0.01"}))
            .expect("a rebuild");
        assert_eq!(kind.face_body(), Some("Panel"));
    }
}
