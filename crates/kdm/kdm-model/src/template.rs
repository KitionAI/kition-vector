//! A drawing made from another as a template (`KitTemplates 1.0` TI4, TI5): the engine's
//! `instantiate_format`, the same pure function in the page and the headless executable.
//!
//! A `.kvector` keeps its comment threads in its content (the KDM content encoding), so a drawing
//! made from one leaves them out unless they are kept ([`kition_kit::session::instantiate_embedded`]
//! with [`kdm_content`] and [`replace_content`]). An `.svg` keeps its comments in the comments part
//! beside it, which the SDK handles; the drawing's editing data in its `<metadata>` (the kit's own
//! extension of the format) is a `.kvector` too, whose threads are left out the same way, every
//! other byte of the SVG as it is. Any other file comes back unchanged. A file carries no Kition id
//! of its own (the kit makes a KDM state under a new id each time it opens one), so the fork before
//! this is the bytes as they are.

use kition_kit::kdm::{ActorId, KdmError, KdmState};
use kition_kit::session::KitModel;
use kition_kit::template::{InstantiateFormatParams, InstantiatedFormat, TemplateError};
use kition_vector_format::ContainerError;

use crate::VectorModel;

/// The KDM content a `.kvector` file holds (its `content.json`), or `None` for any other file.
/// Refuses (`damaged`) content that does not load as a file's, a host's snapshot among it; content
/// of a newer schema is the caller's to refuse, which reads it next.
pub fn kdm_content(bytes: &[u8]) -> Result<Option<Vec<u8>>, ContainerError> {
    if !kition_vector_format::sniff(bytes) {
        return Ok(None);
    }
    let content = kition_vector_format::read(bytes)?.content;
    match KdmState::load_content(VectorModel::schema(), &content, ActorId::random()) {
        Ok(_) | Err(KdmError::NewerSchema { .. }) => Ok(Some(content)),
        Err(error) => Err(ContainerError::Damaged(error.to_string())),
    }
}

/// The `.kvector` file `bytes` holding `content` in place of its own, every other entry as it is.
pub fn replace_content(bytes: &[u8], content: &[u8]) -> Result<Vec<u8>, ContainerError> {
    let mut container = kition_vector_format::read(bytes)?;
    container.content = content.to_vec();
    kition_vector_format::write(&container)
}

/// The `.kvector` file `bytes` holds: the file itself, or the editing data of an SVG; `None` for
/// any other file.
pub fn drawing_file(bytes: &[u8]) -> Option<Vec<u8>> {
    if kition_vector_format::sniff(bytes) {
        return Some(bytes.to_vec());
    }
    kition_vector_svg::editing_data(std::str::from_utf8(bytes).ok()?).and_then(|data| kition_vector_format::base64_decode(&data))
}

/// [`kition_kit::KitDocument::instantiate_format`] of the vector kit (see the module's text). The
/// kit has no template format, and its files keep no times, revision or document properties.
pub fn instantiate(bytes: &[u8], format: &str, params: &InstantiateFormatParams) -> Result<InstantiatedFormat, TemplateError> {
    let svg = std::str::from_utf8(bytes).ok().filter(|text| !kition_vector_format::sniff(bytes) && kition_vector_svg::editing(text).is_some());
    let (Some(text), None, true) = (svg, &params.instantiates_as, params.comments.is_drop()) else {
        return kition_kit::session::instantiate_embedded(bytes, format, params, VectorModel::schema(), kdm_content, replace_content);
    };
    let editing = kition_vector_svg::editing(text).ok_or_else(|| TemplateError::invalid("the SVG's editing data does not read"))?;
    let native = kition_vector_format::base64_decode(&editing.data).ok_or_else(|| TemplateError::invalid("the SVG's editing data is not base64"))?;
    let dropped =
        kition_kit::session::drop_embedded_comments(&native, VectorModel::schema(), kdm_content, replace_content).map_err(TemplateError::invalid)?;
    if dropped == native {
        return Ok(InstantiatedFormat::unchanged(bytes, format));
    }
    let svg = kition_vector_svg::with_editing_data(text, &kition_vector_format::base64_encode(&dropped))
        .ok_or_else(|| TemplateError::invalid("the SVG's editing data does not read"))?;
    Ok(InstantiatedFormat::unchanged(svg.as_bytes(), format))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    /// The editing data of an SVG is replaced and nothing else.
    #[test]
    fn an_svg_keeps_every_byte_but_its_editing_data() {
        let ns = kition_vector_svg::EDITING_NS;
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">\n<metadata><kition-vector:document xmlns:kition-vector=\"{ns}\" hash=\"1\"><![CDATA[QUJD]]></kition-vector:document></metadata>\n<rect/></svg>\n"
        );
        let out = kition_vector_svg::with_editing_data(&svg, "WFla").unwrap();
        assert_eq!(out, svg.replace("QUJD", "WFla"));
        assert_eq!(kition_vector_svg::editing(&out).unwrap().data, "WFla");
        assert!(kition_vector_svg::with_editing_data("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", "WFla").is_none());
    }
}
