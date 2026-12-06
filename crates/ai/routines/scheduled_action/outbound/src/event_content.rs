//! Read a triggering event's content through each owning domain, as the
//! routine owner: as JSON for the condition classifier, and as the typed
//! event the agent's prompt context carries.
//!
//! Every read uses the run's access receipt or an id it covers. Nothing here
//! is logged: the content is the user's, and only the classifier and the
//! routine's agent see the full item. Its run record keeps a short title
//! and the sender's display name when available.

use channel_id::ChannelId;
use documents_core::ports::DocumentRepo;
use github_core::models::GithubWebhookReceived;
use lexical_client::{LexicalClient, parse_markdown::MarkdownTarget};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use mention_utils::parse::{ParsedXmlText, PlainTextFormatter, XmlFormatter};
use properties_types::service::{
    property_option::PropertyOptionValue, property_value::PropertyValue,
};
use rootcause::{Report, compat::IntoRootcause};
use serde_json::{Map, Value, json};
use shared_types::document::DocumentBasic;
use std::time::Duration;
use {
    call_core::models::CallError, call_core::models::CallRecord, call_core::ports::CallRecordReader,
};
use {
    channels_core::models::ChannelMetadata, channels_core::models::ChannelType,
    channels_core::ports::ChannelService,
};
use {
    email_core::models::ContactInfo, email_core::models::ParsedMessage,
    email_core::ports::EmailContentService,
};
use {
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::ViewAccessLevel,
    entity_access_core::models::ViewOnly,
};
use {
    messages_core::api::MessageReader, messages_core::models::Message,
    messages_core::models::MessageThread, messages_core::ports::MessageError,
    messages_core::service::MessageView,
};
use {properties_core::EntityPropertyInfo, properties_core::PropertiesService};

use scheduled_action_core::{
    event_runs::{AuthorizedEventRun, EventAccessCapability, condition::EventContentReader},
    event_trigger::{EventName, EventReference, EventSource},
    ports::{RoutineEventContent, RoutineEventReader},
};

mod routine_event;

#[cfg(test)]
mod test;

/// Longest text passed on per field, in characters. Jev reads up to 32k
/// tokens of state; a few fields at this size stay well inside it.
const MAX_TEXT_CHARS: usize = 8_000;
/// Longest call transcript passed on, in characters: about half an hour of
/// conversation, and still well inside what Jev reads.
const MAX_TRANSCRIPT_CHARS: usize = 24_000;
/// Messages per thread page searched for the triggering email, newest first.
const EMAIL_PAGE: i64 = 20;
const MARKDOWN_FILE_TYPE: &str = "md";

pub struct EventContentAdapter<E, M, C, D, P, K> {
    email: E,
    messages: M,
    channels: C,
    documents: D,
    properties: P,
    calls: K,
    markdown: LexicalClient,
}

impl<E, M, C, D, P, K> EventContentAdapter<E, M, C, D, P, K> {
    pub fn new(
        email: E,
        messages: M,
        channels: C,
        documents: D,
        properties: P,
        calls: K,
        markdown: LexicalClient,
    ) -> Self {
        Self {
            email,
            messages,
            channels,
            documents,
            properties,
            calls,
            markdown,
        }
    }
}

impl<E, M, C, D, P, K> EventContentReader for EventContentAdapter<E, M, C, D, P, K>
where
    E: EmailContentService,
    M: MessageReader,
    C: ChannelService,
    D: DocumentRepo,
    P: PropertiesService,
    K: CallRecordReader,
{
    async fn read(
        &self,
        owner: &MacroUserIdStr<'static>,
        run: &AuthorizedEventRun,
    ) -> Result<Value, Report> {
        let event = &run.pending.event;
        let content = self.content(owner, run).await?;
        Ok(envelope(owner, event, content_json(event, &content)))
    }
}

impl<E, M, C, D, P, K> RoutineEventReader for EventContentAdapter<E, M, C, D, P, K>
where
    E: EmailContentService,
    M: MessageReader,
    C: ChannelService,
    D: DocumentRepo,
    P: PropertiesService,
    K: CallRecordReader,
{
    // The report can carry item content. The runner records only a safe error.
    #[tracing::instrument(name = "routine.event.read", skip_all, fields(
        event_id = ?run.pending.event.event_id(),
        read = tracing::field::Empty,
        has_agent_context = tracing::field::Empty,
    ))]
    async fn read_event(
        &self,
        owner: &MacroUserIdStr<'static>,
        run: &AuthorizedEventRun,
        for_agent: bool,
    ) -> Result<RoutineEventContent, Report> {
        let content = self.content(owner, run).await;
        tracing::Span::current().record("read", content.is_ok());
        let content = content?;
        let event = &run.pending.event;
        let item = envelope(owner, event, content_json(event, &content));
        let message_sender = match &content {
            EventContent::Channel {
                message: Some(message),
                ..
            } => self.message_sender(&message.message).await,
            _ => None,
        };
        let event = for_agent
            .then(|| routine_event::routine_event(event, content).ok())
            .flatten();
        tracing::Span::current().record("has_agent_context", event.is_some());
        Ok(RoutineEventContent {
            item,
            event,
            message_sender,
        })
    }
}

/// A triggering event's content, as its owning domains return it.
#[expect(
    clippy::large_enum_variant,
    reason = "read once per run and consumed at once"
)]
enum EventContent {
    /// The triggering email; None once it is gone from the thread's latest page.
    Email(Option<ParsedMessage>),
    Channel {
        channel: ChannelMetadata,
        /// None for events without a message, and once the message is gone.
        message: Option<ChannelMessage>,
    },
    Document {
        document: DocumentBasic,
        properties: Vec<EntityPropertyInfo>,
        /// Body of Macro's own documents, when lexical could render it.
        markdown: Option<String>,
    },
    /// The ended call; None once its record has been deleted.
    Call(Option<CallRecord>),
    /// A GitHub delivery, as it was received.
    Github(Box<GithubWebhookReceived>),
}

struct ChannelMessage {
    message: Message,
    /// The discussion a reply was posted in; None for top-level messages.
    thread: Option<MessageThread>,
}

impl<E, M, C, D, P, K> EventContentAdapter<E, M, C, D, P, K>
where
    E: EmailContentService,
    M: MessageReader,
    C: ChannelService,
    D: DocumentRepo,
    P: PropertiesService,
    K: CallRecordReader,
{
    async fn message_sender(&self, message: &Message) -> Option<String> {
        if let Some(name) = embedded_sender_name(message) {
            return Some(name.to_owned());
        }
        let user = message.sender_id.as_user()?;
        // The run can proceed when the optional profile name is unavailable.
        tokio::time::timeout(
            Duration::from_millis(250),
            self.channels.get_user_display_names(vec![user.clone()]),
        )
        .await
        .ok()?
        .ok()?
        .remove(user)
    }

    async fn content(
        &self,
        owner: &MacroUserIdStr<'static>,
        run: &AuthorizedEventRun,
    ) -> Result<EventContent, Report> {
        let event = &run.pending.event;
        match &run.access {
            EventAccessCapability::EmailThread(receipt) => Ok(EventContent::Email(
                self.email(receipt.clone(), event).await?,
            )),
            EventAccessCapability::Channel(receipt) => {
                self.channel(owner, receipt.clone(), event).await
            }
            EventAccessCapability::Document(receipt) => self.document(receipt, event).await,
            EventAccessCapability::Call(receipt) => {
                Ok(EventContent::Call(self.call(receipt.clone()).await?))
            }
            // External deliveries carry their own content; there is nothing to read.
            EventAccessCapability::GithubInstallation { .. } => match event.source() {
                EventSource::Github(delivery) => Ok(EventContent::Github(delivery.clone())),
                EventSource::Entity { .. } => Err(rootcause::report!(
                    "an external capability was minted for a Macro event"
                )),
            },
        }
    }

    async fn call(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Option<CallRecord>, Report> {
        match self.calls.get_call_record(receipt).await {
            Ok(record) => Ok(Some(record)),
            Err(CallError::NotFound(_)) => Ok(None),
            Err(error) => Err(Report::new(error).into_dynamic()),
        }
    }

    /// The event's email; for a whole thread labeled in Macro, its newest
    /// sent or received message.
    async fn email(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        event: &EventReference,
    ) -> Result<Option<ParsedMessage>, Report> {
        let messages = self
            .email
            .get_messages_parsed(receipt, 0, EMAIL_PAGE)
            .await
            .map_err(|error| Report::new(error).into_dynamic())?
            .unwrap_or_default();
        Ok(match event.message_id() {
            Some(id) => messages.into_iter().find(|message| message.db_id == id),
            None => messages.into_iter().find(|message| !message.is_draft),
        })
    }

    async fn channel(
        &self,
        owner: &MacroUserIdStr<'static>,
        receipt: EntityAccessReceipt<ViewOnly>,
        event: &EventReference,
    ) -> Result<EventContent, Report> {
        let channel = self
            .channels
            .get_channel_metadata(ChannelId(entity_id(event)?), owner.clone())
            .await
            .map_err(|error| Report::new(error).into_dynamic())?;
        let Some(message_id) = event.message_id() else {
            return Ok(EventContent::Channel {
                channel,
                message: None,
            });
        };
        let access = receipt
            .try_into_requirement::<MessageView>()
            .map_err(|error| Report::new(error).into_dynamic())?;
        let Some(message) = self.message(access.clone(), message_id).await? else {
            return Ok(EventContent::Channel {
                channel,
                message: None,
            });
        };
        let thread = match message.thread_id.filter(|root| *root != message.id) {
            Some(root) => self.thread(access, root).await?,
            None => None,
        };
        Ok(EventContent::Channel {
            channel,
            message: Some(ChannelMessage { message, thread }),
        })
    }

    /// None when the discussion has been deleted.
    async fn thread(
        &self,
        access: EntityAccessReceipt<MessageView>,
        root: Uuid,
    ) -> Result<Option<MessageThread>, Report> {
        match self.messages.get_thread(access, root).await {
            Ok(thread) => Ok(Some(thread)),
            Err(MessageError::NotFound) => Ok(None),
            Err(error) => Err(Report::new(error).into_dynamic()),
        }
    }

    /// None when the message, or the thread it was in, has been deleted.
    async fn message(
        &self,
        access: EntityAccessReceipt<MessageView>,
        id: Uuid,
    ) -> Result<Option<Message>, Report> {
        match self.messages.get(access, id).await {
            Ok(message) if message.deleted_at.is_none() => Ok(Some(message)),
            Ok(_) | Err(MessageError::NotFound) => Ok(None),
            Err(error) => Err(Report::new(error).into_dynamic()),
        }
    }

    async fn document(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        event: &EventReference,
    ) -> Result<EventContent, Report> {
        let id = entity_id(event)?.to_string();
        let document = self
            .documents
            .get_basic_document(&id)
            .await
            .map_err(|error| Into::<anyhow::Error>::into(error).into_rootcause())?;
        if document.deleted_at.is_some() || event.event_name() == EventName::DocumentDeleted {
            return Ok(EventContent::Document {
                document,
                properties: Vec::new(),
                markdown: None,
            });
        }
        let properties = self
            .properties
            .get_entity_properties(receipt)
            .await
            .map_err(|error| Report::new(error).into_dynamic())?;
        // Lexical renders only Macro's own documents; tasks are among them.
        // The body is an excerpt: without it, the name and properties remain.
        let markdown = if document.file_type.as_deref() == Some(MARKDOWN_FILE_TYPE) {
            self.markdown
                .get_markdown(&id, MarkdownTarget::External)
                .await
                .inspect_err(|error| {
                    tracing::warn!(error = ?error, "document body unavailable for condition");
                })
                .ok()
        } else {
            None
        };
        Ok(EventContent::Document {
            document,
            properties,
            markdown,
        })
    }
}

/// The classifier's view of the content.
fn content_json(event: &EventReference, content: &EventContent) -> Value {
    match content {
        EventContent::Email(message) => {
            let mut value = json!({
                "email": message.as_ref().map_or_else(
                    || unavailable("the email is no longer available"),
                    email_json,
                ),
            });
            if let (EventName::EmailLabeled, Some(message)) = (event.event_name(), message) {
                value["labels_added"] = json!(gained_label_names(event, message));
            }
            value
        }
        EventContent::Channel { channel, message } => {
            let mut value = json!({
                "channel": {
                    "name": channel.channel_name,
                    "type": channel_type(channel.channel_type),
                }
            });
            if event.message_id().is_none() {
                return value;
            }
            let Some(ChannelMessage { message, thread }) = message else {
                value["message"] = unavailable("the message is no longer available");
                return value;
            };
            if let Some(thread) = thread
                && thread.root.deleted_at.is_none()
            {
                value["thread_parent"] = message_json(&thread.root);
            }
            value["message"] = message_json(message);
            value
        }
        EventContent::Document {
            document,
            properties,
            markdown,
        } => json!({ "item": document_json(document, properties, markdown.as_deref()) }),
        EventContent::Call(record) => json!({
            "call": record.as_ref().map_or_else(
                || unavailable("the call record is no longer available"),
                call_json,
            ),
        }),
        EventContent::Github(delivery) => json!({ "github": github_json(delivery) }),
    }
}

/// The Macro entity a Macro event names.
fn entity_id(event: &EventReference) -> Result<Uuid, Report> {
    event
        .entity_id()
        .ok_or_else(|| rootcause::report!("a Macro event without its entity"))
}

fn github_json(delivery: &GithubWebhookReceived) -> Value {
    json!({
        "event": delivery.event,
        "action": delivery.action,
        "repository": delivery.repository.as_ref().map(|repository| &repository.full_name),
        "sender": delivery.sender.as_ref().map(|sender| &sender.login),
        "payload": delivery
            .payload
            .clone()
            .unwrap_or_else(|| unavailable("the payload was too large to carry")),
    })
}

/// What every condition can rely on: what happened, when, and to whom.
fn envelope(owner: &MacroUserIdStr<'static>, event: &EventReference, content: Value) -> Value {
    let mut value = json!({
        "event": event.event_name().as_str(),
        "occurred_at": event.published_at(),
        "routine_owner": owner.email_str(),
    });
    if let (Value::Object(target), Value::Object(content)) = (&mut value, content) {
        target.extend(content);
    }
    value
}

fn unavailable(note: &str) -> Value {
    json!({ "unavailable": note })
}

fn truncate(text: &str) -> String {
    truncate_to(text, MAX_TEXT_CHARS)
}

fn truncate_to(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn contact(contact: &ContactInfo) -> Value {
    json!({ "name": contact.name, "email": contact.email })
}

/// The reply-free body, else the full text, else the snippet; bounded.
fn email_body(message: &ParsedMessage) -> Option<String> {
    message
        .body_parsed
        .as_deref()
        .or(message.body_text.as_deref())
        .or(message.snippet.as_deref())
        .map(truncate)
}

/// The names of the labels the event's thread gained, as the email carries them.
fn gained_label_names(event: &EventReference, message: &ParsedMessage) -> Vec<String> {
    message
        .labels
        .iter()
        .filter(|label| {
            label
                .id
                .is_some_and(|id| event.labels_gained().contains(&id))
        })
        .map(|label| label.name.clone())
        .collect()
}

fn email_json(message: &ParsedMessage) -> Value {
    let body = email_body(message);
    json!({
        "subject": message.subject,
        "from": message.from.as_ref().map(contact),
        "to": message.to.iter().map(contact).collect::<Vec<_>>(),
        "cc": message.cc.iter().map(contact).collect::<Vec<_>>(),
        "received_at": message.internal_date_ts.or(message.sent_at),
        "labels": message.labels.iter().map(|label| &label.name).collect::<Vec<_>>(),
        "has_attachments": message.has_attachments,
        "body": body,
    })
}

fn channel_type(channel_type: ChannelType) -> &'static str {
    match channel_type {
        ChannelType::Public => "public",
        ChannelType::Private => "private",
        ChannelType::DirectMessage => "direct_message",
        ChannelType::Team => "team",
    }
}

fn embedded_sender_name(message: &Message) -> Option<&str> {
    message
        .imported_author
        .as_ref()
        .map(|author| author.name.as_str())
        .or_else(|| message.bot_profile.as_ref().map(|bot| bot.name.as_str()))
        .or(message.guest_name.as_deref())
        .filter(|name| !name.trim().is_empty())
}

fn message_json(message: &Message) -> Value {
    let sender = message
        .imported_author
        .as_ref()
        .map(|author| author.name.clone())
        .or_else(|| message.bot_profile.as_ref().map(|bot| bot.name.clone()))
        .or_else(|| {
            message
                .sender_id
                .as_user()
                .map(|user| user.email_str().to_owned())
        })
        .or_else(|| message.guest_name.clone())
        // Code reads `sender` as a string: a sender with no name is its id.
        .unwrap_or_else(|| message.sender_id.as_ref().to_owned());
    let text = match ParsedXmlText::parse(&message.content) {
        Ok(parsed) => PlainTextFormatter::format_xml_text(parsed).0,
        Err(_) => message.content.clone(),
    };
    // `STEP_CONTEXT`'s `RoutineMessage` types this for code steps; a field
    // added here is added there too.
    json!({
        // A reply is posted in a thread; a top-level post starts one.
        "is_reply": message.thread_id.is_some_and(|root| root != message.id),
        // The post that started the thread: a reply's root, or the post itself.
        "root_id": message.root_id(),
        // Deprecated, and no longer documented: the same value as `root_id`,
        // under the name the messages API gives a reply's root alone. Kept
        // for routines written against it.
        "thread_id": message.root_id(),
        "sender": sender,
        "sent_at": message.created_at,
        "edited": message.edited_at.is_some(),
        "attachments": message.attachments.len(),
        "text": truncate(&text),
    })
}

fn document_json(
    document: &DocumentBasic,
    properties: &[EntityPropertyInfo],
    markdown: Option<&str>,
) -> Value {
    let kind = match document.sub_type {
        Some(document_sub_type::DocumentSubType::Task) => "task",
        _ => "document",
    };
    let properties: Map<String, Value> = properties
        .iter()
        .filter_map(|property| {
            property_value(property).map(|value| (property.display_name.clone(), value))
        })
        .collect();
    json!({
        "kind": kind,
        "name": document.document_name,
        "file_type": document.file_type,
        "deleted": document.deleted_at.is_some(),
        "properties": properties,
        "content": markdown.map(truncate),
    })
}

fn call_json(record: &CallRecord) -> Value {
    let (transcript, transcript_omitted) = routine_event::call_transcript(record);
    json!({
        "title": record.custom_name,
        "channel": record.channel_name,
        "started_at": record.started_at,
        "ended_at": record.ended_at,
        "participants": routine_event::call_participants(record)
            .into_iter()
            .map(|person| person.name)
            .collect::<Vec<_>>(),
        "summary": record.summary.as_deref().map(truncate),
        "transcript": transcript
            .into_iter()
            .map(|line| format!("{}: {}", line.speaker, line.text))
            .collect::<Vec<_>>(),
        "transcript_omitted": transcript_omitted,
    })
}

/// A property's value as people read it: option labels rather than ids.
fn property_value(property: &EntityPropertyInfo) -> Option<Value> {
    match property.value.as_ref()? {
        PropertyValue::SelectOption(ids) => {
            let labels: Vec<Value> = ids
                .iter()
                .filter_map(|id| property.options.iter().find(|option| option.id == *id))
                .map(|option| match &option.value {
                    PropertyOptionValue::String(text) => json!(text),
                    PropertyOptionValue::Number(number) => json!(number),
                })
                .collect();
            (!labels.is_empty()).then(|| Value::Array(labels))
        }
        value => serde_json::to_value(value)
            .ok()
            .map(|value| value.get("value").cloned().unwrap_or(value)),
    }
}
