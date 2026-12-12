//! Low-level client for the `BoardGameGeek` XML API2.
//!
//! Knows HTTP, XML, tokens and BGG's quirks; knows nothing about picking random games.

mod collection;
mod error;
mod thing;
mod xml;

pub use collection::{Collection, CollectionItem};
pub use error::Error;
pub use thing::{Link, LinkKind, Statistics, Thing, ThingId, ThingKind};
