//! Surface Offset can leave out a face its moved neighbours trim away completely (#32961): the
//! feature is then saved with `lost_faces: "drop"`. A design without the field, so every one the
//! last release saved, builds as it did: such faces move apart, each on its own. A feature that
//! does not ask for it is saved without the field. Older designs need no step: the field missing
//! says it. The last release opens a design with this change with a warning about the newer format,
//! keeps the field it cannot read when saving, and moves those faces apart.
