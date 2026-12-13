//! The BGG API token.

use std::fs;
use std::path::Path;

use secrecy::{ExposeSecret, SecretString};

use crate::Error;

/// A BGG API token, read from a file so it stays out of the environment and the command line.
pub struct Token(SecretString);

impl Token {
    /// Reads the token from the file at `path`, ignoring surrounding whitespace such as a trailing newline.
    ///
    /// # Errors
    ///
    /// [`Error::TokenFile`] if the file can't be read.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let contents = fs::read_to_string(path).map_err(|source| Error::TokenFile {
            path: path.to_path_buf(),
            source,
        })?;

        Ok(Self(SecretString::from(contents.trim())))
    }
}

impl ExposeSecret<str> for Token {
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

        let token = Token::from_file(file.path()).unwrap();

        assert_eq!(token.expose_secret(), "abc123");
    }

    #[test]
    fn unreadable_file_is_a_token_file_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");

        assert!(matches!(
            Token::from_file(&missing),
            Err(Error::TokenFile { path, source })
                if path == missing && source.kind() == std::io::ErrorKind::NotFound
        ));
    }
}
