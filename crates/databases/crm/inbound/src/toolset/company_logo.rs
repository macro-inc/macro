//! Change a company logo from an upload, a public image, or automatic metadata.

use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use entity_access_core::{models::ViewAccessLevel, ports::EntityAccessService};
use properties_core::PropertiesService;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{CrmToolContext, company_receipt, crm_error};
use crate::company_logo::SetCompanyLogoRequest;
use crm_core::service::CrmService;

/// Replace or reset a company logo.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "SetCompanyLogo",
    description = "Change a CRM company's logo. Use public_url to copy a public PNG, JPEG, GIF or WebP image (at most 2 MiB) into Macro storage; the image is not hotlinked. Use file for a completed static image upload you own, or automatic to reset to the company's resolved domain logo. Anyone who can edit the company may change its logo."
)]
pub struct SetCompanyLogo {
    /// The company whose logo should change.
    #[schemars(description = "Company id from ListCompanies or GetCompany.")]
    pub company_id: Uuid,
    /// Upload reference, public image URL, or automatic reset.
    pub logo: SetCompanyLogoRequest,
}

/// Acknowledges the company whose logo changed.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetCompanyLogoResponse {
    /// The company id, resolved through any merge alias.
    pub company_id: String,
}

impl ToolAnnotated for SetCompanyLogo {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Change company logo");
}

#[async_trait]
impl<C: CrmService, E: EntityAccessService, P: PropertiesService> AsyncTool<CrmToolContext<C, E, P>>
    for SetCompanyLogo
{
    type Output = SetCompanyLogoResponse;

    #[tracing::instrument(skip_all, fields(company_id = %self.company_id), err)]
    async fn call(
        &self,
        service_context: ServiceContext<CrmToolContext<C, E, P>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        let access = company_receipt::<ViewAccessLevel, _>(
            &*service_context.entity_access_service,
            &request_context,
            self.company_id,
        )
        .await?;
        service_context
            .service
            .set_company_logo(&access, self.logo.clone().into())
            .await
            .map_err(crm_error)?;
        Ok(SetCompanyLogoResponse {
            company_id: access.receipt().entity().entity_id.clone(),
        })
    }
}
