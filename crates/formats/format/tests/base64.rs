//! Base64, the encoding of `dataBase64` parameters: any bytes round-trip, whitespace is ignored,
//! and decoding any text never panics.
// Integration tests: unwrapping and panicking on failure is fine here, unlike in shipped code (docs/development.md, Never crash).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_vector_format::{base64_decode, base64_encode};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn base64_roundtrip(data in prop::collection::vec(any::<u8>(), 0..300)) {
        let s = base64_encode(&data);
        prop_assert_eq!(s.len() % 4, 0);
        prop_assert_eq!(base64_decode(&s), Some(data.clone()));
        // Whitespace is ignored.
        let spaced: String = s.chars().flat_map(|c| [c, '\n']).collect();
        prop_assert_eq!(base64_decode(&spaced), Some(data));
    }

    #[test]
    fn base64_decode_never_panics(s in ".{0,64}") {
        let _ = base64_decode(&s);
    }
}
