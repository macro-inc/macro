//! Deprecated: the write path for callers that still set a task's Status by a
//! system option, by its constant id or its name (agent tools, the SDK and
//! REST, integrations, imports, "mark complete").
//!
//! `properties_outbound::status_facts::task_catalog_status_option` swaps such
//! an option for the task's own catalog option: its active copy
//! (`source_option_id`), else the first active option in display order with
//! the same group. Tasks still on the system catalog keep the option. A name
//! resolves through `status_facts::task_catalog_status_option_by_name` against
//! the catalog's own options first. Each use is counted by caller kind, without
//! user ids, so this path can be deleted once nothing calls it.

use std::sync::OnceLock;

use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use uuid::Uuid;

use crate::model::StatusOption;

/// Who sent a system Status option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyStatusCaller {
    /// A signed-in or link-editing person, through the app, SDK or REST.
    User,
    /// An agent acting as a bot.
    Agent,
    /// An integration such as GitHub pull request automation.
    Integration,
    /// A task import.
    Import,
    /// A service acting on its own behalf.
    Internal,
}

impl LegacyStatusCaller {
    /// The counter and span attribute value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Integration => "integration",
            Self::Import => "import",
            Self::Internal => "internal",
        }
    }
}

/// Whether `option_id` is one of the system catalog's Status options.
pub fn is_system_status_option(option_id: Uuid) -> bool {
    StatusOption::from_uuid(option_id).is_some()
        || option_id == StatusOption::BACKLOG_UUID
        || option_id == StatusOption::DUPLICATE_UUID
}

/// The span around one legacy write's catalog lookup, counting the call.
pub fn legacy_status_write_span(caller: LegacyStatusCaller) -> tracing::Span {
    static WRITES: OnceLock<Counter<u64>> = OnceLock::new();
    WRITES
        .get_or_init(|| {
            opentelemetry::global::meter("system_properties")
                .u64_counter("tasks.status.legacy_writes")
                .with_description("Task Status writes that named a system option, by caller kind")
                .build()
        })
        .add(1, &[KeyValue::new("caller", caller.as_str())]);
    tracing::info_span!(
        "tasks.status.legacy_write",
        legacy_status_caller = caller.as_str()
    )
}
