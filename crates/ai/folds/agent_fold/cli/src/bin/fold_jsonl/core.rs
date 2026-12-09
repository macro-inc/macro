//! Pure JSONL recording parsing, in-memory [`LogRepo`], and folding logic.

#[cfg(test)]
mod test;

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use agent_fold_core::fold::FoldMachineImpl;
use agent_fold_core::log::{AgentSessionId, AgentSessionLog, Message};
use agent_fold_core::model::{FoldedMessage, SessionMetadata};
use agent_fold_core::ports::{FoldMachine, LogRepo};
use agent_runtime_protocol_core::schema::v0::ToServerMessage;
use serde::Deserialize;

/// Driven port for reading raw JSONL recording text from a path.
pub(crate) trait RecordingReader {
    /// Read the recording at `path` as UTF-8 text.
    fn read_to_string(&self, path: &Path) -> Result<String, io::Error>;
}

/// Why a recording failed to load or fold.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RecordingError {
    /// The file could not be read.
    #[error("failed to read recording")]
    Io(#[from] io::Error),
    /// A line was not a well-formed recorded frame.
    #[error("line {line} is not a recorded frame")]
    Frame {
        /// The offending line, 1-based.
        line: usize,
        /// What failed to parse.
        #[source]
        source: serde_json::Error,
    },
    /// Reading the log through the repository port failed.
    #[error("failed to read session log: {0}")]
    Repo(rootcause::Report),
}

/// A [`LogRepo`] over a session recording parsed from JSONL text.
///
/// Recordings (as written to `~/.agent_runtime_sessions`) are one JSON
/// object per line: `{"direction": "to_server" | "to_runtime" | "notification",
/// "content": <frame>}`. A file holds exactly one session, and the recording
/// does not carry the session's id, so a fresh [`AgentSessionId`] is minted at
/// parse time. The text is parsed eagerly in [`JsonlRecording::parse`]; the
/// port method answers from memory.
#[derive(Debug)]
pub(crate) struct JsonlRecording {
    session: AgentSessionId,
    entries: VecDeque<AgentSessionLog>,
}

/// One line of a recording, as the recorder writes it.
#[derive(Deserialize)]
struct RecordedLine {
    direction: Direction,
    content: serde_json::Value,
}

/// Which way the recorded frame was travelling.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    ToServer,
    ToRuntime,
    Notification,
}

impl JsonlRecording {
    /// Parse a JSONL recording, minting a fresh session id for it.
    ///
    /// Blank lines are skipped; anything else must parse as a recorded frame.
    pub(crate) fn parse(jsonl: &str) -> Result<Self, RecordingError> {
        let session = AgentSessionId::new();
        let entries = jsonl
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(index, line)| parse_line(session, index + 1, line))
            .collect::<Result<_, _>>()?;
        Ok(Self { session, entries })
    }

    /// The minted session id owning this recording's log entries.
    pub(crate) fn session(&self) -> AgentSessionId {
        self.session
    }

    /// How many ACP messages the recording holds, lifecycle events excluded.
    pub(crate) fn acp_messages(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| match &entry.content {
                Message::Notification(_) | Message::ToRuntime(_) => true,
                Message::ToServer(message) => matches!(message, ToServerMessage::Acp(_)),
            })
            .count()
    }
}

impl LogRepo for JsonlRecording {
    async fn list_by_session(
        &self,
        session: AgentSessionId,
    ) -> Result<VecDeque<AgentSessionLog>, rootcause::Report> {
        Ok(if session == self.session {
            self.entries.clone()
        } else {
            VecDeque::new()
        })
    }
}

/// Fold counts and timing for one recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoldStats {
    pub(crate) acp_messages: usize,
    pub(crate) folded_messages: usize,
    pub(crate) fold_time: Duration,
}

/// The complete result of folding a single recorded session.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FoldedRecording {
    pub(crate) messages: Vec<FoldedMessage>,
    pub(crate) metadata: SessionMetadata,
    pub(crate) stats: FoldStats,
}

/// Read, parse, and fold a recording through `reader`.
pub(crate) async fn load_and_fold(
    reader: &impl RecordingReader,
    path: &Path,
) -> Result<FoldedRecording, RecordingError> {
    let jsonl = reader.read_to_string(path)?;
    let recording = JsonlRecording::parse(&jsonl)?;
    fold_recording(&recording).await
}

/// Read entries from `recording` through [`LogRepo`] and fold them with
/// [`FoldMachineImpl`].
pub(crate) async fn fold_recording(
    recording: &JsonlRecording,
) -> Result<FoldedRecording, RecordingError> {
    let acp_messages = recording.acp_messages();
    let log = recording
        .list_by_session(recording.session())
        .await
        .map_err(RecordingError::Repo)?;

    let started = Instant::now();
    let mut machine = FoldMachineImpl::new();
    for entry in log {
        let _ = machine.push(entry);
    }
    let fold_time = started.elapsed();
    let metadata = machine.metadata().clone();
    let messages = machine.into_messages();
    let stats = FoldStats {
        acp_messages,
        folded_messages: messages.len(),
        fold_time,
    };

    Ok(FoldedRecording {
        messages,
        metadata,
        stats,
    })
}

/// Parse one recorded line into a log row for the given session.
fn parse_line(
    session: AgentSessionId,
    line_number: usize,
    line: &str,
) -> Result<AgentSessionLog, RecordingError> {
    let frame = |source| RecordingError::Frame {
        line: line_number,
        source,
    };
    let recorded: RecordedLine = serde_json::from_str(line).map_err(frame)?;
    let content = match recorded.direction {
        Direction::ToServer => {
            Message::ToServer(serde_json::from_value(recorded.content).map_err(frame)?)
        }
        Direction::Notification => {
            Message::Notification(serde_json::from_value(recorded.content).map_err(frame)?)
        }
        Direction::ToRuntime => {
            Message::ToRuntime(serde_json::from_value(recorded.content).map_err(frame)?)
        }
    };
    Ok(AgentSessionLog {
        agent_session_id: session,
        user_id: None,
        content,
        logged_at: None,
    })
}
