use super::*;
use ai_usage_core::service::UsageServiceImpl;
use ai_usage_core::{
    AiFeature, CompletionUsage, SYSTEM_USER_ID, Usage, UsageApiParams, UsageContext,
};
use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

fn completion(feature: AiFeature, model: &str, input: u64, output: u64) -> CompletionUsage {
    CompletionUsage {
        feature,
        user: SYSTEM_USER_ID.clone(),
        entity: None,
        agent_api_key_id: None,
        agent_session_id: None,
        agent_user_id: None,
        routine: None,
        cost: Usage {
            amount: UsageAmount::Tokens {
                input,
                output,
                cache_read: 0,
                cache_write: 0,
            },
            model: model.to_string(),
            price: None,
            created_at: Utc::now(),
        },
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn seeded_pricing_is_available(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let price = repo.get_pricing("claude-opus-4-8").await.unwrap();
    assert_eq!(
        price,
        Some(ModelPricing::Tokens {
            input: 5.0,
            output: 25.0,
            cache_read: Some(0.5),
            cache_write: Some(6.25),
        })
    );
    let price = repo.get_pricing("claude-opus-5").await.unwrap();
    assert_eq!(
        price,
        Some(ModelPricing::Tokens {
            input: 5.0,
            output: 25.0,
            cache_read: Some(0.5),
            cache_write: Some(6.25),
        })
    );
    let price = repo.get_pricing("claude-opus-5-5").await.unwrap();
    assert_eq!(
        price,
        Some(ModelPricing::Tokens {
            input: 4.0,
            output: 20.0,
            cache_read: Some(0.2),
            cache_write: Some(5.0),
        })
    );
    assert_eq!(
        repo.get_pricing("whisper-1").await.unwrap(),
        Some(ModelPricing::Audio { per_minute: 0.006 })
    );
    assert_eq!(
        repo.get_pricing("tavily").await.unwrap(),
        Some(ModelPricing::ProviderCredits { per_credit: 0.008 })
    );
    let price = repo
        .get_pricing("gemini-2.5-flash-image")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        price,
        ModelPricing::Tokens {
            input: 0.30,
            output: 30.0,
            cache_read: None,
            cache_write: None,
        }
    );
    let cost = ai_usage_core::Price::compute(
        price,
        UsageAmount::Tokens {
            input: 100,
            output: 1290,
            cache_read: 0,
            cache_write: 0,
        },
    )
    .unwrap();
    assert!((cost.total - 0.03873).abs() < 0.000001);
    assert_eq!(repo.get_pricing("nonexistent-model").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gemini_4_global_standard_rates_bill_cached_input_and_thoughts(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    for (model, input, cached, output, expected_total) in [
        ("gemini-4-neon", 3.0, 0.15, 15.0, 0.000204),
        ("gemini-4-carbon", 4.0, 0.20, 20.0, 0.000272),
    ] {
        let pricing = repo.get_pricing(model).await.unwrap().unwrap();
        assert_eq!(
            pricing,
            ModelPricing::Tokens {
                input,
                output,
                cache_read: Some(cached),
                cache_write: None,
            }
        );
        let cost = ai_usage_core::Price::compute(
            pricing,
            UsageAmount::Tokens {
                input: 30,
                output: 2 + 5,
                cache_read: 60,
                cache_write: 0,
            },
        )
        .unwrap();
        assert!((cost.total - expected_total).abs() < 0.00000001, "{model}");
    }
}

/// Usage on an agent's own key references that key, and forgetting the key
/// keeps the usage while dropping the reference.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn usage_references_the_agent_key_that_paid_for_it(pool: PgPool) {
    let key_id = sqlx::query_scalar!(
        r#"
        WITH owner_identity AS (
            INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES (gen_random_uuid(), 'owner@example.com', 'owner@example.com', 'stripe_owner')
            RETURNING id
        ), owner_profile AS (
            INSERT INTO "User" ("id", "email", "macro_user_id")
            SELECT 'macro|owner@example.com', 'owner@example.com', id FROM owner_identity
            RETURNING "id"
        ), agent AS (
            INSERT INTO bots (id, kind, name, handle, has_agent, owner_user_id)
            SELECT gen_random_uuid(), 'owned', 'Agent', 'agent', true, "id" FROM owner_profile
            RETURNING id
        )
        INSERT INTO agent_api_keys (
            bot_id, provider, key_ciphertext, encryption_version, kms_key_id, key_prefix
        )
        SELECT id, 'anthropic', '\x01'::bytea, 1, 'kms-key', 'sk-ant-' FROM agent
        RETURNING bot_id
        "#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let repo = PgUsageRepo::new(pool.clone());
    let mut row = completion(AiFeature::AgentSession, "claude-opus-5", 10, 20);
    row.agent_api_key_id = Some(key_id);
    repo.insert_usage(&row, false).await.unwrap();

    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert_eq!(rows[0].agent_api_key_id, Some(key_id));

    sqlx::query!("DELETE FROM agent_api_keys WHERE bot_id = $1", key_id)
        .execute(&pool)
        .await
        .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].agent_api_key_id, None);
}

/// What an agent session's turns and titles spend is recorded against the
/// session, so it sums per session; usage outside any session names none.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn agent_session_usage_rows_carry_their_session(pool: PgPool) {
    let service = UsageServiceImpl::new(PgUsageRepo::new(pool.clone()));
    let owner = MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap();
    let session = macro_uuid::generate_uuid_v7();
    let other_session = macro_uuid::generate_uuid_v7();
    let one_million_input = UsageAmount::Tokens {
        input: 1_000_000,
        output: 0,
        cache_read: 0,
        cache_write: 0,
    };
    for context in [
        UsageContext::new(AiFeature::NonBillableAgentSession, owner.clone())
            .with_agent_session(Some(session)),
        UsageContext::new(AiFeature::ChatRename, owner.clone())
            .with_entity(Some(session))
            .with_agent_session(Some(session)),
        UsageContext::new(AiFeature::AgentSession, owner.clone())
            .with_agent_session(Some(other_session)),
        UsageContext::new(AiFeature::Chat, owner.clone()),
    ] {
        service
            .record_now(context.into_event("claude-opus-5".into(), one_million_input))
            .await
            .unwrap();
    }

    let session_total = sqlx::query_scalar!(
        r#"SELECT SUM(total) AS "total!" FROM ai_usage WHERE agent_session_id = $1"#,
        session,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!((session_total - 10.0).abs() < 1e-3);

    let mut rows: Vec<_> = PgUsageRepo::new(pool)
        .query_usage(&UsageApiParams::default())
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.feature, row.agent_session_id))
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        vec![
            (AiFeature::Chat, None),
            (AiFeature::ChatRename, Some(session)),
            (AiFeature::AgentSession, Some(other_session)),
            (AiFeature::NonBillableAgentSession, Some(session)),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn insert_and_query_roundtrips(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);

    let mut row = completion(AiFeature::Chat, "claude-opus-4-8", 1_000_000, 1_000_000);
    row.cost.price = Price::compute(
        repo.get_pricing("claude-opus-4-8").await.unwrap().unwrap(),
        row.cost.amount,
    );
    repo.insert_usage(&row, true).await.unwrap();
    repo.insert_usage(
        &completion(AiFeature::Memory, "unknown-model", 10, 20),
        false,
    )
    .await
    .unwrap();

    let all = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert_eq!(all.len(), 2);

    let chat_only = repo
        .query_usage(&UsageApiParams {
            features: vec![AiFeature::Chat],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(chat_only.len(), 1);
    let priced = &chat_only[0];
    assert_eq!(priced.feature, AiFeature::Chat);
    assert!((priced.cost.price.as_ref().unwrap().total - 30.0).abs() < 1e-3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gemini_3_8_flash_is_priced_like_deepseek_v4p1_flash(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);

    assert_eq!(
        repo.get_pricing("google/gemini-3.8-flash").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 0.3,
            output: 1.2,
            cache_read: Some(0.03),
            cache_write: None,
        })
    );
}

/// Gemini 4 Hydrogen bills input and output at Gemini 3.8 Flash's discounted
/// $0.30 / $1.20. The input discount also applies to its cache reads, which
/// come to $0.015, half of Flash's $0.03.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gemini_4_hydrogen_bills_at_its_discounted_rates(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);

    assert_eq!(
        repo.get_pricing("google/gemini-4-hydrogen").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 0.3,
            output: 1.2,
            cache_read: Some(0.015),
            cache_write: None,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_pricing_recomputes_existing_rows_at_the_discounted_rate(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    repo.set_pricing(
        "discounted-model",
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        },
    )
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO ai_pricing_discount (model, input_discount_percent, output_discount_percent) VALUES ('discounted-model', 25, 50)"
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.insert_usage(
        &completion(
            AiFeature::Automation,
            "discounted-model",
            1_000_000,
            1_000_000,
        ),
        true,
    )
    .await
    .unwrap();

    repo.set_pricing(
        "discounted-model",
        ModelPricing::Tokens {
            input: 4.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        },
    )
    .await
    .unwrap();

    let after = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    let price = after[0].cost.price.as_ref().unwrap();
    // 1M input * $4/1M * 75% + 1M output * $8/1M * 50% = $3 + $4
    assert!((price.total - 7.0).abs() < 1e-3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_pricing_recomputes_existing_rows(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);

    // Record with an unknown model so price starts NULL.
    repo.insert_usage(
        &completion(AiFeature::Automation, "brand-new-model", 1_000_000, 0),
        true,
    )
    .await
    .unwrap();

    let before = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert!(before[0].cost.price.is_none());

    repo.set_pricing(
        "brand-new-model",
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        },
    )
    .await
    .unwrap();

    let after = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    let price = after[0].cost.price.as_ref().unwrap();
    assert!((price.total - 2.0).abs() < 1e-3); // 1M input * $2/1M = $2
    assert_eq!(
        repo.get_pricing("brand-new-model").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn counting_decisions_survive_repricing_and_remain_visible_to_analytics(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    let model = "counting-test-model";
    let row = completion(AiFeature::Chat, model, 1_000_000, 0);
    repo.insert_usage(&row, true).await.unwrap();
    repo.insert_usage(&row, false).await.unwrap();
    // Legacy writers omit the column, just like historical rows before migration.
    sqlx::query!(
        r#"INSERT INTO ai_usage (id, feature, user_id, model, input_tokens, output_tokens)
           VALUES ($1, 'chat', $2, $3, 1000000, 0)"#,
        macro_uuid::generate_uuid_v7(),
        row.user.as_ref(),
        model,
    )
    .execute(&pool)
    .await
    .unwrap();

    let before = sqlx::query!("SELECT id, count_usage FROM ai_usage ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(before.iter().filter(|row| row.count_usage).count(), 1);
    assert_eq!(before.len(), 3);

    for pricing in [
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        },
        ModelPricing::Audio { per_minute: 0.006 },
        ModelPricing::Tokens {
            input: 4.0,
            output: 16.0,
            cache_read: None,
            cache_write: None,
        },
    ] {
        repo.set_pricing(model, pricing).await.unwrap();
        let after = sqlx::query!("SELECT id, count_usage FROM ai_usage ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert!(before.iter().zip(&after).all(
            |(before, after)| before.id == after.id && before.count_usage == after.count_usage
        ));
        let all = repo.query_usage(&UsageApiParams::default()).await.unwrap();
        assert_eq!(
            all.len(),
            3,
            "admin analytics includes uncounted and legacy rows"
        );
        let expected = Price::compute(pricing, row.cost.amount);
        assert!(all.iter().all(|row| row.cost.price == expected));
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn query_filters_by_user(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);

    let mut other = completion(AiFeature::Chat, "claude-opus-4-8", 1, 1);
    other.user = MacroUserIdStr::try_from("macro|someone@example.com".to_string()).unwrap();
    repo.insert_usage(&other, true).await.unwrap();
    repo.insert_usage(&completion(AiFeature::Chat, "claude-opus-4-8", 1, 1), false)
        .await
        .unwrap();

    let only_other = repo
        .query_usage(&UsageApiParams {
            include_users: vec![
                MacroUserIdStr::try_from("macro|someone@example.com".to_string()).unwrap(),
            ],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(only_other.len(), 1);
    assert_eq!(only_other[0].user.as_ref(), "macro|someone@example.com");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pricing_resolves_provider_qualified_ids(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    assert_eq!(
        repo.get_pricing("anthropic/claude-opus-5").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 5.0,
            output: 25.0,
            cache_read: Some(0.5),
            cache_write: Some(6.25),
        })
    );
    assert_eq!(
        repo.get_pricing("claude-sonnet-5").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 2.0,
            output: 10.0,
            cache_read: Some(0.2),
            cache_write: Some(2.5),
        })
    );
    assert_eq!(
        repo.get_pricing("openai/gpt-6-astra").await.unwrap(),
        Some(ModelPricing::Tokens {
            input: 10.0,
            output: 50.0,
            cache_read: Some(1.0),
            cache_write: Some(12.5),
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn duration_usage_roundtrips_and_reprices_without_affecting_tokens(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let mut audio = completion(AiFeature::Dictation, "whisper-1", 0, 0);
    let amount = UsageAmount::Audio {
        duration: std::time::Duration::from_millis(90_500),
    };
    audio.cost.amount = amount;
    audio.cost.price = Price::compute(
        repo.get_pricing("whisper-1").await.unwrap().unwrap(),
        audio.cost.amount,
    );
    repo.insert_usage(&audio, false).await.unwrap();
    repo.insert_usage(
        &completion(AiFeature::Chat, "claude-opus-4-8", 1_000_000, 0),
        true,
    )
    .await
    .unwrap();

    let query = UsageApiParams {
        features: vec![AiFeature::Dictation],
        ..Default::default()
    };
    let rows = repo.query_usage(&query).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cost.amount, amount);
    assert!((rows[0].cost.price.unwrap().total - 0.00905).abs() < 1e-7);

    for rate in [None, Some(0.012)] {
        repo.set_pricing(
            "whisper-1",
            match rate {
                Some(per_minute) => ModelPricing::Audio { per_minute },
                None => ModelPricing::Tokens {
                    input: 0.0,
                    output: 0.0,
                    cache_read: None,
                    cache_write: None,
                },
            },
        )
        .await
        .unwrap();
        let rows = repo.query_usage(&query).await.unwrap();
        assert_eq!(rows[0].cost.amount, amount);
        match rate {
            None => assert!(rows[0].cost.price.is_none()),
            Some(rate) => {
                let price = rows[0].cost.price.unwrap();
                assert_eq!(price.pricing, ModelPricing::Audio { per_minute: rate });
                assert!((price.total - 0.0181).abs() < 1e-7);
            }
        }
    }
    let chat = repo
        .query_usage(&UsageApiParams {
            features: vec![AiFeature::Chat],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        chat[0].cost.amount,
        UsageAmount::Tokens {
            input: 1_000_000,
            output: 0,
            cache_read: 0,
            cache_write: 0,
        }
    );
    assert!(
        chat[0].cost.price.is_none(),
        "repricing another model must not touch chat rows"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn repricing_cannot_apply_audio_rates_to_token_usage(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    repo.insert_usage(
        &completion(AiFeature::Chat, "mixed-history", 1_000_000, 0),
        true,
    )
    .await
    .unwrap();
    repo.set_pricing("mixed-history", ModelPricing::Audio { per_minute: 0.006 })
        .await
        .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert!(rows[0].cost.price.is_none());
    repo.set_pricing(
        "mixed-history",
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: None,
            cache_write: None,
        },
    )
    .await
    .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert_eq!(rows[0].cost.price.unwrap().total, 2.0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_runs_usage_roundtrips_with_its_run_and_step(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let routine = ai_usage_core::RoutineUsage {
        routine_id: macro_uuid::Uuid::from_u128(1),
        root_id: macro_uuid::Uuid::from_u128(2),
        run_id: Some(macro_uuid::Uuid::from_u128(3)),
        step: Some(4),
    };
    let upkeep = ai_usage_core::RoutineUsage {
        run_id: None,
        step: None,
        ..routine
    };
    for routine in [Some(routine), Some(upkeep), None] {
        repo.insert_usage(
            &CompletionUsage {
                routine,
                ..completion(AiFeature::RoutineCondition, "gpt-4o", 10, 1)
            },
            true,
        )
        .await
        .unwrap();
    }

    let rows = sqlx::query!(
        "SELECT routine_id, routine_root_id, routine_run_id, routine_step FROM ai_usage \
         ORDER BY routine_run_id NULLS FIRST, routine_id NULLS FIRST"
    )
    .fetch_all(&repo.inner)
    .await
    .unwrap();
    let rows: Vec<_> = rows
        .into_iter()
        .map(|row| {
            (
                row.routine_id,
                row.routine_root_id,
                row.routine_run_id,
                row.routine_step,
            )
        })
        .collect();
    let one = macro_uuid::Uuid::from_u128(1);
    let two = macro_uuid::Uuid::from_u128(2);
    let three = macro_uuid::Uuid::from_u128(3);
    assert_eq!(
        rows,
        vec![
            (None, None, None, None),
            (Some(one), Some(two), None, None),
            (Some(one), Some(two), Some(three), Some(4)),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cached_token_usage_roundtrips_with_its_cache_rates(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let amount = UsageAmount::Tokens {
        input: 2_000,
        output: 1_000,
        cache_read: 140_000,
        cache_write: 6_000,
    };
    let row = CompletionUsage {
        feature: AiFeature::AgentSession,
        user: SYSTEM_USER_ID.clone(),
        entity: None,
        agent_api_key_id: None,
        agent_session_id: None,
        agent_user_id: None,
        routine: None,
        cost: Usage {
            amount,
            model: "claude-opus-5".to_string(),
            price: Price::compute(
                repo.get_pricing("claude-opus-5").await.unwrap().unwrap(),
                amount,
            ),
            created_at: Utc::now(),
        },
    };
    repo.insert_usage(&row, true).await.unwrap();

    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].cost.amount,
        UsageAmount::Tokens {
            input: 2_000,
            output: 1_000,
            cache_read: 140_000,
            cache_write: 6_000,
        }
    );
    let price = rows[0].cost.price.unwrap();
    assert_eq!(
        price.pricing,
        ModelPricing::Tokens {
            input: 5.0,
            output: 25.0,
            cache_read: Some(0.5),
            cache_write: Some(6.25),
        }
    );
    assert!((price.total - 0.1425).abs() < 1e-6);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn repricing_bills_cache_tokens_and_unprices_them_without_a_cache_rate(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    repo.insert_usage(
        &CompletionUsage {
            feature: AiFeature::AgentSession,
            user: SYSTEM_USER_ID.clone(),
            entity: None,
            agent_api_key_id: None,
            agent_session_id: None,
            agent_user_id: None,
            routine: None,
            cost: Usage {
                amount: UsageAmount::Tokens {
                    input: 1_000_000,
                    output: 0,
                    cache_read: 1_000_000,
                    cache_write: 1_000_000,
                },
                model: "cache-repricing-model".to_string(),
                price: None,
                created_at: Utc::now(),
            },
        },
        true,
    )
    .await
    .unwrap();

    repo.set_pricing(
        "cache-repricing-model",
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: Some(0.2),
            cache_write: Some(2.5),
        },
    )
    .await
    .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    let price = rows[0].cost.price.unwrap();
    assert_eq!(
        price.pricing,
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: Some(0.2),
            cache_write: Some(2.5),
        }
    );
    assert!((price.total - 4.7).abs() < 1e-4);

    repo.set_pricing(
        "cache-repricing-model",
        ModelPricing::Tokens {
            input: 2.0,
            output: 8.0,
            cache_read: Some(0.2),
            cache_write: None,
        },
    )
    .await
    .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert!(
        rows[0].cost.price.is_none(),
        "cache writes without a write rate must stay unpriced"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn accelerated_and_long_context_prices_remain_distinct(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    for (model, input, output, cache_read, cache_write) in [
        ("gpt-6.1-sol", 2.0, 10.0, 0.1, 2.5),
        ("gpt-6.1-sol:long", 4.0, 15.0, 0.2, 5.0),
        ("gpt-6.1-sol:priority", 4.0, 20.0, 0.2, 5.0),
        ("gpt-6.1-sol:priority:long", 8.0, 30.0, 0.4, 10.0),
        ("gpt-6.1-sol:ultrafast", 12.0, 60.0, 0.6, 15.0),
        ("gpt-6.1-sol:ultrafast:long", 24.0, 90.0, 1.2, 30.0),
        ("gpt-6-astra:long", 20.0, 75.0, 2.0, 25.0),
        ("gpt-6-astra:priority", 20.0, 100.0, 2.0, 25.0),
        ("gpt-6-astra:priority:long", 40.0, 150.0, 4.0, 50.0),
        ("gpt-6-astra:ultrafast", 60.0, 300.0, 6.0, 75.0),
        ("gpt-6-astra:ultrafast:long", 120.0, 450.0, 12.0, 150.0),
        ("claude-opus-5-5:fast", 8.0, 40.0, 0.4, 10.0),
    ] {
        assert_eq!(
            repo.get_pricing(model).await.unwrap(),
            Some(ModelPricing::Tokens {
                input,
                output,
                cache_read: Some(cache_read),
                cache_write: Some(cache_write),
            }),
            "{model}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn credit_usage_roundtrips_and_reprices_without_affecting_tokens(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let mut search = completion(AiFeature::WebSearch, "tavily", 0, 0);
    let amount = UsageAmount::ProviderCredits { credits: 3 };
    search.cost.amount = amount;
    search.cost.price = Price::compute(
        repo.get_pricing("tavily").await.unwrap().unwrap(),
        search.cost.amount,
    );
    repo.insert_usage(&search, true).await.unwrap();
    repo.insert_usage(
        &completion(AiFeature::Chat, "claude-opus-4-8", 1_000_000, 0),
        true,
    )
    .await
    .unwrap();

    let query = UsageApiParams {
        features: vec![AiFeature::WebSearch],
        ..Default::default()
    };
    let rows = repo.query_usage(&query).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cost.amount, amount);
    let price = rows[0].cost.price.unwrap();
    assert_eq!(
        price.pricing,
        ModelPricing::ProviderCredits { per_credit: 0.008 }
    );
    assert!((price.total - 0.024).abs() < 1e-7);

    repo.set_pricing(
        "tavily",
        ModelPricing::Tokens {
            input: 0.0,
            output: 0.0,
            cache_read: None,
            cache_write: None,
        },
    )
    .await
    .unwrap();
    let rows = repo.query_usage(&query).await.unwrap();
    assert_eq!(rows[0].cost.amount, amount);
    assert!(
        rows[0].cost.price.is_none(),
        "token rates must not price credit usage"
    );

    repo.set_pricing("tavily", ModelPricing::Audio { per_minute: 0.006 })
        .await
        .unwrap();
    let rows = repo.query_usage(&query).await.unwrap();
    assert!(
        rows[0].cost.price.is_none(),
        "audio rates must not price credit usage"
    );

    repo.set_pricing("tavily", ModelPricing::ProviderCredits { per_credit: 0.01 })
        .await
        .unwrap();
    let rows = repo.query_usage(&query).await.unwrap();
    assert_eq!(rows[0].cost.amount, amount);
    let price = rows[0].cost.price.unwrap();
    assert_eq!(
        price.pricing,
        ModelPricing::ProviderCredits { per_credit: 0.01 }
    );
    assert!((price.total - 0.03).abs() < 1e-7);

    let chat = repo
        .query_usage(&UsageApiParams {
            features: vec![AiFeature::Chat],
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        chat[0].cost.price.is_none(),
        "repricing another model must not touch chat rows"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn repricing_cannot_apply_credit_rates_to_token_usage(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    repo.insert_usage(
        &completion(AiFeature::Chat, "credit-history", 1_000_000, 0),
        true,
    )
    .await
    .unwrap();
    repo.set_pricing(
        "credit-history",
        ModelPricing::ProviderCredits { per_credit: 0.008 },
    )
    .await
    .unwrap();
    let rows = repo.query_usage(&UsageApiParams::default()).await.unwrap();
    assert!(rows[0].cost.price.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn analytics_database_failure_preserves_sqlx_source(pool: sqlx::PgPool) {
    pool.close().await;
    let error = PgUsageRepo::new(pool)
        .get_pricing("closed-pool")
        .await
        .unwrap_err();
    let ai_usage_core::ports::UsageError::Db(report) = error else {
        panic!("database failure must retain the existing domain error variant");
    };
    assert!(matches!(
        report.downcast_current_context::<sqlx::Error>(),
        Some(sqlx::Error::PoolClosed)
    ));
}
