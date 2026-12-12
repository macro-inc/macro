use super::{CrmServiceImpl, normalize_company_domain, normalize_contact_email};
use crate::{
    auth::CrmTeamReceipt,
    companies_repo::CompaniesRepository,
    company_metadata_resolver::CompanyMetadataResolver,
    email_correspondents::*,
    email_policy::{EmailPolicyTransaction, NewEmailPolicyAudit, NewEmailPolicyIdempotency},
    email_policy_api::*,
    email_privacy::EmailConsentOwnerKind,
    email_rules::*,
    model::CrmError,
};
use entity_access_core::models::MemberTeamRole;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[cfg(test)]
mod test;

pub(super) const POLICY_EFFECT: &str = "A matching participant shares the whole thread, including other participants and eligible past and future messages. Only people matching a selected address, contact, domain or company (subdomains included) become or update CRM records from this mailbox; other participants, and thread selectors, create none. Contact and company targets follow live records. Private threads and other exclusions always win. Other members may contribute their own copies. Narrowing or withdrawing keeps CRM records and interaction dates.";

pub(super) fn canonical_rules(mut rules: EmailRuleSet) -> Result<EmailRuleSet, CrmError> {
    rules
        .validate_shape()
        .map_err(|e| CrmError::InvalidRequest(e.to_string()))?;
    for rule in &mut rules.include {
        match rule {
            EmailInclusionRule::Address { address } => {
                *address = normalize_contact_email(address)?;
            }
            EmailInclusionRule::Domain { domain } => {
                *domain = normalize_company_domain(domain)?;
                if !domain_rule_allowed(domain) {
                    return Err(CrmError::InvalidRequest(
                        "domain rules require a company domain, not a public suffix or personal provider".into(),
                    ));
                }
            }
            _ => {}
        }
    }
    rules.include.sort();
    rules.include.dedup();
    rules
        .validate_shape()
        .map_err(|e| CrmError::InvalidRequest(e.to_string()))?;
    Ok(rules)
}

pub(super) fn validate_targets(
    rules: EmailRuleSet,
    facts: EmailRuleTargetFacts,
    mailbox: &str,
) -> Result<EmailRuleValidation, CrmError> {
    facts.validate_references(&rules.include)?;
    let mut inactive_rule_indices = Vec::new();
    let mut broad_rule_indices = Vec::new();
    let mailbox = mailbox.to_ascii_lowercase();
    let internal = internal_domains(&facts.mailbox_domains, &mailbox);
    for (index, rule) in rules.include.iter().enumerate() {
        let colleagues = match rule {
            EmailInclusionRule::Address { address } => address
                .split_once('@')
                .and_then(|(_, domain)| colleague_domain(domain, &internal, false)),
            EmailInclusionRule::Domain { domain } => colleague_domain(domain, &internal, true),
            _ => None,
        };
        if colleagues.is_some() {
            return Err(CrmError::InvalidRequest(format!(
                "rule {} names colleagues at your or a teammate's mailbox domain, whose mail stays out of CRM",
                index + 1
            )));
        }
        match rule {
            EmailInclusionRule::Thread { .. } => {}
            EmailInclusionRule::Contact { contact_id } => {
                let target = facts.contacts.iter().find(|(id, _)| id == contact_id);
                if target.is_some_and(|(_, active)| !active) {
                    inactive_rule_indices.push(index);
                }
            }
            EmailInclusionRule::Company { company_id } => {
                let target = facts.companies.iter().find(|(id, _)| id == company_id);
                if target.is_some_and(|(_, active)| !active) {
                    inactive_rule_indices.push(index);
                }
            }
            // Only an own address on a personal provider gets here.
            EmailInclusionRule::Address { address } => {
                if address == &mailbox {
                    broad_rule_indices.push(index);
                }
            }
            EmailInclusionRule::Domain { .. } => {}
        };
    }
    Ok(EmailRuleValidation {
        rules,
        inactive_rule_indices,
        broad_rule_indices,
        effect: POLICY_EFFECT.into(),
    })
}

pub(super) struct ResolvedPolicyMailbox {
    pub(super) scope: EmailMailboxScope,
    pub(super) is_primary: bool,
    pub(super) caller_connected: bool,
}

impl<CR: CompaniesRepository, R: CompanyMetadataResolver> CrmServiceImpl<CR, R> {
    pub(super) async fn selective_email_available(
        &self,
        user: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> bool {
        match &self.selective_email_gate {
            Some(gate) => gate.enabled_for(user).await,
            None => false,
        }
    }

    pub(super) async fn resolve_policy_mailbox(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
    ) -> Result<ResolvedPolicyMailbox, CrmError> {
        let user = access
            .receipt()
            .get_authenticated_user()
            .map_err(|_| CrmError::AccessDenied)?;
        let admin = access.has_admin_role();
        let Some(link_id) = link_id else {
            return Ok(ResolvedPolicyMailbox {
                scope: EmailMailboxScope {
                    owner_id: user.as_ref().to_owned(),
                    owner_kind: EmailConsentOwnerKind::Member,
                    link_id: None,
                    actor_user_id: user.as_ref().to_owned(),
                    actor_is_admin: admin,
                    allow_multi_inbox: false,
                },
                is_primary: true,
                caller_connected: true,
            });
        };
        let target = self
            .companies_repository
            .resolve_email_mailbox(access.team_id(), user.as_ref(), Some(link_id))
            .await?
            .ok_or(CrmError::AccessDenied)?;
        if target.owner_kind == EmailConsentOwnerKind::Shared && !admin {
            return Err(CrmError::SettingsAdminRequired);
        }
        Ok(ResolvedPolicyMailbox {
            scope: EmailMailboxScope::from_target(&target, user.as_ref(), admin),
            is_primary: target.is_primary,
            caller_connected: target.caller_connected,
        })
    }

    pub(super) fn authorize_policy_authoring(
        resolved: &ResolvedPolicyMailbox,
        selective_available: bool,
        multi_inbox_available: bool,
    ) -> Result<(), CrmError> {
        match resolved.scope.owner_kind {
            EmailConsentOwnerKind::Member if resolved.is_primary => {}
            EmailConsentOwnerKind::Member => {
                if !multi_inbox_available {
                    return Err(CrmError::MultiInboxUnavailable);
                }
            }
            EmailConsentOwnerKind::Shared => {
                if !resolved.scope.actor_is_admin {
                    return Err(CrmError::SettingsAdminRequired);
                }
                if !resolved.caller_connected {
                    return Err(CrmError::SharedInboxAccessRequired);
                }
                if !multi_inbox_available {
                    return Err(CrmError::MultiInboxUnavailable);
                }
            }
        }
        if !selective_available {
            return Err(CrmError::SelectiveEmailUnavailable);
        }
        Ok(())
    }
}

impl<CR, R> EmailPolicyService for CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository + EmailPolicyAuthoringRepository + EmailCorrespondentRepository,
    R: CompanyMetadataResolver,
{
    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), link_id = ?link_id), err)]
    async fn email_policy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
    ) -> Result<EmailPolicyView, CrmError> {
        let user = access
            .receipt()
            .get_authenticated_user()
            .map_err(|_| CrmError::AccessDenied)?;
        let resolved = self.resolve_policy_mailbox(access, link_id).await?;
        let selective_available = self.selective_email_available(user.clone()).await;
        let multi_inbox_available = self.multi_inbox_email_available(user.clone()).await;
        let available =
            Self::authorize_policy_authoring(&resolved, selective_available, multi_inbox_available)
                .is_ok();
        let observed = self
            .companies_repository
            .inspect_email_policy_scoped(access.team_id(), &resolved.scope)
            .await?;
        let token = match observed.token {
            Some(EmailPolicyToken::Legacy { .. }) if !available => None,
            token => token,
        };
        Ok(EmailPolicyView {
            authoring_available: available,
            link_id: observed.link_id,
            owner_kind: observed.owner_kind,
            mailbox_email: observed.mailbox_email,
            mode: observed.mode,
            enabled: observed.enabled,
            token,
            revision: observed.revision,
            rules: observed.rules,
            effect: POLICY_EFFECT.into(),
        })
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), link_id = ?link_id), err)]
    async fn validate_email_rules(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
        rules: EmailRuleSet,
    ) -> Result<EmailRuleValidation, CrmError> {
        let user = access
            .receipt()
            .get_authenticated_user()
            .map_err(|_| CrmError::AccessDenied)?;
        let resolved = self.resolve_policy_mailbox(access, link_id).await?;
        let selective_available = self.selective_email_available(user.clone()).await;
        let multi_inbox_available = self.multi_inbox_email_available(user.clone()).await;
        Self::authorize_policy_authoring(&resolved, selective_available, multi_inbox_available)?;
        let rules = canonical_rules(rules)?;
        let observed = self
            .companies_repository
            .inspect_email_policy_scoped(access.team_id(), &resolved.scope)
            .await?;
        let (Some(link), Some(mailbox)) = (observed.link_id, observed.mailbox_email) else {
            return Err(CrmError::InvalidRequest(
                "connect a mailbox before defining email rules".into(),
            ));
        };
        let facts = self
            .companies_repository
            .email_rule_targets_scoped(access.team_id(), &resolved.scope, link, &rules.include)
            .await?;
        let validated = validate_targets(rules, facts, &mailbox)?;
        self.companies_repository
            .admit_email_rule_resources(
                access.team_id(),
                &resolved.scope.owner_id,
                link,
                &validated.rules.include,
            )
            .await?;
        Ok(validated)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), request_id = %command.request_id, link_id = ?command.link_id), err)]
    async fn change_email_policy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        actor: EmailPolicyActor,
        mut command: EmailPolicyCommand,
    ) -> Result<EmailPolicyOutcome, CrmError> {
        let user = access
            .receipt()
            .get_authenticated_user()
            .map_err(|_| CrmError::AccessDenied)?;
        let resolved = self.resolve_policy_mailbox(access, command.link_id).await?;
        let selective_available = self.selective_email_available(user.clone()).await;
        let multi_inbox_available = self.multi_inbox_email_available(user.clone()).await;
        let authoring_auth =
            Self::authorize_policy_authoring(&resolved, selective_available, multi_inbox_available);
        let available = authoring_auth.is_ok();
        let withdraw = matches!(command.change, EmailPolicyChange::Withdraw {});
        if let EmailPolicyChange::ReplaceRules { rules } = &mut command.change {
            *rules = canonical_rules(rules.clone())?;
        }
        let request_hash = Sha256::digest(
            serde_json::to_vec(&command).map_err(|e| CrmError::StorageLayerError(e.into()))?,
        )
        .to_vec();
        let authoring_scope = resolved
            .scope
            .clone()
            .with_allow_multi_inbox(multi_inbox_available);
        let Some(mut tx) = self
            .companies_repository
            .open_email_policy_authoring_scoped(
                access.team_id(),
                &authoring_scope,
                &command.if_policy,
                available || withdraw,
            )
            .await?
        else {
            if available || withdraw {
                return Err(CrmError::EmailPolicyConflict);
            }
            authoring_auth?;
            return Err(CrmError::EmailPolicyConflict);
        };
        if let Some(previous) = tx.idempotency(command.request_id).await? {
            if previous.request_hash != request_hash {
                return Err(CrmError::EmailPolicyConflict);
            }
            let mut outcome: EmailPolicyOutcome = serde_json::from_value(previous.outcome)
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            outcome.replayed = true;
            tx.commit().await?;
            return Ok(outcome);
        }
        let expected_version = match &command.if_policy {
            EmailPolicyToken::Policy {
                consent_incarnation,
                policy_version,
                authority_fingerprint,
            } if *consent_incarnation == tx.state().generation.consent_incarnation
                && *policy_version == tx.state().generation.policy_version
                && tx.authority_fingerprint() == Some(authority_fingerprint.as_str()) =>
            {
                *policy_version
            }
            EmailPolicyToken::Legacy { .. } if tx.initialized_legacy() => {
                tx.original_policy_version()
            }
            _ => return Err(CrmError::EmailPolicyConflict),
        };
        if !withdraw {
            authoring_auth?;
            if !actor.may_share {
                return Err(CrmError::EmailPolicySharingRefused);
            }
        }
        let previous_revision = tx.state().active_rule_revision;
        let revision = if let EmailPolicyChange::ReplaceRules { rules } = &command.change {
            let mailbox = tx.authoring_mailbox().await?.ok_or_else(|| {
                CrmError::InvalidRequest(
                    "the consent mailbox is not connected or accessible for sharing".into(),
                )
            })?;
            let facts = tx.lock_rule_targets(&rules.include).await?;
            let validated = validate_targets(rules.clone(), facts, &mailbox)?;
            tx.admit_rule_resources(&validated.rules.include).await?;
            Some(tx.save_rule_revision(&validated.rules).await?)
        } else {
            if !withdraw && tx.authoring_mailbox().await?.is_none() {
                return Err(CrmError::InvalidRequest(
                    "the consent mailbox is not connected or accessible for sharing".into(),
                ));
            }
            None
        };
        tx.set_policy(&command.change, revision).await?;
        if withdraw {
            tx.cancel_history().await?;
        } else {
            // Restart the complete history on every explicit grant. This also
            // transfers already-published legacy work on the first modern write;
            // looking only for an outbox row would miss an in-flight old page.
            tx.request_work(Uuid::now_v7(), None).await?;
        }
        let event_id = Uuid::now_v7();
        let state = tx.state().clone();
        let action = match &command.change {
            EmailPolicyChange::ReplaceRules { .. } => EmailPolicyAuditAction::RulesActivated,
            EmailPolicyChange::EnableAll {} => EmailPolicyAuditAction::AllMailEnabled,
            EmailPolicyChange::Withdraw {} => EmailPolicyAuditAction::Withdrawn,
        };
        tx.record_audit(&NewEmailPolicyAudit {
            event_id, action, actor_kind: actor.kind, agent_id: actor.agent_id,
            agent_session_id: actor.session_id, previous_revision,
            next_revision: state.active_rule_revision,
            details: serde_json::json!({"mode": state.mode, "enabled": state.enabled || state.selected_enabled, "consent_wording_version": 1}),
        }).await?;
        let outcome = EmailPolicyOutcome {
            token: EmailPolicyToken::Policy {
                consent_incarnation: state.generation.consent_incarnation,
                policy_version: state.generation.policy_version,
                authority_fingerprint: tx
                    .authority_fingerprint()
                    .ok_or(CrmError::EmailPolicyConflict)?
                    .to_owned(),
            },
            mode: state.mode,
            enabled: state.enabled || state.selected_enabled,
            revision: state.active_rule_revision,
            audit_event_id: event_id,
            replayed: false,
            effect: POLICY_EFFECT.into(),
        };
        tx.record_idempotency(&NewEmailPolicyIdempotency {
            request_id: command.request_id,
            expected_policy_version: expected_version,
            request_hash,
            outcome: serde_json::to_value(&outcome)
                .map_err(|e| CrmError::StorageLayerError(e.into()))?,
        })
        .await?;
        tx.commit().await?;
        Ok(outcome)
    }

    #[tracing::instrument(skip_all,fields(team_id=%access.team_id(),link_id=?link_id,revision),err)]
    async fn email_policy_revision(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
        revision: i64,
    ) -> Result<Option<EmailPolicyRevision>, CrmError> {
        let mut resolved = self.resolve_policy_mailbox(access, link_id).await?;
        if resolved.scope.link_id.is_none() {
            let Some(primary) = self
                .companies_repository
                .resolve_email_mailbox(access.team_id(), &resolved.scope.owner_id, None)
                .await?
            else {
                return Ok(None);
            };
            resolved.scope.link_id = Some(primary.link_id);
        }
        self.companies_repository
            .email_rule_revision_scoped(access.team_id(), &resolved.scope, revision)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), link_id = ?link_id), err)]
    async fn email_policy_history(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
        before: Option<Uuid>,
    ) -> Result<EmailPolicyHistory, CrmError> {
        let resolved = self.resolve_policy_mailbox(access, link_id).await?;
        let events = self
            .companies_repository
            .email_policy_audit_scoped(access.team_id(), &resolved.scope, before)
            .await?;
        let next_cursor = (events.len() == 50)
            .then(|| events.last().map(|event| event.entry.event_id))
            .flatten();
        Ok(EmailPolicyHistory {
            events,
            next_cursor,
        })
    }

    #[tracing::instrument(
        name = "crm.email_policy.correspondents",
        skip_all,
        fields(
            team_id = %access.team_id(),
            link_id = ?link_id,
            addresses = tracing::field::Empty,
            domains = tracing::field::Empty,
            bulk_checked = tracing::field::Empty,
        ),
        err
    )]
    async fn email_correspondents(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
    ) -> Result<EmailCorrespondents, CrmError> {
        let user = access
            .receipt()
            .get_authenticated_user()
            .map_err(|_| CrmError::AccessDenied)?;
        let resolved = self.resolve_policy_mailbox(access, link_id).await?;
        let selective_available = self.selective_email_available(user.clone()).await;
        let multi_inbox_available = self.multi_inbox_email_available(user.clone()).await;
        Self::authorize_policy_authoring(&resolved, selective_available, multi_inbox_available)?;
        let target = self
            .companies_repository
            .resolve_email_mailbox(access.team_id(), user.as_ref(), resolved.scope.link_id)
            .await?
            .filter(|target| target.connected)
            .ok_or_else(|| {
                CrmError::InvalidRequest("connect a mailbox before choosing what to share".into())
            })?;
        let link = target.link_id;
        let deadline = std::time::Instant::now() + CORRESPONDENT_READ_BUDGET;
        let since = chrono::Utc::now() - chrono::Duration::days(CORRESPONDENT_WINDOW_DAYS);
        let scan = self
            .companies_repository
            .scan_email_correspondents(CorrespondentScanRequest {
                team_id: access.team_id(),
                owner_id: target.owner_id,
                link_id: link,
                since,
                deadline,
            })
            .await?;
        let span = tracing::Span::current();
        span.record("addresses", scan.facts.len());
        let internal = internal_domains(&scan.internal_domains, &target.email_address);
        let drafts = tracing::info_span!("crm.email_policy.correspondents.classify")
            .in_scope(|| group_correspondents(scan, &target.email_address));
        let checks = bulk_candidates(&drafts);
        span.record("bulk_checked", checks.len());
        let bulk = if checks.is_empty() {
            Default::default()
        } else {
            self.companies_repository
                .bulk_email_messages(link, checks, deadline)
                .await?
        };
        let view = rank_correspondents(drafts, &bulk, link, since, internal);
        span.record("domains", view.total_domains);
        Ok(view)
    }
}
