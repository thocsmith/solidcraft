//! Lists written down as stretches by hand; the sheets each stands for are in the doc comments.

use super::*;
use crate::error::SolidError;

/// A stretch between two sheets, near and not wide: for each its place in the list, the sides it is
/// beyond (all heading to the other) and the sheets that would part it from the one point to keep.
fn stretch(a: (usize, &[usize], &[usize]), b: (usize, &[usize], &[usize]), gap: f64) -> Stretch {
    let on = [a, b].map(|(sheet, beyond, parted)| Standing {
        sheet,
        beyond: beyond.iter().copied().collect(),
        heads: beyond.iter().copied().collect(),
        parted_by: vec![parted.iter().copied().collect()],
        ends_within: false,
    });
    Stretch {
        on,
        gap,
        near: true,
        wide: false,
    }
}

fn settled(sheets: usize, all: &[Stretch]) -> Contacts {
    settle(sheets, all, &mut || Ok(())).unwrap()
}

fn set(of: &[Of]) -> BTreeSet<Of> {
    of.iter().copied().collect()
}

/// Base z = 0, x and y 3..40; A on x = 0, y 3..30, z 3..20; B on y = 0, x 3..40, z 3..25. Every sheet
/// is 3 short of both others: each is cut by both, and continued at two sides. The stretches
/// around the corner lie beyond two sides, of which only one heads to the sheet they are shared with.
#[test]
fn three_short_sheets_close_a_corner() {
    let corner = |a: usize, b: usize| {
        // Side 0 heads to the next sheet of the list, side 1 to the one after.
        let side = |x: usize, y: usize| usize::from((x + 1) % 3 != y);
        let mut around = stretch((a, &[side(a, b)], &[]), (b, &[side(b, a)], &[]), 3.0);
        let straight = around.clone();
        for (standing, other) in around.on.iter_mut().zip([b, a]) {
            standing.beyond.insert(1 - side(standing.sheet, other));
        }
        [straight, around]
    };
    let all: Vec<Stretch> = [corner(0, 1), corner(1, 2), corner(0, 2)].concat();
    let met = settled(3, &all);
    assert_eq!(
        met.cuts,
        set(&[(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)])
    );
    assert_eq!(
        met.continued,
        set(&[(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)])
    );
    assert_eq!(met.nearest, BTreeSet::new());
}

/// Floor z = 0, shelf z = 5, and a sheet X over both from z = 8 up. X comes down to the shelf, 3
/// away; the floor, 8 away, lies past it: X never reaches the floor, and the floor is not cut.
#[test]
fn a_sheet_ends_on_the_first_it_meets() {
    let all = [
        stretch((2, &[0], &[1]), (0, &[], &[]), 8.0),
        stretch((2, &[0], &[]), (1, &[], &[]), 3.0),
    ];
    let met = settled(3, &all);
    assert_eq!(met.cuts, set(&[(1, 2), (2, 1)]));
    assert_eq!(met.continued, set(&[(2, 0)]));
}

/// A base cut by A, and an arm 3 above the part of it that goes. The base is there as drawn, so the
/// arm comes down to it and is cut by it; what stays of the base is not cut by the arm.
#[test]
fn a_sheet_is_not_cut_by_one_that_stands_on_the_part_that_goes() {
    let all = [
        stretch((0, &[], &[]), (1, &[], &[]), 0.0),
        stretch((2, &[0], &[]), (0, &[], &[1]), 3.0),
    ];
    let met = settled(3, &all);
    assert_eq!(met.cuts, set(&[(0, 1), (1, 0), (2, 0)]));
    assert_eq!(met.continued, set(&[(2, 0)]));
}

/// B and C lie under the same sheet, each past the other's surface as seen from it: cut by one, the
/// sheet no longer reaches the other. The nearer is taken; as near as each other, both are. A
/// fourth sheet that reaches none of them changes nothing.
#[test]
fn of_cuts_that_exclude_each_other_the_nearest_is_taken() {
    let list = |b: f64, c: f64| {
        [
            stretch((0, &[0], &[2]), (1, &[], &[]), b),
            stretch((0, &[0], &[1]), (2, &[], &[]), c),
        ]
    };
    for sheets in [3, 4] {
        let nearer = settled(sheets, &list(2.0, 1.0));
        assert_eq!(nearer.cuts, set(&[(0, 2), (2, 0)]));
        assert_eq!(nearer.nearest, nearer.cuts);
        let alike = settled(sheets, &list(2.0, 2.0));
        assert_eq!(alike.cuts, set(&[(0, 1), (0, 2), (1, 0), (2, 0)]));
    }
}

/// Two sheets that lean together and would meet only farther off than they are long. On a base
/// they meet, they are left apart; the two alone, which would meet nothing, go as far as it takes.
#[test]
fn a_sheet_looks_farther_only_where_it_meets_nothing() {
    let leaning = Stretch {
        near: false,
        ..stretch((0, &[0], &[]), (1, &[0], &[]), 228.0)
    };
    let base = [0, 1].map(|x| stretch((x, &[1], &[]), (2, &[], &[]), 0.5));
    let on_base = settled(3, &[leaning.clone(), base[0].clone(), base[1].clone()]);
    assert_eq!(on_base.cuts, set(&[(0, 2), (1, 2), (2, 0), (2, 1)]));
    assert_eq!(settled(2, &[leaning]).cuts, set(&[(0, 1), (1, 0)]));
}

/// A stop asked for is passed on, not taken for "they don't meet".
#[test]
fn a_stop_ends_the_settling() {
    let all = [stretch((0, &[0], &[]), (1, &[], &[]), 1.0)];
    let stopped = settle(2, &all, &mut || Err(SolidError::cancelled("test")));
    assert!(stopped.unwrap_err().is_cancelled());
}

/// Two sheets with two curves: along the first only the second sheet's side 1 heads to the first,
/// though side 0 of the first lies between, along the second only that side 0 does. Neither goes
/// anywhere without the other, and both curves end within the second sheet, so that only the first
/// is cut. Asked with the sides of the first alone, each pass took the one for the other for ever.
#[test]
fn sides_that_wait_for_each_other_settle() {
    let mut one = stretch((0, &[0], &[]), (1, &[1], &[]), 1.0);
    let mut two = one.clone();
    one.on[0].heads.clear();
    two.on[1].heads.clear();
    one.on[1].ends_within = true;
    two.on[1].ends_within = true;
    let mut passes = 0;
    let mut poll = || {
        passes += 1;
        assert!(passes < 100, "it goes on for ever");
        Ok(())
    };
    let met = settle(2, &[one, two], &mut poll).unwrap();
    assert_eq!(met.cuts, set(&[(0, 1)]));
    assert_eq!(met.continued, set(&[(0, 0), (1, 1)]));
}
