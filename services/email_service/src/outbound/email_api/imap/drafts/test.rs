use super::*;

#[tokio::test]
async fn only_typed_pre_data_failure_is_definite_not_a_generic_engine_failure() {
    for (error, expected_reason) in [
        (
            models::Error::SendUnavailable,
            Some(SendRejectionReason::ConnectionUnavailable),
        ),
        (
            models::Error::SendRejected,
            Some(SendRejectionReason::ProviderRejected),
        ),
        (models::Error::ConnectionUnavailable, None),
    ] {
        let result = submit_engine_response(Err(error)).await;
        if let Some(expected_reason) = expected_reason {
            assert!(
                matches!(result, Err(EmailApiError::SendRejected {reason, ..}) if reason == expected_reason)
            );
        } else {
            assert!(matches!(result, Err(EmailApiError::Transient { .. })));
        }
    }
}

#[tokio::test]
async fn a_missing_draft_response_can_follow_smtp_acceptance() {
    let missing = submit_engine_response(Err(models::Error::NotFound)).await;
    assert_eq!(missing, Ok(SubmissionOutcome::Unknown));
}

#[tokio::test]
async fn a_lost_lease_or_a_stopping_engine_is_replayed() {
    // The engine commits Unknown before the SMTP terminator, so neither
    // refusal can follow a send it may have made.
    for error in [models::Error::Conflict, models::Error::ShuttingDown] {
        let result = submit_engine_response(Err(error)).await;
        assert!(
            matches!(result, Err(EmailApiError::Transient { .. })),
            "{error:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn an_invalid_draft_can_follow_smtp_acceptance() {
    let result = submit_engine_response(Err(models::Error::Invalid)).await;
    assert_eq!(result, Ok(SubmissionOutcome::Unknown));
}

#[tokio::test]
async fn health_bookkeeping_cannot_replace_an_accepted_submission() {
    let result = submit_engine_response(Ok(serde_json::json!("accepted"))).await;
    assert_eq!(result, Ok(SubmissionOutcome::Accepted));
}

fn gateway(
    engine: std::sync::Arc<super::super::fake::FakeImapEngine>,
    db: sqlx::PgPool,
) -> ImapMailboxGateway {
    ImapMailboxGateway {
        engine,
        class: models::OperationClass::Interactive,
        health: email::outbound::mailbox_pg::PgMailboxSync::new(
            db,
            email::domain::models::UserProvider::Imap,
        ),
    }
}

async fn submit_engine_response(
    reply: Result<serde_json::Value, models::Error>,
) -> Result<SubmissionOutcome, EmailApiError> {
    use sqlx::postgres::PgPoolOptions;

    let engine = super::super::fake::FakeImapEngine::new();
    engine.reply("submit", reply);
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 1,
        grant_generation: 1,
    };
    let db = PgPoolOptions::new()
        .connect_lazy("postgres://unused:unused@localhost/unused")
        .unwrap();
    db.close().await;
    let result = gateway(engine.clone(), db)
        .submit_draft(mailbox, &ProviderId::new("draft").unwrap())
        .await;
    let calls = engine.calls_to("submit");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].args["id"], "draft");
    result
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn smtp_recipient_refusal_reaches_the_gateway_without_a_recipient_address(db: sqlx::PgPool) {
    let engine = super::super::fake::FakeImapEngine::new();
    engine.reply(
        "submit",
        Ok(serde_json::json!({"rejected":{"refusal":{
            "phase":"recipient", "recipient_index":1, "reply_class":"permanent"
        }}})),
    );
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 1,
        grant_generation: 1,
    };
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, grant_generation)
            VALUES ($1, 'macro|imap@example.com', 'imap-owner', 'imap@example.com', 'IMAP', 1)
        "#,
        mailbox.link_id,
    ).execute(&db).await.unwrap();
    let result = gateway(engine, db)
        .submit_draft(mailbox, &ProviderId::new("draft").unwrap())
        .await;
    assert!(matches!(
        result,
        Err(EmailApiError::SendRejected {
            reason: SendRejectionReason::ProviderRejected,
            refusal: Some(models::SubmissionRefusal {
                phase: models::SubmissionRefusalPhase::Recipient,
                recipient_index: Some(1),
                reply_class: Some(models::SubmissionRefusalClass::Permanent)
            }),
            ..
        })
    ));
}

#[test]
fn uploads_cannot_cross_mailbox_bindings_or_become_http_targets() {
    let mailbox = MailboxKey {
        link_id: Uuid::from_u128(1),
        sync_generation: 1,
        grant_generation: 1,
    };
    let other = MailboxKey {
        link_id: Uuid::from_u128(2),
        sync_generation: 1,
        grant_generation: 1,
    };
    let session = upload(
        mailbox,
        models::UploadSession {
            id: Uuid::from_u128(3),
            expires_at: chrono::Utc::now(),
            next_offset: 0,
            attachment: None,
        },
    );
    assert_eq!(
        upload_id(mailbox, &session.url).unwrap(),
        Uuid::from_u128(3)
    );
    assert_eq!(
        upload_id(other, &session.url),
        Err(EmailApiError::Forbidden)
    );
    assert_eq!(
        upload_id(
            mailbox,
            &UploadUrl::new("https://169.254.169.254/latest/meta-data".into())
        ),
        Err(EmailApiError::Forbidden)
    );
}

#[tokio::test]
async fn mailbox_gateway_preserves_the_engine_retry_hint_and_the_short_local_busy_origin() {
    use sqlx::postgres::PgPoolOptions;
    for (error, seconds, local) in [
        (
            models::Error::RateLimited {
                retry_after_seconds: 7,
            },
            7,
            false,
        ),
        (models::Error::AccountBusy, 5, true),
    ] {
        let engine = super::super::fake::FakeImapEngine::new();
        engine.reply("folders", Err(error));
        let mailbox = MailboxKey {
            link_id: Uuid::now_v7(),
            sync_generation: 1,
            grant_generation: 1,
        };
        let db = PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@localhost/unused")
            .unwrap();
        db.close().await;
        let error = gateway(engine, db).folders(mailbox).await.unwrap_err();
        assert!(
            matches!(error, EmailApiError::RateLimited { retry_after:Some(delay), origin } if delay.as_secs() == seconds && matches!(origin, RateLimitOrigin::Local) == local)
        );
    }
}
