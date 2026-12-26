"""red.py NAME: takes one fix back, runs the test that must then fail, and puts the file back. Exit 0 = it failed."""
import re, subprocess, sys
def cargo(*where): return ["cargo", "test", *where, "--no-fail-fast", "--"]
ENG, SK = cargo("-p", "solidcraft-engine", "--test", "integration"), cargo("-p", "solidcraft-sketch", "--lib")
REDS = {
    "regain": ("crates/sketch/src/wire.rs", [("let back = by_side(&all, &sources, |had, on| {", "let both = |mut keep: Box<dyn FnMut(&[usize], &[usize]) -> Vec<Option<String>> + '_>| keep(&(0..all.len()).collect::<Vec<_>>(), &(0..sources.len()).collect::<Vec<_>>());\n        let back = both(Box::new(|had, on| {"),
               ("&at_places(&wires, on), &at_places(now, on), read)\n        });", "&at_places(&wires, on), &at_places(now, on), read)\n        }));")], SK, ["an_edit_gives_no_id_of_one_side_to_a_curve_of_the_other"]),
    "frozen": ("crates/doc/src/document.rs", [("sk.links.iter_mut().filter(|l| !l.frozen)", "sk.links.iter_mut()")], ENG, ["a_frozen_offset_curve_to_both_sides_keeps_both_distances"]),
    "corner": ("crates/engine/src/cmd/surface_offset_curve.rs", [("                solidcraft_doc::project::keep_offset_edge(st, old, src)?;\n", "")], ENG, ["an_offset_curve_picked_at_a_corner_stays_on_its_edge_when_its_second_side_comes_or_goes"]),
    "inside": ("crates/kernel-solidcore/src/offset_curve.rs", [("if edges.len() > 1 { inside_edge(body, picked) } else { picked }", "picked")], cargo("-p", "solidcraft-kernel-solidcore", "--lib"), ["an_edge_picked_at_a_corner_stays_the_edge_when_its_other_side_comes_or_goes"]),
}
path, edits, cmd, tests = REDS[sys.argv[1]]
was = open(path).read(); s = was
for a, b in edits:
    assert s.count(a) == 1, (s.count(a), a)
    s = s.replace(a, b)
open(path, "w").write(s); bad = 0
try:
    r = subprocess.run(cmd + tests, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT).stdout
    print(r[-5000:])
    for t in tests:
        ok = re.search(rf"^test \S*{t} \.\.\. FAILED", r, re.M)
        print("red" if ok else "NOT RED", t); bad |= not ok
finally: open(path, "w").write(was)
sys.exit(bad)
