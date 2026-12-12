//! The `/xmlapi2/collection` endpoint: the games in a user's collection.

use std::num::{NonZeroI32, NonZeroUsize};

use serde::Deserialize;
use url::Url;

use crate::xml::url;
use crate::{Error, Name, ThingId};

/// A user's collection.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Collection {
    /// Item count as reported by BGG.
    pub total_items: usize,
    pub items: Vec<CollectionItem>,
}

/// One game in a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CollectionItem {
    pub id: ThingId,
    pub name: Name,
    /// As BGG numbers it: negative for ancient games (Go is -2200). BGG uses 0 for unknown,
    /// so 0 is `None`.
    pub year_published: Option<NonZeroI32>,
    pub image: Option<Url>,
    pub thumbnail: Option<Url>,
    pub num_plays: u32,
}

impl Collection {
    /// Parses the body of a collection response.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Api`] if BGG sent an `<errors>` document (such as for an unknown
    /// username), or [`Error::Parse`] if `xml` isn't a collection document.
    ///
    /// # Examples
    ///
    /// ```
    /// let xml = r#"
    ///     <items totalitems="1">
    ///       <item objecttype="thing" objectid="13" subtype="boardgame">
    ///         <name sortindex="1">Catan</name>
    ///         <numplays>2</numplays>
    ///       </item>
    ///     </items>"#;
    ///
    /// let collection = bgg::Collection::from_xml(xml)?;
    ///
    /// assert_eq!(collection.items[0].name.value, "Catan");
    /// assert_eq!(collection.items[0].num_plays, 2);
    /// # Ok::<(), bgg::Error>(())
    /// ```
    pub fn from_xml(xml: &str) -> Result<Self, Error> {
        let raw: RawItems = crate::xml::parse(xml)?;
        raw.try_into()
    }
}

// Private mirrors of BGG's XML. Serde fills these in, then `TryFrom` converts them to the public
// types above, so XML details (attributes vs elements, `<name>` wrappers) stay out of the API.

#[derive(Deserialize)]
struct RawItems {
    #[serde(rename = "@totalitems")]
    total_items: usize,
    #[serde(rename = "item", default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    #[serde(rename = "@objectid")]
    object_id: u32,
    name: RawName,
    #[serde(rename = "yearpublished")]
    year_published: Option<i32>,
    image: Option<String>,
    thumbnail: Option<String>,
    #[serde(rename = "numplays")]
    num_plays: u32,
}

/// `<name sortindex="1">Agricola</name>`
#[derive(Deserialize)]
struct RawName {
    #[serde(rename = "@sortindex")]
    sort_index: NonZeroUsize,
    #[serde(rename = "$text")]
    value: String,
}

impl TryFrom<RawItems> for Collection {
    type Error = Error;

    fn try_from(raw: RawItems) -> Result<Self, Error> {
        Ok(Self {
            total_items: raw.total_items,
            items: raw
                .items
                .into_iter()
                .map(CollectionItem::try_from)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl From<RawName> for Name {
    fn from(raw: RawName) -> Self {
        Self {
            value: raw.value,
            sort_index: raw.sort_index,
        }
    }
}

impl TryFrom<RawItem> for CollectionItem {
    type Error = Error;

    fn try_from(raw: RawItem) -> Result<Self, Error> {
        Ok(Self {
            id: ThingId::new(raw.object_id),
            name: raw.name.into(),
            year_published: raw.year_published.and_then(NonZeroI32::new),
            image: url(raw.image)?,
            thumbnail: url(raw.thumbnail)?,
            num_plays: raw.num_plays,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;

    use super::*;

    const COLLECTION_2013: &str = include_str!("../../../fixtures/collection_2013.xml");

    #[test]
    fn parses_every_item() {
        let collection = Collection::from_xml(COLLECTION_2013).unwrap();

        assert_eq!(collection.total_items, 636);
        assert_eq!(collection.items.len(), 636);
    }

    #[test]
    fn parses_item_fields() {
        let collection = Collection::from_xml(COLLECTION_2013).unwrap();

        assert_eq!(
            collection.items[0],
            CollectionItem {
                id: ThingId::new(1899),
                name: Name {
                    value: "13 Dead End Drive".to_string(),
                    sort_index: NonZero::new(1).unwrap(),
                },
                year_published: NonZero::new(1993),
                image: Some(
                    Url::parse("http://cf.geekdo-images.com/images/pic1199237.jpg").unwrap()
                ),
                thumbnail: Some(
                    Url::parse("http://cf.geekdo-images.com/images/pic1199237_t.jpg").unwrap()
                ),
                num_plays: 0,
            }
        );
    }

    #[test]
    fn keeps_sort_index() {
        let collection = Collection::from_xml(COLLECTION_2013).unwrap();

        let ares = collection
            .items
            .iter()
            .find(|item| item.name.value == "The Ares Project")
            .unwrap();

        assert_eq!(ares.name.sort_index.get(), 5);
    }

    #[test]
    fn missing_optional_fields_are_none() {
        let xml = r#"
            <items totalitems="1">
              <item objecttype="thing" objectid="42" subtype="boardgame">
                <name sortindex="1">Prototype</name>
                <numplays>3</numplays>
              </item>
            </items>"#;

        let item = &Collection::from_xml(xml).unwrap().items[0];

        assert_eq!(item.year_published, None);
        assert_eq!(item.image, None);
        assert_eq!(item.thumbnail, None);
        assert_eq!(item.num_plays, 3);
    }

    #[test]
    fn parses_empty_collection() {
        let collection = Collection::from_xml(r#"<items totalitems="0"></items>"#).unwrap();

        assert_eq!(collection.total_items, 0);
        assert_eq!(collection.items, Vec::new());
    }

    #[test]
    fn errors_document_is_an_api_error() {
        // Provisional body: BGG doesn't document it.
        let xml = "<errors><error><message>Invalid username specified</message></error></errors>";

        assert!(matches!(Collection::from_xml(xml), Err(Error::Api { .. })));
    }

    #[test]
    fn invalid_image_urls_are_parse_errors() {
        for (image, thumbnail) in [
            ("not a url", "http://x.test/t.jpg"),
            ("http://x.test/i.jpg", "not a url"),
        ] {
            let xml = format!(
                r#"<items totalitems="1">
                     <item objecttype="thing" objectid="42" subtype="boardgame">
                       <name sortindex="1">Prototype</name>
                       <image>{image}</image>
                       <thumbnail>{thumbnail}</thumbnail>
                       <numplays>0</numplays>
                     </item>
                   </items>"#
            );

            assert!(
                matches!(Collection::from_xml(&xml), Err(Error::Parse(_))),
                "{image} / {thumbnail}"
            );
        }
    }

    #[test]
    fn rejects_other_documents() {
        assert!(matches!(
            Collection::from_xml(r#"<items termsofuse="x"><item/></items>"#),
            Err(Error::Parse(_))
        ));
    }
}
