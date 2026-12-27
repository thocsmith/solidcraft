
/// Prints only: what the ring does beside the tests.
#[test]
fn probe_35424() {
    let groove = |w: f64, up: bool| -> Vec<[f64; 2]> {
        let w = w / 2.0;
        let outward = [
            [-15.0, -15.0],
            [15.0, -15.0],
            [15.0, -w - 5.0],
            [0.0, -w],
            [0.0, w],
            [15.0, w + 5.0],
            [15.0, 15.0],
            [-15.0, 15.0],
        ];
        outward
            .iter()
            .map(|[x, z]| if up { [100.0 - z, *x] } else { [100.0 + x, *z] })
            .collect()
    };
    let ring = |widths: [f64; 4], up: bool| -> Vec<Vec<Curve>> {
        widths
            .into_iter()
            .enumerate()
            .map(|(k, w)| ring_outline(false, 90.0 * k as f64, &groove(w, up)))
            .collect()
    };
    // least width of the narrow side: w - (10 - w) / 9
    for up in [false, true] {
        for w in [0.5, 0.9, 0.99, 0.996, 0.9995, 1.0005, 1.01, 1.2] {
            let least = w - (10.0 - w) / 9.0;
            let sections = ring([10.0, w, w, w], up);
            let closed = loft_with_ends(&sections, true, [LoftEnd::Closed; 2], false);
            let said = match &closed {
                Ok(b) => format!(
                    "built {:?} valid {}",
                    b.volume(1e-8),
                    b.check(CheckLevel::All).is_ok_and(|r| r.is_valid())
                ),
                Err(e) => format!("refused {e}"),
            };
            let sheet = loft_sheet_with_ends(&sections, [LoftEnd::Closed; 2], false);
            let sheet = match &sheet {
                Ok((b, _)) => format!("built {:?}", b.area(1e-8)),
                Err(e) => format!("refused {e}"),
            };
            let open = match loft(&sections, 3, true) {
                Ok(b) => format!("built {:?}", b.volume(1e-8)),
                Err(e) => format!("refused {e}"),
            };
            println!("PROBE up {up} w {w} least {least:.4}: closed {said}; sheet {sheet}; open {open}");
        }
    }
    for sides in [4_usize, 50, 100, 200, 400] {
        let outline: Vec<[f64; 2]> = (0..sides)
            .map(|i| {
                let a = TAU * i as f64 / sides as f64;
                [100.0 + 20.0 * det::cos(a), 12.0 * det::sin(a)]
            })
            .collect();
        let sections: Vec<Vec<Curve>> = (0..4)
            .map(|k| ring_outline(false, 90.0 * k as f64, &outline))
            .collect();
        let start = std::time::Instant::now();
        let closed = loft_with_ends(&sections, true, [LoftEnd::Closed; 2], false).is_ok();
        let solid = start.elapsed();
        let start = std::time::Instant::now();
        let sheet = loft_sheet_with_ends(&sections, [LoftEnd::Closed; 2], false).is_ok();
        let unchecked = start.elapsed();
        let start = std::time::Instant::now();
        let open = loft(&sections, 3, true).is_ok();
        println!(
            "PROBE {sides} sides: closed {closed} {solid:?}, closed sheet {sheet} {unchecked:?}, open {open} {:?}",
            start.elapsed()
        );
    }
}
