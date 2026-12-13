//! What to ask BGG for, one type per request.

use crate::ThingIds;

/// A `thing` request: which things, and what to include with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingQuery {
    ids: ThingIds,
    stats: bool,
}

impl ThingQuery {
    /// A request for these things, with nothing optional included.
    #[must_use]
    pub const fn new(ids: ThingIds) -> Self {
        Self { ids, stats: false }
    }

    /// Whether to include ranks and ratings (BGG's `stats=1`). Off by default.
    #[must_use]
    pub const fn stats(mut self, stats: bool) -> Self {
        self.stats = stats;
        self
    }

    /// The query string's name-value pairs.
    pub(crate) fn pairs(&self) -> Vec<(&'static str, String)> {
        let ids = self
            .ids
            .as_slice()
            .iter()
            .map(|id| id.get().to_string())
            .collect::<Vec<_>>()
            .join(",");

        let mut pairs = vec![("id", ids)];
        if self.stats {
            pairs.push(("stats", "1".to_owned()));
        }
        pairs
    }
}
