    /// A sheet beside the arc wall's start (54.03, -84.15), nearer to it than the longest extension
    /// that has not come round ends: `gap` along the circle from the start, over the lower half.
    fn beside_the_start(x1: f64, gap: f64) -> Body {
        upright_from(Vec3::new(45.0, -84.147_098_480_79 - 0.540_302 * gap, 0.0), Vec3::X, x1 - 45.0, [-8.0, 20.0])
    }

    #[test]
    fn an_arc_wall_come_round_to_a_sheet_at_its_start_does_not_pass_beside_it() {
        let mut built = Vec::new();
        for x1 in [60.0, 87.0] {
            for gap in [0.02, 0.05, 0.1, 0.15] {
                let sheet = beside_the_start(x1, gap);
                let opts = with(ExtendMode::Natural, ExtendLimit::UpToBody(&sheet), true);
                eprintln!("CASE x1 {x1} gap {gap}");
                match extend_surface(&arc_wall(), &[Vec3::new(100.0, 0.0, 20.0)], &opts) {
                    Ok(out) => {
                        eprintln!("  BUILT {} along", area(&out) / 40.0 - 100.0);
                        built.push((x1, gap, area(&out) / 40.0 - 100.0));
                    }
                    Err(e) => eprintln!("  REFUSED {e:?}"),
                }
            }
        }
        assert!(built.is_empty(), "{built:?}");
    }

