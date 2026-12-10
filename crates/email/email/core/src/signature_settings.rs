//! Signature selection, sanitization, and atomic settings-patch policy.

use email_api_client_core::models::{AccessToken, EmailApiError};
use gmail_images::{
    GmailSignatureImages, PublicSignatureImages, SignatureImageReader, SignatureImageSource,
};

/// Mailbox image selection, caching, and retry policy.
pub mod gmail_images;
use email_types::service::settings::{AliasSignature, Settings, SettingsPatch};
use email_utils::sanitize_html_fragment;
use macro_user_id::email::EmailStr;
use uuid::Uuid;

/// The most alias signatures one settings patch may change.
pub const MAX_ALIAS_SIGNATURES_PER_PATCH: usize = 100;

#[cfg(test)]
mod test;

/// Provider alias facts needed to choose an imported signature.
pub struct SignatureAlias {
    /// Address represented by the alias.
    pub email: String,
    /// Signature HTML, including a possible empty value.
    pub signature: Option<String>,
    /// Whether the provider marks this alias as primary.
    pub primary: bool,
    /// Whether the provider lets the inbox send as this alias.
    pub verified: bool,
}

/// Persists only the fields supplied in a settings patch.
pub trait SettingsWriter: Send + Sync + 'static {
    /// Original persistence failure.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Apply one settings patch and return the resulting settings.
    fn patch(
        &self,
        patch: SettingsPatch,
    ) -> impl Future<Output = Result<Settings, Self::Err>> + Send;
}

/// Rehosts selected signature images using the existing shared image helper.
pub trait SignatureImages: Send + Sync + 'static {
    /// Failure whose Debug representation preserves the helper's original error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Return rewritten HTML and the number of unresolved images.
    fn rehost(
        &self,
        html: &str,
        images: &impl SignatureImageSource,
    ) -> impl Future<Output = Result<(String, usize), Self::Err>> + Send;
}

/// Provider credentials and send-as alias reads used by signature import.
pub trait SignatureProvider: Send + Sync + 'static {
    /// Borrow a reader for the image sources available to this provider.
    fn image_reader(&self) -> impl SignatureImageReader + '_;
    /// Credential lookup failure.
    type TokenErr: std::error::Error + Send + Sync + 'static;
    /// Provider alias lookup failure.
    type ReadErr: std::error::Error + Send + Sync + 'static;
    /// Get a fresh credential for the selected inbox.
    fn fresh_token(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<AccessToken, Self::TokenErr>> + Send;
    /// Read aliases without imposing selection or fallback policy.
    fn aliases(
        &self,
        token: &AccessToken,
    ) -> impl Future<Output = Result<Vec<SignatureAlias>, Self::ReadErr>> + Send;
}

/// A settings patch was rejected before or during persistence.
#[derive(Debug, thiserror::Error)]
pub enum SettingsPatchError<E> {
    /// No settings fields were saved because some images remain unresolved.
    #[error("{0} signature image(s) could not be loaded")]
    UnresolvedImages(u32),
    /// An alias signature names no valid address or the inbox's own, or too many.
    #[error("Invalid alias signature")]
    InvalidAlias,
    /// The original settings write failed.
    #[error("Failed to update settings")]
    Database(#[source] E),
}

/// Signature import failed at a credential, provider, preparation, or storage step.
#[derive(Debug, thiserror::Error)]
pub enum SignatureImportError<W, T, P> {
    /// No address of the inbox has a non-empty signature.
    #[error("No signature found in Gmail")]
    NoSignature,
    /// Reading a mailbox image failed in a way that retrying may fix.
    #[error("Failed to read signature images from Gmail")]
    MailboxImagesUnavailable(EmailApiError),
    /// Fresh credentials could not be loaded.
    #[error("Failed to get Gmail access token")]
    Token(#[source] T),
    /// The provider's alias list could not be loaded.
    #[error("Failed to fetch Gmail signature")]
    Provider(#[source] P),
    /// No settings fields were saved because some images remain unresolved.
    #[error("{0} signature image(s) could not be loaded")]
    UnresolvedImages(u32),
    /// The original settings write failed.
    #[error("Failed to update settings")]
    Database(#[source] W),
}

/// Prepares signatures before persisting any field of a settings patch.
pub struct SignatureSettingsService<W, I, P> {
    /// Writes the final patch atomically.
    pub writer: W,
    /// Rehosts signature images.
    pub images: I,
    /// Fetches fresh provider credentials and alias facts.
    pub provider: P,
}

impl<W: SettingsWriter, I: SignatureImages, P: SignatureProvider>
    SignatureSettingsService<W, I, P>
{
    /// Sanitize supplied HTML, preserve omitted fields, and reject unresolved
    /// images. Alias signatures must name aliases other than `inbox_email`.
    pub async fn patch(
        &self,
        inbox_email: &str,
        mut patch: SettingsPatch,
    ) -> Result<Settings, SettingsPatchError<W::Err>> {
        if let Some(aliases) = patch.alias_signatures.take() {
            patch.alias_signatures = Some(
                normalize_alias_signatures(inbox_email, aliases)
                    .ok_or(SettingsPatchError::InvalidAlias)?,
            );
        }
        let reader = self.provider.image_reader();
        let images = PublicSignatureImages(&reader);
        let mut unresolved = 0;
        if let Some(signature) = patch.signature.take() {
            patch.signature = Some(self.prepare(&signature, &images, &mut unresolved).await);
        }
        if let Some(aliases) = patch.alias_signatures.as_mut() {
            for alias in aliases
                .iter_mut()
                .filter(|alias| !alias.signature.is_empty())
            {
                alias.signature = self
                    .prepare(&alias.signature, &images, &mut unresolved)
                    .await;
            }
        }
        if unresolved > 0 {
            return Err(SettingsPatchError::UnresolvedImages(unresolved));
        }
        self.writer
            .patch(patch)
            .await
            .map_err(SettingsPatchError::Database)
    }

    /// Sanitize one signature and rehost its images, adding the images it
    /// left unresolved to `unresolved`.
    async fn prepare(
        &self,
        html: &str,
        images: &impl SignatureImageSource,
        unresolved: &mut u32,
    ) -> String {
        let sanitized = sanitize_html_fragment(html);
        match self.images.rehost(&sanitized, images).await {
            Ok((rehosted, missing)) => {
                *unresolved = unresolved.saturating_add(u32::try_from(missing).unwrap_or(u32::MAX));
                rehosted
            }
            Err(e) => {
                tracing::warn!(error = ?e, "signature image rehost failed; persisting signature unchanged");
                sanitized
            }
        }
    }
}

/// Lower-case each alias address, keep the last entry for an address, and
/// refuse an entry that is not an address, names the inbox itself, or makes
/// the patch too long.
fn normalize_alias_signatures(
    inbox_email: &str,
    aliases: Vec<AliasSignature>,
) -> Option<Vec<AliasSignature>> {
    if aliases.len() > MAX_ALIAS_SIGNATURES_PER_PATCH {
        return None;
    }
    let mut normalized: Vec<AliasSignature> = Vec::with_capacity(aliases.len());
    for alias in aliases {
        let email_address = alias_address(&alias.email_address)?;
        if email_address.eq_ignore_ascii_case(inbox_email) {
            return None;
        }
        normalized.retain(|existing| existing.email_address != email_address);
        normalized.push(AliasSignature {
            email_address,
            signature: alias.signature,
        });
    }
    Some(normalized)
}

/// An alias's address in the lower case the store keys it by.
fn alias_address(address: &str) -> Option<String> {
    EmailStr::try_from(address.trim().to_ascii_lowercase())
        .ok()
        .map(|email| email.0.as_ref().to_owned())
}

impl<W: SettingsWriter, I: SignatureImages, P: SignatureProvider>
    SignatureSettingsService<W, I, P>
{
    /// Copy every address's non-empty Gmail signature: the inbox's own
    /// (matched case-insensitively, else the first primary alias) becomes the
    /// inbox signature, each other verified alias's becomes that alias's.
    /// Addresses without a Gmail signature keep the one they have.
    pub async fn import(
        &self,
        link: Uuid,
        email: &str,
    ) -> Result<Settings, SignatureImportError<W::Err, P::TokenErr, P::ReadErr>> {
        let token = self
            .provider
            .fresh_token(link)
            .await
            .map_err(SignatureImportError::Token)?;
        let aliases = self
            .provider
            .aliases(&token)
            .await
            .map_err(SignatureImportError::Provider)?;
        let own = aliases
            .iter()
            .position(|alias| alias.email.eq_ignore_ascii_case(email))
            .or_else(|| aliases.iter().position(|alias| alias.primary));
        let signature_of = |alias: &SignatureAlias| {
            alias
                .signature
                .clone()
                .filter(|signature| !signature.trim().is_empty())
        };
        let inbox_signature = own.and_then(|index| signature_of(&aliases[index]));
        let mut alias_signatures: Vec<AliasSignature> = Vec::new();
        for (index, alias) in aliases.iter().enumerate() {
            if Some(index) == own || !alias.verified || alias.email.eq_ignore_ascii_case(email) {
                continue;
            }
            let (Some(email_address), Some(signature)) =
                (alias_address(&alias.email), signature_of(alias))
            else {
                continue;
            };
            alias_signatures.retain(|existing| existing.email_address != email_address);
            alias_signatures.push(AliasSignature {
                email_address,
                signature,
            });
        }
        if inbox_signature.is_none() && alias_signatures.is_empty() {
            return Err(SignatureImportError::NoSignature);
        }

        let reader = self.provider.image_reader();
        let images = GmailSignatureImages::new(&reader, link);
        let mut unresolved = 0;
        let signature = match inbox_signature {
            Some(signature) => Some(self.prepare(&signature, &images, &mut unresolved).await),
            None => None,
        };
        for alias in &mut alias_signatures {
            alias.signature = self
                .prepare(&alias.signature, &images, &mut unresolved)
                .await;
        }
        if unresolved > 0 {
            if let Some(error) = images.into_retryable_failure() {
                return Err(SignatureImportError::MailboxImagesUnavailable(error));
            }
            return Err(SignatureImportError::UnresolvedImages(unresolved));
        }
        // Sanitizing can leave nothing of an alias's signature; an empty one
        // would remove what the alias had instead of importing.
        alias_signatures.retain(|alias| !alias.signature.is_empty());
        self.writer
            .patch(SettingsPatch {
                link_id: link,
                signature,
                signature_on_replies_forwards: None,
                read_receipts_enabled: None,
                alias_signatures: Some(alias_signatures),
            })
            .await
            .map_err(SignatureImportError::Database)
    }
}
