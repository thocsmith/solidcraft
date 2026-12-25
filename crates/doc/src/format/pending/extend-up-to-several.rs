//! Surface Extend can go up to several bodies and faces at once, each edge to the first it meets
//! (#37159): a `SurfaceExtend` feature's `up_to` may be `{"several": [...]}`, each entry a
//! `{"body": name}` or a `{"face": {"body": name, "point": [x, y, z]}}`. Older designs need no
//! transformation: none of them says `several`, and every `up_to` they hold means what it did. The
//! last release warns about the newer format number; it can't read the new `up_to`, so it keeps
//! what it can't read and the feature fails there instead of extending.
