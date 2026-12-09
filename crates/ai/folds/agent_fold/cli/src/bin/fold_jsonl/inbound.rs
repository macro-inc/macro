//! CLI grammar, exit-code mapping, and terminal/JSON rendering.

#[cfg(test)]
mod test;

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use agent_fold_core::model::{
    AnsweredField, AnsweredValue, Author, Control, ControlOutcome, ElicitationOutcome,
    ElicitationPropertySchema, ElicitationRequest, ElicitationSchema, FoldedMessage, MessagePart,
    PermissionOption, PermissionOutcome, PlanEntryStatus, SessionMetadata, StopReason, ToolDetail,
    ToolStatus, ToolUseId,
};
use clap::Parser;
use serde::Serialize;

use crate::core::{FoldStats, FoldedRecording};

/// Fold a recorded agent session into messages and print them.
#[derive(Debug, Parser)]
#[command(
    name = "fold_jsonl",
    about = "Fold a recorded agent session into messages and print them"
)]
pub(crate) struct Cli {
    /// Path to a session recording, e.g. ~/.agent_runtime_sessions/<id>.jsonl
    pub(crate) recording: PathBuf,

    /// Print the folded messages, metadata, and stats as a single JSON document.
    #[arg(long)]
    pub(crate) json: bool,
}

/// Process exit status for `fold_jsonl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The recording was folded and written to stdout.
    Success,
    /// Reading, parsing, folding, or writing the output failed.
    Failed,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
        }
    }
}

/// Why rendering or writing command output failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum OutputError {
    /// Serializing the `--json` payload failed.
    #[error("failed to serialize JSON output")]
    Serialize(#[from] serde_json::Error),
    /// Writing or flushing stdout failed.
    #[error("failed to write output")]
    Io(#[from] io::Error),
}

/// Documented `--json` output for one folded session recording.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonOutput<'a> {
    messages: &'a [FoldedMessage],
    metadata: &'a SessionMetadata,
    stats: JsonStats,
}

/// Fold counts and elapsed duration in microseconds for `--json` output.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonStats {
    acp_messages: usize,
    folded_messages: usize,
    fold_time_micros: u64,
}

impl<'a> From<&'a FoldedRecording> for JsonOutput<'a> {
    fn from(recording: &'a FoldedRecording) -> Self {
        Self {
            messages: &recording.messages,
            metadata: &recording.metadata,
            stats: JsonStats::from(&recording.stats),
        }
    }
}

impl From<&FoldStats> for JsonStats {
    fn from(stats: &FoldStats) -> Self {
        Self {
            acp_messages: stats.acp_messages,
            folded_messages: stats.folded_messages,
            fold_time_micros: u64::try_from(stats.fold_time.as_micros()).unwrap_or(u64::MAX),
        }
    }
}

/// Write the folded recording to `output` as terminal text or a single
/// newline-terminated JSON document.
pub(crate) fn write_output(
    mut output: impl io::Write,
    json: bool,
    recording: &FoldedRecording,
) -> Result<(), OutputError> {
    if json {
        let payload = serde_json::to_string(&JsonOutput::from(recording))?;
        writeln!(output, "{payload}")?;
    } else {
        write!(output, "{}", render_human(recording))?;
    }
    output.flush()?;
    Ok(())
}

/// Write a load or fold failure and its cause chain to `stderr`.
pub(crate) fn write_load_error(
    stderr: &mut impl io::Write,
    path: &Path,
    error: &dyn std::error::Error,
) {
    write_error_chain(stderr, &format!("cannot load {}", path.display()), error);
}

/// Write an output rendering failure and its cause chain to `stderr`.
pub(crate) fn write_output_error(stderr: &mut impl io::Write, error: &dyn std::error::Error) {
    write_error_chain(stderr, "cannot write output", error);
}

fn write_error_chain(stderr: &mut impl io::Write, context: &str, error: &dyn std::error::Error) {
    let _ = write!(stderr, "error: {context}: {error}");
    let mut cause = error.source();
    while let Some(source) = cause {
        let _ = write!(stderr, ": {source}");
        cause = source.source();
    }
    let _ = writeln!(stderr);
}

/// Render a folded recording as terminal text: every message, then metadata and stats.
pub(crate) fn render_human(recording: &FoldedRecording) -> String {
    let mut out = String::new();
    for message in &recording.messages {
        out.push_str(&render_message(message));
    }

    let metadata = &recording.metadata;
    let _ = writeln!(out, "── metadata ──");
    let _ = writeln!(out, "harness:  {:?}", metadata.harness);
    let _ = writeln!(
        out,
        "model:    {}",
        metadata.model.as_deref().unwrap_or("-")
    );
    let _ = writeln!(
        out,
        "title:    {}",
        metadata.title.as_deref().unwrap_or("-")
    );
    let _ = writeln!(
        out,
        "models:   {}",
        metadata
            .supported_models
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(out, "commands: {}", metadata.available_commands.len());

    let stats = &recording.stats;
    let _ = writeln!(out, "── stats ──");
    let _ = writeln!(out, "acp messages:    {}", stats.acp_messages);
    let _ = writeln!(out, "folded messages: {}", stats.folded_messages);
    let _ = writeln!(out, "fold time:       {:?}", stats.fold_time);
    out
}

/// One message as terminal text: a header line, then its parts in order.
fn render_message(message: &FoldedMessage) -> String {
    let mut out = String::new();
    let author = match &message.author {
        Author::User { user_id: Some(id) } => format!("user {id}"),
        Author::User { user_id: None } => "user".to_owned(),
        Author::Agent => "agent".to_owned(),
    };
    let stop = message
        .stop
        .as_ref()
        .map(|stop| format!(" · {}", render_stop(stop)))
        .unwrap_or_default();
    let _ = writeln!(out, "── turn {} · {author}{stop} ──", message.id.0);
    for part in message.parts.iter() {
        out.push_str(&render_part(part));
        out.push('\n');
    }
    out
}

/// One part as terminal text.
fn render_part(part: &MessagePart) -> String {
    let mut out = String::new();
    match part {
        MessagePart::Text { text } => {
            let _ = writeln!(out, "{}", text.trim_end());
        }
        MessagePart::Attachment {
            uri,
            name,
            mime_type,
            ..
        } => {
            let _ = writeln!(
                out,
                "[attachment] {name} ({}) {uri}",
                mime_type.as_deref().unwrap_or("unknown type")
            );
        }
        MessagePart::Thought { text } => {
            let _ = writeln!(out, "[thought]\n{}", indent(text.trim_end()));
        }
        MessagePart::ToolUse {
            name,
            status,
            detail,
            ..
        } => out.push_str(&render_tool(name.display(), *status, detail)),
        MessagePart::Permission {
            tool_call,
            options,
            outcome,
            ..
        } => out.push_str(&render_permission(tool_call, options, outcome)),
        MessagePart::ToolApproval {
            server_name,
            tool_name,
            requested_by,
            status,
            resolved_by,
            ..
        } => {
            let _ = writeln!(
                out,
                "[tool approval] {server_name} {tool_name} for {}: {}{}",
                requested_by.as_deref().unwrap_or("a bot"),
                status.as_str(),
                resolved_by
                    .as_deref()
                    .map(|by| format!(" by {by}"))
                    .unwrap_or_default()
            );
        }
        MessagePart::TaskNotification {
            status,
            summary,
            event,
        } => {
            let _ = writeln!(
                out,
                "[task {}] {summary}{}",
                status.map_or("event", |status| status.into()),
                event
                    .as_deref()
                    .map(|event| format!(": {event}"))
                    .unwrap_or_default()
            );
        }
        MessagePart::Control { control, outcome } => {
            let label = match control {
                Control::SetModel { model } => format!("model changed to {model}"),
                Control::SetConfigOption { config_id, value } => {
                    format!("{config_id} changed to {value}")
                }
                Control::Compact => "context compacted".to_owned(),
                Control::Stop => "stop requested".to_owned(),
            };
            let disposition = match outcome {
                ControlOutcome::Pending => " (pending)",
                ControlOutcome::Accepted => "",
                ControlOutcome::Rejected { .. } => " (rejected)",
            };
            let _ = writeln!(out, "[{label}{disposition}]");
        }
        MessagePart::Plan { entries } => {
            let _ = writeln!(out, "[plan]");
            for entry in entries {
                let mark = match entry.status {
                    PlanEntryStatus::Pending => " ",
                    PlanEntryStatus::InProgress => "~",
                    PlanEntryStatus::Completed => "x",
                };
                let _ = writeln!(out, "{}", indent(&format!("[{mark}] {}", entry.content)));
            }
        }
        MessagePart::Elicitation {
            message: question,
            request,
            outcome,
            reported,
            ..
        } => out.push_str(&render_elicitation(
            question,
            request,
            outcome,
            reported.as_deref(),
        )),
    }
    out
}

/// A question: `[question · outcome]`, the message, then each field or the URL.
fn render_elicitation(
    question: &str,
    request: &ElicitationRequest,
    outcome: &ElicitationOutcome,
    reported: Option<&[AnsweredField]>,
) -> String {
    let mut out = String::new();
    let state = match outcome {
        ElicitationOutcome::Pending => "pending".to_owned(),
        ElicitationOutcome::Accepted { answers } if answers.is_empty() => "accepted".to_owned(),
        ElicitationOutcome::Accepted { answers } => format!("accepted {}", render_answers(answers)),
        ElicitationOutcome::Declined => "declined".to_owned(),
        ElicitationOutcome::Cancelled => "cancelled".to_owned(),
        ElicitationOutcome::Completed => "completed".to_owned(),
        ElicitationOutcome::Errored { message } => format!("error: {message}"),
        ElicitationOutcome::Unrecognized => "unrecognized".to_owned(),
    };
    let _ = writeln!(out, "[question · {state}]");
    let _ = writeln!(out, "{}", indent(question.trim_end()));
    match request {
        ElicitationRequest::UserTool {
            tool,
            draft,
            schema,
        } => {
            let _ = writeln!(out, "{}", indent(&format!("review {tool}: {draft}")));
            render_form_fields(&mut out, schema);
        }
        ElicitationRequest::Form { schema } => render_form_fields(&mut out, schema),
        ElicitationRequest::Url { url, .. } => {
            let _ = writeln!(out, "{}", indent(&format!("open {url}")));
        }
        ElicitationRequest::Unrecognized { mode, .. } => {
            let _ = writeln!(out, "{}", indent(&format!("unrecognized mode {mode}")));
        }
    }
    if let Some(reported) = reported {
        let _ = writeln!(
            out,
            "{}",
            indent(&format!("agent read: {}", render_answers(reported)))
        );
    }
    out
}

/// Answers as `label=value`, comma separated.
fn render_answers(answers: &[AnsweredField]) -> String {
    answers
        .iter()
        .map(|answer| {
            let value = match &answer.value {
                AnsweredValue::Text { text } | AnsweredValue::Custom { text } => text.clone(),
                AnsweredValue::Number { text } => text.clone(),
                AnsweredValue::Boolean { checked } => checked.to_string(),
                AnsweredValue::Choice { choice } => choice.value.clone(),
                AnsweredValue::Choices { choices } => choices
                    .iter()
                    .map(|choice| choice.value.as_str())
                    .collect::<Vec<_>>()
                    .join("+"),
                AnsweredValue::Unrecognized { raw } => raw.to_string(),
            };
            format!("{}={value}", answer.label)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One line per form field: `label* (shape)`.
fn render_form_fields(out: &mut String, schema: &ElicitationSchema) {
    for property in &schema.properties {
        let label = property.title.as_deref().unwrap_or(&property.name);
        let required = if schema.required.contains(&property.name) {
            "*"
        } else {
            ""
        };
        let shape = match &property.schema {
            ElicitationPropertySchema::String {
                options,
                custom_field,
                ..
            } if !options.is_empty() => {
                let choices: Vec<&str> = options
                    .iter()
                    .map(|option| option.title.as_deref().unwrap_or(&option.value))
                    .collect();
                let other = if custom_field.is_some() {
                    " | other…"
                } else {
                    ""
                };
                format!("select: {}{other}", choices.join(" | "))
            }
            ElicitationPropertySchema::String { .. } => "text".to_owned(),
            ElicitationPropertySchema::Number { .. } => "number".to_owned(),
            ElicitationPropertySchema::Integer { .. } => "integer".to_owned(),
            ElicitationPropertySchema::Boolean { .. } => "boolean".to_owned(),
            ElicitationPropertySchema::MultiSelect {
                options,
                custom_field,
                ..
            } => {
                let choices: Vec<&str> = options
                    .iter()
                    .map(|option| option.title.as_deref().unwrap_or(&option.value))
                    .collect();
                let other = if custom_field.is_some() {
                    " | other…"
                } else {
                    ""
                };
                format!("multi-select: {}{other}", choices.join(" | "))
            }
            ElicitationPropertySchema::Unrecognized { type_name, .. } => {
                format!("unrecognized type {type_name}")
            }
        };
        let _ = writeln!(out, "{}", indent(&format!("{label}{required} ({shape})")));
    }
}

/// A tool call: `[label · status]` then whatever detail the fold recovered.
fn render_tool(label: &str, status: ToolStatus, detail: &ToolDetail) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[{label} · {status}]");
    match detail {
        ToolDetail::Terminal {
            command,
            output,
            exit_code,
        } => {
            if let Some(command) = command {
                let _ = writeln!(out, "{}", indent(&format!("$ {}", command.trim_end())));
            }
            if let Some(output) = output {
                let _ = writeln!(out, "{}", indent(output.as_str().trim_end()));
            }
            if let Some(exit_code) = exit_code {
                let _ = writeln!(out, "{}", indent(&format!("(exit {exit_code})")));
            }
        }
        ToolDetail::Edit { diffs } => {
            for diff in diffs {
                let new_lines = diff.new_text.lines().count();
                let change = match &diff.old_text {
                    Some(old_text) => {
                        format!("{} → {new_lines} lines", old_text.lines().count())
                    }
                    None => format!("new file, {new_lines} lines"),
                };
                let _ = writeln!(
                    out,
                    "{}",
                    indent(&format!("{} ({change})", diff.path.display()))
                );
            }
        }
        ToolDetail::Read { paths } | ToolDetail::Delete { paths } | ToolDetail::Move { paths } => {
            for path in paths {
                let _ = writeln!(out, "{}", indent(&path.display().to_string()));
            }
        }
        ToolDetail::Search { paths, output } => {
            for path in paths {
                let _ = writeln!(out, "{}", indent(&path.display().to_string()));
            }
            if let Some(output) = output {
                let _ = writeln!(out, "{}", indent(output.trim_end()));
            }
        }
        ToolDetail::Fetch { output } | ToolDetail::Think { output } => {
            if let Some(output) = output {
                let _ = writeln!(out, "{}", indent(output.trim_end()));
            }
        }
        ToolDetail::Other {
            kind,
            output,
            input,
            result,
            error,
        } => {
            let _ = writeln!(out, "{}", indent(&format!("kind: {kind}")));
            if let Some(input) = input {
                let _ = writeln!(out, "{}", indent(&format!("input: {}", pretty(input))));
            }
            if let Some(result) = result {
                let _ = writeln!(out, "{}", indent(&format!("result: {}", pretty(result))));
            } else if let Some(output) = output {
                let _ = writeln!(out, "{}", indent(output.trim_end()));
            }
            if let Some(error) = error {
                let _ = writeln!(out, "{}", indent(&format!("error: {error}")));
            }
        }
        ToolDetail::Macro {
            input,
            output,
            error,
        } => {
            let _ = writeln!(out, "{}", indent(&format!("input: {}", pretty(input))));
            if let Some(output) = output {
                let _ = writeln!(out, "{}", indent(&format!("output: {}", pretty(output))));
            }
            if let Some(error) = error {
                let _ = writeln!(out, "{}", indent(&format!("error: {error}")));
            }
        }
        ToolDetail::View { view, error } => {
            if let Some(view) = view {
                let _ = writeln!(out, "{}", indent(&format!("view: {view:?}")));
            }
            if let Some(error) = error {
                let _ = writeln!(out, "{}", indent(&format!("error: {error}")));
            }
        }
        ToolDetail::UserTool { input, outcome } => {
            let _ = writeln!(out, "{}", indent(&format!("draft: {}", pretty(input))));
            let _ = writeln!(out, "{}", indent(&format!("outcome: {outcome:?}")));
        }
        ToolDetail::Subagent {
            title,
            agent_type,
            description,
            prompt,
            background,
            children,
            result,
        } => {
            let mut head = vec![format!("title: {title}")];
            if let Some(agent_type) = agent_type {
                head.push(format!("type: {agent_type}"));
            }
            if let Some(description) = description {
                head.push(format!("description: {description}"));
            }
            if *background {
                head.push("background".to_owned());
            }
            let _ = writeln!(out, "{}", indent(&head.join(" · ")));
            if let Some(prompt) = prompt {
                let _ = writeln!(out, "{}", indent(&format!("> {}", prompt.trim_end())));
            }
            for child in children {
                let _ = writeln!(out, "{}", indent(render_part(child).trim_end()));
            }
            if let Some(result) = result {
                if let Some(text) = &result.text {
                    let _ = writeln!(out, "{}", indent(&format!("result: {}", text.trim_end())));
                }
                if let Some(error) = &result.error {
                    let _ = writeln!(out, "{}", indent(&format!("error: {error}")));
                }
                let mut facts = Vec::new();
                if let Some(model) = &result.model {
                    facts.push(model.clone());
                }
                if let Some(tool_uses) = result.tool_uses {
                    facts.push(format!("{tool_uses} tool uses"));
                }
                if let Some(ms) = result.duration_ms {
                    facts.push(format!("{ms}ms"));
                }
                if let Some(tokens) = result.tokens {
                    facts.push(format!("{tokens} tokens"));
                }
                if !facts.is_empty() {
                    let _ = writeln!(out, "{}", indent(&facts.join(" · ")));
                }
            }
        }
    }
    out
}

/// JSON, pretty-printed, or its compact form if that somehow fails.
fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// A permission request: what was asked, what was offered, what was chosen.
fn render_permission(
    tool_call: &ToolUseId,
    options: &[PermissionOption],
    outcome: &PermissionOutcome,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[permission · for {}]", tool_call.0);
    for option in options {
        let _ = writeln!(
            out,
            "{}",
            indent(&format!("- {} ({:?})", option.name, option.kind))
        );
    }
    let outcome = match outcome {
        PermissionOutcome::Selected { option_id } => {
            let name = options
                .iter()
                .find(|option| option.id == *option_id)
                .map_or(option_id.as_str(), |option| option.name.as_str());
            format!("chose: {name}")
        }
        PermissionOutcome::Cancelled => "cancelled".to_owned(),
        PermissionOutcome::Pending => "pending".to_owned(),
        PermissionOutcome::Errored => "errored".to_owned(),
        PermissionOutcome::Unrecognized => "unrecognized".to_owned(),
    };
    let _ = writeln!(out, "{}", indent(&format!("→ {outcome}")));
    out
}

fn render_stop(stop: &StopReason) -> String {
    match stop {
        StopReason::EndTurn => "end of turn".to_owned(),
        StopReason::MaxTokens => "hit max tokens".to_owned(),
        StopReason::MaxTurnRequests => "hit max turn requests".to_owned(),
        StopReason::Refusal => "refused".to_owned(),
        StopReason::Cancelled => "cancelled".to_owned(),
        StopReason::Other { reason } => format!("stopped: {reason}"),
        StopReason::Failed { message, .. } => format!("failed: {message}"),
    }
}

fn indent(text: &str) -> String {
    text.lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}
