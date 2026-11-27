use utoipa::ToSchema;

/// The last place a user viewed a particular document at
#[derive(Debug, ToSchema)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct UserDocumentViewLocation {
    pub user_id: String,
    pub document_id: String,
    pub location: String,
}
