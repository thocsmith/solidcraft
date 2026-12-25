//! A sketch curve may carry `cut_span`, two numbers, beside `cut_from` (#40069): a piece trimmed or
//! broken from a projected spline, ellipse or conic, and between which shares of its length it runs.
//! Such a piece is saved as an open control spline with its own knots, its inner points fixed and
//! each end held on the hidden source by a Point On Curve. Older designs have none and load
//! unchanged. The last release warns of the newer format, keeps the field, and shows the piece in
//! its shape as a spline with fixed inner points; it doesn't compute it again when the source or an
//! end moves, which this build does as it opens the design.
