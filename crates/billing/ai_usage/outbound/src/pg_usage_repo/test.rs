use super::*;
use ai_usage_core::service::UsageServiceImpl;
use ai_usage_core::{
    AiFeature, CompletionUsage, SYSTEM_USER_ID, Usage, UsageApiParams, UsageContext, UsageService,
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_strictly_isolates_users_including_session_filter(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    let bob = MacroUserIdStr::try_from("macro|bob@example.com".to_owned()).unwrap();
    let alice_session = macro_uuid::generate_uuid_v7();
    let bob_session = macro_uuid::generate_uuid_v7();

    let mut alice_row = completion(AiFeature::AgentSession, "claude-opus-5", 100, 50);
    alice_row.user = alice.clone();
    alice_row.agent_session_id = Some(alice_session);
    repo.insert_usage(&alice_row, true).await.unwrap();

    let mut bob_row = completion(AiFeature::AgentSession, "claude-opus-5", 200, 80);
    bob_row.user = bob.clone();
    bob_row.agent_session_id = Some(bob_session);
    repo.insert_usage(&bob_row, true).await.unwrap();

    let alice_all = repo
        .query_user_ledger(&alice, &UsageLedgerParams::default(), 50)
        .await
        .unwrap();
    assert_eq!(alice_all.len(), 1);
    assert_eq!(alice_all[0].agent_session_id, Some(alice_session));

    // Passing another user's agent_session_id must still return nothing.
    let cross_session = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                agent_session_id: Some(bob_session),
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert!(cross_session.is_empty());

    let cross_session_counted = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                agent_session_id: Some(bob_session),
                counted_only: true,
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert!(cross_session_counted.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_keyset_pagination_breaks_identical_timestamps_deterministically(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    let service = UsageServiceImpl::new(repo);
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();

    let t1: DateTime<Utc> = "2026-12-01T10:00:00Z".parse().unwrap();
    let t2: DateTime<Utc> = "2026-12-01T11:00:00Z".parse().unwrap();
    let t3: DateTime<Utc> = "2026-12-01T12:00:00Z".parse().unwrap();

    // Three rows share identical timestamp t2 to force deterministic id DESC tie-breaking.
    let expected = [
        (macro_uuid::Uuid::from_u128(50), t3),
        (macro_uuid::Uuid::from_u128(40), t2),
        (macro_uuid::Uuid::from_u128(30), t2),
        (macro_uuid::Uuid::from_u128(20), t2),
        (macro_uuid::Uuid::from_u128(10), t1),
    ];

    for (id, created_at) in expected {
        sqlx::query!(
            r#"
            INSERT INTO ai_usage (id, feature, user_id, model, input_tokens, output_tokens, count_usage, created_at)
            VALUES ($1, 'chat', $2, 'claude-opus-5', 10, 5, TRUE, $3)
            "#,
            id,
            alice.as_ref(),
            created_at,
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let page = service
            .list_user_ledger(
                alice.clone(),
                UsageLedgerParams {
                    cursor,
                    limit: 2,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        seen.extend(
            page.entries
                .iter()
                .map(|entry| (entry.id, entry.cost.created_at)),
        );
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }

    assert_eq!(seen, expected);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_filters_time_window_counted_only_and_session(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    let session = macro_uuid::generate_uuid_v7();
    let other_session = macro_uuid::generate_uuid_v7();

    let key_id = sqlx::query_scalar!(
        r#"
        WITH owner_identity AS (
            INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES (gen_random_uuid(), 'alice@example.com', 'alice@example.com', 'stripe_alice')
            RETURNING id
        ), owner_profile AS (
            INSERT INTO "User" ("id", "email", "macro_user_id")
            SELECT 'macro|alice@example.com', 'alice@example.com', id FROM owner_identity
            RETURNING "id"
        ), agent AS (
            INSERT INTO bots (id, kind, name, handle, has_agent, owner_user_id)
            SELECT gen_random_uuid(), 'owned', 'Agent', 'alice-agent', true, "id" FROM owner_profile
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

    let t1: DateTime<Utc> = "2026-12-01T10:00:00Z".parse().unwrap();
    let t2: DateTime<Utc> = "2026-12-01T11:00:00Z".parse().unwrap();
    let t3: DateTime<Utc> = "2026-12-01T12:00:00Z".parse().unwrap();
    let t4: DateTime<Utc> = "2026-12-01T13:00:00Z".parse().unwrap();

    let id_t1 = macro_uuid::Uuid::from_u128(101);
    let id_t2_counted = macro_uuid::Uuid::from_u128(102);
    let id_t3_uncounted_key = macro_uuid::Uuid::from_u128(103);
    let id_t4_other = macro_uuid::Uuid::from_u128(104);

    for (id, created_at, count_usage, api_key, sid) in [
        (id_t1, t1, true, None, Some(session)),
        (id_t2_counted, t2, true, None, Some(session)),
        (id_t3_uncounted_key, t3, false, Some(key_id), Some(session)),
        (id_t4_other, t4, true, None, Some(other_session)),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO ai_usage (
                id, feature, user_id, model, input_tokens, output_tokens,
                count_usage, agent_api_key_id, agent_session_id, created_at
            )
            VALUES ($1, 'agent_session', $2, 'claude-opus-5', 100, 50, $3, $4, $5, $6)
            "#,
            id,
            alice.as_ref(),
            count_usage,
            api_key,
            sid,
            created_at,
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    // from is inclusive (t2), until is exclusive (t4): matches t3 and t2.
    let windowed = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                from: Some(t2),
                until: Some(t4),
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert_eq!(
        windowed.iter().map(|entry| entry.id).collect::<Vec<_>>(),
        vec![id_t3_uncounted_key, id_t2_counted]
    );
    assert!(windowed[0].paid_by_agent_api_key);
    assert!(!windowed[0].count_usage);
    assert!(!windowed[1].paid_by_agent_api_key);
    assert!(windowed[1].count_usage);

    // counted_only excludes uncounted / agent-api-key rows.
    let counted = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                counted_only: true,
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert_eq!(
        counted.iter().map(|entry| entry.id).collect::<Vec<_>>(),
        vec![id_t4_other, id_t2_counted, id_t1]
    );

    // session + counted_only + cursor pagination.
    let session_counted = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                agent_session_id: Some(session),
                counted_only: true,
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert_eq!(
        session_counted
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        vec![id_t2_counted, id_t1]
    );

    let session_page2 = repo
        .query_user_ledger(
            &alice,
            &UsageLedgerParams {
                agent_session_id: Some(session),
                counted_only: true,
                cursor: Some(ai_usage_core::UsageLedgerCursor {
                    created_at: t2,
                    id: id_t2_counted,
                }),
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert_eq!(
        session_page2
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        vec![id_t1]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_roundtrips_attribution_and_all_billing_units(pool: PgPool) {
    let repo = PgUsageRepo::new(pool);
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    let agent = MacroUserIdStr::try_from("macro|helper@example.com".to_owned()).unwrap();
    let entity_id = macro_uuid::generate_uuid_v7();
    let session_id = macro_uuid::generate_uuid_v7();
    let routine = ai_usage_core::RoutineUsage {
        routine_id: macro_uuid::Uuid::from_u128(11),
        root_id: macro_uuid::Uuid::from_u128(12),
        run_id: Some(macro_uuid::Uuid::from_u128(13)),
        step: Some(2),
    };

    let token_amount = UsageAmount::Tokens {
        input: 2_000,
        output: 1_000,
        cache_read: 40_000,
        cache_write: 5_000,
    };
    let token_price = Price::compute(
        repo.get_pricing("claude-opus-5").await.unwrap().unwrap(),
        token_amount,
    );
    repo.insert_usage(
        &CompletionUsage {
            feature: AiFeature::RoutineCondition,
            user: alice.clone(),
            entity: Some(entity_id),
            agent_api_key_id: None,
            agent_session_id: Some(session_id),
            agent_user_id: Some(agent.clone()),
            routine: Some(routine),
            cost: Usage {
                amount: token_amount,
                model: "claude-opus-5".to_string(),
                price: token_price,
                created_at: Utc::now(),
            },
        },
        true,
    )
    .await
    .unwrap();

    let audio_amount = UsageAmount::Audio {
        duration: std::time::Duration::from_millis(90_500),
    };
    let audio_price = Price::compute(
        repo.get_pricing("whisper-1").await.unwrap().unwrap(),
        audio_amount,
    );
    repo.insert_usage(
        &CompletionUsage {
            feature: AiFeature::Dictation,
            user: alice.clone(),
            entity: None,
            agent_api_key_id: None,
            agent_session_id: None,
            agent_user_id: None,
            routine: None,
            cost: Usage {
                amount: audio_amount,
                model: "whisper-1".to_string(),
                price: audio_price,
                created_at: Utc::now(),
            },
        },
        false,
    )
    .await
    .unwrap();

    let credit_amount = UsageAmount::ProviderCredits { credits: 3 };
    let credit_price = Price::compute(
        repo.get_pricing("tavily").await.unwrap().unwrap(),
        credit_amount,
    );
    repo.insert_usage(
        &CompletionUsage {
            feature: AiFeature::WebSearch,
            user: alice.clone(),
            entity: None,
            agent_api_key_id: None,
            agent_session_id: None,
            agent_user_id: None,
            routine: None,
            cost: Usage {
                amount: credit_amount,
                model: "tavily".to_string(),
                price: credit_price,
                created_at: Utc::now(),
            },
        },
        false,
    )
    .await
    .unwrap();

    let rows = repo
        .query_user_ledger(&alice, &UsageLedgerParams::default(), 50)
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);

    let token_row = rows
        .iter()
        .find(|row| row.feature == AiFeature::RoutineCondition)
        .unwrap();
    assert_eq!(token_row.entity, Some(entity_id));
    assert_eq!(
        token_row.entity_type(),
        Some(ai_usage_core::UsageEntityType::ScheduledAction)
    );
    assert_eq!(token_row.agent_session_id, Some(session_id));
    assert_eq!(token_row.agent_user_id, Some(agent));
    assert_eq!(token_row.routine_id, Some(routine.routine_id));
    assert_eq!(token_row.routine_root_id, Some(routine.root_id));
    assert_eq!(token_row.routine_run_id, routine.run_id);
    assert_eq!(token_row.routine_step, routine.step);
    assert!(token_row.count_usage);
    assert!(!token_row.paid_by_agent_api_key);
    assert_eq!(token_row.cost.amount, token_amount);
    assert_eq!(token_row.cost.price, token_price);

    let audio_row = rows
        .iter()
        .find(|row| row.feature == AiFeature::Dictation)
        .unwrap();
    assert_eq!(audio_row.cost.amount, audio_amount);
    assert_eq!(audio_row.cost.price, audio_price);
    assert!(!audio_row.count_usage);

    let credit_row = rows
        .iter()
        .find(|row| row.feature == AiFeature::WebSearch)
        .unwrap();
    assert_eq!(credit_row.cost.amount, credit_amount);
    assert_eq!(credit_row.cost.price, credit_price);
    assert!(!credit_row.count_usage);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_preserves_partial_routine_attribution_and_tolerates_corrupt_fields(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    let routine_id = macro_uuid::Uuid::from_u128(201);
    let routine_run_id = macro_uuid::Uuid::from_u128(202);
    let legacy_entity_id = macro_uuid::Uuid::from_u128(203);

    // Partial routine attribution (routine_id + routine_run_id without routine_root_id),
    // negative routine_step, and malformed agent_user_id must not fail the page.
    sqlx::query!(
        r#"
        INSERT INTO ai_usage (
            id, feature, user_id, entity, model, input_tokens, output_tokens,
            count_usage, routine_id, routine_root_id, routine_run_id, routine_step,
            agent_user_id, created_at
        )
        VALUES (
            $1, 'chat_rename', $2, $3, 'claude-opus-5', 10, 5,
            FALSE, $4, NULL, $5, -1,
            'not-a-valid-macro-user-id', '2026-12-01T10:00:00.123456Z'
        )
        "#,
        macro_uuid::Uuid::from_u128(301),
        alice.as_ref(),
        legacy_entity_id,
        routine_id,
        routine_run_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let rows = repo
        .query_user_ledger(&alice, &UsageLedgerParams::default(), 50)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.routine_id, Some(routine_id));
    assert_eq!(row.routine_root_id, None);
    assert_eq!(row.routine_run_id, Some(routine_run_id));
    assert_eq!(row.routine_step, None);
    assert_eq!(row.agent_user_id, None);
    // Historical unstamped chat_rename row keeps entity id but stays untyped.
    assert_eq!(row.entity, Some(legacy_entity_id));
    assert_eq!(row.entity_type(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ledger_sql_handles_microsecond_and_supported_range_boundaries(pool: PgPool) {
    let repo = PgUsageRepo::new(pool.clone());
    let service = UsageServiceImpl::new(repo);
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();

    let id_min = macro_uuid::Uuid::from_u128(401);
    let id_mid_a = macro_uuid::Uuid::from_u128(402);
    let id_mid_b = macro_uuid::Uuid::from_u128(403);
    let id_max = macro_uuid::Uuid::from_u128(404);

    let t_min = ai_usage_core::LEDGER_MIN_CREATED_AT;
    let t_mid_a: DateTime<Utc> = "2026-12-01T10:15:30.123456Z".parse().unwrap();
    let t_mid_b: DateTime<Utc> = "2026-12-01T10:15:30.123457Z".parse().unwrap();
    let t_max = ai_usage_core::LEDGER_MAX_CREATED_AT;

    for (id, created_at) in [
        (id_min, t_min),
        (id_mid_a, t_mid_a),
        (id_mid_b, t_mid_b),
        (id_max, t_max),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO ai_usage (id, feature, user_id, model, input_tokens, output_tokens, count_usage, created_at)
            VALUES ($1, 'chat', $2, 'claude-opus-5', 10, 5, TRUE, $3)
            "#,
            id,
            alice.as_ref(),
            created_at,
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    // Omitted bounds include both LEDGER_MIN_CREATED_AT and LEDGER_MAX_CREATED_AT.
    let all = service
        .list_user_ledger(alice.clone(), UsageLedgerParams::default())
        .await
        .unwrap();
    assert_eq!(
        all.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![id_max, id_mid_b, id_mid_a, id_min]
    );

    // Exact microsecond window [t_mid_a, t_mid_b) selects only id_mid_a.
    let exact_us = service
        .list_user_ledger(
            alice.clone(),
            UsageLedgerParams {
                from: Some(t_mid_a),
                until: Some(t_mid_b),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        exact_us.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![id_mid_a]
    );

    // Cursor from id_mid_b advances cleanly to id_mid_a and id_min.
    let after_mid_b = service
        .list_user_ledger(
            alice,
            UsageLedgerParams {
                cursor: Some(ai_usage_core::UsageLedgerCursor {
                    created_at: t_mid_b,
                    id: id_mid_b,
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        after_mid_b.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![id_mid_a, id_min]
    );
}
