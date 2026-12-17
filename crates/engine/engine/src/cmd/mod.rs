//! The command registry. Ids follow the menu structure.

pub(crate) mod appearance;
mod assets;
mod attributes;
mod brushsym;
mod buildcmds;
pub mod clipboard;
mod colorcmds;
pub mod colormgmt;
pub mod colortheme;
mod create;
mod css;
mod cut;
pub(crate) mod distortcmds;
mod docinfo;
mod docmenu;
pub(crate) mod docsetup;
mod draw2;
mod edit;
mod effectcmd;
pub mod expand;
pub(crate) mod fileinfo;
pub mod fileio;
pub mod findfiles;
pub mod flatten;
pub mod fontfiles;
mod fonts;
pub(crate) mod freeform;
pub(crate) mod gradient;
pub(crate) mod graph;
mod halftone;
pub(crate) mod inline;
mod layer;
mod layerpanel;
pub mod library;
pub mod links;
mod live;
pub(crate) mod maskedit;
pub(crate) mod menucmds;
pub(crate) mod newart;
pub mod newdoc;
mod object;
mod opacitymask;
mod overprint;
mod package;
mod paint;
mod panelcmds;
mod path;
mod pathops;
mod patterncmds;
pub mod pdfcmds;
pub mod perspgrid;
pub mod picks;
pub(crate) mod place;
pub mod plugin;
pub mod prefscmds;
pub mod print;
pub(crate) mod printadvanced;
pub mod printpresets;
pub mod printtiling;
pub mod rasterfx;
mod recolor;
pub mod recovery;
mod select;
pub(crate) mod shaper;
pub(crate) mod slices;
mod stroke;
mod style;
pub mod stylelib;
mod swatch;
pub mod swatchlib;
pub(crate) mod tabs;
mod textedit;
pub mod textstyles;
pub(crate) mod textwrap;
pub(crate) mod threads;
pub(crate) mod typecmd;
mod typemenu;
mod variablecmds;
pub(crate) mod views;
pub mod wand;
pub mod webexport;
mod xform;

use kition_vector_color::Color;
use kition_vector_doc::NodeId;
use kition_vector_geom::{Affine, Point};
use serde::Serialize;
use serde_json::Value;

use crate::{EngineError, Result, Session};

pub type Run = fn(&mut Session, &Value) -> Result<Value>;
pub type Enabled = fn(&Session) -> std::result::Result<(), String>;

/// Metadata + implementation for one command.
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Menu placement, e.g. `["Object", "Arrange"]`. Empty = not in menus.
    pub menu: &'static [&'static str],
    /// Default shortcut (`Cmd+Shift+]`), mapped per platform by the UI.
    pub shortcut: Option<&'static str>,
    /// Human/agent-readable parameter description.
    pub params: &'static str,
    pub enabled: Enabled,
    pub run: Run,
    /// Record in the journal (false for queries and selection-only helpers).
    pub journal: bool,
}

/// Serializable command metadata.
#[derive(Clone, Debug, Serialize)]
pub struct CommandInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: Vec<&'static str>,
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

impl CommandSpec {
    pub fn info(&self, s: &Session) -> CommandInfo {
        let e = (self.enabled)(s);
        CommandInfo {
            id: self.id,
            label: self.label,
            menu: self.menu.to_vec(),
            shortcut: self.shortcut,
            params: self.params,
            enabled: e.is_ok(),
            disabled_reason: e.err(),
        }
    }
}

// ---------- enablement predicates ----------

pub fn always(_: &Session) -> std::result::Result<(), String> {
    Ok(())
}
pub fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}
pub fn has_selection(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.selection.is_empty() { Err("nothing selected".into()) } else { Ok(()) }
}
/// Objects are selected, or the Artboard tool is chosen (Copy and Cut take its artboard).
pub fn has_selection_or_artboard_tool(s: &Session) -> std::result::Result<(), String> {
    if s.tool_id() == "artboard" { has_doc(s) } else { has_selection(s) }
}
/// Objects or ruler guides are selected (what Delete and the arrow keys act on).
pub fn has_selection_or_guides(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.selection.has_objects_or_guides() { Ok(()) } else { Err("nothing selected".into()) }
}
pub fn has_anchors(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.selection.anchors.values().all(|a| a.is_empty()) { Err("no anchor points selected".into()) } else { Ok(()) }
}
pub fn has_multi(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.selection.len() < 2 { Err("select at least two objects".into()) } else { Ok(()) }
}
pub fn can_undo(s: &Session) -> std::result::Result<(), String> {
    s.active().filter(|d| !d.history.undo.is_empty() || !d.other_history.undo.is_empty()).map(|_| ()).ok_or_else(|| "nothing to undo".into())
}
pub fn can_redo(s: &Session) -> std::result::Result<(), String> {
    s.active().filter(|d| !d.history.redo.is_empty() || !d.other_history.redo.is_empty()).map(|_| ()).ok_or_else(|| "nothing to redo".into())
}
/// Why a handler's own check refuses, as a predicate's reason: a command whose run would refuse the
/// selection is off in the menu, and says what the run would have said.
pub fn refusal(e: EngineError) -> String {
    match e {
        EngineError::BadParams { msg, .. } => msg,
        other => other.to_string(),
    }
}
/// `check`'s refusal as a predicate's: enabled when it accepts what is selected.
pub fn ready<T>(check: Result<T>) -> std::result::Result<(), String> {
    check.map(|_| ()).map_err(refusal)
}
pub fn has_clipboard(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.clipboard.is_empty() { Err("clipboard is empty".into()) } else { Ok(()) }
}

macro_rules! cmd {
    ($id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: true }
    };
    (query $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: false }
    };
}
pub(crate) use cmd;

pub fn command_specs() -> &'static [CommandSpec] {
    static SPECS: std::sync::OnceLock<Vec<CommandSpec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(|| {
        let mut v = Vec::new();
        v.extend(edit::specs());
        v.extend(clipboard::specs());
        v.extend(recolor::specs());
        v.extend(fileio::specs());
        v.extend(create::specs());
        v.extend(object::specs());
        v.extend(path::specs());
        v.extend(select::specs());
        v.extend(wand::specs());
        v.extend(paint::specs());
        // Split out of `paint`; kept next to it so lists in registry order (the command
        // palette, `engine.commands`) show them where they always were.
        v.extend(stroke::specs());
        v.extend(appearance::specs());
        v.extend(style::specs());
        v.extend(swatch::specs());
        v.extend(gradient::specs());
        v.extend(opacitymask::specs());
        v.extend(layer::specs());
        v.extend(layerpanel::specs());
        v.extend(draw2::specs());
        v.extend(xform::specs());
        v.extend(effectcmd::specs());
        v.extend(pathops::specs());
        v.extend(typecmd::specs());
        v.extend(menucmds::specs());
        v.extend(live::specs());
        v.extend(colorcmds::specs());
        v.extend(colormgmt::specs());
        v.extend(typemenu::specs());
        v.extend(textedit::specs());
        v.extend(inline::specs());
        v.extend(textstyles::specs());
        v.extend(fonts::specs());
        v.extend(fontfiles::specs());
        v.extend(threads::specs());
        v.extend(textwrap::specs());
        v.extend(graph::specs());
        v.extend(rasterfx::specs());
        v.extend(views::specs());
        v.extend(maskedit::specs());
        v.extend(tabs::specs());
        v.extend(docmenu::specs());
        v.extend(variablecmds::specs());
        v.extend(docinfo::specs());
        v.extend(panelcmds::specs());
        v.extend(buildcmds::specs());
        v.extend(shaper::specs());
        v.extend(brushsym::specs());
        v.extend(patterncmds::specs());
        v.extend(prefscmds::specs());
        v.extend(distortcmds::specs());
        v.extend(paint::proxy_specs());
        v.extend(overprint::specs());
        v.extend(swatchlib::specs());
        v.extend(freeform::specs());
        v.extend(flatten::specs());
        v.extend(stylelib::specs());
        v.extend(library::specs());
        v.extend(expand::specs());
        v.extend(attributes::specs());
        v.extend(newart::specs());
        v.extend(colortheme::specs());
        v.extend(fileio::pdf::specs());
        v.extend(docsetup::specs());
        v.extend(newdoc::specs());
        v.extend(place::specs());
        v.extend(links::specs());
        v.extend(pdfcmds::specs());
        v.extend(package::specs());
        v.extend(slices::specs());
        v.extend(print::specs());
        v.extend(recovery::specs());
        v.extend(fileio::dxfimport::specs());
        v.extend(webexport::specs());
        v.extend(assets::specs());
        v.extend(css::specs());
        v.extend(printpresets::specs());
        v.extend(printtiling::specs());
        v.extend(plugin::specs());
        v.extend(cut::specs());
        v.extend(halftone::specs());
        v.extend(perspgrid::specs());
        v
    })
}

pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    // An agent's call runs as one hidden command (one undo step); it is never listed.
    if id == crate::agent::CALL {
        return Some(&crate::agent::SPEC);
    }
    command_specs().iter().find(|c| c.id == id)
}

// ---------- param helpers ----------

pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

/// The values an error lists as the ones to write: `` `a`, `b`, `c` ``, or `none` when there are
/// none.
pub(crate) fn listed<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> String {
    let names: Vec<String> = names.into_iter().map(|n| format!("`{}`", n.as_ref())).collect();
    if names.is_empty() { "none".into() } else { names.join(", ") }
}
/// The number `key` gives: `default` when it is absent or null, an error naming it when it is
/// there in another form (`"2"`, `[2]`), so a command never acts on its default instead.
pub(crate) fn f64_or(p: &Value, key: &str, default: f64) -> Result<f64> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v.as_f64().ok_or_else(|| EngineError::Other(format!("`{key}` must be a number, not {v}"))),
    }
}

/// A `frame` parameter, `{x, y, width, height}` (the shared frame), as its rectangle: `None` when
/// `key` is absent, an error when it is not four finite numbers.
pub(crate) fn frame_param(p: &Value, key: &str, cmd: &str) -> Result<Option<kition_vector_geom::Rect>> {
    let Some(v) = p.get(key) else { return Ok(None) };
    let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    match (num("x"), num("y"), num("width"), num("height")) {
        (Some(x), Some(y), Some(w), Some(h)) => Ok(Some(kition_vector_geom::Rect::new(x, y, x + w, y + h))),
        _ => Err(bad(cmd, format!("`{key}` must be {{x, y, width, height}}"))),
    }
}

/// The number `key` gives: `None` when it is absent or null, an error naming it when it is there
/// in another form or is not finite.
pub(crate) fn f64_opt(p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|n| n.is_finite()).map(Some).ok_or_else(|| EngineError::Other(format!("`{key}` must be a number, not {v}"))),
    }
}
/// The flag `key` gives: `None` when it is absent or null, an error naming it when it is there in
/// another form.
pub(crate) fn bool_opt(p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| EngineError::Other(format!("`{key}` must be true or false, not {v}"))),
    }
}

pub(crate) fn f64_req(p: &Value, key: &str, cmd: &str) -> Result<f64> {
    p.get(key).and_then(Value::as_f64).ok_or_else(|| bad(cmd, format!("missing number `{key}`")))
}
/// The flag `key` gives: `default` when it is absent or null, an error naming it when it is there
/// in another form (`"true"`, `1`), so a command never acts on its default instead.
pub(crate) fn bool_or(p: &Value, key: &str, default: bool) -> Result<bool> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| EngineError::Other(format!("`{key}` must be true or false, not {v}"))),
    }
}
pub(crate) fn str_param<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}
/// An object id as a parameter gives it: a non-negative integer. A numeric string (`"9"`) is not
/// one here: the SDK's client hands an agent's numeric string on as the integer (KHP call
/// context), and the engine has always refused strings in id lists (`select.*`).
pub(crate) fn node_id_of(v: &Value) -> Option<NodeId> {
    v.as_u64().map(NodeId)
}
/// The object id `key` names: `None` when it is absent or null (the command's default applies),
/// an error for any other value that is no id, so the command never acts on its default instead.
pub(crate) fn id_param(p: &Value, key: &str) -> Result<Option<NodeId>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => {
            node_id_of(v).map(Some).ok_or_else(|| EngineError::Other(format!("`{key}` must be an object id (a non-negative integer), not {v}")))
        }
    }
}
/// The object ids `key` lists: `None` when it is absent or null, an error when it is no list or an
/// entry is no id (an entry is never dropped).
pub(crate) fn ids_param(p: &Value, key: &str) -> Result<Option<Vec<NodeId>>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let a = v.as_array().ok_or_else(|| EngineError::Other(format!("`{key}` must be a list of object ids, not {v}")))?;
    a.iter()
        .map(|e| node_id_of(e).ok_or_else(|| EngineError::Other(format!("`{key}` must list object ids (non-negative integers), not {e}"))))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}
/// [`ids_param`] `key`, else [`id_param`] `id` as a list of one.
pub(crate) fn ids_or_id(p: &Value, key: &str) -> Result<Option<Vec<NodeId>>> {
    match ids_param(p, key)? {
        Some(ids) => Ok(Some(ids)),
        None => Ok(id_param(p, "id")?.map(|i| vec![i])),
    }
}
/// Validate all explicit targets before a command changes the document or selection.
pub(crate) fn checked_ids_param(s: &Session, p: &Value, key: &str, command: &str) -> Result<Vec<NodeId>> {
    let values =
        p.get(key).and_then(Value::as_array).ok_or_else(|| bad(command, format!("{key} must be an array of non-negative integer object ids")))?;
    values.iter().map(|value| checked_id(s, value, command)).collect()
}

pub(crate) fn checked_id(s: &Session, value: &Value, command: &str) -> Result<NodeId> {
    let id = node_id_of(value).ok_or_else(|| bad(command, format!("invalid object id {value}: expected a non-negative integer")))?;
    if s.doc()?.doc.node(id).is_none() {
        return Err(bad(command, format!("no such object id {value}")));
    }
    Ok(id)
}

/// `v` as exactly `N` finite numbers (`[x, y]`, `[x, y, width, height]`…): `None` when it isn't an
/// array of that length or an entry isn't a number, so nothing malformed is left out or padded.
pub(crate) fn finite_numbers<const N: usize>(v: &Value) -> Option<[f64; N]> {
    let a = v.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (o, n) in out.iter_mut().zip(a) {
        *o = n.as_f64().filter(|n| n.is_finite())?;
    }
    Some(out)
}

pub(crate) fn point_param(p: &Value, key: &str) -> Option<Point> {
    let a = p.get(key)?.as_array()?;
    Some(Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}
/// `[a, b, c, d, e, f]` affine coefficients.
pub fn matrix_param(p: &Value, key: &str) -> Option<Affine> {
    let a = p.get(key)?.as_array()?;
    if a.len() != 6 {
        return None;
    }
    let mut c = [0.0; 6];
    for (i, v) in a.iter().enumerate() {
        c[i] = v.as_f64()?;
    }
    Some(Affine::new(c))
}
/// A colour a command is given or reads back: the shared `kdm.Color` object a drawing stores
/// (`{"rgb":"#RRGGBB"}`, `{"cmyk":[c, m, y, k]}`, `{"gray": level}`, `{"lab":[l, a, b]}`).
pub fn color_value(v: &Value) -> Option<Color> {
    color_of(v).ok()
}

/// [`color_value`], with why a value is refused.
pub fn color_of(v: &Value) -> std::result::Result<Color, String> {
    match v {
        Value::Object(_) => {
            let c: kition_vector_color::KdmColor = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
            Color::from_kdm(&c)
        }
        other => Err(format!("a colour is a kdm.Color object such as {{\"rgb\": \"#FF0000\"}} or {{\"cmyk\": [0, 1, 1, 0]}}, not {other}")),
    }
}

/// A colour parameter of a paint (a fill or stroke colour, a gradient stop or freeform point, a
/// swatch's colour): the shared `kdm.Color` object only. A string such as `"#RRGGBB"` is refused,
/// saying how to write it as an object; `key` is the parameter named in the message.
pub(crate) fn color_param(v: &Value, key: &str) -> std::result::Result<Color, String> {
    match v {
        Value::String(s) => Err(format!(
            "`{key}` is a kdm.Color object: write {{\"rgb\": \"{s}\"}} (or {{\"cmyk\": [c, m, y, k]}}, {{\"gray\": level}}, {{\"lab\": [l, a, b]}}), not the string \"{s}\""
        )),
        Value::Object(_) => color_of(v).map_err(|e| format!("`{key}` is not a valid kdm.Color ({e}): write it as a kdm.Color object such as {{\"rgb\": \"#FF0000\"}}, {{\"cmyk\": [0, 1, 1, 0]}}, {{\"gray\": 0.5}} or {{\"lab\": [l, a, b]}}, not {v}")),
        other => Err(format!("`{key}` is a kdm.Color object such as {{\"rgb\": \"#FF0000\"}} or {{\"cmyk\": [0, 1, 1, 0]}}, not {other}")),
    }
}

/// The optional colour parameter `key` of `command` through [`color_param`]: absent or null is
/// `None`, anything but a kdm.Color object is refused naming `key`.
pub(crate) fn color_opt(p: &Value, key: &str, command: &str) -> Result<Option<Color>> {
    match p.get(key).filter(|v| !v.is_null()) {
        Some(v) => color_param(v, key).map(Some).map_err(|e| bad(command, e)),
        None => Ok(None),
    }
}

/// The required colour parameter `key` of `command` through [`color_param`].
pub(crate) fn color_req(p: &Value, key: &str, command: &str) -> Result<Color> {
    color_opt(p, key, command)?
        .ok_or_else(|| bad(command, format!("missing `{key}`: a kdm.Color object such as {{\"rgb\": \"#FF0000\"}} or {{\"cmyk\": [0, 1, 1, 0]}}")))
}

/// Objects a command targets: explicit `ids` param or the selection.
pub(crate) fn targets(s: &Session, p: &Value) -> Result<Vec<NodeId>> {
    // Objects given are used as given: a value that isn't an object id fails rather than the
    // command acting on the selection instead.
    let object_id = |v: &Value| node_id_of(v).ok_or_else(|| EngineError::Other(format!("object ids are non-negative integers, not {v}")));
    match p.get("ids").filter(|v| !v.is_null()) {
        Some(Value::Array(a)) => return a.iter().map(object_id).collect(),
        Some(v) => return Err(EngineError::Other(format!("`ids` must be an array of object ids, not {v}"))),
        None => {}
    }
    match p.get("id").filter(|v| !v.is_null()) {
        // A step reference a batch couldn't resolve.
        Some(Value::String(r)) if r.starts_with('$') => {
            Err(EngineError::Other(format!("`id` is the step reference {r:?}, which only `run` and `command_batch` resolve")))
        }
        // Anything else that is no id is refused, never read as "the selection" (an effect's
        // catalogue name in `effect.apply`'s `id` is taken out before it asks).
        Some(v) => Ok(vec![object_id(v).map_err(|_| EngineError::Other(format!("`id` must be an object id (a non-negative integer), not {v}")))?]),
        None => Ok(s.doc()?.selection.objects.clone()),
    }
}

/// The blend mode words commands take (`blend`), for an error naming the allowed values.
pub(crate) fn blend_words() -> String {
    kition_vector_color::BlendMode::ALL.map(kition_vector_color::BlendMode::word).join("|")
}

pub(crate) fn ok() -> Result<Value> {
    Ok(Value::Null)
}

/// Leaves whose appearance a paint command changes: groups, layers and blends expand to their
/// contents (a blend to its key objects, wherever it is reached from), compound paths own their
/// children's appearance, and the clipping path of a clip group or clipped layer stays unpainted.
pub(crate) fn leaf_targets(s: &Session, ids: &[NodeId]) -> Result<Vec<NodeId>> {
    use kition_vector_doc::NodeKind;
    /// The leaves inside container `n`, its clipping path left out.
    fn inside(n: &kition_vector_doc::Node, out: &mut Vec<NodeId>) {
        let clips = n.clips();
        for (i, c) in n.children().into_iter().flatten().enumerate() {
            if clips && i == 0 {
                continue;
            }
            if !c.is_container() || matches!(c.kind, NodeKind::Compound { .. }) {
                out.push(c.id);
            } else {
                inside(c, out);
            }
        }
    }
    let d = &s.doc()?.doc;
    let mut out = vec![];
    for id in ids {
        let Some(n) = d.node(*id) else { continue };
        match &n.kind {
            NodeKind::Group { .. } | NodeKind::Layer { .. } | NodeKind::Blend { .. } => inside(n, &mut out),
            _ => out.push(*id),
        }
    }
    let comp: Vec<NodeId> = out.iter().filter(|id| matches!(d.node(**id).map(|n| &n.kind), Some(NodeKind::Compound { .. }))).copied().collect();
    out.retain(|id| !comp.iter().any(|c| d.parent_of(*id) == Some(*c)));
    Ok(out)
}

/// [`leaf_targets`] of a command's [`targets`] (`ids`, `id` or the selection).
pub(crate) fn paint_targets(s: &Session, p: &Value) -> Result<Vec<NodeId>> {
    leaf_targets(s, &targets(s, p)?)
}

/// `base` if `taken` doesn't claim it, else the first free "base 2", "base 3", …
pub(crate) fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
}

pub(crate) use kition_vector_doc::range::parse_range;

/// A date param (an ISO 8601 UTC date) that defaults to the clock: `None` when absent (now, see
/// [`clock_date`]), `Some(None)` for null (no date), else `Some(Some(seconds))`.
pub(crate) fn date_param(p: &Value, key: &str, cmd: &str) -> Result<Option<Option<i64>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => v
            .as_str()
            .and_then(kition_vector_doc::metadata::parse_iso8601)
            .map(|t| Some(Some(t)))
            .ok_or_else(|| bad(cmd, format!("{key} must be an ISO 8601 UTC date (\"2026-10-05T14:03:00Z\") or null"))),
    }
}

/// The date a command stamps: `given` (see [`date_param`]), else now (none on the web, which has
/// no clock). It joins the running command's journal entry as `key`, so a replay of the journal
/// gives the same date whenever it runs (an action leaves it out: [`crate::Session::journal_for_action`]).
pub(crate) fn clock_date(s: &mut Session, key: &str, given: Option<Option<i64>>) -> Option<i64> {
    let t = given.unwrap_or_else(kition_vector_doc::metadata::document_time);
    s.note_journal(key, serde_json::json!(t.map(kition_vector_doc::metadata::iso8601)));
    t
}

/// The Transparency panel's state ([`Session::transparency_info`]).
pub use opacitymask::TransparencyInfo;

/// Eyedropper Options (`Prefs::eyedropper`).
pub use xform::{AppearanceAttrs, EyedropperAttrs, EyedropperOptions, FillAttrs, StrokeAttrs};

/// The Attributes panel's state ([`Session::attributes_info`]).
pub use overprint::AttributesInfo;

/// Object → Flatten Transparency settings (`object.flattenTransparency`).
pub use flatten::FlattenOptions;

/// A built-in or saved flattener preset ([`crate::Prefs::flattener_presets`]).
pub use flatten::FlattenerPreset;
