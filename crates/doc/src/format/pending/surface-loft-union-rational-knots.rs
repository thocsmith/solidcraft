//! A Surface Loft puts the columns of its sections with a rational curve (an arc, a conic) on the
//! knots their curves need too (#35142), as it does the others since #34057, and is saved with
//! `union_rational_knots` false. A loft without the field keeps the exact union in those columns:
//! every one a release before saved, one a build with #34057 alone made (`union_knots` false), and
//! one either adds to a design with this change. What was made on its net (an Edit Face's field
//! moves a side only on the net it was made on) then still finds it. Where `union_knots` is on, or
//! missing (`surface-loft-union-knots.rs`), every column keeps the union and this field says
//! nothing more. An edit that leaves the sections as they were keeps the field; one that changes
//! them sets it false. Older designs need no step: the field missing says it. The last release opens
//! a design with this change with a warning about the newer format, skins every loft as it always
//! did, and keeps the field it cannot read when saving.
