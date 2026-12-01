//! File → Properties (`file.properties`, KitCommon CM-S10): the facts of the document (artboards,
//! objects, colour mode, units, dates) and its descriptive metadata a person may change (title,
//! author, description, keywords, rating, copyright). The SVG (with `metadata`), PDF and PNG
//! writers carry the metadata.

use kition_vector_doc::metadata::{MAX_RATING, iso8601};
use kition_vector_doc::{ColorMode, CopyrightStatus, DocMetadata, Document};
use serde_json::{Map, Value, json};

use super::*;

const C: &str = "file.properties";
/// Longest text field, in characters.
const MAX_TEXT: usize = 65_536;
/// Longest keyword, in characters.
const MAX_KEYWORD: usize = 256;
const MAX_KEYWORDS: usize = 1000;

/// The metadata a person may change, every value as text (`keywords` comma-separated, `rating`
/// 0 to 5): what `file.properties` answers under `metadata`, and the names `set` takes.
fn metadata_json(d: &Document) -> Value {
    let m = &d.metadata;
    json!({
        "title": d.title,
        "author": m.author,
        "authorTitle": m.author_title,
        "description": m.description,
        "keywords": m.keywords.join(", "),
        "rating": m.rating.to_string(),
        "copyrightStatus": m.copyright_status.id(),
        "copyrightNotice": m.copyright_notice,
        "copyrightUrl": m.copyright_url,
    })
}

/// The document's facts, `{label, value}` each: what it holds and how it is set up.
fn facts_json(d: &Document) -> Value {
    let mut facts = vec![json!({ "label": "Artboards", "value": d.artboards.len().to_string() })];
    if let Some(first) = d.artboards.first() {
        let (w, h) = (first.rect.width(), first.rect.height());
        facts.push(json!({ "label": "Artboard size", "value": format!("{} × {} pt", (w * 100.0).round() / 100.0, (h * 100.0).round() / 100.0) }));
    }
    facts.push(json!({ "label": "Objects", "value": d.node_count().to_string() }));
    facts.push(json!({ "label": "Color mode", "value": match d.color_mode { ColorMode::Rgb => "RGB", ColorMode::Cmyk => "CMYK" } }));
    facts.push(json!({ "label": "Units", "value": d.units.label() }));
    let m = &d.metadata;
    if let Some(created) = m.created {
        facts.push(json!({ "label": "Created", "value": iso8601(created) }));
    }
    if let Some(modified) = m.modified {
        facts.push(json!({ "label": "Modified", "value": iso8601(modified) }));
    }
    Value::Array(facts)
}

/// `file.properties`: without `set`, the document's facts and metadata → `{facts, metadata}`; with
/// `set` (an object of the metadata to change), the fields given change in one undo step, and the
/// answer is the same after it.
pub(crate) fn properties(s: &mut Session, p: &Value) -> Result<Value> {
    let empty = Map::new();
    let o = match p.get("set") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(o)) => o,
        Some(_) => return Err(bad(C, "set must be an object of the metadata to change")),
    };
    let d = &s.doc()?.doc;
    let (mut title, mut m) = (d.title.clone(), d.metadata.clone());
    for (k, v) in o {
        apply(&mut title, &mut m, k, v)?;
    }
    if title != d.title || m != d.metadata {
        // Only the fields given are written: the others stay as the document has them.
        s.edit("Properties", |d, _| {
            for (k, v) in o {
                apply(&mut d.title, &mut d.metadata, k, v)?;
            }
            Ok(())
        })?;
    }
    let d = &s.doc()?.doc;
    Ok(json!({ "facts": facts_json(d), "metadata": metadata_json(d) }))
}

fn apply(title: &mut String, m: &mut DocMetadata, k: &str, v: &Value) -> Result<()> {
    match k {
        "title" => {
            *title = text(k, v, false)?;
            if title.is_empty() {
                return Err(bad(C, "title can't be empty"));
            }
        }
        "author" => m.author = text(k, v, false)?,
        "authorTitle" => m.author_title = text(k, v, false)?,
        "description" => m.description = text(k, v, true)?,
        "keywords" => m.keywords = keywords(v)?,
        "rating" => {
            let given = match v {
                Value::String(text) if text.trim().is_empty() => Some(0),
                Value::String(text) => text.trim().parse::<u64>().ok(),
                _ => v.as_u64(),
            };
            m.rating = given
                .filter(|r| *r <= u64::from(MAX_RATING))
                .and_then(|r| u8::try_from(r).ok())
                .ok_or_else(|| bad(C, format!("rating must be a whole number from 0 to {MAX_RATING}")))?
        }
        "copyrightStatus" => {
            m.copyright_status =
                v.as_str().and_then(CopyrightStatus::parse).ok_or_else(|| bad(C, "copyrightStatus must be unknown, copyrighted or publicDomain"))?
        }
        "copyrightNotice" => m.copyright_notice = text(k, v, true)?,
        "copyrightUrl" => {
            let url = text(k, v, false)?;
            if url.chars().any(char::is_whitespace) || url.chars().count() > 2048 {
                return Err(bad(C, "copyrightUrl must be a URL (no spaces, at most 2048 characters)"));
            }
            m.copyright_url = url;
        }
        _ => {
            return Err(bad(
                C,
                format!(
                    "unknown metadata `{k}`: title, author, authorTitle, description, keywords, rating, copyrightStatus, copyrightNotice or copyrightUrl"
                ),
            ));
        }
    }
    Ok(())
}

/// A trimmed text value (`null` clears it); line breaks only where `multiline`, no other control
/// characters.
fn text(k: &str, v: &Value, multiline: bool) -> Result<String> {
    let s = match v {
        Value::Null => "",
        Value::String(s) => s.trim(),
        _ => return Err(bad(C, format!("{k} must be text"))),
    };
    if s.chars().count() > MAX_TEXT {
        return Err(bad(C, format!("{k} is too long (at most {MAX_TEXT} characters)")));
    }
    if s.chars().any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t'))) {
        return Err(bad(C, format!("{k} has control characters{}", if multiline { "" } else { " or line breaks" })));
    }
    Ok(s.to_string())
}

/// Keywords from a list or a comma- or semicolon-separated string: trimmed, each once (ignoring
/// case), empty ones dropped.
fn keywords(v: &Value) -> Result<Vec<String>> {
    let parts: Vec<String> = match v {
        Value::Null => vec![],
        Value::String(s) => s.split([',', ';']).map(str::to_string).collect(),
        Value::Array(a) => a.iter().map(|x| text("keywords", x, false)).collect::<Result<_>>()?,
        _ => return Err(bad(C, "keywords must be a list of words or a comma-separated string")),
    };
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = vec![];
    for k in parts.iter().map(|k| k.trim()).filter(|k| !k.is_empty()) {
        if k.chars().count() > MAX_KEYWORD || k.chars().any(char::is_control) {
            return Err(bad(C, format!("keywords must be at most {MAX_KEYWORD} characters, without control characters")));
        }
        if seen.insert(k.to_lowercase()) {
            out.push(k.to_string());
        }
        if out.len() > MAX_KEYWORDS {
            return Err(bad(C, format!("at most {MAX_KEYWORDS} keywords")));
        }
    }
    Ok(out)
}
