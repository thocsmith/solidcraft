//! An Untrim of several faces names each copy by its pick (#42077), as an Extrude does its bodies
//! (`bodies_by_pick_saved.rs`): a face that gives no copy leaves the others their names.

use super::*;

/// The sheets along the line y = `y`, the copies an Untrim makes among them, each with where it starts
/// along x and its lowest point, in the order of their places along x.
fn sheets(s: &Session, y: f64) -> Vec<(String, f64, f64)> {
    let round = |v: f64| (v * 1e3).round() / 1e3;
    let state = s.model.state();
    let sources = ["Sheet", "Block", "Floor"];
    let sheets = state.bodies.iter().filter(|b| b.body.is_surface() && !sources.contains(&b.name.as_str()));
    let lows = sheets.map(|b| (b.name.clone(), b.body.exact_bounds().unwrap().min));
    let mut found: Vec<_> = lows.filter(|(_, low)| round(low.y) == y).map(|(name, low)| (name, round(low.x), round(low.z))).collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

fn copies(s: &Session) -> Vec<(String, f64, f64)> {
    sheets(s, 0.0)
}

fn are(want: &[(&str, f64, f64)]) -> Vec<(String, f64, f64)> {
    want.iter().map(|(name, x, z)| (name.to_string(), *x, *z)).collect()
}

fn untrim(s: &Session) -> &solidcraft_doc::Feature {
    s.doc.find_feature("Tops").unwrap()
}

fn failing(s: &Session) -> Vec<String> {
    s.model.results.iter().filter_map(|r| r.error.clone()).collect()
}

fn reopened(s: &Session) -> Session {
    Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap())
}

fn move_groove(s: &mut Session, along: &str) {
    run(s, "parameters.change", json!({"name": "along", "expression": along}));
}

/// A stair along x, 10 wide: a step 20 long and 10 high and one 10 long and 20 high, with a groove 1
/// wide across the lower one from x = 9 to 10. The groove starts `along` along y: at 0 mm it parts the
/// lower top in two faces, and at 5 mm it ends halfway and they are one.
fn stair() -> Session {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "along", "expression": "0 mm"}));
    for (x, length, height, name) in [(0, 20, 10, "Stair"), (20, 10, 20, "High")] {
        run(&mut s, "solid.box", json!({"corner": [x, 0, 0], "length": length, "width": 10, "height": height, "body_name": name}));
    }
    run(&mut s, "solid.combine", json!({"target": "Stair", "tools": ["High"], "operation": "join"}));
    let groove = json!({"corner": [9, "along", 8], "length": 1, "width": 10, "height": 5, "operation": "cut", "targets": ["Stair"]});
    run(&mut s, "solid.box", groove);
    s
}

/// The picks of the stair's three tops, and of the top of the block `Far` at x = 40, 5 high.
fn top(k: usize) -> Value {
    let (body, x, z) = [("Stair", 5, 10.0), ("Stair", 15, 10.0), ("Stair", 25, 20.0), ("Far", 45, 5.0)][k];
    json!({"body": body, "point": [x, 5, z]})
}

/// Where the copy of [`top`] `k` starts along x.
const ALONG_X: [f64; 4] = [0.0, 10.0, 20.0, 40.0];

fn tops(picks: &[usize]) -> Vec<Value> {
    picks.iter().map(|k| top(*k)).collect()
}

/// A square sheet, `Sheet`, at x = 100.
fn add_sheet(s: &mut Session) {
    run(s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(s, "sketch.rectangle.two_point", json!({"p0": [100, 0], "p1": [120, 20]}));
    run(s, "sketch.finish", json!({}));
    run(s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
}

fn on_sheet() -> Value {
    json!({"body": "Sheet", "point": [102, 2, 0]})
}

/// The stair's second top becomes one with the first: the copy of the third stays `Top (3)`, lifted by
/// the Move on it, and its pattern and a new name stay on it. The same in the design opened again, and
/// with all three there again. Undo takes each step back.
#[test]
fn a_face_that_joins_another_leaves_the_later_copies_their_names() {
    let mut s = stair();
    run(&mut s, "surface.untrim", json!({"faces": tops(&[0, 1, 2]), "outer": true, "body_name": "Top", "name": "Tops"}));
    run(&mut s, "solid.move", json!({"bodies": ["Top (3)"], "translate": [0, 0, 7], "name": "Lift"}));
    run(&mut s, "solid.pattern.rectangular", json!({"bodies": ["Top (3)"], "dir1": [0, 1, 0], "count1": 2, "spacing1": 25, "name": "Row"}));
    let in_row = |s: &Session| -> Vec<(f64, f64)> { sheets(s, 25.0).into_iter().map(|(_, x, z)| (x, z)).collect() };
    let three = are(&[("Top", 0.0, 10.0), ("Top (2)", 10.0, 10.0), ("Top (3)", 20.0, 27.0)]);
    let two = are(&[("Top", 0.0, 10.0), ("Top (3)", 20.0, 27.0)]);
    assert_eq!(copies(&s), three);
    move_groove(&mut s, "5 mm");
    for s in [&s, &reopened(&s)] {
        assert_eq!(copies(s), two);
        assert_eq!(in_row(s), [(20.0, 27.0)]);
        assert_eq!(failing(s), Vec::<String>::new());
    }
    run(&mut s, "body.rename", json!({"body": "Top (3)", "name": "Last"}));
    assert_eq!(copies(&s), are(&[("Top", 0.0, 10.0), ("Last", 20.0, 27.0)]));
    move_groove(&mut s, "0 mm");
    for s in [&s, &reopened(&s)] {
        assert_eq!(copies(s), are(&[("Top", 0.0, 10.0), ("Top (2)", 10.0, 10.0), ("Last", 20.0, 27.0)]));
    }
    for want in [&are(&[("Top", 0.0, 10.0), ("Last", 20.0, 27.0)]), &two, &three] {
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(&copies(&s), want);
    }
}

/// With a sheet untrimmed where it is before the three copies: the names given are the copies', and
/// they stay with them as above.
#[test]
fn a_sheet_untrimmed_in_place_takes_none_of_the_copies_names() {
    let mut s = stair();
    add_sheet(&mut s);
    let faces = |picks: &[usize]| [vec![on_sheet()], tops(picks)].concat();
    let params = json!({"faces": faces(&[0, 1, 2]), "outer": true, "in_place": true, "body_names": ["A", "B", "C"], "name": "Tops"});
    run(&mut s, "surface.untrim", params);
    let three = are(&[("A", 0.0, 10.0), ("B", 10.0, 10.0), ("C", 20.0, 20.0)]);
    for s in [&s, &reopened(&s)] {
        assert_eq!(copies(s), three);
        assert_eq!(untrim(s).body_names, ["", "A", "B", "C"]);
    }
    move_groove(&mut s, "5 mm");
    for s in [&s, &reopened(&s)] {
        assert_eq!(copies(s), are(&[("A", 0.0, 10.0), ("C", 20.0, 20.0)]));
    }
    move_groove(&mut s, "0 mm");
    assert_eq!(copies(&s), three);
    // Names given with an edit are those of its copies too.
    let params = json!({"faces": faces(&[2, 0]), "outer": true, "in_place": true, "body_names": ["D", "B"]});
    run(&mut s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
    assert_eq!(copies(&s), are(&[("B", 0.0, 10.0), ("D", 20.0, 20.0)]));
    assert_eq!(untrim(&s).body_names, ["", "D", "B"]);
}

/// A block opened at its floor is a surface, whose top is untrimmed where it is instead of copied out:
/// the copy of the other block's top keeps its name.
#[test]
fn a_solid_that_becomes_a_sheet_leaves_the_other_copy_its_name() {
    let mut s = Session::default();
    for (x, name) in [(0, "Block"), (20, "Other")] {
        run(&mut s, "solid.box", json!({"corner": [x, 0, 0], "length": 10, "width": 10, "height": 10, "body_name": name}));
    }
    run(&mut s, "surface.unstitch", json!({"body": "Block", "faces": [[5, 5, 0]], "body_name": "Floor", "name": "Open"}));
    run(&mut s, "timeline.suppress", json!({"feature": "Open", "suppressed": true}));
    let faces = json!([{"body": "Block", "point": [5, 5, 10]}, {"body": "Other", "point": [25, 5, 10]}]);
    run(&mut s, "surface.untrim", json!({"faces": faces, "outer": true, "in_place": true, "body_name": "Top", "name": "Tops"}));
    let two = are(&[("Top", 0.0, 10.0), ("Top (2)", 20.0, 10.0)]);
    assert_eq!(copies(&s), two);
    run(&mut s, "timeline.suppress", json!({"feature": "Open", "suppressed": false}));
    assert_eq!(failing(&s), Vec::<String>::new());
    assert_eq!(copies(&s), are(&[("Top (2)", 20.0, 10.0)]));
    run(&mut s, "timeline.suppress", json!({"feature": "Open", "suppressed": true}));
    assert_eq!(copies(&s), two);
}

/// Edit Feature that takes faces off the list, adds one or puts them in another order, by the window's
/// command and by `timeline.edit`, also while one face has no copy: each copy keeps its name and the
/// step on it, and a new one gets a name none of them had. Left with one face, it is saved as an Untrim
/// of one face is.
#[test]
fn faces_picked_in_another_order_keep_their_names() {
    for by_window in [true, false] {
        for (along, picks) in [
            ("0 mm", vec![2]),
            ("0 mm", vec![1, 2]),
            ("0 mm", vec![2, 1, 0]),
            ("0 mm", vec![3, 2, 0]),
            ("0 mm", vec![0, 3, 1, 2]),
            ("0 mm", vec![0, 1, 2, 3]),
            ("5 mm", vec![0, 2]),
            ("5 mm", vec![2, 0, 3]),
        ] {
            let what = format!("by window {by_window}, along {along}, {picks:?}");
            let mut s = stair();
            run(&mut s, "solid.box", json!({"corner": [40, 0, 0], "length": 10, "width": 10, "height": 5, "body_name": "Far"}));
            let old = ["One", "Two", "Three"];
            run(&mut s, "surface.untrim", json!({"faces": tops(&[0, 1, 2]), "outer": true, "body_names": old, "name": "Tops"}));
            run(&mut s, "solid.move", json!({"bodies": ["Three"], "translate": [0, 0, 7], "name": "Lift"}));
            move_groove(&mut s, along);
            let before = copies(&s);
            let faces = tops(&picks);
            if by_window {
                let params = json!({"faces": faces, "outer": true});
                run(&mut s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
            } else {
                run(&mut s, "timeline.edit", json!({"feature": "Tops", "set": {"face": faces[0], "additional_faces": faces[1..]}}));
            }
            assert_eq!(failing(&s), Vec::<String>::new(), "{what}");
            for s in [&s, &reopened(&s)] {
                let now = copies(s);
                assert_eq!(now.len(), picks.len(), "{what}: {now:?}");
                for k in &picks {
                    let (name, _, z) = now.iter().find(|(_, x, _)| *x == ALONG_X[*k]).unwrap_or_else(|| panic!("{what}: {now:?}"));
                    match old.get(*k) {
                        Some(had) => assert_eq!((name.as_str(), *z > 26.9), (*had, *k == 2), "{what}"),
                        None => assert!(!old.contains(&name.as_str()), "{what}: {name}"),
                    }
                }
                assert_eq!(untrim(s).names_by_pick, picks.len() > 1, "{what}");
            }
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(copies(&s), before, "{what}");
        }
    }
}

/// Edits that give the names again, as they were asked for or as they are stored, with the same faces and
/// another option: each copy keeps its name, also while the second face has none, and with a sheet untrimmed in
/// place first, whose slot is empty from the start.
#[test]
fn names_given_again_stay_with_their_faces() {
    for (sheet, names, again) in [
        (false, json!({"body_name": "Top"}), json!({"body_name": "Top"})),
        (false, json!({"body_name": "Top"}), json!({"body_names": ["Top", "Top (2)", "Top (3)"]})),
        (false, json!({"body_names": ["Top", "Top (2)", "Top (3)"]}), json!({"body_names": ["Top", "Top (2)", "Top (3)"]})),
        (true, json!({"body_name": "Top"}), json!({"body_name": "Top"})),
        (true, json!({"body_names": ["Top", "Top (2)", "Top (3)"]}), json!({"body_names": ["", "Top", "Top (2)", "Top (3)"]})),
    ] {
        for along in ["0 mm", "5 mm"] {
            let what = format!("sheet {sheet}, {names}, then {again}, along {along}");
            let mut s = stair();
            add_sheet(&mut s);
            let faces = if sheet { [vec![on_sheet()], tops(&[0, 1, 2])].concat() } else { tops(&[0, 1, 2]) };
            let params = |outer: Value, names: &Value| {
                let mut params = json!({"faces": faces, "outer": outer, "in_place": true});
                params.as_object_mut().unwrap().extend(names.as_object().unwrap().clone());
                params
            };
            let mut made = params(json!(true), &names);
            made["name"] = json!("Tops");
            run(&mut s, "surface.untrim", made);
            run(&mut s, "solid.move", json!({"bodies": ["Top (3)"], "translate": [0, 0, 7], "name": "Lift"}));
            move_groove(&mut s, along);
            let (before, stored) = (copies(&s), untrim(&s).body_names.clone());
            assert!(before.contains(&("Top (3)".to_string(), 20.0, 27.0)), "{what}: {before:?}");
            let params = params(json!("full"), &again);
            run(&mut s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
            assert_eq!(failing(&s), Vec::<String>::new(), "{what}");
            assert_eq!((copies(&s), &untrim(&s).body_names), (before, &stored), "{what}");
            assert!(untrim(&s).names_by_pick, "{what}");
            // Edited with the faces apart, they become one afterwards. Edited while they are one, both
            // picks are of that face from then on, and ask to be picked again once it is parted.
            move_groove(&mut s, "5 mm");
            assert_eq!(failing(&s), Vec::<String>::new(), "{what}");
            assert_eq!(copies(&s), are(&[("Top", 0.0, 10.0), ("Top (3)", 20.0, 27.0)]), "{what}");
        }
    }
}

/// A face added after the others gets neither the name of one taken off before nor that of a later body:
/// the steps on those don't act on it.
#[test]
fn a_face_added_last_gets_a_name_no_body_has_or_had() {
    for by_window in [true, false] {
        let pick = |s: &mut Session, picks: &[usize]| {
            let faces = tops(picks);
            if by_window {
                let params = json!({"faces": faces, "outer": true});
                run(s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
            } else {
                run(s, "timeline.edit", json!({"feature": "Tops", "set": {"face": faces[0], "additional_faces": faces[1..]}}));
            }
        };
        let name_at = |s: &Session, x: f64| copies(s).into_iter().find(|(_, at, _)| *at == x).unwrap().0;
        let start = |later: bool| {
            let mut s = stair();
            run(&mut s, "solid.box", json!({"corner": [40, 0, 0], "length": 10, "width": 10, "height": 5, "body_name": "Far"}));
            run(&mut s, "surface.untrim", json!({"faces": tops(&[0, 1]), "outer": true, "body_name": "Top", "name": "Tops"}));
            if later {
                let block = json!({"corner": [60, 0, 0], "length": 10, "width": 10, "height": 5, "body_name": "Top (3)"});
                run(&mut s, "solid.box", block);
            }
            s
        };
        // The third face taken off again, with the name its copy had.
        let mut s = start(false);
        pick(&mut s, &[0, 1, 2]);
        let gone = name_at(&s, 20.0);
        pick(&mut s, &[0, 1]);
        pick(&mut s, &[0, 1, 3]);
        assert_ne!(name_at(&s, 40.0), gone, "by window {by_window}");
        // A later block with the name that comes next.
        let mut s = start(true);
        pick(&mut s, &[0, 1, 2]);
        assert_ne!(name_at(&s, 20.0), "Top (3)", "by window {by_window}");
        let block = s.model.state().body("Top (3)").map(|b| b.body.is_surface());
        assert_eq!(block, Some(false), "by window {by_window}");
    }
}

/// In a design with configurations, an Untrim of one face edited to three with names given names its
/// copies by pick as one made there does.
#[test]
fn one_face_made_three_in_a_design_with_configurations_is_named_by_pick() {
    let mut s = stair();
    run(&mut s, "surface.untrim", json!({"faces": tops(&[0]), "outer": true, "body_name": "One", "name": "Tops"}));
    run(&mut s, "config.configure", json!({"params": ["along"]}));
    run(&mut s, "config.row", json!({"name": "Parted", "values": {"param:along": "0 mm"}}));
    run(&mut s, "config.row", json!({"name": "Joined", "values": {"param:along": "5 mm"}}));
    run(&mut s, "config.activate", json!({"row": "Parted"}));
    let params = json!({"faces": tops(&[0, 1, 2]), "outer": true, "body_names": ["One", "Two", "Three"]});
    run(&mut s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
    assert!(untrim(&s).names_by_pick);
    run(&mut s, "config.activate", json!({"row": "Joined"}));
    assert_eq!(copies(&s), are(&[("One", 0.0, 10.0), ("Three", 20.0, 20.0)]));
    run(&mut s, "config.activate", json!({"row": "Parted"}));
    assert_eq!(copies(&s), are(&[("One", 0.0, 10.0), ("Two", 10.0, 10.0), ("Three", 20.0, 20.0)]));
}

/// The same for an Untrim whose faces were all untrimmed in place, so that it had no copy to name: with
/// names given in the edit and without.
#[test]
fn an_untrim_without_copies_given_some_in_a_design_with_configurations_is_named_by_pick() {
    for given in [true, false] {
        let mut s = stair();
        add_sheet(&mut s);
        let twice = json!([on_sheet(), {"body": "Sheet", "point": [118, 18, 0]}]);
        run(&mut s, "surface.untrim", json!({"faces": twice, "outer": true, "in_place": true, "name": "Tops"}));
        run(&mut s, "config.configure", json!({"params": ["along"]}));
        run(&mut s, "config.row", json!({"name": "Parted", "values": {"param:along": "0 mm"}}));
        run(&mut s, "config.row", json!({"name": "Joined", "values": {"param:along": "5 mm"}}));
        run(&mut s, "config.activate", json!({"row": "Parted"}));
        assert!(copies(&s).is_empty(), "given {given}");
        let mut params = json!({"faces": tops(&[0, 1, 2]), "outer": true});
        if given {
            params["body_names"] = json!(["One", "Two", "Three"]);
        }
        run(&mut s, "timeline.redefine", json!({"feature": "Tops", "command": "surface.untrim", "params": params}));
        let three = copies(&s);
        assert_eq!(three.len(), 3, "given {given}: {three:?}");
        run(&mut s, "config.activate", json!({"row": "Joined"}));
        assert_eq!(copies(&s), [three[0].clone(), three[2].clone()], "given {given}");
        run(&mut s, "config.activate", json!({"row": "Parted"}));
        assert_eq!(copies(&s), three, "given {given}");
    }
}

/// Blocks at x = 0 and 20, each with a step (`OpenA`, `OpenB`) that opens it at its floor: the second
/// is open. An Untrim of both tops, in place where it can, makes one copy, `Top`, and has no name
/// stored for the second face.
fn two_blocks_one_open() -> Session {
    let mut s = Session::default();
    for (x, name) in [(0, "A"), (20, "B")] {
        run(&mut s, "solid.box", json!({"corner": [x, 0, 0], "length": 10, "width": 10, "height": 10, "body_name": name}));
        let open = json!({"body": name, "faces": [[x + 5, 5, 0]], "body_name": format!("Floor{name}"), "name": format!("Open{name}")});
        run(&mut s, "surface.unstitch", open);
    }
    open_block(&mut s, "A", false);
    s
}

fn open_block(s: &mut Session, name: &str, open: bool) {
    run(s, "timeline.suppress", json!({"feature": format!("Open{name}"), "suppressed": !open}));
}

fn untrim_both(s: &mut Session) {
    let faces = json!([{"body": "A", "point": [5, 5, 10]}, {"body": "B", "point": [25, 5, 10]}]);
    run(s, "surface.untrim", json!({"faces": faces, "outer": true, "in_place": true, "body_name": "Top", "name": "Tops"}));
    assert_eq!(made(s), are(&[("Top", 0.0, 10.0)]));
    assert_eq!(untrim(s).body_names, ["Top"]);
}

/// The copies the Untrim makes, told by the feature.
fn made(s: &Session) -> Vec<(String, f64, f64)> {
    let state = s.model.state();
    let id = untrim(s).id;
    let bodies = state.bodies.iter().filter(|b| b.feature == id && !["A", "B"].contains(&b.name.as_str()));
    bodies.map(|b| (b.name.clone(), b.body.exact_bounds().unwrap().min)).map(|(name, low)| (name, low.x.round(), low.z.round())).collect()
}

/// Made with no copy at all, with names given: each name is that of the face at its place.
#[test]
fn names_given_before_there_is_a_copy_are_those_of_the_faces_in_order() {
    let mut s = two_blocks_one_open();
    open_block(&mut s, "A", true);
    let faces = json!([{"body": "A", "point": [5, 5, 10]}, {"body": "B", "point": [25, 5, 10]}]);
    run(&mut s, "surface.untrim", json!({"faces": faces, "outer": true, "in_place": true, "body_names": ["L", "R"], "name": "Tops"}));
    assert!(made(&s).is_empty());
    open_block(&mut s, "B", false);
    assert_eq!(made(&s), are(&[("R", 20.0, 10.0)]));
    open_block(&mut s, "A", false);
    for s in [&s, &reopened(&s)] {
        assert_eq!(made(s), are(&[("L", 0.0, 10.0), ("R", 20.0, 10.0)]));
    }
}

/// A face that gets its first copy after the names were stored is numbered past a name that a rename
/// freed.
#[test]
fn a_first_copy_made_later_takes_no_name_a_rename_freed() {
    let mut s = two_blocks_one_open();
    untrim_both(&mut s);
    run(&mut s, "solid.box", json!({"corner": [60, 0, 0], "length": 10, "width": 10, "height": 5, "body_name": "Top (2)"}));
    run(&mut s, "body.rename", json!({"body": "Top (2)", "name": "Lid"}));
    open_block(&mut s, "B", false);
    for s in [&s, &reopened(&s)] {
        assert_eq!(made(s), are(&[("Top", 0.0, 10.0), ("Top (3)", 20.0, 10.0)]));
    }
}

/// Nor does it take the name of the face whose copy is missing at that time, where the next number is
/// another body's: the copy that comes back has its own name.
#[test]
fn a_first_copy_made_later_takes_no_name_of_a_missing_copy() {
    let mut s = two_blocks_one_open();
    run(&mut s, "solid.box", json!({"corner": [60, 0, 0], "length": 10, "width": 10, "height": 5, "body_name": "Top (2)"}));
    untrim_both(&mut s);
    open_block(&mut s, "A", true);
    assert!(made(&s).is_empty());
    open_block(&mut s, "B", false);
    assert_eq!(made(&s), are(&[("Top (3)", 20.0, 10.0)]));
    open_block(&mut s, "A", false);
    for s in [&s, &reopened(&s)] {
        assert_eq!(made(s), are(&[("Top", 0.0, 10.0), ("Top (3)", 20.0, 10.0)]));
    }
}

/// Made and changed inside one command, with a sheet untrimmed in place first: the copies keep the names they
/// had when they were made, given one by one or numbered after the first.
#[test]
fn copies_made_and_changed_in_one_command_keep_their_names() {
    for (names, third) in [(json!(["A", "B", "C"]), "C"), (json!(["A"]), "A (3)")] {
        let mut s = stair();
        add_sheet(&mut s);
        let faces = [vec![on_sheet()], tops(&[0, 1, 2])].concat();
        {
            // As a plugin runs its commands.
            let (_inside, _) = crate::frames::Nested::enter("plugin.run");
            let params = json!({"faces": faces, "outer": true, "in_place": true, "body_names": names, "name": "Tops"});
            run(&mut s, "surface.untrim", params);
            move_groove(&mut s, "5 mm");
            run(&mut s, "solid.move", json!({"bodies": [third], "translate": [0, 0, 7], "name": "Lift"}));
        }
        assert_eq!(copies(&s), are(&[("A", 0.0, 10.0), (third, 20.0, 27.0)]));
        move_groove(&mut s, "0 mm");
        assert_eq!(copies(&s).len(), 3);
        assert!(copies(&s).contains(&(third.to_string(), 20.0, 27.0)));
    }
}

/// A copy of the feature, and of a step on its third copy, made while the second face has none: the
/// copied step is on the copy of that body.
#[test]
fn a_pasted_step_stays_on_its_copy_while_another_is_missing() {
    let mut s = stair();
    run(&mut s, "surface.untrim", json!({"faces": tops(&[0, 1, 2]), "outer": true, "body_name": "Top", "name": "Tops"}));
    run(&mut s, "solid.move", json!({"bodies": ["Top (3)"], "translate": [0, 0, 7], "name": "Lift"}));
    move_groove(&mut s, "5 mm");
    run(&mut s, "timeline.copy", json!({"features": ["Tops", "Lift"]}));
    run(&mut s, "timeline.paste", json!({}));
    assert_eq!(failing(&s), Vec::<String>::new());
    let places: Vec<(f64, f64)> = copies(&s).into_iter().map(|(_, x, z)| (x, z)).collect();
    assert_eq!(places, [(0.0, 10.0), (0.0, 10.0), (20.0, 27.0), (20.0, 27.0)]);
}
