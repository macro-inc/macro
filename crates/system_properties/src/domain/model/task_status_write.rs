//! Validation of a task status in the exact source snapshot before copying.

use serde_json::Value;
use uuid::Uuid;

use super::{StatusOption, SystemPropertyError, SystemPropertyKey};

/// Validate the exact copy snapshot against supported builtin statuses.
pub(crate) fn validate_task_status_copy_value(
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
        id.as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .and_then(StatusOption::from_uuid)
            .ok_or_else(|| {
                SystemPropertyError::Validation("Task status is unavailable in this build".into())
            })?;
    }
    Ok(())
}
