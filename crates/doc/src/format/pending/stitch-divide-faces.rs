//! A Stitch may save `"divide_faces": true`: a face that a free edge of another surface stands
//! inside is divided along that edge, and the surfaces there are joined. Only a Stitch asked for it
//! saves it; a design saved before it has none, and its surfaces are left apart there as they
//! always were. The last release opens a design that has it with a warning about the newer format
//! number, keeps the field it doesn't read, and leaves those surfaces apart.
