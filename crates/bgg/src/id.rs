//! Typed ids for BGG objects.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_returns_the_id_it_was_made_from() {
        assert_eq!(ThingId::new(37111).get(), 37111);
    }
}
