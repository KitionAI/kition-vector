//! The fonts the kit brings that are not here until a text needs them (engine contract E9c), known by
//! their descriptions.
//!
//! A face to come answers a lookup by what its description says: its names, its style and the
//! characters it has. So a text gets the face it would get with every file here, and a drawing in
//! English reads no Chinese font. Its file is asked for once a text is shaped, measured or drawn
//! with it ([`crate::FontFace::need_file`]); a lookup alone asks for nothing.

use std::sync::{Arc, Mutex, MutexGuard};

use kition_fontbook::{Package, PackagedFont, kition_fonts};
use kition_vector_doc::{CharStyle, TextKind, TextObject};

use crate::fontdb::{FaceKeys, FontClass, FontDb, FontFace, FontTraits};

/// Kition Vector's own fonts, described (`cargo run -p kition-fontbook --example catalogue` of
/// kition-sdk writes this over `assets/fonts`). The one compiled in is described with them and is
/// no file to ask for; the tests hold the descriptions against the files.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) mod own {
    use kition_fontbook::PackagedFont;

    include!("own_fonts.rs");
}

/// The styles of each file of [`PACKAGE`] and every name they answer to, which documents name fonts
/// by (`SourceSans3-Semibold`, as PDF files do). The test
/// `the_styles_of_the_package_are_described_as_its_files_say` writes this from the files.
mod described {
    use super::{FontClass, FontTraits, Style};

    include!("package_styles.rs");
}

/// The font files the kit brings (`kit.json` `resources`), each by its name under `fonts/` there, in the
/// order a character is looked for in them: the kit's own fonts, Chinese, Korean, the other families
/// of the font menu, then Japanese and Arabic.
pub static PACKAGE: &[&PackagedFont] = &[
    &own::SOURCE_SANS3_SEMIBOLD,
    &own::SOURCE_SANS3_BOLD,
    &own::SOURCE_SANS3_IT,
    &own::SOURCE_SERIF4_REGULAR,
    &kition_fonts::INTER_REGULAR,
    &kition_fonts::INTER_MEDIUM,
    &kition_fonts::INTER_SEMI_BOLD,
    &kition_fonts::JET_BRAINS_MONO_REGULAR,
    &kition_fonts::DROID_SANS_FALLBACK_FULL,
    &kition_fonts::NANUM_GOTHIC_REGULAR,
    &kition_fonts::LORA_VARIABLE,
    &kition_fonts::BRICOLAGE_GROTESQUE_VARIABLE,
    &kition_fonts::TINOS_REGULAR,
    &kition_fonts::TINOS_BOLD,
    &kition_fonts::TINOS_ITALIC,
    &kition_fonts::TINOS_BOLD_ITALIC,
    &kition_fonts::COUSINE_REGULAR,
    &kition_fonts::COUSINE_BOLD,
    &kition_fonts::COUSINE_ITALIC,
    &kition_fonts::COUSINE_BOLD_ITALIC,
    &kition_fonts::ARIMO_VARIABLE,
    &kition_fonts::ARIMO_ITALIC_VARIABLE,
    &kition_fonts::MA_SHAN_ZHENG_REGULAR,
    &kition_fonts::BIZUD_MINCHO_REGULAR,
    &kition_fonts::SHIPPORI_MINCHO_REGULAR,
    &kition_fonts::BIZUDP_GOTHIC_REGULAR,
    &kition_fonts::NOTO_SANS_ARABIC_VARIABLE,
];

/// A style of a file of the package: its face, or a named instance of a variable one.
#[derive(Debug)]
pub(crate) struct Style {
    pub style: &'static str,
    pub weight: f32,
    pub italic: bool,
    pub version: &'static str,
    pub native_family: Option<&'static str>,
    pub traits: FontTraits,
    /// The names it answers to, as [`FaceKeys`] has them.
    pub families: &'static [&'static str],
    pub styles: &'static [&'static str],
    pub legacy: &'static [(&'static str, &'static str)],
    pub postscript: &'static [&'static str],
}

impl Style {
    pub fn keys(&self) -> FaceKeys {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        FaceKeys {
            families: owned(self.families),
            styles: owned(self.styles),
            legacy: self.legacy.iter().map(|(family, style)| ((*family).to_owned(), (*style).to_owned())).collect(),
            postscript: owned(self.postscript),
        }
    }
}

pub(crate) fn lock(wants: &Mutex<Package>) -> MutexGuard<'_, Package> {
    wants.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the face of a file that is not here comes from.
#[derive(Clone)]
pub(crate) struct ToCome {
    /// The file's place in [`PACKAGE`].
    at: usize,
    pub font: &'static PackagedFont,
    pub style: &'static Style,
    wants: Arc<Mutex<Package>>,
}

impl ToCome {
    /// A text needs the face's file.
    pub fn want(&self) {
        lock(&self.wants).want(self.at);
    }

    /// Whether it is a face of the package's file at `at`.
    pub fn is_file(&self, at: usize) -> bool {
        self.at == at
    }
}

/// Every style of every file of the package `wants`, to come, in its order.
pub(crate) fn package_faces(wants: &Arc<Mutex<Package>>) -> Vec<ToCome> {
    let fonts: Vec<(usize, &'static PackagedFont)> = lock(wants).fonts().map(|(at, font, _)| (at, font)).collect();
    fonts
        .into_iter()
        .flat_map(|(at, font)| {
            let styles = described::STYLES.iter().find(|(file, _)| *file == font.file).map_or(&[][..], |(_, styles)| styles);
            styles.iter().map(move |style| ToCome { at, font, style, wants: Arc::clone(wants) })
        })
        .collect()
}

/// Asks for the files of the package `t` is set in that are not here, before it is laid out, and
/// answers whether there are any: until they come its layout would rest on another font's measures.
pub fn need_fonts(db: &FontDb, t: &TextObject) -> bool {
    if !db.is_from_package() {
        return false;
    }
    let mut waits = false;
    let mut need = |face: &FontFace| {
        face.need_file();
        waits |= face.is_to_come();
    };
    let face_of = |style: &CharStyle| db.face_version(&style.font_family, &style.font_style, style.font_version.as_deref());
    if t.vertical
        && matches!(t.kind, TextKind::Point)
        && let Some(face) = t.runs.first().and_then(|run| face_of(&run.style))
    {
        // Its first column is centred by the font's own measure.
        need(&face);
    }
    // Whether the paragraph has no character yet: an empty line is as high as its font says.
    let mut empty = true;
    for run in &t.runs {
        let Some(face) = face_of(&run.style) else { continue };
        if run.inline.is_some() {
            need(&face);
            empty = false;
            continue;
        }
        for c in run.text.chars() {
            if c == '\n' && empty {
                need(&face);
            }
            empty = c == '\n';
        }
        let characters: std::collections::BTreeSet<char> = run.text.chars().filter(|c| *c != '\n').collect();
        for c in characters {
            if c.is_whitespace() || c.is_control() || face.covers(c) {
                need(&face);
            } else {
                need(&db.fallback_for(c, face.id()).unwrap_or_else(|| Arc::clone(&face)));
            }
        }
    }
    if empty && let Some(face) = face_of(&t.runs.last().map(|run| run.style.clone()).unwrap_or_default()) {
        need(&face);
    }
    waits
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "tests_to_come.rs"]
mod tests;
