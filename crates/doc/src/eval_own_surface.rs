//! The last step of a Trim, Split Face or Extend that asks for it (`shrink_surface`), and of
//! every Split at Knot: each face the feature cut along parameter lines of its spline surface gets
//! a surface of its own, the same points over the face alone ([`kernel::nets::own_surfaces`]), so
//! the features after it find a net of four sides. One step after the feature, whatever way it cut,
//! so every way does the same. Bodies keep their names, and faces and edges theirs: nothing but the
//! surfaces under those faces changes.

use super::*;
use kernel::nets::NetEditRefused;

/// Whether the feature asks for the step.
pub(super) fn asked(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::SurfaceTrim { shrink_surface: true, .. }
            | FeatureKind::SurfaceExtend { shrink_surface: true, .. }
            | FeatureKind::SplitFace { shrink_surface: true, .. }
            // its pieces always get their own nets: that is what it is for
            | FeatureKind::SurfaceSplitAtKnot { .. }
    )
}

/// The step on `st`, which the feature made from the bodies `before`.
pub(super) fn eval(before: &[ModelBody], st: &mut ModelState, warning: &mut Option<String>) -> Result<()> {
    // A body the feature made or changed, and what it can have been made from: the bodies of the
    // model before that are not there as they were.
    let still = |b: &ModelBody, among: &[ModelBody]| among.iter().any(|a| a.name == b.name && a.body.same_shape(&b.body));
    let from: Vec<&Body> = before.iter().filter(|b| !still(b, &st.bodies)).map(|b| &b.body).collect();
    let (mut made, mut left) = (0, 0);
    let mut own: Vec<(usize, ModelBody)> = Vec::new();
    for (i, mb) in st.bodies.iter().enumerate().filter(|(_, b)| !still(b, before)) {
        let (body, done) = kernel::nets::own_surfaces(&mb.body, &from).map_err(refused)?;
        made += done.made.len();
        left += done.left.len();
        if let Some(body) = body {
            own.push((i, on_own_surfaces(mb, body)));
        }
    }
    for (i, mb) in own {
        if let Some(slot) = st.bodies.get_mut(i) {
            *slot = mb;
        }
    }
    if let Some(note) = kept_whole(made, left) {
        append_warning(warning, note);
    }
    Ok(())
}

/// `mb` with `body` in place of its own: the same faces and edges in the same places, so what the
/// feature made each of, and which piece of a split it is, stand as they are.
fn on_own_surfaces(mb: &ModelBody, body: Body) -> ModelBody {
    let mut own = mb.remade(crate::lineage::Traced { body, ..mb.traced() });
    own.split_from = mb.split_from.clone();
    own.separated_from = mb.separated_from.clone();
    own.imported = mb.imported.clone();
    own.envelope = mb.envelope;
    own
}

/// What to say of `left` faces that keep the whole surface, beside `made` that do not.
fn kept_whole(made: usize, left: usize) -> Option<String> {
    let faces = |n: usize| if n == 1 { "1 face".to_string() } else { format!("{n} faces") };
    let why = "not every edge follows a parameter line of the surface";
    match (made, left) {
        (_, 0) => None,
        (0, n) => Some(format!("the surface is not shrunk to {}: {why}", faces(n))),
        (made, n) => Some(format!("the surface is shrunk to {} and not to {}: {why}", faces(made), faces(n))),
    }
}

/// The kernel's refusal as the design's error; stopped work is passed on as stopped.
fn refused(why: NetEditRefused) -> DocError {
    match why {
        NetEditRefused::Stopped(words) => DocError::Kernel(kernel::KernelError::Stopped(format!("shrinking the surface: {words}"))),
        why => DocError::Invalid(format!("shrinking the surface to the face: {why} ({})", why.code())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing is said when every cut face got its surface, or none was cut on a spline.
    #[test]
    fn the_faces_left_are_said() {
        assert_eq!(kept_whole(2, 0), None);
        assert_eq!(kept_whole(0, 0), None);
        assert!(kept_whole(0, 1).is_some_and(|s| s.starts_with("the surface is not shrunk to 1 face:")));
        assert!(kept_whole(1, 2).is_some_and(|s| s.starts_with("the surface is shrunk to 1 face and not to 2 faces:")));
    }
}
