use std::sync::{Arc, Mutex};

use models_email::email::service::address::ContactInfo;
use models_email::email::service::message::MessageToSend;
use uuid::Uuid;

use super::super::super::models::{
    AccessToken, EmailApiError, MessageIdPage, RateLimitRefusal, RequestPermit, SendRequest,
    SentIds, TokenError, TokenFreshness,
};
use super::super::super::ports::{MailboxSendClient, MailboxSendRecoveryClient};
use super::super::test_support::{Call, FakeGate, FakeTokenSource, call_log};
use super::{ApiOperationKind, EmailApiClientServiceImpl, ProviderRequestGate};

#[derive(Clone)]
struct SendClient {
    calls: super::super::test_support::CallLog,
}

impl MailboxSendClient for SendClient {
    async fn send_message(
        &self,
        access_token: &AccessToken,
        request: &SendRequest,
        provider_thread_id: Option<&str>,
    ) -> Result<SentIds, super::super::super::models::EmailApiError> {
        assert_eq!(access_token.expose_secret(), "access-token");
        assert_eq!(request.message.subject, "subject");
        assert_eq!(provider_thread_id, Some("thread-1"));
        self.calls
            .lock()
            .unwrap()
            .push(Call::Repository("send_message"));
        Ok(SentIds {
            provider_message_id: "message-1".to_string(),
            provider_thread_id: "thread-1".to_string(),
        })
    }
}

impl MailboxSendRecoveryClient for SendClient {
    async fn send_prepared(
        &self,
        token: &AccessToken,
        mime: &[u8],
        thread: Option<&str>,
    ) -> Result<SentIds, EmailApiError> {
        assert_eq!(token.expose_secret(), "access-token");
        assert_eq!(thread, Some("thread-1"));
        assert!(String::from_utf8_lossy(mime).contains("Message-ID: <attempt@example.com>"));
        self.calls
            .lock()
            .unwrap()
            .push(Call::Repository("send_prepared"));
        Ok(SentIds {
            provider_message_id: "message-1".into(),
            provider_thread_id: "thread-1".into(),
        })
    }

    async fn find_sent_message(
        &self,
        token: &AccessToken,
        id: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        assert_eq!(token.expose_secret(), "access-token");
        assert_eq!(id, "attempt@example.com");
        self.calls
            .lock()
            .unwrap()
            .push(Call::Repository("find_sent_message"));
        Ok(Some(SentIds {
            provider_message_id: "message-1".into(),
            provider_thread_id: "thread-1".into(),
        }))
    }

    async fn list_sent_messages(
        &self,
        _: &AccessToken,
        _: i64,
        _: Option<&str>,
    ) -> Result<MessageIdPage, EmailApiError> {
        unreachable!("the Message-ID lookup finds the message")
    }

    async fn match_sent_message(
        &self,
        _: &AccessToken,
        _: &str,
        _: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        unreachable!("the Message-ID lookup finds the message")
    }
}

/// A mailbox whose sent message is only found by its delivery header.
struct ReplacedMessageIdClient;

impl MailboxSendRecoveryClient for ReplacedMessageIdClient {
    async fn send_prepared(
        &self,
        _: &AccessToken,
        _: &[u8],
        _: Option<&str>,
    ) -> Result<SentIds, EmailApiError> {
        unreachable!("recovery never sends")
    }

    async fn find_sent_message(
        &self,
        _: &AccessToken,
        _: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        Ok(None)
    }

    async fn list_sent_messages(
        &self,
        _: &AccessToken,
        sent_after: i64,
        page_token: Option<&str>,
    ) -> Result<MessageIdPage, EmailApiError> {
        assert_eq!(sent_after, 1_700_000_000);
        Ok(match page_token {
            None => MessageIdPage {
                ids: vec!["later-copy".into()],
                next_page_token: Some("page-2".into()),
            },
            Some(token) => {
                assert_eq!(token, "page-2");
                MessageIdPage {
                    ids: vec!["original".into(), "unrelated".into()],
                    next_page_token: None,
                }
            }
        })
    }

    async fn match_sent_message(
        &self,
        _: &AccessToken,
        provider_message_id: &str,
        message_id: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        assert_eq!(message_id, "attempt@example.com");
        Ok((provider_message_id != "unrelated").then(|| SentIds {
            provider_message_id: provider_message_id.into(),
            provider_thread_id: "thread-1".into(),
        }))
    }
}

/// Admits the first `admitted` requests and refuses the rest.
struct AdmitsFirst {
    operations: Arc<Mutex<Vec<ApiOperationKind>>>,
    admitted: usize,
}

impl ProviderRequestGate for AdmitsFirst {
    async fn acquire(
        &self,
        link_id: Uuid,
        operation: ApiOperationKind,
    ) -> Result<RequestPermit, RateLimitRefusal> {
        let mut operations = self.operations.lock().unwrap();
        operations.push(operation);
        if operations.len() > self.admitted {
            return Err(RateLimitRefusal::new(None));
        }
        Ok(RequestPermit::new(link_id, Uuid::nil(), |_, _| {}))
    }

    async fn finish(&self, permit: RequestPermit, _: Option<&EmailApiError>) {
        permit.disarm();
    }
}

/// Runs the delivery header scan and returns its result with the operations
/// that asked for admission.
async fn scan_sent_mail(
    admitted: usize,
) -> (Result<Option<SentIds>, EmailApiError>, Vec<ApiOperationKind>) {
    let operations = Arc::new(Mutex::new(Vec::new()));
    let service = EmailApiClientServiceImpl::new(
        ReplacedMessageIdClient,
        FakeTokenSource::new(call_log(), Ok(AccessToken::new("access-token"))),
        AdmitsFirst {
            operations: operations.clone(),
            admitted,
        },
    );
    let result = service
        .find_sent_message(Uuid::nil(), "attempt@example.com", Some(1_700_000_000))
        .await;
    let operations = operations.lock().unwrap().clone();
    (result, operations)
}

#[tokio::test]
async fn delivery_header_scan_admits_each_request_and_finds_the_original() {
    let (result, operations) = scan_sent_mail(usize::MAX).await;
    assert_eq!(result.unwrap().unwrap().provider_message_id, "original");
    assert_eq!(
        operations,
        [
            ApiOperationKind::ListMessages,
            ApiOperationKind::ListMessages,
            ApiOperationKind::GetMessage,
            ApiOperationKind::ListMessages,
            ApiOperationKind::GetMessage,
            ApiOperationKind::GetMessage,
        ]
    );
}

#[tokio::test]
async fn refused_admission_stops_the_delivery_header_scan() {
    // The refusal comes after a match, which must not count as the answer.
    let (result, operations) = scan_sent_mail(3).await;
    assert!(matches!(result, Err(EmailApiError::RateLimited { .. })));
    assert_eq!(operations.len(), 4);
}

#[tokio::test]
async fn preparation_holds_admission_until_the_single_dispatch_releases_it() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Ok(AccessToken::new("access-token"))),
        FakeGate::new(calls.clone(), Ok(())),
    );
    let mut request = send_request();
    request.message_id = Some("attempt@example.com".into());
    let prepared = service
        .prepare_send(Uuid::nil(), &request, Some("thread-1"))
        .await
        .unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        [
            Call::Acquire(Uuid::nil(), super::ApiOperationKind::SendMessage),
            Call::Token(Uuid::nil(), TokenFreshness::Cached),
        ]
    );
    service.send_prepared(prepared).await.unwrap();
    assert_eq!(
        calls.lock().unwrap()[2..],
        [
            Call::Repository("send_prepared"),
            Call::Finish(Uuid::nil(), None),
        ]
    );
}

#[tokio::test]
async fn a_prepared_send_dropped_before_dispatch_releases_its_admission() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Ok(AccessToken::new("access-token"))),
        FakeGate::new(calls.clone(), Ok(())),
    );
    let prepared = service
        .prepare_send(Uuid::nil(), &send_request(), Some("thread-1"))
        .await
        .unwrap();

    // The delivery coordinator lost its claim before submission.
    drop(prepared);

    assert_eq!(
        *calls.lock().unwrap(),
        [
            Call::Acquire(Uuid::nil(), super::ApiOperationKind::SendMessage),
            Call::Token(Uuid::nil(), TokenFreshness::Cached),
            Call::Abandon(Uuid::nil()),
        ]
    );
}

#[tokio::test]
async fn token_failure_during_preparation_releases_admission() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Err(TokenError::ReauthRequired)),
        FakeGate::new(calls.clone(), Ok(())),
    );
    let error = service
        .prepare_send(Uuid::nil(), &send_request(), None)
        .await
        .err()
        .unwrap();
    assert_eq!(error, EmailApiError::AuthRequired);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            Call::Acquire(Uuid::nil(), super::ApiOperationKind::SendMessage),
            Call::Token(Uuid::nil(), TokenFreshness::Cached),
            Call::Finish(Uuid::nil(), None),
        ]
    );
}

#[tokio::test]
async fn quota_refusal_is_a_preparation_error_before_token_or_dispatch() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Ok(AccessToken::new("access-token"))),
        FakeGate::new(calls.clone(), Err(RateLimitRefusal::new(None))),
    );
    let error = service
        .prepare_send(Uuid::nil(), &send_request(), None)
        .await
        .err()
        .unwrap();
    assert!(matches!(error, EmailApiError::RateLimited { .. }));
    assert_eq!(
        *calls.lock().unwrap(),
        [Call::Acquire(
            Uuid::nil(),
            super::ApiOperationKind::SendMessage
        )]
    );
}

#[tokio::test]
async fn recovery_uses_read_quota_and_does_not_send() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Ok(AccessToken::new("access-token"))),
        FakeGate::new(calls.clone(), Ok(())),
    );
    let sent = service
        .find_sent_message(Uuid::nil(), "attempt@example.com", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(sent.provider_message_id, "message-1");
    assert_eq!(
        *calls.lock().unwrap(),
        [
            Call::Acquire(Uuid::nil(), super::ApiOperationKind::ListMessages),
            Call::Token(Uuid::nil(), TokenFreshness::Cached),
            Call::Repository("find_sent_message"),
            Call::Finish(Uuid::nil(), None),
        ]
    );
}

#[tokio::test]
async fn send_uses_send_cost_and_returns_ids_without_mutating_message() {
    let calls = call_log();
    let service = EmailApiClientServiceImpl::new(
        SendClient {
            calls: calls.clone(),
        },
        FakeTokenSource::new(calls.clone(), Ok(AccessToken::new("access-token"))),
        FakeGate::new(calls.clone(), Ok(())),
    );
    let request = send_request();

    let sent_ids = service
        .send_message(Uuid::nil(), &request, Some("thread-1"))
        .await
        .unwrap();

    assert_eq!(sent_ids.provider_message_id, "message-1");
    assert_eq!(sent_ids.provider_thread_id, "thread-1");
    assert_eq!(request.message.provider_id, None);
    assert_eq!(request.message.provider_thread_id, None);
    assert_eq!(request.message.subject, "subject");
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            Call::Acquire(Uuid::nil(), super::ApiOperationKind::SendMessage),
            Call::Token(Uuid::nil(), TokenFreshness::Cached),
            Call::Repository("send_message"),
            Call::Finish(Uuid::nil(), None),
        ]
    );
}

fn send_request() -> SendRequest {
    SendRequest {
        message_id: None,
        message: MessageToSend {
            db_id: None,
            provider_id: None,
            replying_to_id: None,
            provider_thread_id: None,
            thread_db_id: None,
            link_id: Uuid::nil(),
            subject: "subject".to_string(),
            to: None,
            cc: None,
            bcc: None,
            body_text: Some("body".to_string()),
            body_html: None,
            body_macro: None,
            attachments: None,
            headers_json: None,
            send_time: None,
        },
        from: ContactInfo {
            email: "sender@example.com".to_string(),
            name: None,
            photo_url: None,
        },
        parent_message_id: None,
        references: None,
    }
}
