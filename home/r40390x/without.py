"""without.py WHAT FILE: adds the sheets at the start and a line for each length tried; WHAT is taken out."""
import os, sys
what, path = sys.argv[1:]
s = open(path).read()
def put(a, b):
    global s
    assert s.count(a) == 1, (a, s.count(a))
    s = s.replace(a, b)
put("    fn arc_wall() -> Body {\n", open(os.path.expanduser("~/near.rs")).read() + "    fn arc_wall() -> Body {\n")
if what == "rule":
    put("_ => Beside::Misses,\n                        };", "_ => beside,\n                        };")
elif what == "loop":
    put("in longest_on.into_iter().chain(longest) {", "in longest_on.or(longest).into_iter() {")
else:
    assert what == "nothing", what
put("                match met_first(body, &long, &grown, &inside, (target, beside), e) {\n                    Ok(cut) => {\n                        // A side",
    "                let tried = met_first(body, &long, &grown, &inside, (target, beside), e);\n"
    "                eprintln!(\"  TRIED {} along: {:?}; faces met {:?}\", crate::measure(&long).map_or(f64::NAN, |m| m.area) / 40.0 - 100.0, tried.as_ref().err(), crate::surface_trim::faces_met_first(&long, body, &inside, target).map(|m| m.len()));\n"
    "                match tried {\n                    Ok(cut) => {\n                        // A side")
open(path, "w").write(s)
