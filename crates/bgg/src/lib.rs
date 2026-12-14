//! Low-level client for the `BoardGameGeek` XML API2.
//!
//! Knows HTTP, XML, tokens and BGG's quirks; knows nothing about picking random games.

mod application_token;
mod client;
mod collection;
mod error;
mod id;
mod name;
mod rate_limit;
mod retry;
mod thing;
mod xml;

pub use application_token::ApplicationToken;
pub use client::{BggClient, CollectionFilter, CollectionQuery, ThingQuery, WishlistPriority};
pub use collection::{Collection, CollectionItem};
pub use error::Error;
pub use id::ThingId;
pub use name::Name;
pub use thing::{Link, LinkTarget, Statistics, Thing, ThingType, UnrecognizedThingType};
