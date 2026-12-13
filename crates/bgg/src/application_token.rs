//! The token that authorizes a registered BGG application.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{env, fs};

use secrecy::{ExposeSecret, SecretString};

use crate::Error;

/// A token for a registered BGG application, never blank. Its `Debug` output shows `[REDACTED]` in place of
/// the token.
///
/// Read it from a file with [`from_env`](Self::from_env) or [`from_file`](Self::from_file), which keeps it
/// out of the environment and the command line, or parse it from a string you already hold.
#[derive(Debug)]
pub struct ApplicationToken(SecretString);

impl ApplicationToken {
    /// The environment variable that [`from_env`](Self::from_env) reads the token file's path from.
    pub const FILE_VAR: &str = "BGG_APPLICATION_TOKEN_FILE";

    /// The token file's path when [`FILE_VAR`](Self::FILE_VAR) isn't set: where Render mounts secret files.
    pub const DEFAULT_FILE: &str = "/etc/secrets/bgg_application_token";

    /// Reads the token from the file that [`FILE_VAR`](Self::FILE_VAR) names, or from
    /// [`DEFAULT_FILE`](Self::DEFAULT_FILE) when it isn't set.
    ///
    /// # Errors
    ///
    /// As for [`from_file`](Self::from_file).
    pub fn from_env() -> Result<Self, Error> {
        Self::from_file(&file_path(env::var_os(Self::FILE_VAR)))
    }

    /// Reads the token from the file at `path`, ignoring surrounding whitespace such as a trailing newline.
    ///
    /// # Errors
    ///
    /// [`Error::ApplicationTokenFile`] if the file can't be read, and [`Error::BlankApplicationTokenFile`]
    /// if it holds nothing but whitespace.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let contents = fs::read_to_string(path).map_err(|source| Error::ApplicationTokenFile {
            path: path.to_path_buf(),
            source,
        })?;

        contents
            .parse()
            .map_err(|_| Error::BlankApplicationTokenFile {
                path: path.to_path_buf(),
            })
    }
}

impl FromStr for ApplicationToken {
    type Err = Error;

    /// Parses a token, ignoring surrounding whitespace such as a trailing newline.
    ///
    /// # Errors
    ///
    /// [`Error::BlankApplicationToken`] if `token` is nothing but whitespace.
    fn from_str(token: &str) -> Result<Self, Error> {
        let token = token.trim();
        if token.is_empty() {
            return Err(Error::BlankApplicationToken);
        }

        Ok(Self(SecretString::from(token)))
    }
}

/// The token file's path, given the value of [`ApplicationToken::FILE_VAR`]. Empty counts as unset.
fn file_path(var: Option<OsString>) -> PathBuf {
    var.filter(|value| !value.is_empty()).map_or_else(
        || PathBuf::from(ApplicationToken::DEFAULT_FILE),
        PathBuf::from,
    )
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

    /// A temporary file holding `contents` and a newline, as an editor would save it.
    fn token_file(contents: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "{contents}").unwrap();
        file
    }

    #[test]
    fn from_file_ignores_surrounding_whitespace() {
        let file = token_file("  abc123  ");

        let token = ApplicationToken::from_file(file.path()).unwrap();

        assert_eq!(token.expose_secret(), "abc123");
    }

    #[test]
    fn debug_output_hides_the_token() {
        let file = token_file("abc123");
        let token = ApplicationToken::from_file(file.path()).unwrap();

        let debug = format!("{token:?}");

        assert!(!debug.contains("abc123"), "the token leaked: {debug}");
    }

    #[test]
    fn parse_ignores_surrounding_whitespace() {
        let token: ApplicationToken = "  abc123\n".parse().unwrap();

        assert_eq!(token.expose_secret(), "abc123");
    }

    #[test]
    fn parsing_blank_is_a_blank_application_token_error() {
        assert!(matches!(
            " \n".parse::<ApplicationToken>(),
            Err(Error::BlankApplicationToken)
        ));
    }

    #[test]
    fn blank_file_is_a_blank_application_token_file_error() {
        let file = token_file("  ");

        assert!(matches!(
            ApplicationToken::from_file(file.path()),
            Err(Error::BlankApplicationTokenFile { path }) if path == file.path()
        ));
    }

    #[test]
    fn file_path_defaults_when_the_variable_is_unset() {
        assert_eq!(file_path(None), Path::new(ApplicationToken::DEFAULT_FILE));
    }

    #[test]
    fn file_path_defaults_when_the_variable_is_empty() {
        assert_eq!(
            file_path(Some("".into())),
            Path::new(ApplicationToken::DEFAULT_FILE)
        );
    }

    #[test]
    fn file_path_uses_the_variable_when_set() {
        assert_eq!(file_path(Some("a/token".into())), Path::new("a/token"));
    }

    // `env::set_var` is unsafe, which the lints forbid, so this can't choose the variable's value. It checks
    // that `from_env` reads the file `file_path` resolves, whatever the environment holds.
    #[test]
    fn from_env_reads_the_file_the_variable_resolves_to() {
        let path = file_path(env::var_os(ApplicationToken::FILE_VAR));

        assert_eq!(
            ApplicationToken::from_env().is_ok(),
            ApplicationToken::from_file(&path).is_ok()
        );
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
