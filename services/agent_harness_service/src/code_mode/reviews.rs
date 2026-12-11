//! Compose persistent reviews with existing tool actions and the session queue.
use agent_runtime_protocol_core::review::ReviewUpdatedNotification;
use ai_toolset::RequestContext;
use async_trait::async_trait;
use import_core::ports::UnreviewableRun;
use import_core::service::WorkspaceImporter;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Serialize, de::DeserializeOwned};
use std::sync::Arc;
use {agent_code_mode_core::CodeModeError, agent_code_mode_core::reviews::*};
use {
    agent_session_core::model::AgentSessionId,
    agent_session_core::ports::AgentSessionNotificationRecipient,
    agent_session_core::ports::AgentSessionRepo, agent_session_core::service::AgentSessionService,
};
use {
    import_core::models::NotionImportReport, import_core::models::NotionWriteChoices,
    import_core::models::RunStatus,
};

pub mod crm_deletion;
#[cfg(test)]
mod test;

/// An import review can be approved only when its plan is ready and still
/// held by that review: never while it is being planned, and never a plan
/// made again under another review.
fn plan_approvable(report: &NotionImportReport, review: uuid::Uuid) -> bool {
    report.review_id == Some(review) && report.status == Some(RunStatus::Ready)
}

/// The source of an import review's one draft, fixed at presentation.
fn import_source(
    record: &ReviewRecord,
) -> Result<import_core::models::ImportSource, CodeModeError> {
    match &record.items {
        ReviewItems::Import(items) => {
            let [item] = &**items;
            Ok(item.draft.source.into())
        }
        _ => Err(CodeModeError::Invalid(
            "This is not an import review.".into(),
        )),
    }
}

/// What the agent hears when an import plan could not be tied to its review.
/// A run that cannot take a review is refused with its reason, so the agent
/// tells the user instead of presenting an empty plan.
fn attach_error(
    review: uuid::Uuid,
    source: import_core::models::ImportSource,
    error: import_core::ports::ImportError,
) -> CodeModeError {
    match error {
        import_core::ports::ImportError::RunNotReviewable(refusal) => {
            tracing::info!(refusal = ?refusal, %review, "saved import review refused");
            CodeModeError::Unpresentable(format!(
                "Review {review} was not presented: {}. Tell the user why instead of presenting it again.",
                refusal.describe(source)
            ))
        }
        error => {
            tracing::warn!(error = ?error, %review, "could not tie the import plan to its review");
            CodeModeError::Invalid(format!(
                "Review {review} was saved, but its import plan could not be attached. Read this review to retry."
            ))
        }
    }
}

/// The agent hears why an import review cannot be shown, and tells the user.
/// Nothing was saved, so the message names no review.
fn refused(source: import_core::models::ImportSource, refusal: &UnreviewableRun) -> CodeModeError {
    tracing::info!(refusal = ?refusal, "import review refused before it was saved");
    CodeModeError::Invalid(format!(
        "The import review was not created: {}. Tell the user why instead of presenting it again.",
        refusal.describe(source)
    ))
}

/// What a reviewed import's failed start means for the review: a refusal
/// or a failure that left the plan as it was is not approvable (the item
/// goes back to pending); anything later may have started the write.
fn start_error(
    source: import_core::models::ImportSource,
    error: import_core::ports::ImportError,
) -> CodeModeError {
    match error {
        import_core::ports::ImportError::RunNotReviewable(refusal) => CodeModeError::NotApprovable(
            format!("The import was not started: {}.", refusal.describe(source)),
        ),
        // Refused before anything about the plan changed: the import is not
        // rolled out to this user. The item goes back to pending.
        import_core::ports::ImportError::NotRolledOut(source) => {
            CodeModeError::NotApprovable(format!(
                "The import was not started: the {label} import is in early access and not turned on for this account yet. Nothing was imported; tell the user plainly and do not retry.",
                label = source.label()
            ))
        }
        // Failed before anything about the plan changed: approving again is
        // safe. Said from the failure's kind; the detail stays in the trace.
        import_core::ports::ImportError::NotStarted(error) => {
            tracing::warn!(error = ?error, "the reviewed import did not start");
            let reason = import_core::models::explain_failure(
                Some(import_core::service::failure_kind(&error)),
                source,
            );
            CodeModeError::NotApprovable(format!(
                "The import did not start: {reason}. Approve it again once that is fixed."
            ))
        }
        // The write was held, so it carries on by itself (or is given up on
        // and reported); approving again would be refused.
        error => {
            tracing::warn!(error = ?error, "the reviewed import may not have started");
            let reason = import_core::models::explain_failure(
                Some(import_core::service::failure_kind(&error)),
                source,
            );
            CodeModeError::Invalid(format!(
                "The import may have started ({reason}). It carries on by itself or reports why it stopped; check its progress instead of approving it again."
            ))
        }
    }
}

pub struct Actions<S, L, H> {
    pub sessions: S,
    /// Where each save is announced to the session's viewers.
    pub log: L,
    pub harness: Arc<H>,
    pub context: agent_tools::ToolServiceContext,
    pub tools: Arc<agent_tools::AiToolSet>,
    /// Counts and deletes CRM deletion reviews as their person.
    pub crm_deletions: Arc<dyn crm_deletion::CrmDeletionReviews>,
}
#[async_trait]
impl<S, L, H> ReviewActions for Actions<S, L, H>
where
    S: AgentSessionRepo + agent_session_core::ports::ActiveSessionTurn,
    L: AgentSessionService + Send + Sync + 'static,
    H: AgentSessionNotificationRecipient,
{
    async fn session(&self, session: AgentSessionId) -> Result<ReviewSession, CodeModeError> {
        let row = self
            .sessions
            .get(session)
            .await
            .map_err(|_| CodeModeError::NotFound)?;
        Ok(ReviewSession {
            owner: row
                .owner_user()
                .cloned()
                .map_err(|_| CodeModeError::Forbidden)?,
            archived: row.is_archived(),
            prompter: self
                .sessions
                .turn_prompter(session)
                .await
                .map_err(|error| CodeModeError::Storage(rootcause::report!(error).into()))?,
            active_turn: self
                .sessions
                .active_turn(session)
                .await
                .map_err(|error| CodeModeError::Storage(rootcause::report!(error).into()))?,
        })
    }
    async fn approvable(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<bool, CodeModeError> {
        if record.kind() != ReviewKind::Import {
            return Ok(true);
        }
        let report = self
            .import_report(account_holder, import_source(record)?)
            .await?;
        Ok(plan_approvable(&report, record.id.0))
    }
    async fn released(
        &self,
        owner: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        if record.kind() != ReviewKind::Import {
            return Ok(());
        }
        self.import_service()?
            .release_workspace_review(owner, import_source(record)?, record.id.0)
            .await
            .map_err(|error| CodeModeError::Storage(rootcause::report!(error).into()))
    }
    async fn presentable(
        &self,
        owner: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        if record.kind() != ReviewKind::Import {
            return Ok(());
        }
        let source = import_source(record)?;
        let report = self.import_report(owner, source).await?;
        let refusal = match report.status {
            None => Some(UnreviewableRun::Missing),
            Some(status) => UnreviewableRun::of(status, report.error_kind),
        };
        match refusal {
            Some(refusal) => Err(refused(source, &refusal)),
            None => Ok(()),
        }
    }
    async fn prepare(&self, record: &mut ReviewRecord) -> Result<(), CodeModeError> {
        let counted = match &record.items {
            ReviewItems::CrmDeletion(items) => {
                let [item] = &**items;
                self.crm_deletions.count(record, &item.draft).await?
            }
            _ => return Ok(()),
        };
        record.items.recount(0, counted)
    }
    async fn delete_crm_records(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionAttempt, CodeModeError> {
        self.crm_deletions
            .delete(account_holder, record, draft)
            .await
    }
    async fn send_email(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        draft: &EmailDraft,
    ) -> Result<EmailResult, CodeModeError> {
        self.user_action(account_holder, "SendEmail", draft).await
    }
    async fn create_calendar_event(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        draft: &CalendarDraft,
    ) -> Result<CalendarResult, CodeModeError> {
        self.user_action(account_holder, "CreateCalendarEvent", draft)
            .await
    }
    async fn start_import(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
        draft: &ImportDraft,
    ) -> Result<ImportResult, CodeModeError> {
        let source = import_core::models::ImportSource::from(draft.source);
        if source != import_source(record)? {
            return Err(CodeModeError::Invalid(
                "The import source cannot change after presentation.".into(),
            ));
        }
        self.import_service()?
            .approve_workspace_dependencies(account_holder, source, record.id.0, &draft.excluded)
            .await
            .map_err(|error| CodeModeError::Invalid(error.to_string()))?;
        self.import_service()?
            .start_workspace_write(
                account_holder,
                source,
                record.id.0,
                NotionWriteChoices {
                    excluded: draft.excluded.clone(),
                    copy_skipped: draft.copy_skipped.clone(),
                    shared: draft.shared.clone(),
                    personal: draft.personal.clone(),
                },
            )
            .await
            .map_err(|error| start_error(source, error))
    }
    async fn normalize(&self, record: &mut ReviewRecord) -> Result<bool, CodeModeError> {
        let ReviewItems::Import(items) = &mut record.items else {
            return Ok(false);
        };
        let [item] = &mut **items;
        let dependencies = self
            .import_service()?
            .review_workspace_dependencies(
                &record.acting_user,
                item.draft.source.into(),
                record.id.0,
                &item.draft.excluded,
                false,
            )
            .await
            .map_err(|error| CodeModeError::Invalid(error.to_string()))?;
        let changed = item.draft.excluded != dependencies.excluded || dependencies.needs_receipt;
        item.draft.excluded = dependencies.excluded;
        Ok(changed)
    }

    async fn present(
        &self,
        owner: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        if record.kind() == ReviewKind::Import {
            let source = import_source(record)?;
            // The plan is tied to the review before the card appears, so the
            // card never shows a plan it cannot approve.
            self.import_service()?
                .attach_workspace_review(owner, source, record.id.0, record.session_id)
                .await
                .map_err(|error| attach_error(record.id.0, source, error))?;
        }
        self.harness.present_tool(
            record.session_id,
            owner.clone(),
            agent_session_core::model::SessionToolPresentation {
                tool_call_id: format!("review_{}", record.id.0),
                title: agent_session_core::model::PRESENT_REVIEW_TITLE.into(),
                raw_input: serde_json::json!({"reviewId": record.id, "kind": record.kind(), "title": record.title}),
                raw_output: serde_json::json!({"reviewId": record.id, "message": "Presented to the user"}),
            },
        ).await.map_err(|_| CodeModeError::Invalid(format!("Review {} was saved, but presentation is pending. Read this review to retry presentation without creating another draft.", record.id.0)))
    }
    async fn announce_update(&self, record: &ReviewRecord) -> Result<(), CodeModeError> {
        if let ReviewItems::Import(items) = &record.items {
            let [item] = &**items;
            self.import_service()?
                .review_workspace_dependencies(
                    &record.acting_user,
                    item.draft.source.into(),
                    record.id.0,
                    &item.draft.excluded,
                    true,
                )
                .await
                .map_err(|error| CodeModeError::Invalid(error.to_string()))?;
        }
        let update = ReviewUpdatedNotification {
            review_id: record.id.0,
            revision: record.revision,
        };
        self.log
            .record_unprojected_frame(record.session_id, update.to_server_message())
            .await
            .map_err(|error| CodeModeError::Storage(rootcause::report!(error).into()))
    }
    async fn present_view(
        &self,
        owner: &MacroUserIdStr<'static>,
        session: agent_session_core::model::AgentSessionId,
        view: &PresentedView,
    ) -> Result<(), CodeModeError> {
        self.harness
            .present_tool(
                session,
                owner.clone(),
                agent_session_core::model::SessionToolPresentation {
                    tool_call_id: format!("view_{}", view.id),
                    title: agent_session_core::model::PRESENT_VIEW_TITLE.into(),
                    raw_input: serde_json::json!({"view": view.view}),
                    // Readers render the decoded view from the result, as
                    // they do a DisplayResults result.
                    raw_output: serde_json::json!({"view": view.view}),
                },
            )
            .await
            .map_err(|_| {
                CodeModeError::Invalid(
                    "The view was not presented: the session could not take it. Present it again."
                        .into(),
                )
            })
    }
}

impl<S, L, H> Actions<S, L, H> {
    fn import_service(&self) -> Result<&agent_tools::ToolImportService, CodeModeError> {
        self.context
            .import_tool_context
            .service
            .as_deref()
            .ok_or_else(|| CodeModeError::Invalid("Imports are not available here.".into()))
    }

    async fn import_report(
        &self,
        owner: &MacroUserIdStr<'static>,
        source: import_core::models::ImportSource,
    ) -> Result<NotionImportReport, CodeModeError> {
        self.import_service()?
            .workspace_import_report(owner, source)
            .await
            .map_err(|error| {
                tracing::warn!(error = ?error, "could not read the notion import report");
                CodeModeError::Invalid("The import's report could not be read.".into())
            })
    }

    /// Run a user tool with a reviewed draft and decode its confirmed response.
    async fn user_action<Draft: Serialize, Response: DeserializeOwned>(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        name: &str,
        draft: &Draft,
    ) -> Result<Response, CodeModeError> {
        let arguments = serde_json::to_value(draft)
            .map_err(|_| CodeModeError::Invalid("Could not submit the reviewed action.".into()))?;
        let mut context = self.context.clone();
        context.usage_context = ai_usage_core::UsageContext::new(
            ai_usage_core::AiFeature::AgentSession,
            account_holder.clone(),
        );
        let result = self
            .tools
            .try_user_tool_call(
                context,
                RequestContext::new(account_holder.clone()),
                name,
                &arguments,
            )
            .await
            .map_err(|_| CodeModeError::Invalid("Could not submit the reviewed action.".into()))?
            .map_err(|_| {
                CodeModeError::Invalid(
                    "The reviewed action did not return a confirmed outcome.".into(),
                )
            })?;
        match result {
            ai_toolset::tool_object::UserToolResponse::UserAction(value) => {
                serde_json::from_value(value).map_err(|_| {
                    tracing::warn!(
                        tool = name,
                        "reviewed action returned an unexpected response"
                    );
                    CodeModeError::Invalid(
                        "The reviewed action did not return a confirmed outcome.".into(),
                    )
                })
            }
            _ => Err(CodeModeError::Invalid(
                "The action was not completed.".into(),
            )),
        }
    }
}
