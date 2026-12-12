//! Names of BGG objects.

use std::num::NonZeroUsize;

/// A name as BGG lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub value: String,
    /// 1-based position, in characters, where sorting starts: 5 for "The Ares Project".
    pub sort_index: NonZeroUsize,
}
