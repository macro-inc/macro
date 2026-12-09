use super::{CrmServiceImpl, NoOpCrmService, normalize_company_domain};
use crate::{
    auth::CrmTeamReceipt,
    companies_repo::CompaniesRepository,
    company_metadata_resolver::CompanyMetadataResolver,
    email_policy_api::EmailPolicyActor,
    email_privacy::{
        EmailBlockScope, EmailConsentOwnerKind, EmailContributionConsent, EmailContributionMailbox,
        EmailPrivacyChange, EmailPrivacyService, EmailPrivacySettings, EmailPrivacyWriteOptions,
        ExcludedEmailThreads,
    },
    model::CrmError,
};
use entity_access_core::models::MemberTeamRole;

impl<CR: CompaniesRepository, R: CompanyMetadataResolver> EmailPrivacyService
    for CrmServiceImpl<CR, R>
{
    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), link_id = ?link_id), err)]
    async fn email_consent(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<uuid::Uuid>,
    ) -> Result<EmailContributionConsent, CrmError> {
        let user = access.receipt().get_authenticated_user().map_err(|_| {
            CrmError::InvalidRequest("email consent requires an authenticated user".into())
        })?;
        self.companies_repository
            .email_consent_for_caller(
                access.team_id(),
                user.as_ref(),
                link_id,
                access.has_admin_role(),
            )
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), thread_id = ?thread_id), err)]
    async fn excluded_email_threads(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        after: Option<uuid::Uuid>,
        thread_id: Option<uuid::Uuid>,
    ) -> Result<ExcludedEmailThreads, CrmError> {
        let user = access.receipt().get_authenticated_user().map_err(|_| {
            CrmError::InvalidRequest("email privacy requires an authenticated user".into())
        })?;
        if after.is_some() && thread_id.is_some() {
            return Err(CrmError::InvalidRequest(
                "thread_id cannot be combined with after".into(),
            ));
        }
        self.companies_repository
            .excluded_email_threads(access.team_id(), user.as_ref(), after, thread_id)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn contribution_mailbox(
        &self,
        team: uuid::Uuid,
        user: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        self.companies_repository
            .contribution_mailbox(team, user)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn email_privacy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<EmailPrivacySettings, CrmError> {
        let user = access.receipt().get_authenticated_user().map_err(|_| {
            CrmError::InvalidRequest("email consent requires an authenticated user".into())
        })?;
        let multi_inbox_available = self.multi_inbox_email_available(user.clone()).await;
        let mut settings = self
            .companies_repository
            .email_privacy(access.team_id(), user.as_ref())
            .await?;
        let admin = access.has_admin_role();
        settings.can_remove_team_domains = admin;
        settings.multi_inbox_available = multi_inbox_available;
        // Archived companies are visible only to team admins and owners.
        if !admin {
            settings.archived_team_domains.clear();
        }
        for mailbox in &mut settings.mailboxes {
            mailbox.can_enable = mailbox.is_primary || multi_inbox_available;
        }
        settings.shared_inboxes.retain_mut(|inbox| {
            inbox.can_manage = admin && inbox.is_connected && multi_inbox_available;
            inbox.can_stop = admin && inbox.enabled;
            (inbox.enabled && (admin || inbox.is_connected)) || inbox.can_manage
        });
        Ok(settings)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn change_email_privacy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        actor: &EmailPolicyActor,
        mut change: EmailPrivacyChange,
    ) -> Result<EmailPrivacySettings, CrmError> {
        let user = access.receipt().get_authenticated_user().map_err(|_| {
            CrmError::InvalidRequest("email consent requires an authenticated user".into())
        })?;
        let admin = access.has_admin_role();
        let mut options = EmailPrivacyWriteOptions {
            allow_multi_inbox: false,
            caller_is_admin: admin,
        };
        match &mut change {
            EmailPrivacyChange::RemoveDomain {
                scope: EmailBlockScope::Team,
                ..
            } if !admin => {
                return Err(CrmError::SettingsAdminRequired);
            }
            EmailPrivacyChange::AddDomain { domain, .. }
            | EmailPrivacyChange::RemoveDomain { domain, .. } => {
                *domain = normalize_company_domain(domain)?;
                if !domain.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                }) {
                    return Err(CrmError::InvalidRequest(
                        "enter a valid company domain".into(),
                    ));
                }
            }
            EmailPrivacyChange::SetThreadExclusion { .. } => {
                let enabled = match &self.thread_exclusion_gate {
                    Some(gate) => gate.enabled_for(user.clone()).await,
                    None => false,
                };
                if !enabled {
                    return Err(CrmError::ThreadExclusionsUnavailable);
                }
            }
            EmailPrivacyChange::SetConsent { enabled, link_id } => {
                let multi_inbox = self.multi_inbox_email_available(user.clone()).await;
                options.allow_multi_inbox = multi_inbox;
                if *enabled {
                    let target_link = link_id.ok_or_else(|| {
                        CrmError::InvalidRequest("select a connected mailbox to contribute".into())
                    })?;
                    if let Some(target) = self
                        .companies_repository
                        .resolve_email_mailbox(access.team_id(), user.as_ref(), Some(target_link))
                        .await?
                    {
                        match target.owner_kind {
                            EmailConsentOwnerKind::Member if !target.is_primary => {
                                if !multi_inbox {
                                    return Err(CrmError::MultiInboxUnavailable);
                                }
                            }
                            EmailConsentOwnerKind::Shared => {
                                if !admin {
                                    return Err(CrmError::SettingsAdminRequired);
                                }
                                if !target.caller_connected {
                                    return Err(CrmError::SharedInboxAccessRequired);
                                }
                                if !multi_inbox {
                                    return Err(CrmError::MultiInboxUnavailable);
                                }
                            }
                            EmailConsentOwnerKind::Member => {}
                        }
                    }
                } else if let Some(target_link) = *link_id
                    && let Some(target) = self
                        .companies_repository
                        .resolve_email_mailbox(access.team_id(), user.as_ref(), Some(target_link))
                        .await?
                    && target.owner_kind == EmailConsentOwnerKind::Shared
                    && !admin
                {
                    return Err(CrmError::SettingsAdminRequired);
                }
            }
        }
        self.companies_repository
            .change_email_privacy_with_options(
                access.team_id(),
                user.as_ref(),
                actor,
                options,
                change,
            )
            .await?;
        self.email_privacy(access).await
    }
}

impl EmailPrivacyService for NoOpCrmService {
    async fn email_consent(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Option<uuid::Uuid>,
    ) -> Result<EmailContributionConsent, CrmError> {
        unimplemented!("NoOpCrmService.email_consent")
    }

    async fn excluded_email_threads(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Option<uuid::Uuid>,
        _: Option<uuid::Uuid>,
    ) -> Result<ExcludedEmailThreads, CrmError> {
        unimplemented!("NoOpCrmService.excluded_email_threads")
    }

    async fn contribution_mailbox(
        &self,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        Ok(None)
    }

    async fn email_privacy(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<EmailPrivacySettings, CrmError> {
        unimplemented!("NoOpCrmService.email_privacy")
    }
    async fn change_email_privacy(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: &EmailPolicyActor,
        _: EmailPrivacyChange,
    ) -> Result<EmailPrivacySettings, CrmError> {
        unimplemented!("NoOpCrmService.change_email_privacy")
    }
}
