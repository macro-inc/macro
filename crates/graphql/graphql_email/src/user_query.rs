use std::sync::Arc;

use async_graphql::{ErrorExtensions, Object};
use email_core::models::{DEFAULT_EMAIL_RECIPIENT_SCORE_LIMIT, MAX_EMAIL_RECIPIENT_SCORE_LIMIT};
use email_core::ports::EmailUserService;
use macro_user_id::user_id::MacroUserIdStr;

use crate::user_objects::{GraphqlEmailLabel, GraphqlEmailLink, GraphqlEmailRecipientScore};

#[cfg(test)]
mod test;

/// Flattenable GraphQL fields for authenticated user email catalogs.
pub struct GraphqlEmailQuery<S> {
    /// Email domain service supplied by the composition root.
    service: Arc<S>,
    /// Authenticated user whose catalogs may be loaded.
    user_id: MacroUserIdStr<'static>,
}

impl<S> Clone for GraphqlEmailQuery<S> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            user_id: self.user_id.clone(),
        }
    }
}

impl<S> GraphqlEmailQuery<S> {
    /// Create user-scoped email query fields from the authenticated identity and
    /// the application's email domain service.
    pub fn new(service: Arc<S>, user_id: MacroUserIdStr<'static>) -> Self {
        Self { service, user_id }
    }
}

/// Authenticated user email catalog fields.
#[Object]
impl<S> GraphqlEmailQuery<S>
where
    S: EmailUserService,
{
    /// Labels across every owned or delegated inbox accessible to the authenticated user.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn email_labels(&self) -> async_graphql::Result<Vec<GraphqlEmailLabel>> {
        self.service
            .get_user_email_labels(self.user_id.clone())
            .await
            .map(|labels| labels.into_iter().map(Into::into).collect())
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %self.user_id,
                    "failed to load authenticated user's email labels"
                );
                async_graphql::Error::new("email labels are unavailable")
            })
    }

    /// Enriched owned or delegated email links accessible to the authenticated user.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn email_links(&self) -> async_graphql::Result<Vec<GraphqlEmailLink<S>>> {
        self.service
            .get_user_email_links(self.user_id.clone())
            .await
            .map(|links| {
                links
                    .into_iter()
                    .map(|link| {
                        GraphqlEmailLink::new(link, Arc::clone(&self.service), self.user_id.clone())
                    })
                    .collect()
            })
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %self.user_id,
                    "failed to load authenticated user's email links"
                );
                async_graphql::Error::new("email links are unavailable")
            })
    }

    /// Sent-mail correspondence scores across every owned or delegated inbox
    /// accessible to the authenticated user, ordered by descending frecency.
    #[tracing::instrument(skip_all, fields(limit = tracing::field::Empty, result_count = tracing::field::Empty), err(Debug))]
    async fn email_recipient_scores(
        &self,
        #[graphql(desc = "Maximum number of recipients to return (1..=500; defaults to 500).")]
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlEmailRecipientScore>> {
        let limit = match limit {
            None => DEFAULT_EMAIL_RECIPIENT_SCORE_LIMIT,
            Some(value) if value >= 1 && (value as usize) <= MAX_EMAIL_RECIPIENT_SCORE_LIMIT => {
                value as usize
            }
            Some(_) => {
                return Err(async_graphql::Error::new("limit must be between 1 and 500")
                    .extend_with(|_, extensions| extensions.set("code", "BAD_USER_INPUT")));
            }
        };
        let span = tracing::Span::current();
        span.record("limit", limit as i64);
        self.service
            .get_user_email_recipient_scores(self.user_id.clone(), limit)
            .await
            .map(|scores| {
                span.record("result_count", scores.len() as i64);
                scores.into_iter().map(Into::into).collect()
            })
            .map_err(|error| {
                tracing::error!(
                    error = ?error,
                    "failed to load authenticated user's email recipient scores"
                );
                async_graphql::Error::new("email recipient scores are unavailable")
            })
    }
}
