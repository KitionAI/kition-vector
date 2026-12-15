//! The stored form of values whose engine shape is not the one a drawing stores (KitModel M28,
//! M29): a value of several shapes as an object with a `kind`, mixed tuples as objects, and the
//! ratios the engine keeps in percent written as fractions. Used through `#[serde(with)]` and
//! `#[serde(from, into)]`, so the engine's types stay as they are.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A percentage the engine keeps (`70`) written as the fraction it is (`0.7`), read back to the
/// percent (to a billionth of a percent, so a value read and written again is the same number).
pub mod percent {
    use super::*;

    pub fn to_fraction(p: f64) -> f64 {
        let f = (p / 100.0 * 1e11).round() / 1e11;
        // Too large to round (a damaged value): the plain fraction, never infinity.
        if f.is_finite() { f } else { p / 100.0 }
    }

    pub fn from_fraction(f: f64) -> f64 {
        let p = (f * 100.0 * 1e9).round() / 1e9;
        if p.is_finite() {
            p
        } else if (f * 100.0).is_finite() {
            f * 100.0
        } else {
            // Past f64's range (a damaged value): the largest percent of its sign, which ranges clamp.
            f64::MAX.copysign(f)
        }
    }

    pub fn serialize<S: Serializer>(p: &f64, s: S) -> Result<S::Ok, S::Error> {
        to_fraction(*p).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d).map(from_fraction)
    }
}

/// [`percent`] for an `f32`.
pub mod percent_f32 {
    use super::*;

    pub fn serialize<S: Serializer>(p: &f32, s: S) -> Result<S::Ok, S::Error> {
        percent::to_fraction(f64::from(*p)).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
        #[allow(clippy::cast_possible_truncation)]
        f64::deserialize(d).map(|f| percent::from_fraction(f) as f32)
    }
}

/// [`percent`] for an `Option<f64>`.
pub mod percent_option {
    use super::*;

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(p: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => percent::to_fraction(*p).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.map(percent::from_fraction))
    }
}

/// A whole percentage (`Option<u8>`, 0 to 100) written as its fraction.
pub(crate) mod whole_percent {
    use super::*;

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(p: &Option<u8>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => (f64::from(*p) / 100.0).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Ok(Option::<f64>::deserialize(d)?.filter(|f| f.is_finite()).map(|f| (f * 100.0).round().clamp(0.0, 100.0) as u8))
    }
}

/// A variable-width profile's points, `(position, left, right)`, as `{"at", "left", "right"}`.
pub(crate) mod width_points {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Point {
        at: f64,
        left: f64,
        right: f64,
    }

    pub fn serialize<S: Serializer>(points: &[(f64, f64, f64)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(points.iter().map(|&(at, left, right)| Point { at, left, right }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(f64, f64, f64)>, D::Error> {
        Ok(Vec::<Point>::deserialize(d)?.into_iter().map(|p| (p.at, p.left, p.right)).collect())
    }
}

/// Recorded pen pressure, `(position, pressure)`, as `{"at", "pressure"}`.
pub(crate) mod pressure_points {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Sample {
        at: f64,
        pressure: f64,
    }

    pub fn serialize<S: Serializer>(points: &[(f64, f64)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(points.iter().map(|&(at, pressure)| Sample { at, pressure }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(f64, f64)>, D::Error> {
        Ok(Vec::<Sample>::deserialize(d)?.into_iter().map(|p| (p.at, p.pressure)).collect())
    }
}

/// An object's data attributes, `(name, value)`, as `{"name", "value"}`.
pub(crate) mod name_values {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Entry {
        name: String,
        value: String,
    }

    pub fn serialize<S: Serializer>(pairs: &[(String, String)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(pairs.iter().map(|(name, value)| Entry { name: name.clone(), value: value.clone() }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, String)>, D::Error> {
        Ok(Vec::<Entry>::deserialize(d)?.into_iter().map(|e| (e.name, e.value)).collect())
    }
}

/// A time kept as Unix seconds, stored as an ISO 8601 UTC date (`2026-12-05T09:30:00Z`).
pub(crate) mod unix_date {
    use super::*;

    /// `secs` as `YYYY-MM-DDTHH:MM:SSZ`.
    pub(crate) fn format(secs: i64) -> String {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        // Days to a civil date (proleptic Gregorian; H. Hinnant's algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
    }

    /// Unix seconds of `YYYY-MM-DDTHH:MM:SSZ` (fractional seconds ignored).
    pub(crate) fn parse(s: &str) -> Option<i64> {
        let s = s.strip_suffix('Z')?;
        let (date, time) = s.split_once('T')?;
        let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
        let (year, month, day) = (d.next()??, d.next()??, d.next()??);
        let time = time.split('.').next()?;
        let mut t = time.splitn(3, ':').map(|p| p.parse::<i64>().ok());
        let (h, m, sec) = (t.next()??, t.next()??, t.next()??);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..61).contains(&sec) {
            return None;
        }
        let y = year - i64::from(month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = if month > 2 { month - 3 } else { month + 9 };
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        Some(days * 86_400 + h * 3600 + m * 60 + sec)
    }

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(t: &Option<i64>, s: S) -> Result<S::Ok, S::Error> {
        match t {
            Some(t) => format(*t).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(text) => parse(&text).map(Some).ok_or_else(|| serde::de::Error::custom(format!("not an ISO 8601 UTC date: {text}"))),
            None => Ok(None),
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn dates_read_back() {
            for secs in [0, 1, 86_399, 951_782_400, 1_764_927_000, 4_102_444_800, -86_400] {
                assert_eq!(super::parse(&super::format(secs)), Some(secs), "{}", super::format(secs));
            }
            assert_eq!(super::format(1_764_927_000), "2025-12-05T09:30:00Z");
            assert_eq!(super::parse("2026-13-01T00:00:00Z"), None);
        }
    }
}

/// A blend's start anchors, one per key object or none (`Vec<Option<u32>>`), stored as
/// `[{"key": 0, "anchor": 3}]` for the keys that have one.
pub(crate) mod key_anchors {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Entry {
        key: usize,
        anchor: u32,
    }

    /// The most key objects read back (a blend holds far fewer).
    const MAX_KEYS: usize = 1 << 16;

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(starts: &[Option<u32>], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(starts.iter().enumerate().filter_map(|(key, a)| a.map(|anchor| Entry { key, anchor })))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Option<u32>>, D::Error> {
        let mut starts = Vec::new();
        for e in Vec::<Entry>::deserialize(d)?.into_iter().filter(|e| e.key < MAX_KEYS) {
            if starts.len() <= e.key {
                starts.resize(e.key + 1, None);
            }
            if let Some(slot) = starts.get_mut(e.key) {
                *slot = Some(e.anchor);
            }
        }
        Ok(starts)
    }
}

/// The embedded ICC profiles, kept as each profile's `kition-asset:<sha256>` by name, stored as
/// asset references (`{"asset": "kition-asset:<sha256>", "mime": "application/vnd.iccprofile"}`,
/// KitModel M30), never as the bare string.
pub(crate) mod icc_refs {
    use std::collections::BTreeMap;

    use super::*;

    /// The media type of an ICC profile.
    const MIME: &str = "application/vnd.iccprofile";

    #[derive(Serialize, Deserialize)]
    struct AssetRef {
        asset: String,
        mime: String,
    }

    pub fn serialize<S: Serializer>(refs: &BTreeMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(refs.iter().map(|(name, asset)| (name, AssetRef { asset: asset.clone(), mime: MIME.to_owned() })))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
        Ok(BTreeMap::<String, AssetRef>::deserialize(d)?.into_iter().map(|(name, r)| (name, r.asset)).collect())
    }
}

/// A rectangle the engine keeps by its edges (`Rect {x0, y0, x1, y1}`), stored as the shared
/// `frame` form `{"x", "y", "width", "height"}`. The right and bottom edges are read back as
/// `x + width` and `y + height`.
pub mod frame {
    use kition_vector_geom::Rect;

    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Frame {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    /// The size from `a` to `b` that gives `b` back when added to `a`: `b - a`, nudged by the
    /// last bit where the subtraction rounded, so a frame reads back as the very same edges.
    fn span(a: f64, b: f64) -> f64 {
        let w = b - a;
        if !w.is_finite() || a + w == b {
            return w;
        }
        let (mut down, mut up) = (w, w);
        for _ in 0..4 {
            (down, up) = (down.next_down(), up.next_up());
            if a + down == b {
                return down;
            }
            if a + up == b {
                return up;
            }
        }
        w
    }

    /// The far edge `a + w` reads back at. Where no size gives the edge back exactly (`a + w` can
    /// skip the edge's float), the sum is a few bits off; an edge written as a decimal of nine
    /// places or fewer (what commands, files and people give) is taken back exactly.
    fn edge(a: f64, w: f64) -> f64 {
        let b = a + w;
        let Ok(decimal) = format!("{b:.9}").parse::<f64>() else { return b };
        if decimal != b && (decimal - b).abs() <= 4.0 * f64::EPSILON * b.abs().max(1.0) { decimal } else { b }
    }

    /// `r` as a file gives it back: a rectangle the engine computes (bounds of art) can have edges
    /// no `{x, y, width, height}` reads back to exactly, so one it keeps is first put on that form,
    /// and what is saved and opened again is the very same rectangle.
    pub fn stored(r: Rect) -> Rect {
        from_value(&to_value(&r)).unwrap_or(r)
    }

    /// `r` as `{x, y, width, height}`.
    pub fn to_value(r: &Rect) -> serde_json::Value {
        serde_json::json!({ "x": r.x0, "y": r.y0, "width": span(r.x0, r.x1), "height": span(r.y0, r.y1) })
    }

    /// The rectangle `{x, y, width, height}` names.
    pub fn from_value(v: &serde_json::Value) -> Option<Rect> {
        let f = Frame::deserialize(v).ok()?;
        Some(Rect::new(f.x, f.y, edge(f.x, f.width), edge(f.y, f.height)))
    }

    pub fn serialize<S: Serializer>(r: &Rect, s: S) -> Result<S::Ok, S::Error> {
        Frame { x: r.x0, y: r.y0, width: span(r.x0, r.x1), height: span(r.y0, r.y1) }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Rect, D::Error> {
        let f = Frame::deserialize(d)?;
        Ok(Rect::new(f.x, f.y, edge(f.x, f.width), edge(f.y, f.height)))
    }
}

/// [`frame`] for an `Option<Rect>`.
pub mod frame_option {
    use kition_vector_geom::Rect;

    use super::*;

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(r: &Option<Rect>, s: S) -> Result<S::Ok, S::Error> {
        match r {
            Some(r) => frame::serialize(r, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Rect>, D::Error> {
        Ok(Option::<serde_json::Value>::deserialize(d)?.and_then(|v| frame::from_value(&v)))
    }
}

/// Whether something shows, kept by the engine as `visible`, stored as the shared `hidden` (its
/// opposite): written only when hidden.
pub mod hidden {
    use super::*;

    pub fn serialize<S: Serializer>(visible: &bool, s: S) -> Result<S::Ok, S::Error> {
        (!*visible).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        bool::deserialize(d).map(|hidden| !hidden)
    }
}

/// A warp's direction, kept as whether it is horizontal, stored as the word `orientation`:
/// `"horizontal"` or `"vertical"`.
pub mod orientation {
    use super::*;

    pub fn serialize<S: Serializer>(horizontal: &bool, s: S) -> Result<S::Ok, S::Error> {
        (if *horizontal { "horizontal" } else { "vertical" }).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        match String::deserialize(d)?.as_str() {
            "horizontal" => Ok(true),
            "vertical" => Ok(false),
            other => Err(serde::de::Error::custom(format!("orientation is horizontal or vertical, not {other}"))),
        }
    }
}

/// An angle the engine keeps counter-clockwise on the y-down page, stored in the shared direction:
/// degrees from x+ toward y+ (clockwise on the page). The same number with its sign turned.
pub mod clockwise {
    use super::*;

    pub fn serialize<S: Serializer>(a: &f64, s: S) -> Result<S::Ok, S::Error> {
        (0.0 - *a).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d).map(|a| 0.0 - a)
    }
}

/// [`clockwise`] for an `f32`.
pub mod clockwise_f32 {
    use super::*;

    pub fn serialize<S: Serializer>(a: &f32, s: S) -> Result<S::Ok, S::Error> {
        (0.0 - *a).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
        f32::deserialize(d).map(|a| 0.0 - a)
    }
}

/// A pie's `(start, end)`, kept counter-clockwise (the pie runs counter-clockwise from start to
/// end), stored clockwise: `{start, end}` with the pie running clockwise from start to end, which
/// is the kept pie's `{start: -end, end: -start}`. A whole ellipse (`(0, 360)`) is left out.
pub mod pie {
    use super::*;

    /// The whole ellipse.
    pub fn whole() -> (f64, f64) {
        (0.0, 360.0)
    }

    pub fn is_whole(p: &(f64, f64)) -> bool {
        *p == whole()
    }

    pub fn serialize<S: Serializer>(p: &(f64, f64), s: S) -> Result<S::Ok, S::Error> {
        StartEnd { start: 0.0 - p.1, end: 0.0 - p.0 }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(f64, f64), D::Error> {
        StartEnd::deserialize(d).map(|p| (0.0 - p.end, 0.0 - p.start))
    }
}

/// The two ends of something that runs from a start to an end.
#[derive(Serialize, Deserialize)]
struct StartEnd {
    start: f64,
    end: f64,
}

/// The two values a setting varies between.
#[derive(Serialize, Deserialize)]
struct MinMax {
    min: f64,
    max: f64,
}

/// A percentage pair `(start, end)` (an arrowhead scale at each end of a stroke) stored as the
/// fractions `{start, end}`.
pub mod start_end_percent {
    use super::*;

    pub fn serialize<S: Serializer>(p: &(f64, f64), s: S) -> Result<S::Ok, S::Error> {
        StartEnd { start: percent::to_fraction(p.0), end: percent::to_fraction(p.1) }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(f64, f64), D::Error> {
        StartEnd::deserialize(d).map(|p| (percent::from_fraction(p.start), percent::from_fraction(p.end)))
    }
}

/// A pair `(first, second)` a setting varies between, stored as `{min, max}`.
pub mod min_max {
    use super::*;

    pub fn serialize<S: Serializer>(p: &(f64, f64), s: S) -> Result<S::Ok, S::Error> {
        MinMax { min: p.0, max: p.1 }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(f64, f64), D::Error> {
        MinMax::deserialize(d).map(|p| (p.min, p.max))
    }
}

/// [`min_max`] of a percentage pair, stored as fractions.
pub mod min_max_percent {
    use super::*;

    pub fn serialize<S: Serializer>(p: &(f64, f64), s: S) -> Result<S::Ok, S::Error> {
        MinMax { min: percent::to_fraction(p.0), max: percent::to_fraction(p.1) }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(f64, f64), D::Error> {
        MinMax::deserialize(d).map(|p| (percent::from_fraction(p.min), percent::from_fraction(p.max)))
    }
}

/// Four values by corner, kept in the order top-left, top-right, bottom-right, bottom-left,
/// stored as `{topLeft, topRight, bottomRight, bottomLeft}`.
pub mod corners {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Corners<T> {
        top_left: T,
        top_right: T,
        bottom_right: T,
        bottom_left: T,
    }

    pub fn serialize<S: Serializer, T: Serialize + Copy>(v: &[T; 4], s: S) -> Result<S::Ok, S::Error> {
        let [top_left, top_right, bottom_right, bottom_left] = *v;
        Corners { top_left, top_right, bottom_right, bottom_left }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<[T; 4], D::Error> {
        let c = Corners::<T>::deserialize(d)?;
        Ok([c.top_left, c.top_right, c.bottom_right, c.bottom_left])
    }
}

/// Four lengths by side, kept in the order top, bottom, left, right, stored as
/// `{top, bottom, left, right}`.
pub mod sides {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Sides {
        top: f64,
        bottom: f64,
        left: f64,
        right: f64,
    }

    /// `v` as its object.
    pub fn to_value(v: &[f64; 4]) -> serde_json::Value {
        let [top, bottom, left, right] = *v;
        serde_json::json!({ "top": top, "bottom": bottom, "left": left, "right": right })
    }

    pub fn serialize<S: Serializer>(v: &[f64; 4], s: S) -> Result<S::Ok, S::Error> {
        let [top, bottom, left, right] = *v;
        Sides { top, bottom, left, right }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 4], D::Error> {
        let v = Sides::deserialize(d)?;
        Ok([v.top, v.bottom, v.left, v.right])
    }
}

/// An opening and a closing quote, kept as `[open, close]`, stored as `{open, close}` (each a
/// one-character string).
pub mod quote_pair {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Pair {
        open: char,
        close: char,
    }

    /// `q` as its object.
    pub fn to_value(q: [char; 2]) -> serde_json::Value {
        serde_json::json!({ "open": q[0].to_string(), "close": q[1].to_string() })
    }

    pub fn serialize<S: Serializer>(q: &[char; 2], s: S) -> Result<S::Ok, S::Error> {
        Pair { open: q[0], close: q[1] }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[char; 2], D::Error> {
        Pair::deserialize(d).map(|p| [p.open, p.close])
    }
}

/// The transparency grid's two colours, kept as `[paper, checker]`, stored as `{paper, checker}`:
/// the grid's squares alternate the two, and the paper colour is also the simulated paper's.
pub mod grid_pair {
    use kition_vector_color::Color;

    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Pair {
        paper: Color,
        checker: Color,
    }

    pub fn serialize<S: Serializer>(c: &[Color; 2], s: S) -> Result<S::Ok, S::Error> {
        Pair { paper: c[0], checker: c[1] }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Color; 2], D::Error> {
        Pair::deserialize(d).map(|p| [p.paper, p.checker])
    }
}

/// A projective map kept as nine row-major numbers, stored as `{m11, m12, m13, m21, m22, m23,
/// m31, m32, m33}` (`m<row><column>`): it maps (x, y) to ((m11·x + m12·y + m13) / w,
/// (m21·x + m22·y + m23) / w) with w = m31·x + m32·y + m33.
pub mod projection_option {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Matrix {
        m11: f64,
        m12: f64,
        m13: f64,
        m21: f64,
        m22: f64,
        m23: f64,
        m31: f64,
        m32: f64,
        m33: f64,
    }

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(m: &Option<[f64; 9]>, s: S) -> Result<S::Ok, S::Error> {
        match m {
            Some([m11, m12, m13, m21, m22, m23, m31, m32, m33]) => {
                Some(Matrix { m11: *m11, m12: *m12, m13: *m13, m21: *m21, m22: *m22, m23: *m23, m31: *m31, m32: *m32, m33: *m33 }).serialize(s)
            }
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[f64; 9]>, D::Error> {
        Ok(Option::<Matrix>::deserialize(d)?.map(|m| [m.m11, m.m12, m.m13, m.m21, m.m22, m.m23, m.m31, m.m32, m.m33]))
    }
}

/// A gradient mesh point's four handles, kept by slot ([`crate::live::H_RIGHT`] …), stored as
/// `{right, left, down, up}`: the handles towards the next column, the previous column, the next
/// row and the previous row.
pub mod mesh_handles {
    use kition_vector_geom::Vec2;

    use super::*;

    #[derive(Serialize, Deserialize)]
    pub(crate) struct Handles {
        right: Vec2,
        left: Vec2,
        down: Vec2,
        up: Vec2,
    }

    impl From<&[Vec2; 4]> for Handles {
        fn from(h: &[Vec2; 4]) -> Self {
            let [right, left, down, up] = *h;
            Self { right, left, down, up }
        }
    }

    impl From<Handles> for [Vec2; 4] {
        fn from(h: Handles) -> Self {
            [h.right, h.left, h.down, h.up]
        }
    }

    pub fn serialize<S: Serializer>(h: &[Vec2; 4], s: S) -> Result<S::Ok, S::Error> {
        Handles::from(h).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Vec2; 4], D::Error> {
        Handles::deserialize(d).map(Into::into)
    }
}

/// [`mesh_handles`] for each point of an envelope mesh.
pub mod mesh_handles_list {
    use kition_vector_geom::Vec2;

    use super::mesh_handles::Handles;
    use super::*;

    pub fn serialize<S: Serializer>(h: &[[Vec2; 4]], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(h.iter().map(Handles::from))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<[Vec2; 4]>, D::Error> {
        Ok(Vec::<Handles>::deserialize(d)?.into_iter().map(Into::into).collect())
    }
}

/// A graph's blank cells, kept as `[category, series]`, stored as `{category, series}`.
pub mod graph_cells {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Cell {
        category: usize,
        series: usize,
    }

    pub fn serialize<S: Serializer>(cells: &[[usize; 2]], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(cells.iter().map(|&[category, series]| Cell { category, series }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<[usize; 2]>, D::Error> {
        Ok(Vec::<Cell>::deserialize(d)?.into_iter().map(|c| [c.category, c.series]).collect())
    }
}

/// A perspective grid's scale, kept as `[artboard, real world]` lengths, stored as
/// `{artboard, realWorld}`: `realWorld` real-world lengths are drawn as `artboard`.
pub mod grid_scale {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Scale {
        artboard: f64,
        real_world: f64,
    }

    pub fn serialize<S: Serializer>(v: &[f64; 2], s: S) -> Result<S::Ok, S::Error> {
        Scale { artboard: v[0], real_world: v[1] }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 2], D::Error> {
        Scale::deserialize(d).map(|v| [v.artboard, v.real_world])
    }
}

/// A time kept as Unix milliseconds, stored as an ISO 8601 UTC date with milliseconds
/// (`2026-12-05T09:30:00.250Z`; whole seconds without the fraction).
pub(crate) mod unix_millis_date {
    use super::*;

    /// `ms` as `YYYY-MM-DDTHH:MM:SS[.mmm]Z`.
    pub(crate) fn format(ms: i64) -> String {
        let (secs, frac) = (ms.div_euclid(1000), ms.rem_euclid(1000));
        let whole = unix_date::format(secs);
        if frac == 0 { whole } else { format!("{}.{frac:03}Z", whole.trim_end_matches('Z')) }
    }

    /// Unix milliseconds of `YYYY-MM-DDTHH:MM:SS[.fff]Z` (to the millisecond).
    pub(crate) fn parse(s: &str) -> Option<i64> {
        let secs = unix_date::parse(s)?;
        let frac = s.strip_suffix('Z')?.split_once('.').map_or(Some(0), |(_, f)| {
            let digits: String = f.chars().take(3).collect();
            if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            format!("{digits:0<3}").parse::<i64>().ok()
        })?;
        Some(secs * 1000 + frac)
    }

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(ms: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
        match ms {
            Some(ms) => format(i64::try_from(*ms).unwrap_or(i64::MAX)).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(text) => parse(&text)
                .and_then(|ms| u64::try_from(ms).ok())
                .map(Some)
                .ok_or_else(|| serde::de::Error::custom(format!("not an ISO 8601 UTC date: {text}"))),
            None => Ok(None),
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn dates_with_milliseconds_read_back() {
            for ms in [0, 1, 999, 1_000, 1_764_927_000_250, 4_102_444_800_000] {
                assert_eq!(super::parse(&super::format(ms)), Some(ms), "{}", super::format(ms));
            }
            assert_eq!(super::format(1_764_927_000_250), "2025-12-05T09:30:00.250Z");
            assert_eq!(super::format(1_764_927_000_000), "2025-12-05T09:30:00Z");
        }
    }
}
