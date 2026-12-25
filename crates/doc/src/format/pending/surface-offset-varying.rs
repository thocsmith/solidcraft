//! A Surface Offset feature may save `varying` (#34045): distances that change across the faces they
//! move, each `{face, places}`, `face` the number among `faces` of the pick it is for (left out:
//! every pick) and `places` a size that varies (`SizePlaces`): `at`, the point where the pick's own
//! distance is (its entry of `face_distances`, or `distance`), and `then`, the other places, each
//! `{at, size}`, all in the frame `faces` are in. This build writes one place in `then` and refuses
//! more by name; a later one that builds a distance between more places saves them in the same
//! list. A feature whose distances don't vary saves none, as before, so older designs need no
//! transformation. The last release warns about the newer format number; it can't read the field, so
//! it keeps what it can't read and moves every face by `distance`, the first pick's at its first
//! place.
//! With it, the feature also saves `distances_saved_with`, as it does with `face_distances`
//! (`surface-offset-face-distances.rs`): where an older build changed the distance, the faces or
//! those settings, this build drops both with a warning, and every face moves by `distance`, as
//! that build showed.
