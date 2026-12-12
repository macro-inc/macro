//! Github Link Service implemenation

use std::num::NonZeroUsize;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::Utc;
use github_pull_requests_core::ports::GithubPullRequestService;
use lru::LruCache;
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use sha2::{Digest, Sha256};

use crate::{
    models::{
        EnrichedGithubPullRequest, GithubAccessToken, GithubAsyncMergeAction,
        GithubAsyncMergeResult, GithubAsyncMergeSubmission, GithubDraftOutcome, GithubError,
        GithubGrantLinkOutcome, GithubLink, GithubLinkStatus, GithubLinkToken, GithubMergeMethod,
        GithubMergeOutcome, GithubMergeRejection, GithubPullRequestMergeOptions,
        GithubPullRequestMergeabilityEntry, GithubPullRequestMergeabilityRequest,
        GithubPullRequestNumber, GithubPullRequestRef, GithubStateOutcome,
        MergeGithubPullRequestRequest, MergeGithubPullRequestResponse,
        ReadGithubPullRequestMergeStatus, SetGithubPullRequestAutoMergeRequest,
        SetGithubPullRequestDraftRequest, SetGithubPullRequestDraftResponse,
        SetGithubPullRequestStateRequest, SetGithubPullRequestStateResponse,
    },
    ports::{Auth, GithubAutoMergeOperation, GithubLinkService, GithubOauth, GithubRepo},
};

/// Github link config
#[derive(Debug)]
pub struct GithubLinkConfig {
    /// The github application client id
    pub client_id: String,
    /// The github application client secret
    pub client_secret: String,
    /// The id of the github identity provider in fusionauth
    pub idp_id: String,
}

/// The concrete github link service implementation.
pub struct GithubLinkServiceImpl<
    R: GithubRepo,
    U: GithubOauth,
    F: Auth,
    E: GithubPullRequestService,
> {
    repo: R,
    oauth: U,
    auth: F,
    pull_request_service: E,
    config: super::GithubLinkConfig,
    validated: ValidatedTokens,
}

/// How long a token GitHub accepted is handed out without asking GitHub
/// again. Every connected-app call reads the link token, often twice; asking
/// GitHub's `/user` each time costs ~170 ms and spends the user's GitHub
/// rate limit. A token revoked inside the window fails at GitHub instead.
const TOKEN_VALIDATION_WINDOW: Duration = Duration::from_secs(60);

/// Bounds the remembered tokens; freshness comes from the window.
const VALIDATED_TOKEN_CAPACITY: NonZeroUsize = NonZeroUsize::new(4096).unwrap();

/// Digests of tokens GitHub accepted, with when it last did. Only accepted
/// tokens are remembered, so a rejected one is checked on every read.
struct ValidatedTokens {
    window: Duration,
    accepted: Mutex<LruCache<[u8; 32], Instant>>,
}

impl ValidatedTokens {
    fn new() -> Self {
        Self {
            window: TOKEN_VALIDATION_WINDOW,
            accepted: Mutex::new(LruCache::new(VALIDATED_TOKEN_CAPACITY)),
        }
    }

    fn digest(token: &str) -> [u8; 32] {
        Sha256::digest(token.as_bytes()).into()
    }

    fn is_fresh(&self, token: &str) -> bool {
        let mut accepted = self.accepted.lock().unwrap_or_else(PoisonError::into_inner);
        accepted
            .get(&Self::digest(token))
            .is_some_and(|at| at.elapsed() < self.window)
    }

    fn accept(&self, token: &str) {
        let mut accepted = self.accepted.lock().unwrap_or_else(PoisonError::into_inner);
        accepted.put(Self::digest(token), Instant::now());
    }
}

impl<R: GithubRepo, U: GithubOauth, F: Auth, E: GithubPullRequestService>
    GithubLinkServiceImpl<R, U, F, E>
{
    /// Create a new github link service.
    pub fn new(
        repo: R,
        oauth: U,
        auth: F,
        pull_request_service: E,
        config: super::GithubLinkConfig,
    ) -> Self {
        Self {
            repo,
            oauth,
            auth,
            pull_request_service,
            config,
            validated: ValidatedTokens::new(),
        }
    }

    /// Check tokens with GitHub again after `window` instead of
    /// [`TOKEN_VALIDATION_WINDOW`].
    #[cfg(test)]
    pub(crate) fn with_token_validation_window(mut self, window: Duration) -> Self {
        self.validated.window = window;
        self
    }

    async fn find_user_link(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<Option<GithubLink>, GithubError> {
        self.repo
            .get_github_link_by_user_id(macro_user_id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))
    }

    async fn validated_access_token(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<GithubAccessToken, GithubError> {
        let link = self
            .find_user_link(macro_user_id)
            .await?
            .ok_or(GithubError::NoLinkFound)?;

        self.validated_link_access_token(&link).await
    }

    /// Records on its span whether GitHub was asked (`checked`, `rejected`)
    /// or a token it accepted within [`TOKEN_VALIDATION_WINDOW`] was reused
    /// (`cached`). No `err`: a missing or rejected token is an expected
    /// answer; only failed FusionAuth and GitHub calls log an error.
    #[tracing::instrument(
        name = "github.link_access_token",
        skip_all,
        fields(token_check = tracing::field::Empty)
    )]
    async fn validated_link_access_token(
        &self,
        link: &GithubLink,
    ) -> Result<GithubAccessToken, GithubError> {
        let access_token = self
            .auth
            .retreive_access_token(
                &link.fusionauth_user_id,
                &self.config.idp_id,
                &link.github_user_id,
            )
            .await
            .map_err(Into::into)
            .inspect_err(|error| {
                tracing::error!(error = ?error, "could not read the link token");
            })?
            .ok_or(GithubError::ReauthenticationRequired)?;

        let span = tracing::Span::current();
        if self.validated.is_fresh(access_token.as_str()) {
            span.record("token_check", "cached");
            return Ok(access_token);
        }

        let token_is_expired = self
            .oauth
            .is_access_token_expired(access_token.as_str())
            .await
            .map_err(Into::into)
            .inspect_err(|error| {
                tracing::error!(error = ?error, "could not check the link token with GitHub");
            })?;

        if token_is_expired {
            span.record("token_check", "rejected");
            return Err(GithubError::ReauthenticationRequired);
        }

        span.record("token_check", "checked");
        self.validated.accept(access_token.as_str());
        Ok(access_token)
    }

    /// Deletes the user's link, only while it is `expected_link_id` when
    /// one is given.
    async fn delete_link(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        expected_link_id: Option<&uuid::Uuid>,
    ) -> Result<(), GithubError> {
        let mut user_guard = self
            .repo
            .lock_user_link(macro_user_id.as_ref())
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;
        let Some(link) = self.find_user_link(macro_user_id).await? else {
            tracing::trace!("no github link found for user");
            return Ok(());
        };

        self.repo
            .lock_github_account(&mut user_guard, &link.github_user_id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;
        // A different sharer may have repaired the owner while we waited.
        let link = self
            .find_user_link(macro_user_id)
            .await?
            .ok_or(GithubError::NoLinkFound)?;
        // A retried delete must not remove a link made since the caller read it.
        if expected_link_id.is_some_and(|expected| *expected != link.id) {
            tracing::info!("the user linked github again; keeping the new link");
            return Ok(());
        }

        // Count how many Macro users share this GitHub account. The FusionAuth
        // IdP link + token live on the owner's row and are reused by every
        // sharer, so we must only tear the grant down when this is the last row.
        let link_count = self
            .repo
            .count_github_links_by_github_user_id(&link.github_user_id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;

        if link_count > 1 {
            // Other Macro users still share this GitHub account: leave the
            // FusionAuth grant in place so the remaining sharers keep working.
            //
            // Note: if the row being deleted is the OWNER's, the FusionAuth link
            // becomes orphaned (no row carries the IdP link anymore), but this is
            // benign — sharers still resolve the grant via the owner's
            // `fusionauth_user_id` stored on their own rows, and the final row
            // deletion below (when the last sharer leaves) cleans it up.
        } else {
            // This is the last/only row for this GitHub account: unlink
            // FusionAuth (and clear the Redis cache) before removing the row.
            self.auth
                .delete_user_link(&link, &self.config.idp_id)
                .await
                .map_err(Into::into)?;
        }

        // Delete from repo
        self.repo
            .delete_github_link(&link.id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;

        Ok(())
    }

    /// Validate against live settings before any immediate merge.
    async fn resolve_merge_method(
        &self,
        access_token: &GithubAccessToken,
        request: &MergeGithubPullRequestRequest,
    ) -> Result<(GithubMergeMethod, crate::models::GithubMergeOptionsSnapshot), GithubError> {
        let snapshot = self
            .oauth
            .get_pull_request_merge_options(
                access_token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
            )
            .await
            .map_err(Into::into)?;
        let settings = &snapshot.options;
        let method = request
            .merge_method
            .or(settings.default_merge_method)
            .ok_or_else(|| GithubError::PullRequestMergeRejected {
                rejection: GithubMergeRejection::NotMergeable,
                message: "This repository does not allow any merge method.".to_string(),
            })?;
        if !settings.allowed_merge_methods.contains(&method) {
            return Err(GithubError::PullRequestMergeRejected {
                rejection: GithubMergeRejection::Invalid,
                message: "This repository does not allow the selected merge method.".to_string(),
            });
        }
        Ok((method, snapshot))
    }

    /// The pull request as GitHub reports it after a merge, a draft change, or
    /// a close or reopen, written back to its foreign entities so the app
    /// shows the change before the webhook arrives. Best-effort: the change
    /// already happened.
    async fn refresh_changed_pull_request(
        &self,
        access_token: &GithubAccessToken,
        reference: GithubPullRequestRef,
    ) -> Option<EnrichedGithubPullRequest> {
        let details = self
            .oauth
            .get_pull_request_details(
                access_token.as_str(),
                &reference.owner,
                &reference.repo,
                reference.number,
            )
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    error=?error,
                    repo_owner = reference.owner.as_str(),
                    repo=%reference.repo,
                    number=reference.number,
                    "failed to refresh GitHub pull request after a change"
                );
            })
            .ok()?;
        let pull_request = EnrichedGithubPullRequest::from_details(reference, details);
        self.refresh_stored_pull_request(&pull_request).await;
        Some(pull_request)
    }

    async fn refresh_stored_pull_request(&self, pull_request: &EnrichedGithubPullRequest) {
        if let Err(error) = self
            .pull_request_service
            .refresh_pull_request(pull_request)
            .await
        {
            tracing::warn!(
                error=?error,
                github_key=%pull_request.github_key,
                "failed to refresh stored GitHub pull request"
            );
        }
    }
}

impl<R: GithubRepo, U: GithubOauth, F: Auth, E: GithubPullRequestService> GithubLinkService
    for GithubLinkServiceImpl<R, U, F, E>
{
    #[tracing::instrument(skip(self), err)]
    fn construct_oauth_url(&self, redirect_uri: &str, state: &str) -> Result<String, GithubError> {
        self.oauth
            .construct_oauth_url(&self.config.client_id, redirect_uri, state)
            .map_err(Into::into)
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn get_user_link_status(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<GithubLinkStatus, GithubError> {
        let Some(link) = self.find_user_link(macro_user_id).await? else {
            return Ok(GithubLinkStatus::NotLinked);
        };

        match self.validated_link_access_token(&link).await {
            Ok(_) => Ok(GithubLinkStatus::Linked(link)),
            Err(GithubError::ReauthenticationRequired) => {
                Ok(GithubLinkStatus::ReauthenticationRequired)
            }
            Err(error) => Err(error),
        }
    }

    #[tracing::instrument(skip_all)]
    async fn get_user_access_token(
        &self,
        user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<GithubAccessToken, GithubError> {
        self.validated_access_token(user_id).await
    }

    // No `err`: a missing link and an expired token are expected answers.
    #[tracing::instrument(skip_all)]
    async fn get_user_link_token(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<GithubLinkToken, GithubError> {
        let Some(link) = self.find_user_link(macro_user_id).await? else {
            return Ok(GithubLinkToken::NotLinked);
        };

        match self.validated_link_access_token(&link).await {
            Ok(token) => Ok(GithubLinkToken::Linked {
                link_id: link.id,
                token,
            }),
            Err(GithubError::ReauthenticationRequired) => {
                Ok(GithubLinkToken::ReauthenticationRequired { link_id: link.id })
            }
            Err(error) => Err(error),
        }
    }

    #[tracing::instrument(skip(self, macro_user_id, pull_requests), err)]
    async fn enrich_pull_requests(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        pull_requests: Vec<GithubPullRequestRef>,
    ) -> Result<Vec<EnrichedGithubPullRequest>, GithubError> {
        if pull_requests.is_empty() {
            return Ok(Vec::new());
        }

        let access_token = self.validated_access_token(macro_user_id).await?;

        let mut enriched_pull_requests = Vec::with_capacity(pull_requests.len());

        for pull_request in pull_requests {
            let details = self
                .oauth
                .get_pull_request_details(
                    access_token.as_str(),
                    pull_request.owner.as_str(),
                    pull_request.repo.as_str(),
                    pull_request.number,
                )
                .await;

            let enriched_pull_request = match details {
                Ok(details) => {
                    let enriched_pull_request =
                        EnrichedGithubPullRequest::from_details(pull_request, details);
                    self.refresh_stored_pull_request(&enriched_pull_request)
                        .await;
                    enriched_pull_request
                }
                Err(e) => {
                    tracing::warn!(
                        error=?e,
                        repo_owner = pull_request.owner.as_str(),
                        repo=%pull_request.repo,
                        number=pull_request.number,
                        "failed to enrich GitHub pull request"
                    );

                    EnrichedGithubPullRequest::from_reference(pull_request)
                }
            };

            enriched_pull_requests.push(enriched_pull_request);
        }

        Ok(enriched_pull_requests)
    }

    #[tracing::instrument(name = "github.merge_options", skip_all, fields(number = request.number), err)]
    async fn get_pull_request_merge_options(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: GithubPullRequestNumber,
    ) -> Result<GithubPullRequestMergeOptions, GithubError> {
        let token = self.validated_access_token(macro_user_id).await?;
        Ok(self
            .oauth
            .get_pull_request_merge_options(
                token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
            )
            .await
            .map_err(Into::into)?
            .options)
    }

    #[tracing::instrument(name = "github.merge_when_ready", skip_all, fields(number = request.number, method = ?request.merge_method, operation = tracing::field::Empty, outcome = tracing::field::Empty), err)]
    async fn set_pull_request_auto_merge(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: SetGithubPullRequestAutoMergeRequest,
    ) -> Result<GithubPullRequestMergeOptions, GithubError> {
        let span = tracing::Span::current();
        let token = self.validated_access_token(macro_user_id).await?;
        let snapshot = self
            .oauth
            .get_pull_request_merge_options(
                token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
            )
            .await
            .map_err(Into::into)?;
        let options = &snapshot.options;
        let rejection = |message: &str| GithubError::PullRequestMergeRejected {
            rejection: GithubMergeRejection::Invalid,
            message: message.to_string(),
        };
        if snapshot.options.native_stack && !request.include_stack {
            return Err(rejection(
                "Confirm the native stack scope before changing automatic merging.",
            ));
        }
        // Cancel the active GitHub state, even if the branch's queue policy changed.
        let (operation, method) = if !request.enabled {
            if options.merge_queue.entry.is_some() {
                (GithubAutoMergeOperation::Dequeue, None)
            } else if options.auto_merge.is_some() || snapshot.options.native_stack {
                if !options.viewer_can_disable_auto_merge {
                    return Err(rejection(
                        "GitHub does not allow this viewer to disable automatic merge.",
                    ));
                }
                (GithubAutoMergeOperation::Disable, None)
            } else {
                span.record("outcome", "unchanged");
                return Ok(options.clone());
            }
        } else if options.merge_queue.required {
            let configured = options
                .merge_queue
                .merge_method
                .ok_or_else(|| rejection("Merge queue configuration is unavailable."))?;
            if request
                .merge_method
                .is_some_and(|method| method != configured)
            {
                return Err(rejection(
                    "The selected method differs from the merge queue configuration.",
                ));
            }
            if !snapshot.options.native_stack && options.merge_queue.entry.is_some() {
                span.record("outcome", "unchanged");
                return Ok(options.clone());
            }
            (GithubAutoMergeOperation::Enqueue, None)
        } else {
            let method = request
                .merge_method
                .or(options.default_merge_method)
                .ok_or_else(|| rejection("This repository does not allow any merge method."))?;
            if !options.allowed_merge_methods.contains(&method) || !options.auto_merge_allowed {
                return Err(rejection(
                    "This repository does not allow the selected automatic merge.",
                ));
            }
            if !snapshot.options.native_stack
                && options
                    .auto_merge
                    .as_ref()
                    .is_some_and(|active| active.merge_method == method)
            {
                span.record("outcome", "unchanged");
                return Ok(options.clone());
            }
            if !options.viewer_can_enable_auto_merge {
                return Err(rejection(
                    "GitHub does not allow this viewer to enable automatic merge.",
                ));
            }
            // Never disable the old request before a potentially rejected method switch.
            (GithubAutoMergeOperation::Enable, Some(method))
        };
        if snapshot.options.native_stack && matches!(operation, GithubAutoMergeOperation::Enqueue) {
            let expected_head_sha = snapshot
                .head_oid
                .clone()
                .ok_or_else(|| rejection("The pull request head is unavailable."))?;
            let result = self
                .oauth
                .submit_pull_request_merge(
                    token.as_str(),
                    &GithubPullRequestNumber {
                        owner: request.owner,
                        repo: request.repo,
                        number: request.number,
                    },
                    &GithubAsyncMergeSubmission {
                        action: GithubAsyncMergeAction::MergeQueue,
                        merge_method: None,
                        expected_head_sha,
                    },
                )
                .await
                .map_err(Into::into)?;
            if let GithubAsyncMergeResult::Failed { message } = &result {
                return Err(rejection(message));
            }
            let mut options = snapshot.options;
            options.merge_request = Some(result);
            span.record("outcome", "submitted");
            return Ok(options);
        }
        span.record("operation", format!("{operation:?}"));
        self.oauth
            .set_pull_request_auto_merge(
                token.as_str(),
                &snapshot.pull_request_id,
                snapshot.head_oid,
                operation,
                method,
                request.include_stack,
            )
            .await
            .map_err(Into::into)?;
        let confirmed = self
            .oauth
            .get_pull_request_merge_options(
                token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
            )
            .await
            .map_err(Into::into)?
            .options;
        span.record("outcome", "confirmed");
        Ok(confirmed)
    }

    #[tracing::instrument(name = "github.merge", skip_all, fields(number = request.number, method = ?request.merge_method, outcome = tracing::field::Empty), err)]
    async fn merge_pull_request(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: MergeGithubPullRequestRequest,
    ) -> Result<MergeGithubPullRequestResponse, GithubError> {
        let access_token = self.validated_access_token(macro_user_id).await?;
        let (merge_method, snapshot) = self.resolve_merge_method(&access_token, &request).await?;
        tracing::Span::current().record("method", merge_method.as_str());
        if snapshot.options.native_stack {
            if !request.include_stack {
                return Err(GithubError::PullRequestMergeRejected {
                    rejection: GithubMergeRejection::Invalid,
                    message:
                        "Confirm this PR and its eligible downstack pull requests before merging."
                            .into(),
                });
            }
            let expected_head_sha =
                snapshot
                    .head_oid
                    .ok_or_else(|| GithubError::PullRequestMergeRejected {
                        rejection: GithubMergeRejection::Invalid,
                        message: "The pull request head is unavailable.".into(),
                    })?;
            let target = GithubPullRequestNumber {
                owner: request.owner,
                repo: request.repo,
                number: request.number,
            };
            let outcome = self
                .oauth
                .submit_pull_request_merge(
                    access_token.as_str(),
                    &target,
                    &GithubAsyncMergeSubmission {
                        action: GithubAsyncMergeAction::DirectMerge,
                        merge_method: Some(merge_method),
                        expected_head_sha,
                    },
                )
                .await
                .map_err(Into::into)?;
            let pull_request = if matches!(outcome, GithubAsyncMergeResult::Merged { .. }) {
                self.refresh_changed_pull_request(&access_token, target.to_reference())
                    .await
            } else {
                None
            };
            return Ok(MergeGithubPullRequestResponse {
                outcome,
                pull_request,
            });
        }

        let outcome = self
            .oauth
            .merge_pull_request(
                access_token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
                merge_method,
            )
            .await
            .map_err(Into::into)?;

        let merge = match outcome {
            GithubMergeOutcome::Merged(merge) => merge,
            GithubMergeOutcome::Rejected { rejection, message } => {
                return Err(GithubError::PullRequestMergeRejected { rejection, message });
            }
        };

        let pull_request = self
            .refresh_changed_pull_request(&access_token, request.to_reference())
            .await;

        tracing::Span::current().record("outcome", "merged");
        Ok(MergeGithubPullRequestResponse {
            outcome: GithubAsyncMergeResult::Merged {
                sha: merge.sha,
                message: merge.message,
            },
            pull_request,
        })
    }

    #[tracing::instrument(name = "github.merge_status", skip_all, fields(number = request.number), err)]
    async fn read_pull_request_merge_status(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: ReadGithubPullRequestMergeStatus,
    ) -> Result<MergeGithubPullRequestResponse, GithubError> {
        let token = self.validated_access_token(macro_user_id).await?;
        let outcome = self
            .oauth
            .read_pull_request_merge_status(token.as_str(), &request)
            .await
            .map_err(Into::into)?;
        let pull_request = if matches!(outcome, GithubAsyncMergeResult::Merged { .. }) {
            self.refresh_changed_pull_request(
                &token,
                GithubPullRequestNumber {
                    owner: request.owner,
                    repo: request.repo,
                    number: request.number,
                }
                .to_reference(),
            )
            .await
        } else {
            None
        };
        Ok(MergeGithubPullRequestResponse {
            outcome,
            pull_request,
        })
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn set_pull_request_draft(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: SetGithubPullRequestDraftRequest,
    ) -> Result<SetGithubPullRequestDraftResponse, GithubError> {
        let access_token = self.validated_access_token(macro_user_id).await?;

        let outcome = self
            .oauth
            .set_pull_request_draft(
                access_token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
                request.draft,
            )
            .await
            .map_err(Into::into)?;

        let draft = match outcome {
            GithubDraftOutcome::Changed { draft } => draft,
            GithubDraftOutcome::Rejected { rejection, message } => {
                return Err(GithubError::PullRequestUpdateRejected { rejection, message });
            }
        };

        let pull_request = self
            .refresh_changed_pull_request(&access_token, request.to_reference())
            .await;

        Ok(SetGithubPullRequestDraftResponse {
            draft,
            pull_request,
        })
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn set_pull_request_state(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        request: SetGithubPullRequestStateRequest,
    ) -> Result<SetGithubPullRequestStateResponse, GithubError> {
        let access_token = self.validated_access_token(macro_user_id).await?;

        let outcome = self
            .oauth
            .set_pull_request_state(
                access_token.as_str(),
                &request.owner,
                &request.repo,
                request.number,
                request.state,
            )
            .await
            .map_err(Into::into)?;

        let state = match outcome {
            GithubStateOutcome::Changed { state } => state,
            GithubStateOutcome::Rejected { rejection, message } => {
                return Err(GithubError::PullRequestUpdateRejected { rejection, message });
            }
        };

        let pull_request = self
            .refresh_changed_pull_request(&access_token, request.to_reference())
            .await;

        Ok(SetGithubPullRequestStateResponse {
            state,
            pull_request,
        })
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn get_pull_request_mergeability(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        pull_requests: Vec<GithubPullRequestNumber>,
    ) -> Result<Vec<GithubPullRequestMergeabilityEntry>, GithubError> {
        if pull_requests.len() > GithubPullRequestMergeabilityRequest::MAX {
            return Err(GithubError::TooManyPullRequests);
        }
        if pull_requests.is_empty() {
            return Ok(Vec::new());
        }

        let access_token = self.validated_access_token(macro_user_id).await?;

        self.oauth
            .get_pull_request_mergeability(access_token.as_str(), &pull_requests)
            .await
            .map_err(Into::into)
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn delete_user_link(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
    ) -> Result<(), GithubError> {
        self.delete_link(macro_user_id, None).await
    }

    #[tracing::instrument(skip(self, macro_user_id), err)]
    async fn delete_user_link_by_id(
        &self,
        macro_user_id: &MacroUserId<Lowercase<'static>>,
        link_id: &uuid::Uuid,
    ) -> Result<(), GithubError> {
        self.delete_link(macro_user_id, Some(link_id)).await
    }

    #[tracing::instrument(skip(self, user_id, code, redirect_uri), err)]
    async fn link_user(
        &self,
        user_id: &MacroUserId<Lowercase<'static>>,
        fusionauth_user_id: &uuid::Uuid,
        in_progess_link_id: &uuid::Uuid,
        redirect_uri: &str,
        code: &str,
    ) -> Result<GithubLink, GithubError> {
        let tokens = self
            .oauth
            .exchange_oauth_code_for_tokens(
                &self.config.client_id,
                &self.config.client_secret,
                redirect_uri,
                code,
            )
            .await
            .map_err(Into::into)?;

        let user_info = self
            .oauth
            .get_user_info(&tokens.access_token)
            .await
            .map_err(Into::into)?;

        tracing::trace!(github_user_id = user_info.id, "got github user identity");

        let gh_id = user_info.id.to_string();

        let mut user_guard = self
            .repo
            .lock_user_link(user_id.as_ref())
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;
        // 1. Does THIS user already have a link, and to which account?
        let this_user_link = self.find_user_link(user_id).await?;

        if let Some(existing) = &this_user_link
            && existing.github_user_id != gh_id
        {
            return Err(GithubError::AccountMismatch);
        }

        self.repo
            .lock_github_account(&mut user_guard, &gh_id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;
        // 2. Does anyone already OWN this github account? (owner row = earliest row)
        let account_owner = self
            .repo
            .get_github_link_by_github_user_id(&gh_id)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;

        let row_fusionauth_user_id = match &account_owner {
            Some(owner) => {
                let result = self
                    .auth
                    .link_user(
                        &owner.fusionauth_user_id,
                        &self.config.idp_id,
                        &gh_id,
                        &user_info.login,
                        &tokens.access_token,
                    )
                    .await
                    .map_err(Into::into)?;
                if result == GithubGrantLinkOutcome::IdentityMissing {
                    // OAuth verified this GitHub account; migrate every sharer
                    // only after storing the grant on the current identity.
                    let result = self
                        .auth
                        .link_user(
                            fusionauth_user_id,
                            &self.config.idp_id,
                            &gh_id,
                            &user_info.login,
                            &tokens.access_token,
                        )
                        .await
                        .map_err(Into::into)?;
                    if result == GithubGrantLinkOutcome::IdentityMissing {
                        return Err(GithubError::ReauthenticationRequired);
                    }
                    self.repo
                        .reassign_github_grant(
                            &gh_id,
                            &owner.fusionauth_user_id,
                            fusionauth_user_id,
                        )
                        .await
                        .map_err(|e| GithubError::Internal(e.into()))?;
                }
                // Re-read after compare-and-swap so a concurrent repair cannot leave
                // a new sharer pointing at the grant we originally observed.
                self.repo
                    .get_github_link_by_github_user_id(&gh_id)
                    .await
                    .map_err(|e| GithubError::Internal(e.into()))?
                    .ok_or(GithubError::NoLinkFound)?
                    .fusionauth_user_id
            }
            None => {
                // OWNER (first linker): create the FusionAuth IdP link/token as before.
                let result = self
                    .auth
                    .link_user(
                        fusionauth_user_id,
                        &self.config.idp_id,
                        &gh_id,
                        &user_info.login,
                        &tokens.access_token,
                    )
                    .await
                    .map_err(Into::into)?;

                if result == GithubGrantLinkOutcome::IdentityMissing {
                    return Err(GithubError::ReauthenticationRequired);
                }
                tracing::trace!("linked auth user");

                *fusionauth_user_id
            }
        };

        if let Some(existing) = this_user_link
            && existing.github_user_id == gh_id
        {
            let link = self
                .find_user_link(user_id)
                .await?
                .ok_or(GithubError::NoLinkFound)?;
            let _ = self
                .repo
                .delete_in_progress_user_link(in_progess_link_id)
                .await
                .inspect_err(|e| tracing::error!(error=?e, "unable to delete in progress link id"));
            return Ok(link);
        }

        // create github link
        let link = GithubLink {
            id: macro_uuid::generate_uuid_v7(),
            macro_id: MacroUserIdStr(user_id.clone()),
            fusionauth_user_id: row_fusionauth_user_id,
            github_username: user_info.login.clone(),
            github_user_id: gh_id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        tracing::debug!(
            fusionauth_user_id=%fusionauth_user_id,
            github_user_id=%user_info.id,
            "creating github_links record"
        );

        self.repo
            .insert_github_link(&link)
            .await
            .map_err(|e| GithubError::Internal(e.into()))?;

        tracing::trace!("successfully linked github account");

        // SAFETY: this is ok to fail as we have an auto cleanup job for this table
        let _ = self
            .repo
            .delete_in_progress_user_link(in_progess_link_id)
            .await
            .inspect_err(|e| tracing::error!(error=?e, "unable to delete in progress link id"));

        Ok(link)
    }
}
