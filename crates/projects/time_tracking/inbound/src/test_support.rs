//! Test doubles for the inbound adapters.

/// A bearer token is the user id it stands for.
#[derive(Clone)]
pub(crate) struct BearerIsUser;

impl macro_authorization_core::ports::MacroAuthorizationService for BearerIsUser {
    async fn authorize(
        &self,
        jwt: &str,
    ) -> Result<
        model_user::UserContext,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if !jwt.starts_with("macro|") {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(model_user::UserContext {
            user_id: jwt.to_string(),
            fusion_user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string(),
            permissions: None,
            organization_id: None,
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: macro_authorization_core::models::InternalIdentityClaims,
    ) -> Result<
        Option<model_user::UserContext>,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        Err(rootcause::Report::new(
            macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
        ))
    }
}
