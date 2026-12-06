//! The stored form of values whose engine shape is not the one a drawing stores (KitModel M28,
//! M29): a value of several shapes as an object with a `kind`, mixed tuples as objects, and the
//! ratios the engine keeps in percent written as fractions. Used through `#[serde(with)]` and
//! `#[serde(from, into)]`, so the engine's types stay as they are.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A percentage the engine keeps (`70`) written as the fraction it is (`0.7`), read back to the
/// percent (to a billionth of a percent, so a value read and written again is the same number).
pub(crate) mod percent {
    use super::*;

    pub(crate) fn to_fraction(p: f64) -> f64 {
        (p / 100.0 * 1e11).round() / 1e11
    }

    pub(crate) fn from_fraction(f: f64) -> f64 {
        (f * 100.0 * 1e9).round() / 1e9
    }

    pub(crate) fn serialize<S: Serializer>(p: &f64, s: S) -> Result<S::Ok, S::Error> {
        to_fraction(*p).serialize(s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d).map(from_fraction)
    }
}

/// [`percent`] for an `f32`.
pub(crate) mod percent_f32 {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(p: &f32, s: S) -> Result<S::Ok, S::Error> {
        percent::to_fraction(f64::from(*p)).serialize(s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
        #[allow(clippy::cast_possible_truncation)]
        f64::deserialize(d).map(|f| percent::from_fraction(f) as f32)
    }
}

/// A whole percentage (`Option<u8>`, 0 to 100) written as its fraction.
pub(crate) mod whole_percent {
    use super::*;

    #[allow(clippy::ref_option)]
    pub(crate) fn serialize<S: Serializer>(p: &Option<u8>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => (f64::from(*p) / 100.0).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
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

    pub(crate) fn serialize<S: Serializer>(points: &[(f64, f64, f64)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(points.iter().map(|&(at, left, right)| Point { at, left, right }))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(f64, f64, f64)>, D::Error> {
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

    pub(crate) fn serialize<S: Serializer>(points: &[(f64, f64)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(points.iter().map(|&(at, pressure)| Sample { at, pressure }))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(f64, f64)>, D::Error> {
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

    pub(crate) fn serialize<S: Serializer>(pairs: &[(String, String)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(pairs.iter().map(|(name, value)| Entry { name: name.clone(), value: value.clone() }))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, String)>, D::Error> {
        Ok(Vec::<Entry>::deserialize(d)?.into_iter().map(|e| (e.name, e.value)).collect())
    }
}

/// `#RRGGBB` of an RGB triple.
pub(crate) fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The RGB triple of `#RRGGBB` (either case).
pub(crate) fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let digits = s.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let byte = |i: usize| digits.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    Some([byte(0)?, byte(2)?, byte(4)?])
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
    pub(crate) fn serialize<S: Serializer>(t: &Option<i64>, s: S) -> Result<S::Ok, S::Error> {
        match t {
            Some(t) => format(*t).serialize(s),
            None => s.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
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
    pub(crate) fn serialize<S: Serializer>(starts: &[Option<u32>], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(starts.iter().enumerate().filter_map(|(key, a)| a.map(|anchor| Entry { key, anchor })))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Option<u32>>, D::Error> {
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

    pub(crate) fn serialize<S: Serializer>(refs: &BTreeMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(refs.iter().map(|(name, asset)| (name, AssetRef { asset: asset.clone(), mime: MIME.to_owned() })))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
        Ok(BTreeMap::<String, AssetRef>::deserialize(d)?.into_iter().map(|(name, r)| (name, r.asset)).collect())
    }
}
