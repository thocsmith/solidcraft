//! A feature's distances of its picks' own, through a build that can't read them.

use serde_json::{Value, json};

use crate::format::{FORMAT, format_string};
use crate::{Document, FeatureKind};

/// A Surface Offset of two faces: y = 0 by 5 and x = 20 by 10.
fn each() -> Document {
    let mut d = Document::new("Shells");
    let kind: FeatureKind = serde_json::from_value(json!({
        "type": "surface_offset", "body": "L", "faces": [[10, 0, 5], [20, 10, 5]], "distance": "5", "face_distances": ["5", "10"]
    }))
    .unwrap();
    d.add_feature(kind, Some("Each")).unwrap();
    d
}

fn saved(d: &Document) -> Value {
    serde_json::from_str(&d.to_json()).unwrap()
}

/// `each` saved, its feature then changed by `edit`, as an older build changes what it reads and
/// writes the rest back as it came; and opened again.
fn through_an_older_build(edit: impl Fn(&mut Value)) -> Document {
    let mut file = saved(&each());
    edit(&mut file["features"][0]);
    Document::from_json(&file.to_string()).unwrap()
}

/// The file says what the distances go with, an open design doesn't, and a file nothing changed
/// opens as it was with nothing said. A feature with one distance says nothing.
#[test]
fn distances_of_picks_are_saved_with_what_they_go_with() {
    let d = each();
    let file = saved(&d);
    let note = json!({"distance": "5", "picks": [[10.0, 0.0, 5.0], [20.0, 10.0, 5.0]]});
    assert_eq!(file["features"][0]["distances_saved_with"], note);
    let opened = through_an_older_build(|_| {});
    assert_eq!(opened.features[0].kind, d.features[0].kind);
    assert!(matches!(&opened.features[0].kind, FeatureKind::SurfaceOffset { distances_saved_with: None, .. }));
    assert!(opened.load_warnings.is_empty(), "{:?}", opened.load_warnings);
    assert_eq!(saved(&opened), file);

    let mut one = each();
    if let FeatureKind::SurfaceOffset { face_distances, .. } = &mut one.features[0].kind {
        face_distances.clear();
    }
    assert!(saved(&one)["features"][0].get("distances_saved_with").is_none());
}

/// What an older build changes of the one distance or the picks makes the distances it wrote back
/// a gone feature's: they are dropped, with a warning that names them, and every face moves by the
/// one distance, as that build showed. The design then saves as one that never had them.
#[test]
fn distances_an_older_build_edited_around_are_dropped_with_a_warning() {
    let edits: [(&str, fn(&mut Value)); 4] = [
        ("the distance", |f| f["distance"] = json!("7")),
        ("the order of the picks", |f| f["faces"] = json!([[20, 10, 5], [10, 0, 5]])),
        ("a pick taken away", |f| f["faces"] = json!([[10, 0, 5]])),
        ("a pick at another point", |f| f["faces"] = json!([[10, 0, 5], [0, 10, 5]])),
    ];
    for (what, edit) in edits {
        let opened = through_an_older_build(edit);
        let FeatureKind::SurfaceOffset { face_distances, distances_saved_with, .. } = &opened.features[0].kind else { panic!("{what}") };
        assert!(face_distances.is_empty() && distances_saved_with.is_none(), "{what}");
        let [said] = opened.load_warnings.as_slice() else { panic!("{what}: {:?}", opened.load_warnings) };
        assert!(said.starts_with("Each: changed in an older SolidCraft") && said.contains("(5 mm, 10 mm)"), "{what}: {said}");
        let again = Document::from_json(&opened.to_json()).unwrap();
        assert!(again.load_warnings.is_empty(), "{what}: {:?}", again.load_warnings);
        assert!(saved(&opened)["features"][0].get("distances_saved_with").is_none(), "{what}");
    }
}

/// What changes neither keeps them: the distance written as the length it is (as a window gives a
/// stored `5` back), a pick that went through a placement and back (off by 1e-9 mm), a field that
/// isn't theirs, and a file that doesn't say what they go with.
#[test]
fn distances_an_older_build_left_alone_are_kept() {
    let edits: [(&str, fn(&mut Value)); 4] = [
        ("5 mm", |f| f["distance"] = json!("5 mm")),
        ("rounding", |f| f["faces"][0] = json!([10.000000001, 0, 5])),
        ("another field", |f| f["chain"] = json!(true)),
        ("no note", |f| {
            f.as_object_mut().unwrap().remove("distances_saved_with");
            f["distance"] = json!("7");
        }),
    ];
    for (what, edit) in edits {
        let opened = through_an_older_build(edit);
        let FeatureKind::SurfaceOffset { face_distances, .. } = &opened.features[0].kind else { panic!("{what}") };
        assert_eq!(face_distances.len(), 2, "{what}");
        assert!(opened.load_warnings.is_empty(), "{what}: {:?}", opened.load_warnings);
    }
}

/// In a file of a format newer than this build's too: dropped, they are not kept as something this
/// build can't read, which would put them back into the file.
#[test]
fn dropped_distances_do_not_come_back_with_a_newer_builds_file() {
    let mut file = saved(&each());
    file["format"] = json!(format_string(FORMAT + 2));
    file["features"][0]["distance"] = json!("7");
    file["features"][0]["glow"] = json!(3);
    let opened = Document::from_json(&file.to_string()).unwrap();
    assert_eq!(opened.load_warnings.len(), 1, "{:?}", opened.load_warnings);
    let unread = &opened.newer_file.as_ref().unwrap().not_understood;
    assert_eq!(unread, &["field `features[Each].glow`"]);
    let back = saved(&opened);
    let back = back["features"][0].as_object().unwrap();
    assert_eq!(back["glow"], json!(3));
    assert!(["face_distances", "distances_saved_with"].iter().all(|k| !back.contains_key(*k)), "{back:?}");
}
