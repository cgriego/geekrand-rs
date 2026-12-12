//! Shared handling for BGG's XML response bodies.

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::Deserialize;
use serde::de::DeserializeOwned;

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

/// Unwraps an optional `value` attribute, treating a missing element and BGG's 0 alike as unknown.
pub(crate) fn known<T: Default + PartialEq>(raw: Option<Value<T>>) -> Option<T> {
    raw.map(|raw| raw.value)
        .filter(|value| *value != T::default())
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
    fn parses_expected_document() {
        let greeting: Greeting = parse(r#"<greeting name="world"/>"#).unwrap();

        assert_eq!(greeting.name, "world");
    }

    #[test]
    fn errors_document_becomes_api_error() {
        let result: Result<Greeting, Error> = parse(INVALID_USERNAME);

        match result {
            Err(Error::Api { messages }) => assert_eq!(messages, ["Invalid username specified"]),
            other => panic!("expected Error::Api, got {other:?}"),
        }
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
