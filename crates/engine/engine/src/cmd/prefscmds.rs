//! Preferences (Edit → Preferences): `prefs.get`, `prefs.set`, `prefs.reset`, `prefs.list`.
//!
//! [`PREF_SPECS`] is the single source of truth for every preference: its category, section,
//! label and value kind. The Preferences dialog renders from it and `prefs.set` validates with it.

use serde_json::{Map, Value, json};

use super::*;
use crate::Prefs;
use crate::units::Measure;
use kition_vector_doc::Unit;

/// What kind of value a preference holds.
#[derive(Clone, Copy, Debug)]
pub enum PrefKind {
    Bool,
    /// A number in `min..=max` shown with `unit` ("pt", "px", "°", "%", "min", "").
    Num {
        min: f64,
        max: f64,
        unit: &'static str,
    },
    /// A length in pixels in `min..=max`, shown and typed in the unit of `measure` (also given
    /// as a string with a unit, "5 mm").
    Length {
        min: f64,
        max: f64,
        measure: Measure,
    },
    /// A whole number in `min..=max`.
    Int {
        min: i64,
        max: i64,
    },
    /// One of (value, label).
    Choice(&'static [(&'static str, &'static str)]),
    /// `#rrggbb`.
    Color,
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct PrefSpec {
    pub key: &'static str,
    pub category: &'static str,
    /// Group heading inside the category ("" = none).
    pub section: &'static str,
    pub label: &'static str,
    pub kind: PrefKind,
}

/// Category keys in the Preferences dialog's order (`performanceAndStorage` holds the scratch disks).
pub const PREF_CATEGORIES: &[&str] = &[
    "general",
    "selectionAndAnchorDisplay",
    "type",
    "units",
    "guidesAndGrid",
    "smartGuides",
    "slices",
    "hyphenation",
    "performanceAndStorage",
    "userInterface",
    "performance",
    "fileHandling",
    "clipboardHandling",
    "appearanceOfBlack",
    "devices",
];

/// Every unit as (`Unit::key`, `Unit::label`).
pub const UNITS: &[(&str, &str)] = &[
    ("points", "Points"),
    ("picas", "Picas"),
    ("inches", "Inches"),
    ("millimeters", "Millimeters"),
    ("centimeters", "Centimeters"),
    ("pixels", "Pixels"),
    ("feetInches", "Feet & Inches"),
    ("meters", "Meters"),
    ("yards", "Yards"),
    ("feet", "Feet"),
];
const LINE_STYLE: &[(&str, &str)] = &[("lines", "Lines"), ("dots", "Dots")];
/// Performance › Graphics Processor (`gpuPreference`), kept with the preferences; neither the
/// editor nor the headless kit reads it. The
/// values are WebGPU's power preferences plus `automatic`; 0.5.0's default, `powerSaving`, reads as
/// `automatic`.
pub const GPU_PREFERENCES: &[(&str, &str)] =
    &[("automatic", "Automatic"), ("lowPower", "Power Saving (integrated)"), ("highPerformance", "High Performance (discrete)")];
const BLACK: &[(&str, &str)] = &[("accurate", "Display All Blacks Accurately"), ("rich", "Display All Blacks as Rich Black")];
const BLACK_OUT: &[(&str, &str)] = &[("accurate", "Output All Blacks Accurately"), ("rich", "Output All Blacks as Rich Black")];

macro_rules! p {
    ($key:literal, $cat:literal, $sec:literal, $label:literal, bool) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Bool }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, num($min:expr, $max:expr, $unit:literal)) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Num { min: $min, max: $max, unit: $unit } }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, len($min:expr, $max:expr, $m:ident)) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Length { min: $min, max: $max, measure: Measure::$m } }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, int($min:expr, $max:expr)) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Int { min: $min, max: $max } }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, choice($c:expr)) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Choice($c) }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, color) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Color }
    };
    ($key:literal, $cat:literal, $sec:literal, $label:literal, text) => {
        PrefSpec { key: $key, category: $cat, section: $sec, label: $label, kind: PrefKind::Text }
    };
}

pub const PREF_SPECS: &[PrefSpec] = &[
    // General
    p!("keyboardIncrement", "general", "", "Keyboard Increment", len(0.001, 1296.0, General)),
    p!("constrainAngle", "general", "", "Constrain Angle", num(-360.0, 360.0, "°")),
    p!("cornerRadius", "general", "", "Corner Radius", len(0.0, 1296.0, General)),
    p!("pasteOffset", "general", "", "Paste Offset", len(0.0, 1296.0, General)),
    p!("disableAutoAddDelete", "general", "Options", "Disable Auto Add/Delete", bool),
    p!("usePreciseCursors", "general", "Options", "Use Precise Cursors", bool),
    p!("showToolTips", "general", "Options", "Show Tool Tips", bool),
    p!("antiAliasedArtwork", "general", "Options", "Anti-aliased Artwork", bool),
    p!("selectSameTintPercent", "general", "Options", "Select Same Tint %", bool),
    p!("showHomeScreen", "general", "Options", "Show The Home Screen When No Documents Are Open", bool),
    p!("usePreviewBounds", "general", "Options", "Use Preview Bounds", bool),
    p!("displayPrintSize", "general", "Options", "Display Print Size at 100% Zoom", bool),
    p!("doubleClickToIsolate", "general", "Options", "Double Click To Isolate", bool),
    p!("transformPatternTiles", "general", "Options", "Transform Pattern Tiles", bool),
    p!("scaleCorners", "general", "Options", "Scale Corners", bool),
    p!("scaleStrokes", "general", "Options", "Scale Strokes & Effects", bool),
    p!("zoomWithMouseWheel", "general", "Options", "Zoom with Mouse Wheel", bool),
    p!("scrubNumericFields", "general", "Options", "Scrub Numeric Fields by Dragging", bool),
    // Selection & Anchor Display
    p!("selectionTolerance", "selectionAndAnchorDisplay", "Selection", "Tolerance", num(1.0, 8.0, "px")),
    p!("objectSelectionByPathOnly", "selectionAndAnchorDisplay", "Selection", "Object Selection by Path Only", bool),
    p!("snapToPointTolerance", "selectionAndAnchorDisplay", "Selection", "Snap to Point", num(1.0, 8.0, "px")),
    p!("ctrlClickSelectsBehind", "selectionAndAnchorDisplay", "Selection", "Command Click to Select Objects Behind", bool),
    p!("zoomToSelection", "selectionAndAnchorDisplay", "Selection", "Zoom to Selection", bool),
    p!("moveLockedWithArtboard", "selectionAndAnchorDisplay", "Selection", "Move Locked and Hidden Artwork with Artboard", bool),
    p!("anchorSize", "selectionAndAnchorDisplay", "Anchor Points, Handle, and Bounding Box Display", "Size", int(1, 7)),
    p!(
        "handleStyle",
        "selectionAndAnchorDisplay",
        "Anchor Points, Handle, and Bounding Box Display",
        "Handles",
        choice(&[("solid", "Solid"), ("hollow", "Hollow"), ("large", "Large")])
    ),
    p!(
        "highlightAnchorsOnHover",
        "selectionAndAnchorDisplay",
        "Anchor Points, Handle, and Bounding Box Display",
        "Highlight anchors on mouse over",
        bool
    ),
    p!(
        "showHandlesMultipleAnchors",
        "selectionAndAnchorDisplay",
        "Anchor Points, Handle, and Bounding Box Display",
        "Show handles when multiple anchors are selected",
        bool
    ),
    p!(
        "hideCornerWidgetAbove",
        "selectionAndAnchorDisplay",
        "Anchor Points, Handle, and Bounding Box Display",
        "Hide Corner Widget for angles greater than",
        num(0.0, 180.0, "°")
    ),
    p!("penRubberBand", "selectionAndAnchorDisplay", "Enable Rubber Band for", "Pen Tool", bool),
    p!("curvatureRubberBand", "selectionAndAnchorDisplay", "Enable Rubber Band for", "Curvature Tool", bool),
    // Type
    p!("typeSizeIncrement", "type", "", "Size/Leading", len(0.001, 1296.0, Type)),
    p!("trackingIncrement", "type", "", "Tracking", num(1.0, 1000.0, "/1000 em")),
    p!("baselineShiftIncrement", "type", "", "Baseline Shift", len(0.001, 1296.0, Type)),
    p!("showEastAsianOptions", "type", "Language Options", "Show East Asian Options", bool),
    p!("showIndicOptions", "type", "Language Options", "Show Indic Options", bool),
    p!("typeSelectionByPathOnly", "type", "Options", "Type Object Selection by Path Only", bool),
    p!("fontNamesInEnglish", "type", "Options", "Show Font Names in English", bool),
    p!("autoSizeAreaType", "type", "Options", "Auto Size New Area Type", bool),
    p!("fontPreview", "type", "Options", "Enable in-menu font previews", bool),
    p!("fontPreviewSize", "type", "Options", "Font Preview Size", choice(&[("small", "Small"), ("medium", "Medium"), ("large", "Large")])),
    p!("recentFontsCount", "type", "Options", "Number of Recent Fonts", int(1, 15)),
    p!("missingGlyphProtection", "type", "Options", "Enable Missing Glyph Protection", bool),
    p!("highlightAlternateGlyphs", "type", "Options", "Highlight Alternate Glyphs", bool),
    p!("placeholderText", "type", "Options", "Fill New Type Objects With Placeholder Text", bool),
    p!("fontsFolder", "type", "Options", "Additional Fonts Folder", text),
    // Units
    p!("unitsGeneral", "units", "", "General", choice(UNITS)),
    p!("unitsStroke", "units", "", "Stroke", choice(UNITS)),
    p!("unitsType", "units", "", "Type", choice(UNITS)),
    p!("unitsAsianType", "units", "", "East Asian Type", choice(UNITS)),
    p!("identifyObjectsBy", "units", "", "Identify Objects By", choice(&[("objectName", "Object Name"), ("xmlId", "XML ID")])),
    // Guides & Grid
    p!("guideColor", "guidesAndGrid", "Guides", "Color", color),
    p!("guideStyle", "guidesAndGrid", "Guides", "Style", choice(LINE_STYLE)),
    p!("gridColor", "guidesAndGrid", "Grid", "Color", color),
    p!("gridStyle", "guidesAndGrid", "Grid", "Style", choice(LINE_STYLE)),
    p!("gridlineEvery", "guidesAndGrid", "Grid", "Gridline every", len(1.0, 16383.0, General)),
    p!("gridSubdivisions", "guidesAndGrid", "Grid", "Subdivisions", int(1, 1000)),
    p!("gridsInBack", "guidesAndGrid", "Grid", "Grids In Back", bool),
    p!("showPixelGrid", "guidesAndGrid", "Grid", "Show Pixel Grid (Above 600% Zoom)", bool),
    // Smart Guides
    p!("smartGuideColor", "smartGuides", "Display Options", "Color", color),
    p!("alignmentGuides", "smartGuides", "Display Options", "Alignment Guides", bool),
    p!("objectHighlighting", "smartGuides", "Display Options", "Object Highlighting", bool),
    p!("transformToolsGuides", "smartGuides", "Display Options", "Transform Tools", bool),
    p!("constructionGuides", "smartGuides", "Display Options", "Construction Guides", bool),
    p!(
        "constructionAngles",
        "smartGuides",
        "Display Options",
        "Angles",
        choice(&[
            ("angles90And45", "90° & 45° Angles"),
            ("angles30", "30° Angles"),
            ("angles45", "45° Angles"),
            ("angles60", "60° Angles"),
            ("angles90", "90° Angles"),
            ("angles90And45And30", "90° & 45° & 30° Angles"),
        ])
    ),
    p!("anchorPathLabels", "smartGuides", "Display Options", "Anchor/Path Labels", bool),
    p!("measurementLabels", "smartGuides", "Display Options", "Measurement Labels", bool),
    p!("spacingGuides", "smartGuides", "Display Options", "Spacing Guides", bool),
    p!("snappingTolerance", "smartGuides", "", "Snapping Tolerance", num(0.0, 40.0, "px")),
    // Slices
    p!("showSliceNumbers", "slices", "", "Show Slice Numbers", bool),
    p!("sliceLineColor", "slices", "", "Line Color", color),
    // Hyphenation
    p!(
        "hyphenationLanguage",
        "hyphenation",
        "",
        "Default Language",
        choice(&[
            ("en-US", "English: USA"),
            ("en-GB", "English: UK"),
            ("fr-FR", "French"),
            ("de-DE", "German"),
            ("es-ES", "Spanish"),
            ("it-IT", "Italian"),
            ("nl-NL", "Dutch"),
            ("pt-PT", "Portuguese")
        ])
    ),
    p!("hyphenationExceptions", "hyphenation", "", "Exceptions (comma separated)", text),
    // Performance & Storage
    p!("pluginsFolder", "performanceAndStorage", "Plug-ins", "Additional Plug-ins Folder", text),
    p!("scratchPrimary", "performanceAndStorage", "Scratch Disks", "Primary", text),
    p!("scratchSecondary", "performanceAndStorage", "Scratch Disks", "Secondary", text),
    // User Interface
    p!(
        "uiBrightness",
        "userInterface",
        "",
        "Brightness",
        choice(&[("dark", "Dark"), ("mediumDark", "Medium Dark"), ("mediumLight", "Medium Light"), ("light", "Light")])
    ),
    p!(
        "canvasColor",
        "userInterface",
        "",
        "Canvas Color",
        choice(&[
            ("matchUi", "Match User Interface Brightness"),
            ("white", "White"),
            ("lightGray", "Light Gray"),
            ("mediumGray", "Medium Gray"),
            ("darkGray", "Dark Gray")
        ])
    ),
    p!("autoCollapseIconPanels", "userInterface", "", "Auto-Collapse Iconic Panels", bool),
    p!("toolGroupLabels", "userInterface", "", "Show Tool Group Labels", bool),
    p!("openDocumentsAsTabs", "userInterface", "", "Open Documents As Tabs", bool),
    p!("largeTabs", "userInterface", "", "Large Tabs", bool),
    p!("systemTitleBar", "userInterface", "", "System Title Bar", bool),
    p!("uiScaling", "userInterface", "UI Scaling", "Scale", num(0.75, 2.0, "×")),
    p!("scaleCursorWithUi", "userInterface", "UI Scaling", "Scale Cursor Proportional to UI", bool),
    // `auto` or a language code the shell registers (`zh-hant`); the shell shows it as a dropdown.
    p!("interfaceLanguage", "userInterface", "Language", "Language", text),
    // Performance
    p!("gpuPerformance", "performance", "GPU Performance", "GPU Performance", bool),
    p!("animatedZoom", "performance", "GPU Performance", "Animated Zoom", bool),
    p!("gpuPreference", "performance", "GPU Performance", "Graphics Processor", choice(GPU_PREFERENCES)),
    p!("historyStates", "performance", "", "History States", int(5, 1000)),
    p!("realTimeDrawing", "performance", "", "Real-time Drawing and Editing", bool),
    p!("renderThreads", "performance", "", "Render Threads (-1 = Automatic)", int(-1, 64)),
    // File Handling
    p!("backgroundSave", "fileHandling", "", "Enable Background Save", bool),
    p!("backgroundExport", "fileHandling", "", "Enable Background Export", bool),
    p!("autosaveRecovery", "fileHandling", "Data Recovery", "Automatically Save Recovery Data", bool),
    p!("autosaveInterval", "fileHandling", "Data Recovery", "Every (minutes)", int(1, 60)),
    p!("recoveryFolder", "fileHandling", "Data Recovery", "Folder", text),
    p!("recoveryOffForComplex", "fileHandling", "Data Recovery", "Turn off Data Recovery for complex documents", bool),
    p!("recentFilesCount", "fileHandling", "Files", "Number of Recent Files to Display", int(0, 30)),
    p!("lowResProxyEps", "fileHandling", "Files", "Use Low Resolution Proxy for Linked EPS", bool),
    p!("antiAliasedBitmaps", "fileHandling", "Files", "Display Bitmaps as Anti-aliased Images in Pixel Preview", bool),
    p!(
        "updateLinks",
        "fileHandling",
        "Files",
        "Update Links",
        choice(&[("automatically", "Automatically"), ("manually", "Manually"), ("askWhenModified", "Ask When Modified")])
    ),
    // Clipboard Handling
    p!("copyAsSvg", "clipboardHandling", "On Copy", "Include SVG Code", bool),
    p!("copyAsPdf", "clipboardHandling", "On Copy", "PDF", bool),
    p!("copyAicb", "clipboardHandling", "On Copy", "Legacy vector clipboard (no transparency)", bool),
    p!(
        "aicbMode",
        "clipboardHandling",
        "On Copy",
        "Legacy vector clipboard",
        choice(&[("preservePaths", "Preserve Paths"), ("preserveAppearance", "Preserve Appearance and Overprints")])
    ),
    p!(
        "pasteTextFormatting",
        "clipboardHandling",
        "On Paste",
        "When pasting text",
        choice(&[("keep", "Keep Formatting"), ("plain", "Keep Plain Text")])
    ),
    // Appearance of Black
    p!("blackOnScreen", "appearanceOfBlack", "", "On Screen", choice(BLACK)),
    p!("blackOutput", "appearanceOfBlack", "", "Printing / Exporting", choice(BLACK_OUT)),
    // Devices
    p!("touchWorkspace", "devices", "", "Enable Touch Workspace", bool),
    p!("touchGestures", "devices", "", "Enable Touch Gestures", bool),
    // Graphic Styles panel menu
    p!("overrideCharColor", "type", "Graphic Styles", "Override Character Color", bool),
    // Object → Pattern → Tile Edge Color
    p!("patternTileEdgeColor", "guidesAndGrid", "Pattern Editing", "Tile Edge Color", color),
    // Object → Create Trim Marks, Effect → Crop Marks
    p!("japaneseCropMarks", "general", "Options", "Use Japanese Crop Marks", bool),
    // Appearance panel menu
    p!("newArtBasic", "general", "Appearance Panel", "New Art Has Basic Appearance", bool),
    // File Handling (continued)
    p!("templatesFolder", "fileHandling", "Files", "Templates Folder", text),
    // The W/H link of the Transform panel, the Properties panel and the Control bar
    p!("constrainProportions", "general", "Transform Panel", "Constrain Width and Height Proportions", bool),
];

pub fn spec(key: &str) -> Option<&'static PrefSpec> {
    PREF_SPECS.iter().find(|s| s.key == key)
}

/// Preferences kept as one object with a command of their own instead of [`PREF_SPECS`] rows (they
/// aren't in the Preferences dialog): the Eyedropper Options (`eyedropper.setOptions`) and the
/// Perspective Grid Options (`perspective.widget.options`). `prefs.get`
/// and `prefs.set` take them by key (a partial object updates what it names) and `prefs.reset`
/// without a category resets them.
pub const PREF_GROUPS: &[&str] = &["eyedropper", "perspectiveWidget"];

/// Validate a value for preference group `key` against `current`.
fn validate_group(key: &str, current: &Value, v: &Value) -> std::result::Result<Value, String> {
    match key {
        "eyedropper" => {
            let cur: super::EyedropperOptions = serde_json::from_value(current.clone()).unwrap_or_default();
            cur.merged(v).map(|o| json!(o))
        }
        "perspectiveWidget" => {
            let mut merged = current.clone();
            if let (Some(o), Some(p)) = (merged.as_object_mut(), v.as_object()) {
                o.extend(p.clone());
            }
            serde_json::from_value::<kition_vector_tools::distort::perspective::widget::WidgetOptions>(merged)
                .map(|o| json!(o))
                .map_err(|e| e.to_string())
        }
        _ => Err(format!("unknown preference `{key}` (prefs.list lists the preferences and their keys)")),
    }
}

/// Validate (and normalize) a value for `key`. Numbers may be given as strings; a boolean is a
/// JSON boolean; a choice is one of its values, exactly.
pub fn validate(key: &str, v: &Value) -> std::result::Result<Value, String> {
    let sp = spec(key).ok_or_else(|| format!("unknown preference `{key}` (prefs.list lists the preferences and their keys)"))?;
    let num =
        || v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == '°').trim().parse().ok()));
    match sp.kind {
        PrefKind::Bool => match v {
            Value::Bool(b) => Ok(json!(b)),
            _ => Err(format!("`{key}` must be true or false")),
        },
        PrefKind::Num { min, max, .. } => in_range(key, num(), min, max),
        PrefKind::Length { min, max, .. } => in_range(key, v.as_f64().or_else(|| v.as_str().and_then(|s| Unit::Pixels.parse(s))), min, max),
        PrefKind::Int { min, max } => match num() {
            Some(x) if x.fract() == 0.0 && (min as f64..=max as f64).contains(&x) => Ok(json!(x as i64)),
            Some(x) => Err(format!("`{key}` must be a whole number between {min} and {max} (got {x})")),
            None => Err(format!("`{key}` must be a whole number")),
        },
        PrefKind::Choice(opts) => {
            let s = v.as_str().ok_or_else(|| format!("`{key}` must be a string"))?;
            opts.iter()
                .find(|(val, _)| *val == s)
                .map(|(val, _)| json!(val))
                .ok_or_else(|| format!("`{key}` must be one of {}", opts.iter().map(|o| o.0).collect::<Vec<_>>().join(", ")))
        }
        // An opaque `kdm.Color` `{"rgb": "#RRGGBB"}`.
        PrefKind::Color => {
            let rgb = match v {
                Value::Object(o) if o.len() == 1 => o.get("rgb").and_then(Value::as_str),
                _ => None,
            };
            let hex = rgb.and_then(|s| s.strip_prefix('#')).filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
            match hex.and_then(|h| kition_vector_color::Color::from_hex(&format!("#{h}"))) {
                Some(c) => Ok(json!(c.to_kdm())),
                None => Err(format!("`{key}` must be a kdm.Color {{\"rgb\": \"#RRGGBB\"}}")),
            }
        }
        PrefKind::Text if key == "interfaceLanguage" => {
            let s = v.as_str().map(str::trim).unwrap_or("");
            let ok = !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            if ok { Ok(json!(s.to_ascii_lowercase())) } else { Err(format!("`{key}` must be `auto` or a language code such as `en` or `zh-hant`")) }
        }
        PrefKind::Text => match v {
            Value::String(s) => Ok(json!(s)),
            _ => Err(format!("`{key}` must be a string")),
        },
    }
}

/// `x` (`None`: not a number) as the value of number preference `key` in `min..=max`.
fn in_range(key: &str, x: Option<f64>, min: f64, max: f64) -> std::result::Result<Value, String> {
    match x {
        Some(x) if x.is_finite() && (min..=max).contains(&x) => Ok(json!(x)),
        Some(x) => Err(format!("`{key}` must be between {min} and {max} (got {x})")),
        None => Err(format!("`{key}` must be a number")),
    }
}

impl Prefs {
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Set several validated values at once; on any error nothing changes.
    pub fn set_values(&mut self, values: &Map<String, Value>) -> std::result::Result<(), String> {
        let mut obj = self.to_json();
        for (k, v) in values {
            obj[k.as_str()] = if PREF_GROUPS.contains(&k.as_str()) { validate_group(k, &obj[k.as_str()], v)? } else { validate(k, v)? };
        }
        *self = serde_json::from_value(obj).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// The folders the app reads (fonts, plug-ins) or writes (Data Recovery copies, the Templates
    /// folder it makes for its dialogs) on its own, with the access each needs.
    fn folders_mut(&mut self) -> [(&mut String, crate::file_access::Access); 4] {
        use crate::file_access::Access;
        [
            (&mut self.fonts_folder, Access::Read),
            (&mut self.plugins_folder, Access::Read),
            (&mut self.recovery_folder, Access::Write),
            (&mut self.templates_folder, Access::Write),
        ]
    }

    /// The preferences that name folders, by key, in [`Prefs::folders_mut`]'s order.
    const FOLDER_KEYS: [&'static str; 4] = ["fontsFolder", "pluginsFolder", "recoveryFolder", "templatesFolder"];

    /// Put back the folders `next` sets in place of these preferences' that the automation roots
    /// in force refuse: automation may only point them inside its roots ([`crate::file_access`]).
    /// → why each was refused. Nothing is refused without roots, nor a folder cleared or kept.
    /// While the host owns every file ([`crate::file_access::host_only`]) no folder is kept at
    /// all, whoever sets it and however it arrives (a stored set of preferences too): each one
    /// `next` names is refused and cleared (KHP A29).
    fn keep_folders(&self, next: &mut Prefs) -> Vec<String> {
        if crate::file_access::host_only() {
            let mut refused = vec![];
            for (key, (folder, _)) in Self::FOLDER_KEYS.iter().zip(next.folders_mut()) {
                if !folder.trim().is_empty() {
                    refused.push(format!(
                        "`{key}` is not available here: it names a folder, and the host owns every file (KHP A29), so no folder is read or written by path (Data Recovery, templates, plug-ins and fonts folders stay off). Leave it empty; prefs.list lists the preferences there are"
                    ));
                }
                folder.clear();
            }
            return refused;
        }
        let Some(roots) = crate::file_access::current() else { return vec![] };
        let mut before = self.clone();
        let mut refused = vec![];
        for ((old, _), (new, access)) in before.folders_mut().into_iter().zip(next.folders_mut()) {
            let folder = new.trim();
            if folder.is_empty() || folder == old.trim() {
                continue;
            }
            if let Err(e) = roots.check(folder, access) {
                refused.push(e);
                *new = old.clone();
            }
        }
        refused
    }

    /// Values of one category (`None` = all) reset to defaults.
    pub fn reset(&mut self, category: Option<&str>) {
        let d = Prefs::default().to_json();
        let mut obj = self.to_json();
        for sp in PREF_SPECS.iter().filter(|s| category.is_none_or(|c| c == s.category)) {
            obj[sp.key] = d[sp.key].clone();
        }
        if category.is_none() {
            for g in PREF_GROUPS {
                obj[*g] = d[*g].clone();
            }
        }
        if let Ok(p) = serde_json::from_value(obj) {
            *self = p;
        }
    }
}

impl Session {
    /// Replace the preferences and push the ones with engine-side consumers into open documents
    /// and the renderer (grid, history depth, render threads).
    pub fn apply_prefs(&mut self, mut p: Prefs) {
        // However they are set (a dialog driven by automation too), the folders stay inside the
        // automation roots in force: a refused one keeps its value.
        for e in self.prefs.keep_folders(&mut p) {
            log::warn!("{e}");
        }
        let grid_changed = p.gridline_every != self.prefs.gridline_every || p.grid_subdivisions != self.prefs.grid_subdivisions;
        let history_changed = p.history_states != self.prefs.history_states;
        let tile_edge_changed = p.pattern_tile_edge_color != self.prefs.pattern_tile_edge_color;
        let fonts_folder_changed = p.fonts_folder != self.prefs.fonts_folder;
        let hyphen_exceptions_changed = p.hyphenation_exceptions != self.prefs.hyphenation_exceptions;
        self.prefs = p;
        if fonts_folder_changed {
            let folder = self.prefs.fonts_folder.trim();
            kition_vector_text::set_user_font_dirs(if folder.is_empty() { vec![] } else { vec![folder.into()] });
            // Once the fonts were scanned, scan again now: the folder's fonts appear (or go) in the
            // font menus, and type in them lays out again. The first scan reads it anyway.
            if kition_vector_text::FontDb::global().installed_fonts_changed() {
                // Its result only counts the faces cataloged.
                let _ = super::fonts::rescan(self, &serde_json::Value::Null);
            }
        }
        if hyphen_exceptions_changed {
            // Preferences › Hyphenation › Exceptions: the layout reads the process-wide list.
            kition_vector_text::set_hyphenation_exceptions(&self.prefs.hyphenation_exceptions);
        }
        kition_vector_render::set_default_threads(u16::try_from(self.prefs.render_threads).ok());
        for st in &mut self.docs {
            if history_changed {
                st.history.limit = self.prefs.history_states as usize;
                let over = st.history.undo.len().saturating_sub(st.history.limit);
                st.history.undo.drain(..over);
            }
            // Documents in pattern editing mode redraw their tile edge.
            if tile_edge_changed && st.doc.pattern_edit.is_some() {
                st.revision += 1;
            }
            if grid_changed {
                let d = std::sync::Arc::make_mut(&mut st.doc);
                d.grid.spacing = self.prefs.gridline_every;
                d.grid.subdivisions = self.prefs.grid_subdivisions;
                st.revision += 1;
            }
            // Hyphenation exceptions change every text object's line breaks.
            if hyphen_exceptions_changed {
                st.revision += 1;
            }
        }
        // Plug-ins in a newly set Additional Plug-ins Folder are installed.
        super::plugin::sync_prefs(self);
    }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "prefs.get", "Get Preferences", [], None, "{key?} → the value of one preference (or preference group: eyedropper), or {prefs: {…all…}}", always, get),
        cmd!(
            query "prefs.set",
            "Set Preference",
            [],
            None,
            "{key, value} or {values: {key: value, …}} set preferences (validated; see prefs.list; lengths in px or strings with a unit; unitsGeneral also sets the active document's units, one undo step; the eyedropper group takes a partial object, as eyedropper.setOptions)",
            always,
            set
        ),
        cmd!(query "prefs.reset", "Reset Preferences", [], None, "{category?: \"general\"|\"selectionAndAnchorDisplay\"|\"type\"|\"units\"|\"guidesAndGrid\"|\"smartGuides\"|\"slices\"|\"hyphenation\"|\"performanceAndStorage\"|\"userInterface\"|\"performance\"|\"fileHandling\"|\"clipboardHandling\"|\"appearanceOfBlack\"|\"devices\" (as prefs.list names them)} reset one category (or everything) to defaults", always, reset),
        cmd!(query "prefs.list", "List Preferences", [], None, "{} → [{key, category, section, label, kind, value, …}] every preference", always, list),
    ]
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let all = s.prefs.to_json();
    match str_param(p, "key") {
        Some(k) if spec(k).is_some() || PREF_GROUPS.contains(&k) => Ok(all[k].clone()),
        Some(k) => Err(bad("prefs.get", format!("unknown preference `{k}` (prefs.list lists the preferences and their keys)"))),
        None => Ok(json!({ "prefs": all })),
    }
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let mut values = p.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(k) = str_param(p, "key") {
        values.insert(k.to_string(), p.get("value").cloned().ok_or_else(|| bad("prefs.set", "missing `value`"))?);
    }
    if values.is_empty() {
        return Err(bad("prefs.set", "give {key, value} or {values}"));
    }
    // What prefs.get reads beside the preferences (the saved presets, themes and recent
    // documents, which their own commands edit) goes back unchanged; a change is refused.
    let now = s.prefs.to_json();
    let mut kept = Map::new();
    for (k, v) in &values {
        if spec(k).is_none() && !PREF_GROUPS.contains(&k.as_str()) && now.get(k.as_str()).is_some() {
            if now[k.as_str()] != *v {
                return Err(bad(
                    "prefs.set",
                    format!("`{k}` is not a preference prefs.set changes: its own commands edit it (prefs.list lists the preferences)"),
                ));
            }
            kept.insert(k.clone(), v.clone());
        }
    }
    values.retain(|k, _| !kept.contains_key(k));
    if values.is_empty() {
        return Ok(Value::Object(kept));
    }
    let mut next = s.prefs.clone();
    next.set_values(&values).map_err(|e| bad("prefs.set", e))?;
    if let Some(e) = s.prefs.keep_folders(&mut next).into_iter().next() {
        return Err(EngineError::Other(e));
    }
    s.apply_prefs(next);
    // Units ▸ General is also the open document's units (as Document Setup sets them).
    if values.contains_key("unitsGeneral") && s.active().is_some() {
        s.set_document_units(s.default_units())?;
    }
    let all = s.prefs.to_json();
    Ok(Value::Object(values.keys().map(|k| (k.clone(), all[k.as_str()].clone())).collect()))
}

fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    let cat = str_param(p, "category");
    if let Some(c) = cat
        && !PREF_CATEGORIES.contains(&c)
    {
        return Err(bad("prefs.reset", format!("`category` must be one of {}, not `{c}`", PREF_CATEGORIES.join(", "))));
    }
    let mut next = s.prefs.clone();
    next.reset(cat);
    s.apply_prefs(next);
    Ok(json!({ "prefs": s.prefs.to_json() }))
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let all = s.prefs.to_json();
    Ok(Value::Array(
        PREF_SPECS
            .iter()
            .map(|sp| {
                let mut o = json!({"key": sp.key, "category": sp.category, "section": sp.section, "label": sp.label, "value": all[sp.key]});
                match sp.kind {
                    PrefKind::Bool => o["kind"] = json!("bool"),
                    PrefKind::Num { min, max, unit } => {
                        o["kind"] = json!("number");
                        o["min"] = json!(min);
                        o["max"] = json!(max);
                        o["unit"] = json!(unit);
                    }
                    PrefKind::Length { min, max, measure } => {
                        o["kind"] = json!("number");
                        o["min"] = json!(min);
                        o["max"] = json!(max);
                        o["unit"] = json!("px");
                        o["measure"] = json!(measure.name());
                    }
                    PrefKind::Int { min, max } => {
                        o["kind"] = json!("integer");
                        o["min"] = json!(min);
                        o["max"] = json!(max);
                    }
                    PrefKind::Choice(c) => {
                        o["kind"] = json!("choice");
                        o["options"] = json!(c.iter().map(|x| x.0).collect::<Vec<_>>());
                    }
                    PrefKind::Color => o["kind"] = json!("color"),
                    PrefKind::Text => o["kind"] = json!("text"),
                }
                o
            })
            .collect(),
    ))
}
