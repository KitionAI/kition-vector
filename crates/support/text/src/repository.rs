//! The kit's fonts, read where its repository has them: for the tests that draw with no host to
//! bring them (feature `test-fonts`). They are read at run time: a test build has one set of features
//! for every crate, and the executable it builds is to hold no more than the released one.

use std::path::Path;
use std::sync::OnceLock;

use kition_resources::RepositoryFiles;

/// The fonts of [`crate::to_come::PACKAGE`] `of` names, in its order, each by its name there. Without a
/// kition-resources checkout (`KITION_RESOURCES_DIR`, or the one beside the repository) only the kit's own.
fn read(of: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static [u8])> {
    let files = RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).ok();
    let read = |file: &str| files.as_ref()?.read(&format!("fonts/{file}")).ok();
    let fonts = crate::to_come::PACKAGE.iter().filter(|font| of(font.file));
    fonts.filter_map(|font| Some((font.file, &*Box::leak(read(font.file)?.into_boxed_slice())))).collect()
}

/// The Latin families of the kit's default styles, which a test has from the start.
const LATIN: [&str; 4] = ["source-sans-3/", "source-serif-4/", "inter-static/", "jetbrains-mono-static/"];

/// The kit's fonts of those families but the one compiled in.
pub(crate) fn latin_fonts() -> &'static [(&'static str, &'static [u8])] {
    static FONTS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    FONTS.get_or_init(|| read(|file| LATIN.iter().any(|group| file.starts_with(group))))
}

/// Every font of the kit but the one compiled in.
#[cfg(test)]
pub(crate) fn every_font() -> &'static [(&'static str, &'static [u8])] {
    static FONTS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    FONTS.get_or_init(|| read(|_| true))
}

/// A database with every font of the kit here, as a drawing has them once their files came; `None` (and
/// a note) without a kition-resources checkout.
#[cfg(test)]
pub(crate) fn kit_db() -> Option<&'static crate::FontDb> {
    static DB: OnceLock<Option<crate::FontDb>> = OnceLock::new();
    let db = DB.get_or_init(|| {
        let db = crate::FontDb::from_package();
        every_font().iter().for_each(|(file, data)| {
            db.add_package_font(file, data.to_vec());
        });
        (every_font().len() == crate::PACKAGE.len()).then_some(db)
    });
    if db.is_none() {
        eprintln!("skipped: no kition-resources checkout next to the repository");
    }
    db.as_ref()
}
