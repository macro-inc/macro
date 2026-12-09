//! A scripted in-process engine for adapter tests: each call is recorded and
//! answered with the next reply queued for its method.
use imap_engine_core::{
    account_settings::{AccountMailSettings, UpdateFolderSettings},
    inbound_ports::{ImapAccounts, ImapCommands, ImapDrafts, ImapMailbox},
    models::*,
};
use macro_user_id::{cowlike::ArcCowStr, email::Email};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

/// One recorded call.
#[derive(Debug, Clone)]
pub(crate) struct Call {
    pub method: &'static str,
    pub binding: Option<Binding>,
    pub class: Option<OperationClass>,
    pub args: Value,
}

/// Answers a call itself, ahead of the queued replies; `None` falls through.
pub(crate) type Handler = Arc<
    dyn Fn(Call) -> futures::future::BoxFuture<'static, Option<Result<Value, Error>>> + Send + Sync,
>;

#[derive(Default)]
pub(crate) struct FakeImapEngine {
    replies: Mutex<BTreeMap<&'static str, VecDeque<Result<Value, Error>>>>,
    calls: Mutex<Vec<Call>>,
    handler: Mutex<Option<Handler>>,
}

impl FakeImapEngine {
    pub(crate) fn new() -> Arc<Self> {
        Arc::default()
    }
    /// Queue the reply to the next call of `method`, as the engine's JSON form.
    pub(crate) fn reply(&self, method: &'static str, reply: Result<Value, Error>) -> &Self {
        self.replies
            .lock()
            .unwrap()
            .entry(method)
            .or_default()
            .push_back(reply);
        self
    }
    /// Answer calls with `handler` before consulting the queued replies.
    pub(crate) fn handle(&self, handler: Handler) {
        *self.handler.lock().unwrap() = Some(handler);
    }
    pub(crate) fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    pub(crate) fn calls_to(&self, method: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|call| call.method == method)
            .collect()
    }
    async fn answer<T: DeserializeOwned>(
        &self,
        method: &'static str,
        binding: Option<Binding>,
        class: Option<OperationClass>,
        args: Value,
    ) -> Result<T, Error> {
        let call = Call {
            method,
            binding,
            class,
            args,
        };
        self.calls.lock().unwrap().push(call.clone());
        let handler = self.handler.lock().unwrap().clone();
        if let Some(handler) = handler
            && let Some(reply) = handler(call).await
        {
            return reply.map(|value| serde_json::from_value(value).expect("handled reply shape"));
        }
        let reply = self
            .replies
            .lock()
            .unwrap()
            .get_mut(method)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("unexpected IMAP engine call: {method}"));
        reply.map(|value| serde_json::from_value(value).expect("scripted reply shape"))
    }
}

#[async_trait::async_trait]
impl ImapAccounts for FakeImapEngine {
    async fn discover(&self, _: &str, email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error> {
        self.answer(
            "discover",
            None,
            None,
            json!({"email": AsRef::<str>::as_ref(email)}),
        )
        .await
    }
    async fn verify(&self, input: VerifyRequest) -> Result<Verification, Error> {
        self.answer("verify", None, None, serde_json::to_value(input).unwrap())
            .await
    }
    async fn connect(&self, link: Uuid, input: ConnectRequest) -> Result<Binding, Error> {
        self.answer("connect", None, None, json!({"link": link, "input": input}))
            .await
    }
    async fn disconnect(&self, binding: Binding) -> Result<(), Error> {
        self.answer("disconnect", Some(binding), None, Value::Null)
            .await
    }
    async fn mail_settings(&self, binding: Binding) -> Result<AccountMailSettings, Error> {
        self.answer("mail_settings", Some(binding), None, Value::Null)
            .await
    }
    async fn update_mail_settings(
        &self,
        binding: Binding,
        input: UpdateFolderSettings,
    ) -> Result<AccountMailSettings, Error> {
        self.answer(
            "update_mail_settings",
            Some(binding),
            None,
            serde_json::to_value(input).unwrap(),
        )
        .await
    }
}

#[async_trait::async_trait]
impl ImapMailbox for FakeImapEngine {
    async fn folders(&self, binding: Binding, class: OperationClass) -> Result<Vec<Folder>, Error> {
        self.answer("folders", Some(binding), Some(class), Value::Null)
            .await
    }
    async fn changes(
        &self,
        binding: Binding,
        class: OperationClass,
        folder: &FolderId,
        position: Option<&JournalPosition>,
    ) -> Result<ChangePage, Error> {
        self.answer(
            "changes",
            Some(binding),
            Some(class),
            json!({"folder": folder, "position": position}),
        )
        .await
    }
    async fn message(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error> {
        self.answer("message", Some(binding), Some(class), json!({"id": id}))
            .await
    }
    async fn mime(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Vec<u8>, Error> {
        self.answer("mime", Some(binding), Some(class), json!({"id": id}))
            .await
    }
    async fn organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error> {
        self.answer(
            "organization",
            Some(binding),
            Some(class),
            json!({"id": id}),
        )
        .await
    }
    async fn live_organization(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Message>, Error> {
        self.answer(
            "live_organization",
            Some(binding),
            Some(class),
            json!({"id": id}),
        )
        .await
    }
    async fn recent_inbox(
        &self,
        binding: Binding,
        class: OperationClass,
        limit: u32,
    ) -> Result<Vec<Message>, Error> {
        self.answer(
            "recent_inbox",
            Some(binding),
            Some(class),
            json!({"limit": limit}),
        )
        .await
    }
    async fn attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        part: &PartPath,
    ) -> Result<Vec<u8>, Error> {
        self.answer(
            "attachment",
            Some(binding),
            Some(class),
            json!({"id": id, "part": part.to_string()}),
        )
        .await
    }
    async fn sync_now(&self, binding: Binding, scope: SyncScope) -> Result<bool, Error> {
        self.answer(
            "sync_now",
            Some(binding),
            None,
            serde_json::to_value(scope).unwrap(),
        )
        .await
    }
}

#[async_trait::async_trait]
impl ImapCommands for FakeImapEngine {
    async fn apply(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        request: ActionRequest,
    ) -> Result<WriteReceipt, Error> {
        self.answer(
            "apply",
            Some(binding),
            Some(class),
            json!({"id": id, "request": request}),
        )
        .await
    }
}

#[async_trait::async_trait]
impl ImapDrafts for FakeImapEngine {
    async fn draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Option<Draft>, Error> {
        self.answer("draft", Some(binding), Some(class), json!({"id": id}))
            .await
    }
    async fn find_drafts(
        &self,
        binding: Binding,
        class: OperationClass,
        correlation: Uuid,
    ) -> Result<Vec<Draft>, Error> {
        self.answer(
            "find_drafts",
            Some(binding),
            Some(class),
            json!({"correlation": correlation}),
        )
        .await
    }
    async fn create_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        input: DraftInput,
    ) -> Result<Draft, Error> {
        self.answer(
            "create_draft",
            Some(binding),
            Some(class),
            serde_json::to_value(input).unwrap(),
        )
        .await
    }
    async fn update_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        version: &str,
        input: DraftInput,
    ) -> Result<Draft, Error> {
        self.answer(
            "update_draft",
            Some(binding),
            Some(class),
            json!({"id": id, "version": version, "input": input}),
        )
        .await
    }
    async fn delete_draft(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        version: &str,
    ) -> Result<(), Error> {
        self.answer(
            "delete_draft",
            Some(binding),
            Some(class),
            json!({"id": id, "version": version}),
        )
        .await
    }
    async fn attachments(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<Vec<DraftAttachment>, Error> {
        self.answer("attachments", Some(binding), Some(class), json!({"id": id}))
            .await
    }
    async fn add_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        input: AttachmentInput,
    ) -> Result<DraftAttachment, Error> {
        self.answer(
            "add_attachment",
            Some(binding),
            Some(class),
            json!({"id": id, "input": input}),
        )
        .await
    }
    async fn delete_attachment(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        attachment: &str,
    ) -> Result<(), Error> {
        self.answer(
            "delete_attachment",
            Some(binding),
            Some(class),
            json!({"id": id, "attachment": attachment}),
        )
        .await
    }
    async fn create_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
        input: AttachmentInput,
    ) -> Result<UploadSession, Error> {
        self.answer(
            "create_upload",
            Some(binding),
            Some(class),
            json!({"id": id, "input": input}),
        )
        .await
    }
    async fn inspect_upload(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
    ) -> Result<UploadSession, Error> {
        self.answer(
            "inspect_upload",
            Some(binding),
            Some(class),
            json!({"id": id}),
        )
        .await
    }
    async fn upload_range(
        &self,
        binding: Binding,
        class: OperationClass,
        id: Uuid,
        offset: u64,
        total: u64,
        bytes: Vec<u8>,
    ) -> Result<UploadSession, Error> {
        self.answer(
            "upload_range",
            Some(binding),
            Some(class),
            json!({"id": id, "offset": offset, "total": total, "length": bytes.len()}),
        )
        .await
    }
    async fn submit(
        self: Arc<Self>,
        binding: Binding,
        class: OperationClass,
        id: &MessageId,
    ) -> Result<SubmissionOutcome, Error> {
        self.answer("submit", Some(binding), Some(class), json!({"id": id}))
            .await
    }
}
