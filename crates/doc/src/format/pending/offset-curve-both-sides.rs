//! An offset curve's link (`face_offset`, `surface.offset_curve`) can save `second` (#37157): the
//! `distance` its source is offset to the other side too, and the `distance_expr` it was typed as when
//! that names a parameter. The 3D curves on that side save `second: true` in their `source`, beside the
//! piece and the places they come from, which are the same for both sides. Older designs have neither:
//! their offset curves have one side, as before, and nothing in them is rewritten. The last release
//! opens a design that has them with a warning about the newer format, which names the link's `second`
//! and the curve's `source`, and saves the fields and both curves back as they came
//! (`crates/doc/src/newer_file.rs`).
//! It builds the first side alone: once the offset curve is edited there, the second curve goes, which
//! the next save says, and here the second side comes back as a new curve.
