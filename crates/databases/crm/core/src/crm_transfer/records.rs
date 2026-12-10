//! [`TransferRecords`] over the CRM service: the viewer's team CRM, with the
//! same receipts and refusals as the single-record tools.

use std::sync::Arc;

use databases_core::models::Viewer;
use entity_access_core::{
    models::{AccessError, Entity, EntityAccessReceipt, EntityPermission, EntityType},
    ports::EntityAccessService,
};
use uuid::Uuid;

use super::super::{
    auth::{CrmCompanyReceipt, CrmTeamReceipt},
    generic_email_domains::is_generic_email_domain,
    model::CrmError,
    service::CrmService,
};
use super::models::{ContactWithCompanyCreated, Created, TransferError, TransferRecords};
use entity_access_core::models::{MemberTeamRole, ViewAccessLevel};

/// [`TransferRecords`] through [`CrmService`].
pub struct CrmTransferRecords<Crm, Access> {
    crm: Arc<Crm>,
    access: Arc<Access>,
}

impl<Crm, Access> CrmTransferRecords<Crm, Access> {
    /// Records through `crm`, authorized by `access`.
    pub fn new(crm: Arc<Crm>, access: Arc<Access>) -> Self {
        Self { crm, access }
    }
}

impl<Crm: CrmService, Access: EntityAccessService> CrmTransferRecords<Crm, Access> {
    async fn team(&self, viewer: &Viewer) -> Result<CrmTeamReceipt<MemberTeamRole>, TransferError> {
        let team = self
            .access
            .get_user_team(&viewer.user_id)
            .await?
            .ok_or_else(|| {
                TransferError::Invalid("The user is not in a team, so they have no CRM.".into())
            })?;
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
            Entity {
                entity_id: team.team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role: team.role },
        )?;
        Ok(CrmTeamReceipt::from_team_receipt(receipt)?)
    }
}

/// A refusal the user can fix by changing the row, as opposed to a failure.
fn refusal(error: CrmError) -> Result<Created, TransferError> {
    match error {
        CrmError::CompanyDomainPrivate => Ok(Created::Refused(error.to_string())),
        CrmError::Contended => Ok(Created::Contended(error.to_string())),
        CrmError::CompanyAlreadyExistsForTeam
        | CrmError::ContactAlreadyExistsForCompany
        | CrmError::ContactAlreadyExistsForTeam => Ok(Created::Exists),
        CrmError::InvalidRequest(reason) => Ok(Created::Refused(reason)),
        CrmError::CompanyHidden => Ok(Created::Refused("its company is hidden".into())),
        CrmError::CompanyNotFoundForTeam => Ok(Created::Refused(
            "its company is not visible to the user".into(),
        )),
        other => Err(other.into()),
    }
}

impl<Crm: CrmService, Access: EntityAccessService> TransferRecords
    for CrmTransferRecords<Crm, Access>
{
    async fn phone_numbers_enabled(&self) -> Result<bool, CrmError> {
        self.crm.phone_numbers_enabled().await
    }

    async fn add_contact_phones(
        &self,
        viewer: &Viewer,
        phones: &[(Uuid, phone_number::PhoneNumber)],
    ) -> Result<u64, TransferError> {
        let team = self.team(viewer).await?;
        Ok(self.crm.import_contact_phones(&team, phones).await?)
    }

    async fn company_domains_for(
        &self,
        viewer: &Viewer,
        domains: &[String],
    ) -> Result<std::collections::HashMap<String, Uuid>, TransferError> {
        let team = self.team(viewer).await?;
        Ok(self
            .crm
            .resolve_visible_company_domains(&team, domains)
            .await?)
    }

    async fn create_company(
        &self,
        viewer: &Viewer,
        name: &str,
        domain: &str,
    ) -> Result<Created, TransferError> {
        let team = self.team(viewer).await?;
        match self.crm.create_company(&team, name, Some(domain)).await {
            Ok(company) => Ok(Created::New(company.company.id)),
            Err(CrmError::CompanyDomainPrivate) => Ok(Created::DomainRefused(
                CrmError::CompanyDomainPrivate.to_string(),
            )),
            Err(CrmError::CompanyHidden) => {
                Ok(Created::DomainRefused("its company is hidden".into()))
            }
            Err(CrmError::CompanyAlreadyExistsForTeam) => Ok(Created::Exists),
            Err(CrmError::Contended) => Ok(Created::Contended(CrmError::Contended.to_string())),
            Err(CrmError::InvalidRequest(reason)) => {
                if crate::service::validate_display_name(name).is_err() {
                    Ok(Created::Refused(reason))
                } else {
                    Ok(Created::DomainRefused(reason))
                }
            }
            Err(other) => Err(other.into()),
        }
    }

    async fn contact(&self, viewer: &Viewer, email: &str) -> Result<Option<Uuid>, TransferError> {
        let team = self.team(viewer).await?;
        Ok(self
            .crm
            .get_contact_by_email(&team, email)
            .await?
            .map(|contact| contact.id))
    }

    async fn create_contact(
        &self,
        viewer: &Viewer,
        company: Uuid,
        name: &str,
        email: &str,
    ) -> Result<Created, TransferError> {
        let (permission, team_id, team_role) = match self
            .access
            .get_crm_entity_permission_with_team(
                Some(&viewer.user_id),
                &company.to_string(),
                EntityType::CrmCompany,
            )
            .await
        {
            Ok(found) => found,
            Err(
                AccessError::NotFound(_)
                | AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_),
            ) => {
                return Ok(Created::Refused(
                    "its company is not visible to the user".into(),
                ));
            }
            Err(error) => return Err(error.into()),
        };
        if !permission.satisfies::<ViewAccessLevel>() {
            return Ok(Created::Refused(
                "its company is not visible to the user".into(),
            ));
        }
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
            Entity {
                entity_id: company.to_string(),
                entity_type: EntityType::CrmCompany,
            },
            permission,
        )?;
        let receipt = CrmCompanyReceipt::new(receipt, team_id, team_role);
        match self.crm.create_contact(&receipt, name, Some(email)).await {
            Ok(contact) => Ok(Created::New(contact.id)),
            Err(error) => refusal(error),
        }
    }

    async fn create_contact_with_company(
        &self,
        viewer: &Viewer,
        name: &str,
        email: &str,
    ) -> Result<ContactWithCompanyCreated, TransferError> {
        let team = self.team(viewer).await?;
        match self
            .crm
            .create_contact_with_domain_company(&team, name, email)
            .await
        {
            Ok(contact) => {
                let company_id = contact.company_id.ok_or_else(|| {
                    TransferError::Invalid("contact created without a company".into())
                })?;
                Ok(ContactWithCompanyCreated::New {
                    contact_id: contact.id,
                    company_id,
                })
            }
            Err(CrmError::CompanyDomainPrivate) => Ok(ContactWithCompanyCreated::DomainRefused(
                CrmError::CompanyDomainPrivate.to_string(),
            )),
            Err(CrmError::CompanyAlreadyExistsForTeam) => {
                Ok(ContactWithCompanyCreated::DomainRefused(
                    "the team already tracks this domain on a hidden company".into(),
                ))
            }
            Err(CrmError::CompanyHidden) => Ok(ContactWithCompanyCreated::DomainRefused(
                "its company is hidden".into(),
            )),
            Err(CrmError::Contended) => Ok(ContactWithCompanyCreated::Contended(
                CrmError::Contended.to_string(),
            )),
            Err(
                CrmError::ContactAlreadyExistsForCompany | CrmError::ContactAlreadyExistsForTeam,
            ) => Ok(ContactWithCompanyCreated::ContactExists),
            Err(CrmError::InvalidRequest(reason)) => {
                let domain_invalid =
                    email
                        .trim()
                        .split_once('@')
                        .is_some_and(|(local, raw_domain)| {
                            !local.is_empty()
                                && !local.chars().any(char::is_whitespace)
                                && match crate::service::normalize_company_domain(raw_domain) {
                                    Ok(d) => {
                                        is_generic_email_domain(&d)
                                            || crate::service::validate_display_name(&d).is_err()
                                    }
                                    Err(_) => true,
                                }
                        });
                if domain_invalid {
                    Ok(ContactWithCompanyCreated::DomainRefused(reason))
                } else {
                    Ok(ContactWithCompanyCreated::ContactRefused(reason))
                }
            }
            Err(other) => Err(other.into()),
        }
    }
}
