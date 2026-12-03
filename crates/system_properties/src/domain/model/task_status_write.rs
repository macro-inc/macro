//! Operation-scoped availability for assigning rollout-gated task statuses.

use serde_json::Value;
use uuid::Uuid;

use super::{StatusOption, SystemPropertyError, SystemPropertyKey};

/// A stable rollout decision carried through a copy's exact source snapshot.
#[derive(Debug, Clone, Copy, Default)]
pub struct TaskStatusWritePermit {
    backlog_enabled: bool,
}

impl TaskStatusWritePermit {
    pub(crate) fn new(backlog_enabled: bool) -> Self {
        Self { backlog_enabled }
    }

    /// Reject a disabled Backlog assignment without changing other status behavior.
    pub fn validate_status(self, status: StatusOption) -> Result<(), SystemPropertyError> {
        if status == StatusOption::Backlog && !self.backlog_enabled {
            return Err(SystemPropertyError::Validation(
                "Backlog is not available".into(),
            ));
        }
        Ok(())
    }

    /// Check the exact stored value that a copy will persist, preserving legacy values.
    pub fn validate_copy_value(
        self,
        definition_id: Uuid,
        value: &Value,
    ) -> Result<(), SystemPropertyError> {
        if self.backlog_enabled || definition_id != SystemPropertyKey::STATUS_UUID {
            return Ok(());
        }
        let contains_backlog = value
            .get("value")
            .and_then(Value::as_array)
            .is_some_and(|ids| {
                ids.iter().any(|id| {
                    id.as_str().and_then(|id| Uuid::parse_str(id).ok())
                        == Some(StatusOption::BACKLOG_UUID)
                })
            });
        if contains_backlog {
            return self.validate_status(StatusOption::Backlog);
        }
        Ok(())
    }
}
