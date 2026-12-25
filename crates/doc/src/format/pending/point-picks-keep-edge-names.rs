//! A Ruled Surface, Surface Blend, Surface Match, Unstitch or Surface Untrim saves, of each edge picked
//! for it, the edge's name (`edge_names`) and where the edge was then (`edge_refs`), and a Sweep,
//! Surface Sweep or Pipe along picked edges saves `edge_refs` beside the names it had. They only
//! tell whether the edge the feature takes is still the one picked, which it then says (#37158); they
//! choose no edge. An older design has none, builds as it did, and is judged once an edge is picked
//! again. The last release opens a design that has them with a newer-format warning, builds the same
//! shapes and keeps them when saving.
