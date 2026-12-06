//! Google's regular REST APIs for the API connectors whose calls are plain
//! JSON: Tasks, Meet, Forms, YouTube Data, and YouTube Analytics, plus Drive
//! for listing forms. Errors read like Drive's, so `ToolError` treats them the
//! same.

use std::time::Duration;

use reqwest::{Method, RequestBuilder};
use serde_json::Value;
use tracing::field::Empty;
use url::Url;

use super::rest::{
    checked, finished, json_body, json_read, once, send, transport_error, with_path,
};
use crate::domain::{models::RestError, ports::GoogleRest};

/// One Google REST API: its host, its versioned root path, and the name a
/// caller reads in an error. Every one shares [`GoogleApis`]' client.
#[derive(Clone)]
pub struct GoogleRestApi {
    http: reqwest::Client,
    base_url: Url,
    root: &'static [&'static str],
    service: &'static str,
}

impl GoogleRestApi {
    fn new(
        http: reqwest::Client,
        base_url: Url,
        root: &'static [&'static str],
        service: &'static str,
    ) -> Self {
        Self {
            http,
            base_url,
            root,
            service,
        }
    }

    fn request(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<RequestBuilder, RestError> {
        let url = with_path(&self.base_url, self.root, segments, query, self.service)?;
        Ok(self.http.request(method, url).bearer_auth(token))
    }
}

#[async_trait::async_trait]
impl GoogleRest for GoogleRestApi {
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = self.service, method = "GET", attempts = Empty, outcome = Empty))]
    async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, RestError> {
        finished(
            json_read(
                || self.request(Method::GET, token, segments, query),
                self.service,
            )
            .await,
        )
    }

    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = self.service, method = "POST", attempts = Empty, outcome = Empty))]
    async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError> {
        finished(once(
            async {
                let request = self.request(Method::POST, token, segments, query)?;
                json_body(request.json(body), self.service).await
            }
            .await,
        ))
    }

    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = self.service, method = "PATCH", attempts = Empty, outcome = Empty))]
    async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError> {
        finished(once(
            async {
                let request = self.request(Method::PATCH, token, segments, query)?;
                json_body(request.json(body), self.service).await
            }
            .await,
        ))
    }

    /// A call whose success has no body (`DELETE` answers 204).
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = self.service, method = "DELETE", attempts = Empty, outcome = Empty))]
    async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), RestError> {
        let service = self.service;
        finished(once(
            async {
                let response = send(self.request(Method::DELETE, token, segments, &[])?)
                    .await
                    .map_err(|error| transport_error(service, &error))?;
                checked(response, service).await.map(|_| ())
            }
            .await,
        ))
    }
}

/// The REST APIs behind the Google API connectors other than Drive.
#[derive(Clone)]
pub struct GoogleApis {
    /// `google_tasks`: <https://developers.google.com/workspace/tasks/reference/rest>
    pub tasks: GoogleRestApi,
    /// `google_meet`: <https://developers.google.com/workspace/meet/api/reference/rest>
    pub meet: GoogleRestApi,
    /// `google_forms`: <https://developers.google.com/workspace/forms/api/reference/rest>
    pub forms: GoogleRestApi,
    /// Drive v3, which `google_forms` lists forms with: the Forms API can't.
    pub drive: GoogleRestApi,
    /// `youtube`: <https://developers.google.com/youtube/v3/docs>
    pub youtube: GoogleRestApi,
    /// `youtube`: <https://developers.google.com/youtube/analytics/reference/reports/query>
    pub youtube_analytics: GoogleRestApi,
}

const TASKS: (&str, &[&str], &str) = (
    "https://tasks.googleapis.com",
    &["tasks", "v1"],
    "Google Tasks API",
);
const MEET: (&str, &[&str], &str) = (
    "https://meet.googleapis.com",
    &["v2"],
    "Google Meet REST API",
);
const FORMS: (&str, &[&str], &str) = ("https://forms.googleapis.com", &["v1"], "Google Forms API");
const DRIVE: (&str, &[&str], &str) = (
    "https://www.googleapis.com",
    &["drive", "v3"],
    "Google Drive API",
);
const YOUTUBE: (&str, &[&str], &str) = (
    "https://www.googleapis.com",
    &["youtube", "v3"],
    "YouTube Data API",
);
const YOUTUBE_ANALYTICS: (&str, &[&str], &str) = (
    "https://youtubeanalytics.googleapis.com",
    &["v2"],
    "YouTube Analytics API",
);

impl GoogleApis {
    /// Google's own hosts.
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_bases(GoogleBaseUrls::default())
    }

    /// One client for every Google REST API: built once, with the read
    /// timeout each call had.
    fn client() -> Result<reqwest::Client, reqwest::Error> {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .user_agent(connect_core::outbound::USER_AGENT)
            .build()
    }

    /// One base per service, for the local vendor mocks. A service left
    /// `None` keeps its Google host; in mock mode its app isn't served, so
    /// nothing reaches it.
    pub fn with_bases(bases: GoogleBaseUrls) -> Result<Self, reqwest::Error> {
        let http = Self::client()?;
        let api =
            |base: Option<Url>,
             (default, root, service): (&str, &'static [&'static str], &'static str)| {
                GoogleRestApi::new(
                    http.clone(),
                    base.unwrap_or_else(|| Url::parse(default).expect("static URL")),
                    root,
                    service,
                )
            };
        Ok(Self {
            tasks: api(bases.tasks, TASKS),
            meet: api(bases.meet, MEET),
            forms: api(bases.forms, FORMS),
            drive: api(bases.drive, DRIVE),
            youtube: api(bases.youtube, YOUTUBE),
            youtube_analytics: api(bases.youtube_analytics, YOUTUBE_ANALYTICS),
        })
    }

    /// Every API on one server: what a test mocks. Paths keep their roots
    /// (`/tasks/v1/...`, `/v2/...`, `/v1/...`, `/drive/v3/...`, `/youtube/v3/...`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        Self::with_bases(GoogleBaseUrls {
            tasks: Some(base_url.clone()),
            meet: Some(base_url.clone()),
            forms: Some(base_url.clone()),
            drive: Some(base_url.clone()),
            youtube: Some(base_url.clone()),
            youtube_analytics: Some(base_url),
        })
    }
}

/// A base per Google REST service, for [`GoogleApis::with_bases`].
#[derive(Default)]
pub struct GoogleBaseUrls {
    /// Tasks.
    pub tasks: Option<Url>,
    /// Meet.
    pub meet: Option<Url>,
    /// Forms.
    pub forms: Option<Url>,
    /// Drive, for listing forms.
    pub drive: Option<Url>,
    /// YouTube Data.
    pub youtube: Option<Url>,
    /// YouTube Analytics.
    pub youtube_analytics: Option<Url>,
}
