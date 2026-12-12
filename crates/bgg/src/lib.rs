//! Low-level client for the `BoardGameGeek` XML API2.
//!
//! Knows HTTP, XML, tokens and BGG's quirks; knows nothing about picking random games.

mod collection;
mod error;

pub use collection::{Collection, CollectionItem};
pub use error::Error;
