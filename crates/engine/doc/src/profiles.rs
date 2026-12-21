//! The colour profiles a document is tagged with (Edit → Assign Profile).

use serde::{Deserialize, Serialize};

/// The profiles a document is tagged with, by name (`None`: the working space).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorProfiles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rgb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmyk: Option<String>,
}

impl ColorProfiles {
    pub fn is_empty(&self) -> bool {
        self.rgb.is_none() && self.cmyk.is_none()
    }
}
