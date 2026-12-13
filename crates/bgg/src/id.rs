//! Typed ids for BGG objects.

use crate::Error;

/// BGG's id for a thing (a game, expansion or accessory), shared by the `collection` and `thing`
/// endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThingId(u32);

impl ThingId {
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// The ids for one `thing` request: at least one, and at most [`ThingIds::MAX`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingIds(Vec<ThingId>);

impl ThingIds {
    /// The most ids BGG accepts in one `thing` request.
    pub const MAX: usize = 20;

    /// The ids, in the order they were given.
    #[must_use]
    pub fn as_slice(&self) -> &[ThingId] {
        &self.0
    }
}

impl TryFrom<Vec<ThingId>> for ThingIds {
    type Error = Error;

    /// # Errors
    ///
    /// [`Error::ThingIdCount`] unless there are 1 to [`ThingIds::MAX`] ids.
    fn try_from(ids: Vec<ThingId>) -> Result<Self, Error> {
        if (1..=Self::MAX).contains(&ids.len()) {
            Ok(Self(ids))
        } else {
            Err(Error::ThingIdCount { count: ids.len() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `count` distinct ids.
    fn ids(count: u32) -> Vec<ThingId> {
        (1..=count).map(ThingId::new).collect()
    }

    #[test]
    fn thing_ids_keep_one_to_max_ids_in_order() {
        let max = ids(20);

        assert_eq!(ThingIds::try_from(ids(1)).unwrap().as_slice(), ids(1));
        assert_eq!(ThingIds::try_from(max.clone()).unwrap().as_slice(), max);
    }

    #[test]
    fn no_ids_is_a_thing_id_count_error() {
        assert!(matches!(
            ThingIds::try_from(Vec::new()),
            Err(Error::ThingIdCount { count: 0 })
        ));
    }

    #[test]
    fn more_than_max_ids_is_a_thing_id_count_error() {
        assert!(matches!(
            ThingIds::try_from(ids(21)),
            Err(Error::ThingIdCount { count: 21 })
        ));
    }

    #[test]
    fn get_returns_the_id_it_was_made_from() {
        assert_eq!(ThingId::new(37111).get(), 37111);
    }
}
