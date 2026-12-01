//! SVG encodings, profiles and embedded fonts through the engine: the options reach the file,
//! files in each encoding open again and read as text.

use serde_json::json;

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 100})).unwrap();
    s.execute("text.add", &json!({"x": 10, "y": 40, "text": "Grüße €"})).unwrap();
    s
}

/// `file.export {format: svg}` of the first artboard with the SVG options `svg`.
fn export_svg(s: &mut Session, svg: serde_json::Value) -> serde_json::Value {
    s.execute("file.export", &super::tests_svg::svg_params(svg, "svg")).unwrap()
}

#[test]
fn each_encoding_reopens_and_serializes_as_text() {
    let mut s = session();
    for (encoding, name, bom) in [("utf8", "UTF-8", false), ("utf16", "UTF-16", true), ("latin1", "ISO-8859-1", false)] {
        let r = export_svg(&mut s, json!({"encoding": encoding}));
        let text = super::tests_svg::svg_text(&r);
        assert!(text.contains("Grüße") && text.contains(&format!("encoding=\"{name}\"")), "{text}");
        let bytes = kition_vector_format::base64_decode(r["dataBase64"].as_str().unwrap()).unwrap();
        assert_eq!(bom, bytes.starts_with(&[0xfe, 0xff]), "{encoding}");
        assert_eq!(text.as_bytes() != bytes.as_slice(), encoding != "utf8", "{encoding}: the file's bytes are its text in UTF-8 only");
        for (file, data) in [("t.svg", bytes.clone()), ("t.svgz", kition_vector_svg::compress_bytes(&bytes))] {
            let mut o = Session::new();
            o.execute("file.open", &json!({"name": file, "dataBase64": kition_vector_format::base64_encode(&data)})).unwrap();
            let plain = o.execute("file.inspect", &json!({})).unwrap().to_string();
            assert!(plain.contains("Grüße €"), "{encoding} {file}: {plain}");
        }
    }
}

#[test]
fn profile_and_embedded_fonts_reach_the_writer() {
    let mut s = session();
    let tiny = export_svg(&mut s, json!({"profile": "tiny12", "styling": "css"}));
    let tiny = super::tests_svg::svg_text(&tiny);
    assert!(tiny.contains("baseProfile=\"tiny\"") && !tiny.contains("<style>"), "{tiny}");
    let fonts = export_svg(&mut s, json!({"embedFonts": true}));
    assert!(super::tests_svg::svg_text(&fonts).contains("@font-face{"));
    assert!(s.execute("file.export", &json!({"format": "svg", "profile": "svg2"})).is_err(), "unknown profiles are refused");
    assert!(s.execute("file.export", &json!({"format": "svg", "encoding": "ebcdic"})).is_err(), "unknown encodings are refused");
}

/// An SVG of chosen artboards holds the art over each, not every artboard's art; with no
/// artboard named (as Save writes it) the whole document's art is there.
#[test]
fn a_chosen_artboard_s_svg_holds_only_its_own_art() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 100, "height": 100, "artboards": 3})).unwrap();
    let x = |s: &Session, b: usize| s.doc().unwrap().doc.artboards[b].rect.x0;
    let (first, third) = (x(&s, 0), x(&s, 2));
    s.execute("shape.rectangle", &json!({"x": first + 10.0, "y": 10, "width": 30, "height": 30})).unwrap();
    s.execute("shape.ellipse", &json!({"x": third + 10.0, "y": 10, "width": 30, "height": 30})).unwrap();
    // A rectangle has straight sides only; the ellipse is curves.
    let shapes = |svg: &str| {
        let elements = ["<path", "<rect", "<circle", "<ellipse"].iter().map(|e| svg.matches(e).count()).sum::<usize>();
        (elements, svg.contains(" C") || svg.contains("<ellipse") || svg.contains("<circle"))
    };
    let text = super::tests_svg::svg_text;
    let third_only = text(&s.execute("file.export", &json!({"format": "svg", "useArtboards": true, "pages": "3"})).unwrap());
    assert_eq!(shapes(&third_only), (1, true), "{third_only}");
    let all = s.execute("file.export", &json!({"format": "svg", "useArtboards": true, "pages": "all"})).unwrap();
    let files: Vec<String> = all["files"].as_array().unwrap().iter().map(text).collect();
    assert_eq!(files.iter().map(|f| shapes(f)).collect::<Vec<_>>(), [(1, false), (0, false), (1, true)]);
    // Export for Screens names one artboard at a time the same way.
    let screen = text(&s.execute("file.export", &json!({"format": "svg", "pages": "1"})).unwrap());
    assert_eq!(shapes(&screen), (1, false));
    // The SVG encoder with no artboard named (as Save writes it).
    let whole = super::encode(&s.doc().unwrap().doc, "svg", &json!({})).unwrap();
    let whole = kition_vector_svg::text_of(&whole).unwrap().into_owned();
    assert_eq!(shapes(&whole).0, 2, "nothing named: the whole document's art");
}
