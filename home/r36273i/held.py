"""held.py: the branch with #40663 (f7a3751bc4) merged in and the edit whichever lands second needs:
a wall held to the others by a corner alone is kept there instead of stopping the sewing. Runs the
Surface Extend tests on it, then puts the tree back. With `edits`, only makes the edits."""
import subprocess, sys
HEAD40663 = "f7a3751bc4932f6158db24bd6f70e35c2045502d"
F = "crates/kernel-solidcore/src/surface_extend.rs"
def sh(c, **k): return subprocess.run(c, shell=True, text=True, **k)
EDITS = [
  # the sheet's groups go back held where a corner alone held them; a corner inside a group still stops it
  ("    for group in connected_faces(r) {\n        let mut pieces: Vec<Piece> =", "    let groups = connected_faces(r);\n    let held = held_between(r, &groups);\n    for group in &groups {\n        let mut pieces: Vec<Piece> ="),
  ("    let out = crate::surfaces::sheet_of(joined, false, &[body])?;\n    if out.face_count()", "    let out = crate::surfaces::sheet_held(joined, &held, held_reach(r), &[body])?;\n    if out.face_count()"),
  ("        None if held_by_a_corner(r, &parts) =>", "        None if groups.iter().any(|group| held_by_a_corner(r, &parts, group)) || !still_held(&out, &held) =>"),
  ("fn held_by_a_corner(r: &brep::Brep, parts: &[Vec<usize>]) -> bool {", """fn held_by_a_corner(r: &brep::Brep, parts: &[Vec<usize>], group: &[usize]) -> bool {"""),
  ("        let round: BTreeSet<usize> = joined.iter().flatten().copied().collect();\n        let mut reached", "        let round: BTreeSet<usize> = joined.iter().flatten().copied().filter(|f| group.contains(f)).collect();\n        let mut reached"),
  ("/// Whether faces of `r` are held to each other at a vertex by the vertex alone,", """/// Whether the faces of each of `held` use one vertex of `out` still: a face back on its bounds
/// has lost the corner that held it where the trim made that corner.
fn still_held(out: &Body, held: &[crate::surfaces::Held]) -> bool {
    let (r, Some(history)) = (out.record(), out.history()) else { return held.is_empty() };
    let mut at: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
    let ends = r.edges.iter().flat_map(|e| e.uses.iter().flat_map(|u| e.vertices.map(|v| (u.face as usize, v))));
    let poles = r.faces.iter().enumerate().flat_map(|(f, face)| {
        face.loops.iter().filter_map(move |l| if let brep::Loop::Vertex { vertex } = l { Some((f, *vertex)) } else { None })
    });
    for (f, v) in ends.chain(poles) {
        at.entry(v).or_default().extend(history.faces.get(f).and_then(own_face));
    }
    held.iter().all(|h| at.values().any(|here| h.faces.iter().all(|f| here.contains(f))))
}

/// Whether faces of `r` are held to each other at a vertex by the vertex alone,"""),
  # its test: the wall stays, in one shell: 11 + 4 - 1 = 14 edges, 8 + 4 - 2 = 10 vertices
  ("""                assert_eq!(shape(&out), ((4, 2, 15), 12), "{order:?} {drawn}");
                assert_eq!(said, [ExtendNote::BoundsLeftApart { why: BoundsApart::HeldByACorner }], "{order:?} {drawn}");
""", """                assert_eq!((shape(&out), said), (((4, 1, 14), 10), vec![]), "{order:?} {drawn}");
"""),
  ("""            // The last two listed are the two the kernel sews.
            let edges = if order[0] == 1 { 15 } else { 16 };
            assert_eq!(shape(&out), ((4, 2, edges), 13), "{order:?}");
            assert_eq!(said, [ExtendNote::BoundsLeftApart { why: BoundsApart::HeldByACorner }], "{order:?}");
""", """            assert_eq!((shape(&out), said), (((4, 1, 15), 11), vec![]), "{order:?}");
"""),
  ("""            let held = matches!(&both, Err(KernelError::Invalid(m)) if m.contains("held to the others by a corner alone"));
            assert!(held, "{order:?}: {:?}", both.map(|b| shape(&b)));
""", """            let both = both.unwrap();
            assert!(rel(area(&both), 3000.0) < 1e-9, "{order:?}: {}", area(&both));
            assert_eq!(shape(&both), ((4, 1, 14), 10), "{order:?}");
"""),
]
def edit():
    s = open(F).read()
    for a, b in EDITS:
        assert s.count(a) == 1, (s.count(a), a)
        s = s.replace(a, b)
    open(F, "w").write(s)
if __name__ == "__main__":
    if "edits" in sys.argv:
        edit(); sys.exit()
    start = sh("git rev-parse HEAD", stdout=subprocess.PIPE).stdout.strip()
    try:
        sh("git fetch -q https://github.com/tangency-labs/solidcraft.git refs/pull/40663/head", check=True)
        sh(f"git -c user.name=x -c user.email=x@example.invalid merge -q --no-edit {HEAD40663}", check=True)
        edit()
        code = sh("cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::").returncode
    finally:
        sh("git merge --abort; git reset -q --hard " + start)
    sys.exit(code)
