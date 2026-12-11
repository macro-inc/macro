//! Company logo overrides, kept on the team's record rather than its global domain.

use entity_access_core::models::{EntityAccessAuth, ViewAccessLevel};
use uuid::Uuid;

use crate::{
    auth::CrmCompanyReceipt, companies_repo::CompaniesRepository,
    company_metadata_resolver::CompanyMetadataResolver, model::CrmError, service::CrmServiceImpl,
};

/// An explicit change to the company's logo.
#[derive(Debug)]
pub enum CompanyLogoUpdate {
    /// Use an image already uploaded by the caller.
    File(Uuid),
    /// Copy a public image through the image proxy's safe fetch path into static storage.
    PublicUrl(String),
    /// Remove the custom image and use the primary domain's resolved logo.
    Automatic,
}

/// Facts about a static image, read from its storage owner.
#[derive(Debug)]
pub struct CompanyLogoFile {
    /// The static file's owner.
    pub owner_id: String,
    /// The stored media type.
    pub content_type: String,
}

/// Static image capabilities. Public URL reads must use the image proxy's safe
/// fetcher, with its redirect, DNS and response-size restrictions.
#[async_trait::async_trait]
pub trait CompanyLogoImages: std::fmt::Debug + Send + Sync {
    /// Look up an uploaded file without disclosing its metadata to the caller.
    async fn file(&self, id: Uuid) -> Result<Option<CompanyLogoFile>, CrmError>;

    /// Validate a caller-uploaded static file and copy its verified bytes under a new id.
    async fn copy_uploaded_image(
        &self,
        owner: &str,
        id: Uuid,
        content_type: &str,
    ) -> Result<Uuid, CrmError>;

    /// Fetch an allowed image and store its bytes under a new caller-owned id.
    async fn copy_public_image(&self, owner: &str, url: &str) -> Result<Uuid, CrmError>;
}

/// Raster formats supported by company logos. SVG is excluded because uploaded
/// images must not carry active document content.
pub fn company_logo_content_type(content_type: &str) -> bool {
    matches!(
        content_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

impl<CR: CompaniesRepository, R: CompanyMetadataResolver> CrmServiceImpl<CR, R> {
    #[tracing::instrument(name = "crm.set_company_logo", skip_all, fields(company_id = %access.receipt().entity().entity_id), err)]
    pub(super) async fn update_company_logo(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        update: CompanyLogoUpdate,
    ) -> Result<(), CrmError> {
        let EntityAccessAuth::Authenticated(actor) = access.receipt().auth() else {
            return Err(CrmError::AccessDenied);
        };
        // An import fetches whatever URL the caller names, so a scoped run
        // could carry data to a host of its choosing in the URL itself. Refuse
        // it before any fetch; uploads and the automatic logo fetch nothing.
        if matches!(update, CompanyLogoUpdate::PublicUrl(_))
            && !agent_attribution::context::may_fetch_urls()
        {
            tracing::warn!(
                scope = agent_attribution::context::current_scope()
                    .map(agent_attribution::scope::SessionScope::as_str),
                "refused a scoped logo import from a URL"
            );
            return Err(CrmError::LogoUrlImportRefused);
        }
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        if !self
            .companies_repository
            .member_has_crm_access(team_id, actor.as_ref())
            .await?
        {
            return Err(CrmError::AccessDenied);
        }

        let images = || {
            self.company_logo_images.as_ref().ok_or_else(|| {
                CrmError::InvalidRequest("company logo uploads are unavailable".into())
            })
        };
        let file_id = match update {
            CompanyLogoUpdate::Automatic => None,
            CompanyLogoUpdate::File(id) => {
                let logo_images = images()?;
                let file = logo_images
                    .file(id)
                    .await?
                    .ok_or_else(|| CrmError::InvalidRequest("logo image is unavailable".into()))?;
                if file.owner_id != actor.as_ref() {
                    return Err(CrmError::InvalidRequest("logo image is unavailable".into()));
                }
                if !company_logo_content_type(&file.content_type) {
                    return Err(CrmError::InvalidRequest(
                        "use a PNG, JPEG, GIF or WebP logo".into(),
                    ));
                }
                // Validate the stored object directly (rather than waiting for asynchronous
                // metadata upload confirmation) and copy verified bytes to a fresh server-created
                // id so the caller's presigned upload URL cannot overwrite what the company references.
                Some(
                    logo_images
                        .copy_uploaded_image(actor.as_ref(), id, &file.content_type)
                        .await?,
                )
            }
            CompanyLogoUpdate::PublicUrl(url) => {
                Some(images()?.copy_public_image(actor.as_ref(), &url).await?)
            }
        };

        // A remote copy can take time. Refuse a permission loss during that work
        // before attaching the image; storage also rechecks company visibility.
        if !self
            .companies_repository
            .member_has_crm_access(team_id, actor.as_ref())
            .await?
        {
            return Err(CrmError::AccessDenied);
        }
        self.companies_repository
            .set_company_custom_logo(
                &team_id,
                &company_id,
                file_id,
                actor.as_ref(),
                access.include_hidden(),
            )
            .await?;
        self.record_changed(super::record_changes::ChangedRecord::Company(company_id));
        Ok(())
    }
}
