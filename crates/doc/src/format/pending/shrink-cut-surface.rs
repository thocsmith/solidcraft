//! Trim, Extend and Split Face save `shrink_surface`: each face cut along parameter lines of its
//! B-spline surface gets a surface of its own, the same points over the face alone (#36722). Saved
//! only when it is asked for. An older design has no such field and keeps the whole surface under
//! the face, as it was saved, so a later Extend or Untrim finds what it found before; nothing is
//! rewritten. The last release warns about the newer format number, opens what it can read and
//! keeps the rest: it ignores `shrink_surface` and keeps the whole surface under the face.
