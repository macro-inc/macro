use uuid::Uuid;

use super::super::models::{
    EmailApiError, MessageIdPage, PreparedSendMessage, SendRequest, SentIds, TokenFreshness,
    validate_message_id,
};
use super::super::ports::{
    MailboxSendClient, MailboxSendRecoveryClient, ProviderRequestGate, ProviderTokenSource,
};
use super::{ApiOperationKind, EmailApiClientServiceImpl, log_operation_error};

impl<R, T, L> EmailApiClientServiceImpl<R, T, L>
where
    R: MailboxSendClient,
    T: ProviderTokenSource,
    L: ProviderRequestGate,
{
    /// Sends a message through the linked mailbox.
    #[tracing::instrument(skip(self, request), fields(gate_in_flight = tracing::field::Empty, gate_cap = tracing::field::Empty))]
    pub async fn send_message(
        &self,
        link_id: Uuid,
        request: &SendRequest,
        provider_thread_id: Option<&str>,
    ) -> Result<SentIds, EmailApiError> {
        self.call_with_token(link_id, ApiOperationKind::SendMessage, |token| async move {
            self.repository
                .send_message(&token, request, provider_thread_id)
                .await
                .inspect_err(log_operation_error)
        })
        .await
    }
}

impl<R, T, L> EmailApiClientServiceImpl<R, T, L>
where
    R: MailboxSendRecoveryClient,
    T: ProviderTokenSource,
    L: ProviderRequestGate,
{
    /// Completes admission, token and MIME preparation without dispatching a
    /// send. Persist delivery-started state only after this method succeeds.
    #[tracing::instrument(skip(self, request), fields(gate_in_flight = tracing::field::Empty, gate_cap = tracing::field::Empty))]
    pub async fn prepare_send(
        &self,
        link_id: Uuid,
        request: &SendRequest,
        provider_thread_id: Option<&str>,
    ) -> Result<PreparedSendMessage, EmailApiError> {
        let mime = request
            .build_recoverable_mime()
            .inspect_err(log_operation_error)?;
        let permit = self.admit(link_id, ApiOperationKind::SendMessage).await?;
        let access_token = match self
            .get_access_token(link_id, TokenFreshness::Cached)
            .await
            .inspect_err(log_operation_error)
        {
            Ok(access_token) => access_token,
            Err(error) => {
                self.gate.finish(permit, None).await;
                return Err(error);
            }
        };
        Ok(PreparedSendMessage {
            permit,
            access_token,
            mime,
            provider_thread_id: provider_thread_id.map(str::to_owned),
        })
    }

    /// Dispatches the prepared request once. Any ambiguous result must be
    /// reconciled before a caller considers a later delivery attempt.
    #[tracing::instrument(skip_all)]
    pub async fn send_prepared(
        &self,
        prepared: PreparedSendMessage,
    ) -> Result<SentIds, EmailApiError> {
        let result = self
            .repository
            .send_prepared(
                &prepared.access_token,
                &prepared.mime,
                prepared.provider_thread_id.as_deref(),
            )
            .await;
        self.gate
            .finish(prepared.permit, result.as_ref().err())
            .await;
        result.inspect_err(log_operation_error)
    }

    /// Checks sent mail for a stable delivery identifier without sending again.
    /// Gmail replaces the Message-ID of a message it sends, so when `sent_after`
    /// (Unix seconds) is known, mail sent around then is also matched by its
    /// delivery header.
    #[tracing::instrument(skip(self, message_id), fields(retry_count = tracing::field::Empty, gate_in_flight = tracing::field::Empty, gate_cap = tracing::field::Empty))]
    pub async fn find_sent_message(
        &self,
        link_id: Uuid,
        message_id: &str,
        sent_after: Option<i64>,
    ) -> Result<Option<SentIds>, EmailApiError> {
        validate_message_id(message_id).inspect_err(log_operation_error)?;
        let found = self
            .read_with_token(
                link_id,
                ApiOperationKind::ListMessages,
                |token| async move { self.repository.find_sent_message(&token, message_id).await },
            )
            .await?;
        match (found, sent_after) {
            (None, Some(sent_after)) => {
                self.find_sent_by_delivery_header(link_id, message_id, sent_after)
                    .await
            }
            (found, _) => Ok(found),
        }
    }

    /// Scans mail sent around `sent_after` for the delivery header. Each request
    /// is its own admitted provider call, and a refusal ends the scan.
    async fn find_sent_by_delivery_header(
        &self,
        link_id: Uuid,
        message_id: &str,
        sent_after: i64,
    ) -> Result<Option<SentIds>, EmailApiError> {
        let mut found = None;
        let mut page_token: Option<String> = None;
        loop {
            let page = self
                .list_sent_messages(link_id, sent_after, page_token.as_deref())
                .await?;
            for provider_message_id in &page.ids {
                // Results are newest first, so the last match is the original send;
                // a later copy (e.g. a resend that kept the header) is not it.
                if let Some(sent) = self
                    .match_sent_message(link_id, provider_message_id, message_id)
                    .await?
                {
                    found = Some(sent);
                }
            }
            match page.next_page_token {
                Some(token) => page_token = Some(token),
                None => return Ok(found),
            }
        }
    }

    /// One page of [`Self::find_sent_by_delivery_header`].
    #[tracing::instrument(skip(self, page_token), fields(retry_count = tracing::field::Empty, gate_in_flight = tracing::field::Empty, gate_cap = tracing::field::Empty))]
    async fn list_sent_messages(
        &self,
        link_id: Uuid,
        sent_after: i64,
        page_token: Option<&str>,
    ) -> Result<MessageIdPage, EmailApiError> {
        self.read_with_token(
            link_id,
            ApiOperationKind::ListMessages,
            |token| async move {
                self.repository
                    .list_sent_messages(&token, sent_after, page_token)
                    .await
            },
        )
        .await
    }

    /// One candidate of [`Self::find_sent_by_delivery_header`].
    #[tracing::instrument(skip(self, message_id), fields(retry_count = tracing::field::Empty, gate_in_flight = tracing::field::Empty, gate_cap = tracing::field::Empty))]
    async fn match_sent_message(
        &self,
        link_id: Uuid,
        provider_message_id: &str,
        message_id: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        self.read_with_token(link_id, ApiOperationKind::GetMessage, |token| async move {
            self.repository
                .match_sent_message(&token, provider_message_id, message_id)
                .await
        })
        .await
    }
}

#[cfg(test)]
mod test;
