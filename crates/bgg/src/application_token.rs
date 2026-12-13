//! The token that authorizes a registered BGG application.

use std::fs;
use std::path::Path;

use secrecy::{ExposeSecret, SecretString};

use crate::Error;

/// A token for a registered BGG application. It's read from a file, which keeps it out of the environment
/// and the command line.
pub struct ApplicationToken(SecretString);

impl ApplicationToken {
    /// Reads the token from the file at `path`, ignoring surrounding whitespace such as a trailing newline.
    ///
    /// # Errors
    ///
    /// [`Error::ApplicationTokenFile`] if the file can't be read, and [`Error::BlankApplicationToken`] if
    /// it holds nothing but whitespace.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let contents = fs::read_to_string(path).map_err(|source| Error::ApplicationTokenFile {
            path: path.to_path_buf(),
            source,
        })?;

        let token = contents.trim();
        if token.is_empty() {
            return Err(Error::BlankApplicationToken {
                path: path.to_path_buf(),
            });
        }

        Ok(Self(SecretString::from(token)))
    }
}

impl ExposeSecret<str> for ApplicationToken {
    fn expose_secret(&self) -> &str {
        self.0.expose_secret()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn from_file_ignores_surrounding_whitespace() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "  abc123  ").unwrap();

        let token = ApplicationToken::from_file(file.path()).unwrap();

        assert_eq!(token.expose_secret(), "abc123");
    }

    #[test]
    fn blank_file_is_a_blank_application_token_error() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "  ").unwrap();

        assert!(matches!(
            ApplicationToken::from_file(file.path()),
            Err(Error::BlankApplicationToken { path }) if path == file.path()
        ));
    }

    #[test]
    fn unreadable_file_is_an_application_token_file_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");

        assert!(matches!(
            ApplicationToken::from_file(&missing),
            Err(Error::ApplicationTokenFile { path, source })
                if path == missing && source.kind() == std::io::ErrorKind::NotFound
        ));
    }
}
