//! Untrims of several faces saved by SolidCraft 0.81.0, the release before their copies were named by
//! pick (`untrim_names_by_pick.rs`). What each test expects is what 0.81.0 itself gives for the same
//! commands on the same file, unless it says otherwise.

use super::*;

/// A copy's name and the low corner of its box, in whole mm.
type Copy = (&'static str, i64, i64, i64);

fn opened(file: &str) -> Session {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures").join(file);
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    assert_eq!(s.settle_recheck(true), Vec::<String>::new());
    assert!(!s.is_dirty());
    assert_eq!(marked(&s), Vec::<&str>::new());
    s
}

/// The copies, in the order of the model: every body but those they are of.
fn copies(s: &Session) -> Vec<(String, i64, i64, i64)> {
    let sources = ["All", "Gap", "Mix", "Sheet", "Left", "Next", "FloorLeft", "FloorNext"];
    let state = s.world_state().unwrap();
    let bodies = state.bodies.iter().filter(|b| !sources.contains(&b.name.as_str()));
    let low = |b: &solidcraft_doc::ModelBody| b.body.exact_bounds().unwrap().min;
    bodies.map(|b| (b.name.clone(), low(b).x.round() as i64, low(b).y.round() as i64, low(b).z.round() as i64)).collect()
}

fn are(want: &[&[Copy]]) -> Vec<(String, i64, i64, i64)> {
    want.iter().flat_map(|group| group.iter()).map(|(name, x, y, z)| (name.to_string(), *x, *y, *z)).collect()
}

fn marked(s: &Session) -> Vec<&str> {
    s.doc.features.iter().filter(|f| f.names_by_pick).map(|f| f.name.as_str()).collect()
}

fn failing(s: &Session) -> Vec<String> {
    s.model.results.iter().filter_map(|r| r.error.clone()).collect()
}

/// The design saved as text and opened again, built from nothing.
fn rebuilt(s: &Session) -> Session {
    Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap())
}

/// The picks of the three tops of the stair `body` along the line y = `y`.
fn tops(body: &str, y: i64) -> Vec<Value> {
    [(5, 10), (15, 10), (25, 20)].iter().map(|(x, z)| json!({"body": body, "point": [x, y + 5, z]})).collect()
}

fn redefined(feature: &str, faces: &[Value], in_place: bool, name: Option<&str>) -> (&'static str, Value) {
    let mut params = json!({"faces": faces, "outer": true, "in_place": in_place});
    if let Some(name) = name {
        params["body_name"] = json!(name);
    }
    ("timeline.redefine", json!({"feature": feature, "command": "surface.untrim", "params": params}))
}

fn full(feature: &str) -> (&'static str, Value) {
    ("timeline.edit", json!({"feature": feature, "set": {"full": true}}))
}

fn set(name: &str, value: &str) -> (&'static str, Value) {
    ("parameters.change", json!({"name": name, "expression": value}))
}

/// Closes the block `Left` or `Next` again, so that its top is copied out.
fn close(block: &str) -> (&'static str, Value) {
    ("timeline.suppress", json!({"feature": format!("Open{block}"), "suppressed": true}))
}

const ALL: &[Copy] = &[("Full", 0, 0, 10), ("Full (2)", 10, 0, 10), ("Full (3)", 20, 0, 27)];
const GAP: &[Copy] = &[("Gone", 0, 40, 10), ("Gone (2)", 20, 40, 27)];
const GAP_PARTED: &[Copy] = &[("Gone", 0, 40, 10), ("Gone (2)", 10, 40, 17), ("Gone (3)", 20, 40, 20)];
const MIX: &[Copy] = &[("Part", 0, 80, 10), ("Part (2)", 10, 80, 17), ("Part (3)", 20, 80, 20)];

/// `untrim-several-0.81.0.sc` holds four Untrims of several faces:
/// - `AllTops`, the three tops of the stair `All`, each with a copy, and a step that lifts `Full (3)`;
/// - `GapTops`, those of `Gap`, of which the first two are one face since (`alongGap` is 5 mm), and a
///   step that lifts `Gone (2)`, the copy of the third;
/// - `MixTops`, a sheet untrimmed in place and the three tops of `Mix`, and a step that lifts `Part (2)`;
/// - `FlatTops`, the tops of two blocks opened at their floors, both untrimmed in place: no copy yet.
///
/// It opens as saved, without a mark, and is the same built from nothing. The first command that changes
/// it marks `AllTops` alone, no name changes, and undo takes the mark back.
#[test]
fn a_design_of_0_81_0_opens_as_saved_and_keeps_its_names() {
    let mut s = opened("untrim-several-0.81.0.sc");
    let saved = are(&[ALL, GAP, MIX]);
    assert_eq!(copies(&s), saved);
    assert_eq!(copies(&rebuilt(&s)), saved);
    run(&mut s, "parameters.add", json!({"name": "spare", "expression": "1 mm"}));
    assert_eq!(marked(&s), ["AllTops"]);
    for s in [&s, &rebuilt(&s)] {
        assert_eq!((copies(s), failing(s)), (saved.clone(), Vec::new()));
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((copies(&s), marked(&s)), (saved, Vec::new()));
}

/// Edits of the same design, each on a copy just opened, give what they give in 0.81.0: where a copy is
/// missing, or a face is untrimmed in place, the others are counted, and the steps on them go by the
/// names. Each is the same built from nothing, and one undo for each command brings the saved design back.
#[test]
fn edits_of_a_design_of_0_81_0_give_what_they_gave_there() {
    let on_sheet = json!({"body": "Sheet", "point": [102, 82, 0]});
    let mixed = [vec![on_sheet], tops("Mix", 80)].concat();
    let gap = tops("Gap", 40);
    let paste = [("timeline.copy", json!({"features": ["GapTops"]})), ("timeline.paste", json!({})), set("alongGap", "0 mm")];
    let pasted: &[Copy] = &[("Body1", 0, 40, 10), ("Gone (2)(2)", 10, 40, 10), ("Gone (3)(2)", 20, 40, 20)];
    let cases: Vec<(&str, Vec<(&str, Value)>, Vec<&[Copy]>)> = vec![
        ("the faces parted again", vec![set("alongGap", "0 mm")], vec![ALL, GAP_PARTED, MIX]),
        ("an option, then parted", vec![full("GapTops"), set("alongGap", "0 mm")], vec![ALL, GAP_PARTED, MIX]),
        ("OK with nothing changed", vec![redefined("GapTops", &gap, false, None)], vec![ALL, GAP, MIX]),
        ("the same with the name", vec![redefined("GapTops", &gap, false, Some("Gone"))], vec![ALL, GAP, MIX]),
        ("the lost face off", vec![redefined("GapTops", &[gap[0].clone(), gap[2].clone()], false, None)], vec![ALL, GAP, MIX]),
        (
            "a face added",
            vec![redefined("GapTops", &[gap.clone(), vec![tops("All", 0)[2].clone()]].concat(), false, None)],
            vec![ALL, GAP, &[("Gone (3)", 20, 0, 20)], MIX],
        ),
        ("pasted, then parted", paste.to_vec(), vec![ALL, GAP_PARTED, MIX, pasted]),
        ("OK, every copy there", vec![redefined("AllTops", &tops("All", 0), false, None)], vec![ALL, GAP, MIX]),
        ("an option, every copy there", vec![full("AllTops")], vec![ALL, GAP, MIX]),
        ("in place and copied, OK", vec![redefined("MixTops", &mixed, true, None)], vec![ALL, GAP, MIX]),
        ("the same with its name", vec![redefined("MixTops", &mixed, true, Some("Part"))], vec![ALL, GAP, MIX]),
        ("in place and copied, an option", vec![full("MixTops")], vec![ALL, GAP, MIX]),
        ("in place and copied, two joined", vec![set("alongMix", "5 mm")], vec![ALL, GAP, &[("Part", 0, 80, 10), ("Part (2)", 20, 80, 27)]]),
        ("a first copy", vec![close("Left")], vec![ALL, GAP, MIX, &[("Flat", 0, 120, 10)]]),
        ("a first copy of the second", vec![close("Next")], vec![ALL, GAP, MIX, &[("Flat", 20, 120, 10)]]),
        ("both, the first first", vec![close("Left"), close("Next")], vec![ALL, GAP, MIX, &[("Flat", 0, 120, 10), ("Flat (2)", 20, 120, 10)]]),
        ("both, the second first", vec![close("Next"), close("Left")], vec![ALL, GAP, MIX, &[("Flat", 0, 120, 10), ("Flat (2)", 20, 120, 10)]]),
    ];
    let saved = are(&[ALL, GAP, MIX]);
    for (what, commands, want) in cases {
        let mut s = opened("untrim-several-0.81.0.sc");
        for (command, params) in &commands {
            run(&mut s, command, params.clone());
        }
        for s in [&s, &rebuilt(&s)] {
            assert_eq!((copies(s), failing(s)), (are(&want), Vec::new()), "{what}");
        }
        for _ in commands.iter().filter(|(command, _)| *command != "timeline.copy") {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(copies(&s), saved, "{what}");
    }
}

/// Where each face has its copy, the first edit names them by pick, as it does the bodies of an older
/// Extrude. What differs from 0.81.0 from then on: a copy that goes leaves the others their names, where
/// there `Full (3)` became `Full (2)` and the step on it failed, and a name goes along with its face when
/// the faces are put in another order, where there it stayed at its place in the list.
#[test]
fn copies_all_there_in_a_design_of_0_81_0_are_named_by_pick_from_the_first_edit() {
    let back: Vec<Value> = tops("All", 0).into_iter().rev().collect();
    let joined: &[Copy] = &[("Full", 0, 0, 10), ("Full (3)", 20, 0, 27)];
    let turned: &[Copy] = &[("Full (3)", 20, 0, 27), ("Full (2)", 10, 0, 10), ("Full", 0, 0, 10)];
    for ((command, params), want) in [(set("alongAll", "5 mm"), joined), (redefined("AllTops", &back, false, None), turned)] {
        let mut s = opened("untrim-several-0.81.0.sc");
        run(&mut s, command, params);
        let sorted = |mut copies: Vec<(String, i64, i64, i64)>| {
            copies.sort();
            copies
        };
        for s in [&s, &rebuilt(&s)] {
            assert_eq!((sorted(copies(s)), failing(s)), (sorted(are(&[want, GAP, MIX])), Vec::new()));
        }
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(copies(&s), are(&[ALL, GAP, MIX]));
    }
}

/// `untrim-several-rows-0.81.0.sc` holds `AllTops` and `GapTops` as above in a design with two
/// configurations: in `One` the faces are as above, and in `Two` those of `All` are joined and those of
/// `Gap` parted. Neither is marked by a command, as the other row may count on the names it has there,
/// and both rows give what they give in 0.81.0, the step that fails in `Two` too.
#[test]
fn configurations_of_0_81_0_keep_their_names_in_each_row() {
    let mut s = opened("untrim-several-rows-0.81.0.sc");
    let two: &[Copy] = &[("Full", 0, 0, 10), ("Full (2)", 20, 0, 20)];
    for _ in 0..2 {
        run(&mut s, "config.activate", json!({"row": "Two"}));
        assert_eq!(copies(&s), are(&[two, GAP_PARTED]));
        assert_eq!(failing(&s), ["unknown body `Full (3)`"]);
        run(&mut s, "config.activate", json!({"row": "One"}));
        assert_eq!((copies(&s), failing(&s)), (are(&[ALL, GAP]), Vec::new()));
        assert_eq!(marked(&s), Vec::<&str>::new());
    }
}

/// `untrim-several-part-0.81.0.sc` holds the same two in a component, without the step on `Full (3)`.
#[test]
fn a_component_of_0_81_0_keeps_its_names() {
    let all: &[Copy] = &[("Full", 0, 0, 10), ("Full (2)", 10, 0, 10), ("Full (3)", 20, 0, 20)];
    for commands in [vec![set("alongGap", "0 mm")], vec![full("GapTops"), set("alongGap", "0 mm")]] {
        let mut s = opened("untrim-several-part-0.81.0.sc");
        assert_eq!(copies(&s), are(&[all, GAP]));
        for (command, params) in commands {
            run(&mut s, command, params);
        }
        for s in [&s, &rebuilt(&s)] {
            assert_eq!((copies(s), failing(s)), (are(&[all, GAP_PARTED]), Vec::new()));
        }
    }
}
