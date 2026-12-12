/// Errors returned by this crate.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The response body wasn't the XML document we expected.
    #[error("could not parse BGG response")]
    Parse(#[from] quick_xml::DeError),
}
