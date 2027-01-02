//! Thicken's "Varies across the surface" in its window (#34045): the switch, its two places and the
//! thickness at the end, what they send, and a saved wedge through Edit Feature, turned off too.
//!
//! The sheet: 20 x 20 on z = 0. From 2 at x = 0 to 4 at x = 20 its wall holds 20 * 20 * 3 = 1200 mm³.
use crate::dialogs::{Dialog, Kind, apply_commands};
use crate::dialogs_surface::{Surf, THICKEN_FACES};
use crate::scenario::{Harness, rect_of};
use crate::varying_places::{END_POINT, START_POINT, places};
use cad_values::Vec3;
use serde_json::{Value, json};
use solidcraft_engine::Sel;
use solidcraft_engine::geom::prelude::*;

const SWITCH: &str = "ui.varies_across_sheet";

fn harness(commands: &[(&str, Value)]) -> Harness {
    let mut h = Harness::new();
    h.app.home.open = false;
    for (command, params) in commands {
        h.app.run(command, params.clone()).unwrap();
    }
    h.app.session.selection.clear();
    h.frames(4);
    h
}

fn flat_sheet() -> Harness {
    harness(&[
        ("sketch.create", json!({"plane":"XY","name":"F"})),
        ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
        ("sketch.finish", json!({})),
        ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
        ("solid.box", json!({"corner":[40,0,0],"length":20,"width":20,"height":10,"body_name":"Block"})),
    ])
}

/// Opens the window on `picks`, at 2 mm.
fn open_on(h: &mut Harness, picks: Vec<Sel>) {
    h.app.session.selection = picks;
    h.app.start("surface.thicken");
    h.frames(2);
    *values(h).0 = "2 mm".into();
    h.frames(2);
}

fn body(name: &str) -> Sel {
    Sel::Body { name: name.into() }
}

fn dialog(h: &mut Harness) -> &mut Dialog {
    h.app.dialog.as_mut().expect("the window is open")
}

/// The open window's Thickness, its switch and its thickness at the end.
fn values(h: &mut Harness) -> (&mut String, &mut bool, &mut String) {
    match &mut dialog(h).kind {
        Kind::Surface(Surf::Thicken { thickness, varies, end, .. }) => (thickness, varies, end),
        other => panic!("{other:?}"),
    }
}

fn shown(row: &str) -> bool {
    rect_of(&format!("dialog:row:{row}")).is_some()
}

fn pick_place(h: &mut Harness, label: &str, point: Vec3) {
    let input = dialog(h).inputs.iter_mut().find(|i| i.label == label).expect("the point's box");
    input.items = vec![Sel::Vertex { body: String::new(), point }];
    h.frames(2);
}

fn click_switch(h: &mut Harness) {
    h.step(&json!({"click": {"handle": format!("dialog:{SWITCH}")}})).unwrap();
    h.frames(2);
}

/// Turns the switch on, with its two places and the thickness at the end.
fn vary(h: &mut Harness, start: Vec3, end: Vec3, size: &str) {
    click_switch(h);
    assert!(*values(h).1, "the switch is on");
    assert_eq!(crate::scenario::count_of("dialog:unplaced_picks"), Some(0.0), "a pick box no control drew");
    pick_place(h, START_POINT, start);
    pick_place(h, END_POINT, end);
    *values(h).2 = size.into();
    h.frames(2);
}

/// What OK on the open window runs: the command's own params, for a new feature or an edited one.
fn sent(h: &Harness) -> Value {
    let (command, sent) = apply_commands(&h.app, h.app.dialog.as_ref().unwrap()).unwrap().remove(0);
    if command == "timeline.redefine" { sent["params"].clone() } else { sent }
}

fn ok(h: &mut Harness) {
    h.step(&json!({"widget":"OK"})).unwrap();
    for _ in 0..200 {
        if h.app.dialog.is_none() {
            break;
        }
        h.frames(1);
    }
    assert!(h.app.dialog.is_none(), "{:?}", h.app.session.log);
}

fn saved(h: &Harness) -> Value {
    serde_json::to_value(&h.app.session.doc.features.last().unwrap().kind).unwrap()
}

fn edit_last(h: &mut Harness) {
    let name = h.app.session.doc.features.last().unwrap().name.clone();
    h.step(&json!({"call":"ui.editFeature","params":{"feature": name}})).unwrap();
    h.frames(4);
}

/// The volume of the body made last.
fn volume_is(h: &Harness, want: f64, when: &str) {
    let state = h.app.session.world_state().unwrap();
    let got = solidcraft_engine::kernel::measure(&state.bodies.last().unwrap().body).unwrap().volume;
    assert!((got - want).abs() < 1e-6 * want, "{when}: {got}, not {want}");
}

/// The volume and the centre of every solid, in the order the design has them.
fn solids(h: &Harness) -> Vec<(f64, Vec3)> {
    let state = h.app.session.world_state().unwrap();
    let measured = state.bodies.iter().filter(|b| !b.is_surface()).map(|b| solidcraft_engine::kernel::measure(&b.body).unwrap());
    measured.map(|m| (m.volume, m.centroid)).collect()
}

fn solids_are(h: &Harness, want: &[(f64, [f64; 3])], when: &str) {
    let got = solids(h);
    let same = |((volume, at), (want, [x, y, z])): (&(f64, Vec3), &(f64, [f64; 3]))| {
        (volume - want).abs() < 1e-6 * want && at.dist(Vec3::new(*x, *y, *z)) < 1e-6
    };
    assert!(got.len() == want.len() && got.iter().zip(want).all(same), "{when}: {got:?}, not {want:?}");
}

/// Whether the last feature's thickness varies as it did in `was`: its sizes and its places.
fn varies_as(h: &Harness, was: &Value) -> bool {
    let now = saved(h);
    was.get("varying").is_some() && ["thickness", "varying"].iter().all(|key| now.get(key) == was.get(key))
}

/// The open window's Direction and Operation.
fn choices(h: &mut Harness) -> (&mut bool, &mut usize) {
    match &mut dialog(h).kind {
        Kind::Surface(Surf::Thicken { symmetric, operation, .. }) => (symmetric, operation),
        other => panic!("{other:?}"),
    }
}

/// Two flat sheets side by side on z = 0, `A` at x 0 to 20 and `B` at x 20 to 40.
fn two_sheets() -> Harness {
    let mut commands = Vec::new();
    for (name, x) in [("A", 0), ("B", 20)] {
        let sketch = format!("Of{name}");
        commands.extend([
            ("sketch.create", json!({"plane":"XY","name":sketch})),
            ("sketch.rectangle.two_point", json!({"p0":[x,0],"p1":[x + 20,20]})),
            ("sketch.finish", json!({})),
            ("surface.patch", json!({"sketch":sketch,"body_name":name})),
        ]);
    }
    harness(&commands)
}

const AT_0: Vec3 = Vec3::new(0.0, 0.0, 0.0);
const AT_20: Vec3 = Vec3::new(20.0, 0.0, 0.0);

/// A wedge from 2 to 4 is made and opens as saved; OK without a change keeps it. Turned off with the
/// same Thickness it is 2 everywhere (800) and stays so: the command would keep the saved wedge for a
/// plain 2, so the window says 2 at both saved places. Changed and turned off it is 5 (2000).
#[test]
fn a_thickness_varies_and_is_turned_off_again() {
    let at = |a: &str, b: &str| json!({"sizes": [{"at": [0.0, 0.0, 0.0], "size": a}, {"at": [20.0, 0.0, 0.0], "size": b}]});
    for (thickness, volume) in [("2 mm", 800.0), ("5 mm", 2000.0)] {
        let mut h = flat_sheet();
        open_on(&mut h, vec![body("Sheet")]);
        let plain = sent(&h);
        assert_eq!(plain["thickness"], "2 mm");
        vary(&mut h, AT_0, AT_20, "4 mm");
        let mut expected = plain;
        expected["thickness"] = at("2 mm", "4 mm");
        assert_eq!(sent(&h), expected, "the rows change the thickness only");
        ok(&mut h);
        volume_is(&h, 1200.0, "from 2 to 4");
        let was = saved(&h);

        edit_last(&mut h);
        assert_eq!(crate::scenario::count_of("dialog:unplaced_picks"), Some(0.0), "a pick box no control drew");
        assert!(*values(&mut h).1 && values(&mut h).2 == "4 mm");
        assert_eq!(sent(&h)["thickness"], "2 mm", "unchanged: the saved start alone, which keeps the rest");
        ok(&mut h);
        assert_eq!(saved(&h), was, "OK without a change keeps the feature");

        edit_last(&mut h);
        click_switch(&mut h);
        assert!(!shown("ui.thickness_at_end"));
        for no_length in ["", "2 mm +"] {
            *values(&mut h).0 = no_length.into();
            h.frames(2);
            assert_eq!(sent(&h)["thickness"], no_length, "the message is about the Thickness");
        }
        *values(&mut h).0 = thickness.into();
        h.frames(2);
        assert_eq!(sent(&h)["thickness"], at(thickness, thickness));
        ok(&mut h);
        volume_is(&h, volume, thickness);
        assert!(saved(&h).get("varying").is_none());
        edit_last(&mut h);
        assert!(!*values(&mut h).1, "turned off, it stays off");
        assert_eq!(sent(&h)["thickness"], thickness);
    }
}

/// Clicked in the view, the first point is the start and the next the end, whether a surface or a
/// solid's face is thickened: the click between them does not go to the pick box left empty above.
/// One more click moves the end. The view is zoomed in on the face, as a person picks its corners: from
/// far off, the Thickness box beside the middle of the sheet lies over the corner to its right.
#[test]
fn two_clicks_in_the_view_are_the_start_and_the_end() {
    let sheet = [
        ("sketch.create", json!({"plane":"XY","name":"F"})),
        ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
        ("sketch.finish", json!({})),
        ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
    ];
    let block = [("solid.box", json!({"corner":[0,0,0],"length":20,"width":20,"height":10,"body_name":"Block"}))];
    for (commands, solid, z) in [(&sheet[..], false, 0.0), (&block[..], true, 10.0)] {
        let mut h = harness(commands);
        h.step(&json!({"call":"ui.view","params":{"view":"iso"}})).unwrap();
        (h.app.cam.target, h.app.cam.distance) = (Vec3::new(10.0, 10.0, z), 60.0);
        let top = || crate::dialogs::face_sel(&h.app.session, Vec3::new(10.0, 10.0, z)).expect("the block's top");
        let pick = if solid { top() } else { body("Sheet") };
        open_on(&mut h, vec![pick]);
        let surfaces = |h: &Harness| h.app.dialog.as_ref().unwrap().inputs[..2].iter().map(|i| i.items.clone()).collect::<Vec<_>>();
        let was = surfaces(&h);
        click_switch(&mut h);
        let corners = [Vec3::new(0.0, 0.0, z), Vec3::new(20.0, 0.0, z), Vec3::new(20.0, 20.0, z)];
        for (clicks, corner) in corners.into_iter().enumerate() {
            let world = json!({"world": [corner.x, corner.y, corner.z]});
            let [x, y] = h.at(&world).unwrap();
            let over = h.ctx.layer_id_at(egui::pos2(x as f32, y as f32)).filter(|layer| Some(*layer) != h.app.viewport.layer);
            assert_eq!(over, None, "click {clicks}: a window or a box lies over the corner at {x}, {y}");
            h.step(&json!({"click": world})).unwrap();
            h.frames(2);
            let inputs = &h.app.dialog.as_ref().unwrap().inputs;
            assert_eq!(surfaces(&h), was, "click {clicks} changes no surface: {inputs:?}");
            if clicks == 0 {
                continue;
            }
            let at = places(&h.app.session, inputs).unwrap_or_else(|| panic!("a start and an end after click {clicks}: {inputs:?}"));
            assert!(at[0].dist(corners[0]) < 1e-6 && at[1].dist(corner) < 1e-6, "click {clicks}: {at:?}");
            for tag in ["start", "end"] {
                assert!(rect_of(&format!("viewport:thickness:{tag}")).is_some(), "{tag} is marked in the view");
            }
        }
    }
}

/// The switch shows for flat surfaces and flat faces of solids, not with nothing picked or on a bent
/// surface; while it is on it stays, so that it can be turned off. A missing place is asked for.
#[test]
fn the_switch_shows_for_flat_picks_only() {
    let mut h = harness(&[
        ("sketch.create", json!({"plane":"XY","name":"S"})),
        ("sketch.line", json!({"points":[[0,0],[20,0],[20,20]],"ids":["l0","l1"]})),
        ("sketch.finish", json!({})),
        ("surface.extrude", json!({"sketch":"S","curves":["l0","l1"],"distance":10,"body_name":"L"})),
    ]);
    h.app.start("surface.thicken");
    h.frames(2);
    assert!(!shown(SWITCH), "nothing picked");
    h.app.dialog = None;
    open_on(&mut h, vec![body("L")]);
    assert!(!shown(SWITCH), "two walls square to each other");
    *values(&mut h).1 = true;
    h.frames(2);
    assert!(shown(SWITCH), "on, it stays to be turned off");

    let mut h = flat_sheet();
    open_on(&mut h, vec![body("Sheet")]);
    assert!(shown(SWITCH));
    click_switch(&mut h);
    assert!(shown("ui.thickness_at_end"));
    assert!(apply_commands(&h.app, h.app.dialog.as_ref().unwrap()).is_err(), "no places picked yet");
    h.app.dialog = None;
    let top = crate::dialogs::face_sel(&h.app.session, Vec3::new(50.0, 10.0, 10.0)).expect("the block's top");
    open_on(&mut h, vec![top]);
    assert!(dialog(&mut h).inputs.iter().any(|i| i.label == THICKEN_FACES && i.items.len() == 1));
    assert!(shown(SWITCH), "a flat face of a solid");
}

/// In a part moved and turned, the places are picked and shown where the model is.
#[test]
fn the_places_are_where_a_moved_part_is() {
    // The part's (x, y, z) is shown at (z + 20, y + 30, 40 - x).
    let (start, end) = (Vec3::new(20.0, 30.0, 40.0), Vec3::new(20.0, 30.0, 20.0));
    let mut h = harness(&[
        ("component.create", json!({"name":"Part","grounded":false})),
        ("sketch.create", json!({"plane":"XY","name":"F"})),
        ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
        ("sketch.finish", json!({})),
        ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
        ("occurrence.move", json!({"occurrence":"Part:1","translate":[20,30,40],"axis":[0,1,0],"angle":"90 deg"})),
    ]);
    let sheet = h.app.session.world_state().unwrap().bodies[0].name.clone();
    open_on(&mut h, vec![body(&sheet)]);
    vary(&mut h, start, end, "4 mm");
    ok(&mut h);
    volume_is(&h, 1200.0, "from 2 to 4");
    edit_last(&mut h);
    let d = h.app.dialog.as_ref().unwrap();
    let at = places(&h.app.session, &d.inputs).expect("two places");
    assert!(at[0].dist(start) < 1e-6 && at[1].dist(end) < 1e-6, "{at:?}");
    assert_eq!(sent(&h)["thickness"], "2 mm");
    ok(&mut h);
    volume_is(&h, 1200.0, "OK without a change");
}

/// The feature is in the root and the sheet in a part moved and turned, so the places, kept in the
/// sheet's own frame, are not where the feature's own frame has them. Edit Feature shows them on the
/// model, and a new thickness at the end leaves them there.
///
/// In the part t = 2 + 0.1 x, then 2 + 0.2 x: 20 * (40 + 20) = 1200 and 20 * (40 + 40) = 1600. The
/// second's centre is at x = 20 * (400 + 1600 / 3) / 1600 = 35 / 3, y = 10 and
/// z = 20 * (6^3 - 2^3) / (3 * 0.2) / 2 / 1600 = 13 / 6, shown at (z + 20, y + 30, 40 - x).
#[test]
fn a_thicken_in_the_root_shows_its_places_on_the_moved_sheet() {
    let (start, end) = (Vec3::new(20.0, 30.0, 40.0), Vec3::new(20.0, 30.0, 20.0));
    let mut h = harness(&[
        ("component.create", json!({"name":"Part","grounded":false})),
        ("sketch.create", json!({"plane":"XY","name":"F"})),
        ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
        ("sketch.finish", json!({})),
        ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
        ("component.activate", json!({"component":"root"})),
        ("occurrence.move", json!({"occurrence":"Part:1","translate":[20,30,40],"axis":[0,1,0],"angle":"90 deg"})),
    ]);
    let sheet = h.app.session.world_state().unwrap().bodies[0].name.clone();
    open_on(&mut h, vec![body(&sheet)]);
    vary(&mut h, start, end, "4 mm");
    ok(&mut h);
    assert_eq!(h.app.session.doc.features.last().unwrap().component, 0, "the Thicken is in the root");
    let volumes = |h: &Harness| solids(h).iter().map(|(volume, _)| *volume).collect::<Vec<_>>();
    assert!(matches!(volumes(&h)[..], [v] if (v - 1200.0).abs() < 1e-3), "{:?}", volumes(&h));

    edit_last(&mut h);
    let at = places(&h.app.session, &h.app.dialog.as_ref().unwrap().inputs).expect("two places");
    assert!(at[0].dist(start) < 1e-6 && at[1].dist(end) < 1e-6, "{at:?}");
    *values(&mut h).2 = "6 mm".into();
    h.frames(2);
    ok(&mut h);
    solids_are(&h, &[(1600.0, [20.0 + 13.0 / 6.0, 40.0, 40.0 - 35.0 / 3.0])], "6 at the end");
}

/// In an inch design a thickness saved as a formula with no unit, `1/4` or a parameter that is a
/// plain number, is in inches. The window holds it as `(1/4) * 1 in`, and the command keeps a saved
/// thickness that varies only for the text it has saved: OK without a change, and with only the
/// Direction changed, leaves the wedge. From 1/4 in to 1/2 in over 20 x 20 mm it holds
/// 400 * (6.35 + 12.7) / 2 = 3810 mm³, half each way too, where its middle is at z = 0.
#[test]
fn a_start_with_no_unit_in_an_inch_design_keeps_the_saved_feature() {
    let sizes = |start: &str| json!({"sizes": [{"at": [0, 0, 0], "size": start}, {"at": [20, 0, 0], "size": "1/2"}]});
    for start in ["1/4", "1/8 + 1/8", "n"] {
        let mut h = harness(&[
            ("document.units", json!({"units":"in"})),
            ("parameters.add", json!({"name":"n","expression":"0.25","unit":""})),
            ("sketch.create", json!({"plane":"XY","name":"F"})),
            ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
            ("sketch.finish", json!({})),
            ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
            ("surface.thicken", json!({"bodies":["Sheet"],"thickness":sizes(start)})),
        ]);
        volume_is(&h, 3810.0, start);
        let was = saved(&h);
        edit_last(&mut h);
        assert!(*values(&mut h).1, "{start}: the switch is on");
        assert_eq!(sent(&h)["thickness"], start, "unchanged, it goes as it is saved");
        ok(&mut h);
        assert_eq!(saved(&h), was, "{start}: OK without a change keeps the feature");

        edit_last(&mut h);
        *choices(&mut h).0 = true;
        h.frames(2);
        ok(&mut h);
        assert!(varies_as(&h, &was), "{start}: {:?}", saved(&h));
        volume_is(&h, 3810.0, "half each way");
        let (_, centre) = *solids(&h).last().unwrap();
        assert!(centre.z.abs() < 1e-6, "{start}: {centre:?}");
    }
}

/// Only the Direction or only the Operation changed: the thickness goes on varying. The wedge from 2
/// to 4 holds 1200 with its centre at x = 20 * (400 + 800 / 3) / 1200 = 100 / 9. Half each way it is
/// at z = 0. Joined to a block of 20 x 20 x 10 below the sheet it makes one body of 4000 + 1200.
#[test]
fn another_direction_or_operation_leaves_the_thickness_varying() {
    for join in [false, true] {
        let mut h = harness(&[
            ("solid.box", json!({"corner":[0,0,-10],"length":20,"width":20,"height":10,"body_name":"Block"})),
            ("sketch.create", json!({"plane":"XY","name":"F"})),
            ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,20]})),
            ("sketch.finish", json!({})),
            ("surface.patch", json!({"sketch":"F","body_name":"Sheet"})),
        ]);
        open_on(&mut h, vec![body("Sheet")]);
        vary(&mut h, AT_0, AT_20, "4 mm");
        ok(&mut h);
        let was = saved(&h);
        edit_last(&mut h);
        let (symmetric, operation) = choices(&mut h);
        if join {
            *operation = 1;
        } else {
            *symmetric = true;
        }
        h.frames(2);
        ok(&mut h);
        assert!(varies_as(&h, &was), "{:?}", saved(&h));
        if join {
            let volumes: Vec<f64> = solids(&h).iter().map(|(volume, _)| *volume).collect();
            assert!(matches!(volumes[..], [v] if (v - 5200.0).abs() < 1e-3), "{volumes:?}");
        } else {
            solids_are(&h, &[(4000.0, [10.0, 10.0, -5.0]), (1200.0, [100.0 / 9.0, 10.0, 0.0])], "half each way");
        }
    }
}

/// Another surface picked in an edit: the places stay where they are shown, x = 0 and x = 20, and the
/// thickness goes on past them, 4 to 6 over `B`: 20 * 20 * 5 = 2000.
#[test]
fn another_surface_takes_the_thickness_at_the_same_places() {
    let mut h = two_sheets();
    open_on(&mut h, vec![body("A")]);
    vary(&mut h, AT_0, AT_20, "4 mm");
    ok(&mut h);
    volume_is(&h, 1200.0, "on A");
    edit_last(&mut h);
    dialog(&mut h).inputs[0].items = vec![body("B")];
    h.frames(2);
    ok(&mut h);
    volume_is(&h, 2000.0, "on B");
    assert_eq!(solids(&h).len(), 1);
    edit_last(&mut h);
    let at = places(&h.app.session, &h.app.dialog.as_ref().unwrap().inputs).expect("two places");
    assert!(at[0].dist(AT_0) < 1e-6 && at[1].dist(AT_20) < 1e-6, "{at:?}");
}

/// Two surfaces at once: 2 to 4 over `A` and on to 6 over `B` is 1200 and 2000. With 6 at the end it
/// is 2 to 6 and 6 to 10: 1600 and 3200.
#[test]
fn two_surfaces_take_one_varying_thickness() {
    let volumes = |h: &Harness, want: [f64; 2]| {
        let got = solids(h);
        assert!(got.len() == 2 && got.iter().zip(want).all(|((got, _), want)| (got - want).abs() < 1e-3), "{got:?}, not {want:?}");
    };
    let mut h = two_sheets();
    open_on(&mut h, vec![body("A"), body("B")]);
    vary(&mut h, AT_0, AT_20, "4 mm");
    ok(&mut h);
    volumes(&h, [1200.0, 2000.0]);
    let was = saved(&h);
    edit_last(&mut h);
    ok(&mut h);
    assert_eq!(saved(&h), was, "OK without a change keeps the feature");
    edit_last(&mut h);
    *values(&mut h).2 = "6 mm".into();
    h.frames(2);
    ok(&mut h);
    volumes(&h, [1600.0, 3200.0]);
}

/// A parameter and a formula as the sizes stay so: from `w` to `2 * w` is 400 * 1.5 * w, 1800 for
/// w = 3 mm and 1200 once w is 2 mm, also after an edit.
#[test]
fn a_parameter_and_a_formula_stay_the_sizes() {
    let mut h = flat_sheet();
    h.app.run("parameters.add", json!({"name":"w","expression":"3 mm"})).unwrap();
    open_on(&mut h, vec![body("Sheet")]);
    *values(&mut h).0 = "w".into();
    vary(&mut h, AT_0, AT_20, "2 * w");
    ok(&mut h);
    volume_is(&h, 1800.0, "w = 3 mm");
    let was = saved(&h);
    edit_last(&mut h);
    let (thickness, varies, end) = values(&mut h);
    assert_eq!((thickness.as_str(), *varies, end.as_str()), ("w", true, "2 * w"));
    ok(&mut h);
    assert_eq!(saved(&h), was, "OK without a change keeps the feature");
    h.app.run("parameters.change", json!({"name":"w","expression":"2 mm"})).unwrap();
    volume_is(&h, 1200.0, "w = 2 mm");
}

/// Faces that lie on one plane but face opposite ways, and faces of one solid on two planes, would be
/// one wall that no single slope gives: the command refuses them, so the switch does not show. Each of
/// the faces alone has it. The solid is a step: its tread at z = 10 faces up, and on the other side of
/// the riser it hangs over, with its underside at z = 10 facing down.
#[test]
fn faces_turned_opposite_ways_have_no_switch() {
    let mut h = harness(&[
        ("solid.box", json!({"corner":[0,0,0],"length":20,"width":20,"height":10,"body_name":"Step"})),
        ("solid.box", json!({"corner":[20,0,0],"length":10,"width":20,"height":20,"operation":"join","targets":["Step"]})),
        ("solid.box", json!({"corner":[30,0,10],"length":20,"width":20,"height":10,"operation":"join","targets":["Step"]})),
    ]);
    let faces = [Vec3::new(10.0, 10.0, 10.0), Vec3::new(40.0, 10.0, 10.0), Vec3::new(40.0, 10.0, 20.0)];
    let [tread, under, top] = faces.map(|at| crate::dialogs::face_sel(&h.app.session, at).expect("a face of the step"));
    for (picks, shows) in [(vec![tread.clone()], true), (vec![under.clone()], true), (vec![tread.clone(), under], false), (vec![tread, top], false)] {
        h.app.dialog = None;
        open_on(&mut h, picks.clone());
        assert_eq!(shown(SWITCH), shows, "{picks:?}");
    }

    // The same two faces as one surface.
    h.app.dialog = None;
    h.app.run("surface.offset", json!({"faces":[[10,10,10],[40,10,10]],"distance":0,"body_name":"Both"})).unwrap();
    h.frames(4);
    let both = json!({"sizes": [{"at": [0, 0, 10], "size": "2 mm"}, {"at": [20, 0, 10], "size": "4 mm"}]});
    let refused = h.app.run("surface.thicken", json!({"bodies":["Both"],"thickness":both})).unwrap_err().to_string();
    assert!(refused.contains("opposite ways"), "{refused}");
    open_on(&mut h, vec![body("Both")]);
    assert!(!shown(SWITCH), "one surface of two faces turned opposite ways");
}

/// A curved surface picked while the switch is on: the command refuses it, its message shows, and OK
/// is off. With the flat one picked again OK is back.
#[test]
fn ok_is_off_for_a_curved_surface_with_the_switch_on() {
    let mut h = flat_sheet();
    h.app.run("sketch.create", json!({"plane":"XY","name":"Bend"})).unwrap();
    let made = h.app.run("sketch.arc.three_point", json!({"start":[0,40],"through":[10,50],"end":[20,40]})).unwrap();
    let arc = made["created"]["curves"][0].as_str().unwrap().to_string();
    h.app.run("sketch.finish", json!({})).unwrap();
    h.app.run("surface.extrude", json!({"sketch":"Bend","curves":[arc],"distance":10,"body_name":"Bent"})).unwrap();
    h.app.session.selection.clear();
    h.frames(4);
    open_on(&mut h, vec![body("Sheet")]);
    vary(&mut h, AT_0, AT_20, "4 mm");
    let previewed = |h: &mut Harness, refused: bool| {
        for _ in 0..2000 {
            h.frames(2);
            if !h.app.preview.busy && h.app.preview.error.is_some() == refused && (refused || h.app.preview.active) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (h.app.preview.error.clone(), h.app.viewport.corner_ok)
    };
    assert_eq!(previewed(&mut h, false), (None, true));
    dialog(&mut h).inputs[0].items = vec![body("Bent")];
    let (why, can) = previewed(&mut h, true);
    assert!(why.as_ref().is_some_and(|why| why.contains("a curved face")) && !can, "{why:?}, OK {can}");
    dialog(&mut h).inputs[0].items = vec![body("Sheet")];
    assert_eq!(previewed(&mut h, false), (None, true));
}

/// A new window with remembered values has the last Thickness, and not the places it varied between.
#[test]
fn the_places_are_not_remembered() {
    let mut h = flat_sheet();
    h.app.preferences.remember_dialog_values = true;
    open_on(&mut h, vec![body("Sheet")]);
    *values(&mut h).0 = "1 mm".into();
    vary(&mut h, AT_0, AT_20, "3 mm");
    ok(&mut h);
    h.app.session.selection = vec![body("Sheet")];
    h.app.start("surface.thicken");
    h.frames(2);
    let (thickness, varies, end) = values(&mut h);
    assert_eq!((thickness.as_str(), *varies, end.as_str()), ("1 mm", false, ""));
}

/// Every size the window holds is a length in the design's unit, the saved copies too; an empty
/// thickness at the end is none.
#[test]
fn the_sizes_are_lengths_and_an_empty_end_is_not() {
    let count = |h: &Harness| {
        let mut kind = h.app.dialog.as_ref().unwrap().kind.clone();
        crate::length_input::fields(&h.app.session.doc, &mut kind).len()
    };
    let mut h = flat_sheet();
    open_on(&mut h, vec![body("Sheet")]);
    vary(&mut h, AT_0, AT_20, "");
    assert_eq!(count(&h), 1);
    *values(&mut h).2 = "4 mm".into();
    h.frames(2);
    assert_eq!(count(&h), 2);
    ok(&mut h);
    edit_last(&mut h);
    assert_eq!(count(&h), 4);
}
