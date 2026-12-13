//! Persistence, shared image rehosting, and Gmail alias reads for signature settings.

use email_api_client_core::models::{AccessToken, EmailApiError, TokenFreshness};
use email_types::service::settings::{Settings, SettingsPatch};
use static_file_service_client::StaticFileServiceClient;
use std::sync::Arc;
use uuid::Uuid;
use {
    email_core::signature_settings::SettingsWriter, email_core::signature_settings::SignatureAlias,
    email_core::signature_settings::SignatureImages,
    email_core::signature_settings::SignatureProvider,
};

mod gmail_images;

use super::persistence_error::InboxPersistenceError;

pub struct PgSignatureSettings(pub sqlx::PgPool);

impl SettingsWriter for PgSignatureSettings {
    type Err = InboxPersistenceError;

    async fn patch(&self, patch: SettingsPatch) -> Result<Settings, Self::Err> {
        use email_inbox_state_core::InboxSettingsStore;
        email_inbox_state_outbound::PgInboxState::new(self.0.clone())
            .patch_settings(patch)
            .await
            .map_err(|error| anyhow::Error::from(error).into())
    }
}

pub struct SignatureImageRehoster {
    pub db: sqlx::PgPool,
    pub sfs: Arc<StaticFileServiceClient>,
}

impl SignatureImages for SignatureImageRehoster {
    type Err = InboxPersistenceError;

    async fn rehost(
        &self,
        html: &str,
        images: &impl email_core::signature_settings::gmail_images::SignatureImageSource,
    ) -> Result<(String, usize), Self::Err> {
        Ok(
            crate::util::process_pre_insert::sfs_map::rehost_html_images(
                &self.db,
                &self.sfs,
                html,
                &ImageSource(images),
            )
            .await?,
        )
    }
}

pub struct GmailSignatures {
    pub email_api: super::email_api::GmailApi,
    pub gmail: Arc<gmail_client::GmailClient>,
}

impl SignatureProvider for GmailSignatures {
    fn image_reader(
        &self,
    ) -> impl email_core::signature_settings::gmail_images::SignatureImageReader + '_ {
        gmail_images::GmailImageReader::new(&self.email_api)
    }

    type TokenErr = EmailApiError;
    type ReadErr = gmail_client::GmailApiHttpError;

    async fn fresh_token(&self, link: Uuid) -> Result<AccessToken, Self::TokenErr> {
        self.email_api
            .get_access_token(link, TokenFreshness::Fresh)
            .await
    }

    async fn aliases(&self, token: &AccessToken) -> Result<Vec<SignatureAlias>, Self::ReadErr> {
        Ok(self
            .gmail
            .list_send_as(token.expose_secret())
            .await?
            .send_as
            .unwrap_or_default()
            .into_iter()
            .map(|alias| SignatureAlias {
                verified: alias.is_primary == Some(true)
                    || alias.verification_status
                        == Some(email_types::gmail::SendAsVerificationStatus::Accepted),
                email: alias.send_as_email,
                signature: alias.signature,
                primary: alias.is_primary == Some(true),
            })
            .collect())
    }
}

struct ImageSource<'a, S>(&'a S);
impl<S: email_core::signature_settings::gmail_images::SignatureImageSource>
    crate::util::process_pre_insert::sfs_map::ImageSource for ImageSource<'_, S>
{
    async fn fetch(&self, url: &str) -> anyhow::Result<Option<bytes::Bytes>> {
        Ok(self.0.fetch(url).await?.map(bytes::Bytes::from))
    }
    fn is_public(&self, url: &str) -> bool {
        self.0.is_public(url)
    }
}
