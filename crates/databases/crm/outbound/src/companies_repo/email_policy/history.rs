//! Bounded history pages and their conditional durable continuation.
use super::*;
use crm_core::{email_policy_work::*, email_privacy::EmailContributionMailbox};

impl EmailPolicyWorkRepository for CompaniesRepositoryImpl {
    type History = PgEmailPolicyTransaction;
    type Source = PgEmailPolicySourceTransaction;

    async fn open_history(
        &self,
        request: &EmailPolicyWorkRequest,
    ) -> Result<Option<Self::History>, CrmError> {
        self.open_email_policy(
            request.team_id,
            &request.user_id,
            OpenEmailPolicy::Existing {
                link_id: request.link_id,
                consent_incarnation: request.generation.consent_incarnation,
            },
        )
        .await
    }
    async fn open_source_policy(
        &self,
        team: Uuid,
        candidate: &EmailPolicySourceCandidate,
    ) -> Result<Option<Self::History>, CrmError> {
        self.open_email_policy(
            team,
            &candidate.reference.user_id,
            OpenEmailPolicy::Existing {
                link_id: candidate.link_id,
                consent_incarnation: candidate.generation.consent_incarnation,
            },
        )
        .await
    }
    async fn next_source_event(&self) -> Result<Option<Self::Source>, CrmError> {
        self.next_email_policy_source_event().await
    }
}

impl CompaniesRepositoryImpl {
    /// Called inside a privacy edit's transaction after its exclusive team lock.
    pub(in crate::companies_repo) async fn schedule_contribution_history(
        conn: &mut sqlx::PgConnection,
        team: Uuid,
        user: Option<&str>,
        link: Option<Uuid>,
    ) -> Result<(), CrmError> {
        // Clear superseded different-owner rows on (team_id, link_id) in separate
        // index-backed statements so the deletes are visible before schedule.sql upserts.
        sqlx::query!(
            r#"WITH c AS MATERIALIZED (
                   SELECT team_id, user_id, owner_kind, link_id
                   FROM crm_email_consent
                   WHERE team_id = $1 AND ($2::text IS NULL OR user_id = $2)
                     AND (enabled OR selected_enabled) AND consent_incarnation IS NOT NULL
               )
               DELETE FROM crm_email_policy_work w
               USING c
               WHERE w.team_id = c.team_id AND w.link_id = c.link_id
                 AND (w.user_id <> c.user_id OR w.owner_kind <> c.owner_kind)"#,
            team,
            user
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            r#"WITH c AS MATERIALIZED (
                   SELECT team_id, user_id, owner_kind, link_id
                   FROM crm_email_consent
                   WHERE team_id = $1 AND ($2::text IS NULL OR user_id = $2)
                     AND (enabled OR selected_enabled)
               )
               DELETE FROM crm_email_backfill_outbox o
               USING c
               WHERE o.team_id = c.team_id AND o.mailbox_link_id = c.link_id
                 AND (o.user_id <> c.user_id OR o.owner_kind <> c.owner_kind)"#,
            team,
            user
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query_file!(
            "src/companies_repo/email_policy/schedule.sql",
            team,
            user,
            Self::current_traceparent(),
            Uuid::now_v7(),
            link
        )
        .execute(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }
}

impl PgEmailPolicyTransaction {
    pub(super) async fn publish_history_work(
        &mut self,
        work_id: Uuid,
        traceparent: Option<&str>,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $2 AND (user_id <> $3 OR owner_kind <> $4)",
            self.team,
            self.state.link_id,
            self.user,
            self.owner_kind.as_db_str()
        )
        .execute(&mut *self.tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            r#"INSERT INTO crm_email_backfill_outbox
               (team_id, user_id, owner_kind, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id, traceparent)
               VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8)
               ON CONFLICT (team_id, mailbox_link_id) DO UPDATE SET
                   user_id = EXCLUDED.user_id, owner_kind = EXCLUDED.owner_kind,
                   link_id = EXCLUDED.link_id,
                   consent_incarnation = EXCLUDED.consent_incarnation, policy_version = EXCLUDED.policy_version,
                   work_id = EXCLUDED.work_id, traceparent = EXCLUDED.traceparent, requested_at = now()"#,
            self.team,
            self.user,
            self.owner_kind.as_db_str(),
            self.state.link_id,
            self.state.generation.consent_incarnation,
            self.state.generation.policy_version,
            work_id,
            traceparent
        ).execute(&mut *self.tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }
}

impl EmailPolicyHistoryTransaction for PgEmailPolicyTransaction {
    async fn history_mailbox(&mut self) -> Result<Option<EmailContributionMailbox>, CrmError> {
        match self.owner_kind {
            crm_core::email_privacy::EmailConsentOwnerKind::Member => sqlx::query_as!(
                EmailContributionMailbox,
                r#"SELECT id AS link_id, email_address FROM email_links
                   WHERE id = $1 AND macro_id = $2 AND deleting_at IS NULL
                     AND disconnect_requested_at IS NULL AND NOT needs_reauth"#,
                self.state.link_id,
                self.user
            )
            .fetch_optional(&mut *self.tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into())),
            crm_core::email_privacy::EmailConsentOwnerKind::Shared => sqlx::query_as!(
                EmailContributionMailbox,
                r#"SELECT l.id AS link_id, l.email_address
                   FROM email_links l
                   JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                   WHERE l.id = $1 AND l.macro_id = $2 AND l.deleting_at IS NULL
                     AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                     AND EXISTS (
                         SELECT 1
                         FROM (
                             SELECT primary_macro_id
                             FROM macro_user_links
                             WHERE link_id = l.id AND child_macro_id = l.macro_id
                             OFFSET 0
                         ) mul
                         JOIN LATERAL (
                             SELECT 1
                             FROM team_user tu
                             WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $3
                             OFFSET 0
                         ) tu ON TRUE
                     )"#,
                self.state.link_id,
                self.user,
                self.team
            )
            .fetch_optional(&mut *self.tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into())),
        }
    }

    async fn history_work(&mut self) -> Result<Option<EmailPolicyHistoryWork>, CrmError> {
        let Some(row) = sqlx::query!(
            r#"SELECT work_id, link_id, consent_incarnation, policy_version, after_contact_address, received_pass
               FROM crm_email_policy_work WHERE team_id = $1 AND link_id = $3 AND user_id = $2"#,
            self.team, self.user, self.state.link_id
        ).fetch_optional(&mut *self.tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))? else { return Ok(None) };
        Ok(Some(EmailPolicyHistoryWork {
            request: EmailPolicyWorkRequest {
                team_id: self.team,
                user_id: self.user.clone(),
                link_id: row.link_id,
                work_id: row.work_id,
                generation: EmailPolicyGeneration {
                    consent_incarnation: row.consent_incarnation,
                    policy_version: row.policy_version,
                },
            },
            cursor: EmailPolicyHistoryCursor {
                after_contact_address: row.after_contact_address,
                received_pass: row.received_pass,
            },
        }))
    }

    async fn history_contacts(
        &mut self,
        after: Option<&str>,
    ) -> Result<Vec<EmailPolicyHistoryContact>, CrmError> {
        // No normalization or eligibility predicate before LIMIT: misses also
        // advance, and the existing unique mailbox/address index bounds work.
        sqlx::query_as!(
            EmailPolicyHistoryContact,
            r#"SELECT email_address AS address, name FROM email_contacts
               WHERE link_id = $1 AND email_address > COALESCE($2, '')
               ORDER BY email_address LIMIT 100"#,
            self.state.link_id,
            after
        )
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    async fn finish_history_page(
        &mut self,
        request: &EmailPolicyWorkRequest,
        expected: &EmailPolicyHistoryCursor,
        next: Option<&EmailPolicyHistoryCursor>,
    ) -> Result<bool, CrmError> {
        if request.generation.consent_incarnation != self.state.generation.consent_incarnation
            || request.link_id != self.state.link_id
            || request.team_id != self.team
            || request.user_id != self.user
        {
            return Ok(false);
        }
        if let Some(next) = next {
            if request.generation != self.state.generation
                || (expected.received_pass && !next.received_pass)
            {
                return Ok(false);
            }
            let changed = sqlx::query!(
                r#"UPDATE crm_email_policy_work SET after_contact_address = $8, received_pass = $9
                   WHERE team_id = $1 AND link_id = $10 AND user_id = $2 AND work_id = $3
                     AND consent_incarnation = $4 AND policy_version = $5
                     AND after_contact_address IS NOT DISTINCT FROM $6 AND received_pass = $7
                     AND (($9 AND NOT $7) OR ($9 = $7 AND $8::text > COALESCE(after_contact_address, '')))"#,
                self.team,
                self.user,
                request.work_id,
                request.generation.consent_incarnation,
                request.generation.policy_version,
                expected.after_contact_address,
                expected.received_pass,
                next.after_contact_address,
                next.received_pass,
                self.state.link_id
            )
            .execute(&mut *self.tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .rows_affected();
            if changed == 0 {
                return Ok(false);
            }
            let traceparent = CompaniesRepositoryImpl::current_traceparent();
            self.publish_history_work(request.work_id, traceparent.as_deref())
                .await?;
        } else {
            let changed = sqlx::query!(
                r#"DELETE FROM crm_email_policy_work WHERE team_id = $1 AND link_id = $8 AND user_id = $2
                   AND work_id = $3 AND consent_incarnation = $4 AND policy_version = $5
                   AND after_contact_address IS NOT DISTINCT FROM $6 AND received_pass = $7"#,
                self.team,
                self.user,
                request.work_id,
                request.generation.consent_incarnation,
                request.generation.policy_version,
                expected.after_contact_address,
                expected.received_pass,
                self.state.link_id
            )
            .execute(&mut *self.tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .rows_affected();
            if changed == 0 {
                return Ok(false);
            }
            sqlx::query!(
                r#"DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $6 AND user_id = $2
                   AND work_id = $3 AND consent_incarnation = $4 AND policy_version = $5"#,
                self.team,
                self.user,
                request.work_id,
                request.generation.consent_incarnation,
                request.generation.policy_version,
                self.state.link_id
            )
            .execute(&mut *self.tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        Ok(true)
    }
}

impl EmailPolicySourceWorkerTransaction for PgEmailPolicySourceTransaction {
    fn adopt_trace(&self, span: &tracing::Span) {
        use tracing_opentelemetry::OpenTelemetrySpanExt;
        if let Some(parent) = &self.event.traceparent {
            let carrier =
                std::collections::HashMap::from([("traceparent".to_string(), parent.clone())]);
            let context = opentelemetry::global::get_text_map_propagator(|p| p.extract(&carrier));
            let _ = span.set_parent(context);
        }
    }

    async fn source_candidates(
        &mut self,
        references: &[EmailPolicySourceReference],
    ) -> Result<Vec<EmailPolicySourceCandidate>, CrmError> {
        if references.len() > 100 {
            return Err(CrmError::InvalidRequest(
                "source page exceeds its bound".into(),
            ));
        }
        let users: Vec<_> = references.iter().map(|r| r.user_id.clone()).collect();
        let revisions: Vec<_> = references.iter().map(|r| r.revision).collect();
        let links: Vec<_> = references.iter().map(|r| r.link_id).collect();
        let rows = sqlx::query!(
            r#"SELECT r.user_id AS "user_id!", r.revision AS "revision!",
                      c.link_id AS "link_id!", c.consent_incarnation AS "consent_incarnation!",
                      c.policy_version
               FROM unnest($2::text[], $3::bigint[], $4::uuid[]) r(user_id, revision, link_id)
               LEFT JOIN LATERAL (
                   SELECT link_id FROM crm_email_rule_revisions
                   WHERE r.link_id IS NULL AND team_id = $1 AND user_id = r.user_id AND revision = r.revision
                   OFFSET 0
               ) rev ON TRUE
               CROSS JOIN LATERAL (
                   SELECT link_id, consent_incarnation, policy_version FROM crm_email_consent
                   WHERE team_id = $1 AND link_id = COALESCE(r.link_id, rev.link_id)
                     AND user_id = r.user_id AND active_rule_revision = r.revision
                     AND mode = 'selected' AND selected_enabled AND consent_incarnation IS NOT NULL
                   OFFSET 0
               ) c"#,
            self.event.team_id,
            &users,
            &revisions,
            &links as &[Option<Uuid>]
        )
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(rows
            .into_iter()
            .map(|r| EmailPolicySourceCandidate {
                reference: EmailPolicySourceReference {
                    user_id: r.user_id,
                    revision: r.revision,
                    link_id: Some(r.link_id),
                },
                link_id: r.link_id,
                generation: EmailPolicyGeneration {
                    consent_incarnation: r.consent_incarnation,
                    policy_version: r.policy_version,
                },
            })
            .collect())
    }
}
