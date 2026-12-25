//! Surface Extend can keep the sides beside an extended edge on the sheets they lie on (#37159): a
//! `SurfaceExtend` feature may say `"keep_sides": [...]`, each entry a `{"body": name}` or a
//! `{"face": {"body": name, "point": [x, y, z]}}`, empty where only sides cut by a plane or shared
//! with a face of the sheet itself are kept. Older designs need no transformation: none of them says
//! it, and their sides go on along the sheet as they always did. The last release warns about the
//! newer format number; it doesn't know the setting, so it extends without it.
