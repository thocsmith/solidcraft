//! The sides of a Boundary Surface: a continuity for each side of a loop, and a point as a side.
//!
//! A loop of sketch curves (two to four curves of one sketch, nothing across) takes a continuity
//! for each curve. The open Curves list shows a card per curve with that choice, where a network's
//! list shows its curves (`boundary_curves`). A side follows the Continuity row until another level
//! is chosen for it, and follows it again once the row's own level is chosen.
//!
//! The cards show where the choice does something: on a loop of two curves. On three or four
//! curves the sides meet at the corners and only the highest level counts, so there the cards show
//! only while a side holds a level of its own (a feature a script saved so, or a third curve picked
//! after a side was set).
//!
//! A point picked as a curve is a side of no length, with curves running from it to the side
//! across. It makes the picks a network, and is one of its curves in the list and in the tags. The
//! curves that run from it meet there and are still two curves, not one that turns the corner.

use crate::SolveApp;
use crate::dialogs::tool_body::{ToolBody, render};
use crate::dialogs::{Dialog, Kind};
use crate::dialogs_surface::{Surf, Vec3};
use crate::selection::{CURVES, EDGES, POINTS, SelInput, VERTICES, items, same_item};
use crate::tool_form::{Accessory, Field};
use serde_json::{Map, Value, json};
use solidcraft_engine::kernel::Continuity;
use solidcraft_engine::{Sel, Session};

/// What a side's card set, kept on the side's pick.
#[derive(Clone, Debug, PartialEq)]
pub struct SideSetting {
    pub pick: Sel,
    /// The side's own level; none: the Continuity row's. A side set back to the row's level stays
    /// here with none, so its card does not go from under the pointer.
    pub continuity: Option<Continuity>,
}

/// The boundary's two inputs. Each takes a corner or a sketch point too, which stands for a side.
pub(crate) fn inputs() -> Vec<SelInput> {
    ["Curves", "Cross curves"]
        .into_iter()
        .map(|label| SelInput::new(label, CURVES | EDGES | VERTICES | POINTS, true).chains().tip("ui.boundary_curves_tip"))
        .collect()
}

/// The inputs of an edit that can't take a point: an edit of a boundary keeps a point's numbers as
/// they are sent, without taking them into the frame of a part that was moved.
pub(crate) fn without_points(inputs: &mut [SelInput]) {
    for inp in inputs {
        inp.accept &= !(VERTICES | POINTS);
        inp.tip = None;
    }
}

/// Where a pick that stands for a side is, in the world: none for a pick that is no point, and for
/// a sketch point that is gone.
pub(crate) fn point_of(s: &Session, pick: &Sel) -> Option<Vec3> {
    match pick {
        Sel::Vertex { point, .. } => Some(*point),
        Sel::PlacedSketchPoint { sketch, id, path } => crate::open_meshing::session_world(s).placed_sketch_point(*sketch, path, id).map(|(at, _)| at),
        Sel::SketchPoint { id } => {
            // Another sketch's point is `sketch:point`; one of the open sketch has its id alone.
            let (sketch, point) = match id.split_once(':').and_then(|(sketch, point)| Some((sketch.parse::<u64>().ok()?, point))) {
                Some(found) => found,
                None => (s.active_sketch?, id.as_str()),
            };
            solidcraft_engine::doc::construct::sketch_point_position(&crate::open_meshing::session_world(s), sketch, point)
        }
        _ => None,
    }
}

/// Where the picks that stand for a side are, in either input. The curves across meet there, and
/// each stays a curve of its own.
pub(crate) fn points(s: &Session, inputs: &[SelInput]) -> Vec<Vec3> {
    inputs.iter().flat_map(|inp| &inp.items).filter_map(|pick| point_of(s, pick)).collect()
}

/// The setting kept for a side, if it has one.
fn setting<'a>(sides: &'a [SideSetting], pick: &Sel) -> Option<&'a SideSetting> {
    sides.iter().find(|side| same_item(&side.pick, pick))
}

/// The level a side is built with: its own, else the Continuity row's.
pub(crate) fn level(sides: &[SideSetting], global: Continuity, pick: &Sel) -> Continuity {
    setting(sides, pick).and_then(|side| side.continuity).unwrap_or(global)
}

/// Keep `g` for a side: as its own, or none when it is the Continuity row's.
pub(crate) fn set(sides: &mut Vec<SideSetting>, global: Continuity, pick: &Sel, g: Continuity) {
    let continuity = crate::boundary_curves::chosen(g, global);
    match sides.iter_mut().find(|side| same_item(&side.pick, pick)) {
        Some(side) => side.continuity = continuity,
        None => sides.push(SideSetting { pick: pick.clone(), continuity }),
    }
}

/// The `continuity` a loop's command is sent: one word when every side has the same level, else a
/// word for each curve in the order picked.
pub(crate) fn sent(sides: &[SideSetting], global: Continuity, picks: &[Sel]) -> Value {
    let levels: Vec<Continuity> = picks.iter().map(|pick| level(sides, global, pick)).collect();
    match levels.first() {
        Some(first) if levels.iter().all(|g| g == first) => json!(first.as_str()),
        Some(_) => json!(levels.iter().map(|g| g.as_str()).collect::<Vec<_>>()),
        None => json!(global.as_str()),
    }
}

/// A saved loop's sides as the dialog keeps them (Edit Feature): the Continuity row shows the first
/// curve's level, and each curve that differs from it keeps its own.
pub(crate) fn restored(picks: &[Sel], orders: &[Continuity], global: Continuity) -> Vec<SideSetting> {
    picks.iter().zip(orders).filter(|(_, g)| **g != global).map(|(pick, g)| SideSetting { pick: pick.clone(), continuity: Some(*g) }).collect()
}

/// Whether input `i` lists the sides of a loop as cards instead of its picks. Not while the feature
/// holds levels the window can't show (`extra`): those are sent back as they are.
pub(crate) fn lists_sides(s: &Session, kind: &Kind, inputs: &[SelInput], extra: &Map<String, Value>, i: usize) -> bool {
    let Kind::Surface(Surf::Boundary { join, sides, .. }) = kind else { return false };
    let picks = items(inputs, i);
    i == 0
        && !extra.contains_key("continuity")
        && (picks.len() == 2 || picks.iter().any(|pick| setting(sides, pick).is_some()))
        && crate::dialogs_surface::boundary_loop(s, *join, inputs).is_some()
}

/// One side's card while the list is drawn.
struct Card {
    key: String,
    summary: String,
    id: String,
    label: String,
    target: String,
    selected: usize,
    before: Continuity,
    removed: bool,
    hovered: bool,
}

/// The cards of a loop's sides, under the open Curves list. A side whose curve is no longer picked
/// takes its setting along.
pub(crate) fn rows(app: &SolveApp, d: &mut Dialog, host: &mut impl ToolBody, i: usize) {
    let s = &app.session;
    let picks: Vec<Sel> = items(&d.inputs, 0).to_vec();
    let listed = d.listed == Some(i) && lists_sides(s, &d.kind, &d.inputs, &d.extra, i);
    let input = d.inputs.get(i).map_or("", |inp| inp.label);
    let Kind::Surface(Surf::Boundary { continuity: global, sides, .. }) = &mut d.kind else { return };
    sides.retain(|side| picks.iter().any(|pick| same_item(pick, &side.pick)));
    if !listed {
        return;
    }
    let orders = crate::dialogs_surface::boundary_form_orders(true);
    let levels = crate::dialogs_surface::levels(&orders);
    let (labels, tip) = (levels.labels(), crate::dialogs_surface::continuity_help(levels, None));
    let sketch = crate::dialogs::picks_sketch_in(s, &picks, None).and_then(|id| s.doc.feature(id)).map(|f| f.name.clone()).unwrap_or_default();
    let mut cards: Vec<Card> = picks
        .iter()
        .map(|pick| {
            // The command's messages name a loop's curves by their ids, so the cards do.
            let curve = match pick {
                Sel::SketchCurve { id, .. } | Sel::ExternalSketchCurve { id, .. } => id.as_str(),
                _ => "",
            };
            let before = level(sides, *global, pick);
            Card {
                key: format!("boundary_side:{curve}"),
                summary: format!("{sketch} {curve}"),
                id: format!("bo_side_cont_{curve}"),
                label: tr!("ui.boundary_curve_continuity", curve = curve),
                target: format!("dialog:list:{input}:{curve}:remove"),
                selected: orders.iter().position(|g| *g == before).unwrap_or_default(),
                before,
                removed: false,
                hovered: false,
            }
        })
        .collect();
    let fields = cards
        .iter_mut()
        .map(|card| {
            let choice = Field::choice(&card.id, &card.label, &mut card.selected, labels).with_help(&tip);
            Field::reference_card(&card.key, &card.summary, "surface_boundary", true, vec![choice])
                .with_card_hover(&mut card.hovered)
                .with_card_delete(solidcraft_ui_intent::form::CardDelete {
                    tooltip: solidcraft_ui_text::tr_label("Remove"),
                    target: &card.target,
                    clicked: &mut card.removed,
                })
        })
        .collect();
    render(host, [Field::accessory("boundary_sides", Accessory::Scroll { visible_rows: 10, children: fields })]);
    let mut hovered = None;
    let mut removed = None;
    for (card, pick) in cards.iter().zip(&picks) {
        if card.hovered {
            hovered = Some((i, pick.clone()));
        }
        if card.removed {
            removed = Some(pick);
        }
        let g = orders.get(card.selected).copied().unwrap_or(card.before);
        if g != card.before {
            set(sides, *global, pick, g);
        }
    }
    // The card under the pointer lights its curve in the view, as a network's does.
    if hovered.is_some() || d.list_hover.as_ref().is_some_and(|(j, _)| *j == i) {
        if d.list_hover != hovered {
            host.request_repaint();
        }
        d.list_hover = hovered;
    }
    if let Some(pick) = removed {
        d.remove_listed(s, i, 0, pick);
    }
}
