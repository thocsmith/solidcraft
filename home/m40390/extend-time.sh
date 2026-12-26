#!/bin/bash
# extend-time.sh NEW OLD: the time of an extension up to a wall with many free edges, without and
# with the look at where its end lies, at two commits. Leaves the tree as it was.
set -e -o pipefail
F=crates/kernel-solidcore/src/surface_extend.rs
trap 'git checkout -q HEAD -- $F' EXIT
for at in "$1" "$2"; do
  git checkout -q "$at" -- $F
  python3 - $F <<'P'
import sys
p = sys.argv[1]; s = open(p).read()
mark = "    fn law(angle_deg: f64, limit: ExtendLimit) -> ExtendOptions {\n"
assert s.count(mark) == 1
s = s.replace(mark, '''    #[test]
    fn time_up_to_many_free_edges() {
        let rect = |x0, y0, x1, y1| Loop2::polygon(&[Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]);
        let grid = |rows: i32| -> Vec<Loop2> {
            (0..14)
                .flat_map(|i| (0..rows).map(move |j| (-4.0 + 2.0 * f64::from(i), 8.0 + 2.0 * f64::from(j))))
                .map(|(y, z)| rect(y, z, y + 1.0, z + 1.0))
                .collect()
        };
        let slots = |n: i32| -> Vec<Loop2> { (0..n).map(|i| rect(-4.0 + 2.0 * f64::from(i), -3.0, -3.0 + 2.0 * f64::from(i), 3.0)).collect() };
        for (turn, c, s) in [("level", 1.0, 0.0), ("turned", 0.8, 0.6)] {
            let (y, z) = (Vec3::new(0.0, c, s), Vec3::new(0.0, -s, c));
            let sheet = patch_region(&Plane { origin: Vec3::ZERO, x: Vec3::X, y }, &Region2 { outer: rect(0.0, 0.0, 20.0, 20.0), holes: vec![] }).unwrap();
            for (name, holes) in [
                ("no hole", vec![]),
                ("one slot", vec![rect(13.0, -3.0, 14.0, 3.0)]),
                ("56 holes beside the end", grid(4)),
                ("56 holes and 5 slots across the end", { let mut h = grid(4); h.extend(slots(5)); h }),
            ] {
                let wall = patch_region(&Plane { origin: Vec3::new(30.0, 0.0, 0.0), x: y, y: z }, &Region2 { outer: rect(-5.0, -5.0, 25.0, 20.0), holes }).unwrap();
                let at = [Vec3::new(20.0, 0.0, 0.0) + y * 10.0];
                let opts = with(ExtendMode::Natural, ExtendLimit::UpToBody(&wall), true);
                let (mut plain, mut noted, mut said) = (f64::INFINITY, f64::INFINITY, 0);
                for _ in 0..5 {
                    let t = std::time::Instant::now();
                    extend_surface(&sheet, &at, &opts).unwrap();
                    plain = plain.min(t.elapsed().as_secs_f64());
                    let t = std::time::Instant::now();
                    said = extend_surface_noted(&sheet, &at, &opts).unwrap().1.len();
                    noted = noted.min(t.elapsed().as_secs_f64());
                }
                println!("TIME {turn}, {name}: {} free edges, extend {:.1} ms, with the look at its end {:.1} ms, notes {said}", free_edges(&wall).len(), plain * 1e3, noted * 1e3);
            }
        }
    }

''' + mark)
open(p, "w").write(s)
P
  echo "== $at"
  cargo test -p solidcraft-kernel-solidcore --lib -- time_up_to_many_free_edges --nocapture 2>&1 | grep -E "^TIME|TIME |test result|panicked|^error" 
done
