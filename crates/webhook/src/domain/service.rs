//! Webhook service implementation.

#[cfg(test)]
mod test;

use super::{
    blocked_address::is_blocked_host,
    events::{
        WebhookCreatedMetadata, WebhookDeletedMetadata, WebhookMacroEvent, WebhookUpdatedMetadata,
        WebhookValidatedMetadata,
    },
    models::{
        CreateWebhookOutcome, CreateWebhookRequest, ListWebhooksResponse, PatchWebhookRequest,
        ValidateWebhookResponse, Webhook, WebhookEndpointSchemePolicy, WebhookFilters, WebhookId,
        WebhookScope, WebhookValidationResult,
    },
    ports::{WebhookError, WebhookRepo, WebhookService, WebhookValidationClient},
};
use chrono::Utc;
use event_stream::domain::ports::PreviewFlag;
use macro_event_broker::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use url::Url;

const MAX_NAME_LEN: usize = 128;
const MAX_NAMESPACE_LEN: usize = 128;
const VALIDATION_EVENT_NAME: &str = "webhook.validation.test";

/// A [`PreviewFlag`] no user has.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPreview;

impl PreviewFlag for NoPreview {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'static>) -> bool {
        false
    }
}

/// Webhook service implementation.
#[derive(Debug)]
pub struct WebhookServiceImpl<R, V, B, P = NoPreview> {
    repo: R,
    validation_client: V,
    endpoint_scheme_policy: WebhookEndpointSchemePolicy,
    event_broker: B,
    /// The creator's `public-event-stream` flag: only flagged creators get
    /// their wildcard syntax checked.
    preview: Arc<P>,
}

impl<R: Clone, V: Clone, B: Clone, P> Clone for WebhookServiceImpl<R, V, B, P> {
    fn clone(&self) -> Self {
        Self {
            repo: self.repo.clone(),
            validation_client: self.validation_client.clone(),
            endpoint_scheme_policy: self.endpoint_scheme_policy,
            event_broker: self.event_broker.clone(),
            preview: self.preview.clone(),
        }
    }
}

impl<R, V, B> WebhookServiceImpl<R, V, B> {
    /// Create a webhook service that requires public HTTPS endpoints.
    pub fn new(repo: R, validation_client: V, event_broker: B) -> Self {
        Self::new_with_endpoint_scheme_policy(
            repo,
            validation_client,
            WebhookEndpointSchemePolicy::HttpsOnly,
            event_broker,
        )
    }

    /// Create a webhook service with an explicit endpoint policy.
    pub fn new_with_endpoint_scheme_policy(
        repo: R,
        validation_client: V,
        endpoint_scheme_policy: WebhookEndpointSchemePolicy,
        event_broker: B,
    ) -> Self {
        Self {
            repo,
            validation_client,
            endpoint_scheme_policy,
            event_broker,
            preview: Arc::new(NoPreview),
        }
    }
}

impl<R, V, B, P> WebhookServiceImpl<R, V, B, P> {
    /// Evaluate the `public-event-stream` flag for webhook creators with
    /// `preview`.
    pub fn with_preview_flag<P2>(self, preview: Arc<P2>) -> WebhookServiceImpl<R, V, B, P2> {
        WebhookServiceImpl {
            repo: self.repo,
            validation_client: self.validation_client,
            endpoint_scheme_policy: self.endpoint_scheme_policy,
            event_broker: self.event_broker,
            preview,
        }
    }
}

fn validate_name(name: &str) -> Result<(), WebhookError> {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_NAME_LEN {
        return Err(WebhookError::BadRequest(format!(
            "name must be non-empty and at most {MAX_NAME_LEN} characters"
        )));
    }
    Ok(())
}

fn validate_namespace(namespace: &str) -> Result<(), WebhookError> {
    let namespace = namespace.trim();
    if namespace.is_empty() || namespace.len() > MAX_NAMESPACE_LEN {
        return Err(WebhookError::BadRequest(format!(
            "namespace must be non-empty and at most {MAX_NAMESPACE_LEN} characters"
        )));
    }
    Ok(())
}

fn validate_endpoint_url(
    endpoint_url: &str,
    endpoint_scheme_policy: WebhookEndpointSchemePolicy,
) -> Result<(), WebhookError> {
    let url = Url::parse(endpoint_url)
        .map_err(|_| WebhookError::BadRequest("endpoint_url must be a valid URL".to_string()))?;

    if !endpoint_scheme_policy.allows(url.scheme()) {
        return Err(WebhookError::BadRequest(
            "endpoint_url must use https".to_string(),
        ));
    }

    let Some(host) = url.host_str() else {
        return Err(WebhookError::BadRequest(
            "endpoint_url must include a host".to_string(),
        ));
    };

    if !endpoint_scheme_policy.allows_local_addresses() && is_blocked_host(host) {
        return Err(WebhookError::BadRequest(
            "endpoint_url host is not allowed".to_string(),
        ));
    }

    Ok(())
}

/// Validate a filter set for persistence. Wildcard syntax is checked only
/// for a flagged creator; anyone else may persist any non-empty string, a
/// literal name, as before wildcards existed.
pub(crate) fn validate_filters(
    filters: &WebhookFilters,
    creator_flagged: bool,
) -> Result<(), WebhookError> {
    event_stream::domain::filters::validate_filters(
        filters,
        event_stream::domain::filters::MAX_WEBHOOK_FILTERS,
        creator_flagged,
    )
    .map_err(|error| WebhookError::BadRequest(error.0))
}

fn validate_create_request(
    request: &CreateWebhookRequest,
    endpoint_scheme_policy: WebhookEndpointSchemePolicy,
    creator_flagged: bool,
) -> Result<(), WebhookError> {
    validate_name(&request.name)?;
    validate_namespace(&request.namespace)?;
    validate_endpoint_url(&request.endpoint_url, endpoint_scheme_policy)?;
    validate_filters(&request.filters, creator_flagged)
}

fn validate_patch_request(
    request: &PatchWebhookRequest,
    endpoint_scheme_policy: WebhookEndpointSchemePolicy,
    creator_flagged: bool,
) -> Result<(), WebhookError> {
    if let Some(name) = &request.name {
        validate_name(name)?;
    }
    if let Some(endpoint_url) = &request.endpoint_url {
        validate_endpoint_url(endpoint_url, endpoint_scheme_policy)?;
    }
    if let Some(filters) = &request.filters {
        validate_filters(filters, creator_flagged)?;
    }
    Ok(())
}

fn webhook_is_missing(webhook: &Webhook) -> bool {
    webhook.deleted_at.is_some()
}

fn generate_signing_secret(caller: &MacroUserIdStr<'_>) -> String {
    format!(
        "whsec_{}_{}",
        caller.as_ref(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    )
}

fn validation_response(
    webhook_id: WebhookId,
    result: WebhookValidationResult,
) -> ValidateWebhookResponse {
    ValidateWebhookResponse {
        webhook_id,
        is_valid: result.is_valid,
        response_status: result.response_status,
        message: result.message,
    }
}

impl<R, V, B, P> WebhookServiceImpl<R, V, B, P>
where
    R: WebhookRepo,
    V: WebhookValidationClient,
    B: MacroEventBroker,
{
    fn publish_webhook_event(&self, event: &WebhookMacroEvent) {
        drop(self.event_broker.send_event(event).inspect_err(|error| {
            tracing::error!(error=?error, "failed to schedule webhook lifecycle event");
        }));
    }

    async fn workspace_id_for_scope(
        &self,
        caller: MacroUserIdStr<'static>,
        scope: WebhookScope,
    ) -> Result<String, WebhookError> {
        match scope {
            WebhookScope::User => Ok(caller.as_ref().to_string()),
            WebhookScope::Team => self
                .repo
                .get_user_team_workspace_id(caller)
                .await
                .map_err(|err| WebhookError::Repo(err.into()))?
                .ok_or_else(|| {
                    WebhookError::BadRequest(
                        "team scope requires the user to belong to a team".to_string(),
                    )
                }),
        }
    }

    async fn caller_owns_workspace(
        &self,
        caller: MacroUserIdStr<'static>,
        workspace_id: &str,
    ) -> Result<bool, WebhookError> {
        if workspace_id == caller.as_ref() {
            return Ok(true);
        }

        let team_workspace_id = self
            .repo
            .get_user_team_workspace_id(caller)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?;

        Ok(team_workspace_id.as_deref() == Some(workspace_id))
    }

    /// The workspaces the caller owns: their personal workspace, plus their team's if any.
    async fn caller_workspace_ids(
        &self,
        caller: MacroUserIdStr<'static>,
    ) -> Result<Vec<String>, WebhookError> {
        let mut workspace_ids = vec![caller.as_ref().to_string()];
        if let Some(team_workspace_id) = self
            .repo
            .get_user_team_workspace_id(caller)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
        {
            workspace_ids.push(team_workspace_id);
        }
        Ok(workspace_ids)
    }

    async fn load_authorized_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        webhook_id: WebhookId,
    ) -> Result<Webhook, WebhookError> {
        let webhook = self
            .repo
            .get_webhook(webhook_id)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
            .filter(|webhook| !webhook_is_missing(webhook))
            .ok_or_else(|| WebhookError::NotFound("webhook not found".to_string()))?;

        if !self
            .caller_owns_workspace(caller, &webhook.workspace_id)
            .await?
        {
            return Err(WebhookError::Unauthorized);
        }

        Ok(webhook)
    }
}

impl<R, V, B, P> WebhookService for WebhookServiceImpl<R, V, B, P>
where
    R: WebhookRepo,
    V: WebhookValidationClient,
    B: MacroEventBroker + Clone,
    P: PreviewFlag,
{
    async fn create_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        request: CreateWebhookRequest,
    ) -> Result<Webhook, WebhookError> {
        let creator_flagged = self.preview.enabled_for(&caller).await;
        validate_create_request(&request, self.endpoint_scheme_policy, creator_flagged)?;

        let workspace_id = self
            .workspace_id_for_scope(caller.clone(), request.scope)
            .await?;
        let created_by_user_id = caller.clone();
        let mut header_names = request.headers.as_ref().map_or_else(Vec::new, |headers| {
            headers.keys().cloned().collect::<Vec<_>>()
        });
        header_names.sort();

        let signing_secret = generate_signing_secret(&caller);
        let headers = serde_json::to_value(request.headers.clone().unwrap_or_default())
            .map_err(|err| WebhookError::Repo(err.into()))?;
        let mut webhook = match self
            .repo
            .create_webhook(caller, workspace_id, request, signing_secret, headers)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
        {
            CreateWebhookOutcome::Created(webhook) => *webhook,
            CreateWebhookOutcome::NamespaceConflict => {
                return Err(WebhookError::Conflict(
                    "namespace is already used by another webhook in this workspace".to_string(),
                ));
            }
        };
        webhook.is_valid = false;

        self.publish_webhook_event(&WebhookMacroEvent::created(
            webhook.id.clone(),
            WebhookCreatedMetadata {
                webhook_id: webhook.id.clone(),
                workspace_id: webhook.workspace_id.clone(),
                namespace: webhook.namespace.clone(),
                created_by_user_id,
                name: webhook.name.clone(),
                endpoint_url: webhook.endpoint_url.clone(),
                status: webhook.status,
                is_valid: webhook.is_valid,
                filters: webhook.filters.clone(),
                header_names,
                created_at: webhook.created_at,
            },
        ));

        Ok(webhook)
    }

    async fn get_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        webhook_id: WebhookId,
    ) -> Result<Webhook, WebhookError> {
        self.load_authorized_webhook(caller, webhook_id).await
    }

    /// All webhooks they can access.
    async fn list_webhooks(
        &self,
        caller: MacroUserIdStr<'static>,
    ) -> Result<ListWebhooksResponse, WebhookError> {
        let workspace_ids = self.caller_workspace_ids(caller).await?;
        let webhooks = self
            .repo
            .list_webhooks_for_workspaces(workspace_ids)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?;
        Ok(ListWebhooksResponse { webhooks })
    }

    async fn patch_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        webhook_id: WebhookId,
        request: PatchWebhookRequest,
    ) -> Result<Webhook, WebhookError> {
        let webhook = self
            .load_authorized_webhook(caller.clone(), webhook_id.clone())
            .await?;
        let creator_flagged = match request.filters {
            Some(_) => match MacroUserIdStr::try_from(webhook.created_by_user_id.clone()) {
                Ok(creator) => self.preview.enabled_for(&creator).await,
                Err(_) => false,
            },
            None => false,
        };
        validate_patch_request(&request, self.endpoint_scheme_policy, creator_flagged)?;

        let requested_name = request.name.clone();
        let requested_endpoint_url = request.endpoint_url.clone();
        let requested_filters = request.filters.clone();
        let headers_updated = request.headers.is_some();
        let requested_status = request.status;
        let previous_status = requested_status.map(|_| webhook.status);
        let reset_validity = requested_endpoint_url.is_some() || headers_updated;

        let patched = self
            .repo
            .patch_webhook(webhook.id, request)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
            .ok_or_else(|| WebhookError::NotFound("webhook not found".to_string()))?;

        let final_webhook = if reset_validity {
            self.repo
                .set_webhook_validity(patched.id, false)
                .await
                .map_err(|err| WebhookError::Repo(err.into()))?
                .ok_or_else(|| WebhookError::NotFound("webhook not found".to_string()))?
        } else {
            patched
        };

        self.publish_webhook_event(&WebhookMacroEvent::updated(
            final_webhook.id.clone(),
            WebhookUpdatedMetadata {
                webhook_id: final_webhook.id.clone(),
                workspace_id: final_webhook.workspace_id.clone(),
                actor_user_id: caller,
                name: requested_name,
                endpoint_url: requested_endpoint_url,
                filters: requested_filters,
                headers_updated,
                status: requested_status,
                previous_status,
                is_valid: final_webhook.is_valid,
                updated_at: final_webhook.updated_at,
            },
        ));

        Ok(final_webhook)
    }

    async fn validate_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        webhook_id: WebhookId,
    ) -> Result<ValidateWebhookResponse, WebhookError> {
        let webhook = self
            .load_authorized_webhook(caller.clone(), webhook_id.clone())
            .await?;
        let workspace_id = webhook.workspace_id.clone();
        let result = self
            .validation_client
            .validate_webhook(webhook)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?;

        self.repo
            .set_webhook_validity(webhook_id.clone(), result.is_valid)
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
            .ok_or_else(|| WebhookError::NotFound("webhook not found".to_string()))?;

        self.publish_webhook_event(&WebhookMacroEvent::validated(
            webhook_id.clone(),
            WebhookValidatedMetadata {
                webhook_id: webhook_id.clone(),
                workspace_id,
                actor_user_id: caller,
                is_valid: result.is_valid,
                response_status: result.response_status,
                message: result.message.clone(),
            },
        ));

        Ok(validation_response(webhook_id, result))
    }

    async fn delete_webhook(
        &self,
        caller: MacroUserIdStr<'static>,
        webhook_id: WebhookId,
    ) -> Result<(), WebhookError> {
        let webhook = self
            .load_authorized_webhook(caller.clone(), webhook_id)
            .await?;

        self.repo
            .delete_webhook(webhook.id.clone())
            .await
            .map_err(|err| WebhookError::Repo(err.into()))?
            .ok_or_else(|| WebhookError::NotFound("webhook not found".to_string()))?;

        self.publish_webhook_event(&WebhookMacroEvent::deleted(
            webhook.id.clone(),
            WebhookDeletedMetadata {
                webhook_id: webhook.id,
                workspace_id: webhook.workspace_id,
                actor_user_id: caller,
            },
        ));

        Ok(())
    }
}

/// Test event name used by validation adapters.
pub const fn validation_event_name() -> &'static str {
    VALIDATION_EVENT_NAME
}
