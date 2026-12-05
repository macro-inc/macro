use utoipa::ToSchema;

use permissions_types::share_permission::SharePermissionV2;

#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatPreview {
    Access(ChatPreviewData),
    NoAccess(WithChatId),
    DoesNotExist(WithChatId),
}

pub enum ChatPreviewV2 {
    Found(ChatPreviewData),
    DoesNotExist(WithChatId),
}

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, Clone, ToSchema)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
#[serde(rename_all = "camelCase")]
pub struct ChatPreviewDataWithSharePermission {
    /// The chat id
    pub chat_id: String,
    /// The name of the chat
    pub chat_name: String,
    /// The share permission for the chat
    pub share_permission: SharePermissionV2,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema, Clone)]
pub struct ChatPreviewData {
    pub chat_id: String,
    pub chat_name: String,
    pub owner: String,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct WithChatId {
    pub chat_id: String,
}
