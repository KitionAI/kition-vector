//! Desaturate: an example Kition Vector object filter plug-in (plug-in ABI v1, see
//! `docs/features/plugins.md`).
//!
//! It reads the selected paths as JSON, moves every colour (solid fills and strokes, gradient
//! stops, freeform gradient points) towards grey by `amount` (a ratio 0–1, 1 all the way), keeping each colour in its
//! own colour model, and hands the objects back. Only `serde_json` is used: no imports, no WASI.

use serde_json::{Value, json};

const MANIFEST: &str = r#"{
  "id": "org.kitionvector.example.desaturate",
  "name": "Desaturate",
  "version": "1.0.0",
  "kind": "filter",
  "author": "Kition Vector contributors",
  "description": "Moves the colours of the selected paths towards grey; an example of the plug-in ABI.",
  "params": {
    "amount": {"type": "number", "min": 0, "max": 1, "default": 1}
  }
}"#;

#[unsafe(no_mangle)]
pub extern "C" fn vc_abi_version() -> u32 {
    1
}

/// `len << 32 | ptr` of the UTF-8 manifest JSON.
#[unsafe(no_mangle)]
pub extern "C" fn vc_manifest() -> u64 {
    pack(MANIFEST.as_bytes())
}

/// A block of `size` bytes the host writes the input and the parameters into. Never freed: every
/// run gets a fresh instance.
#[unsafe(no_mangle)]
pub extern "C" fn vc_alloc(size: u32) -> u32 {
    let mut block = Vec::<u8>::with_capacity(size as usize);
    let ptr = block.as_mut_ptr();
    std::mem::forget(block);
    ptr as u32
}

/// Runs the filter: `input` holds `{"objects": [...]}`, `params` the parameters. Returns the
/// output JSON as `len << 32 | ptr`, or a negative error code.
///
/// # Safety
/// The host guarantees both blocks came from `vc_alloc` and hold `*_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vc_run(input: *const u8, input_len: u32, params: *const u8, params_len: u32) -> i64 {
    // SAFETY: see the function's contract.
    let (input, params) = unsafe { (std::slice::from_raw_parts(input, input_len as usize), std::slice::from_raw_parts(params, params_len as usize)) };
    let (Ok(mut doc), Ok(params)) = (serde_json::from_slice::<Value>(input), serde_json::from_slice::<Value>(params)) else { return -1 };
    let amount = params["amount"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0);
    if doc["objects"].as_array().is_none_or(|o| o.is_empty()) {
        return output(&json!({"error": "Select some paths to desaturate."}));
    }
    desaturate(&mut doc, amount);
    output(&json!({"objects": doc["objects"]}))
}

/// Every colour (a `kdm.Color`: `{"rgb": "#RRGGBB"}`, `{"cmyk": [c, m, y, k]}`, `{"lab": [l, a, b]}`)
/// inside `v`, moved `k` of the way to grey in its own model. A grey (`{"cmyk": [0, 0, 0, k]}`
/// marked `["gray"]`) is grey already.
fn desaturate(v: &mut Value, k: f64) {
    match v {
        Value::Object(o) => {
            if let Some(Value::String(hex)) = o.get("rgb") {
                if let Some([r, g, b]) = parse_hex(hex) {
                    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    o.insert("rgb".into(), json!(format_hex([r + (y - r) * k, g + (y - g) * k, b + (y - b) * k])));
                }
            } else if let Some(Value::Array(cmyk)) = o.get_mut("cmyk") {
                let get = |i: usize| cmyk.get(i).and_then(Value::as_f64).unwrap_or(0.0);
                let (c, m, y) = (get(0), get(1), get(2));
                let mean = (c + m + y) / 3.0;
                for (i, x) in [c, m, y].into_iter().enumerate() {
                    if let Some(slot) = cmyk.get_mut(i) {
                        *slot = json!(x + (mean - x) * k);
                    }
                }
            } else if let Some(Value::Array(lab)) = o.get_mut("lab") {
                for i in [1, 2] {
                    if let Some(slot) = lab.get_mut(i) {
                        *slot = json!(slot.as_f64().unwrap_or(0.0) * (1.0 - k));
                    }
                }
            } else {
                o.values_mut().for_each(|c| desaturate(c, k));
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|c| desaturate(c, k)),
        _ => {}
    }
}

/// The red, green and blue (0 to 1) of `#RRGGBB`.
fn parse_hex(s: &str) -> Option<[f64; 3]> {
    let hex = s.strip_prefix('#')?;
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map(|b| f64::from(b) / 255.0);
    (hex.len() == 6).then_some(())?;
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// `#RRGGBB` of red, green and blue (0 to 1).
fn format_hex(rgb: [f64; 3]) -> String {
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Keeps `v` serialised in memory for the host to read, as `len << 32 | ptr`.
fn output(v: &Value) -> i64 {
    let Ok(bytes) = serde_json::to_vec(v) else { return -2 };
    let bytes = bytes.leak();
    pack(bytes) as i64
}

fn pack(bytes: &[u8]) -> u64 {
    ((bytes.len() as u64) << 32) | bytes.as_ptr() as u64
}
