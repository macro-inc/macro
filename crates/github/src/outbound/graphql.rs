//! GitHub GraphQL response envelopes shared by OAuth and installation clients.

/// A response can contain both data and partial errors.
#[derive(serde::Deserialize)]
pub(crate) struct GraphqlResponse<T> {
    pub(crate) data: Option<T>,
    #[serde(default)]
    pub(crate) errors: Vec<GraphqlError>,
}

#[derive(serde::Deserialize)]
pub(crate) struct GraphqlError {
    #[cfg_attr(
        not(feature = "link"),
        expect(
            dead_code,
            reason = "Sync rejects partial GraphQL results without logging provider text"
        )
    )]
    pub(crate) message: String,
    #[serde(rename = "type")]
    #[cfg_attr(
        not(feature = "link"),
        expect(dead_code, reason = "Sync rejects every partial GraphQL error")
    )]
    pub(crate) kind: Option<String>,
}

#[cfg(feature = "link")]
impl GraphqlError {
    pub(crate) fn rejection(&self) -> crate::domain::models::GithubPullRequestUpdateRejection {
        use crate::domain::models::GithubPullRequestUpdateRejection;
        match self.kind.as_deref() {
            Some("NOT_FOUND") => GithubPullRequestUpdateRejection::NotFound,
            Some("FORBIDDEN") => GithubPullRequestUpdateRejection::Forbidden,
            _ => GithubPullRequestUpdateRejection::Invalid,
        }
    }
}
