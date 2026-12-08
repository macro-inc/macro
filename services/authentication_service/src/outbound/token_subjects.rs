//! Reads the person a Macro API token names from MacroDB.

use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::artifact_credentials::{TokenSubject, TokenSubjects};

/// [`TokenSubjects`] over the `"User"` table.
pub struct PgTokenSubjects(pub sqlx::PgPool);

impl TokenSubjects for PgTokenSubjects {
    async fn subject(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<TokenSubject>, rootcause::Report> {
        let (fusion_user_id, macro_user_id) =
            match macro_db_client::user::get::get_user_macro_user_id_and_id_by_email(
                &self.0,
                user.email_str(),
            )
            .await
            {
                Ok(found) => found,
                Err(sqlx::Error::RowNotFound) => return Ok(None),
                Err(error) => return Err(rootcause::report!(error).into_dynamic()),
            };
        let organization_id = macro_db_client::user::get_user_organization::get_user_organization(
            self.0.clone(),
            &macro_user_id,
        )
        .await
        .map_err(|error| rootcause::report!(error).into_dynamic())?;
        Ok(Some(TokenSubject {
            fusion_user_id: fusion_user_id.to_string(),
            macro_user_id,
            organization_id,
        }))
    }
}
