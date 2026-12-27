//! A Surface Loft puts each column of its sections (curve `k` of every section) on the knots its
//! curves need within the kernel's approximation tolerance (#34057), not the exact union of their
//! knots, so its net is lighter, and is saved with `union_knots` false. A loft without the field,
//! so every one a release before saved, keeps the exact union: what was made on its net (an Edit
//! Face's field moves a side only on the net it was made on) would otherwise fail on open. That
//! holds for a loft an older release adds to a design with this change too. An edit that leaves the
//! sections as they were keeps the union; one that changes them gives the loft the knots they need.
//! Older designs need no step: the field missing says it. The last release opens a design with this
//! change with a warning about the newer format, skins every loft on the exact union, as it always
//! did, and keeps the field it cannot read when saving.
