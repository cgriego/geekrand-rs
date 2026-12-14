//! The `/xmlapi2/thing` endpoint: details for one or more games by id.

use std::num::{NonZeroI32, NonZeroU32, NonZeroUsize};
use std::str::FromStr;
use std::time::Duration;

use serde::Deserialize;
use url::Url;

use crate::xml::{Value, invalid, known, minutes, url};
use crate::{Error, Name, ThingId};

/// Details for one game or expansion.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Thing {
    pub id: ThingId,
    /// BGG's `type`.
    pub thing_type: ThingType,
    /// The primary name.
    pub name: Name,
    /// Every other name BGG lists, such as translated titles.
    pub alternate_names: Vec<Name>,
    /// As BGG numbers it: negative for ancient games. BGG uses 0 for unknown, so 0 is `None`.
    pub year_published: Option<NonZeroI32>,
    pub image: Option<Url>,
    pub thumbnail: Option<Url>,
    pub min_players: Option<NonZeroU32>,
    pub max_players: Option<NonZeroU32>,
    pub playing_time: Option<Duration>,
    pub min_age: Option<NonZeroU32>,
    /// Present only when requested with `stats=1`.
    pub statistics: Option<Statistics>,
    /// Related things, people and classifications, such as designers, categories and expansions.
    pub links: Vec<Link>,
}

/// Ratings data for a thing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Statistics {
    /// Overall board game rank; `None` when BGG says "Not Ranked".
    pub rank: Option<NonZeroU32>,
}

/// A type of thing, by BGG's name for it: `type` on things, `subtype` in collections.
///
/// Parsing a name gives its variant, or [`Unrecognized`](Self::Unrecognized) for a name this crate doesn't
/// know, such as a type BGG has added since. Requests send that name as it is, and each name has one value:
/// once the crate knows it, the same name parses to its variant. A blank name is an error.
///
/// ```
/// use bgg::{Error, ThingType};
///
/// assert_eq!("boardgame".parse::<ThingType>()?, ThingType::BoardGame);
///
/// let added_since: ThingType = "boardgamecollectible".parse()?;
/// assert!(matches!(added_since, ThingType::Unrecognized(_)));
/// assert_eq!(added_since.as_str(), "boardgamecollectible");
///
/// assert!(matches!("".parse::<ThingType>(), Err(Error::BlankThingType)));
/// # Ok::<(), Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThingType {
    BoardGame,
    BoardGameExpansion,
    BoardGameAccessory,
    RpgItem,
    RpgIssue,
    VideoGame,
    Unrecognized(UnrecognizedThingType),
}

/// A thing type name this crate doesn't recognize; [`ThingType::as_str`] gives the name. Only
/// parsing a [`ThingType`] makes one, so it never holds a name that has a variant of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnrecognizedThingType(String);

impl ThingType {
    /// BGG's name for it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::BoardGame => "boardgame",
            Self::BoardGameExpansion => "boardgameexpansion",
            Self::BoardGameAccessory => "boardgameaccessory",
            Self::RpgItem => "rpgitem",
            Self::RpgIssue => "rpgissue",
            Self::VideoGame => "videogame",
            Self::Unrecognized(UnrecognizedThingType(name)) => name,
        }
    }
}

impl FromStr for ThingType {
    type Err = Error;

    /// The variant for BGG's `name`, or [`ThingType::Unrecognized`] if this crate doesn't know it.
    ///
    /// # Errors
    ///
    /// [`Error::BlankThingType`] if `name` is empty or nothing but whitespace.
    fn from_str(name: &str) -> Result<Self, Error> {
        if name.trim().is_empty() {
            return Err(Error::BlankThingType);
        }

        Ok(match name {
            "boardgame" => Self::BoardGame,
            "boardgameexpansion" => Self::BoardGameExpansion,
            "boardgameaccessory" => Self::BoardGameAccessory,
            "rpgitem" => Self::RpgItem,
            "rpgissue" => Self::RpgIssue,
            "videogame" => Self::VideoGame,
            _ => Self::Unrecognized(UnrecognizedThingType(name.to_owned())),
        })
    }
}

/// A `<link>` from a thing to something related to it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Link {
    pub target: LinkTarget,
    pub name: String,
    /// Whether the link points back from the other end, such as from an expansion to its base game.
    pub inbound: bool,
}

/// What a [`Link`] points at, with an id of the matching type.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LinkTarget {
    /// For a base game, one of its expansions; for an expansion (an inbound link), a game it expands.
    Expansion(ThingId),
    /// Any other link type (designers, categories, …), with BGG's type name and the raw id.
    /// Each type has its own id space.
    Other { kind: String, id: u32 },
}

impl Thing {
    /// Parses the body of a thing response, which holds one `<item>` per requested id
    /// that BGG knows about. Unknown ids are left out rather than reported.
    ///
    /// BGG uses 0 for unknown numbers, so 0 becomes `None`; numbers that can't be 0 are `NonZero`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Api`] if BGG sent an `<errors>` document, or [`Error::Parse`] if `xml`
    /// isn't a thing document, including an item without exactly one primary name.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use bgg::{LinkTarget, Thing, ThingId};
    ///
    /// let xml = r#"
    ///     <items>
    ///       <item type="boardgameexpansion" id="51811">
    ///         <name type="primary" sortindex="1" value="Dominion: Seaside"/>
    ///         <playingtime value="30"/>
    ///         <link type="boardgameexpansion" id="36218" value="Dominion" inbound="true"/>
    ///       </item>
    ///     </items>"#;
    ///
    /// let seaside = Thing::list_from_xml(xml)?.remove(0);
    ///
    /// assert_eq!(seaside.playing_time, Some(Duration::from_mins(30)));
    /// assert_eq!(
    ///     seaside.expands().next().map(|link| &link.target),
    ///     Some(&LinkTarget::Expansion(ThingId::new(36218)))
    /// );
    /// # Ok::<(), bgg::Error>(())
    /// ```
    pub fn list_from_xml(xml: &str) -> Result<Vec<Self>, Error> {
        let raw: RawItems = crate::xml::parse(xml)?;
        raw.items.into_iter().map(Self::try_from).collect()
    }

    /// For an expansion, links to the games it expands. BGG marks these as inbound expansion links.
    pub fn expands(&self) -> impl Iterator<Item = &Link> {
        self.expansion_links(Direction::Inbound)
    }

    /// For a base game, links to its expansions.
    pub fn expansions(&self) -> impl Iterator<Item = &Link> {
        self.expansion_links(Direction::Outbound)
    }

    fn expansion_links(&self, direction: Direction) -> impl Iterator<Item = &Link> {
        let inbound = direction == Direction::Inbound;
        self.links.iter().filter(move |link| {
            matches!(link.target, LinkTarget::Expansion(_)) && link.inbound == inbound
        })
    }
}

/// Which end of a [`Link`] a thing is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Inbound,
    Outbound,
}

// Private mirrors of BGG's XML; see `collection.rs` for the pattern.

#[derive(Deserialize)]
struct RawItems {
    #[serde(rename = "item", default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    #[serde(rename = "@type")]
    thing_type: String,
    #[serde(rename = "@id")]
    id: u32,
    image: Option<String>,
    thumbnail: Option<String>,
    #[serde(rename = "name")]
    names: Vec<RawName>,
    #[serde(rename = "yearpublished")]
    year_published: Option<Value<i32>>,
    #[serde(rename = "minplayers")]
    min_players: Option<Value<u32>>,
    #[serde(rename = "maxplayers")]
    max_players: Option<Value<u32>>,
    #[serde(rename = "playingtime")]
    playing_time: Option<Value<u32>>,
    #[serde(rename = "minage")]
    min_age: Option<Value<u32>>,
    #[serde(rename = "link", default)]
    links: Vec<RawLink>,
    statistics: Option<RawStatistics>,
}

/// `<name type="primary" sortindex="1" value="Dominion"/>`
#[derive(Deserialize)]
struct RawName {
    #[serde(rename = "@type")]
    kind: String,
    #[serde(rename = "@sortindex")]
    sort_index: NonZeroUsize,
    #[serde(rename = "@value")]
    value: String,
}

/// `<link type="boardgameexpansion" id="36218" value="Dominion" inbound="true"/>`
#[derive(Deserialize)]
struct RawLink {
    #[serde(rename = "@type")]
    kind: String,
    #[serde(rename = "@id")]
    id: u32,
    #[serde(rename = "@value")]
    value: String,
    #[serde(rename = "@inbound", default)]
    inbound: bool,
}

#[derive(Deserialize)]
struct RawStatistics {
    ratings: RawRatings,
}

#[derive(Deserialize)]
struct RawRatings {
    ranks: RawRanks,
}

#[derive(Deserialize)]
struct RawRanks {
    #[serde(rename = "rank", default)]
    ranks: Vec<RawRank>,
}

/// `<rank type="subtype" name="boardgame" value="22"/>`; `value` may be "Not Ranked".
#[derive(Deserialize)]
struct RawRank {
    #[serde(rename = "@name")]
    name: String,
    #[serde(rename = "@value")]
    value: String,
}

impl TryFrom<RawItem> for Thing {
    type Error = Error;

    fn try_from(raw: RawItem) -> Result<Self, Error> {
        let (name, alternate_names) = split_names(raw.names)?;

        Ok(Self {
            id: ThingId::new(raw.id),
            thing_type: raw
                .thing_type
                .parse()
                .map_err(|_| invalid("thing type is blank"))?,
            name,
            alternate_names,
            year_published: known(raw.year_published),
            image: url(raw.image)?,
            thumbnail: url(raw.thumbnail)?,
            min_players: known(raw.min_players),
            max_players: known(raw.max_players),
            playing_time: minutes(raw.playing_time),
            min_age: known(raw.min_age),
            statistics: raw.statistics.map(Statistics::try_from).transpose()?,
            links: raw.links.into_iter().map(Link::from).collect(),
        })
    }
}

/// Separates the one primary name from the alternates.
fn split_names(names: Vec<RawName>) -> Result<(Name, Vec<Name>), Error> {
    let (primary, alternates): (Vec<_>, Vec<_>) =
        names.into_iter().partition(|name| name.kind == "primary");
    let [primary]: [RawName; 1] = primary
        .try_into()
        .map_err(|_| invalid("thing must have exactly one primary name"))?;

    Ok((
        primary.into(),
        alternates.into_iter().map(Name::from).collect(),
    ))
}

impl From<RawName> for Name {
    fn from(raw: RawName) -> Self {
        Self {
            value: raw.value,
            sort_index: raw.sort_index,
        }
    }
}

impl From<RawLink> for Link {
    fn from(raw: RawLink) -> Self {
        let target = match raw.kind.as_str() {
            "boardgameexpansion" => LinkTarget::Expansion(ThingId::new(raw.id)),
            _ => LinkTarget::Other {
                kind: raw.kind,
                id: raw.id,
            },
        };

        Self {
            target,
            name: raw.value,
            inbound: raw.inbound,
        }
    }
}

impl TryFrom<RawStatistics> for Statistics {
    type Error = Error;

    fn try_from(raw: RawStatistics) -> Result<Self, Error> {
        let board_game_rank = raw
            .ratings
            .ranks
            .ranks
            .iter()
            .find(|rank| rank.name == "boardgame");

        let rank =
            match board_game_rank.map(|rank| rank.value.as_str()) {
                None | Some("Not Ranked") => None,
                Some(value) => Some(value.parse().map_err(|_| {
                    invalid("board game rank is neither a number nor \"Not Ranked\"")
                })?),
            };

        Ok(Self { rank })
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;

    use super::*;

    const THING_2013: &str = include_str!("../../../fixtures/thing_2013.xml");
    const THING_EXPANSION_2013: &str = include_str!("../../../fixtures/thing_expansion_2013.xml");

    fn name(value: &str, sort_index: usize) -> Name {
        Name {
            value: value.to_string(),
            sort_index: NonZero::new(sort_index).unwrap(),
        }
    }

    #[test]
    fn parses_base_game() {
        let mut things = Thing::list_from_xml(THING_2013).unwrap();
        // Links have their own tests.
        things[0].links.clear();

        assert_eq!(
            things,
            vec![Thing {
                id: ThingId::new(37111),
                thing_type: ThingType::BoardGame,
                name: name("Battlestar Galactica", 1),
                alternate_names: vec![
                    name("Battlestar Galactica: Das Brettspiel", 1),
                    name("Battlestar Galactica: El juego de tablero", 1),
                    name("Battlestar Galactica: Gra planszowa", 1),
                    name("Battlestar Galactica: il gioco da tavolo", 1),
                    name("Battlestar Galactica: Le Jeu de Plateau", 1),
                    name("太空堡垒 卡拉狄加", 1),
                    name("太空堡垒卡拉狄加", 1),
                ],
                year_published: NonZero::new(2008),
                image: Some(
                    Url::parse("http://cf.geekdo-images.com/images/pic354500.jpg").unwrap()
                ),
                thumbnail: Some(
                    Url::parse("http://cf.geekdo-images.com/images/pic354500_t.jpg").unwrap()
                ),
                min_players: NonZero::new(3),
                max_players: NonZero::new(6),
                playing_time: Some(Duration::from_mins(180)),
                min_age: NonZero::new(10),
                statistics: Some(Statistics {
                    rank: NonZero::new(22),
                }),
                links: Vec::new(),
            }]
        );
    }

    #[test]
    fn parses_expansion() {
        let thing = Thing::list_from_xml(THING_EXPANSION_2013)
            .unwrap()
            .remove(0);

        assert_eq!(thing.thing_type, ThingType::BoardGameExpansion);
        assert_eq!(thing.name.value, "Dominion: Seaside");
    }

    #[test]
    fn parses_links() {
        let thing = Thing::list_from_xml(THING_2013).unwrap().remove(0);

        assert_eq!(thing.links.len(), 32);
        assert_eq!(
            thing.links[0],
            Link {
                target: LinkTarget::Other {
                    kind: "boardgamecategory".to_string(),
                    id: 1023,
                },
                name: "Bluffing".to_string(),
                inbound: false,
            }
        );
        assert!(thing.links.contains(&Link {
            target: LinkTarget::Other {
                kind: "boardgamedesigner".to_string(),
                id: 6651,
            },
            name: "Corey Konieczka".to_string(),
            inbound: false,
        }));
    }

    #[test]
    fn unknown_link_kinds_are_kept() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="primary" sortindex="1" value="Prototype"/>
                <link type="boardgameimplementation" id="7" value="Original"/>
              </item>
            </items>"#;

        let thing = Thing::list_from_xml(xml).unwrap().remove(0);

        assert_eq!(
            thing.links[0].target,
            LinkTarget::Other {
                kind: "boardgameimplementation".to_string(),
                id: 7,
            }
        );
    }

    #[test]
    fn expansion_expands_its_base_games() {
        let thing = Thing::list_from_xml(THING_EXPANSION_2013)
            .unwrap()
            .remove(0);

        let expands: Vec<_> = thing
            .expands()
            .map(|link| (&link.target, link.name.as_str()))
            .collect();

        assert_eq!(
            expands,
            [
                (&LinkTarget::Expansion(ThingId::new(36218)), "Dominion"),
                (
                    &LinkTarget::Expansion(ThingId::new(40834)),
                    "Dominion: Intrigue"
                ),
            ]
        );
        assert_eq!(thing.expansions().count(), 0);
    }

    #[test]
    fn base_game_lists_its_expansions() {
        let thing = Thing::list_from_xml(THING_2013).unwrap().remove(0);

        let expansions: Vec<_> = thing.expansions().map(|link| link.target.clone()).collect();

        assert_eq!(
            expansions,
            [141_648, 85905, 105_136, 43539].map(|id| LinkTarget::Expansion(ThingId::new(id)))
        );
        assert_eq!(thing.expands().count(), 0);
    }

    #[test]
    fn not_ranked_has_statistics_without_rank() {
        let thing = Thing::list_from_xml(THING_EXPANSION_2013)
            .unwrap()
            .remove(0);

        assert_eq!(thing.statistics, Some(Statistics { rank: None }));
    }

    #[test]
    fn unexpected_rank_is_a_parse_error() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="primary" sortindex="1" value="Prototype"/>
                <statistics page="1">
                  <ratings>
                    <ranks>
                      <rank type="subtype" id="1" name="boardgame" value="first"/>
                    </ranks>
                  </ratings>
                </statistics>
              </item>
            </items>"#;

        assert!(matches!(Thing::list_from_xml(xml), Err(Error::Parse(_))));
    }

    #[test]
    fn zero_and_missing_values_are_none() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="primary" sortindex="1" value="Prototype"/>
                <yearpublished value="0"/>
                <minplayers value="0"/>
                <playingtime value="0"/>
              </item>
            </items>"#;

        let thing = Thing::list_from_xml(xml).unwrap().remove(0);

        assert_eq!(thing.year_published, None);
        assert_eq!(thing.min_players, None);
        assert_eq!(thing.max_players, None);
        assert_eq!(thing.playing_time, None);
        assert_eq!(thing.min_age, None);
        assert_eq!(thing.statistics, None);
        assert_eq!(thing.image, None);
    }

    #[test]
    fn keeps_sort_index() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="primary" sortindex="5" value="The Prototype"/>
              </item>
            </items>"#;

        let thing = Thing::list_from_xml(xml).unwrap().remove(0);

        assert_eq!(thing.name, name("The Prototype", 5));
    }

    #[test]
    fn missing_primary_name_is_a_parse_error() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="alternate" sortindex="1" value="Alias"/>
              </item>
            </items>"#;

        assert!(matches!(Thing::list_from_xml(xml), Err(Error::Parse(_))));
    }

    #[test]
    fn two_primary_names_is_a_parse_error() {
        let xml = r#"
            <items>
              <item type="boardgame" id="42">
                <name type="primary" sortindex="1" value="One"/>
                <name type="primary" sortindex="1" value="Two"/>
              </item>
            </items>"#;

        assert!(matches!(Thing::list_from_xml(xml), Err(Error::Parse(_))));
    }

    #[test]
    fn unrecognized_types_keep_bgg_s_name() {
        let xml = r#"
            <items>
              <item type="boardgamecollectible" id="7">
                <name type="primary" sortindex="1" value="Card Sleeves"/>
              </item>
            </items>"#;

        let thing_type = &Thing::list_from_xml(xml).unwrap()[0].thing_type;

        assert!(matches!(thing_type, ThingType::Unrecognized(_)));
        assert_eq!(thing_type.as_str(), "boardgamecollectible");
    }

    #[test]
    fn a_thing_with_a_blank_type_is_a_parse_error() {
        let xml = r#"
            <items>
              <item type="" id="7">
                <name type="primary" sortindex="1" value="Card Sleeves"/>
              </item>
            </items>"#;

        assert!(matches!(Thing::list_from_xml(xml), Err(Error::Parse(_))));
    }

    #[test]
    fn a_thing_without_a_type_is_a_parse_error() {
        let xml = r#"
            <items>
              <item id="7">
                <name type="primary" sortindex="1" value="Card Sleeves"/>
              </item>
            </items>"#;

        assert!(matches!(Thing::list_from_xml(xml), Err(Error::Parse(_))));
    }

    #[test]
    fn unknown_ids_give_an_empty_list() {
        let things = Thing::list_from_xml(r#"<items termsofuse="x"></items>"#).unwrap();

        assert_eq!(things, Vec::new());
    }

    #[test]
    fn invalid_image_urls_are_parse_errors() {
        for (image, thumbnail) in [
            ("not a url", "http://x.test/t.jpg"),
            ("http://x.test/i.jpg", "not a url"),
        ] {
            let xml = format!(
                r#"<items>
                     <item type="boardgame" id="42">
                       <name type="primary" sortindex="1" value="Prototype"/>
                       <image>{image}</image>
                       <thumbnail>{thumbnail}</thumbnail>
                     </item>
                   </items>"#
            );

            assert!(
                matches!(Thing::list_from_xml(&xml), Err(Error::Parse(_))),
                "{image} / {thumbnail}"
            );
        }
    }

    #[test]
    fn rejects_other_documents() {
        assert!(matches!(
            Thing::list_from_xml(r#"<items><item type="boardgame"/></items>"#),
            Err(Error::Parse(_))
        ));
    }

    const RECOGNIZED: [ThingType; 6] = [
        ThingType::BoardGame,
        ThingType::BoardGameExpansion,
        ThingType::BoardGameAccessory,
        ThingType::RpgItem,
        ThingType::RpgIssue,
        ThingType::VideoGame,
    ];

    #[test]
    fn thing_types_have_bgg_s_names() {
        assert_eq!(
            RECOGNIZED.each_ref().map(ThingType::as_str),
            [
                "boardgame",
                "boardgameexpansion",
                "boardgameaccessory",
                "rpgitem",
                "rpgissue",
                "videogame",
            ]
        );
    }

    #[test]
    fn a_blank_thing_type_is_a_blank_thing_type_error() {
        for name in ["", "  \t"] {
            assert!(
                matches!(name.parse::<ThingType>(), Err(Error::BlankThingType)),
                "{name:?}"
            );
        }
    }

    #[test]
    fn bgg_s_names_are_recognized() {
        for thing_type in RECOGNIZED {
            assert_eq!(
                thing_type.as_str().parse::<ThingType>().unwrap(),
                thing_type
            );
        }
    }
}
