//! The stored form of geometry whose engine shape is a bare array: an affine transform as an
//! object with named members. Used through `#[serde(with)]`, so the engine's types stay as they are.

/// An affine transform (`kurbo::Affine`, coefficients `[a, b, c, d, e, f]`) stored as
/// `{"a", "b", "c", "d", "e", "f"}`: it maps (x, y) to (a·x + c·y + e, b·x + d·y + f).
pub mod affine {
    use kurbo::Affine;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Members {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f: f64,
    }

    pub fn serialize<S: Serializer>(m: &Affine, s: S) -> Result<S::Ok, S::Error> {
        let [a, b, c, d, e, f] = m.as_coeffs();
        Members { a, b, c, d, e, f }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Affine, D::Error> {
        let m = Members::deserialize(d)?;
        Ok(Affine::new([m.a, m.b, m.c, m.d, m.e, m.f]))
    }
}
