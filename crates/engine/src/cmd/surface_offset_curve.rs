//! Offset Curve (`surface.offset_curve`, #22414): a curve at a distance from an edge of a face, or
//! from a curve lying on it, measured along the face or in a straight line (#34047), added to the
//! active sketch as a linked 3D curve (as Isoparametric Curve and Intersection Curve add theirs), or
//! at a distance to each side of it as one link with both curves (#37157). The geometry is the kernel's
//! (`solidcraft_kernel::offset_on_face`), reached through the link's resolution in the document.

use serde_json::Value;
use solidcraft_sketch::{FaceOffsetMeasure, LinkKind, LinkSource, SecondOffset};

use super::sketch_project::{one_link, relink, source};
use super::{CommandSpec, in_sketch};
use crate::params::{bad, str_, vec3};
use crate::schema::surface_offset_curve::{FROM_MESSAGE, OffsetCurveParams, OffsetCurveResult};
use crate::schema::{TypedContract, output_schema_for};
use crate::{Result, Session};

const OFFSET_CURVE_CONTRACT: TypedContract<OffsetCurveParams> = TypedContract::new();

pub static COMMANDS: &[CommandSpec] = &[CommandSpec::new("surface.offset_curve", "Offset Curve", crate::checked!("surface.offset_curve", offset_curve))
    .at("SURFACE", "CREATE")
    .icon("surface_offset_curve")
    .enabled(in_sketch)
    .contract(&OFFSET_CURVE_CONTRACT)
    .output(output_schema_for::<OffsetCurveResult>)
    .params(concat!(
        "face: [x,y,z] (a point on the face; from a sketch curve the offset goes toward the side of the curve that the point is on, and a point on the curve is refused; the offset stays on that side when the curve moves past the point later), body? (the face's body; default: the body nearest the point); from: {edge: [x,y,z], body?} (the edge of the face nearest this edge point: the offset always goes into the face; body, if given, must be the face's body, default the face's body) | {sketch, curve} (a curve or 3D curve of another, earlier sketch lying on the face);distance: mm (> 0) or an expression over the design's parameters as a string (\"L / 2\": the curve keeps it and follows the parameters), measured along the face: each point that far along the straightest path on the face leaving the source square to it (a plane: the ordinary offset; a cylinder, cone or extrusion: the offset in the face unrolled); measure?: \"surface\" (default) | \"straight\" (each point that far from the source in a straight line, on the face, as a ball of that radius rolled along the source touches it; refused where the face turns back nearer the source than the distance; on an edit, left out: the curve's own); distance2?: mm (> 0) or an expression as `distance` (offset to the other side of the source too, this far, measured the same way: one link with both curves; from an edge, onto the face across it, which must meet the face smoothly there, and both of that edge alone, not of the edges continuing it; across_smooth_edges goes for both sides; refused where either side can't be made); both_sides?: bool (true: both sides, the second as far as distance2 says, else on an edit of a curve that has a second side as far as it is, else as far as `distance`; false: one side; default: both when distance2 is given, on an edit left out: as the curve is, its second distance kept); tolerance?: mm (default 0.01: how far the fitted cubic spline through the offset's points may be from the true offset, measured between them); flip?: bool (default false: from a curve on the face, offset to the other side of it than the face point; refused from an edge, whose offset always goes into the face); across_smooth_edges?: bool (default true for a new offset: whether it runs on across smooth edges, below; false cuts it at the edge of the face picked. An edit that leaves it out keeps what the offset has: one saved by an older version, which cut every offset there, stays cut); link?: id (an offset curve's link in the active sketch: change it to these values, keeping its id and its 3D curves' ids, instead of adding one; with the same face point and curve it stays on its side). Across an edge where the face meets another of its body smoothly (tangent all along it) the offset runs on along that face, and from an edge the source runs on along the edges continuing it tangentially round those faces; it stops at a crease, a corner or the faces' outline, and the reply's stopped_at gives where; an offset that leaves the face's surface, one that folds over itself (the distance past the source's radius of curvature on the face), a source not on the face and a pole on the way are refused. Needs an active sketch: a linked 3D curve that follows the face and the source; the reply gives the deviation, whether the faces' outline cut it, where it stopped, for both sides which of the wires are on the second (second_side), and in warnings why it did not run on where carrying on failed",
        created_doc!()
    ))];

fn offset_curve(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "surface.offset_curve";
    let at = p.get("face").and_then(vec3).ok_or_else(|| bad(cmd, "`face` must be a point [x,y,z] on the face"))?;
    let body = str_(p, "body").unwrap_or("").to_string();
    let from = match source(s, p.get("from").ok_or_else(|| bad(cmd, FROM_MESSAGE))?, cmd)? {
        x @ (LinkSource::Edge { .. } | LinkSource::SketchCurve { .. }) => x,
        _ => return Err(bad(cmd, FROM_MESSAGE)),
    };
    // A number, or an expression over the design's parameters, kept when it names one so the
    // link follows them (#34047): as a text's height.
    let (distance, distance_expr) = far(s, cmd, "distance", p.get("distance").unwrap_or(&Value::Null))?;
    let distance2 = match p.get("distance2") {
        None | Some(Value::Null) => None,
        Some(v) => Some(far(s, cmd, "distance2", v)?),
    };
    let both_sides = match p.get("both_sides") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(cmd, "`both_sides` must be true or false"))?),
    };
    let tolerance = match p.get("tolerance") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_f64()
                .filter(|t| t.is_finite() && *t > 0.0 && *t < 1e9)
                .ok_or_else(|| bad(cmd, "`tolerance` must be a number of mm more than 0 and below 1e9"))?,
        ),
    };
    let flip = match p.get("flip") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, "`flip` must be true or false"))?,
    };
    let across = match p.get("across_smooth_edges") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(cmd, "`across_smooth_edges` must be true or false"))?),
    };
    let link = match p.get("link") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().filter(|l| !l.is_empty()).ok_or_else(|| bad(cmd, "`link` must be the id of an offset curve's link"))?.to_string()),
    };
    // Along the face, or in a straight line; left out on an edit, the link's own (the dialog
    // has no field for it).
    let measure = match p.get("measure") {
        None | Some(Value::Null) => link.as_deref().and_then(|l| linked_measure(s, l)).unwrap_or_default(),
        Some(Value::String(m)) if m == "surface" => FaceOffsetMeasure::Surface,
        Some(Value::String(m)) if m == "straight" => FaceOffsetMeasure::Straight,
        Some(_) => return Err(bad(cmd, "`measure` must be \"surface\" or \"straight\"")),
    };
    // a new offset runs on; an edit that doesn't say keeps what the link has (below)
    let across_smooth_edges = across.unwrap_or(true);
    // The second side (#37157): left out on an edit, the link's own, as the measure. It is taken
    // over from the link as the edit reads it, not as it is stored, whose distance may be an older
    // value of its expression.
    let keeps_second = link.is_some() && distance2.is_none() && both_sides != Some(false);
    let second = match (both_sides, distance2) {
        (Some(false), Some(_)) => return Err(bad(cmd, "`distance2` is the second side's distance: give it, or `both_sides` false, not both")),
        (Some(false), None) => None,
        (_, Some((distance, distance_expr))) => Some(SecondOffset { distance, distance_expr }),
        (Some(true), None) => Some(SecondOffset { distance, distance_expr: distance_expr.clone() }),
        (None, None) => None,
    };
    let src = LinkSource::FaceOffset {
        body,
        at,
        from: Box::new(from),
        distance,
        tolerance,
        flip,
        side: None,
        distance_expr,
        measure,
        across_smooth_edges,
        second,
    };
    let report = |st: &solidcraft_doc::ModelState, src: &LinkSource| solidcraft_doc::project::face_offset(st, src).map(|r| r.2);
    let (made, report, gone) = match link {
        None => {
            // The kernel's report (deviation, cut by the boundary), and its refusal word for word,
            // from the model the link resolves against: the one before the active sketch, in the
            // sketch's frame, where its picks are (a part placed apart from the sketch's component
            // is shown there).
            let r = match super::sketch_store::active(s) {
                Some(id) => {
                    let before = s.model.state_before(id);
                    let doc = super::sketch_project::placed_candidate(s, &s.doc);
                    // A further placement the picks name by body (`Block (Part:2)`) is in it too,
                    // where it is, as the link finds it (#9957).
                    let named: Vec<&str> = src.bodies().into_iter().filter(|b| !b.is_empty()).collect();
                    let st = super::sketch_project::state_for_sketch(s, &doc, id, &before, &named).map_err(|e| bad(cmd, e.to_string()))?;
                    report(&st, &src)
                }
                None => report(&s.model.state(), &src),
            }
            .map_err(|e| bad(cmd, e.to_string()))?;
            (one_link(s, cmd, LinkKind::Include, src)?, r, None)
        }
        // An offset curve already in the sketch takes the new values (the dialog's Edit), read in
        // the model that link reads, with the frames its source sketch was captured in. With the
        // face point it has, it keeps its side too, and unless told otherwise whether it runs on
        // across smooth edges: one a release saved goes on stopping at its face's edge (#35317).
        Some(link) => relink(
            s,
            cmd,
            &link,
            src,
            |old| matches!(old, LinkSource::FaceOffset { .. }),
            |st, old, src| {
                solidcraft_doc::project::keep_offset_side(old, src);
                if across.is_none() {
                    solidcraft_doc::project::keep_offset_reach(old, src);
                }
                let kept = keeps_second && keep_second_side(old, src);
                solidcraft_doc::project::keep_offset_edge(st, old, src)?;
                report(st, src).map_err(|e| match e {
                    // the edit said nothing of a second side (the window has no field for it): what
                    // takes it away, as the way out
                    solidcraft_doc::DocError::Kernel(solidcraft_kernel::KernelError::Invalid(why)) if kept => solidcraft_doc::DocError::Invalid(
                        format!("{why}. This offset curve goes to both sides; `both_sides` false makes it one side"),
                    ),
                    e => e,
                })
            },
        )?,
    };
    // Of both sides: what is said of the offset is said of the two together, the first side's first.
    let sides = || std::iter::once(&report).chain(report.second.as_deref());
    let stopped_at = sides().flat_map(|r| &r.stopped_at).map(|p| [p.x, p.y, p.z]).collect();
    let mut warnings: Vec<String> = sides().flat_map(|r| r.warnings.iter().cloned()).collect();
    warnings.extend(gone);
    let deviation = sides().map(|r| r.deviation).fold(0.0, f64::max);
    let clipped = sides().any(|r| r.clipped);
    let second_side = second_wires(s, &made.link);
    serde_json::to_value(OffsetCurveResult { made, second_side, deviation, clipped, stopped_at, warnings, created: None, param_warnings: Vec::new() })
        .map_err(|e| bad(cmd, e.to_string()))
}

/// The distance `v` that `key` gives, in mm, more than 0, with its expression when it names a
/// parameter.
fn far(s: &Session, cmd: &str, key: &str, v: &Value) -> Result<(f64, Option<String>)> {
    let must = format!("`{key}` must be a number of mm more than 0, or an expression");
    let (distance, expr) =
        super::sketch_create::text_number_in(&s.doc, v, cmd, &format!("`{key}`"), &must, solidcraft_doc::expr::Kind::Length, false)?;
    if !(distance.is_finite() && distance > 0.0) {
        return Err(bad(cmd, format!("{must} that comes to one")));
    }
    Ok((distance, expr))
}

/// The measure of the offset curve `link` of the sketch being edited, when it is one.
fn linked_measure(s: &Session, link: &str) -> Option<FaceOffsetMeasure> {
    let sk = super::sketch_store::read(&s.doc, super::sketch_store::active(s)?).ok()?;
    match &sk.link(link)?.source {
        LinkSource::FaceOffset { measure, .. } => Some(*measure),
        _ => None,
    }
}

/// Give `src`, the new values of the offset curve `old`, the second side `old` has; whether it has one.
fn keep_second_side(old: &LinkSource, src: &mut LinkSource) -> bool {
    let (LinkSource::FaceOffset { second: Some(had), .. }, LinkSource::FaceOffset { second, .. }) = (old, src) else { return false };
    *second = Some(had.clone());
    true
}

/// The 3D curves of the offset curve `link` of the sketch being edited that are on the second side of
/// its source, by their ids.
fn second_wires(s: &Session, link: &str) -> Vec<String> {
    let sk = super::sketch_store::active(s).and_then(|id| super::sketch_store::read(&s.doc, id).ok());
    let Some(sk) = sk else { return Vec::new() };
    let wires = sk.link_wires(link).into_iter().filter_map(|w| sk.wires.get(w));
    wires.filter(|w| w.source.second).map(|w| w.id.clone()).collect()
}
