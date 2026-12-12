//! Shared handling for BGG's XML response bodies.

use std::num::NonZeroU32;
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::Error;

/// Deserializes a response body into `T`.
///
/// BGG reports some failures (an unknown username, for one) as an `<errors>` document with
/// HTTP 200. Those become [`Error::Api`]; anything else that doesn't match `T` is [`Error::Parse`].
pub(crate) fn parse<T: DeserializeOwned>(xml: &str) -> Result<T, Error> {
    if root_element_is(xml, "errors") {
        let raw: RawErrors = quick_xml::de::from_str(xml)?;
        let messages = raw.errors.into_iter().map(|error| error.message).collect();
        return Err(Error::Api { messages });
    }

    Ok(quick_xml::de::from_str(xml)?)
}

/// Whether the document's first element is named `name`. Malformed XML answers `false`
/// and is left for the deserializer to report.
fn root_element_is(xml: &str, name: &str) -> bool {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                return element.name().as_ref() == name;
            }
            Ok(Event::Eof) | Err(_) => return false,
            // XML declaration, comments, whitespace: keep looking.
            Ok(_) => {}
        }
    }
}

/// A [`Error::Parse`] for a document that deserialized but breaks one of BGG's guarantees.
pub(crate) fn invalid(message: &str) -> Error {
    Error::Parse(quick_xml::DeError::Custom(message.to_string()))
}

/// Any element whose content is a `value` attribute: `<minplayers value="3"/>`.
#[derive(Deserialize)]
pub(crate) struct Value<T> {
    #[serde(rename = "@value")]
    pub(crate) value: T,
}

/// Unwraps an optional `value` attribute into a `NonZero` type, treating a missing element and
/// BGG's 0 alike as unknown.
pub(crate) fn known<T, N: TryFrom<T>>(raw: Option<Value<T>>) -> Option<N> {
    raw.and_then(|raw| N::try_from(raw.value).ok())
}

/// Unwraps an optional `value` attribute holding minutes, such as `<playingtime value="45"/>`.
pub(crate) fn minutes(raw: Option<Value<u32>>) -> Option<Duration> {
    known(raw).map(|minutes: NonZeroU32| Duration::from_mins(minutes.get().into()))
}

/// Parses an optional URL element. BGG has sent protocol-relative URLs (`//cf.geekdo-images.com/…`),
/// which are taken as `https`.
pub(crate) fn url(raw: Option<String>) -> Result<Option<Url>, Error> {
    raw.map(|raw| {
        let absolute = if raw.starts_with("//") {
            format!("https:{raw}")
        } else {
            raw
        };
        Url::parse(&absolute).map_err(|_| invalid(&format!("invalid URL {absolute:?}")))
    })
    .transpose()
}

/// `<errors><error><message>…</message></error></errors>`
#[derive(Deserialize)]
struct RawErrors {
    #[serde(rename = "error", default)]
    errors: Vec<RawError>,
}

#[derive(Deserialize)]
struct RawError {
    message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Provisional: BGG doesn't document this body. Replace it with a captured response.
    const INVALID_USERNAME: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
        <errors>
          <error>
            <message>Invalid username specified</message>
          </error>
        </errors>"#;

    #[derive(Debug, Deserialize)]
    struct Greeting {
        #[serde(rename = "@name")]
        name: String,
    }

    #[test]
    fn parses_absolute_url() {
        let parsed = url(Some(
            "http://cf.geekdo-images.com/images/pic1.jpg".to_string(),
        ))
        .unwrap();

        assert_eq!(
            parsed.map(String::from).as_deref(),
            Some("http://cf.geekdo-images.com/images/pic1.jpg")
        );
    }

    #[test]
    fn protocol_relative_url_becomes_https() {
        let parsed = url(Some("//cf.geekdo-images.com/images/pic1.jpg".to_string())).unwrap();

        assert_eq!(
            parsed.map(String::from).as_deref(),
            Some("https://cf.geekdo-images.com/images/pic1.jpg")
        );
    }

    #[test]
    fn missing_url_is_none() {
        assert_eq!(url(None).unwrap(), None);
    }

    #[test]
    fn invalid_url_is_a_parse_error() {
        assert!(matches!(
            url(Some("not a url".to_string())),
            Err(Error::Parse(_))
        ));
    }

    #[test]
    fn parses_expected_document() {
        let greeting: Greeting = parse(r#"<greeting name="world"/>"#).unwrap();

        assert_eq!(greeting.name, "world");
    }

    #[test]
    fn errors_document_becomes_api_error() {
        let result: Result<Greeting, Error> = parse(INVALID_USERNAME);

        assert!(
            matches!(&result, Err(Error::Api { messages }) if messages == &["Invalid username specified"]),
            "expected Error::Api, got {result:?}"
        );
    }

    #[test]
    fn malformed_errors_document_is_a_parse_error() {
        let result: Result<Greeting, Error> =
            parse("<errors><error><text>no message</text></error></errors>");

        assert!(matches!(result, Err(Error::Parse(_))));
    }

    #[test]
    fn keeps_every_message() {
        let xml = "<errors>\
                     <error><message>first</message></error>\
                     <error><message>second</message></error>\
                   </errors>";

        let result: Result<Greeting, Error> = parse(xml);

        assert!(matches!(result, Err(Error::Api { messages }) if messages == ["first", "second"]));
    }

    #[test]
    fn other_documents_are_parse_errors() {
        let result: Result<Greeting, Error> = parse("<something-else/>");

        assert!(matches!(result, Err(Error::Parse(_))));
    }

    #[test]
    fn malformed_xml_is_a_parse_error() {
        let result: Result<Greeting, Error> = parse("<greeting name=");

        assert!(matches!(result, Err(Error::Parse(_))));
    }
}
