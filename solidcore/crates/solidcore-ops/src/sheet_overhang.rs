//! Where sheets that were extended for a trim run off those they were brought to
//! ([`sheet_overhangs`]). It computes nothing: the kernel finds the places
//! ([`solidcore::query::sheet_overhang`]).

use solidcore::math::Point3;
use solidcore::query::sheet_overhang::overhangs;
use solidcore::topology::Brep;

use crate::body::Body;
use crate::session::{read_body, run, Answer};
use crate::Result;

/// A part of the free edges of an extended sheet that lies on none of the others.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetOverhang {
    /// The sheet it was brought to, by its place among the others.
    pub on: usize,
    /// Where it leaves that sheet; `None` where it is on it nowhere.
    pub at: Option<[f64; 3]>,
    /// How long it is.
    pub long: f64,
}

/// The sheets of one question.
#[derive(Debug, Clone, Copy)]
pub struct Trimmed<'a> {
    /// What the trim left of the extended sheet.
    pub own: &'a Body,
    /// That sheet before it was extended.
    pub drawn: &'a Body,
    /// What the trim left of the others.
    pub others: &'a [&'a Body],
    /// Those of `others` it was trimmed by, by their places, the first to name first.
    pub by: &'a [usize],
}

/// A copy the kernel can ask while no body is held.
struct Held(Brep);

impl Answer for Held {}
impl Answer for Vec<SheetOverhang> {}

/// The parts of the free edges of `trimmed.own` that its extension brought to one of the sheets it was
/// trimmed by, and that lie on none of the others within `tol`, but for those with a place of `told` on them.
///
/// # Errors
/// The kernel's: a `tol` that is not finite and positive, a sheet without faces, a point it can't
/// measure, a stop.
pub fn sheet_overhangs(
    trimmed: &Trimmed<'_>,
    told: &[[f64; 3]],
    tol: f64,
) -> Result<Vec<SheetOverhang>> {
    const CALL: &str = "sheet_overhangs";
    let copy = |body: &Body| read_body(CALL, body, |_, b| Ok(Held(b.clone_standing_for_self()?)));
    let (own, mut drawn) = (copy(trimmed.own)?.0, copy(trimmed.drawn)?.0);
    let mut others = Vec::new();
    for other in trimmed.others {
        others.push(copy(other)?.0);
    }
    let told: Vec<Point3> = told
        .iter()
        .map(|[x, y, z]| Point3::new(*x, *y, *z))
        .collect();
    run(CALL, |k| {
        let found = overhangs(k, &own, &mut drawn, &mut others, trimmed.by, &told, tol)?;
        let worded = found.into_iter().map(|o| SheetOverhang {
            on: o.on,
            at: o.at.map(Point3::to_array),
            long: o.long,
        });
        Ok(worded.collect())
    })
}
