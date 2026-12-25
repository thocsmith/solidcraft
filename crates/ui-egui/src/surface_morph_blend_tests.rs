//! Morph Surface's Projection and Blend Surface's Start points in their windows: the rows shown
//! and hidden, what OK saves, and saved features opened and closed.

use crate::dialogs::{Kind, apply_commands, edge_sel, face_sel};
use crate::dialogs_surface::{BLEND_START_POINTS, Surf};
use crate::scenario::{Harness, handle_at, rect_of};
use cad_values::Vec3;
use serde_json::{Value, json};
use solidcraft_engine::Sel;
use solidcraft_engine::doc::{FeatureKind, MorphProjection};

const PROJECTION: &str = "ui.morph_projection";
const NORMAL: &str = "ui.morph_projection_normal";
const ALONG: &str = "ui.morph_projection_direction";
const REVERSE: &str = "Reverse Direction";
const SAVED: &str = "ui.split_face_saved_direction";

fn edit(h: &mut Harness, feature: &str) {
    h.step(&json!({"call":"ui.editFeature","params":{"feature":feature}})).unwrap();
    h.frames(8);
}

/// Press OK and wait until the dialog has closed.
fn ok(h: &mut Harness) {
    h.frames(2);
    h.step(&json!({"widget":"OK"})).unwrap();
    for _ in 0..200 {
        if h.app.dialog.is_none() {
            break;
        }
        h.frames(1);
    }
    assert!(h.app.dialog.is_none(), "{:?} {:?}", h.app.preview.error, h.app.dialog.as_ref().map(|d| (&d.error, &d.inputs)));
    h.frames(2);
}

fn choose(h: &mut Harness, row: &str, option: &str) {
    h.step(&json!({"click":{"handle":format!("dialog:{row}")}})).unwrap();
    h.step(&json!({"click":{"handle":format!("dialog:{row}:{option}")}})).unwrap();
    h.frames(3);
}

fn shown(row: &str) -> bool {
    handle_at(&format!("dialog:row:{row}")).is_some()
}

fn saved(h: &Harness, feature: &str) -> FeatureKind {
    h.app.session.doc.find_feature(feature).unwrap().kind.clone()
}

/// The picks of the open dialog's box `label`; `None` without that box.
fn picks(h: &Harness, label: &str) -> Option<Vec<Sel>> {
    h.app.dialog.as_ref().unwrap().inputs.iter().find(|i| i.label == label).map(|i| i.items.clone())
}

fn set_picks(h: &mut Harness, label: &str, items: Vec<Sel>) {
    h.app.dialog.as_mut().unwrap().inputs.iter_mut().find(|i| i.label == label).unwrap().items = items;
    h.frames(3);
}

fn active(h: &Harness) -> &'static str {
    let d = h.app.dialog.as_ref().unwrap();
    d.inputs[d.active].label
}

/// How far row `b` stands under row `a`.
fn below(a: &str, b: &str) -> f32 {
    let top = |row: &str| rect_of(&format!("dialog:row:{row}")).unwrap_or_else(|| panic!("{row} not drawn")).top();
    top(b) - top(a)
}

/// Why OK can't run with the dialog as it stands.
fn refusal(h: &Harness) -> String {
    apply_commands(&h.app, h.app.dialog.as_ref().unwrap()).unwrap_err()
}

/// A block on a flat sheet, morphed to a sheet 30 mm up as the feature "Lift" with `params`, and
/// the sketch "Way": a line that leans half a millimetre along X for each one up.
fn lifted(params: Value) -> (Harness, u64) {
    let mut h = Harness::new();
    h.app.run("construct.plane.offset", json!({"base":"XY","offset":30,"name":"High"})).unwrap();
    for (plane, body) in [("XY", "Base"), ("High", "Raised")] {
        h.app.run("sketch.create", json!({"plane":plane,"name":format!("{body} outline")})).unwrap();
        h.app.run("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[60,40]})).unwrap();
        h.app.run("sketch.finish", json!({})).unwrap();
        h.app.run("surface.patch", json!({"sketch":format!("{body} outline"),"body_name":body})).unwrap();
    }
    h.app.run("solid.box", json!({"corner":[20,12,0],"length":16,"width":16,"height":12,"body_name":"Block"})).unwrap();
    let way = h.app.run("sketch.create", json!({"plane":"XZ","name":"Way"})).unwrap()["sketch"].as_u64().unwrap();
    h.app.run("sketch.line", json!({"points":[[0,0],[10,-20]],"ids":["w"]})).unwrap();
    h.app.run("sketch.finish", json!({})).unwrap();
    let mut p = json!({"body":"Block","base":"Base","control":"Raised","scale":"1","tolerance":"0.01 mm","name":"Lift"});
    p.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
    h.app.run("surface.morph", p).unwrap();
    h.frames(4);
    (h, way)
}

/// The direction the morph projects along; `None` square to the base.
fn direction(h: &Harness) -> Option<Vec3> {
    match saved(h, "Lift") {
        FeatureKind::SurfaceMorph { projection: MorphProjection::Direction { dir }, .. } => Some(dir.0),
        FeatureKind::SurfaceMorph { .. } => None,
        other => panic!("morph: {other:?}"),
    }
}

/// The block's lowest corner: at x = 20 less where the morph leans it over, and on the raised
/// sheet at z = 30 or hanging under it.
fn low(h: &Harness) -> Vec3 {
    let state = h.app.session.world_state().unwrap();
    solidcraft_engine::kernel::measure(&state.body("Block").unwrap().body).unwrap().bbox.min
}

/// Along a direction shows the Direction box right under Projection and waits for its pick; OK
/// needs one and saves it. Square to the base takes both away, and they stay away.
#[test]
fn morph_projection_shows_the_direction_box_and_normal_takes_it_away() {
    let (mut h, _) = lifted(json!({}));
    edit(&mut h, "Lift");
    assert!(shown(PROJECTION) && !shown("Direction") && !shown(SAVED));
    assert_eq!(picks(&h, "Direction"), None);
    let above = below("ui.morph_scale", PROJECTION);
    choose(&mut h, PROJECTION, ALONG);
    assert!(shown("Direction") && shown(REVERSE) && !shown(SAVED));
    assert_eq!(active(&h), "Direction", "the next pick is the direction");
    assert!((below("ui.morph_scale", PROJECTION) - above).abs() < 0.5, "no row in use moves below it");
    let (row, pick) = (rect_of(&format!("dialog:row:{PROJECTION}")).unwrap(), rect_of("dialog:row:Direction").unwrap());
    assert!(pick.top() >= row.bottom() - 0.5 && pick.top() - row.bottom() < row.height(), "{pick:?} right under {row:?}");
    assert!(refusal(&h).contains("direction"), "{}", refusal(&h));

    let up = Sel::Axis { name: "Z".into(), feature: None };
    set_picks(&mut h, "Direction", vec![up.clone()]);
    ok(&mut h);
    assert_eq!(direction(&h), Some(Vec3::Z));

    // Opened again it shows the axis picked; back to Normal it is square to the base for good.
    edit(&mut h, "Lift");
    assert_eq!(picks(&h, "Direction"), Some(vec![up]));
    assert!(!shown(SAVED));
    choose(&mut h, PROJECTION, NORMAL);
    assert!(!shown("Direction") && !shown(REVERSE));
    ok(&mut h);
    assert_eq!(direction(&h), None);
    edit(&mut h, "Lift");
    assert!(!shown("Direction"));
    ok(&mut h);
    assert_eq!(direction(&h), None);
}

/// A sketch line picked for the direction gives its direction, and the block leans along it. The
/// line runs up or down as it was drawn; Reverse Direction takes the other way, and an edit keeps
/// the way saved.
#[test]
fn morph_direction_takes_a_sketch_line() {
    let (mut h, way) = lifted(json!({}));
    assert!((low(&h).x - 20.0).abs() < 1e-3, "{:?}", low(&h));
    edit(&mut h, "Lift");
    choose(&mut h, PROJECTION, ALONG);
    set_picks(&mut h, "Direction", vec![Sel::ExternalSketchCurve { sketch: way, id: "w".into() }]);
    ok(&mut h);
    let along = direction(&h).unwrap();
    let ratio = along.x / along.z;
    assert!((ratio - 0.5).abs() < 1e-9 && along.y.abs() < 1e-9, "{along:?}");
    assert!(low(&h).x < 15.0, "the block leans over: {:?}", low(&h));
    let side = low(&h).z > 29.0;

    edit(&mut h, "Lift");
    h.step(&json!({"click":{"handle":format!("dialog:{REVERSE}")}})).unwrap();
    h.frames(3);
    ok(&mut h);
    assert_eq!(direction(&h), Some(-along));
    assert_eq!(low(&h).z > 29.0, !side, "on the other side of the raised sheet: {:?}", low(&h));
    edit(&mut h, "Lift");
    ok(&mut h);
    assert_eq!(direction(&h), Some(-along));
}

/// Morphs saved by a script open showing their direction, and OK with nothing changed saves the
/// same feature. A pick is used in place of the saved direction, which stays in its row.
#[test]
fn morph_opened_and_closed_keeps_a_saved_direction() {
    let cases = [([0.0, 0.0, 1.0], false), ([0.0, 0.0, -1.0], false), ([0.0, 0.0, 2.0], true), ([0.5, 0.0, 1.0], true)];
    for (saved_direction, row) in cases {
        let (mut h, _) = lifted(json!({"projection":"direction","direction":saved_direction}));
        let before = saved(&h, "Lift");
        edit(&mut h, "Lift");
        assert!(shown("Direction"), "{saved_direction:?}");
        assert_eq!(shown(SAVED), row, "{saved_direction:?}");
        assert_eq!(picks(&h, "Direction").map(|p| p.len()), Some(usize::from(!row)), "{saved_direction:?}");
        ok(&mut h);
        assert_eq!(saved(&h, "Lift"), before, "{saved_direction:?}");
    }
    let (mut h, _) = lifted(json!({"projection":"direction","direction":[0.5, 0.0, 1.0]}));
    edit(&mut h, "Lift");
    set_picks(&mut h, "Direction", vec![Sel::Axis { name: "Z".into(), feature: None }]);
    assert!(shown(SAVED), "a pick moves no row");
    ok(&mut h);
    assert_eq!(direction(&h), Some(Vec3::Z));
}

/// Two round posts, one over the other, and their facing rims blended as the feature "Bridge"
/// with `params`.
fn posts(params: Option<Value>) -> Harness {
    let mut h = Harness::new();
    h.app.run("solid.cylinder", json!({"base":[0,0,0],"diameter":40,"height":15,"operation":"new","body_name":"Lower"})).unwrap();
    h.app.run("solid.cylinder", json!({"base":[0,0,45],"diameter":24,"height":15,"operation":"new","body_name":"Upper"})).unwrap();
    if let Some(params) = params {
        let mut p = json!({"from":{"body":"Lower","edges":[[0,20,15]]},"to":{"body":"Upper","edges":[[0,12,45]]},"name":"Bridge"});
        p.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
        h.app.run("surface.blend", p).unwrap();
    }
    h.frames(4);
    h
}

fn seam(h: &Harness, feature: &str) -> Option<[Vec3; 2]> {
    match saved(h, feature) {
        FeatureKind::SurfaceBlend { seam, .. } => seam.map(|[p, q]| [p.0, q.0]),
        other => panic!("blend: {other:?}"),
    }
}

/// Start points show once both ends close, under Stitch, without taking the next pick; a right
/// click goes past them. One point is refused, two are saved, the From one first.
#[test]
fn blend_start_points_show_for_closed_edges_and_are_saved() {
    let mut h = posts(None);
    let rims = [Vec3::new(0.0, 20.0, 15.0), Vec3::new(0.0, 12.0, 45.0)].map(|p| edge_sel(&h.app.session, p).unwrap());
    let post = face_sel(&h.app.session, Vec3::new(0.0, 12.0, 50.0)).unwrap();
    h.step(&json!({"call":"ui.start","params":{"command":"surface.blend"}})).unwrap();
    h.frames(3);
    assert_eq!(picks(&h, BLEND_START_POINTS), None);
    let [from, to] = rims;
    set_picks(&mut h, "From edges", vec![from]);
    assert_eq!(picks(&h, BLEND_START_POINTS), None, "the To edges are missing");
    let above = below("Start continuity", "Stitch to both bodies");
    let next = active(&h);
    set_picks(&mut h, "To edges", vec![to]);
    assert_eq!(picks(&h, BLEND_START_POINTS), Some(Vec::new()));
    assert_eq!(active(&h), next, "the box comes without taking the next pick");
    assert!((below("Start continuity", "Stitch to both bodies") - above).abs() < 0.5, "no row in use moves below it");
    assert!(below("Stitch to both bodies", BLEND_START_POINTS) > 0.0);
    // From the To edges, a right click asks for the Align points and the next one is OK.
    h.app.dialog.as_mut().unwrap().active = 1;
    crate::dialogs::right_click(&mut h.app);
    assert_eq!(active(&h), "Align points");
    crate::dialogs::right_click(&mut h.app);
    let d = h.app.dialog.as_mut().unwrap();
    assert!(std::mem::take(&mut d.confirm), "the start points are never asked for");

    let first = Sel::Vertex { body: String::new(), point: Vec3::new(20.0, 0.0, 15.0) };
    set_picks(&mut h, BLEND_START_POINTS, vec![first.clone()]);
    assert!(refusal(&h).contains("two start points"), "{}", refusal(&h));
    set_picks(&mut h, BLEND_START_POINTS, vec![first, post]);
    ok(&mut h);
    let name = h.app.session.doc.features.last().unwrap().name.clone();
    assert_eq!(seam(&h, &name), Some([Vec3::new(20.0, 0.0, 15.0), Vec3::new(0.0, 12.0, 50.0)]));
}

/// The box goes when an end no longer closes, unless it holds points.
#[test]
fn blend_start_points_go_with_the_closed_edges() {
    let mut h = posts(None);
    h.app.run("solid.box", json!({"corner":[60,0,0],"length":10,"width":10,"height":10,"body_name":"Box"})).unwrap();
    let pick = |h: &Harness, p: [f64; 3]| edge_sel(&h.app.session, Vec3::new(p[0], p[1], p[2])).unwrap();
    let (rim, line) = (pick(&h, [0.0, 20.0, 15.0]), pick(&h, [65.0, 0.0, 10.0]));
    let square: Vec<Sel> = [[65.0, 0.0, 10.0], [70.0, 5.0, 10.0], [65.0, 10.0, 10.0], [60.0, 5.0, 10.0]].map(|p| pick(&h, p)).into();
    h.step(&json!({"call":"ui.start","params":{"command":"surface.blend"}})).unwrap();
    h.frames(3);
    set_picks(&mut h, "From edges", vec![rim]);
    set_picks(&mut h, "To edges", square[..3].to_vec());
    assert_eq!(picks(&h, BLEND_START_POINTS), None, "three sides of the square are open");
    set_picks(&mut h, "To edges", square);
    assert_eq!(picks(&h, BLEND_START_POINTS), Some(Vec::new()), "four sides close");
    set_picks(&mut h, "To edges", vec![line]);
    assert_eq!(picks(&h, BLEND_START_POINTS), None);
    assert!(!shown(BLEND_START_POINTS));
}

/// Start points picked on closed ends stay when both ends become open edges: the box shows them
/// and OK sends them, as it does for a blend saved that way, until they are cleared.
#[test]
fn blend_start_points_picked_on_closed_ends_stay_until_cleared() {
    let mut h = posts(None);
    for (name, y) in [("Near", 0), ("Far", 20)] {
        h.app.run("solid.box", json!({"corner":[60,y,0],"length":40,"width":10,"height":10,"body_name":name})).unwrap();
    }
    let pick = |h: &Harness, p: [f64; 3]| edge_sel(&h.app.session, Vec3::new(p[0], p[1], p[2])).unwrap();
    let rims = [pick(&h, [0.0, 20.0, 15.0]), pick(&h, [0.0, 12.0, 45.0])];
    let sides = [pick(&h, [80.0, 10.0, 10.0]), pick(&h, [80.0, 20.0, 10.0])];
    h.step(&json!({"call":"ui.start","params":{"command":"surface.blend"}})).unwrap();
    h.frames(3);
    let ends = |h: &mut Harness, [from, to]: [Sel; 2]| {
        set_picks(h, "From edges", vec![from]);
        set_picks(h, "To edges", vec![to]);
    };
    let sent = |h: &Harness| apply_commands(&h.app, h.app.dialog.as_ref().unwrap()).unwrap().remove(0).1.get("seam").cloned();
    ends(&mut h, rims);
    let points = [Vec3::new(20.0, 0.0, 15.0), Vec3::new(0.0, 12.0, 45.0)].map(|point| Sel::Vertex { body: String::new(), point }).to_vec();
    set_picks(&mut h, BLEND_START_POINTS, points.clone());
    ends(&mut h, sides);
    assert!(shown(BLEND_START_POINTS), "the box in use stays");
    assert_eq!(picks(&h, BLEND_START_POINTS), Some(points));
    assert_eq!(sent(&h), Some(json!([[20.0, 0.0, 15.0], [0.0, 12.0, 45.0]])), "what the box shows is sent");
    set_picks(&mut h, BLEND_START_POINTS, Vec::new());
    assert_eq!(picks(&h, BLEND_START_POINTS), None, "cleared, it goes with the closed ends");
    assert_eq!(sent(&h), None);
}

/// A blend saved with start points opens showing them, OK with nothing changed saves the same
/// feature, and points cleared stay away.
#[test]
fn blend_opened_and_closed_keeps_its_start_points_until_they_are_cleared() {
    let points = [Vec3::new(20.0, 0.0, 15.0), Vec3::new(0.0, 12.0, 45.0)];
    let mut h = posts(Some(json!({"seam":[[20, 0, 15], [0, 12, 45]]})));
    let before = saved(&h, "Bridge");
    edit(&mut h, "Bridge");
    assert!(shown(BLEND_START_POINTS));
    assert_eq!(picks(&h, BLEND_START_POINTS), Some(points.map(|point| Sel::Vertex { body: String::new(), point }).to_vec()));
    assert!(!h.app.dialog.as_ref().unwrap().extra.contains_key("seam"));
    ok(&mut h);
    assert_eq!(saved(&h, "Bridge"), before);

    edit(&mut h, "Bridge");
    set_picks(&mut h, BLEND_START_POINTS, Vec::new());
    ok(&mut h);
    assert_eq!(seam(&h, "Bridge"), None);
    edit(&mut h, "Bridge");
    assert_eq!(picks(&h, BLEND_START_POINTS), Some(Vec::new()), "offered, and empty");
    assert!(matches!(h.app.dialog.as_ref().unwrap().kind, Kind::Surface(Surf::Blend { .. })));
    ok(&mut h);
    assert_eq!(seam(&h, "Bridge"), None);
}
