//! Low-level client for the `BoardGameGeek` XML API2.
//!
//! Knows HTTP, XML, tokens and BGG's quirks; knows nothing about picking random games.

mod application_token;
mod client;
mod collection;
mod error;
mod id;
mod name;
mod query;
mod thing;
mod xml;

pub use application_token::ApplicationToken;
pub use client::BggClient;
pub use collection::{Collection, CollectionItem};
pub use error::Error;
pub use id::{ThingId, ThingIds};
pub use name::Name;
pub use query::ThingQuery;
pub use thing::{Link, LinkTarget, Statistics, Thing, ThingKind};
