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

    /// Reject a gated assignment without changing existing status behavior.
    pub fn validate_status(self, status: StatusOption) -> Result<(), SystemPropertyError> {
        if status.requires_rollout() && !self.backlog_enabled {
            return Err(SystemPropertyError::Validation(format!(
                "{} is not available",
                status.display_value()
            )));
        }
        Ok(())
    }

    /// Validate the exact copy snapshot against supported statuses and the rollout.
    pub fn validate_copy_value(
        self,
        definition_id: Uuid,
        value: &Value,
    ) -> Result<(), SystemPropertyError> {
        if definition_id != SystemPropertyKey::STATUS_UUID || value.is_null() {
            return Ok(());
        }
        let Some(ids) = value.get("value").and_then(Value::as_array).filter(|ids| {
            value.get("type").and_then(Value::as_str) == Some("SelectOption") && ids.len() <= 1
        }) else {
            return Err(SystemPropertyError::Validation(
                "Task status is unavailable in this build".into(),
            ));
        };
        for id in ids {
            let status = id
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                .and_then(StatusOption::from_uuid)
                .ok_or_else(|| {
                    SystemPropertyError::Validation(
                        "Task status is unavailable in this build".into(),
                    )
                })?;
            self.validate_status(status)?;
        }
        Ok(())
    }
}
