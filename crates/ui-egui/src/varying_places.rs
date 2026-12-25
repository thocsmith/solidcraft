//! A size that changes evenly between two picked places: a switch, a pick box for the start point
//! and one for the end point, and the size at the end. The window's main row is the size at the
//! start. Used by Surface Offset's Distance and Thicken's Thickness.

use serde_json::{Value, json};
use solidcraft_engine::doc::expr::Kind as ExprKind;
use solidcraft_engine::doc::{Document, Mat, SizePlaces, apply_point};
use solidcraft_engine::{Sel, Session};
use solidcraft_ui_intent::form::Quantity;

use crate::SolveApp;
use crate::dialogs::tool_body::{ToolBody, render};
use crate::dialogs::{Dialog, Kind, ModeDrafts};
use crate::dialogs_surface::{Surf, Vec3};
use crate::pick_values::{Main, SavedSize, SavedValues, SheetLines, sizes};
use crate::selection::{CONSTRUCTION_POINTS, EXTERNAL_POINTS, FACES, SNAP_POINTS, SelInput, VERTICES, items};
use crate::tool_form::Field;

/// The pick box of the place where the main row's size is.
pub(crate) const START_POINT: &str = "ui.varying_start_point";
/// The pick box of the place where the size at the end is.
pub(crate) const END_POINT: &str = "ui.varying_end_point";

/// The words of a window's rows, each a message id.
struct Words {
    switch: &'static str,
    switch_tip: &'static str,
    end: &'static str,
    end_tip: &'static str,
}

const DISTANCE: Words = Words {
    switch: "ui.varies_across_faces",
    switch_tip: "ui.varies_across_faces_tip",
    end: "ui.distance_at_end",
    end_tip: "ui.distance_at_end_tip",
};

const THICKNESS: Words = Words {
    switch: "ui.varies_across_sheet",
    switch_tip: "ui.varies_across_sheet_tip",
    end: "ui.thickness_at_end",
    end_tip: "ui.thickness_at_end_tip",
};

/// Where a picked point or a place on a face is now, in the world.
pub(crate) fn point_of(s: &Session, x: &Sel) -> Option<Vec3> {
    match x {
        Sel::Vertex { point, .. } | Sel::Face { point, .. } => Some(*point),
        Sel::ConstructionPoint { name, feature } => crate::dialogs::point_of_pick(s, name, *feature),
        Sel::ExternalSketchPoint { sketch, id } => crate::dialogs::sketch_point_of_pick(s, *sketch, id),
        _ => None,
    }
}

fn place_input(label: &'static str) -> SelInput {
    let accept = FACES | VERTICES | SNAP_POINTS | CONSTRUCTION_POINTS | EXTERNAL_POINTS;
    SelInput::new(label, accept, false).places().tip("ui.varying_point_tip").follows_control()
}

/// The two pick boxes, filled with the saved `places`; each shows as the place it is, on no body.
pub(crate) fn filled_inputs(places: [Vec3; 2]) -> [SelInput; 2] {
    let [start, end] = places;
    [(START_POINT, start), (END_POINT, end)].map(|(label, point)| {
        let mut input = place_input(label);
        input.items = vec![Sel::Vertex { body: String::new(), point }];
        input
    })
}

/// The two picked places; `None` while one is missing.
pub(crate) fn places(s: &Session, inputs: &[SelInput]) -> Option<[Vec3; 2]> {
    let at = |label: &str| inputs.iter().find(|i| i.label == label).and_then(|i| i.items.first()).and_then(|x| point_of(s, x));
    Some([at(START_POINT)?, at(END_POINT)?])
}

/// The main row's size with the switch `on` or off, for the command; an error while the switch is
/// on and a place is missing that a pick needs (`used`).
pub(crate) fn main_row<'a>(app: &SolveApp, size: &'a str, on: bool, end: &'a str, inputs: &[SelInput], used: bool) -> Result<Main<'a>, String> {
    let places = if on { places(&app.session, inputs) } else { None };
    if on && used && places.is_none() {
        return Err(tr!(app, "ui.varying_needs_points").to_string());
    }
    Ok(Main::varying(size, on, end, places))
}

/// A feature's one size as it was saved; `frame` places a saved point in the view.
pub(crate) fn saved_size(size: &str, places: Option<&SizePlaces>, frame: &Mat) -> SavedSize {
    let varies = places.and_then(|places| {
        let last = places.then.first()?;
        Some(([apply_point(frame, places.at.0), apply_point(frame, last.at.0)], last.size.to_string()))
    });
    SavedSize { size: size.to_string(), varies }
}

/// Thicken's `thickness`. The saved first thickness sent alone makes the command keep one that
/// varies (`timeline.redefine`), whatever turned the switch off. So off goes as the same thickness at
/// both saved places, which the command saves as one thickness everywhere. A text that is no length
/// and isn't the saved one goes as it is, so that the message is about the Thickness.
pub(crate) fn thickness_sent(doc: &Document, main: Main<'_>, saved: Option<&SavedValues>) -> Value {
    let sent = main.sent();
    let Some(saved) = saved else { return sent };
    if saved.main_row().sent() == sent {
        return json!(saved.first);
    }
    let size = main.size();
    let could_be_kept = size.trim() == saved.first.trim() || crate::length_input::eval(doc, size, ExprKind::Length).is_ok();
    match &saved.across {
        Some((places, _)) if !main.varies() && could_be_kept => sizes(*places, size, size),
        _ => sent,
    }
}

/// Whether a size can vary over what is picked: flat faces for an offset, flat sheets for a
/// thickness. The command refuses anything else.
fn offered(s: &Session, k: &Surf, picks: &[Sel], lines: &SheetLines) -> bool {
    let st = crate::open_meshing::session_world(s);
    let flat = |x: &Sel| match (k, x) {
        (Surf::Offset { .. }, Sel::Face { body, index, .. }) => crate::dialogs::planar_face(s, body, *index).is_some(),
        (Surf::Thicken { .. }, Sel::Body { name }) => lines.flat_sheet(s, name),
        (Surf::Thicken { .. }, Sel::Feature { id }) => {
            let mut made = st.bodies.iter().filter(|b| b.feature == *id).peekable();
            made.peek().is_some() && made.all(|b| lines.flat_sheet(s, &b.name))
        }
        _ => false,
    };
    !picks.is_empty() && picks.iter().all(flat)
}

/// The rows, the last of their window so that none in use moves. The switch shows where the size
/// can vary, and while it is on. True when Enter was pressed in the size at the end.
pub(crate) fn rows(
    app: &SolveApp,
    host: &mut impl ToolBody,
    k: &mut Surf,
    inputs: &mut Vec<SelInput>,
    active: &mut usize,
    drafts: &mut ModeDrafts,
    lines: &SheetLines,
) -> bool {
    let offered = offered(&app.session, k, items(inputs, 0), lines);
    // Greyed while every face has a distance of its own there: there is none it would move.
    let used = match k {
        Surf::Offset { own, .. } => crate::pick_values::uses_end(own, items(inputs, 0)),
        _ => true,
    };
    let (words, size, varies, end) = match k {
        Surf::Offset { distance, varies, end, .. } => (DISTANCE, &*distance, varies, end),
        Surf::Thicken { thickness, varies, end, .. } => (THICKNESS, &*thickness, varies, end),
        _ => return false,
    };
    if !(*varies || offered) {
        return false;
    }
    let was = *varies;
    let help = solidcraft_ui_text::tr_by_id(words.switch_tip);
    render(host, [Field::toggle("varies_between", words.switch, varies).reveals(&[START_POINT, END_POINT]).with_help(help)]);
    for label in [START_POINT, END_POINT] {
        drafts.pick_as(inputs, active, label, || place_input(label), *varies);
    }
    if !*varies {
        return false;
    }
    // Turned on, the next click is the start point, or the first of the two that is still empty.
    if !was {
        *active = inputs.iter().position(|i| matches!(i.label, START_POINT | END_POINT) && i.items.is_empty()).unwrap_or(0);
    }
    let help = solidcraft_ui_text::tr_by_id(words.end_tip);
    render(host, [Field::expr("size_at_end", words.end, end, size).with_quantity(Quantity::Length).with_help(help).enabled(used)])
}

/// Start and End at the two places while the window's size varies between them.
pub(crate) fn tagged(s: &Session, d: &Dialog) -> Option<[Vec3; 2]> {
    match &d.kind {
        Kind::Surface(Surf::Offset { varies: true, .. } | Surf::Thicken { varies: true, .. }) => places(s, &d.inputs),
        _ => None,
    }
}
