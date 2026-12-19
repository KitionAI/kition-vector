//! Durable drawing identities and document-space geometry for the editor overlay.
use kition_kit::kdm::ObjectId;
use kition_vector_doc::{NodeId, NodeKind};
use kition_vector_geom::{Point, Rect};
use serde_json::{Value, json};

use crate::VectorDocument;

impl VectorDocument {
    pub fn collaboration_scene(&mut self) -> Result<Value, String> {
        self.version()?;
        let state = self.active()?;
        let ids = state.kdm().ok_or("drawing has no KDM state")?.model().ids();
        let mut nodes = Vec::new();
        for layer in &state.doc.layers {
            layer.walk(&mut |node| {
                if let Some(id) = ids.node(node.id) {
                    let parent = state.doc.parent_of(node.id).and_then(|p| ids.node(p));
                    nodes.push(json!({"local": node.id.0, "id": id.as_str(), "parent": parent.map_or("drawing", ObjectId::as_str),
                        "container": node.is_container(), "layer":node.is_layer(), "text":matches!(&node.kind, NodeKind::Text(_)), "bounds": node.visual_bounds().map(rect)}));
                }
            });
        }
        let boards: Vec<_> = state
            .doc
            .artboards
            .iter()
            .filter_map(|a| {
                let art = state.doc.art_on_artboard(a.rect, self.session.prefs.move_locked_with_artboard);
                Some(json!({"id":ids.artboards.object(a.id)?.as_str(), "artboard":format!("artboard:{}", a.id), "bounds":rect(a.rect), "art":art}))
            })
            .collect();
        let threads: Vec<_> = state
            .doc
            .text_threads
            .iter()
            .enumerate()
            .filter_map(|(i, frames)| Some(json!({"id":ids.thread(i)?.as_str(), "frames":frames})))
            .collect();
        let selection: Vec<_> = state.selection.objects.iter().filter_map(|&id| ids.node(id).map(ObjectId::as_str)).collect();
        let mut presence = json!({"selection":selection});
        let options = self.session.tool_options();
        if let Some((id, _, _, _)) = self.editing.object
            && let Some(node) = state.doc.node(id)
            && let NodeKind::Text(t) = &node.kind
            && let Some((object, prefix)) = self.story(id)
        {
            let text = t.plain_text();
            let position = |name: &str| {
                let byte = options[name].as_u64().unwrap_or(0) as usize;
                let offset = prefix + text.char_indices().take_while(|(at, _)| *at < byte).count();
                json!({"object":object.as_str(), "field":"text", "offset":offset})
            };
            let anchor = position("anchor");
            let focus = position("caret");
            presence["caret"] = focus.clone();
            if anchor != focus {
                presence["textRange"] = json!({"anchor":anchor,"focus":focus});
            }
        }
        Ok(
            json!({"nodes":nodes, "boards":boards, "threads":threads, "artboard":self.session.tool_options_of("artboard"), "clipboardBoard":self.session.clipboard.artboard.is_some(), "toolOptions":options, "subjects":state.selection.subjects(), "presence":presence, "tool":self.session.tool_id(),
            "activeLayer":state.active_layer.map(|id| id.0), "layerRows":state.layer_rows.iter().map(|id| id.0).collect::<Vec<_>>() }),
        )
    }

    /// Thread positions count the characters in the preceding frames of the same story.
    fn story(&self, node: NodeId) -> Option<(&ObjectId, usize)> {
        let st = self.session.active()?;
        let ids = st.kdm()?.model().ids();
        for (i, frames) in st.doc.text_threads.iter().enumerate() {
            if let Some(index) = frames.iter().position(|id| *id == node) {
                let prefix = frames[..index]
                    .iter()
                    .filter_map(|id| match &st.doc.node(*id)?.kind {
                        NodeKind::Text(t) => Some(t.plain_text().chars().count()),
                        _ => None,
                    })
                    .sum();
                return Some((ids.thread(i)?, prefix));
            }
        }
        Some((ids.node(node)?, 0))
    }

    pub fn collaboration_text_places(&self, target: &Value) -> Vec<[f64; 4]> {
        let a = target.get("anchor").unwrap_or(target);
        let b = target.get("focus").unwrap_or(target);
        let Some(object) = a["object"].as_str().filter(|_| a["object"] == b["object"] && a["field"] == "text" && b["field"] == "text") else {
            return vec![];
        };
        let (Some(a), Some(b)) = (a["offset"].as_u64(), b["offset"].as_u64()) else { return vec![] };
        let mut out = Vec::new();
        let Some(st) = self.session.active() else { return out };
        let Some(kdm) = st.kdm() else { return out };
        let id = ObjectId::from_string(object.to_owned());
        let ids = kdm.model().ids();
        let frames = ids
            .nodes
            .local(&id)
            .map(|n| vec![n])
            .or_else(|| st.doc.text_threads.iter().enumerate().find(|(i, _)| ids.thread(*i) == Some(&id)).map(|(_, frames)| frames.clone()))
            .unwrap_or_default();
        let mut start = 0u64;
        for (index, frame) in frames.iter().enumerate() {
            let Some(NodeKind::Text(t)) = st.doc.node(*frame).map(|n| &n.kind) else { continue };
            let text = t.plain_text();
            let end = start + text.chars().count() as u64;
            let lo = a.min(b).max(start);
            let hi = a.max(b).min(end);
            if (lo < hi || (a == b && lo == hi && (lo < end || index + 1 == frames.len()))) && lo <= end {
                let byte = |offset| text.char_indices().nth((offset - start) as usize).map_or(text.len(), |(i, _)| i);
                let layout = kition_vector_text::layout(kition_vector_text::FontDb::global(), t);
                if a == b {
                    let (p, q) = kition_vector_text::caret_position(&layout, byte(lo));
                    out.push(rect(Rect::from_points(t.xf * p, t.xf * q)));
                } else {
                    for quad in kition_vector_text::selection_quads(&layout, byte(lo), byte(hi)) {
                        let pts = quad.map(|p| t.xf * p);
                        out.push(rect(Rect::from_points(pts[0], pts[1]).union(Rect::from_points(pts[2], pts[3]))));
                    }
                }
            }
            start = end;
        }
        out
    }

    pub fn collaboration_hit(&self, x: f64, y: f64, zoom: f64) -> Result<Value, String> {
        let st = self.active()?;
        let point: Point = self.to_engine(x, y);
        let hit = kition_vector_doc::hit::hit_test(
            &st.doc,
            point,
            kition_vector_doc::hit::HitOptions { tol: 5.0 / zoom.max(0.01), scope: st.isolation, ..Default::default() },
        );
        let id = hit.map(|h| if self.session.tool_id() == "directSelection" { h.leaf } else { h.top_object(st.isolation) });
        let extend = matches!(self.session.tool_id(), "pencil" | "paintbrush")
            .then(|| {
                let radius = self.session.tool_options()["editWithin"].as_f64().unwrap_or(12.0) / zoom.max(1e-9);
                kition_vector_tools::draw2::GestureTool::extend_at(&st.doc, &st.selection.objects, point, radius).map(|(id, _)| id.0)
            })
            .flatten();
        Ok(json!({"node":id.map(|n| n.0), "extend":extend, "point":[point.x, point.y], "artboard":st.doc.artboard_at(point)}))
    }
}

fn rect(r: Rect) -> [f64; 4] {
    [r.x0, r.y0, r.width(), r.height()]
}
