use std::sync::Mutex;

use async_graphql::{EmptySubscription, Object, Schema, SimpleObject};
use {
    email_core::models::AttachmentDraft, email_core::models::AttachmentForwarded,
    email_core::models::MessageAttachment,
};

use super::*;

mod archive;
mod senders;

struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn health(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CapturedMutation {
    State {
        user_id: String,
        thread_id: Uuid,
        action: email_core::models::mailbox_action::MailboxAction,
    },
    Seen {
        user_id: String,
        thread_id: Uuid,
    },
    Unread {
        user_id: String,
        thread_id: Uuid,
    },
    Archive {
        user_id: String,
        thread_id: Uuid,
        archived: bool,
    },
    ArchiveMany {
        user_id: String,
        thread_ids: Vec<Uuid>,
        archived: bool,
    },
    Label {
        user_id: String,
        thread_id: Uuid,
        label_id: Uuid,
        value: bool,
    },
    Draft {
        user_id: String,
        link_id: Option<Uuid>,
        db_id: Option<Uuid>,
        replying_to_id: Option<Uuid>,
        subject: String,
        body_html: Option<String>,
        send_time: Option<String>,
    },
    DeleteDraft {
        user_id: String,
        draft_id: Uuid,
    },
}

#[derive(Default)]
struct CapturingEmailMutationService {
    calls: Mutex<Vec<CapturedMutation>>,
    send_inputs: Mutex<Vec<(Option<String>, Option<bool>)>>,
    draft_fails_as_already_sent: std::sync::atomic::AtomicBool,
    delete_reports_missing: std::sync::atomic::AtomicBool,
    attachment_load_fails: bool,
    thread_load_fails: bool,
    thread_load_missing: bool,
    reject_folder_thread: Option<Uuid>,
    write_gate: Option<Arc<WriteGate>>,
    attachments: Vec<MessageAttachment>,
    attachments_draft: Vec<AttachmentDraft>,
    attachments_forwarded: Vec<AttachmentForwarded>,
    reject_unread: bool,
    reject_archive: bool,
}

/// Holds a thread write or draft delete open until the test releases it.
#[derive(Default)]
struct WriteGate {
    started: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    release: tokio::sync::Notify,
    finished: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl WriteGate {
    /// Reports the write started and waits for the release. The returned
    /// sender reports it finished, once it has recorded itself.
    async fn hold(&self) -> Option<tokio::sync::oneshot::Sender<()>> {
        let finished = self.finished.lock().unwrap().take();
        if let Some(started) = self.started.lock().unwrap().take() {
            let _ = started.send(());
        }
        self.release.notified().await;
        finished
    }
}

const TEST_THREAD_ID: Uuid = Uuid::from_u128(0x7ead);

impl CapturingEmailMutationService {
    /// Records a thread write, once the test's gate releases it if one is set.
    async fn record(&self, call: CapturedMutation) {
        let finished = match &self.write_gate {
            Some(gate) => gate.hold().await,
            None => None,
        };
        self.calls.lock().unwrap().push(call);
        if let Some(finished) = finished {
            let _ = finished.send(());
        }
    }
}

impl EmailMutationService for CapturingEmailMutationService {
    async fn resolve_email_message_operation(
        &self,
        _user_id: MacroUserIdStr<'static>,
        request: email_core::models::mailbox_operation::MessageResolutionRequest,
    ) -> Result<Uuid, EmailErr> {
        Err(EmailErr::MessageDeliveryConflict(request.message_id))
    }
    async fn set_email_thread_state(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        action: email_core::models::mailbox_action::MailboxAction,
    ) -> Result<(), EmailErr> {
        self.record(CapturedMutation::State {
            user_id: user_id.to_string(),
            thread_id,
            action,
        })
        .await;
        if self.reject_folder_thread == Some(thread_id) {
            return Err(EmailErr::Unauthorized);
        }
        Ok(())
    }
    async fn send_email_message(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> Result<CreatedDraft, EmailErr> {
        self.send_inputs.lock().unwrap().push((
            input
                .sender_email
                .as_ref()
                .map(|email| email.0.as_ref().to_owned()),
            input.include_signature,
        ));
        Ok(self.save_email_draft(user_id, link_id, input).await?.draft)
    }

    async fn set_email_thread_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> Result<(), EmailErr> {
        self.record(CapturedMutation::Archive {
            user_id: user_id.to_string(),
            thread_id,
            archived,
        })
        .await;
        if self.reject_archive {
            return Err(EmailErr::ThreadNotFound);
        }
        Ok(())
    }

    async fn set_email_threads_archived(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
        archived: bool,
    ) -> Result<SetThreadsArchivedResult, EmailErr> {
        self.record(CapturedMutation::ArchiveMany {
            user_id: user_id.to_string(),
            thread_ids: thread_ids.clone(),
            archived,
        })
        .await;
        let (failed_thread_ids, updated_thread_ids) = thread_ids
            .into_iter()
            .partition(|thread_id| self.reject_archive && *thread_id == TEST_THREAD_ID);
        Ok(SetThreadsArchivedResult {
            updated_thread_ids,
            failed_thread_ids,
        })
    }

    async fn mark_email_thread_seen(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.record(CapturedMutation::Seen {
            user_id: user_id.to_string(),
            thread_id,
        })
        .await;
        Ok(())
    }

    async fn mark_email_thread_unread(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.record(CapturedMutation::Unread {
            user_id: user_id.to_string(),
            thread_id,
        })
        .await;
        if self.reject_unread {
            return Err(EmailErr::ThreadNotFound);
        }
        Ok(())
    }

    async fn update_email_thread_label(
        &self,
        user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        label_id: Uuid,
        value: bool,
    ) -> Result<UpdateThreadLabelsResult, EmailErr> {
        self.record(CapturedMutation::Label {
            user_id: user_id.to_string(),
            thread_id,
            label_id,
            value,
        })
        .await;
        Ok(UpdateThreadLabelsResult {
            successful_ids: Vec::new(),
            failed_ids: Vec::new(),
        })
    }

    async fn save_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> Result<SavedUserDraft, EmailErr> {
        if self
            .draft_fails_as_already_sent
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(EmailErr::MessageAlreadySent(
                input.db_id.unwrap_or_default(),
            ));
        }
        self.calls.lock().unwrap().push(CapturedMutation::Draft {
            user_id: user_id.to_string(),
            link_id,
            db_id: input.db_id,
            replying_to_id: input.replying_to_id,
            subject: input.subject.clone(),
            body_html: input.body_html.clone(),
            send_time: input.send_time.map(|time| time.to_rfc3339()),
        });
        if self.attachment_load_fails {
            return Err(EmailErr::RepoErr(
                std::io::Error::other("attachment loading failed").into(),
            ));
        }
        Ok(SavedUserDraft {
            operation_status: None,
            sender: ContactInfo {
                email: input
                    .sender_email
                    .map(|email| email.0.as_ref().to_owned())
                    .unwrap_or_else(|| {
                        String::from(test_sending_link(link_id.unwrap_or_default()).email_address)
                    }),
                name: None,
                photo_url: None,
            },
            draft: email_core::models::CreatedDraft {
                draft_generation: input.draft_generation,
                db_id: input.db_id.unwrap_or_default(),
                provider_id: input.provider_id,
                replying_to_id: input.replying_to_id,
                provider_thread_id: input.provider_thread_id,
                thread_db_id: TEST_THREAD_ID,
                link_id: link_id.unwrap_or_default(),
                subject: input.subject,
                to: input.to,
                cc: input.cc,
                bcc: input.bcc,
                body_text: input.body_text,
                body_html: input.body_html,
                body_macro: input.body_macro,
                headers_json: input.headers_json,
                send_time: input.send_time,
            },
            link: test_sending_link(link_id.unwrap_or_default()),
            created_at: "2020-01-02T03:04:05Z".parse().unwrap(),
            updated_at: "2026-02-03T04:05:06Z".parse().unwrap(),
            labels: vec![email_core::models::MessageLabel {
                id: Some(Uuid::from_u128(7)),
                link_id: link_id.unwrap_or_default(),
                provider_label_id: "DRAFT".to_string(),
                name: Some("Drafts".to_string()),
                created_at: "2020-01-02T03:04:05Z".parse().unwrap(),
                message_list_visibility: None,
                label_list_visibility: None,
                type_: None,
            }],
            attachments: self.attachments.clone(),
            attachments_draft: self.attachments_draft.clone(),
            attachments_forwarded: self.attachments_forwarded.clone(),
        })
    }

    async fn delete_email_draft(
        &self,
        user_id: MacroUserIdStr<'static>,
        draft_id: Uuid,

        _expected_generation: i32,
    ) -> Result<DeletedUserDraft, EmailErr> {
        if self
            .draft_fails_as_already_sent
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(EmailErr::MessageAlreadySent(draft_id));
        }
        let finished = match &self.write_gate {
            Some(gate) => gate.hold().await,
            None => None,
        };
        self.calls
            .lock()
            .unwrap()
            .push(CapturedMutation::DeleteDraft {
                user_id: user_id.to_string(),
                draft_id,
            });
        if let Some(finished) = finished {
            let _ = finished.send(());
        }
        if self
            .delete_reports_missing
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(DeletedUserDraft {
                thread_id: None,
                deleted: false,
                thread_deleted: false,
            });
        }
        Ok(DeletedUserDraft {
            thread_id: None,
            deleted: true,
            thread_deleted: true,
        })
    }
}

fn test_sending_link(id: Uuid) -> email_core::models::Link {
    email_core::models::Link {
        id,
        macro_id: MacroUserIdStr::try_from_email("viewer@example.com").unwrap(),
        fusionauth_user_id: "fa-user".to_string(),
        email_address: macro_user_id::email::EmailStr::try_from("viewer@example.com".to_string())
            .unwrap(),
        provider: email_core::models::UserProvider::Gmail,
        is_sync_active: true,
        is_primary: true,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

struct TestEmailThreadOutput;

#[test]
fn deterministic_draft_rejections_do_not_allow_retries() {
    for error in [
        EmailErr::MessageAlreadySent(Uuid::nil()),
        EmailErr::MessageDeliveryConflict(Uuid::nil()),
        EmailErr::MessageNotFound(Uuid::nil()),
        EmailErr::ThreadNotFound,
        EmailErr::InboxNotFound,
        EmailErr::CannotReplyToDraft,
        EmailErr::Unauthorized,
    ] {
        let mapped = draft_mutation_error(&error);
        assert_eq!(mapped.extensions.as_ref().unwrap().get("retryable"), None);
    }
}

#[test]
fn a_busy_inbox_is_a_retryable_error_on_draft_and_thread_mutations() {
    for mapped in [
        draft_mutation_error(&EmailErr::Contended),
        mutation_error(&EmailErr::Contended),
    ] {
        let extensions = mapped.extensions.as_ref().unwrap();
        assert_eq!(
            extensions.get("code"),
            Some(&async_graphql::Value::from("INBOX_BUSY"))
        );
        assert_eq!(
            extensions.get("retryable"),
            Some(&async_graphql::Value::from(true))
        );
        assert_eq!(mapped.message, EmailErr::Contended.to_string());
    }
}

#[test]
fn scheduled_draft_conflict_is_a_deterministic_invalid_save() {
    let mapped = draft_mutation_error(&EmailErr::MessageDeliveryConflict(Uuid::nil()));
    assert_eq!(
        mapped.extensions.as_ref().unwrap().get("code"),
        Some(&async_graphql::Value::from("INVALID")),
    );
    assert_eq!(mapped.extensions.as_ref().unwrap().get("retryable"), None);
}

#[derive(SimpleObject)]
struct TestEmailThread {
    id: ID,
    is_read: bool,
}

#[tokio::test]
async fn folder_write_acknowledges_a_commit_when_the_mail_row_cannot_load() {
    let rejected_thread_id = Uuid::from_u128(0xdead);
    let service = Arc::new(CapturingEmailMutationService {
        thread_load_fails: true,
        reject_folder_thread: Some(rejected_thread_id),
        ..Default::default()
    });

    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{
                setEmailThreadFolderStates(input: {{
                    threadIds: ["{TEST_THREAD_ID}", "{rejected_thread_id}"],
                    field: TRASHED,
                    value: true
                }}) {{ threadId error effect {{ id }} }}
            }}"#
        ))
        .await;

    assert_eq!(service.calls.lock().unwrap().len(), 2);
    assert_eq!(response.errors.len(), 1, "{response:?}");
    assert_eq!(
        response.errors[0].path,
        [
            async_graphql::PathSegment::Field("setEmailThreadFolderStates".into()),
            async_graphql::PathSegment::Index(0),
            async_graphql::PathSegment::Field("effect".into()),
        ]
    );
    assert_eq!(
        response.data.into_json().unwrap(),
        serde_json::json!({
            "setEmailThreadFolderStates": [
                { "threadId": TEST_THREAD_ID.to_string(), "error": null, "effect": null },
                { "threadId": rejected_thread_id.to_string(),
                  "error": "not authorized to update email thread", "effect": null },
            ]
        })
    );
}

/// Runs `query` until its write starts, drops the request the way a closed tab
/// does, then releases the write and waits for it to finish.
async fn drop_request_mid_write(query: String) -> Arc<CapturingEmailMutationService> {
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (finished_tx, finished_rx) = tokio::sync::oneshot::channel();
    let gate = Arc::new(WriteGate {
        started: Mutex::new(Some(started_tx)),
        finished: Mutex::new(Some(finished_tx)),
        ..Default::default()
    });
    let service = Arc::new(CapturingEmailMutationService {
        write_gate: Some(Arc::clone(&gate)),
        ..Default::default()
    });
    let schema = schema(service.clone());
    let sent = query.clone();
    let mut request = tokio::spawn(async move { schema.execute(sent).await });

    tokio::select! {
        started = started_rx => started.expect("the write should start"),
        response = &mut request => panic!("{query} returned before its write started: {response:?}"),
    }
    request.abort();
    assert!(
        request
            .await
            .expect_err("the request should be cancelled")
            .is_cancelled()
    );
    gate.release.notify_one();
    assert_eq!(
        finished_rx.await,
        Ok(()),
        "the write should finish: {query}"
    );
    service
}

/// A closed tab drops the request: the Trash it started must still reach the
/// inbox instead of stopping partway.
#[tokio::test]
async fn folder_write_finishes_after_its_request_is_dropped() {
    let service = drop_request_mid_write(format!(
        r#"mutation {{
            setEmailThreadFolderStates(input: {{
                threadIds: ["{TEST_THREAD_ID}"], field: TRASHED, value: true
            }}) {{ threadId error }}
        }}"#
    ))
    .await;

    assert_eq!(
        *service.calls.lock().unwrap(),
        [CapturedMutation::State {
            user_id: "macro|viewer@example.com".to_string(),
            thread_id: TEST_THREAD_ID,
            action: email_core::models::mailbox_action::MailboxAction::Trashed(true),
        }]
    );
}

/// A closed tab drops the request: the draft delete it started must still
/// commit instead of being cancelled, which would leave the draft in place.
#[tokio::test]
async fn draft_delete_finishes_after_its_request_is_dropped() {
    let draft_id = Uuid::now_v7();
    let service = drop_request_mid_write(format!(
        r#"mutation {{ deleteEmailDraft(input: {{ draftId: "{draft_id}" }}) {{ draftId deleted }} }}"#
    ))
    .await;

    assert_eq!(
        *service.calls.lock().unwrap(),
        [CapturedMutation::DeleteDraft {
            user_id: "macro|viewer@example.com".to_string(),
            draft_id,
        }]
    );
}

/// A closed tab drops the request: each thread write it started must still
/// commit and reach the provider instead of stopping partway.
#[tokio::test]
async fn thread_writes_finish_after_their_request_is_dropped() {
    use email_core::models::mailbox_action::MailboxAction;
    let thread_id = TEST_THREAD_ID;
    let label_id = Uuid::now_v7();
    let cases = [
        (
            format!(
                r#"setEmailThreadArchived(input: {{ threadId: "{thread_id}", archived: true }}) {{ id }}"#
            ),
            CapturedMutation::Archive {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
                archived: true,
            },
        ),
        (
            format!(
                r#"setEmailThreadsArchived(input: {{ threadIds: ["{thread_id}"], archived: true }}) {{ failedThreadIds }}"#
            ),
            CapturedMutation::ArchiveMany {
                user_id: "macro|viewer@example.com".to_string(),
                thread_ids: vec![thread_id],
                archived: true,
            },
        ),
        (
            format!(r#"markEmailThreadSeen(input: {{ threadId: "{thread_id}" }}) {{ id }}"#),
            CapturedMutation::Seen {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
            },
        ),
        (
            format!(r#"markEmailThreadUnread(input: {{ threadId: "{thread_id}" }}) {{ id }}"#),
            CapturedMutation::Unread {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
            },
        ),
        (
            format!(
                r#"setEmailThreadState(input: {{ threadId: "{thread_id}", field: READ, value: true }}) {{ id }}"#
            ),
            CapturedMutation::State {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
                action: MailboxAction::Read(true),
            },
        ),
        (
            format!(
                r#"setEmailThreadState(input: {{ threadId: "{thread_id}", field: STARRED, value: true }}) {{ id }}"#
            ),
            CapturedMutation::State {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
                action: MailboxAction::Flagged(true),
            },
        ),
        (
            format!(
                r#"setEmailThreadState(input: {{ threadId: "{thread_id}", field: TRASHED, value: true }}) {{ id }}"#
            ),
            CapturedMutation::State {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
                action: MailboxAction::Trashed(true),
            },
        ),
        (
            format!(
                r#"updateEmailThreadLabel(input: {{ threadId: "{thread_id}", labelId: "{label_id}", value: true }}) {{ id }}"#
            ),
            CapturedMutation::Label {
                user_id: "macro|viewer@example.com".to_string(),
                thread_id,
                label_id,
                value: true,
            },
        ),
    ];
    for (mutation, expected) in cases {
        let service = drop_request_mid_write(format!("mutation {{ {mutation} }}")).await;
        assert_eq!(*service.calls.lock().unwrap(), [expected], "{mutation}");
    }
}

#[tokio::test]
async fn folder_write_rejects_oversized_batches_before_any_provider_call() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let ids = vec![format!(r#""{TEST_THREAD_ID}""#); 33].join(", ");
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{
                setEmailThreadFolderStates(input: {{
                    threadIds: [{ids}], field: TRASHED, value: true
                }}) {{ threadId }}
            }}"#
        ))
        .await;

    assert!(service.calls.lock().unwrap().is_empty());
    assert_eq!(
        response.errors[0].message,
        "expected between 1 and 32 email threads"
    );
}

impl EmailThreadMutationOutput for TestEmailThreadOutput {
    type Thread = TestEmailThread;

    fn load_email_thread<'ctx>(
        ctx: &'ctx Context<'_>,
        _user_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = async_graphql::Result<Option<Self::Thread>>> + Send + 'ctx>>
    {
        Box::pin(async move {
            let service = ctx.data::<Arc<CapturingEmailMutationService>>()?;
            if service.thread_load_fails {
                return Err(async_graphql::Error::new("thread loading failed"));
            }
            if service.thread_load_missing {
                return Ok(None);
            }
            Ok(Some(TestEmailThread {
                id: ID(thread_id.to_string()),
                is_read: true,
            }))
        })
    }
}

fn schema(
    service: Arc<CapturingEmailMutationService>,
) -> Schema<
    QueryRoot,
    GraphqlEmailMutation<CapturingEmailMutationService, TestEmailThreadOutput>,
    EmptySubscription,
> {
    Schema::build(
        QueryRoot,
        GraphqlEmailMutation::<CapturingEmailMutationService, TestEmailThreadOutput>::new(),
        EmptySubscription,
    )
    .data(service)
    .data(MacroUserIdStr::try_from_email("viewer@example.com").unwrap())
    .finish()
}

#[tokio::test]
async fn mark_seen_calls_the_email_service_and_returns_the_reloaded_thread() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let thread_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ markEmailThreadSeen(input: {{ threadId: "{thread_id}" }}) {{ id isRead }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["markEmailThreadSeen"],
        serde_json::json!({ "id": thread_id, "isRead": true })
    );
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::Seen {
            user_id: "macro|viewer@example.com".to_string(),
            thread_id,
        }]
    );
}

#[tokio::test]
async fn mark_unread_calls_the_service_and_returns_authoritative_state_not_a_hardcoded_flag() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let thread_id = Uuid::from_u128(42);
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ markEmailThreadUnread(input: {{ threadId: "{thread_id}" }}) {{ id isRead }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    // The loader intentionally returns true: the resolver must reload, not
    // synthesize the intended false value after calling the service.
    assert_eq!(
        response.data.into_json().unwrap()["markEmailThreadUnread"],
        serde_json::json!({ "id": thread_id, "isRead": true })
    );
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::Unread {
            user_id: "macro|viewer@example.com".to_string(),
            thread_id,
        }]
    );
}

#[tokio::test]
async fn mark_unread_requires_authentication() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let schema = Schema::build(
        QueryRoot,
        GraphqlEmailMutation::<CapturingEmailMutationService, TestEmailThreadOutput>::new(),
        EmptySubscription,
    )
    .data(service.clone())
    .finish();
    let response = schema
        .execute(format!(
            r#"mutation {{ markEmailThreadUnread(input: {{ threadId: "{}" }}) {{ id }} }}"#,
            Uuid::from_u128(42)
        ))
        .await;

    assert!(!response.errors.is_empty());
    assert!(service.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn mark_unread_rejects_invalid_thread_ids_before_calling_the_service() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let response = schema(service.clone())
        .execute(r#"mutation { markEmailThreadUnread(input: { threadId: "invalid" }) { id } }"#)
        .await;

    assert!(!response.errors.is_empty());
    assert!(service.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn mark_unread_propagates_service_failure_instead_of_returning_a_thread() {
    let service = Arc::new(CapturingEmailMutationService {
        reject_unread: true,
        ..Default::default()
    });
    let response = schema(service)
        .execute(format!(
            r#"mutation {{ markEmailThreadUnread(input: {{ threadId: "{}" }}) {{ id }} }}"#,
            Uuid::from_u128(42)
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].message, "email thread not found");
    assert_eq!(response.data, async_graphql::Value::Null);
}

#[tokio::test]
async fn update_label_calls_the_email_service_and_returns_the_reloaded_thread() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let thread_id = Uuid::new_v4();
    let label_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ updateEmailThreadLabel(input: {{ threadId: "{thread_id}", labelId: "{label_id}", value: false }}) {{ id isRead }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["updateEmailThreadLabel"],
        serde_json::json!({ "id": thread_id, "isRead": true })
    );
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::Label {
            user_id: "macro|viewer@example.com".to_string(),
            thread_id,
            label_id,
            value: false,
        }]
    );
}

#[tokio::test]
async fn save_email_draft_calls_the_service_and_returns_the_payload() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let draft_id = Uuid::new_v4();
    let link_id = Uuid::new_v4();
    let replying_to_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{
                draftId: "{draft_id}",
                linkId: "{link_id}",
                replyingToId: "{replying_to_id}",
                subject: "Re: hello",
                bodyHtml: "PHA-aGk8L3A",
                sendTime: "2026-08-27T12:00:00+00:00"
            }}) {{ draftId draft {{ id isDraft isSent subject createdAt updatedAt labels {{ providerLabelId name }} from {{ email }} hasAttachments attachments {{ id }} attachmentsDraft {{ id }} attachmentsForwarded {{ attachmentId }} }} thread {{ id isRead }} }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["saveEmailDraft"],
        serde_json::json!({
            "draftId": draft_id,
            "draft": {
                "id": draft_id,
                "isDraft": true,
                "isSent": false,
                "subject": "Re: hello",
                "createdAt": "2020-01-02T03:04:05+00:00",
                "updatedAt": "2026-02-03T04:05:06+00:00",
                "labels": [{ "providerLabelId": "DRAFT", "name": "Drafts" }],
                "from": { "email": "viewer@example.com" },
                "hasAttachments": false,
                "attachments": [],
                "attachmentsDraft": [],
                "attachmentsForwarded": [],
            },
            "thread": { "id": TEST_THREAD_ID, "isRead": true },
        })
    );
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::Draft {
            user_id: "macro|viewer@example.com".to_string(),
            link_id: Some(link_id),
            db_id: Some(draft_id),
            replying_to_id: Some(replying_to_id),
            subject: "Re: hello".to_string(),
            body_html: Some("PHA-aGk8L3A".to_string()),
            send_time: Some("2026-08-27T12:00:00+00:00".to_string()),
        }]
    );
}

#[tokio::test]
async fn save_email_draft_derives_the_replyless_body_the_thread_page_reads() {
    // The page fragment selects bodyReplyless; a null here would overwrite the
    // cached value when the mutation response is written through.
    let service = Arc::new(CapturingEmailMutationService::default());
    let draft_id = Uuid::new_v4();
    let response = schema(service)
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{
                draftId: "{draft_id}",
                subject: "hello",
                bodyHtml: "PHA-aGk8L3A"
            }}) {{ draft {{ bodyHtmlSanitized bodyReplyless }} }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let draft = response.data.into_json().unwrap()["saveEmailDraft"]["draft"].clone();
    assert!(draft["bodyHtmlSanitized"].is_string());
    assert!(
        draft["bodyReplyless"].is_string(),
        "bodyReplyless should be derived from the saved body, got {draft}"
    );
}

#[tokio::test]
async fn save_email_draft_returns_each_kind_of_persisted_attachment() {
    let draft_id = Uuid::now_v7();
    let attachment_id = Uuid::now_v7();
    let services = [
        CapturingEmailMutationService {
            attachments: vec![MessageAttachment {
                reference_url: Some("https://outlook.office.com/mail/message".into()),
                db_id: attachment_id,
                provider_id: Some("provider-attachment".to_string()),
                filename: Some("provider.txt".to_string()),
                mime_type: Some("text/plain".to_string()),
                size_bytes: Some(42),
                sfs_id: None,
                content_id: None,
            }],
            ..Default::default()
        },
        CapturingEmailMutationService {
            attachments_draft: vec![AttachmentDraft {
                upload_pending: false,
                content_id: None,
                is_inline: false,
                id: attachment_id,
                draft_id,
                file_name: "upload.txt".to_string(),
                content_type: "text/plain".to_string(),
                sha: "digest".to_string(),
                size: 42,
                s3_key: "uploads/file".to_string(),
            }],
            ..Default::default()
        },
        CapturingEmailMutationService {
            attachments_forwarded: vec![AttachmentForwarded {
                attachment_id,
                draft_id,
                provider_attachment_id: Some("forwarded-attachment".to_string()),
                message_provider_id: "original-message".to_string(),
                filename: Some("forwarded.txt".to_string()),
                mime_type: Some("text/plain".to_string()),
                size_bytes: Some(42),
            }],
            ..Default::default()
        },
    ];
    let expected_attachments = [
        serde_json::json!({"id": attachment_id, "filename": "provider.txt"}),
        serde_json::json!({"id": attachment_id, "draftId": draft_id, "fileName": "upload.txt"}),
        serde_json::json!({"attachmentId": attachment_id, "draftId": draft_id, "filename": "forwarded.txt"}),
    ];
    let fields = ["attachments", "attachmentsDraft", "attachmentsForwarded"];
    for (index, service) in services.into_iter().enumerate() {
        let response = schema(Arc::new(service))
            .execute(format!(
                r#"mutation {{ saveEmailDraft(input: {{ draftId: "{draft_id}", subject: "updated" }}) {{
                    draft {{
                        hasAttachments
                        attachments {{ id filename }}
                        attachmentsDraft {{ id draftId fileName }}
                        attachmentsForwarded {{ attachmentId draftId filename }}
                    }}
                }} }}"#
            ))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let draft = &data["saveEmailDraft"]["draft"];
        assert_eq!(draft["hasAttachments"], true);
        for (field_index, field) in fields.iter().enumerate() {
            let expected = if field_index == index {
                serde_json::json!([expected_attachments[index]])
            } else {
                serde_json::json!([])
            };
            assert_eq!(draft[field], expected);
        }
    }
}

#[tokio::test]
async fn save_email_draft_does_not_return_a_message_when_attachment_loading_fails() {
    let service = Arc::new(CapturingEmailMutationService {
        attachment_load_fails: true,
        ..Default::default()
    });
    let draft_id = Uuid::now_v7();
    let response = schema(service)
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{ draftId: "{draft_id}", subject: "s" }}) {{
                draft {{ id hasAttachments attachments {{ id }} attachmentsDraft {{ id }} attachmentsForwarded {{ attachmentId }} }}
            }} }}"#
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert!(format!("{:?}", response.errors[0].extensions).contains("INTERNAL"));
    assert_eq!(
        response.errors[0]
            .extensions
            .as_ref()
            .unwrap()
            .get("retryable"),
        None
    );
    assert!(response.data.into_json().unwrap().is_null());
}

#[tokio::test]
async fn save_email_draft_reports_internal_error_when_the_post_save_thread_reload_fails() {
    let service = Arc::new(CapturingEmailMutationService {
        thread_load_fails: true,
        ..Default::default()
    });
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{ draftId: "{}", subject: "s" }}) {{ draftId thread {{ id }} }} }}"#,
            Uuid::now_v7()
        ))
        .await;

    assert_eq!(service.calls.lock().unwrap().len(), 1);
    assert_eq!(response.errors.len(), 1);
    let extensions = response.errors[0].extensions.as_ref().unwrap();
    assert_eq!(
        extensions.get("code"),
        Some(&async_graphql::Value::from("INTERNAL"))
    );
    assert_eq!(extensions.get("retryable"), None);
    assert!(response.data.into_json().unwrap().is_null());
}

#[tokio::test]
async fn save_email_draft_defaults_to_the_primary_inbox() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{ draftId: "{draft_id}", subject: "s" }}) {{ draftId }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    match service.calls.lock().unwrap().as_slice() {
        [CapturedMutation::Draft { link_id, .. }] => assert_eq!(*link_id, None),
        other => panic!("unexpected calls: {other:?}"),
    }
}

#[tokio::test]
async fn save_email_draft_rejects_invalid_send_time() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{ draftId: "{draft_id}", subject: "s", sendTime: "tomorrow" }}) {{ draftId }} }}"#
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("sendTime"));
    assert!(format!("{:?}", response.errors[0].extensions).contains("INVALID"));
    assert!(service.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn save_email_draft_maps_already_sent_to_a_machine_readable_code() {
    let service = Arc::new(CapturingEmailMutationService::default());
    service
        .draft_fails_as_already_sent
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ saveEmailDraft(input: {{ draftId: "{draft_id}", subject: "s" }}) {{ draftId }} }}"#
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].message,
        "email draft has already been sent"
    );
    assert!(format!("{:?}", response.errors[0].extensions).contains("DRAFT_ALREADY_SENT"));
}

#[tokio::test]
async fn save_email_draft_rejects_a_malformed_draft_id() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let response = schema(service.clone())
        .execute(
            r#"mutation { saveEmailDraft(input: { draftId: "not-a-uuid", subject: "s" }) { draftId } }"#,
        )
        .await;

    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("draftId"));
    assert!(service.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn delete_email_draft_calls_the_service_and_returns_the_payload() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ deleteEmailDraft(input: {{ draftId: "{draft_id}" }}) {{ draftId deleted threadDeleted }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["deleteEmailDraft"],
        serde_json::json!({
            "draftId": draft_id,
            "deleted": true,
            "threadDeleted": true,
        })
    );
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::DeleteDraft {
            user_id: "macro|viewer@example.com".to_string(),
            draft_id,
        }]
    );
}

#[tokio::test]
async fn delete_email_draft_reports_an_absent_id_as_a_no_op() {
    let service = Arc::new(CapturingEmailMutationService::default());
    service
        .delete_reports_missing
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ deleteEmailDraft(input: {{ draftId: "{draft_id}" }}) {{ draftId deleted threadDeleted }} }}"#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["deleteEmailDraft"],
        serde_json::json!({
            "draftId": draft_id,
            "deleted": false,
            "threadDeleted": false,
        })
    );
}

#[tokio::test]
async fn delete_email_draft_maps_already_sent_to_a_machine_readable_code() {
    let service = Arc::new(CapturingEmailMutationService::default());
    service
        .draft_fails_as_already_sent
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let draft_id = Uuid::new_v4();
    let response = schema(service.clone())
        .execute(format!(
            r#"mutation {{ deleteEmailDraft(input: {{ draftId: "{draft_id}" }}) {{ draftId }} }}"#
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].message,
        "email draft has already been sent"
    );
    assert!(format!("{:?}", response.errors[0].extensions).contains("DRAFT_ALREADY_SENT"));
}

#[tokio::test]
async fn delete_email_draft_rejects_a_malformed_draft_id() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let response = schema(service.clone())
        .execute(r#"mutation { deleteEmailDraft(input: { draftId: "not-a-uuid" }) { draftId } }"#)
        .await;

    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("draftId"));
    assert!(service.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn semantic_mailbox_action_needs_no_provider_label_id() {
    let service = Arc::new(CapturingEmailMutationService::default());
    let response = schema(service.clone()).execute(format!(r#"mutation {{ setEmailThreadState(input: {{ threadId: "{TEST_THREAD_ID}",field: TRASHED,value: true }}) {{ id }} }}"#)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        *service.calls.lock().unwrap(),
        vec![CapturedMutation::State {
            user_id: "macro|viewer@example.com".into(),
            thread_id: TEST_THREAD_ID,
            action: email_core::models::mailbox_action::MailboxAction::Trashed(true)
        }]
    );
    let anonymous = Schema::build(
        QueryRoot,
        GraphqlEmailMutation::<CapturingEmailMutationService, TestEmailThreadOutput>::new(),
        EmptySubscription,
    )
    .data(service.clone())
    .finish();
    let response = anonymous.execute(format!(r#"mutation {{ setEmailThreadState(input: {{ threadId: "{TEST_THREAD_ID}",field: STARRED,value: true }}) {{ id }} }}"#)).await;
    assert!(!response.errors.is_empty());
    assert_eq!(service.calls.lock().unwrap().len(), 1);
}

#[test]
fn stale_draft_generation_is_recoverable_not_already_sent() {
    let error = super::draft_mutation_error(&EmailErr::DraftGenerationConflict(Uuid::nil()));
    let extensions = format!("{:?}", error.extensions);
    assert!(extensions.contains("DRAFT_VERSION_CONFLICT"));
    assert!(!extensions.contains("DRAFT_ALREADY_SENT"));
}
