//! Google's regular REST APIs for the API connectors whose calls are plain
//! JSON: Tasks, Meet, Forms, YouTube Data, and YouTube Analytics, plus Drive
//! for listing forms. Errors read like Drive's, so `ToolError` treats them the
//! same.

use std::time::Duration;

use reqwest::{Method, RequestBuilder};
use serde_json::Value;
use url::Url;

use super::google_drive::{DriveError, checked, json_body, json_read, with_path};

/// One Google REST API: its host, its versioned root path, and the name a
/// caller reads in an error.
#[derive(Clone)]
pub struct GoogleRestApi {
    http: reqwest::Client,
    base_url: Url,
    root: &'static [&'static str],
    service: &'static str,
}

impl GoogleRestApi {
    fn new(
        base_url: Url,
        root: &'static [&'static str],
        service: &'static str,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .user_agent(connect_core::outbound::USER_AGENT)
            .build()?;
        Ok(Self {
            http,
            base_url,
            root,
            service,
        })
    }

    fn request(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> RequestBuilder {
        self.http
            .request(
                method,
                with_path(&self.base_url, self.root, segments, query),
            )
            .bearer_auth(token)
    }

    pub async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, DriveError> {
        json_read(
            || self.request(Method::GET, token, segments, query),
            self.service,
        )
        .await
    }

    pub async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, DriveError> {
        json_body(
            self.request(Method::POST, token, segments, query)
                .json(body),
            self.service,
        )
        .await
    }

    pub async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, DriveError> {
        json_body(
            self.request(Method::PATCH, token, segments, query)
                .json(body),
            self.service,
        )
        .await
    }

    /// A call whose success has no body (`DELETE` answers 204).
    pub async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), DriveError> {
        let service = self.service;
        let response = self
            .request(Method::DELETE, token, segments, &[])
            .send()
            .await
            .map_err(|error| DriveError::transport(service, &error))?;
        checked(response, service).await.map(|_| ())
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
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_bases(GoogleBaseUrls::default())
    }

    /// One base per service, for the local vendor mocks. A service left
    /// `None` keeps its Google host; in mock mode its app isn't served, so
    /// nothing reaches it.
    pub fn with_bases(bases: GoogleBaseUrls) -> Result<Self, reqwest::Error> {
        let api =
            |base: Option<Url>,
             (default, root, service): (&str, &'static [&'static str], &'static str)| {
                GoogleRestApi::new(
                    base.unwrap_or_else(|| Url::parse(default).expect("static URL")),
                    root,
                    service,
                )
            };
        Ok(Self {
            tasks: api(bases.tasks, TASKS)?,
            meet: api(bases.meet, MEET)?,
            forms: api(bases.forms, FORMS)?,
            drive: api(bases.drive, DRIVE)?,
            youtube: api(bases.youtube, YOUTUBE)?,
            youtube_analytics: api(bases.youtube_analytics, YOUTUBE_ANALYTICS)?,
        })
    }

    /// Every API on one server: what a test mocks. Paths keep their roots
    /// (`/tasks/v1/...`, `/v2/...`, `/v1/...`, `/drive/v3/...`, `/youtube/v3/...`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        Ok(Self {
            tasks: GoogleRestApi::new(base_url.clone(), TASKS.1, TASKS.2)?,
            meet: GoogleRestApi::new(base_url.clone(), MEET.1, MEET.2)?,
            forms: GoogleRestApi::new(base_url.clone(), FORMS.1, FORMS.2)?,
            drive: GoogleRestApi::new(base_url.clone(), DRIVE.1, DRIVE.2)?,
            youtube: GoogleRestApi::new(base_url.clone(), YOUTUBE.1, YOUTUBE.2)?,
            youtube_analytics: GoogleRestApi::new(
                base_url,
                YOUTUBE_ANALYTICS.1,
                YOUTUBE_ANALYTICS.2,
            )?,
        })
    }
}

/// A base per Google REST service, for [`GoogleApis::with_bases`].
#[derive(Default)]
pub struct GoogleBaseUrls {
    pub tasks: Option<Url>,
    pub meet: Option<Url>,
    pub forms: Option<Url>,
    pub drive: Option<Url>,
    pub youtube: Option<Url>,
    pub youtube_analytics: Option<Url>,
}
