//! The modules public MCP code runs ran, kept in Redis for a day so a later
//! call can revise one.
use agent_code_mode::domain::{CodeModeError, ExecutionId, UserPrograms};
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use redis::AsyncCommands as _;
use serde::{Deserialize, Serialize};

/// How long a module stays revisable; the tool description says "a day".
const KEPT_FOR_SECONDS: u64 = 24 * 60 * 60;

/// Keyed by execution alone, so the key names no user; the user is checked
/// on read, and another user's execution reads as missing.
fn key(execution: ExecutionId) -> String {
    format!("code_mode:user_program:{execution}")
}

#[derive(Serialize, Deserialize)]
struct Kept {
    user: String,
    module: String,
}

fn storage(error: impl std::fmt::Display) -> CodeModeError {
    CodeModeError::Storage(rootcause::report!("{error}"))
}

/// Modules in the shared Redis, so every replica can revise them.
pub struct RedisUserPrograms(pub redis::Client);

// `async_trait`: the port is held as `Arc<dyn UserPrograms>`.
#[async_trait]
impl UserPrograms for RedisUserPrograms {
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        module: &str,
    ) -> Result<(), CodeModeError> {
        let value = serde_json::to_string(&Kept {
            user: user.to_string(),
            module: module.to_owned(),
        })
        .map_err(storage)?;
        let mut connection = self
            .0
            .get_multiplexed_async_connection()
            .await
            .map_err(storage)?;
        connection
            .set_ex::<_, _, ()>(key(execution), value, KEPT_FOR_SECONDS)
            .await
            .map_err(storage)
    }

    async fn get(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
    ) -> Result<Option<String>, CodeModeError> {
        let mut connection = self
            .0
            .get_multiplexed_async_connection()
            .await
            .map_err(storage)?;
        let value: Option<String> = connection.get(key(execution)).await.map_err(storage)?;
        let Some(value) = value else {
            return Ok(None);
        };
        let kept: Kept = serde_json::from_str(&value).map_err(storage)?;
        Ok((kept.user == user.as_ref()).then_some(kept.module))
    }
}
