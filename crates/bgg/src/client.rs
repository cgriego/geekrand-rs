//! The HTTP client for BGG XML API2.

use secrecy::ExposeSecret;

use crate::{ApplicationToken, Error, Thing, ThingIds};

/// Sends requests to BGG XML API2, authorized by an [`ApplicationToken`].
#[derive(Debug)]
pub struct BggClient {
    http: reqwest::Client,
    application_token: ApplicationToken,
    base_url: String,
}

impl BggClient {
    /// BGG XML API2. Without `www`, which BGG says may interfere with request authorization.
    pub const BASE_URL: &str = "https://boardgamegeek.com/xmlapi2";

    /// A client for BGG XML API2.
    #[must_use]
    pub fn new(application_token: ApplicationToken) -> Self {
        Self::with_base_url(application_token, Self::BASE_URL)
    }

    /// A client for an API at another address, such as a test server.
    #[must_use]
    pub fn with_base_url(application_token: ApplicationToken, base_url: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            application_token,
            base_url: base_url.to_owned(),
        }
    }

    /// Fetches the things with these ids, with their statistics.
    ///
    /// # Errors
    ///
    /// [`Error::Http`] if the request fails or BGG answers with an error status, and the errors of
    /// [`Thing::list_from_xml`] for the response.
    pub async fn thing(&self, ids: &ThingIds) -> Result<Vec<Thing>, Error> {
        let ids = ids
            .as_slice()
            .iter()
            .map(|id| id.get().to_string())
            .collect::<Vec<_>>()
            .join(",");
        let body = self.get("thing", &[("id", &ids), ("stats", "1")]).await?;

        Thing::list_from_xml(&body)
    }

    /// Sends a GET request to `endpoint` with the application token, and returns the body of a success response.
    async fn get(&self, endpoint: &str, query: &[(&str, &str)]) -> Result<String, reqwest::Error> {
        let response = self
            .http
            .get(format!("{}/{endpoint}", self.base_url))
            .bearer_auth(self.application_token.expose_secret())
            .query(query)
            .send()
            .await?;

        response.error_for_status()?.text().await
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::ThingId;

    const THING_2013: &str = include_str!("../../../fixtures/thing_2013.xml");

    fn client(server: &MockServer) -> BggClient {
        BggClient::with_base_url("abc123".parse().unwrap(), &server.uri())
    }

    fn ids(ids: &[u32]) -> ThingIds {
        ThingIds::try_from(ids.iter().copied().map(ThingId::new).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn new_targets_bgg() {
        let client = BggClient::new("abc123".parse().unwrap());

        assert_eq!(client.base_url, BggClient::BASE_URL);
    }

    #[tokio::test]
    async fn thing_sends_the_ids_and_application_token_and_parses_the_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/thing"))
            .and(query_param("id", "37111,36218"))
            .and(query_param("stats", "1"))
            .and(header("authorization", "Bearer abc123"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(1)
            .mount(&server)
            .await;

        let things = client(&server).thing(&ids(&[37111, 36218])).await.unwrap();

        assert_eq!(things, Thing::list_from_xml(THING_2013).unwrap());
    }

    #[tokio::test]
    async fn an_unusable_base_url_is_an_http_error() {
        let client = BggClient::with_base_url("abc123".parse().unwrap(), "not a url");

        assert!(matches!(
            client.thing(&ids(&[37111])).await,
            Err(Error::Http(_))
        ));
    }

    #[tokio::test]
    async fn an_error_status_is_an_http_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        assert!(matches!(
            client(&server).thing(&ids(&[37111])).await,
            Err(Error::Http(error)) if error.status() == Some(reqwest::StatusCode::INTERNAL_SERVER_ERROR)
        ));
    }
}
