//! Provider-neutral ordered code-review stacks.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Provider-canonical repository and review identity; adapters interpret the repository key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeReviewReference {
    /// An opaque provider repository identity, not a transport URL.
    pub repository: String,
    /// Provider review number.
    pub number: u64,
}
/// Where the stack relationship comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CodeReviewStackSource {
    /// The provider owns the relationship and ordering.
    ProviderNative,
    /// An indexed branch chain supplies the relationship.
    Derived,
}

/// A review's display state, independent of its provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CodeReviewStackStatus {
    /// Open and ready for review.
    Open,
    /// Open as a draft.
    Draft,
    /// Merged into the base.
    Merged,
    /// Closed without merging.
    Closed,
}

/// One member of an ordered stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CodeReviewStackItem {
    /// Stable opaque provider identity; never use this as a Macro navigation ID.
    pub provider_id: String,
    /// A visible record in the anchor's source; absent for unindexed or inaccessible records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macro_pr_id: Option<Uuid>,
    /// Provider review number.
    pub number: u64,
    /// Review title.
    pub title: String,
    /// Normalized review state.
    pub status: CodeReviewStackStatus,
    /// Provider URL, including for members without a Macro record.
    pub url: String,
}

/// An authoritative base-to-tip stack, including the current review's one-based position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CodeReviewStack {
    /// Stable opaque provider or derived stack identity.
    pub id: String,
    /// Relationship authority.
    pub source: CodeReviewStackSource,
    /// Current review position; one is nearest the base branch.
    pub position: u32,
    /// Complete ordered members. Providers must reject truncated or inconsistent snapshots.
    pub items: Vec<CodeReviewStackItem>,
}

/// A complete stack snapshot for a stored pull request; `None` confirms it is standalone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubPullRequestStackUpdate {
    /// The existing pull request row to update.
    pub github_key: String,
    /// Canonical stack data, without source-specific Macro record IDs.
    pub stack: Option<CodeReviewStack>,
}

impl CodeReviewStack {
    /// Derive source-scoped lookup keys from the stored anchor key, not from provider URLs.
    pub fn github_keys(&self, github_key: &str) -> Vec<String> {
        let Some((repository, _)) = github_key.rsplit_once("/pull/") else {
            return Vec::new();
        };
        self.items
            .iter()
            .map(|item| format!("{repository}/pull/{}", item.number))
            .collect()
    }

    /// Use only database-resolved source IDs, discarding any IDs in the stored snapshot.
    pub fn set_macro_ids(
        &mut self,
        keys: &[String],
        ids: &std::collections::BTreeMap<String, Uuid>,
    ) {
        for item in &mut self.items {
            item.macro_pr_id = None;
        }
        for (item, key) in self.items.iter_mut().zip(keys) {
            item.macro_pr_id = ids.get(key).copied();
        }
    }
}
