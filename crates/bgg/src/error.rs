/// Errors returned by this crate.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// BGG answered with an `<errors>` document, for example for an unknown username.
    #[error("BGG returned an error: {}", .messages.join("; "))]
    Api { messages: Vec<String> },

    /// The response body wasn't the XML document we expected.
    #[error("could not parse BGG response")]
    Parse(#[from] quick_xml::DeError),
}
