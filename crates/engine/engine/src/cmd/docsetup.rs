//! File → Document Setup (`file.setup`): units, bleed, the transparency grid and simulated
//! paper, output options and the document's type options.

use kition_vector_doc::setup::{DEFAULT_FLATTENER, LANGUAGES, MAX_BLEED};
use kition_vector_doc::{
    Background, CharPosition, CharStyle, DocSetup, Document, ExportText, GridColorPreset, GridColors, GridSize, NodeKind, Quotes, ScriptMetrics,
};
use serde_json::{Map, Value, json};

use super::flatten::{FlattenOptions, FlattenerPreset};

use super::*;

const C: &str = "file.setup";

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "file.setup",
        "Document Setup",
        [],
        None,
        "{units?: \"points\"|\"inches\"|\"millimeters\"|… (the display units, as file.setUnits), bleed?: px (all sides)|[top, bottom, left, right]|{top?, bottom?, left?, right?} (0–96 px), outlineImages?: bool (show images in Outline mode), highlightSubstitutedFonts?: bool, highlightSubstitutedGlyphs?: bool, gridSize?: \"small\"|\"medium\"|\"large\", gridColors?: \"light\"|\"medium\"|\"dark\"|\"red\"|\"orange\"|\"green\"|\"blue\"|\"purple\"|[kdm.Color, kdm.Color] (transparency grid: a preset or two colours of its own; the first is also the paper colour), simulatePaper?: bool, flattenerPreset?: \"high\"|\"medium\"|\"low\"|a saved preset (flattener.presets.list), discardWhiteOverprint?: bool, language?: a BCP 47 tag \"en-US\"|\"en-GB\"|\"de-DE\"|\"de-CH\"|\"fr-FR\"|\"ja-JP\"|… (also picks its quotes), quotes?: {double?: \"“”\", single?: \"‘’\"} (beside a language: only if they differ from the current ones), typographersQuotes?: bool (typed straight quotes become the document's quotes), superscript?: {size?: ratio, position?: ratio}, subscript?: {size?: ratio, position?: ratio}, smallCapsSize?: ratio (of the type size), exportText?: \"editable\"|\"appearance\" (SVG text as text or as outlines), backgroundContents?: \"transparent\"|\"white\" (white: raster exports are white behind the art)} change the document setup in one undo step; no params → the current setup",
        has_doc,
        setup
    )]
}

/// The setup as `file.setup` reports it (and accepts it back).
pub(crate) fn setup_json(d: &Document) -> Value {
    let s = &d.setup;
    let pair = |p: [char; 2]| p.iter().collect::<String>();
    json!({
        "units": d.units.key(),
        "bleed": s.bleed,
        "outlineImages": s.outline_images,
        "highlightSubstitutedFonts": s.highlight_substituted_fonts,
        "highlightSubstitutedGlyphs": s.highlight_substituted_glyphs,
        "gridSize": s.grid_size.id(),
        "gridColors": s.grid_colors,
        "simulatePaper": s.simulate_paper,
        "flattenerPreset": s.flattener(),
        "discardWhiteOverprint": s.discard_white_overprint,
        "language": s.language,
        "quotes": {"double": pair(s.quotes.double), "single": pair(s.quotes.single)},
        "typographersQuotes": s.typographers_quotes,
        "superscript": s.superscript,
        "subscript": s.subscript,
        "smallCapsSize": kition_vector_doc::stored::percent::to_fraction(s.small_caps_size),
        "exportText": s.export_text.id(),
        "backgroundContents": s.background.id(),
    })
}

fn setup(s: &mut Session, p: &Value) -> Result<Value> {
    let empty = Map::new();
    let o = match p {
        Value::Null => &empty,
        Value::Object(o) => o,
        _ => return Err(bad(C, "params must be an object")),
    };
    let st = s.doc()?;
    if o.is_empty() {
        return Ok(setup_json(&st.doc));
    }
    // Checked (and whether anything changes) on a copy first.
    let presets = s.prefs.flattener_presets.clone();
    let (mut new, mut units) = (st.doc.setup.clone(), st.doc.units);
    apply_all(&mut new, &mut units, o, &presets)?;
    if new == st.doc.setup && units == st.doc.units {
        return Ok(setup_json(&st.doc));
    }
    // Only the settings given are written: the others stay as the document has them.
    s.edit("Document Setup", |d, _| {
        let scripts = (d.setup.superscript, d.setup.subscript, d.setup.small_caps_size);
        apply_all(&mut d.setup, &mut d.units, o, &presets)?;
        if (d.setup.superscript, d.setup.subscript, d.setup.small_caps_size) != scripts {
            restamp_scripts(d);
        }
        Ok(())
    })?;
    Ok(setup_json(&s.doc()?.doc))
}

/// Each setting of `o` applied to `setup` and `units`.
fn apply_all(setup: &mut DocSetup, units: &mut kition_vector_doc::Unit, o: &Map<String, Value>, presets: &[FlattenerPreset]) -> Result<()> {
    // The language goes first: it picks its quotes, which `quotes` may then override.
    let current = setup.quotes;
    for (k, v) in o.iter().filter(|(k, _)| *k == "language").chain(o.iter().filter(|(k, _)| *k != "language")) {
        // With a language, unchanged quotes (a report fed back) don't undo the language's quotes.
        if k == "quotes" && o.contains_key("language") && quotes_param(v, current)? == current {
            continue;
        }
        apply(setup, units, k, v, presets)?;
    }
    Ok(())
}

fn flag(k: &str, v: &Value) -> Result<bool> {
    v.as_bool().ok_or_else(|| bad(C, format!("{k} must be true or false")))
}

/// A ratio from `min` to `max` (1 = 100%), as the percent the engine keeps.
fn ratio(k: &str, v: &Value, min: f64, max: f64) -> Result<f64> {
    v.as_f64()
        .filter(|x| (min..=max).contains(x))
        .map(kition_vector_doc::stored::percent::from_fraction)
        .ok_or_else(|| bad(C, format!("{k} must be a ratio from {min} to {max}")))
}

fn apply(s: &mut DocSetup, units: &mut kition_vector_doc::Unit, k: &str, v: &Value, saved: &[FlattenerPreset]) -> Result<()> {
    match k {
        "units" => {
            *units = v
                .as_str()
                .and_then(|k| kition_vector_doc::Unit::ALL.into_iter().find(|u| u.key() == k))
                .ok_or_else(|| bad(C, "unknown units (points, picas, inches, millimeters, centimeters, pixels, feetInches, meters, yards or feet)"))?
        }
        "bleed" => s.bleed = bleed_param(v, s.bleed, C)?,
        "outlineImages" => s.outline_images = flag(k, v)?,
        "highlightSubstitutedFonts" => s.highlight_substituted_fonts = flag(k, v)?,
        "highlightSubstitutedGlyphs" => s.highlight_substituted_glyphs = flag(k, v)?,
        "gridSize" => s.grid_size = v.as_str().and_then(GridSize::parse).ok_or_else(|| bad(C, "gridSize must be small, medium or large"))?,
        "gridColors" => s.grid_colors = grid_colors(v)?,
        "simulatePaper" => s.simulate_paper = flag(k, v)?,
        "flattenerPreset" => s.flattener_preset = flattener_preset(v, saved)?,
        "discardWhiteOverprint" => s.discard_white_overprint = flag(k, v)?,
        "language" => {
            let l = v.as_str().unwrap_or("");
            let (name, quotes) = LANGUAGES.iter().find(|(n, _)| *n == l).ok_or_else(|| {
                bad(C, format!("unknown language `{l}` (one of {})", LANGUAGES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")))
            })?;
            s.language = name.to_string();
            s.quotes = *quotes;
        }
        "quotes" => s.quotes = quotes_param(v, s.quotes)?,
        "typographersQuotes" => s.typographers_quotes = flag(k, v)?,
        "superscript" => s.superscript = script_param(k, v, s.superscript)?,
        "subscript" => s.subscript = script_param(k, v, s.subscript)?,
        "smallCapsSize" => s.small_caps_size = ratio(k, v, 0.01, 2.0)?,
        "exportText" => s.export_text = v.as_str().and_then(ExportText::parse).ok_or_else(|| bad(C, "exportText must be editable or appearance"))?,
        "backgroundContents" => s.background = background_param(v, C)?,
        _ => {
            return Err(bad(
                C,
                format!(
                    "no setting `{k}`: the settings are units, bleed, outlineImages, highlightSubstitutedFonts, highlightSubstitutedGlyphs, gridSize, gridColors, simulatePaper, flattenerPreset, discardWhiteOverprint, language, quotes, typographersQuotes, superscript, subscript, smallCapsSize, exportText and backgroundContents"
                ),
            ));
        }
    }
    Ok(())
}

/// A built-in flattener preset (by id, exactly) or a saved one (by name, any case), stored by its id
/// or saved name (None: the default preset).
fn flattener_preset(v: &Value, saved: &[FlattenerPreset]) -> Result<Option<String>> {
    let name = v.as_str().unwrap_or("").trim();
    let builtin = FlattenOptions::PRESETS.into_iter().find(|id| *id == name);
    let found = builtin
        .or_else(|| saved.iter().map(|p| p.name.as_str()).find(|n| n.eq_ignore_ascii_case(name)))
        .ok_or_else(|| bad(C, format!("unknown flattenerPreset `{name}` (high, medium, low or a saved one: see flattener.presets.list)")))?;
    Ok((found != DEFAULT_FLATTENER).then(|| found.to_string()))
}

/// `"transparent"` or `"white"`.
pub(crate) fn background_param(v: &Value, cmd: &str) -> Result<Background> {
    v.as_str().and_then(Background::parse).ok_or_else(|| bad(cmd, "backgroundContents must be transparent or white"))
}

/// `px` (every side), `[top, bottom, left, right]` or `{top?, bottom?, left?, right?}`.
pub(crate) fn bleed_param(v: &Value, current: [f64; 4], cmd: &str) -> Result<[f64; 4]> {
    let side = |x: &Value| x.as_f64().filter(|b| (0.0..=MAX_BLEED).contains(b));
    let err = || bad(cmd, format!("bleed must be 0–{MAX_BLEED} px: a number, [top, bottom, left, right] or {{top, bottom, left, right}}"));
    match v {
        Value::Number(_) => side(v).map(|b| [b; 4]).ok_or_else(err),
        Value::Array(a) if a.len() == 4 => {
            let mut out = [0.0; 4];
            for (o, x) in out.iter_mut().zip(a) {
                *o = side(x).ok_or_else(err)?;
            }
            Ok(out)
        }
        Value::Object(o) => {
            let mut out = current;
            for (k, x) in o {
                let i = ["top", "bottom", "left", "right"].iter().position(|s| s == k).ok_or_else(err)?;
                out[i] = side(x).ok_or_else(err)?;
            }
            Ok(out)
        }
        _ => Err(err()),
    }
}

fn grid_colors(v: &Value) -> Result<GridColors> {
    if let Some(name) = v.as_str() {
        return GridColorPreset::parse(name)
            .map(GridColors::Preset)
            .ok_or_else(|| bad(C, format!("unknown grid colours `{name}` (one of {})", GridColorPreset::ALL.map(GridColorPreset::id).join(", "))));
    }
    match v.as_array().filter(|a| a.len() == 2) {
        Some(a) => {
            let c = |i: usize| color_param(&a[i], &format!("gridColors[{i}]")).map_err(|e| bad(C, e));
            Ok(GridColors::Custom([c(0)?, c(1)?]))
        }
        None => Err(bad(C, "gridColors must be a preset word or two kdm.Color objects")),
    }
}

/// A quote pair: a two-character string or two one-character strings.
fn quote_pair(v: &Value) -> Option<[char; 2]> {
    let chars: Vec<char> = match v {
        Value::String(s) => s.chars().collect(),
        Value::Array(a) => a.iter().map(|x| x.as_str().and_then(|s| s.chars().next().filter(|_| s.chars().count() == 1))).collect::<Option<_>>()?,
        _ => return None,
    };
    match chars[..] {
        [a, b] if !a.is_control() && !b.is_control() && !a.is_whitespace() && !b.is_whitespace() => Some([a, b]),
        _ => None,
    }
}

fn quotes_param(v: &Value, mut q: Quotes) -> Result<Quotes> {
    let o = v.as_object().ok_or_else(|| bad(C, "quotes must be {double?, single?}"))?;
    for (k, x) in o {
        let pair = quote_pair(x).ok_or_else(|| bad(C, format!("quotes.{k} must be an opening and a closing quote, e.g. \"“”\"")))?;
        match k.as_str() {
            "double" => q.double = pair,
            "single" => q.single = pair,
            _ => return Err(bad(C, format!("unknown quotes key `{k}` (double, single)"))),
        }
    }
    Ok(q)
}

fn script_param(k: &str, v: &Value, mut m: ScriptMetrics) -> Result<ScriptMetrics> {
    let o = v.as_object().ok_or_else(|| bad(C, format!("{k} must be {{size?, position?}}")))?;
    for (key, x) in o {
        match key.as_str() {
            "size" => m.size = ratio(&format!("{k}.size"), x, 0.01, 5.0)?,
            "position" => m.position = ratio(&format!("{k}.position"), x, -5.0, 5.0)?,
            _ => return Err(bad(C, format!("unknown {k} key `{key}` (size, position)"))),
        }
    }
    Ok(m)
}

/// `position?: "normal"|"superscript"|"subscript"` and `smallCaps?: bool` from a character
/// command's params, in the document's Document Setup proportions.
pub(crate) fn script_params(p: &Value, setup: &DocSetup, cmd: &str) -> Result<(Option<CharPosition>, Option<Option<f64>>)> {
    let position = match p.get("position").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(match v.as_str().map(str::to_ascii_lowercase).as_deref() {
            Some("normal") => CharPosition::Normal,
            Some("superscript") => CharPosition::Superscript(setup.superscript),
            Some("subscript") => CharPosition::Subscript(setup.subscript),
            _ => return Err(bad(cmd, "position must be normal, superscript or subscript")),
        }),
    };
    let small_caps = match p.get("smallCaps").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(cmd, "smallCaps must be true or false"))?.then_some(setup.small_caps_size)),
    };
    Ok((position, small_caps))
}

/// A superscript or subscript in `setup`'s proportions.
fn position_in(setup: &DocSetup, p: CharPosition) -> CharPosition {
    match p {
        CharPosition::Normal => CharPosition::Normal,
        CharPosition::Superscript(_) => CharPosition::Superscript(setup.superscript),
        CharPosition::Subscript(_) => CharPosition::Subscript(setup.subscript),
    }
}

/// After the superscript, subscript or small caps proportions changed: every run (and character
/// style) using them takes the new ones.
fn restamp_scripts(d: &mut Document) {
    let uses = |st: &CharStyle| st.position != CharPosition::Normal || st.small_caps.is_some();
    let mut ids = vec![];
    d.walk(|n| {
        if let NodeKind::Text(t) = &n.kind
            && t.runs.iter().any(|r| uses(&r.style))
        {
            ids.push(n.id);
        }
    });
    let setup = d.setup.clone();
    for id in ids {
        if let Some(NodeKind::Text(t)) = d.node_mut(id).map(|n| &mut n.kind) {
            for st in t.runs.iter_mut().map(|r| &mut r.style).filter(|st| uses(st)) {
                st.position = position_in(&setup, st.position);
                st.small_caps = st.small_caps.map(|_| setup.small_caps_size);
            }
            super::typecmd::refresh_bounds(t);
        }
    }
    // Character styles store the attributes they set by their serialized names.
    for def in &mut d.char_styles {
        if let Some(v) = def.attrs.get_mut("position")
            && let Ok(p) = serde_json::from_value::<CharPosition>(v.clone())
        {
            *v = serde_json::to_value(position_in(&setup, p)).unwrap_or(Value::Null);
        }
        if let Some(v) = def.attrs.get_mut("smallCaps").filter(|v| v.is_number()) {
            *v = json!(kition_vector_doc::stored::percent::to_fraction(setup.small_caps_size));
        }
    }
}
