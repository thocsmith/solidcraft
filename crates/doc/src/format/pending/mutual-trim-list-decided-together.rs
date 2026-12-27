//! A Mutual Trim (`SurfaceTrim`) of three or more surfaces saves `decided_together: true`: which of
//! them trim each other, and how far each is extended first, is decided for all of them together
//! (#37040). A list without it, as every older design has, goes on being trimmed two by two, one pair
//! after another, also when it is rebuilt, undone or edited, so nothing is rewritten. How such a list is
//! extended since #41914 has a result note of its own and is not changed by this.
//! A trim of two never has it and saves as before. The last release opens a design that has it with
//! a warning about the newer format, shows the surfaces as they were saved, keeps the field it cannot
//! read, and saves it back as it was (`crates/doc/src/newer_file.rs`); where it rebuilds the
//! trim, it trims two by two, which can give other areas or refuse the list.
