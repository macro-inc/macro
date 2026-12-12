//! The one place proto and `code_execution_environment_core` types meet. Domain
//! → proto is infallible (`From`); proto → domain validates (`TryFrom`) and
//! names the field it refuses.

use std::collections::BTreeSet;
use std::time::Duration;

use code_execution_environment_core::{
    CheckReport, CheckRequest, Diagnostic, Endpoints, ExceededLimit, ExecutionFailure, FailureCode,
    Finished, Frame, LogLevel, MethodAudit, ModuleLimits, Outcome, Priority, ProcessUsage, Program,
    RunContext, RunLimits, RunRequest, RunToken, SourceFile, Unattended,
};
use macro_rpc::convert::{ConversionError, enumeration, invalid};
use macro_rpc::{required, required_into};
use uuid::Uuid;

use crate::generated as proto;

#[cfg(test)]
pub(crate) mod test;

fn wide(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn narrow_usize(value: u64, field: &'static str) -> Result<usize, ConversionError> {
    usize::try_from(value).map_err(|_| invalid(field, format!("{value} is out of range")))
}

fn millis(value: Duration) -> u64 {
    u64::try_from(value.as_millis()).unwrap_or(u64::MAX)
}

fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|_| invalid(field, "not a UUID"))
}

fn optional_uuid(
    value: Option<String>,
    field: &'static str,
) -> Result<Option<Uuid>, ConversionError> {
    value.map(|value| uuid(&value, field)).transpose()
}

fn json(value: &str, field: &'static str) -> Result<serde_json::Value, ConversionError> {
    serde_json::from_str(value).map_err(|_| invalid(field, "not JSON"))
}

// Run: what the caller sends.

impl From<RunRequest> for proto::Start {
    fn from(request: RunRequest) -> Self {
        Self {
            run_id: request.run_id.to_string(),
            program: Some(request.program.into()),
            context: Some(request.context.into()),
            limits: Some(request.limits.into()),
        }
    }
}

impl TryFrom<proto::Start> for RunRequest {
    type Error = ConversionError;

    fn try_from(start: proto::Start) -> Result<Self, ConversionError> {
        Ok(Self {
            run_id: uuid(&start.run_id, "run_id")?,
            program: required_into!(start.program)?,
            context: required_into!(start.context)?,
            limits: required_into!(start.limits)?,
        })
    }
}

impl From<Program> for proto::Program {
    fn from(program: Program) -> Self {
        Self {
            source: program.source,
            module: program.module,
            approved_methods: program
                .approved_methods
                .map(|methods| proto::ApprovedMethods {
                    methods: methods.into_iter().collect(),
                }),
        }
    }
}

impl TryFrom<proto::Program> for Program {
    type Error = ConversionError;

    fn try_from(program: proto::Program) -> Result<Self, ConversionError> {
        if program.source.is_empty() {
            return Err(ConversionError::Missing { field: "source" });
        }
        Ok(Self {
            source: program.source,
            module: program.module,
            approved_methods: program
                .approved_methods
                .map(|approved| approved.methods.into_iter().collect()),
        })
    }
}

impl From<RunContext> for proto::Context {
    fn from(context: RunContext) -> Self {
        Self {
            token: context.token.expose().to_owned(),
            session_id: context.session_id.map(|id| id.to_string()),
            execution_id: context.execution_id.map(|id| id.to_string()),
            hosts: context.endpoints.hosts.into_iter().collect(),
            web_app_url: context.endpoints.web_app_url,
            unattended: context.unattended.map(Into::into),
        }
    }
}

impl TryFrom<proto::Context> for RunContext {
    type Error = ConversionError;

    fn try_from(context: proto::Context) -> Result<Self, ConversionError> {
        if context.token.is_empty() {
            return Err(ConversionError::Missing { field: "token" });
        }
        Ok(Self {
            token: RunToken::new(context.token),
            session_id: optional_uuid(context.session_id, "session_id")?,
            execution_id: optional_uuid(context.execution_id, "execution_id")?,
            endpoints: Endpoints {
                hosts: context.hosts.into_iter().collect(),
                web_app_url: context.web_app_url,
            },
            unattended: context.unattended.map(TryInto::try_into).transpose()?,
        })
    }
}

impl From<Unattended> for proto::Unattended {
    fn from(unattended: Unattended) -> Self {
        Self {
            arguments_json: serde_json::Value::Object(unattended.arguments).to_string(),
            dry_run: unattended.dry_run,
        }
    }
}

impl TryFrom<proto::Unattended> for Unattended {
    type Error = ConversionError;

    fn try_from(unattended: proto::Unattended) -> Result<Self, ConversionError> {
        let serde_json::Value::Object(arguments) =
            json(&unattended.arguments_json, "arguments_json")?
        else {
            return Err(invalid("arguments_json", "not a JSON object"));
        };
        Ok(Self {
            arguments,
            dry_run: unattended.dry_run,
        })
    }
}

impl From<RunLimits> for proto::Limits {
    fn from(limits: RunLimits) -> Self {
        Self {
            deadline_ms: millis(limits.deadline),
            max_frame_bytes: wide(limits.max_frame_bytes),
            max_output_bytes: wide(limits.max_output_bytes),
            max_result_bytes: wide(limits.max_result_bytes),
            max_calls_per_operation: limits.max_calls_per_operation,
            max_cpu_ms: limits.max_cpu.map(millis),
            priority: proto::Priority::from(limits.priority).into(),
            module: Some(limits.module.into()),
        }
    }
}

impl TryFrom<proto::Limits> for RunLimits {
    type Error = ConversionError;

    fn try_from(limits: proto::Limits) -> Result<Self, ConversionError> {
        if limits.deadline_ms == 0 {
            return Err(ConversionError::Missing {
                field: "deadline_ms",
            });
        }
        Ok(Self {
            deadline: Duration::from_millis(limits.deadline_ms),
            max_frame_bytes: narrow_usize(limits.max_frame_bytes, "max_frame_bytes")?,
            max_output_bytes: narrow_usize(limits.max_output_bytes, "max_output_bytes")?,
            max_result_bytes: narrow_usize(limits.max_result_bytes, "max_result_bytes")?,
            max_calls_per_operation: limits.max_calls_per_operation,
            max_cpu: limits.max_cpu_ms.map(Duration::from_millis),
            priority: enumeration(limits.priority, "priority", |priority| match priority {
                proto::Priority::Unspecified => None,
                proto::Priority::Attended => Some(Priority::Attended),
                proto::Priority::Background => Some(Priority::Background),
            })?,
            module: required_into!(limits.module)?,
        })
    }
}

impl From<Priority> for proto::Priority {
    fn from(priority: Priority) -> Self {
        match priority {
            Priority::Attended => Self::Attended,
            Priority::Background => Self::Background,
        }
    }
}

impl From<ModuleLimits> for proto::ModuleLimits {
    fn from(limits: ModuleLimits) -> Self {
        Self {
            max_value_bytes: wide(limits.max_value_bytes),
            max_calls: limits.max_calls,
            max_requests: limits.max_requests,
            max_response_bytes: limits.max_response_bytes,
            max_total_response_bytes: limits.max_total_response_bytes,
            request_timeout_ms: millis(limits.request_timeout),
        }
    }
}

impl TryFrom<proto::ModuleLimits> for ModuleLimits {
    type Error = ConversionError;

    fn try_from(limits: proto::ModuleLimits) -> Result<Self, ConversionError> {
        Ok(Self {
            max_value_bytes: narrow_usize(limits.max_value_bytes, "max_value_bytes")?,
            max_calls: limits.max_calls,
            max_requests: limits.max_requests,
            max_response_bytes: limits.max_response_bytes,
            max_total_response_bytes: limits.max_total_response_bytes,
            request_timeout: Duration::from_millis(limits.request_timeout_ms),
        })
    }
}

// Run: what the service streams back.

impl From<Frame> for proto::RunFrame {
    fn from(frame: Frame) -> Self {
        let frame = match frame {
            Frame::Log { level, message } => proto::run_frame::Frame::Log(proto::Log {
                level: proto::LogLevel::from(level).into(),
                message,
            }),
            Frame::Progress { value } => proto::run_frame::Frame::Progress(proto::Progress {
                value_json: value.to_string(),
            }),
            Frame::Finished(finished) => proto::run_frame::Frame::Finished(finished.into()),
        };
        Self { frame: Some(frame) }
    }
}

impl TryFrom<proto::RunFrame> for Frame {
    type Error = ConversionError;

    fn try_from(frame: proto::RunFrame) -> Result<Self, ConversionError> {
        Ok(match required!(frame.frame)? {
            proto::run_frame::Frame::Log(log) => Self::Log {
                level: enumeration(log.level, "level", |level| match level {
                    proto::LogLevel::Unspecified => None,
                    proto::LogLevel::Debug => Some(LogLevel::Debug),
                    proto::LogLevel::Info => Some(LogLevel::Info),
                    proto::LogLevel::Warn => Some(LogLevel::Warn),
                    proto::LogLevel::Error => Some(LogLevel::Error),
                })?,
                message: log.message,
            },
            proto::run_frame::Frame::Progress(progress) => Self::Progress {
                value: json(&progress.value_json, "value_json")?,
            },
            proto::run_frame::Frame::Finished(finished) => Self::Finished(finished.try_into()?),
        })
    }
}

impl From<LogLevel> for proto::LogLevel {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Debug => Self::Debug,
            LogLevel::Info => Self::Info,
            LogLevel::Warn => Self::Warn,
            LogLevel::Error => Self::Error,
        }
    }
}

impl From<Finished> for proto::Finished {
    fn from(finished: Finished) -> Self {
        let outcome = match finished.outcome {
            Outcome::Succeeded { value } => proto::finished::Outcome::Succeeded(proto::Succeeded {
                value_json: value.to_string(),
            }),
            Outcome::Failed { error } => proto::finished::Outcome::Failed(proto::Failure {
                code: proto::FailureCode::from(error.code).into(),
                message: error.message,
                exceeded: error.exceeded.map(|limit| proto::ExceededLimit {
                    limit: Some(match limit {
                        ExceededLimit::Memory { heap_mib } => {
                            proto::exceeded_limit::Limit::Memory(proto::MemoryLimit { heap_mib })
                        }
                    }),
                }),
            }),
            Outcome::Cancelled => proto::finished::Outcome::Cancelled(proto::Cancelled {}),
            Outcome::TimedOut => proto::finished::Outcome::TimedOut(proto::TimedOut {}),
        };
        Self {
            outcome: Some(outcome),
            audit: finished.audit.map(Into::into),
            usage: finished.usage.map(Into::into),
            result_summarized_from_bytes: finished.result_summarized_from_bytes.map(wide),
        }
    }
}

impl TryFrom<proto::Finished> for Finished {
    type Error = ConversionError;

    fn try_from(finished: proto::Finished) -> Result<Self, ConversionError> {
        let outcome = match required!(finished.outcome)? {
            proto::finished::Outcome::Succeeded(succeeded) => Outcome::Succeeded {
                value: json(&succeeded.value_json, "value_json")?,
            },
            proto::finished::Outcome::Failed(failure) => Outcome::Failed {
                error: ExecutionFailure {
                    exceeded: failure
                        .exceeded
                        .map(|exceeded| match required!(exceeded.limit)? {
                            proto::exceeded_limit::Limit::Memory(memory) => {
                                Ok::<_, ConversionError>(ExceededLimit::Memory {
                                    heap_mib: memory.heap_mib,
                                })
                            }
                        })
                        .transpose()?,
                    ..ExecutionFailure::new(
                        enumeration(failure.code, "code", |code| match code {
                            proto::FailureCode::Unspecified => None,
                            proto::FailureCode::Compile => Some(FailureCode::Compile),
                            proto::FailureCode::Runtime => Some(FailureCode::Runtime),
                            proto::FailureCode::Protocol => Some(FailureCode::Protocol),
                            proto::FailureCode::Limit => Some(FailureCode::Limit),
                            proto::FailureCode::Internal => Some(FailureCode::Internal),
                        })?,
                        failure.message,
                    )
                },
            },
            proto::finished::Outcome::Cancelled(proto::Cancelled {}) => Outcome::Cancelled,
            proto::finished::Outcome::TimedOut(proto::TimedOut {}) => Outcome::TimedOut,
        };
        Ok(Self {
            outcome,
            audit: finished.audit.map(Into::into),
            usage: finished.usage.map(Into::into),
            result_summarized_from_bytes: finished
                .result_summarized_from_bytes
                .map(|bytes| narrow_usize(bytes, "result_summarized_from_bytes"))
                .transpose()?,
        })
    }
}

impl From<FailureCode> for proto::FailureCode {
    fn from(code: FailureCode) -> Self {
        match code {
            FailureCode::Compile => Self::Compile,
            FailureCode::Runtime => Self::Runtime,
            FailureCode::Protocol => Self::Protocol,
            FailureCode::Limit => Self::Limit,
            FailureCode::Internal => Self::Internal,
        }
    }
}

impl From<MethodAudit> for proto::Audit {
    fn from(audit: MethodAudit) -> Self {
        Self {
            called: audit.called.into_iter().collect(),
            unapproved: audit.unapproved.into_iter().collect(),
            unwatched: audit.unwatched.into_iter().collect(),
            truncated: audit.truncated,
        }
    }
}

impl From<proto::Audit> for MethodAudit {
    fn from(audit: proto::Audit) -> Self {
        Self {
            called: audit.called.into_iter().collect::<BTreeSet<_>>(),
            unapproved: audit.unapproved.into_iter().collect(),
            unwatched: audit.unwatched.into_iter().collect(),
            truncated: audit.truncated,
        }
    }
}

impl From<ProcessUsage> for proto::Usage {
    fn from(usage: ProcessUsage) -> Self {
        Self {
            exit_code: usage.exit_code,
            signal: usage.signal,
            wall_ms: usage.wall_ms,
            cpu_ms: usage.cpu_ms,
            peak_memory_bytes: usage.peak_memory_bytes,
            killed: usage.killed,
            warm: usage.warm,
        }
    }
}

impl From<proto::Usage> for ProcessUsage {
    fn from(usage: proto::Usage) -> Self {
        Self {
            exit_code: usage.exit_code,
            signal: usage.signal,
            wall_ms: usage.wall_ms,
            cpu_ms: usage.cpu_ms,
            peak_memory_bytes: usage.peak_memory_bytes,
            killed: usage.killed,
            warm: usage.warm,
        }
    }
}

// Check.

impl From<CheckRequest> for proto::CheckRequest {
    fn from(request: CheckRequest) -> Self {
        Self {
            files: request
                .files
                .into_iter()
                .map(|file| proto::SourceFile {
                    name: file.name,
                    source: file.source,
                })
                .collect(),
            declarations: request.declarations,
            imports: request.imports.into_iter().collect(),
        }
    }
}

impl TryFrom<proto::CheckRequest> for CheckRequest {
    type Error = ConversionError;

    fn try_from(request: proto::CheckRequest) -> Result<Self, ConversionError> {
        if request.files.is_empty() {
            return Err(ConversionError::Missing { field: "files" });
        }
        if request.files.iter().any(|file| file.name.is_empty()) {
            return Err(ConversionError::Missing { field: "name" });
        }
        Ok(Self {
            files: request
                .files
                .into_iter()
                .map(|file| SourceFile {
                    name: file.name,
                    source: file.source,
                })
                .collect(),
            declarations: request.declarations,
            imports: request.imports.into_iter().collect(),
        })
    }
}

impl From<CheckReport> for proto::CheckResponse {
    fn from(report: CheckReport) -> Self {
        Self {
            diagnostics: report
                .diagnostics
                .into_iter()
                .map(|diagnostic| proto::Diagnostic {
                    file: diagnostic.file,
                    message: diagnostic.message,
                })
                .collect(),
            fingerprint: report.fingerprint,
        }
    }
}

impl TryFrom<proto::CheckResponse> for CheckReport {
    type Error = ConversionError;

    fn try_from(response: proto::CheckResponse) -> Result<Self, ConversionError> {
        if response.fingerprint.is_empty() {
            return Err(ConversionError::Missing {
                field: "fingerprint",
            });
        }
        Ok(Self {
            diagnostics: response
                .diagnostics
                .into_iter()
                .map(|diagnostic| Diagnostic {
                    file: diagnostic.file,
                    message: diagnostic.message,
                })
                .collect(),
            fingerprint: response.fingerprint,
        })
    }
}
