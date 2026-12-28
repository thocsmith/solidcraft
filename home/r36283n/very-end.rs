    #[test]
    fn very_end_prints() {
        let at = [Vec3::new(100.0, 0.0, 20.0)];
        let sheet = |x0: f64, x1: f64, y: f64, z: [f64; 2]| upright_from(Vec3::new(x0, y, 0.0), Vec3::X, x1 - x0, z);
        let start = |x1: f64, gap: f64| sheet(45.0, x1, -84.147_098_480_79 - 0.540_302 * gap, [-8.0, 20.0]);
        let cases = [
            ("very end y -86 z -8..20", sheet(45.0, 60.0, -86.0, [-8.0, 20.0])),
            ("very end y -86 z -8..50", sheet(45.0, 60.0, -86.0, [-8.0, 50.0])),
            ("start x1 60 gap 0.02", start(60.0, 0.02)),
            ("start x1 60 gap 0.15", start(60.0, 0.15)),
            ("start x1 87 gap 0.02", start(87.0, 0.02)),
            ("start x1 87 gap 0.15", start(87.0, 0.15)),
            ("y 15 sheet z -8..20", sheet(50.0, 300.0, 15.0, [-8.0, 20.0])),
            ("y 15 sheet z 50..70", sheet(50.0, 300.0, 15.0, [50.0, 70.0])),
            ("y 15 sheet z -8..50", sheet(50.0, 300.0, 15.0, [-8.0, 50.0])),
            ("y 15 block z -8..20", crate::box_solid(Vec3::new(50.0, 15.0, -8.0), Vec3::new(300.0, 25.0, 20.0)).unwrap()),
        ];
        for (what, target) in &cases {
            for mode in [ExtendMode::Natural, ExtendMode::Curvature] {
                match extend_surface_noted(&arc_wall(), &at, &with(mode, ExtendLimit::UpToBody(target), true)) {
                    Ok((out, notes)) => {
                        eprintln!("CASE {what} {mode:?}: BUILT area/40 {:.4}, {} faces, NOTES {notes:?}", area(&out) / 40.0, out.face_count());
                        for v in &out.record().vertices {
                            eprintln!("  VERTEX {:.4?}", v.point);
                        }
                    }
                    Err(e) => eprintln!("CASE {what} {mode:?}: REFUSED {e:?}"),
                }
            }
        }
    }

