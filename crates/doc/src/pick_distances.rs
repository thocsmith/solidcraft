//! Distances of each pick's own, and the older build that edits around them.
//!
//! A feature that gives each of its picks a distance of its own saves them beside its one
//! `distance`, which is all an older build reads. That build keeps what it can't read and writes it
//! back as it came ([`crate::newer_file`]), whatever it did to the feature. Once the distance or the
//! picks were changed there, the distances it put back are of a feature that is gone: read again,
//! they would win over the edit on every pick but the first, or go to the wrong ones. Once a
//! setting was changed that they are built by, they may be ones the feature can't be built with (two
//! distances on one smooth chain), where that build showed it with the one.
//!
//! So a design's file says what they go with, the one distance, the picks and those settings
//! ([`SavedWith`]), and they are read only with the same. Otherwise they are dropped with a
//! warning, and the feature builds as the build that changed it showed it. In an open design the note is never there
//! (`None`): it is written as the design is saved ([`serialize_features`]) and taken out as it is
//! read ([`settle`]), so no edit here has to keep it up.

use std::collections::BTreeMap;

use cad_values::Vec3;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value, json};
use solidcraft_geom::Vec3Geom as _;
use solidcraft_kernel::OffsetCorners;

use crate::expr::is_bare_number;
use crate::{Expr, Feature, FeatureKind, Position};

/// The one distance, the picks and the settings that a feature's distances of its picks' own were
/// saved with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedWith {
    pub distance: Expr,
    pub picks: Vec<Position>,
    /// The settings that decide whether, and how, distances of the picks' own are built, by the
    /// names and values the feature saves them with; one at its default is not named. A setting
    /// that goes with any distances (a tolerance) is not here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, Value>,
}

/// Nothing of it is the feature's: no input, reference or pick to walk.
impl crate::walk::Walk for SavedWith {}

/// The field a [`SavedWith`] is saved in, and those that go with it.
const NOTE: &str = "distances_saved_with";
const FIELDS: [&str; 1] = ["face_distances"];

/// Two picks this near (mm) are one: a window gives a pick back through its body's placement,
/// which rounds.
const SAME_PICK: f64 = 1e-6;

/// A feature that gives its picks distances of their own, as it stands.
struct Own<'a> {
    distance: &'a Expr,
    picks: Vec<Vec3>,
    /// [`SavedWith::settings`], as they are now.
    settings: BTreeMap<String, Value>,
    /// Whether the feature goes by a distance at all (an extension up to a target doesn't).
    by_distance: bool,
    saved_with: Option<&'a SavedWith>,
}

/// `None` for a feature without distances of its picks' own.
fn own(kind: &FeatureKind) -> Option<Own<'_>> {
    match kind {
        FeatureKind::SurfaceOffset { faces, distance, face_distances, distances_saved_with, chain, corners, .. } if !face_distances.is_empty() => {
            // `corners` is named where it isn't what a new offset has; not saved at all, the faces move apart
            let apart = corners.unwrap_or(OffsetCorners::Apart) == OffsetCorners::Apart;
            let settings = [("chain", chain.then(|| json!(true))), ("corners", apart.then(|| json!(OffsetCorners::Apart)))];
            Some(Own {
                distance,
                picks: crate::plain(faces),
                settings: settings.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).collect(),
                by_distance: true,
                saved_with: distances_saved_with.as_ref(),
            })
        }
        _ => None,
    }
}

/// The most distances a message names.
const NAMED: usize = 8;

/// The first [`NAMED`] saved picks' distances as a message names them, and how many there are.
fn each(kind: &FeatureKind) -> (Vec<String>, usize) {
    let FeatureKind::SurfaceOffset { face_distances, .. } = kind else { return (Vec::new(), 0) };
    (face_distances.iter().take(NAMED).map(shown).collect(), face_distances.len())
}

/// Take the note out of `kind`, and with `all` the distances it goes with.
fn take(kind: &mut FeatureKind, all: bool) {
    if let FeatureKind::SurfaceOffset { face_distances, distances_saved_with, .. } = kind {
        *distances_saved_with = None;
        if all {
            face_distances.clear();
        }
    }
}

/// A length as a message names it: a stored bare number is millimetres, whatever the design's units.
fn shown(e: &Expr) -> String {
    let e = e.trim();
    if is_bare_number(e) { format!("{e} mm") } else { e.to_string() }
}

impl Own<'_> {
    fn note(&self) -> SavedWith {
        SavedWith { distance: self.distance.clone(), picks: self.picks.iter().copied().map(Position).collect(), settings: self.settings.clone() }
    }

    /// Whether the feature is still what its distances were saved with (one saved without a note
    /// is taken at its word).
    fn as_saved(&self) -> bool {
        self.saved_with.is_none_or(|was| {
            self.by_distance
                && was.settings == self.settings
                && shown(&was.distance) == shown(self.distance)
                && was.picks.len() == self.picks.len()
                && was.picks.iter().zip(&self.picks).all(|(a, b)| a.0.dist(*b) <= SAME_PICK)
        })
    }
}

/// Settle a feature just read: its note taken out, and its distances of its picks' own with it when
/// they are not the feature's any more. What to say of them, if so.
pub(crate) fn settle(kind: &mut FeatureKind) -> Option<String> {
    let stale = own(kind).filter(|own| !own.as_saved()).map(|_| {
        let (each, count) = each(kind);
        let more = count.saturating_sub(each.len());
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        format!(
            "changed in an older SolidCraft, which can't read a distance for each pick: the ones it had ({}{more}) are dropped, and it builds as that version built it",
            each.join(", ")
        )
    });
    take(kind, stale.is_some());
    stale
}

/// Leave out of `raw`, a feature of a newer build's file, the distances [`settle`] dropped from
/// what was read of it (`known`): they were read, so they are not kept as something this build
/// can't read.
pub(crate) fn leave_out_dropped(raw: &mut Map<String, Value>, known: &Map<String, Value>) {
    if raw.contains_key(NOTE) && !known.contains_key(NOTE) {
        raw.remove(NOTE);
        for field in FIELDS {
            raw.remove(field);
        }
    }
}

/// `Document::features` as a file holds them: each with distances of its picks' own says what they
/// go with.
pub(crate) fn serialize_features<S: Serializer>(features: &[Feature], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(features.iter().map(Saved))
}

struct Saved<'a>(&'a Feature);

impl Serialize for Saved<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Some(note) = own(&self.0.kind).map(|own| own.note()) else { return self.0.serialize(serializer) };
        let mut noted = self.0.clone();
        if let FeatureKind::SurfaceOffset { distances_saved_with, .. } = &mut noted.kind {
            *distances_saved_with = Some(note);
        }
        noted.serialize(serializer)
    }
}

#[cfg(test)]
#[path = "pick_distances_tests.rs"]
mod tests;
