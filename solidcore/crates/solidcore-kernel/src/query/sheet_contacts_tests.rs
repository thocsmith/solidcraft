//! Lists written down as stretches by hand; the sheets each stands for are in the doc comments.

use super::*;
use crate::error::SolidError;

/// A stretch between two sheets, near and not wide: for each its place in the list, the sides it is
/// beyond (all heading to the other) and the sheets of which each would part it from the point to keep.
fn stretch(a: (usize, &[usize], &[usize]), b: (usize, &[usize], &[usize]), gap: f64) -> Stretch {
    let on = [a, b].map(|(sheet, beyond, parted)| Standing {
        sheet,
        beyond: beyond.iter().copied().collect(),
        heads: beyond.iter().map(|k| (*k, BTreeSet::new())).collect(),
        // The sheets that part it, until `laid` makes a cell of it.
        cells: parted.iter().copied().collect(),
        uncut: false,
        loose: false,
    });
    Stretch {
        on,
        gap,
        near: true,
        wide: false,
        touch: false,
    }
}

/// The stretches with their sheets' cells: the point to keep of each is in cell 0, and every
/// stretch in one of its own beside that, parted from it by the sheets named.
fn laid(sheets: usize, all: &[Stretch]) -> (Vec<Cells>, Vec<Stretch>) {
    let drawn = || Cell {
        beyond: BTreeSet::from([BTreeSet::new()]),
        ..Cell::default()
    };
    let one = Cells {
        cells: vec![drawn()],
        keep: BTreeSet::from([0]),
        ..Cells::default()
    };
    let (mut cells, mut all) = (vec![one; sheets], all.to_vec());
    for x in all.iter_mut().flat_map(|s| &mut s.on) {
        let of = &mut cells[x.sheet].cells;
        let own = of.len();
        of.push(drawn());
        let parted = std::mem::replace(&mut x.cells, BTreeSet::from([own]));
        for from in x.heads.values_mut() {
            *from = BTreeSet::from([own]);
        }
        of[0].beside.insert((own, parted));
    }
    (cells, all)
}

fn settled(sheets: usize, all: &[Stretch]) -> Contacts {
    let (cells, all) = laid(sheets, all);
    settle(&cells, &all, &mut || Ok(())).unwrap()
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
/// sheet no longer reaches the other. The nearer is taken. As near as each other, both would be, and
/// each takes away where the other meets it: neither joins anything. A fourth sheet that reaches none
/// of them changes nothing.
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
        assert_eq!(alike, Contacts::default());
    }
}

/// Three sheets of which each two would meet where the third cuts one of them off. 0 and 1 are the
/// nearest to each other. But 2 lands on what stays of 0 and cuts away where 0 would meet 1, so that
/// cut joins nothing: without it, 1 and 2 meet, and 0 is left to be told of. Taken for good, it left
/// 1 as drawn, short of 2, and called it met. The same in whatever order the sheets come.
#[test]
fn a_nearest_cut_that_joins_nothing_gives_way_to_one_that_does() {
    for [a, b, c] in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let met = settled(
            3,
            &[
                stretch((a, &[0], &[c]), (b, &[0], &[]), 2.5),
                stretch((a, &[0], &[]), (c, &[0], &[b]), 3.06),
                stretch((b, &[0], &[a]), (c, &[0], &[]), 3.0),
            ],
        );
        assert_eq!(met.cuts, set(&[(b, c), (c, b)]), "{a} {b} {c}");
        assert_eq!(met.continued, set(&[(b, 0), (c, 0)]), "{a} {b} {c}");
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
    let (cells, all) = laid(2, &all);
    let stopped = settle(&cells, &all, &mut || Err(SolidError::cancelled("test")));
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
    one.on[1].loose = true;
    two.on[1].loose = true;
    let mut passes = 0;
    let mut poll = || {
        passes += 1;
        assert!(passes < 100, "it goes on for ever");
        Ok(())
    };
    let (cells, all) = laid(2, &[one, two]);
    let met = settle(&cells, &all, &mut poll).unwrap();
    assert_eq!(met.cuts, set(&[(0, 1)]));
    assert_eq!(met.continued, set(&[(0, 0), (1, 1)]));
}

/// A sheet of which nothing is beyond a side, of cells with these borders, the point to keep in 0.
fn bordered(cells: usize, borders: &[(usize, usize, &[usize])]) -> Cells {
    let mut sheet = Cells {
        cells: vec![Cell::default(); cells],
        keep: BTreeSet::from([0]),
        ..Cells::default()
    };
    for c in &mut sheet.cells {
        c.beyond.insert(BTreeSet::new());
    }
    for (a, b, by) in borders {
        let by: BTreeSet<usize> = by.iter().copied().collect();
        sheet.cells[*a].beside.insert((*b, by.clone()));
        sheet.cells[*b].beside.insert((*a, by));
    }
    sheet
}

/// A stretch that touches, between sheet 0 in two of its cells and all of another; `loose` where its
/// curve ends within sheet 0.
fn touching(by: usize, cells: [usize; 2], loose: bool) -> Stretch {
    let mut s = stretch((0, &[], &cells), (by, &[], &[0]), 0.0);
    s.on[0].loose = loose;
    s
}

/// A wall, sheet 0, goes down through a floor, sheet 1. A dome, sheet 2, comes up through the floor,
/// and its arc on the wall ends below that. Over the floor the arc parts cell 1 from cell 0; round
/// its ends the two hang together through cell 2. With the floor to take that away the wall is cut
/// by the dome; without it only the dome is, by the wall.
#[test]
fn a_curve_that_ends_within_a_sheet_cuts_it_where_others_take_its_ends_away() {
    let wall = bordered(3, &[(0, 1, &[2]), (0, 2, &[1]), (1, 2, &[1])]);
    let cells = [wall, bordered(1, &[]), bordered(1, &[])];
    let (floor, arc) = (touching(1, [0, 2], false), touching(2, [0, 1], true));
    let met = |all: &[Stretch]| settle(&cells, all, &mut || Ok(())).unwrap().cuts;
    let both = [(0, 1), (0, 2), (1, 0), (2, 0)];
    assert_eq!(met(&[floor.clone(), arc.clone()]), set(&both));
    assert_eq!(met(&[arc.clone(), floor]), set(&both));
    assert_eq!(met(&[arc]), set(&[(2, 0)]));
}

/// Two arcs that end within a sheet and close cell 1 in only between them: neither parts it alone,
/// and together they do.
#[test]
fn two_curves_that_wait_for_each_other_cut_together() {
    let sheet = bordered(3, &[(0, 1, &[1]), (1, 2, &[2]), (0, 2, &[])]);
    let cells = [sheet, bordered(1, &[]), bordered(1, &[])];
    let all = [touching(1, [0, 1], true), touching(2, [1, 2], true)];
    let met = |all: &[Stretch]| settle(&cells, all, &mut || Ok(())).unwrap().cuts;
    let both = set(&[(0, 1), (0, 2), (1, 0), (2, 0)]);
    assert_eq!(met(&all), both);
    let [one, two] = all.clone();
    assert_eq!(met(&[two, one]), both);
    // Alone, one can go round the end of either.
    for (i, alone) in all.iter().enumerate() {
        assert_eq!(met(std::slice::from_ref(alone)), set(&[(i + 1, 0)]));
    }
}

/// Two arcs in one line that both end within a sheet, and a third sheet that takes their ends away:
/// the sheet is cut by all three, whichever of the two is asked first.
#[test]
fn two_curves_in_one_line_both_cut_where_a_third_takes_their_ends_away() {
    let sheet = bordered(3, &[(0, 1, &[1, 2]), (0, 2, &[3]), (1, 2, &[3])]);
    let cells = [sheet, bordered(1, &[]), bordered(1, &[]), bordered(1, &[])];
    let (one, two) = (touching(1, [0, 1], true), touching(2, [0, 1], true));
    let third = touching(3, [0, 2], false);
    let all = set(&[(0, 1), (0, 2), (0, 3), (1, 0), (2, 0), (3, 0)]);
    for list in [
        [one.clone(), two.clone(), third.clone()],
        [third, two.clone(), one.clone()],
    ] {
        assert_eq!(settle(&cells, &list, &mut || Ok(())).unwrap().cuts, all);
    }
    let pair = settle(&cells, &[one, two], &mut || Ok(())).unwrap().cuts;
    assert_eq!(pair, set(&[(1, 0), (2, 0)]));
}

/// A sheet closed all round, of four cells in a ring, 0 to 3, the point to keep in 0: sheet 1 parts
/// 0 from 1 and 2 from 3, sheet 2 parts 3 from 0. One of them alone opens the ring, and all of it
/// stays; both leave cell 0, or, with a second point in 2, that one and the 1 beside it too. A cell
/// past side 7 is there where the sheet is continued at it.
#[test]
fn what_stays_is_what_hangs_together_with_a_point_to_keep() {
    let mut ring = Cells {
        cells: vec![Cell::default(); 5],
        keep: BTreeSet::from([0]),
        ..Cells::default()
    };
    for (i, c) in ring.cells.iter_mut().enumerate() {
        let past: &[usize] = if i == 4 { &[7] } else { &[] };
        c.beyond.insert(past.iter().copied().collect());
    }
    let borders: [(usize, usize, &[usize]); 5] = [
        (0, 1, &[1]),
        (1, 2, &[]),
        (2, 3, &[1]),
        (3, 0, &[2]),
        (2, 4, &[]),
    ];
    for (a, b, by) in borders {
        let by: BTreeSet<usize> = by.iter().copied().collect();
        ring.cells[a].beside.insert((b, by.clone()));
        ring.cells[b].beside.insert((a, by));
    }
    let stays = |cells: &Cells, cuts: &[usize], sides: &[usize]| -> Vec<usize> {
        let staying = cells.staying(|k| sides.contains(&k), |z| cuts.contains(&z));
        staying.into_iter().collect()
    };
    assert_eq!(stays(&ring, &[], &[]), [0, 1, 2, 3]);
    assert_eq!(stays(&ring, &[2], &[]), [0, 1, 2, 3]);
    assert_eq!(stays(&ring, &[1], &[]), [0, 3]);
    assert_eq!(stays(&ring, &[1, 2], &[]), [0]);
    ring.keep.insert(2);
    assert_eq!(stays(&ring, &[1, 2], &[]), [0, 1, 2]);
    assert_eq!(stays(&ring, &[1, 2], &[7]), [0, 1, 2, 4]);
}

/// Five cells in a row, 0 to 4, the point to keep in 0. Sheet 1 is on one surface and crosses the
/// row twice, between 0 and 1 and between 1 and 2; sheet 2 between 3 and 4. Of sheet 1 a side stays,
/// 0 with 2 and all beyond, so that sheet 2 has something to cut; of a sheet folded as sheet 1 is
/// not, only what hangs together with the point. With a way round the end of sheet 1's first curve
/// cell 1 hangs together with 0, and 2 is across one cut from there.
#[test]
fn one_point_keeps_its_side_of_a_sheet_on_one_surface() {
    let row = |sided: &[usize], borders: &[(usize, usize, &[usize])]| {
        let mut row = Cells {
            cells: vec![Cell::default(); 5],
            keep: BTreeSet::from([0]),
            sided: sided.iter().copied().collect(),
        };
        for c in &mut row.cells {
            c.beyond.insert(BTreeSet::new());
        }
        for (a, b, by) in borders {
            let by: BTreeSet<usize> = by.iter().copied().collect();
            row.cells[*a].beside.insert((*b, by.clone()));
            row.cells[*b].beside.insert((*a, by));
        }
        row
    };
    let stays = |cells: &Cells, cuts: &[usize]| -> Vec<usize> {
        let staying = cells.staying(|_| true, |z| cuts.contains(&z));
        staying.into_iter().collect()
    };
    let crossed: [(usize, usize, &[usize]); 4] =
        [(0, 1, &[1]), (1, 2, &[1]), (2, 3, &[]), (3, 4, &[2])];
    assert_eq!(stays(&row(&[], &crossed), &[1, 2]), [0]);
    let both = row(&[1, 2], &crossed);
    assert_eq!(stays(&both, &[1]), [0, 2, 3, 4]);
    assert_eq!(stays(&both, &[1, 2]), [0, 2, 3]);
    assert_eq!(stays(&row(&[1], &crossed), &[1, 2]), [0]);
    let mut round = crossed.to_vec();
    round.push((0, 1, &[]));
    assert_eq!(stays(&row(&[1, 2], &round), &[1, 2]), [0, 1]);
    // What only a side continued across the cut would bring is no piece of it.
    let mut past = row(&[1, 2], &crossed);
    for c in &mut past.cells[2..] {
        c.beyond = BTreeSet::from([BTreeSet::from([7])]);
    }
    assert_eq!(stays(&past, &[1]), [0]);
    assert_eq!(stays(&past, &[]), [0, 1, 2, 3, 4]);
}
