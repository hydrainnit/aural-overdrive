//! Library, artwork, lyrics and offline analysis. Depends on the engine only for decoding.
pub mod analyze;
pub mod art;
pub mod covers;
pub mod history;
pub mod lists;
pub mod lyrics;
pub mod model;
pub mod scan;
pub mod store;

pub use model::*;
/// Stable 64-bit FNV-1a, used for ids and cache names (std's hasher is not stable across releases).
pub fn hash(s: &str) -> u64 { s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)) }
