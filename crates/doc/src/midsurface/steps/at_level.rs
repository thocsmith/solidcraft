//! What of a wall's sheet depends on how high in the wall it lies, on the level the wall's steps
//! put it at ([`StepMode::Level`]): an opening whose side leans (a slanted or tapered hole, a
//! countersink) and an outline that a leaning curved face closes. A pair reads its openings where
//! its own two faces share them, or halfway between those; on another level both are read anew,
//! from the body's exact section there. A side that a leaning flat face closes needs none of it:
//! the joints put it on the line where that face meets the sheet's plane, whatever the level.

use solidcraft_kernel::api::eval::{CurveEval as _, RecordEval as _};
use solidcraft_kernel::{plane_section_regions, record_eval};

use super::*;

/// The body that pairs are put on a level in.
pub(super) struct Levels<'a> {
    pub(super) body: &'a Body,
    pub(super) q: &'a Query<'a>,
    /// The faces each face borders.
    pub(super) borders: Vec<Vec<usize>>,
    pub(super) matching: f64,
}

/// What a sheet says when the body's section at its level could not be read.
const NOT_CUT: &str = "the wall's section on that level could not be read, so openings and curved sides that lean keep the shape its faces share";

impl Levels<'_> {
    /// `p` with its sheet on the level through `level`, its openings cut where they are there. Past
    /// one of its faces, where the wall has no section, they are that face's own. The words for its
    /// note when they could not be read; it is moved as it is then.
    ///
    /// # Errors
    /// A refusal of a region boolean; work that was stopped.
    pub(super) fn put(&self, p: &Pair, level: [f64; 3]) -> Result<(Pair, Option<&'static str>)> {
        let mut out = p.clone();
        let why = self.openings(&mut out, level)?;
        out.mid.point = level;
        out.thickness_origin = level;
        Ok((out, why))
    }

    /// The faces bordering one of `faces` that lean against `p`'s wall: neither square to it nor
    /// one of its own. A freeform face counts as leaning; its section says whether it does.
    fn leaning(&self, p: &Pair, faces: &[usize]) -> Vec<usize> {
        let tol = level_slack(self.matching);
        let up = p.mid.outward;
        let upright = |g: usize| match planar_face(self.body, self.q, g, tol) {
            Some((_, out)) => stands_square(&[array(out)], up, p.thickest, tol),
            None => matches!(face_surface(self.body, g), Some(FaceSurface::Cylinder { axis, .. }) if same_direction(array(*axis), up)),
        };
        let mut out: Vec<usize> = faces.iter().filter_map(|f| self.borders.get(*f)).flatten().copied().collect();
        out.sort_unstable();
        out.dedup();
        out.retain(|g| !faces.contains(g) && !upright(*g));
        out
    }

    /// The plane of `p`'s frame through `at`: the frame's own coordinates, on that level.
    fn plane_at(&self, p: &Pair, at: [f64; 3]) -> Result<Plane> {
        let on = OutwardPlane { point: at, outward: p.mid.outward };
        let origin = ms::onto_plane(&on, array(p.frame.origin)).map_err(ops_err("a wall's level"))?;
        Ok(Plane { origin: vec3(origin), x: p.frame.x, y: p.frame.y })
    }

    /// The body's material on `plane`; `None` when its section is not read there.
    fn material(&self, plane: &Plane) -> Result<Option<Vec<Region2>>> {
        match plane_section_regions(self.body, plane, level_slack(self.matching).min(1e-4)) {
            Ok(regions) => Ok(Some(regions)),
            Err(e @ KernelError::Stopped(_)) => Err(DocError::Kernel(e)),
            Err(_) => Ok(None),
        }
    }

    /// Points of the curves in which `plane` cuts each of `faces`, in `p`'s frame. A face whose
    /// section is not read has none.
    fn section_points(&self, p: &Pair, plane: &Plane, faces: &[usize]) -> Result<Vec<(usize, Vec2)>> {
        let sections = match self.body.selected_plane_sections(plane, faces) {
            Ok(sections) => sections,
            Err(e @ KernelError::Stopped(_)) => return Err(DocError::Kernel(e)),
            Err(_) => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for (g, curve, [t0, t1]) in sections {
            let Ok(curve) = record_eval().curve(&curve) else { continue };
            for part in [0.25, 0.5, 0.75] {
                if let Some(at) = curve.point(t0 + (t1 - t0) * part) {
                    out.push((g, self.in_frame(p, array(at))?));
                }
            }
        }
        Ok(out)
    }

    /// Points of the edges between one of `on` and one of `faces`, in `p`'s frame.
    fn edge_points(&self, p: &Pair, on: &[usize], faces: &[usize]) -> Result<Vec<(usize, Vec2)>> {
        let mut out = Vec::new();
        for f in on {
            for e in face_edges(self.q, *f) {
                let Some(g) = over_edge(self.q, e, *f).filter(|g| faces.contains(g)) else { continue };
                // Between its ends: those lie on the edges beside it too.
                for at in seen(self.q, e, &p.mid, 4)?.iter().flatten().skip(1).take(3) {
                    out.push((g, self.in_frame(p, *at)?));
                }
            }
        }
        Ok(out)
    }

    fn in_frame(&self, p: &Pair, at: [f64; 3]) -> Result<Vec2> {
        let [u, v] = ms::in_frame(&frame_of(&p.frame), at).map_err(ops_err("a wall's level"))?;
        Ok(Vec2::new(u, v))
    }

    /// Face `f`, parallel to `p`'s wall, in its frame.
    fn face(&self, p: &Pair, f: usize) -> Option<Region2> {
        let tol = level_slack(self.matching);
        let (_, out) = planar_face(self.body, self.q, f, tol)?;
        face_region(self.body, self.q, &p.frame, out, f, tol)
    }

    /// Whether two regions share more than an edge.
    fn overlap(&self, p: &Pair, a: &Region2, b: &Region2) -> Result<bool> {
        Ok(!only_touch(&boolean(std::slice::from_ref(a), std::slice::from_ref(b), BoolOp::Intersect, p.faces)?, self.matching))
    }

    /// Whether `a` covers all of `b`.
    fn covers(&self, p: &Pair, a: &Region2, b: &Region2) -> Result<bool> {
        Ok(only_touch(&boolean(std::slice::from_ref(b), std::slice::from_ref(a), BoolOp::Cut, p.faces)?, self.matching))
    }

    /// Cuts the openings of `p` whose sides lean anew, at the level through `level`.
    fn openings(&self, p: &mut Pair, level: [f64; 3]) -> Result<Option<&'static str>> {
        let leaning = self.leaning(p, &p.faces);
        if leaning.is_empty() {
            return Ok(None);
        }
        let [Some(a), Some(b)] = p.faces.map(|f| self.face(p, f)) else { return Ok(None) };
        let outline = boolean(&[filled(&a)], &[filled(&b)], BoolOp::Intersect, p.faces)?;
        let mut open = boolean(&outline, &p.shared, BoolOp::Cut, p.faces)?;
        open.retain(|c| !only_touch(std::slice::from_ref(c), self.matching));
        // Which of the leaning faces each opening lies in: they pass through its outline halfway
        // between the faces (a slanted bore, cut there) or on one of them, or round the wider
        // mouth it lies in on one of them (a countersink).
        let on = |r: &Region2, points: &[(usize, Vec2)]| -> Vec<usize> {
            points.iter().filter(|(_, at)| !clear_of_edges(r, *at, self.matching)).map(|(g, _)| *g).collect()
        };
        let edges = self.edge_points(p, &p.faces, &leaning)?;
        let halfway = self.section_points(p, &self.plane_at(p, p.mid.point)?, &leaning)?;
        let mouths: Vec<(Region2, Vec<usize>)> =
            openings(&a).into_iter().chain(openings(&b)).map(|m| (on(&m, &edges), m)).filter(|(g, _)| !g.is_empty()).map(|(g, m)| (m, g)).collect();
        let mut leans: Vec<(Region2, Vec<usize>)> = Vec::new();
        for c in open {
            let mut sides = on(&c, &halfway);
            sides.extend(on(&c, &edges));
            for (m, faces) in &mouths {
                if self.overlap(p, m, &c)? {
                    sides.extend(faces);
                }
            }
            leans.push((c, sides));
        }
        if leans.iter().all(|(_, sides)| sides.is_empty()) {
            return Ok(None);
        }
        // The level within the wall, or the face it lies past.
        let half = 0.5 * p.thickness;
        let height = distance_along(level, p.mid.point, p.mid.outward).clamp(-half, half);
        let plane = self.plane_at(p, moved(p.mid.point, p.mid.outward, height))?;
        let Some(material) = self.material(&plane)? else { return Ok(Some(NOT_CUT)) };
        let air = boolean(&outline, &material, BoolOp::Cut, p.faces)?;
        let mut there = self.section_points(p, &plane, &leaning)?;
        if half - height.abs() <= level_slack(self.matching) {
            let past = |at: [f64; 3]| (distance_along(at, p.mid.point, p.mid.outward) > 0.0) == (height > 0.0);
            let near: Vec<usize> = p.faces.iter().zip(p.points).filter(|(_, at)| past(*at)).map(|(f, _)| *f).collect();
            there.extend(self.edge_points(p, &near, &leaning)?);
        }
        let mut cuts: Vec<Region2> = Vec::new();
        let mut taken: Vec<usize> = Vec::new();
        for (c, sides) in leans {
            if sides.is_empty() {
                cuts.push(c);
                continue;
            }
            let mut now: Vec<usize> =
                air.iter().enumerate().filter(|(_, r)| on(r, &there).iter().any(|g| sides.contains(g))).map(|(k, _)| k).collect();
            if now.is_empty() {
                // None of them reaches this level (it lies past a countersink's cone, in the bore
                // below): the opening goes on in the air it had.
                for (k, r) in air.iter().enumerate() {
                    if self.overlap(p, r, &c)? {
                        now.push(k);
                    }
                }
            }
            // The same there as it was, or nothing found: as it was.
            let same = match now.as_slice() {
                [] => true,
                [k] => match air.get(*k) {
                    Some(r) => self.covers(p, r, &c)? && self.covers(p, &c, r)?,
                    None => true,
                },
                _ => false,
            };
            if same {
                taken.extend(now);
                cuts.push(c);
                continue;
            }
            for k in now {
                if !taken.contains(&k) {
                    taken.push(k);
                    cuts.extend(air.get(k).cloned());
                }
            }
        }
        let cuts = self.off_ledges(p, cuts, height)?;
        let before = std::mem::take(&mut p.shared);
        for r in boolean(&outline, &cuts, BoolOp::Cut, p.faces)? {
            // Not what stands clear in an opening, a pin.
            let part = boolean(std::slice::from_ref(&r), &before, BoolOp::Intersect, p.faces)?;
            if !only_touch(&part, self.matching) {
                p.shared.push(r);
            }
        }
        // What is open now is filled over no more.
        not_filled(p, &cuts, self.matching)?;
        p.overlap_area = p.shared.iter().map(|r| r.area()).sum();
        Ok(None)
    }

    /// `cuts`, made `height` over `p`'s mid-plane, without what stands over a ledge between its two
    /// faces, a counterbore's floor: that is another thickness of the wall, built as one or filled
    /// over.
    fn off_ledges(&self, p: &Pair, cuts: Vec<Region2>, height: f64) -> Result<Vec<Region2>> {
        let slack = level_slack(self.matching);
        let up = p.mid.outward;
        let mut cuts = cuts;
        for f in (0..self.body.face_count()).filter(|f| !p.faces.contains(f)) {
            let Some((plane, out)) = planar_face(self.body, self.q, f, slack) else { continue };
            if !same_direction(array(out), up) {
                continue;
            }
            // Between the faces, and looking the way the level lies from it.
            let at = distance_along(array(plane.origin), p.mid.point, up);
            let looks_up = distance_along(array(out), [0.0; 3], up) > 0.0;
            let below = if looks_up { height - at } else { at - height };
            if at.abs() >= 0.5 * p.thickness - slack || below <= slack {
                continue;
            }
            if let Some(ledge) = face_region(self.body, self.q, &p.frame, out, f, slack) {
                cuts = boolean(&cuts, &[ledge], BoolOp::Cut, p.faces)?;
            }
        }
        cuts.retain(|c| !only_touch(std::slice::from_ref(c), self.matching));
        Ok(cuts)
    }

    /// Carries the outline of `p`, on its level, out to the leaning curved faces that close its
    /// wall: to the body's section there, past what the wall's two sides share. Only where such
    /// faces alone close it, for another wall may stand on what one side has over the other.
    ///
    /// # Errors
    /// As [`Levels::put`].
    pub(super) fn close(&self, p: &mut Pair) -> Result<Option<&'static str>> {
        let faces: Vec<usize> = p.all_faces().collect();
        let closing = |g: usize| p.closed_by(self.borders.get(g).map_or(&[][..], Vec::as_slice));
        let flat = |g: usize| planar_face(self.body, self.q, g, level_slack(self.matching)).is_some();
        let curved: Vec<usize> = self.leaning(p, &faces).into_iter().filter(|g| closing(*g) && !flat(*g)).collect();
        if curved.is_empty() {
            return Ok(None);
        }
        // Every edge of the wall's sides, with the face over it.
        let mut over: Vec<usize> = faces.iter().filter_map(|f| self.borders.get(*f)).flatten().copied().filter(|g| !faces.contains(g)).collect();
        over.sort_unstable();
        over.dedup();
        let edges = self.edge_points(p, &faces, &over)?;
        let sheet: Vec<Region2> = p.shared.iter().map(filled).collect();
        let mut past: Vec<Region2> = Vec::new();
        for f in &faces {
            let Some(side) = self.face(p, *f) else { continue };
            for piece in boolean(&[filled(&side)], &sheet, BoolOp::Cut, p.faces)? {
                let round: Vec<usize> = edges.iter().filter(|(_, at)| !clear_of_edges(&piece, *at, self.matching)).map(|(g, _)| *g).collect();
                if !only_touch(std::slice::from_ref(&piece), self.matching)
                    && round.iter().all(|g| closing(*g))
                    && round.iter().any(|g| curved.contains(g))
                {
                    past.push(piece);
                }
            }
        }
        if past.is_empty() {
            return Ok(None);
        }
        let Some(material) = self.material(&self.plane_at(p, p.mid.point)?)? else { return Ok(Some(NOT_CUT)) };
        for piece in past {
            for more in boolean(&[piece], &material, BoolOp::Intersect, p.faces)? {
                if !only_touch(std::slice::from_ref(&more), self.matching) {
                    p.shared = boolean(&p.shared, &[more], BoolOp::Union, p.faces)?;
                }
            }
        }
        p.overlap_area = p.shared.iter().map(|r| r.area()).sum();
        Ok(None)
    }
}
