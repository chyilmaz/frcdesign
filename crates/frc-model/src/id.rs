//! Stable entity IDs.
//!
//! An `Id` is a random 128-bit value shown as 26 Crockford base32 characters. It never changes once assigned; names can
//! change freely. IDs are generated in the core, never in the web view, and references always use IDs, never positions.

use crate::{Error, Result};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Crockford base32, without the padding and without I, L, O, U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A stable, random 128-bit identifier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id([u8; 16]);

impl Id {
    /// A new random identifier. Panics only if the operating system has no randomness, which is not a user error.
    pub fn new() -> Self {
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes).expect("the operating system has no randomness");
        Id(bytes)
    }

    /// A small fixed identifier for data that is not in a document, for example a step of the geometry process
    pub fn from_number(n: u128) -> Self {
        Id(n.to_be_bytes())
    }

    /// The 26-character text form.
    fn encode(&self) -> String {
        let mut n = u128::from_be_bytes(self.0);
        let mut out = [0u8; 26];
        for slot in out.iter_mut().rev() {
            *slot = ALPHABET[(n & 0x1f) as usize];
            n >>= 5;
        }
        // All 26 slots were written; the bytes are from the ASCII alphabet.
        String::from_utf8(out.to_vec()).expect("base32 output is ascii")
    }
}

impl Default for Id {
    fn default() -> Self {
        Id::new()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode())
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.encode())
    }
}

impl FromStr for Id {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        if s.len() != 26 {
            return Err(Error::Parse(format!("id must be 26 characters, got {}", s.len())));
        }
        let mut n: u128 = 0;
        for (i, c) in s.bytes().enumerate() {
            let up = c.to_ascii_uppercase();
            let value = ALPHABET
                .iter()
                .position(|&a| a == up)
                .ok_or_else(|| Error::Parse(format!("id has an invalid character {:?}", c as char)))?
                as u128;
            // The first character carries the top bits; a canonical id uses at most 128 bits, so it is below 8.
            if i == 0 && value >= 8 {
                return Err(Error::Parse("id is out of range".into()));
            }
            n = (n << 5) | value;
        }
        Ok(Id(n.to_be_bytes()))
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.encode())
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_text() {
        for _ in 0..1000 {
            let id = Id::new();
            let text = id.to_string();
            assert_eq!(text.len(), 26);
            assert_eq!(id, text.parse().unwrap());
        }
    }

    #[test]
    fn ids_do_not_collide() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..10000 {
            assert!(seen.insert(Id::new()), "a random id repeated");
        }
    }

    #[test]
    fn rejects_bad_text() {
        assert!("too-short".parse::<Id>().is_err());
        assert!("IIIIIIIIIIIIIIIIIIIIIIIIII".parse::<Id>().is_err()); // I is not in the alphabet
        assert!("ZZZZZZZZZZZZZZZZZZZZZZZZZZ".parse::<Id>().is_err()); // out of 128-bit range
    }
}
