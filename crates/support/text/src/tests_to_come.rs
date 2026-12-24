//! Fonts that are not here until a text needs them: a text gets the face it would get with every
//! one here, and only what it is shaped, measured or drawn with is asked for.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use kition_fontbook::packaged::describe;
use kition_fontbook::testing::TestFont;

use super::*;
use crate::fontdb::lent_faces;
use crate::layout;

const FAMILIES: &[&str] = &[
    "Source Sans 3",
    "source sans 3",
    "Source Serif 4",
    "Inter",
    "JetBrains Mono",
    "Lora",
    "Bricolage Grotesque",
    "Arimo",
    "Tinos",
    "Cousine",
    "Ma Shan Zheng",
    "Droid Sans Fallback",
    "NanumGothic",
    "나눔고딕",
    "SourceSans3-Semibold",
    "Tinos-BoldItalic",
    "Lora-Bold",
    "Inter Medium",
    "No Such Font",
];
const STYLES: &[&str] = &["Regular", "Bold", "Italic", "Bold Italic", "Semibold", "SemiBold", "Medium", "Light", "Black", ""];
/// Latin, Greek, Cyrillic, Hebrew, Chinese, Japanese, Korean, a sign, an arrow, Thai, a picture.
const CHARACTERS: &str = "Aé…αЖשﬁ中文の한안→■☑ก😀";

/// The files of the package: Kition Vector's own fonts, and those of the kition-fonts checkout
/// next to the repository. `None` (and a note) without one.
fn files() -> Option<Vec<(&'static str, Vec<u8>)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let fonts = std::env::var_os("KITION_FONTS_DIR").map_or_else(|| root.join("../kition-fonts"), PathBuf::from).join("fonts");
    let folders: Vec<PathBuf> = std::fs::read_dir(&fonts).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    let read = |file: &str| {
        let own = root.join("assets/fonts").join(file);
        std::iter::once(own).chain(folders.iter().map(|folder| folder.join(file))).find_map(|path| std::fs::read(path).ok())
    };
    let found: Option<Vec<_>> = PACKAGE.iter().map(|font| Some((font.file, read(font.file)?))).collect();
    if found.is_none() {
        eprintln!("skipped: no kition-fonts checkout next to the repository");
    }
    found
}

/// What a face is, whether its file is here or not.
fn said(face: &FontFace) -> String {
    let (family, style, version, native) = (&face.family, &face.style, &face.version, &face.native_family);
    format!("{family} | {style} | {} {} | {version} | {native:?} | {:?}", face.weight, face.italic, face.traits)
}

/// Every answer the database gives to the lookups above.
fn answers(db: &FontDb) -> Vec<String> {
    let mut all = vec![format!("{:?}", db.families()), format!("{:?}", db.menu_family_list())];
    for family in FAMILIES {
        all.push(format!("{family}: {} {:?} {:?}", db.has_family(family), db.styles(family), db.family_traits(family)));
        all.push(format!("{family}: {:?} {}", db.canonical(family, "Bold"), db.family_display_name(family, false)));
        all.push(format!("{family}: {:?} {:?}", db.find_family(family), db.find_postscript(family).map(|face| said(&face))));
        for style in STYLES {
            let Some((face, how)) = db.resolve(family, style) else { continue };
            all.push(format!("{family} {style}: {} {how:?}", said(&face)));
            for c in CHARACTERS.chars() {
                let instead = db.fallback_for(c, face.id()).map(|face| said(&face));
                all.push(format!("{family} {style} {c}: {} {} {instead:?}", face.covers(c), db.can_draw(c)));
            }
        }
    }
    all
}

/// The first answer that differs, with what was expected.
fn first_difference(found: &[String], expected: &[String]) -> Option<String> {
    let other = found.iter().zip(expected).find(|(found, expected)| found != expected);
    other
        .map(|(found, expected)| format!("{found}\nexpected {expected}"))
        .or_else(|| (found.len() != expected.len()).then(|| "more answers".to_owned()))
}

fn text(family: &str, style: &str, says: &str) -> TextObject {
    let style = CharStyle { font_family: family.into(), font_style: style.into(), ..CharStyle::default() };
    TextObject::point(kurbo::Point::ZERO, says, style)
}

/// The faces a text is drawn in, in order, each once.
fn drawn_in(db: &FontDb, t: &TextObject) -> Vec<String> {
    let mut faces: Vec<String> = Vec::new();
    for glyph in layout(db, t).glyphs {
        let face = db.face_by_id(glyph.font_id).unwrap();
        let name = format!("{} {}{}", face.family, face.style, if face.is_lent() { " lent" } else { "" });
        if faces.last() != Some(&name) {
            faces.push(name);
        }
    }
    faces
}

#[test]
fn the_package_is_described_as_its_files_are() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/fonts");
    for font in own::ALL {
        let data = std::fs::read(assets.join(font.file)).unwrap();
        assert!(describe(font.file, &data).is_some_and(|description| description == **font), "{}", font.file);
    }
    for (file, data) in files().unwrap_or_default() {
        let font = PACKAGE.iter().find(|font| font.file == file).unwrap();
        assert!(describe(file, &data).is_some_and(|description| description == **font), "{file}");
    }
}

/// `src/package_styles.rs`, from the files; `WRITE_PACKAGE_STYLES=1` writes it.
#[test]
fn the_styles_of_the_package_are_described_as_its_files_say() {
    let Some(files) = files() else { return };
    let mut table = "// Written by the test `the_styles_of_the_package_are_described_as_its_files_say`\n\
                     // (`WRITE_PACKAGE_STYLES=1`); not edited by hand.\n\n\
                     pub(super) static STYLES: &[(&str, &[Style])] = &[\n"
        .to_owned();
    for (file, data) in files {
        writeln!(table, "    ({file:?}, &[").unwrap();
        for face in lent_faces(data, &[]) {
            let (keys, traits) = (face.keys(), face.traits);
            writeln!(
                table,
                "        Style {{\n            style: {:?}, weight: {:?}, italic: {:?}, version: {:?}, native_family: {:?},\n            \
                 traits: FontTraits {{ japanese: {:?}, class: FontClass::{:?} }},\n            families: &{:?},\n            styles: &{:?},\n            \
                 legacy: &{:?},\n            postscript: &{:?},\n        }},",
                face.style,
                face.weight,
                face.italic,
                face.version,
                face.native_family,
                traits.japanese,
                traits.class,
                keys.families,
                keys.styles,
                keys.legacy,
                keys.postscript,
            )
            .unwrap();
        }
        table.push_str("    ]),\n");
    }
    table.push_str("];\n");
    if std::env::var_os("WRITE_PACKAGE_STYLES").is_some() {
        std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/package_styles.rs"), &table).unwrap();
        return;
    }
    assert!(table == include_str!("package_styles.rs"), "the package's fonts changed: write src/package_styles.rs again");
}

/// The page is built with every file the engine may ask for.
#[test]
fn the_page_is_built_with_the_whole_package() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let script = std::fs::read_to_string(root.join("web/scripts/build-engine.sh")).unwrap();
    for font in PACKAGE {
        let own = root.join("assets/fonts").join(font.file).exists();
        assert!(own || script.contains(&format!("/{}", font.file)), "{}", font.file);
    }
    assert!(PACKAGE.iter().all(|font| font.file != own::SOURCE_SANS3_REGULAR.file), "the font compiled in");
}

/// Whichever files are here, and in whatever order they came, a lookup answers as with all of them.
#[test]
fn a_lookup_answers_as_with_every_file_here() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    let expected = answers(&db);
    assert!(db.package_wants().is_empty(), "a lookup asks for nothing");
    for (at, (file, data)) in files.iter().enumerate().rev() {
        assert!(db.add_package_font(file, data.clone()) > 0, "{file}");
        if at % 5 == 0 {
            assert_eq!(first_difference(&answers(&db), &expected), None, "after {file}");
        }
    }
    assert_eq!(first_difference(&answers(&db), &expected), None, "with every file here");

    // The same fonts added one after another, as the page gave them before.
    let before = FontDb::from_package();
    for font in PACKAGE {
        before.add_package_font(font.file, Vec::new());
    }
    assert_eq!(before.families(), ["Source Sans 3"]);
    for (_, data) in &files {
        assert!(before.add_font(data.clone()) > 0);
    }
    assert_eq!(first_difference(&answers(&before), &expected), None, "as with every font in memory");
}

/// The files `t` asks for, one round after another, until it is laid out in its own fonts.
fn settled(db: &FontDb, t: &TextObject, files: &[(&'static str, Vec<u8>)]) -> Vec<&'static str> {
    let mut asked = Vec::new();
    loop {
        let waits = need_fonts(db, t);
        if !waits {
            layout(db, t);
        }
        let wanted = db.package_wants();
        assert_eq!(waits, !wanted.is_empty(), "what a text waits for is found before it is laid out: {wanted:?}");
        if wanted.is_empty() {
            return asked;
        }
        for file in wanted {
            let (_, data) = files.iter().find(|(name, _)| *name == file).unwrap();
            db.add_package_font(file, data.clone());
            asked.push(file);
        }
    }
}

#[test]
fn only_what_a_text_is_set_with_is_asked_for() {
    let Some(files) = files() else { return };
    let asked = |t: &TextObject| settled(&FontDb::from_package(), t, &files);
    let none: [&str; 0] = [];
    assert_eq!(asked(&text("Source Sans 3", "Regular", "Report")), none, "the face everything falls back to is always here");
    assert_eq!(asked(&text("No Such Font", "Regular", "Report")), none);
    assert_eq!(asked(&text("Inter", "Medium", "Report")), ["Inter-Medium.ttf"]);
    assert_eq!(asked(&text("Inter", "Bold", "Report")), ["Inter-SemiBold.ttf"], "the nearest style");
    assert_eq!(asked(&text("Inter", "Regular", "中文")), ["DroidSansFallbackFull.ttf"], "none of it is in Inter");
    assert_eq!(asked(&text("Inter", "Regular", "A 中文 한")), ["Inter-Regular.ttf", "DroidSansFallbackFull.ttf", "NanumGothic-Regular.ttf"]);
    assert_eq!(asked(&text("Lora", "Bold", "Report\n\n中文")), ["DroidSansFallbackFull.ttf", "Lora-Variable.ttf"]);
    assert_eq!(asked(&text("Tinos", "Regular", "")), ["Tinos-Regular.ttf"], "an empty line is as high as its font says");
    let mut column = text("JetBrains Mono", "Regular", "中文");
    column.vertical = true;
    assert_eq!(asked(&column), ["JetBrainsMono-Regular.ttf", "DroidSansFallbackFull.ttf"], "the first column's centre is its font's");
}

/// What a text is laid out as once its files are here is what it is with every font compiled in.
#[test]
fn a_text_is_laid_out_as_with_every_file_here() {
    let Some(files) = files() else { return };
    let all = FontDb::from_package();
    for (file, data) in &files {
        all.add_package_font(file, data.clone());
    }
    for (family, style) in [("Inter", "SemiBold"), ("Source Serif 4", "Regular"), ("Arimo", "Bold Italic"), ("Lora", "Medium"), ("Gone", "Bold")] {
        for says in ["Fifth AVA 1/2", "中文 mixed の 한국어", "a\n\nb", ""] {
            let t = text(family, style, says);
            let db = FontDb::from_package();
            settled(&db, &t, &files);
            let of = |db: &FontDb| {
                let laid = layout(db, &t);
                let glyphs: Vec<_> = laid.glyphs.iter().map(|g| (g.outline.to_svg(), g.origin, g.advance.to_bits())).collect();
                (glyphs, laid.bounds, laid.lines.iter().map(|l| (l.ascent.to_bits(), l.descent.to_bits(), l.baseline.to_bits())).collect::<Vec<_>>())
            };
            assert!(of(&db) == of(&all), "{family} {style} {says:?}");
        }
    }
}

#[test]
fn a_file_brings_its_faces_and_is_asked_for_no_more() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    let t = text("Lora", "Bold", "Report");
    assert!(need_fonts(&db, &t));
    assert_eq!(db.package_wants(), ["Lora-Variable.ttf"]);
    assert_eq!(db.package_wants(), ["Lora-Variable.ttf"], "until it comes");
    let before = db.generation();
    let (_, data) = files.iter().find(|(file, _)| *file == "Lora-Variable.ttf").unwrap();
    assert_eq!(db.add_package_font("Lora-Variable.ttf", data.clone()), 4, "its styles");
    assert!(db.generation() > before, "what was laid out before may look otherwise now");
    assert!(!need_fonts(&db, &t) && db.package_wants().is_empty());
    assert_eq!(drawn_in(&db, &t), ["Lora Bold"]);
    assert_eq!(db.add_package_font("Lora-Variable.ttf", data.clone()), 0, "given again");
    assert_eq!(db.add_package_font("Other.ttf", data.clone()), 0, "a file that is not in the package");
}

#[test]
fn a_file_that_cannot_be_read_is_done_without() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    let t = text("Tinos", "Bold", "Report ש");
    assert!(need_fonts(&db, &t));
    assert_eq!(db.package_wants(), ["Tinos-Bold.ttf"]);
    assert_eq!(db.add_package_font("Tinos-Bold.ttf", Vec::new()), 0);
    assert!(need_fonts(&db, &t), "the family's other faces do as well");
    assert_eq!(db.package_wants(), ["Tinos-Regular.ttf"]);
    settled(&db, &t, &files);
    assert_eq!(drawn_in(&db, &t), ["Tinos Regular"]);
}

/// A person's own copy of a font the package has draws, and is not said to be there already.
#[test]
fn a_font_a_person_loads_is_added_beside_the_packages() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    let (_, data) = files.iter().find(|(file, _)| *file == "Cousine-Bold.ttf").unwrap();
    assert_eq!(db.add_font(data.clone()), 1);
    assert_eq!(db.add_font(data.clone()), 0, "the same file again");
}

#[test]
fn a_lent_face_draws_the_text_that_names_it_and_no_other() {
    let db = FontDb::from_package();
    let marks = TestFont::new("Marks").named("記号").chars("AB☑").build();
    let inter = TestFont::new("Inter").chars("AB").style("Bold", 700, false).build();
    let bold = text("Inter", "Bold", "AB");
    assert!(need_fonts(&db, &bold));
    assert_eq!(db.package_wants(), ["Inter-SemiBold.ttf"]);
    let before = db.generation();
    assert_eq!(db.add_lent_fonts(vec![(marks.clone(), Vec::new()), (inter, vec![0])]), 2);
    assert!(db.generation() > before && db.package_wants().is_empty(), "what texts need is found out again");
    assert!(!need_fonts(&db, &bold), "a lent face comes before the package's stand-in for it");
    assert_eq!(drawn_in(&db, &bold), ["Inter Bold lent"]);
    assert_eq!(drawn_in(&db, &text("Marks", "Regular", "AB")), ["Marks Regular lent"]);
    assert_eq!(drawn_in(&db, &text("記号", "Regular", "AB")), ["Marks Regular lent"], "by its other name");
    assert!(db.face_covering('☑').is_none_or(|face| !face.is_lent()), "no stand-in for a character other fonts lack");
    assert_eq!(db.add_lent_fonts(vec![(marks, Vec::new())]), 0, "lent before");
    assert_eq!(db.add_lent_fonts(vec![(b"not a font".to_vec(), Vec::new())]), 0);
}

#[test]
fn lent_faces_answer_the_same_in_any_order() {
    let font = |style: &str, weight, italic| TestFont::new("Lent").chars("AB").style(style, weight, italic).build();
    let fonts = [font("Light", 300, false), font("Medium", 500, false), font("Bold", 700, false), font("Italic", 400, true)];
    let said = |order: &[usize]| {
        let db = FontDb::from_package();
        for at in order {
            db.add_lent_fonts(vec![(fonts[*at].clone(), Vec::new())]);
        }
        STYLES.iter().map(|style| db.face("Lent", style).unwrap().style.clone()).collect::<Vec<_>>()
    };
    let expected = said(&[0, 1, 2, 3]);
    assert_eq!(expected[0], "Light", "of two as near, the lighter one");
    for order in [[3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        assert_eq!(said(&order), expected);
    }
}

#[test]
fn the_font_menus_offer_what_the_host_can_lend() {
    let db = FontDb::from_package();
    let families = db.families();
    db.set_lendable(vec![("SimSun".into(), Some("宋体".into())), ("Inter".into(), None), (".Hidden".into(), None)]);
    let menu = db.menu_family_list();
    assert!(menu.contains(&"SimSun".to_owned()) && !menu.contains(&".Hidden".to_owned()));
    assert_eq!(menu.iter().filter(|family| *family == "Inter").count(), 1);
    assert_eq!(db.families(), families, "a family is there once it is lent");
    assert!(db.is_lendable("simsun") && db.is_lendable("宋体") && !db.is_lendable("Lora"));
    assert_eq!((db.family_display_name("SimSun", true), db.family_display_name("SimSun", false)), ("SimSun".into(), "宋体".into()));
    assert_eq!(db.offered_styles("SimSun"), ["Regular", "Bold", "Italic", "Bold Italic"]);
    assert_eq!(db.offered_styles("Lora"), db.styles("Lora"));
    assert!(db.package_wants().is_empty());
}
