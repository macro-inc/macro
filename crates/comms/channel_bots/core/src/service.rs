//! Domain service for the built-in Macro AI agent on channels and documents.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;

use ai_billing_core::{AiAdmissionService, DisabledAiAdmissionService};
use ai_usage_core::AiFeature;
use entity_access_core::models::EntityAccessReceipt;
use messages_core::{
    api::MessageServiceApi,
    models::{
        MessageAttribution, MessageParent, PatchMessageNotificationPolicy, PostMessage,
        PostMessageNotificationPolicy, ThreadAnchor, VideoRegion,
    },
    ports::{MessageError, MessagePatch},
    service::MessageView,
};
use uuid::Uuid;

use super::models::{BotEvent, BotTrigger, MarkedPassage};
use super::ports::{AgentResponder, CommentMarks, ConversationAccess, UserTimeZones};
use super::sender_label;

/// How many channel messages preceding the trigger to include as local context.
///
/// Together with the trigger message itself, this yields a bounded nine-message
/// local context window.
const CONTEXT_MESSAGES_BEFORE: u16 = 8;

/// Inline marker appended to the sender label of the triggering message so the
/// model can tell it apart from surrounding context.
const MENTION_TRIGGER_MARKER: &str = " [this message mentioned you]";
const INFERRED_TRIGGER_MARKER: &str = " [respond to this message]";

const MENTION_THREAD_INSTRUCTION: &str = "This is the thread you were mentioned in (oldest to \
newest). Interpret the mention in the context of this thread: words like \"this\" or \"it\" in \
the mention refer to this thread unless the mention says otherwise.";

const INFERRED_THREAD_INSTRUCTION: &str = "This is the thread the message was posted in (oldest \
to newest). Interpret the message in the context of this thread: words like \"this\" or \"it\" \
refer to this thread unless the message says otherwise.";

const CHANNEL_BACKGROUND_INSTRUCTION: &str = "Other recent messages in the same channel, outside \
the thread above (oldest to newest). Background only — do not treat these as the subject of the \
triggering message.";

const CHANNEL_CONTEXT_INSTRUCTION: &str = "Recent messages in the channel around the mention \
(oldest to newest).";

const LIVE_ANCHOR_INSTRUCTION: &str = "The document text this discussion is attached to, as \
the document reads now, with the passage around it.";

const SNAPSHOT_ANCHOR_INSTRUCTION: &str = "The document text this discussion is attached to. It \
is what the mark covered when the discussion was started, so the document may have changed since \
— read the document itself if you need its current wording.";

const HIGHLIGHT_ANCHOR_INSTRUCTION: &str = "The PDF text this discussion is attached to: the \
words the highlight covers.";

const BLANK_HIGHLIGHT_INSTRUCTION: &str = "This discussion is attached to a PDF highlight that \
carries no text, so which words it covers is not known.";

const FIG_ANCHOR_INSTRUCTION: &str = "This discussion is pinned to a point on a design: on the \
layer named by nodeId, offset by x and y from its origin, or on the page canvas when nodeId is null.";

const VIDEO_ANCHOR_INSTRUCTION: &str = "This discussion is attached to a moment in a video: \
timeMs is the playback position in milliseconds, and region, when present, is the part of that \
frame it is about, as fractions of the frame's width and height from its top-left corner.";

const PIN_ANCHOR_INSTRUCTION: &str = "This discussion is pinned to a point on a PDF page rather \
than to a span of text, so it covers no words.";

/// The thread a mention sits in, read once for everything the prompt needs.
struct ThreadContext {
    lines: Vec<PromptLine>,
    ids: HashSet<Uuid>,
    /// Present only for an inline document discussion.
    anchor: Option<DiscussionAnchor>,
}

/// What an inline document discussion is attached to.
enum DiscussionAnchor {
    Spreadsheet {
        sheet_id: String,
        sheet_name: String,
        range: String,
    },
    Mark(MarkAnchor),
    MarkdownBlock {
        block_id: String,
        block_type: Option<String>,
    },
    /// A PDF highlight and the text it covers, read from the highlight.
    PdfHighlight {
        anchor_id: Uuid,
        marked_text: Option<String>,
    },
    /// A point on a PDF page, which covers no text.
    PdfPin {
        anchor_id: Uuid,
    },
    /// A point pinned on a design, on a layer or on the bare page canvas.
    Fig {
        page_id: String,
        node_id: Option<String>,
        x: f64,
        y: f64,
    },
    /// A moment in a video, and optionally a region of that frame.
    Video {
        time_ms: u32,
        region: Option<VideoRegion>,
    },
}

/// The mark a markdown discussion is attached to — the same id the comment
/// reads carry, so the two can be matched up — and what it covered when the
/// discussion was started, when that was captured.
struct MarkAnchor {
    mark_id: Uuid,
    snapshot: Option<String>,
}

/// A single message rendered into the prompt.
struct PromptLine {
    sender: String,
    content: String,
    is_trigger: bool,
}

/// Trimmed message content; `None` when the body is blank.
fn trimmed_content(content: &str) -> Option<String> {
    let trimmed = content.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The triggering message rendered from the event itself, used when the
/// trigger is missing from fetched context (e.g. a fetch failed).
fn trigger_line(event: &BotEvent) -> PromptLine {
    PromptLine {
        sender: sender_label(event.requesting_user.as_ref()),
        content: trimmed_content(&event.message.content).unwrap_or_default(),
        is_trigger: true,
    }
}

/// Write the block naming what a document discussion is anchored to, so a
/// mention that says "this" can be resolved to words rather than to a mark id
/// the agent has no way to look up. The live document is preferred; the
/// snapshot stands in when the mark could not be resolved, and is kept beside
/// the live text when an edit has changed what the mark covers.
fn append_anchor(prompt: &mut String, anchor: &MarkAnchor, current: Option<&MarkedPassage>) {
    let mark_id = anchor.mark_id;
    match (current, anchor.snapshot.as_deref()) {
        (Some(current), snapshot) => {
            let _ = write!(
                prompt,
                "\n<anchor mark=\"{mark_id}\">\n{LIVE_ANCHOR_INSTRUCTION}\n\nMarked text: {}\n",
                current.marked_text
            );
            if let Some(snapshot) = snapshot.filter(|s| *s != current.marked_text) {
                let _ = writeln!(
                    prompt,
                    "When the discussion was started it read: {snapshot}"
                );
            }
            let _ = write!(
                prompt,
                "\nSurrounding passage:\n{}\n</anchor>\n",
                current.surrounding_text
            );
        }
        (None, Some(snapshot)) => {
            let _ = write!(
                prompt,
                "\n<anchor mark=\"{mark_id}\">\n{SNAPSHOT_ANCHOR_INSTRUCTION}\n\n{snapshot}\n</anchor>\n"
            );
        }
        (None, None) => {}
    }
}

/// Write the block naming what a discussion without a text mark is attached to. A highlight
/// carries its own text; a pin or a highlight without text says so, so the
/// agent is not left to infer the words from the page.
fn append_document_anchor(prompt: &mut String, anchor: &DiscussionAnchor) {
    let _ = match anchor {
        DiscussionAnchor::Mark(_) => return,
        DiscussionAnchor::MarkdownBlock {
            block_id,
            block_type,
        } => {
            let block_type = block_type
                .as_deref()
                .unwrap_or("Markdown")
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            write!(
                prompt,
                "\n<anchor type=\"markdown_block\" block_id=\"{block_id}\">\na comment on the {block_type} block\n</anchor>\n"
            )
        }
        DiscussionAnchor::Spreadsheet {
            sheet_id,
            sheet_name,
            range,
        } => {
            let location =
                serde_json::json!({ "sheetId": sheet_id, "sheetName": sheet_name, "range": range })
                    .to_string()
                    .replace('<', "\\u003c")
                    .replace('>', "\\u003e");
            write!(
                prompt,
                "\n<anchor type=\"spreadsheet\">\nUse ReadSpreadsheet to read the live cells in this range.\n{location}\n</anchor>\n"
            )
        }
        DiscussionAnchor::PdfHighlight {
            anchor_id,
            marked_text: Some(text),
        } => write!(
            prompt,
            "\n<anchor highlight=\"{anchor_id}\">\n{HIGHLIGHT_ANCHOR_INSTRUCTION}\n\n{text}\n</anchor>\n"
        ),
        DiscussionAnchor::PdfHighlight {
            anchor_id,
            marked_text: None,
        } => write!(
            prompt,
            "\n<anchor highlight=\"{anchor_id}\">\n{BLANK_HIGHLIGHT_INSTRUCTION}\n</anchor>\n"
        ),
        DiscussionAnchor::PdfPin { anchor_id } => write!(
            prompt,
            "\n<anchor pin=\"{anchor_id}\">\n{PIN_ANCHOR_INSTRUCTION}\n</anchor>\n"
        ),
        DiscussionAnchor::Fig {
            page_id,
            node_id,
            x,
            y,
        } => {
            let location =
                serde_json::json!({ "pageId": page_id, "nodeId": node_id, "x": x, "y": y })
                    .to_string()
                    .replace('<', "\\u003c")
                    .replace('>', "\\u003e");
            write!(
                prompt,
                "\n<anchor type=\"fig\">\n{FIG_ANCHOR_INSTRUCTION}\n{location}\n</anchor>\n"
            )
        }
        DiscussionAnchor::Video { time_ms, region } => {
            // Numbers only, so nothing here can close the tag.
            let location = serde_json::json!({ "timeMs": time_ms, "region": region });
            write!(
                prompt,
                "\n<anchor type=\"video\">\n{VIDEO_ANCHOR_INSTRUCTION}\n{location}\n</anchor>\n"
            )
        }
    };
}

/// Write a tagged context block: an instruction line followed by one message
/// per line, labeled by sender. Skipped entirely when there are no messages.
fn append_block(
    prompt: &mut String,
    tag: &str,
    instruction: &str,
    trigger_marker: &str,
    lines: &[PromptLine],
) {
    if lines.is_empty() {
        return;
    }
    let _ = write!(prompt, "\n<{tag}>\n{instruction}\n\n");
    for line in lines {
        let marker = if line.is_trigger { trigger_marker } else { "" };
        let _ = writeln!(prompt, "{}{marker}: {}", line.sender, line.content);
    }
    let _ = writeln!(prompt, "</{tag}>");
}

/// Message Macro posts immediately, then replaces with its answer.
///
/// Rendered by the channel markdown as the existing pulsing AwaitNode.
const THINKING_MESSAGE: &str = r#"<m-await>{"text":"Macro is thinking…","inline":true}</m-await>"#;
const EMPTY_RESPONSE_FALLBACK: &str = "I wasn't able to come up with a response.";
const ERROR_FALLBACK: &str = "Sorry — I ran into an error while responding.";

/// Render the `<current_time>` block: now in the user's time zone when one is
/// known and parseable, UTC otherwise.
fn current_time_block(now: chrono::DateTime<chrono::Utc>, time_zone: Option<&str>) -> String {
    const FORMAT: &str = "%A, %B %-d, %Y, %-I:%M %p";
    let parsed = time_zone.map(|name| {
        (
            name,
            name.parse::<chrono_tz::Tz>().inspect_err(|error| {
                tracing::warn!(error=?error, time_zone = name, "unparseable calendar time zone");
            }),
        )
    });
    let line = match parsed {
        Some((name, Ok(tz))) => format!(
            "{} — {name}, the user's own time zone",
            now.with_timezone(&tz).format(FORMAT)
        ),
        // A zone IS known here, so the none-known wording would mislead the
        // model into telling the user they have none.
        Some((_, Err(_))) => format!(
            "{} — UTC; the user's own time zone is unknown (their time zone could \
             not be interpreted)",
            now.format(FORMAT)
        ),
        None => format!(
            "{} — UTC; the user's own time zone is unknown (none is set and no \
             connected calendar names one)",
            now.format(FORMAT)
        ),
    };
    format!("\n<current_time>\n{line}\n</current_time>\n")
}

/// In-process handler for the Macro AI system bot.
///
/// Posts an immediate "thinking" reply in a thread, runs the agent loop, then
/// edits that same message with the final answer. Reads and writes go through
/// the shared message service under the invoking user's current capability,
/// so channels and document discussions behave the same way.
pub struct MacroAiHandler<R, Z> {
    messages: Arc<dyn MessageServiceApi>,
    access: Arc<dyn ConversationAccess>,
    responder: Arc<R>,
    time_zones: Arc<Z>,
    marks: Arc<dyn CommentMarks>,
    admission: Arc<dyn AiAdmissionService>,
}

impl<R, Z> MacroAiHandler<R, Z>
where
    R: AgentResponder,
    Z: UserTimeZones,
{
    /// Create a Macro AI handler over the shared message service.
    pub fn new(
        messages: Arc<dyn MessageServiceApi>,
        access: Arc<dyn ConversationAccess>,
        responder: Arc<R>,
        time_zones: Arc<Z>,
        marks: Arc<dyn CommentMarks>,
    ) -> Self {
        Self {
            messages,
            access,
            responder,
            time_zones,
            marks,
            admission: Arc::new(DisabledAiAdmissionService),
        }
    }

    /// Configure admission for response generation on behalf of the invoking user.
    pub fn with_admission(mut self, admission: Arc<dyn AiAdmissionService>) -> Self {
        self.admission = admission;
        self
    }

    /// What a mark covers in the document now. Called only after the thread
    /// was read under the invoking user's access; a failed lookup leaves the
    /// stored snapshot to stand in rather than failing the reply.
    async fn current_mark(&self, parent: &MessageParent, mark_id: Uuid) -> Option<MarkedPassage> {
        let MessageParent::Document(_) = parent else {
            return None;
        };
        self.marks
            .resolve(&parent.entity_id(), mark_id)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, %mark_id, "prompting without the live marked text");
            })
            .ok()
            .flatten()
    }

    /// Load the thread the mention belongs to as prompt lines: the root
    /// followed by all replies in order, with the triggering message marked
    /// inline. Also returns the ids of every message known to belong to the
    /// thread so they can be excluded from the channel background.
    async fn thread_lines(
        &self,
        event: &BotEvent,
        access: EntityAccessReceipt<MessageView>,
        root_id: Uuid,
    ) -> anyhow::Result<ThreadContext> {
        let thread = self.messages.get_thread(access, root_id).await?;
        let anchor = thread.state.anchor.map(|anchor| match anchor {
            ThreadAnchor::Spreadsheet {
                sheet_id,
                sheet_name,
                range,
            } => DiscussionAnchor::Spreadsheet {
                sheet_id,
                sheet_name,
                range,
            },
            ThreadAnchor::Markdown {
                mark_id,
                marked_text,
            } => DiscussionAnchor::Mark(MarkAnchor {
                mark_id,
                snapshot: marked_text,
            }),
            ThreadAnchor::MarkdownBlock {
                block_id,
                block_type,
            } => DiscussionAnchor::MarkdownBlock {
                block_id,
                block_type,
            },
            ThreadAnchor::PdfHighlight {
                anchor_id,
                marked_text,
            } => DiscussionAnchor::PdfHighlight {
                anchor_id,
                marked_text,
            },
            ThreadAnchor::PdfPlaceable { anchor_id } => DiscussionAnchor::PdfPin { anchor_id },
            ThreadAnchor::Fig {
                page_id,
                node_id,
                x,
                y,
            } => DiscussionAnchor::Fig {
                page_id,
                node_id,
                x,
                y,
            },
            ThreadAnchor::Video { time_ms, region } => DiscussionAnchor::Video { time_ms, region },
        });
        let mut thread_ids = HashSet::new();
        let mut lines = Vec::new();
        for message in std::iter::once(thread.root).chain(thread.replies) {
            thread_ids.insert(message.id);
            if message.deleted_at.is_some() {
                continue;
            }
            let Some(content) = trimmed_content(&message.content) else {
                continue;
            };
            lines.push(PromptLine {
                sender: sender_label(message.sender_id.as_ref()),
                content,
                is_trigger: message.id == event.message.message_id,
            });
        }
        if !lines.iter().any(|line| line.is_trigger) {
            lines.push(trigger_line(event));
        }
        Ok(ThreadContext {
            lines,
            ids: thread_ids,
            anchor,
        })
    }

    /// Build the prompt for a mention.
    ///
    /// The invoking user's current access to the parent gates every read, and
    /// the live trigger must still sit in the thread the event claims. When
    /// the mention is a thread reply or belongs to a non-channel parent, its
    /// thread is the primary context and nearby channel messages are demoted to a
    /// clearly labeled background block. For a top-level channel mention, the
    /// chronological channel slice is the primary context. In both cases the
    /// triggering message is marked inline rather than repeated at the end.
    async fn build_prompt(&self, event: &BotEvent) -> anyhow::Result<String> {
        let mentioner = sender_label(event.message.sender.as_ref());
        let trigger_id = event.message.message_id;
        let parent = &event.message.parent;
        let access = self
            .access
            .user_write(&event.requesting_user, parent)
            .await
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let view = access.try_into_requirement::<MessageView>()?;
        let current = self.messages.get(view.clone(), trigger_id).await?;
        if current.deleted_at.is_some()
            || current.root_id() != event.reply_thread_id
            || current.sender_id != event.message.sender
            || messages_core::events::MessagePostedMetadata::from_message(&current, vec![])
                .invoking_user()
                .as_ref()
                != Some(&event.requesting_user)
        {
            anyhow::bail!("trigger no longer belongs to this conversation");
        }

        let (nearby, time_zone) = futures::join!(
            async {
                if matches!(parent, MessageParent::Channel(_)) {
                    self.messages
                        .preceding(view.clone(), trigger_id, CONTEXT_MESSAGES_BEFORE)
                        .await
                        .inspect_err(|err| {
                            tracing::warn!(error=?err, "failed to load local channel context")
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                }
            },
            self.time_zones.time_zone(event.requesting_user.as_ref()),
        );

        let mut prompt = format!("Conversation parent: {}\n", serde_json::to_string(parent)?);
        // Entity discussions and call chat are threads from their roots;
        // top-level channel messages use the channel's own timeline.
        let thread_root = event
            .message
            .thread_id
            .or_else(|| (!matches!(parent, MessageParent::Channel(_))).then_some(trigger_id));
        if let Some(root_id) = thread_root {
            let place = match parent {
                MessageParent::Channel(_) => "a channel thread",
                MessageParent::Document(_) => "a document discussion",
                MessageParent::Initiative(_) => "a project discussion",
                MessageParent::CrmCompany(_) => "a CRM company discussion",
                MessageParent::CrmContact(_) => "a CRM contact discussion",
                MessageParent::Call(_) => "a call chat",
            };
            let (intro, thread_instruction, marker) = match event.trigger {
                BotTrigger::Mention => (
                    format!("{mentioner} mentioned you (@macro) in {place}."),
                    MENTION_THREAD_INSTRUCTION,
                    MENTION_TRIGGER_MARKER,
                ),
                BotTrigger::Inferred => (
                    format!(
                        "{mentioner} replied in {place} you are part of. They did not \
                         @-mention you, but their message appears to be addressed to you."
                    ),
                    INFERRED_THREAD_INSTRUCTION,
                    INFERRED_TRIGGER_MARKER,
                ),
            };
            let _ = writeln!(prompt, "{intro}");
            let ThreadContext {
                lines: thread,
                ids: thread_ids,
                anchor,
            } = self.thread_lines(event, view, root_id).await?;
            match &anchor {
                Some(DiscussionAnchor::Mark(mark)) => {
                    let current = self.current_mark(parent, mark.mark_id).await;
                    append_anchor(&mut prompt, mark, current.as_ref());
                }
                Some(anchor) => append_document_anchor(&mut prompt, anchor),
                None => {}
            }
            append_block(&mut prompt, "thread", thread_instruction, marker, &thread);

            let background: Vec<PromptLine> = nearby
                .iter()
                .filter(|message| {
                    message.deleted_at.is_none()
                        && !thread_ids.contains(&message.id)
                        && message.thread_id != Some(root_id)
                })
                .filter_map(|message| {
                    Some(PromptLine {
                        sender: sender_label(message.sender_id.as_ref()),
                        content: trimmed_content(&message.content)?,
                        is_trigger: false,
                    })
                })
                .collect();
            append_block(
                &mut prompt,
                "channel_background",
                CHANNEL_BACKGROUND_INSTRUCTION,
                marker,
                &background,
            );
        } else {
            let _ = writeln!(prompt, "{mentioner} mentioned you (@macro) in a channel.");
            let mut lines: Vec<PromptLine> = nearby
                .iter()
                .filter(|message| message.deleted_at.is_none())
                .filter_map(|message| {
                    Some(PromptLine {
                        sender: sender_label(message.sender_id.as_ref()),
                        content: trimmed_content(&message.content)?,
                        is_trigger: message.id == trigger_id,
                    })
                })
                .collect();
            if !lines.iter().any(|line| line.is_trigger) {
                lines.push(trigger_line(event));
            }
            append_block(
                &mut prompt,
                "channel_context",
                CHANNEL_CONTEXT_INSTRUCTION,
                MENTION_TRIGGER_MARKER,
                &lines,
            );
        }

        prompt.push_str(&current_time_block(
            chrono::Utc::now(),
            time_zone.as_deref(),
        ));

        let _ = write!(prompt, "\nReply to {mentioner}.");
        Ok(prompt)
    }

    /// React to a Macro AI mention.
    #[tracing::instrument(skip(self, event), fields(parent = ?event.message.parent), err)]
    pub async fn handle(&self, event: &BotEvent) -> anyhow::Result<()> {
        let parent = &event.message.parent;

        // 1. Gather conversational context (before posting, so our own
        //    "thinking" message is not included). An unreadable or revoked
        //    conversation stops here: nothing is prompted from the event alone.
        let prompt = self.build_prompt(event).await?;

        let admission = self
            .admission
            .admit(&event.requesting_user, AiFeature::ChannelBot)
            .await;
        if let Err(error) = admission {
            tracing::info!(code = error.code(), "bot response admission rejected");
            if event.trigger == BotTrigger::Inferred {
                return Ok(());
            }
        }

        // Explicit requests get a visible rejection, not a thinking placeholder
        // or an error that could cause queued callers to redeliver the request.
        let (content, notification_policy) = match admission {
            Ok(()) => (
                THINKING_MESSAGE.to_string(),
                PostMessageNotificationPolicy::Silent,
            ),
            Err(error) => (
                format!("{} ({})", error, error.code()),
                PostMessageNotificationPolicy::Default,
            ),
        };

        // 2. Post under the requesting user's current capability.
        let access = self
            .access
            .bot_write(&event.requesting_user, parent)
            .await
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let thinking = self
            .messages
            .post(
                access,
                PostMessage {
                    id: None,
                    attribution: MessageAttribution::ActingUser,
                    notification_policy,
                    content,
                    thread_id: Some(event.reply_thread_id),
                    anchor: None,
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    nonce: None,
                },
            )
            .await?;
        if admission.is_err() {
            return Ok(());
        }
        let message_id = thinking.id;

        // 3. Run the agent loop to produce the reply.
        let reply = match self
            .responder
            .respond(event.requesting_user.as_ref(), prompt)
            .await
        {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) => EMPTY_RESPONSE_FALLBACK.to_string(),
            Err(err) => {
                tracing::error!(error=?err, "macro ai responder failed");
                ERROR_FALLBACK.to_string()
            }
        };

        // 4. Replace the "thinking" message with the answer. A NotFound here
        //    means a participant deleted the thinking message while the agent
        //    ran — treat that as the user not wanting a response.
        let access = self
            .access
            .bot_write(&event.requesting_user, parent)
            .await
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        match self
            .messages
            .patch(
                access,
                message_id,
                MessagePatch {
                    content: Some(reply),
                    notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                    ..Default::default()
                },
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(MessageError::NotFound) => {
                tracing::info!(%message_id, "thinking message was deleted; dropping bot response");
                Ok(())
            }
            Err(err) => Err(err.into()),
        }
    }
}

#[cfg(test)]
mod tests;
