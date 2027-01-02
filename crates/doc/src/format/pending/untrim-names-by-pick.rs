//! An Untrim of several faces is saved with `names_by_pick`, as an Extrude is (#42077): each sheet it
//! copies out has the name slot of its face, and a face that gives no copy, untrimmed where it is or on
//! the face of another pick, leaves its slot empty, so the later copies keep their names. One that
//! 0.81.0 saved has no mark and opens as before, its copies counted. The first command that stores body
//! names marks it where every face has a copy, as both ways give the same names there; one with a copy
//! missing stays as it is, and so does one in a design with configurations. 0.81.0 warns about the newer format number, untrims the same faces and
//! counts the copies, so where one is missing it may give the later ones other names.
