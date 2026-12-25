//! A feature that keeps the names of the edges picked for it (a Patch, Boundary Surface, Surface Extend
//! or path along edges, and the surface features that take their edges at the point) saves in each
//! `edge_refs` entry of an edge whose name has a number (`~k`) also its `rank`: which it was of the
//! edges between the same faces that ran its way, along which axis, and the number it had. By it a
//! Patch, Boundary Surface, Surface Extend or path finds the edge when a change of size gives its
//! number to another. An older design has none and finds its edges by their numbers, as it did, until
//! an edge is picked again. The last release opens a design that has them with a newer-format
//! warning, goes by the numbers, and leaves the ranks out when it saves.
