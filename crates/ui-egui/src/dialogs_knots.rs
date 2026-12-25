//! What the knot tools' windows share, and their rows: Insert Knot (`surface.insert_knot`).
//!
//! A knot is a value on a face's own U or V parameter, which nobody knows by heart. So the window
//! reads it from the click: an empty Position is where the face was clicked, shown greyed in the
//! box, and a typed number takes its place. The face's knots show as lines on it in the view, the
//! new one highlighted.
//!
//! The face's knots, and where the click is on them, are read from its control net
//! (`kernel::nets::face_net`) and kept until the design or the face changes.

use std::cell::RefCell;
use std::rc::Rc;

use cad_geom::det::DetMath as _;
use solidcraft_engine::doc::{KnotDirection, NetMadeOn};
use solidcraft_engine::kernel::nets::{FaceNet, MAX_NET_POINTS, NetRefused, face_net};
use solidcraft_engine::kernel::query::Query;
use solidcraft_engine::{Sel, Session};
use solidcraft_theme::Tokens;

use crate::SolveApp;
use crate::dialogs::Kind;
use crate::dialogs::tool_body::{ToolBody, render};
use crate::dialogs_surface::{Surf, Vec3};
use crate::selection::{SelInput, items};
use crate::tool_form::{Field, Numeric};

/// The two directions of a face's net: as the windows show them, and the commands' words.
pub(crate) const DIRECTIONS: [(&str, &str); 2] = [("U", "u"), ("V", "v")];

/// How many times a knot can be put in or taken out at once, as the commands take it.
pub(crate) const TIMES: std::ops::RangeInclusive<u32> = 1..=16;

/// How many of a face's knots the window's line of them names, and how many the view draws, each
/// way.
const NAMED: usize = 8;
const DRAWN: usize = 200;

/// How many straight pieces a knot's line is drawn with.
const PIECES: usize = 48;

/// What to do when the picked face has no knots at all. It starts as the other hints on what is
/// left to pick do, so the window shows it as one.
pub(crate) const NO_KNOTS: &str = "select a spline face, or use Convert to NURBS on this one first: it has no knots yet";

/// What to do when Position holds no number.
pub(crate) const NO_POSITION: &str = "select a position first: type a number, such as 0.5";

/// The knots of a picked face.
#[derive(Debug)]
pub(crate) struct FaceKnots {
    /// The first and last value along U and V.
    pub ends: [[f64; 2]; 2],
    /// The knots between them along U and V, each once: its value and how many times it is there.
    pub inside: [Vec<(f64, u32)>; 2],
    /// Where the pick is, along U and V.
    pub at: Option<[f64; 2]>,
    /// The net, as a saved knot edit keeps it.
    net: FaceNet,
}

/// The picked face the knots were last read for: the session and its revision, and the pick.
type Key = (u64, u64, Sel);

/// The knots of a picked face, or why it has none to read.
type Read = Result<Rc<FaceKnots>, NetRefused>;

/// The points of a face's knot lines, by direction and value.
type Lines = std::collections::HashMap<(usize, u64), Rc<Vec<Vec3>>>;

thread_local! {
    /// The knots last read, and the lines last drawn on that face by direction and value.
    static READ: RefCell<Option<(Key, Read)>> = const { RefCell::new(None) };
    static LINES: RefCell<Option<(Key, Lines)>> = const { RefCell::new(None) };
}

/// `value` as the window writes it: at most six decimals, none that are zero.
pub(crate) fn shown(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// The knots of the face `sel` picks: `None` while no face of a body is picked.
pub(crate) fn read(s: &Session, sel: Option<&Sel>) -> Option<Read> {
    let sel = sel?;
    let Sel::Face { body, index, point } = sel else { return None };
    let key = (s.uid, s.revision, sel.clone());
    let kept = READ.with_borrow(|read| read.as_ref().filter(|(k, _)| *k == key).map(|(_, knots)| knots.clone()));
    if kept.is_some() {
        return kept;
    }
    let state = crate::open_meshing::session_world(s);
    let b = state.body(body)?;
    let knots = face_net(&b.body, *index, MAX_NET_POINTS).map(|net| {
        let along = |k: usize| net.knots.get(k).zip(net.domain.get(k)).map_or_else(Vec::new, |(knots, ends)| between(knots, *ends));
        let near = solidcraft_engine::doc::appearance::pick_tolerance(b);
        Rc::new(FaceKnots { ends: net.domain, inside: [along(0), along(1)], at: Query::of(&b.body).face_uv(*index, *point, near), net })
    });
    READ.set(Some((key, knots.clone())));
    Some(knots)
}

/// The knots of the vector `knots` between the ends of the face, each once with how many times it
/// is there. Knots closer than rounding are one.
fn between(knots: &[f64], [first, last]: [f64; 2]) -> Vec<(f64, u32)> {
    let slack = (last - first) * 1e-9;
    let mut out: Vec<(f64, u32)> = Vec::new();
    for &k in knots.iter().filter(|k| **k > first + slack && **k < last - slack) {
        match out.last_mut() {
            Some((value, times)) if k - *value <= slack => *times += 1,
            _ => out.push((k, 1)),
        }
    }
    out
}

/// `at` as a short number between `ends`: to about a thousandth of the way from one to the other,
/// so a click gives a value that can be read and typed.
pub(crate) fn rounded(at: f64, [first, last]: [f64; 2]) -> f64 {
    let span = last - first;
    if !(span > 0.0) || !span.is_finite() {
        return at;
    }
    let decimals = (3.0 - span.det_log10().floor()).clamp(0.0, 15.0) as usize;
    let near = |x: f64| format!("{x:.decimals$}").parse::<f64>().unwrap_or(x);
    let value = near(at);
    if value > first && value < last {
        return value;
    }
    // A click on the face's edge: a knot goes strictly inside.
    let step = span / 1000.0;
    if at - first < last - at { first + step } else { last - step }
}

/// Where the picked face was clicked along `direction` (0: U, 1: V), as a short number.
fn clicked(knots: &FaceKnots, direction: usize) -> Option<f64> {
    Some(rounded(*knots.at?.get(direction)?, *knots.ends.get(direction)?))
}

/// The new knot's value: the number typed in Position, or where the face was clicked while it is
/// empty.
pub(crate) fn position(s: &Session, inputs: &[SelInput], direction: usize, typed: &str) -> Result<f64, String> {
    let typed = typed.trim();
    if !typed.is_empty() {
        return typed.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| NO_POSITION.into());
    }
    match read(s, items(inputs, 0).first()) {
        Some(Err(NetRefused::NotSpline { .. })) => Err(NO_KNOTS.into()),
        Some(Err(why)) => Err(why.to_string()),
        Some(Ok(knots)) => clicked(&knots, direction).ok_or_else(|| NO_POSITION.into()),
        None => Err(NO_POSITION.into()),
    }
}

/// Where the face's knots along `direction` run from and to, and those already on it.
fn knots_line(knots: &FaceKnots, direction: usize) -> Option<String> {
    let ([first, last], inside) = (knots.ends.get(direction)?, knots.inside.get(direction)?);
    let ends = [("first", shown(*first)), ("last", shown(*last))];
    let mut args: Vec<(&str, &str)> = ends.iter().map(|(k, v)| (*k, v.as_str())).collect();
    if inside.is_empty() {
        return Some(solidcraft_ui_text::format("ui.knot_none_yet", &args));
    }
    let mut named: Vec<String> = inside.iter().take(NAMED).map(|(value, _)| shown(*value)).collect();
    if inside.len() > NAMED {
        named.push("…".into());
    }
    let named = named.join("; ");
    args.push(("knots", &named));
    Some(solidcraft_ui_text::format("ui.knot_already", &args))
}

/// The rows of a knot tool's window. Whether Enter was pressed in one.
pub(crate) fn rows(app: &SolveApp, host: &mut impl ToolBody, k: &mut Surf, inputs: &[SelInput]) -> bool {
    let knots = read(&app.session, items(inputs, 0).first()).and_then(Result::ok);
    match k {
        Surf::InsertKnot { direction, position, times } => {
            let clicked = knots.as_deref().and_then(|f| clicked(f, *direction)).map(shown).unwrap_or_default();
            let line = knots.as_deref().and_then(|f| knots_line(f, *direction));
            let labels = DIRECTIONS.map(|(label, _)| label);
            // A saved knot put in several times opens with its Times in sight.
            let several = *times != 1;
            let mut fields = vec![
                Field::segments("knot_direction", "Direction", direction, &labels, &[])
                    .with_help(solidcraft_ui_text::tr_by_id("ui.knot_direction_tip")),
                Field::text("knot_position", "Position", position, &clicked).with_help(solidcraft_ui_text::tr_by_id("ui.knot_position_tip")),
            ];
            if let Some(line) = &line {
                fields.push(Field::hint("knot_already", line));
            }
            fields.push(Field::section(
                "knot_advanced",
                "Advanced",
                several,
                vec![
                    Field::numeric("knot_times", Numeric::Unsigned("ui.knot_times", times, TIMES, 1.0, ""))
                        .with_help(solidcraft_ui_text::tr_by_id("ui.knot_times_tip")),
                ],
            ));
            render(host, fields)
        }
        _ => false,
    }
}

/// The line of the knot `value` along `direction` on the face `sel` picks.
fn line(s: &Session, sel: &Sel, knots: &FaceKnots, direction: usize, value: f64) -> Option<Rc<Vec<Vec3>>> {
    let Sel::Face { body, index, .. } = sel else { return None };
    let [first, last] = *knots.ends.get(direction)?;
    let across = *knots.ends.get(1 - direction.min(1))?;
    if !(value > first && value < last) {
        return None;
    }
    let (key, at) = ((s.uid, s.revision, sel.clone()), (direction, value.to_bits()));
    let kept = LINES.with_borrow(|lines| lines.as_ref().filter(|(k, _)| *k == key).and_then(|(_, lines)| lines.get(&at).cloned()));
    if kept.is_some() {
        return kept;
    }
    let state = crate::open_meshing::session_world(s);
    let query = Query::of(&state.body(body)?.body);
    let points: Vec<Vec3> = (0..=PIECES)
        .filter_map(|i| {
            let t = i as f64 / PIECES as f64;
            let other = across[0] * (1.0 - t) + across[1] * t;
            query.face_point(*index, if direction == 0 { [value, other] } else { [other, value] })
        })
        .collect();
    let points = Rc::new(points);
    LINES.with_borrow_mut(|lines| {
        // The new knot's line moves as its position is typed: the lines gone by are not kept for good.
        if !matches!(lines, Some((k, held)) if *k == key && held.len() < 4 * DRAWN) {
            *lines = Some((key, Lines::new()));
        }
        if let Some((_, held)) = lines {
            held.insert(at, points.clone());
        }
    });
    Some(points)
}

/// While a knot tool's window is open, the picked face's knots as lines on it, and the knot the
/// window is about highlighted.
pub(crate) fn draw_lines(app: &SolveApp, painter: &egui::Painter, proj: &crate::viewport::Proj) {
    let Some(d) = app.dialog.as_ref() else { return };
    let Kind::Surface(k @ Surf::InsertKnot { .. }) = &d.kind else { return };
    let s = &app.session;
    let Some(sel) = items(&d.inputs, 0).first() else { return };
    // A face the tool will not take (a trimmed one) shows none: its message says why.
    let Some(Ok(knots)) = read(s, Some(sel)) else { return };
    if knots.net.editable.is_err() {
        return;
    }
    let t = Tokens::get();
    let draw = |direction: usize, value: f64, stroke: egui::Stroke| {
        let Some(line) = line(s, sel, &knots, direction, value) else { return };
        for w in line.windows(2) {
            if let [a, b] = w
                && let (Some(a), Some(b)) = (proj.to_screen(*a), proj.to_screen(*b))
            {
                painter.line_segment([a, b], stroke);
            }
        }
    };
    for (direction, inside) in knots.inside.iter().enumerate() {
        for (value, _) in inside.iter().take(DRAWN) {
            draw(direction, *value, egui::Stroke::new(1.5, t.construction_geom));
        }
    }
    if let Surf::InsertKnot { direction, position: typed, .. } = k
        && let Ok(value) = position(s, &d.inputs, *direction, typed)
    {
        draw(*direction, value, egui::Stroke::new(2.5, t.sel_edge));
    }
}

/// The commands whose windows these are.
pub(crate) const COMMANDS: [&str; 1] = ["surface.insert_knot"];

/// What a knot edit `feature` did to its face, for the preview's report: the control points along
/// U and V before and after.
pub(crate) fn report(state: &solidcraft_engine::doc::ModelState, feature: u64) -> Option<serde_json::Value> {
    let face = state.net_edit_report(feature)?.faces.first()?;
    Some(serde_json::json!({ BEFORE: face.before.count, AFTER: face.after.count }))
}

const BEFORE: &str = "points_before";
const AFTER: &str = "points_after";

/// A count of control points in `report` as the window writes it: along U, times along V.
fn points(report: &serde_json::Value, key: &str) -> Option<String> {
    let [u, v] = report.get(key)?.as_array()?.as_slice() else { return None };
    Some(format!("{} × {}", u.as_u64()?, v.as_u64()?))
}

/// What a knot tool's window says of its preview, or `None` for another window and while the
/// preview is refused or not built: how many control points the face has before and after.
pub(crate) fn note(app: &SolveApp, d: &crate::dialogs::Dialog) -> Option<String> {
    if !matches!(d.kind, Kind::Surface(Surf::InsertKnot { .. })) || d.error.is_some() || app.preview.error.is_some() {
        return None;
    }
    let report = app.preview.report.as_ref()?;
    Some(solidcraft_ui_text::format("ui.knot_points", &[("before", &points(report, BEFORE)?), ("after", &points(report, AFTER)?)]))
}

/// The status line after OK in a new or edited knot edit `feature`, made by the window `k`; `None`
/// for another window's, and when the feature was not built (it is past the history marker).
pub(crate) fn status(app: &SolveApp, k: &Surf, feature: u64) -> Option<String> {
    let id = match k {
        Surf::InsertKnot { .. } => "ui.knot_insert_done",
        _ => return None,
    };
    let report = report(&app.session.model.result(feature)?.state, feature)?;
    Some(solidcraft_ui_text::format(id, &[("before", &points(&report, BEFORE)?), ("after", &points(&report, AFTER)?)]))
}

/// `direction` of a saved knot as the face runs now: an edit before the feature can hand the face
/// on with its U and V swapped, and the saved knot goes with them.
pub(crate) fn direction_now(s: &Session, sel: &Sel, made_on: &NetMadeOn, saved: KnotDirection) -> usize {
    let saved = usize::from(matches!(saved, KnotDirection::V));
    match read(s, Some(sel)) {
        Some(Ok(knots)) if made_on.is_swapped_on(&knots.net) => 1 - saved,
        _ => saved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click gives a short number about a thousandth of the face apart, always strictly between
    /// the ends.
    #[test]
    fn a_clicked_position_is_short_and_inside() {
        for (at, ends, expected) in [
            (1.234_567, [0.0, 4.0], 1.235),
            (0.333_333_3, [0.0, 1.0], 0.333),
            (12.345_678, [0.0, 60.0], 12.35),
            (4321.9, [0.0, 9000.0], 4322.0),
            (-0.25, [-1.0, 1.0], -0.25),
        ] {
            assert_eq!(rounded(at, ends), expected, "{at} in {ends:?}");
        }
        for at in [0.0, 1e-9, 4.0, 4.0 - 1e-9] {
            let value = rounded(at, [0.0, 4.0]);
            assert!(value > 0.0 && value < 4.0, "{at}: {value}");
        }
    }

    /// The ends are not knots to work with, a repeated knot is one with its count, and rounding
    /// does not make two of one.
    #[test]
    fn the_knots_between_the_ends_are_listed_once() {
        let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0 + 1e-12, 3.0, 4.0, 4.0, 4.0, 4.0];
        assert_eq!(between(&knots, [0.0, 4.0]), vec![(1.0, 1), (2.0, 2), (3.0, 1)]);
        assert_eq!(between(&[0.0, 0.0, 1.0, 1.0], [0.0, 1.0]), vec![]);
    }

    #[test]
    fn a_value_is_written_without_trailing_zeros() {
        for (value, text) in [(0.5, "0.5"), (4.0, "4"), (1.0 / 3.0, "0.333333"), (-0.000_000_01, "0"), (100.0, "100")] {
            assert_eq!(shown(value), text);
        }
    }
}
