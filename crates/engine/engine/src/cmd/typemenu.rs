//! Type menu long tail (Change Case, Smart Punctuation, Convert To Area/Point Type, Type on a Path
//! Options, Fill with Placeholder Text, Insert Special/Whitespace/Break characters) and the text
//! commands of the Edit menu (Find and Replace, Find Next, Paste without Formatting).

use kition_vector_doc::{CharStyle, Document, Justify, NodeId, NodeKind, Quotes, TextKind, TextObject, TextRun};
use kition_vector_geom::{Affine, Rect, shapes};
use serde_json::{Value, json};

use super::typecmd::refresh_bounds;
use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "text.changeCase",
            "Change Case",
            ["Type", "Change Case"],
            None,
            "{case: \"upper\"|\"lower\"|\"title\"|\"sentence\", ids?} → {ids}",
            has_selection,
            change_case
        ),
        cmd!(
            "text.smartPunctuation",
            "Smart Punctuation…",
            ["Type"],
            None,
            "{quotes?: true (straight quotes become the Document Setup quotes), dashes?: true (-- → en dash, --- → em dash), ellipsis?: true (... → …), scope?: \"selection\"|\"document\"} → {changed}",
            has_doc,
            smart_punctuation
        ),
        cmd!(
            "text.convertToAreaType",
            "Convert To Area Type",
            ["Type"],
            None,
            "{ids?} point type → area type framed by its current layout bounds → {ids}",
            |s| ready(texts(s, &json!({}), "text.convertToAreaType")),
            to_area
        ),
        cmd!(
            "text.convertToPointType",
            "Convert To Point Type",
            ["Type"],
            None,
            "{ids?} area type → point type; soft line wraps become line breaks → {ids}",
            |s| ready(texts(s, &json!({}), "text.convertToPointType")),
            to_point
        ),
        cmd!(
            "text.pathOptions",
            "Type on a Path Options…",
            ["Type", "Type on a Path"],
            None,
            "{ids?, start?: 0..1, end?: 0..1|null, flip?: bool, effect?: rainbow|skew|ribbon3d|stairStep|gravity, alignToPath?: ascender|descender|center|baseline, spacing?: px} set the selected type on a path's options: start and end place its start and end brackets as fractions of the path's length (end null: the end of the path, or once round a closed path), and flip then turns the type to the other side of its path (the path runs the other way, the brackets swap ends); none given: query → the first object's {start, end, flip: false, effect, alignToPath, spacing}",
            has_selection,
            path_options
        ),
        cmd!(
            "text.fillPlaceholder",
            "Fill with Placeholder Text",
            ["Type"],
            None,
            "{ids?} replace selected text with placeholder text (area type is filled to its frame) → {ids}",
            |s| ready(texts(s, &json!({}), "text.fillPlaceholder")),
            fill_placeholder
        ),
        cmd!(
            "text.insert",
            "Insert Character",
            ["Type"],
            None,
            "{char: \"bullet\"|\"copyright\"|\"ellipsis\"|\"paragraph\"|\"registered\"|\"section\"|\"trademark\"|\"emDash\"|\"enDash\"|\"discretionaryHyphen\"|\"nonBreakingHyphen\"|\"doubleLeftQuote\"|\"doubleRightQuote\"|\"singleLeftQuote\"|\"singleRightQuote\"|\"emSpace\"|\"enSpace\"|\"hairSpace\"|\"sixthSpace\"|\"thinSpace\"|\"nonBreakingSpace\"|\"figureSpace\"|\"punctuationSpace\"|\"thirdSpace\"|\"quarterSpace\"|\"tab\"|\"forcedLineBreak\"|\"paragraphReturn\" | text: string} append to the selected text objects → {ids: the type objects typed into}",
            has_selection,
            insert_char
        ),
        cmd!(
            "edit.find",
            "Find…",
            ["Edit"],
            None,
            "{text, matchCase?: false, wholeWord?: false, backward?: false (the previous match)} select the next text object (after the selected one, wrapping; with backward the one before it) containing `text` → {count (the text objects containing it), current (the selected one among them, from 1; 0 when none), id|null}",
            has_doc,
            find
        ),
        cmd!(
            "edit.replace",
            "Replace…",
            ["Edit"],
            None,
            "{text, replacement?: \"\", matchCase?: false, wholeWord?: false, all?: false, ids?} replace `text` in the current match (the selected text object when it contains it, else the next one) and select the next match; with all in every text object (or ids) → {count (the text objects still containing it), current, replaced (how many were replaced)}. Matches never span style runs",
            has_doc,
            replace
        ),
        cmd!(
            "edit.pasteWithoutFormatting",
            "Paste without Formatting",
            ["Edit"],
            Some("Cmd+Alt+V"),
            "{center?, dx?, dy?, swatchConflict?} paste as edit.paste; pasted text takes the default character style (one run) and leaves its character and paragraph styles behind → {ids, added, merged, renamed}",
            has_clipboard,
            paste_plain
        ),
    ]
}

/// Text objects among `ids` and their descendants.
pub(crate) fn text_ids(d: &Document, ids: &[NodeId]) -> Vec<NodeId> {
    let mut out = vec![];
    for id in ids {
        if let Some(n) = d.node(*id) {
            n.walk(&mut |c| {
                if matches!(c.kind, NodeKind::Text(_)) && !out.contains(&c.id) {
                    out.push(c.id);
                }
            });
        }
    }
    out
}

fn texts(s: &Session, p: &Value, cmd: &str) -> Result<Vec<NodeId>> {
    let ids = targets(s, p)?;
    let t = text_ids(&s.doc()?.doc, &ids);
    if t.is_empty() {
        return Err(bad(cmd, "no text objects selected"));
    }
    Ok(t)
}

fn ids_json(ids: &[NodeId]) -> Value {
    json!({ "ids": ids.iter().map(|i| i.0).collect::<Vec<_>>() })
}

/// Rewrite every run of the given text objects with `f(run text, state)`.
fn edit_runs<S: Default>(s: &mut Session, label: &str, ids: &[NodeId], f: impl Fn(&str, &mut S) -> String) -> Result<usize> {
    s.edit(label, |d, _| {
        let mut changed = 0;
        for id in ids {
            let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) else { continue };
            let mut st = S::default();
            let mut any = false;
            // Inline graphics are art, not characters to rewrite.
            for r in t.runs.iter_mut().filter(|r| r.inline.is_none()) {
                let n = f(&r.text, &mut st);
                if n != r.text {
                    r.text = n;
                    any = true;
                }
            }
            if any {
                changed += 1;
                refresh_bounds(t);
            }
        }
        Ok(changed)
    })
}

// ---------- Change Case ----------

#[derive(Default)]
struct CaseState {
    /// Previous character (across runs).
    prev: Option<char>,
    /// Sentence start pending (sentence case).
    sentence: bool,
    started: bool,
}

fn change_case(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "text.changeCase";
    let case = str_param(p, "case").ok_or_else(|| bad(C, "missing case"))?.to_ascii_lowercase();
    if !["upper", "uppercase", "lower", "lowercase", "title", "sentence"].contains(&case.as_str()) {
        return Err(bad(C, "case must be upper|lower|title|sentence"));
    }
    let ids = texts(s, p, C)?;
    edit_runs::<CaseState>(s, "Change Case", &ids, |text, st| {
        if !st.started {
            st.started = true;
            st.sentence = true;
        }
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match case.as_str() {
                "upper" | "uppercase" => out.extend(c.to_uppercase()),
                "lower" | "lowercase" => out.extend(c.to_lowercase()),
                "title" => {
                    if st.prev.is_none_or(|p| p.is_whitespace() || matches!(p, '-' | '(' | '"' | '“' | '/')) {
                        out.extend(c.to_uppercase())
                    } else {
                        out.extend(c.to_lowercase())
                    }
                }
                _ => {
                    if c.is_alphabetic() && st.sentence {
                        out.extend(c.to_uppercase());
                        st.sentence = false;
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    if matches!(c, '.' | '!' | '?' | '\n') {
                        st.sentence = true;
                    }
                }
            }
            st.prev = Some(c);
        }
        out
    })?;
    Ok(ids_json(&ids))
}

// ---------- Smart Punctuation ----------

#[derive(Default)]
struct PunctState {
    prev: Option<char>,
}

/// Dashes (`--` en, `---` em), ellipses and, with `quotes`, typographer's quotes.
pub(crate) fn smarten(text: &str, prev: &mut Option<char>, quotes: Option<&Quotes>, dashes: bool, ellipsis: bool) -> String {
    let mut s = text.to_string();
    if dashes {
        s = s.replace("---", "—").replace("--", "–");
    }
    if ellipsis {
        s = s.replace("...", "…");
    }
    match quotes {
        Some(q) => q.apply(&s, prev),
        None => {
            *prev = s.chars().last().or(*prev);
            s
        }
    }
}

fn smart_punctuation(s: &mut Session, p: &Value) -> Result<Value> {
    let (d, e) = (bool_or(p, "dashes", true)?, bool_or(p, "ellipsis", true)?);
    let st = s.doc()?;
    // Quotes in the document's style (Document Setup → Type).
    let q = bool_or(p, "quotes", true)?.then_some(st.doc.setup.quotes);
    // `scope: "selection"` takes the selected text only: with nothing selected there is none (the
    // default, no scope, is the selection or else the whole document, as the dialog offers).
    let scope = match p.get("scope").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => match v.as_str() {
            Some(sc @ ("selection" | "document")) => Some(sc),
            _ => return Err(bad("text.smartPunctuation", format!("`scope` must be \"selection\" or \"document\", not {v}"))),
        },
    };
    if scope == Some("selection") && st.selection.is_empty() {
        return Err(bad("text.smartPunctuation", "scope \"selection\": select the text to change"));
    }
    let ids = if scope == Some("document") || st.selection.is_empty() {
        let mut v = vec![];
        st.doc.walk(|n| {
            if matches!(n.kind, NodeKind::Text(_)) {
                v.push(n.id)
            }
        });
        v
    } else {
        text_ids(&st.doc, &st.selection.objects)
    };
    let n = edit_runs::<PunctState>(s, "Smart Punctuation", &ids, |text, st| smarten(text, &mut st.prev, q.as_ref(), d, e))?;
    Ok(json!({ "changed": n }))
}

// ---------- Area / Point conversion ----------

fn to_area(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = texts(s, p, "text.convertToAreaType")?;
    s.edit("Convert To Area Type", |d, _| {
        for id in &ids {
            let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) else { continue };
            if !matches!(t.kind, TextKind::Point) {
                continue;
            }
            let lay = kition_vector_text::layout(kition_vector_text::FontDb::global(), t);
            let b = if lay.bounds.area() > 0.0 { lay.bounds } else { t.estimate_bounds() };
            let size = t.first_style().size;
            // A little slack on the right so the text doesn't rewrap.
            let top = lay.lines.first().map(|l| l.baseline - l.ascent).unwrap_or(b.y0).min(b.y0);
            let slack = size * 0.5;
            // Slack goes where the alignment leaves room, so the text doesn't move or rewrap.
            let (sl, sr) = match t.para_at(0).justify {
                Justify::Center | Justify::JustifyCenter => (slack * 0.5, slack * 0.5),
                Justify::Right | Justify::JustifyRight => (slack, 0.0),
                Justify::Auto if lay.lines.first().is_some_and(|l| l.rtl) => (slack, 0.0),
                _ => (0.0, slack),
            };
            let frame = Rect::new(b.x0 - sl, top, b.x1 + sr, b.y1.max(top + 1.0));
            t.kind = TextKind::Area { frame: shapes::rectangle(frame) };
            refresh_bounds(t);
        }
        Ok(())
    })?;
    Ok(ids_json(&ids))
}

/// (run, byte within the run) for a byte offset into the plain text.
fn locate(runs: &[TextRun], byte: usize) -> Option<(usize, usize)> {
    let mut off = 0;
    for (i, r) in runs.iter().enumerate() {
        if byte < off + r.text.len() {
            return Some((i, byte - off));
        }
        off += r.text.len();
    }
    None
}

fn to_point(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = texts(s, p, "text.convertToPointType")?;
    s.edit("Convert To Point Type", |d, _| {
        for id in &ids {
            let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) else { continue };
            let TextKind::Area { frame } = &t.kind else { continue };
            let fb = frame.bounds().unwrap_or_default();
            let lay = kition_vector_text::layout(kition_vector_text::FontDb::global(), t);
            let plain = t.plain_text();
            let baseline = lay.lines.first().map(|l| l.baseline).unwrap_or(fb.y0 + t.first_style().size * 0.8);
            // Soft wraps → explicit breaks (replace the space before the wrap when there is one).
            let mut breaks: Vec<usize> =
                lay.lines.iter().skip(1).map(|l| l.start).filter(|&b| b > 0 && plain.as_bytes().get(b - 1) != Some(&b'\n')).collect();
            breaks.sort_unstable();
            breaks.dedup();
            for b in breaks.into_iter().rev() {
                // Each wrapped line becomes a paragraph with its paragraph's attributes.
                if plain.as_bytes().get(b - 1) == Some(&b' ') {
                    if let Some((ri, bi)) = locate(&t.runs, b - 1) {
                        t.splice_paras(b - 1, b, "\n");
                        t.runs[ri].text.replace_range(bi..bi + 1, "\n");
                    }
                } else if let Some((ri, bi)) = locate(&t.runs, b) {
                    t.splice_paras(b, b, "\n");
                    // Never inside an inline graphic's run: at the end of the run before it, or a
                    // run of its own.
                    match t.runs.get(ri) {
                        Some(r) if r.inline.is_some() => match ri.checked_sub(1).and_then(|p| t.runs.get_mut(p)) {
                            Some(prev) if prev.inline.is_none() => prev.text.push('\n'),
                            _ => {
                                let style = t.runs.get(ri).map(|r| r.style.clone()).unwrap_or_default();
                                t.runs.insert(ri, TextRun::new("\n", style));
                            }
                        },
                        _ => t.runs[ri].text.insert(bi, '\n'),
                    }
                }
            }
            // The point origin sits where the alignment anchors the first line.
            let p0 = t.para_at(0);
            let (x0, x1) =
                lay.lines.first().map_or((fb.x0, fb.x1), |l| (l.avail.0 - p0.left_indent - p0.first_line_indent, l.avail.1 + p0.right_indent));
            let ox = match p0.justify {
                Justify::Center | Justify::JustifyCenter => (x0 + x1) * 0.5,
                Justify::Right | Justify::JustifyRight => x1,
                Justify::Auto if lay.lines.first().is_some_and(|l| l.rtl) => x1,
                _ => x0,
            };
            t.kind = TextKind::Point;
            t.xf *= Affine::translate((ox, baseline));
            refresh_bounds(t);
        }
        Ok(())
    })?;
    Ok(ids_json(&ids))
}

/// The options `text.pathOptions` sets; with none of them given it queries.
const PATH_OPTIONS: [&str; 6] = ["start", "end", "flip", "effect", "alignToPath", "spacing"];

/// Type on a path's text, if `n` is type on a path.
fn path_text(n: Option<&kition_vector_doc::Node>) -> Option<&TextObject> {
    match n.map(|n| &n.kind) {
        Some(NodeKind::Text(t)) if matches!(t.kind, TextKind::OnPath { .. }) => Some(t),
        _ => None,
    }
}

/// Type on a Path Options of `t`, as `text.pathOptions` takes them (`flip` is an action: false).
fn path_options_of(t: &TextObject) -> Value {
    let (start, end) = match &t.kind {
        TextKind::OnPath { start, end, .. } => (*start, *end),
        _ => (0.0, None),
    };
    json!({
        "start": start,
        "end": end,
        "flip": false,
        "effect": t.path_effect.id(),
        "alignToPath": t.path_align.id(),
        "spacing": t.path_spacing,
    })
}

fn path_options(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "text.pathOptions";
    let ids: Vec<NodeId> = {
        let d = &s.doc()?.doc;
        texts(s, p, C)?.into_iter().filter(|i| path_text(d.node(*i)).is_some()).collect()
    };
    let first = *ids.first().ok_or_else(|| bad(C, "select type on a path"))?;
    let options = |s: &Session| -> Result<Value> {
        let t = path_text(s.doc()?.doc.node(first)).ok_or_else(|| bad(C, "select type on a path"))?;
        Ok(path_options_of(t))
    };
    if !PATH_OPTIONS.iter().any(|k| p.get(k).is_some()) {
        return options(s);
    }
    // A bracket: a fraction of the path's length.
    let fraction = |k: &str| -> Result<Option<f64>> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().filter(|x| x.is_finite()).map(|x| Some(x.clamp(0.0, 1.0))).ok_or_else(|| bad(C, format!("`{k}` is a number 0..1"))),
        }
    };
    let start = fraction("start")?;
    // `end: null` puts the end bracket back at the end of the path.
    let end = p.get("end").map(|_| fraction("end")).transpose()?;
    let flip = bool_or(p, "flip", false)?;
    let effect = match str_param(p, "effect") {
        Some(e) => Some(kition_vector_doc::PathEffect::parse(e).ok_or_else(|| {
            bad(
                C,
                format!(
                    "`effect` must be one of {}, not `{e}`",
                    kition_vector_doc::PathEffect::ALL.map(kition_vector_doc::PathEffect::id).join(", ")
                ),
            )
        })?),
        None => None,
    };
    let align = match str_param(p, "alignToPath") {
        Some(a) => Some(kition_vector_doc::PathAlign::parse(a).ok_or_else(|| {
            bad(
                C,
                format!(
                    "`alignToPath` must be one of {}, not `{a}`",
                    kition_vector_doc::PathAlign::ALL.map(kition_vector_doc::PathAlign::id).join(", ")
                ),
            )
        })?),
        None => None,
    };
    let spacing = p.get("spacing").and_then(Value::as_f64).filter(|x| x.is_finite()).map(|x| x.clamp(-1000.0, 1000.0));
    s.edit("Type on a Path Options", |d, _| {
        for id in &ids {
            let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) else { continue };
            let TextKind::OnPath { start: st, end: en, .. } = &mut t.kind else { continue };
            if let Some(v) = start {
                *st = v;
            }
            if let Some(v) = end {
                *en = v;
            }
            // After the brackets: they are given on the path as it runs before the flip.
            if flip {
                t.flip_on_path();
            }
            if let Some(e) = effect {
                t.path_effect = e;
            }
            if let Some(a) = align {
                t.path_align = a;
            }
            if let Some(v) = spacing {
                t.path_spacing = v;
            }
            refresh_bounds(t);
        }
        Ok(())
    })?;
    options(s)
}

// ---------- placeholder / insert ----------

/// Kition Vector's own placeholder copy (not the classical Latin text).
pub(crate) const PLACEHOLDER: &str = "Sample copy flows here while the layout takes shape. Swap these words for real text once the \
design is settled. Every line is only a stand-in that shows size, rhythm and colour. Headlines, captions and body text all \
start as rough drafts like this one. Keep going until the frame is full and the page feels balanced.";

fn fill_placeholder(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = texts(s, p, "text.fillPlaceholder")?;
    s.edit("Fill with Placeholder Text", |d, _| {
        for id in &ids {
            if let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) {
                fill_with_placeholder(t);
            }
        }
        Ok(())
    })?;
    Ok(ids_json(&ids))
}

/// Replace `t`'s text with placeholder text in its first style: area type is filled to its frame,
/// other type gets a sentence (Type › Fill with Placeholder Text, and new type with Preferences ›
/// Type › Fill New Type Objects With Placeholder Text).
pub(crate) fn fill_with_placeholder(t: &mut TextObject) {
    let style = t.first_style();
    let text = match &t.kind {
        TextKind::Area { frame } => {
            let b = frame.bounds().unwrap_or_default();
            let chars_per_line = (b.width() / (style.size * 0.5)).max(1.0);
            let lines = (b.height() / style.effective_leading()).max(1.0);
            let want = (chars_per_line * lines) as usize;
            let mut out = String::new();
            for (i, w) in PLACEHOLDER.split(' ').cycle().enumerate() {
                if out.len() >= want || i >= 10_000 {
                    break;
                }
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(w);
            }
            out
        }
        _ => PLACEHOLDER.split(". ").next().unwrap_or(PLACEHOLDER).to_string() + ".",
    };
    t.runs = vec![TextRun { text, style, inline: None }];
    refresh_bounds(t);
}

/// The names `text.insert` takes for `char` (as [`special_char`] reads them).
const SPECIAL_CHARS: [&str; 26] = [
    "bullet",
    "copyright",
    "ellipsis",
    "paragraph",
    "registered",
    "section",
    "trademark",
    "emDash",
    "enDash",
    "discretionaryHyphen",
    "nonBreakingHyphen",
    "doubleLeftQuote",
    "doubleRightQuote",
    "singleLeftQuote",
    "singleRightQuote",
    "emSpace",
    "enSpace",
    "hairSpace",
    "sixthSpace",
    "thinSpace",
    "nonBreakingSpace",
    "figureSpace",
    "punctuationSpace",
    "thirdSpace",
    "quarterSpace",
    "tab",
];

pub(crate) fn special_char(name: &str) -> Option<&'static str> {
    Some(match name {
        "bullet" => "•",
        "copyright" => "©",
        "ellipsis" => "…",
        "paragraph" => "¶",
        "registered" => "®",
        "section" => "§",
        "trademark" => "™",
        "emDash" => "—",
        "enDash" => "–",
        "discretionaryHyphen" => "\u{00AD}",
        "nonBreakingHyphen" => "\u{2011}",
        "doubleLeftQuote" => "“",
        "doubleRightQuote" => "”",
        "singleLeftQuote" => "‘",
        "singleRightQuote" => "’",
        "emSpace" => "\u{2003}",
        "enSpace" => "\u{2002}",
        "hairSpace" => "\u{200A}",
        "sixthSpace" => "\u{2006}",
        "thinSpace" => "\u{2009}",
        "nonBreakingSpace" => "\u{00A0}",
        "figureSpace" => "\u{2007}",
        "punctuationSpace" => "\u{2008}",
        "thirdSpace" => "\u{2004}",
        "quarterSpace" => "\u{2005}",
        "tab" => "\t",
        // Our text model breaks lines at paragraph returns only.
        "forcedLineBreak" | "paragraphReturn" => "\n",
        _ => return None,
    })
}

fn insert_char(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "text.insert";
    let text = match (str_param(p, "char"), str_param(p, "text")) {
        (Some(c), _) => special_char(c)
            .ok_or_else(|| bad(C, format!("`char` must be one of {}, not `{c}` (or give the characters as `text`)", SPECIAL_CHARS.join(", "))))?
            .to_string(),
        (None, Some(t)) => t.to_string(),
        _ => return Err(bad(C, "give `char` or `text`")),
    };
    let ids = texts(s, p, C)?;
    s.edit("Typing", |d, _| {
        for id in &ids {
            let Some(NodeKind::Text(t)) = d.node_mut(*id).map(|n| &mut n.kind) else { continue };
            match t.runs.last_mut() {
                Some(r) if r.inline.is_none() => r.text.push_str(&text),
                // After an inline graphic: a run of its own, in its style.
                Some(r) => {
                    let style = r.style.clone();
                    t.runs.push(TextRun::new(text.clone(), style));
                }
                None => t.runs.push(TextRun { text: text.clone(), style: CharStyle::default(), inline: None }),
            }
            refresh_bounds(t);
        }
        Ok(())
    })?;
    Ok(ids_json(&ids))
}

// ---------- Find and Replace ----------

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte ranges of `needle` in `hay`.
pub(crate) fn find_all(hay: &str, needle: &str, match_case: bool, whole_word: bool) -> Vec<(usize, usize)> {
    let nc: Vec<char> = needle.chars().collect();
    if nc.is_empty() {
        return vec![];
    }
    let hc: Vec<(usize, char)> = hay.char_indices().collect();
    let eq = |a: char, b: char| if match_case { a == b } else { a == b || a.to_lowercase().eq(b.to_lowercase()) };
    let mut out = vec![];
    let mut i = 0;
    while i + nc.len() <= hc.len() {
        if (0..nc.len()).all(|k| eq(hc[i + k].1, nc[k])) {
            let before = i.checked_sub(1).map(|j| hc[j].1);
            let after = hc.get(i + nc.len()).map(|x| x.1);
            if !whole_word || (!before.is_some_and(is_word) && !after.is_some_and(is_word)) {
                let start = hc[i].0;
                let end = hc.get(i + nc.len()).map(|x| x.0).unwrap_or(hay.len());
                out.push((start, end));
                i += nc.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

fn all_texts(d: &Document) -> Vec<NodeId> {
    let mut v = vec![];
    for l in d.layers.iter().filter(|l| l.visible && !l.locked) {
        l.walk(&mut |n| {
            if matches!(n.kind, NodeKind::Text(_)) && n.visible && !n.locked {
                v.push(n.id);
            }
        });
    }
    v
}

/// The search `edit.find` and `edit.replace` share: the text, and how it matches.
struct Query {
    text: String,
    match_case: bool,
    whole_word: bool,
}

impl Query {
    fn of(cmd: &str, p: &Value) -> Result<Self> {
        let text = str_param(p, "text").filter(|f| !f.is_empty()).ok_or_else(|| bad(cmd, "missing `text`"))?.to_string();
        Ok(Self { text, match_case: bool_or(p, "matchCase", false)?, whole_word: bool_or(p, "wholeWord", false)? })
    }

    /// How often it occurs in text object `id` of `d` (0 for another object).
    fn hits(&self, d: &Document, id: NodeId) -> usize {
        match d.node(id).map(|n| &n.kind) {
            Some(NodeKind::Text(t)) => t.runs.iter().map(|r| find_all(&r.text, &self.text, self.match_case, self.whole_word).len()).sum(),
            _ => 0,
        }
    }

    /// The text objects that contain it, in stacking order.
    fn matches(&self, d: &Document) -> Vec<NodeId> {
        all_texts(d).into_iter().filter(|id| self.hits(d, *id) > 0).collect()
    }
}

/// `{count, current}`: how many text objects contain the query, and which of them is selected (from 1; 0: none).
fn find_answer(s: &Session, q: &Query) -> Result<Value> {
    let st = s.doc()?;
    let found = q.matches(&st.doc);
    let current = st.selection.objects.first().and_then(|id| found.iter().position(|x| x == id)).map_or(0, |i| i + 1);
    let id = (current > 0).then(|| found[current - 1].0);
    Ok(json!({ "count": found.len(), "current": current, "id": id }))
}

/// Selects the text object containing the query after the selected one (before it with
/// `backward`), wrapping; nothing changes when none does.
fn select_next(s: &mut Session, q: &Query, backward: bool) -> Result<()> {
    let st = s.doc()?;
    let all = all_texts(&st.doc);
    let n = all.len();
    if n == 0 {
        return Ok(());
    }
    let cur = st.selection.objects.first().and_then(|id| all.iter().position(|x| x == id));
    let step = |k: usize| match (cur, backward) {
        (Some(c), false) => (c + 1 + k) % n,
        (Some(c), true) => (c + n - 1 - k % n) % n,
        (None, false) => k % n,
        (None, true) => (n - 1 - k % n) % n,
    };
    let hit = (0..n).map(|k| all[step(k)]).find(|id| q.hits(&st.doc, *id) > 0);
    if let Some(id) = hit {
        s.select(|_, sel| sel.set([id]))?;
    }
    Ok(())
}

fn find(s: &mut Session, p: &Value) -> Result<Value> {
    let q = Query::of("edit.find", p)?;
    select_next(s, &q, bool_or(p, "backward", false)?)?;
    find_answer(s, &q)
}

fn replace(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "edit.replace";
    let q = Query::of(C, p)?;
    let rep = str_param(p, "replacement").unwrap_or("").to_string();
    let st = s.doc()?;
    let ids = if bool_or(p, "all", false)? {
        match ids_param(p, "ids")? {
            Some(v) => text_ids(&st.doc, &v),
            None => all_texts(&st.doc),
        }
    } else {
        // The current match: the selected text object when it holds one, else the next that does.
        let selected = st.selection.objects.first().copied().filter(|id| q.hits(&st.doc, *id) > 0);
        if selected.is_none() {
            select_next(s, &q, false)?;
        }
        let st = s.doc()?;
        st.selection.objects.first().copied().filter(|id| q.hits(&st.doc, *id) > 0).into_iter().collect()
    };
    let st = s.doc()?;
    let replaced: usize = ids.iter().map(|id| q.hits(&st.doc, *id)).sum();
    if replaced > 0 {
        edit_runs::<()>(s, "Replace", &ids, |text, _| {
            let mut out = String::with_capacity(text.len());
            let mut last = 0;
            for (a, b) in find_all(text, &q.text, q.match_case, q.whole_word) {
                out.push_str(&text[last..a]);
                out.push_str(&rep);
                last = b;
            }
            out.push_str(&text[last..]);
            out
        })?;
        if !bool_or(p, "all", false)? {
            select_next(s, &q, false)?;
        }
    }
    let mut out = find_answer(s, &q)?;
    out["replaced"] = json!(replaced);
    Ok(out)
}

// ---------- Paste without Formatting ----------

fn strip_formatting(n: &mut kition_vector_doc::Node) {
    if let NodeKind::Text(t) = &mut n.kind {
        let text = t.plain_text();
        t.runs = vec![TextRun { text, style: CharStyle::default(), inline: None }];
        t.set_all_paras(Default::default());
        refresh_bounds(t);
    }
    if let Some(ch) = n.children_mut() {
        for c in ch.iter_mut() {
            strip_formatting(std::sync::Arc::make_mut(c));
        }
    }
}

fn paste_plain(s: &mut Session, p: &Value) -> Result<Value> {
    let saved = s.clipboard.nodes.clone();
    for n in &mut s.clipboard.nodes {
        strip_formatting(n);
    }
    let paste = find_command("edit.paste").map(|c| c.run).ok_or_else(|| EngineError::Other("paste unavailable".into()))?;
    let r = paste(s, p);
    s.clipboard.nodes = saved;
    if r.is_ok()
        && let Some(e) = s.active_mut().and_then(|d| d.history.undo.last_mut())
    {
        e.label = "Paste without Formatting".into();
    }
    r
}
