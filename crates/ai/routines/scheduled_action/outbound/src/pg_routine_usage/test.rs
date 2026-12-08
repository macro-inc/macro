use std::collections::HashSet;
use std::sync::Arc;

use chrono::{Duration, Utc};
use entity_access_core::models::{EntityAccessReceipt, OwnerAccessLevel};
use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_uuid::generate_uuid_v7;
use serde_json::json;

use super::*;
use crate::pg_scheduled_action_repo::PgScheduledActionRepo;
use crate::pg_scheduled_action_repo::test::{
    USER_A, USER_B, insert_user, sample_action, test_repo, user_owner,
};
use scheduled_action_core::models::MAX_ACTIVE_SUB_ROUTINES;
use scheduled_action_core::models::{
    ActionExecutionRecord, ActionPolicyError, ScheduledAction, SubRoutine,
};
use scheduled_action_core::ports::{RoutineUsageService, ScheduledActionRepo};
use scheduled_action_core::usage::{
    FINISHED_SUB_ROUTINE_RUNS, LIST_BUDGET, MAX_RUNS_PER_READ, RoutineUsageServiceImpl,
    RoutineUsageSummary, SUMMARY_BUDGET, UsageRequestError, group_runs,
};

type Service = RoutineUsageServiceImpl<
    PgScheduledActionRepo<crate::pg_scheduled_action_repo::test::NoBots>,
    PgRoutineUsage,
>;

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn receipt(owner: &'static str, routine: Uuid) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(owner),
        &routine.to_string(),
        EntityType::ScheduledAction,
    )
}

/// A call as `ai_usage` records it.
struct Call {
    feature: &'static str,
    routine: Option<(Uuid, Uuid, Option<Uuid>, Option<i16>)>,
    session: Option<Uuid>,
    at: DateTime<Utc>,
    total: Option<f32>,
    input_tokens: i64,
    counted: bool,
    agent_key: Option<Uuid>,
}

impl Call {
    fn stamped(
        feature: &'static str,
        routine: Uuid,
        root: Uuid,
        run: Option<Uuid>,
        at: DateTime<Utc>,
        total: f32,
    ) -> Self {
        Self {
            feature,
            routine: Some((routine, root, run, None)),
            session: None,
            at,
            total: Some(total),
            input_tokens: 10,
            counted: true,
            agent_key: None,
        }
    }

    fn turn(session: Uuid, at: DateTime<Utc>, total: f32) -> Self {
        Self {
            feature: "agent_session",
            routine: None,
            session: Some(session),
            at,
            total: Some(total),
            input_tokens: 10,
            counted: true,
            agent_key: None,
        }
    }

    async fn record(self, pool: &PgPool, owner: &str) {
        let (routine, root, run, step) = self.routine.map_or((None, None, None, None), |r| {
            (Some(r.0), Some(r.1), r.2, r.3)
        });
        sqlx::query!(
            r#"
            INSERT INTO ai_usage (
                id, feature, user_id, model, input_tokens, output_tokens, total, created_at,
                count_usage, agent_api_key_id, agent_session_id,
                routine_id, routine_root_id, routine_run_id, routine_step
            )
            VALUES ($1, $2, $3, 'test-model', $4, 5, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            "#,
            generate_uuid_v7(),
            self.feature,
            owner,
            self.input_tokens,
            self.total,
            self.at,
            self.counted,
            self.agent_key,
            self.session,
            routine,
            root,
            run,
            step,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

/// An agent of `owner`'s with its own API key; returns the key's id.
async fn agent_key(pool: &PgPool, owner: &str) -> Uuid {
    let agent = generate_uuid_v7();
    sqlx::query!(
        r#"
        WITH agent AS (
            INSERT INTO bots (id, kind, name, handle, has_agent, owner_user_id)
            VALUES ($1, 'owned', 'Agent', 'agent', true, $2)
            RETURNING id
        )
        INSERT INTO agent_api_keys (
            bot_id, provider, key_ciphertext, encryption_version, kms_key_id, key_prefix
        )
        SELECT id, 'anthropic', '\x01'::bytea, 1, 'kms-key', 'sk-ant-' FROM agent
        "#,
        agent,
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    agent
}

async fn created_days_ago(
    pool: &PgPool,
    repo: &impl ScheduledActionRepo,
    action: ScheduledAction,
    days: i64,
) -> Uuid {
    let id = repo.create_action(action, None).await.unwrap().id.unwrap();
    sqlx::query!(
        "UPDATE scheduled_action SET created_at = now() - make_interval(days => $2::int) WHERE id = $1",
        id,
        i32::try_from(days).unwrap(),
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn ran(repo: &impl ScheduledActionRepo, routine: Uuid, start: DateTime<Utc>) -> Uuid {
    let id = generate_uuid_v7();
    repo.create_execution_record(ActionExecutionRecord {
        id: Some(id),
        action_id: routine,
        resource_id: None,
        start_time: start,
        end_time: start + Duration::minutes(5),
        is_success: true,
        result: json!({}),
        created_at: start + Duration::minutes(5),
    })
    .await
    .unwrap();
    id
}

/// The unpriced code call: a million input and five output tokens at
/// billing's fallback rate of $5 and $25 a million.
const UNPRICED: i64 = 5_000_000 + 125;

fn micros(dollars: f32) -> i64 {
    (f64::from(dollars) * 1_000_000.0).round() as i64
}

/// A parent, its sub-routine and their runs, with spend on every path.
struct Fixture {
    service: Service,
    parent: Uuid,
    child: Uuid,
    other: Uuid,
    first: Uuid,
    second: Uuid,
    child_run: Uuid,
    days_ago: DateTime<Utc>,
}

async fn fixture(pool: PgPool) -> Fixture {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = Arc::new(test_repo(pool.clone()));
    let parent = created_days_ago(
        &pool,
        repo.as_ref(),
        sample_action(user_owner(USER_A), "parent"),
        20,
    )
    .await;
    let child_action = ScheduledAction {
        automated_runs: None,
        armed_by: None,
        sub_routine: Some(SubRoutine {
            parent_id: parent,
            created_by_run_id: generate_uuid_v7(),
            key: None,
            paused_by_parent: false,
        }),
        ..sample_action(user_owner(USER_A), "child")
    };
    let child = created_days_ago(&pool, repo.as_ref(), child_action, 10).await;
    let other = created_days_ago(
        &pool,
        repo.as_ref(),
        sample_action(user_owner(USER_B), "other"),
        20,
    )
    .await;

    let days_ago = Utc::now() - Duration::days(5);
    let first = ran(repo.as_ref(), parent, days_ago).await;
    let second = ran(repo.as_ref(), parent, days_ago + Duration::days(1)).await;
    let child_run = ran(repo.as_ref(), child, days_ago + Duration::days(2)).await;
    let other_run = ran(repo.as_ref(), other, days_ago).await;
    let in_run = |run_start: DateTime<Utc>| run_start + Duration::minutes(2);

    // The first run: a condition check, a code step on an unpriced model, an
    // Ask AI turn, one paid with an agent's own key, and follow-up chat an
    // hour after it ended.
    Call::stamped(
        "routine_condition",
        parent,
        parent,
        Some(first),
        days_ago,
        0.001,
    )
    .record(&pool, USER_A)
    .await;
    Call {
        total: None,
        input_tokens: 1_000_000,
        routine: Some((parent, parent, Some(first), Some(1))),
        ..Call::stamped(
            "routine_code",
            parent,
            parent,
            Some(first),
            in_run(days_ago),
            0.0,
        )
    }
    .record(&pool, USER_A)
    .await;
    Call::turn(first, in_run(days_ago), 0.002)
        .record(&pool, USER_A)
        .await;
    Call {
        agent_key: Some(agent_key(&pool, USER_A).await),
        counted: false,
        ..Call::turn(first, in_run(days_ago), 0.003)
    }
    .record(&pool, USER_A)
    .await;
    Call::turn(first, days_ago + Duration::hours(1), 0.5)
        .record(&pool, USER_A)
        .await;
    // The second run's code step, and a rewrite outside any run.
    Call::stamped(
        "routine_code",
        parent,
        parent,
        Some(second),
        in_run(days_ago + Duration::days(1)),
        0.01,
    )
    .record(&pool, USER_A)
    .await;
    Call {
        counted: false,
        ..Call::stamped("routine_code_upgrade", parent, parent, None, days_ago, 0.02)
    }
    .record(&pool, USER_A)
    .await;
    // The sub-routine's run: a code step and an Ask AI turn.
    let child_start = days_ago + Duration::days(2);
    Call::stamped(
        "routine_code",
        child,
        parent,
        Some(child_run),
        in_run(child_start),
        0.004,
    )
    .record(&pool, USER_A)
    .await;
    Call::turn(child_run, in_run(child_start), 0.006)
        .record(&pool, USER_A)
        .await;
    // Not this family's: before the window, another owner's, and drafting.
    Call::stamped(
        "routine_code",
        parent,
        parent,
        None,
        Utc::now() - Duration::days(60),
        1.0,
    )
    .record(&pool, USER_A)
    .await;
    Call::stamped(
        "routine_code",
        other,
        other,
        Some(other_run),
        in_run(days_ago),
        1.0,
    )
    .record(&pool, USER_B)
    .await;
    Call {
        routine: None,
        ..Call::stamped("automation", parent, parent, None, days_ago, 1.0)
    }
    .record(&pool, USER_A)
    .await;

    Fixture {
        service: RoutineUsageServiceImpl::new(repo, Arc::new(PgRoutineUsage::new(pool))),
        parent,
        child,
        other,
        first,
        second,
        child_run,
        days_ago,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_runs_usage_sums_every_path_and_keeps_follow_up_chat_apart(pool: PgPool) {
    let f = fixture(pool).await;
    let stranger = generate_uuid_v7();
    let usage = f
        .service
        .run_usage(
            receipt(USER_A, f.parent),
            vec![f.first, f.second, f.child_run, stranger, f.first],
        )
        .await
        .unwrap();

    let ids: Vec<Uuid> = usage.iter().map(|run| run.run_id).collect();
    assert_eq!(ids, vec![f.first, f.second, f.child_run, stranger]);
    let first = &usage[0];
    assert_eq!(
        first.total.cost_micros,
        micros(0.001) + UNPRICED + micros(0.002) + micros(0.003)
    );
    assert_eq!(
        first.total.counted_cost_micros,
        micros(0.001) + UNPRICED + micros(0.002)
    );
    assert_eq!(first.total.own_key_cost_micros, micros(0.003));
    assert_eq!(first.total.unpriced_calls, 1);
    assert_eq!(first.total.calls, 4);
    assert_eq!(first.follow_up.cost_micros, micros(0.5));
    assert_eq!(first.parts[0].source, UsageSource::Code);
    assert_eq!(first.parts[0].step, Some(1));
    let sources: HashSet<UsageSource> = first.parts.iter().map(|part| part.source).collect();
    assert_eq!(
        sources,
        HashSet::from([
            UsageSource::Code,
            UsageSource::Condition,
            UsageSource::AskAi
        ])
    );
    assert_eq!(usage[1].total.cost_micros, micros(0.01));
    // The sub-routine's run isn't the parent's.
    assert_eq!(usage[2].total, UsageTotals::default());
    assert_eq!(usage[3].total, UsageTotals::default());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routines_summary_includes_its_sub_routines_and_leaves_out_follow_up_chat(pool: PgPool) {
    let f = fixture(pool).await;
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let summary = f
        .service
        .routine_usage(receipt(USER_A, f.parent), window, chrono_tz::UTC)
        .await
        .unwrap();

    let parent_own =
        micros(0.001) + UNPRICED + micros(0.002) + micros(0.003) + micros(0.01) + micros(0.02);
    let child_own = micros(0.004) + micros(0.006);
    assert_eq!(summary.total.cost_micros, parent_own + child_own);
    let routines: Vec<(Uuid, i64)> = summary
        .routines
        .iter()
        .map(|routine| (routine.routine_id, routine.totals.cost_micros))
        .collect();
    assert_eq!(routines, vec![(f.parent, parent_own), (f.child, child_own)]);
    let runs: Vec<Uuid> = summary.runs.iter().map(|run| run.run_id).collect();
    assert_eq!(runs, vec![f.first, f.second]);
    assert!(!summary.runs_truncated);
    let upgrade = summary
        .steps
        .iter()
        .find(|step| step.source == UsageSource::SdkUpgrade)
        .unwrap();
    assert_eq!(upgrade.totals.counted_cost_micros, 0);
    let child_days: i64 = summary
        .days
        .iter()
        .filter(|day| !day.direct)
        .map(|day| day.totals.cost_micros)
        .sum();
    assert_eq!(child_days, child_own);
    let models: i64 = summary
        .models
        .iter()
        .map(|model| model.totals.cost_micros)
        .sum();
    assert_eq!(models, summary.total.cost_micros);
    // The window can't start before the routine.
    assert!(summary.from >= window.from);

    let child = f
        .service
        .routine_usage(receipt(USER_A, f.child), window, chrono_tz::UTC)
        .await
        .unwrap();
    assert_eq!(child.total.cost_micros, child_own);
    assert_eq!(child.runs.len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_list_reads_only_the_callers_routines(pool: PgPool) {
    let f = fixture(pool).await;
    let usage = f
        .service
        .routines_usage(
            &user(USER_A),
            vec![f.parent, f.child, f.other],
            f.days_ago - Duration::days(1),
        )
        .await
        .unwrap();
    let mut totals: Vec<(Uuid, i64)> = usage
        .routines
        .iter()
        .map(|routine| (routine.routine_id, routine.totals.cost_micros))
        .collect();
    totals.sort();
    let child_own = micros(0.004) + micros(0.006);
    let parent_all = micros(0.001)
        + UNPRICED
        + micros(0.002)
        + micros(0.003)
        + micros(0.01)
        + micros(0.02)
        + child_own;
    let mut expected = vec![(f.parent, parent_all), (f.child, child_own)];
    expected.sort();
    assert_eq!(totals, expected);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn usage_is_the_owners_alone(pool: PgPool) {
    let f = fixture(pool).await;
    let refused = f
        .service
        .run_usage(receipt(USER_B, f.parent), vec![f.first])
        .await
        .unwrap_err();
    assert!(matches!(
        refused.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::NotFound)
    ));
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let refused = f
        .service
        .routine_usage(receipt(USER_B, f.parent), window, chrono_tz::UTC)
        .await
        .unwrap_err();
    assert!(matches!(
        refused.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::NotFound)
    ));
    let too_many = f
        .service
        .run_usage(
            receipt(USER_A, f.parent),
            (0..=MAX_RUNS_PER_READ)
                .map(|_| generate_uuid_v7())
                .collect(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        too_many.downcast_ref::<UsageRequestError>(),
        Some(&UsageRequestError::TooManyRuns)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_window_ending_at_the_start_of_time_reads_nothing(pool: PgPool) {
    let f = fixture(pool).await;
    let window = UsageWindow {
        from: DateTime::<Utc>::MIN_UTC,
        to: DateTime::<Utc>::MIN_UTC + Duration::days(1),
    };
    let summary = f
        .service
        .routine_usage(receipt(USER_A, f.parent), window, chrono_tz::UTC)
        .await
        .unwrap();
    assert_eq!(summary.total, UsageTotals::default());
    assert!(summary.routines.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_window_outside_the_routines_life_answers_an_ordered_empty_range(pool: PgPool) {
    let f = fixture(pool).await;
    let before_it_existed = UsageWindow {
        from: DateTime::<Utc>::MIN_UTC,
        to: DateTime::<Utc>::MIN_UTC + Duration::days(7),
    };
    let in_the_future = UsageWindow {
        from: Utc::now() + Duration::days(1),
        to: Utc::now() + Duration::days(8),
    };
    for window in [before_it_existed, in_the_future] {
        let summary = f
            .service
            .routine_usage(receipt(USER_A, f.parent), window, chrono_tz::UTC)
            .await
            .unwrap();
        assert!(
            summary.from <= summary.to,
            "{} > {}",
            summary.from,
            summary.to
        );
        assert_eq!(summary.total, UsageTotals::default());
    }
}

/// A budget of `calls` and `runs` that reads every finished sub-routine.
fn budget(calls: i32, runs: i32) -> UsageBudget {
    UsageBudget {
        calls,
        runs,
        finished_sub_routines: 100,
    }
}

/// The first local midnight at or after `at`, in UTC.
fn midnight_after(at: DateTime<Utc>) -> DateTime<Utc> {
    let day = at.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
    if day == at {
        day
    } else {
        day + Duration::days(1)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_summary_past_its_call_budget_starts_where_every_call_was_read(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    // Five stamped calls; the newest three are the child's step, the second
    // run's step, and the first run's step two minutes in.
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(2, 10))
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, rows);

    let start = midnight_after(f.days_ago + Duration::minutes(2) + Duration::microseconds(1));
    assert!(summary.shortened);
    assert_eq!(summary.from, start);
    assert_eq!(
        summary.total.cost_micros,
        micros(0.01) + micros(0.004) + micros(0.006)
    );
    let runs: Vec<Uuid> = summary.runs.iter().map(|run| run.run_id).collect();
    assert_eq!(runs, vec![f.second]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_summary_past_a_run_share_starts_an_hour_after_the_oldest_run_read(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    // The parent and its sub-routine share a budget of two runs, one each:
    // the parent's two runs are one too many, so its read ends with the
    // first, while the sub-routine's one run fits.
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(100, 2))
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, rows);

    let start = midnight_after(f.days_ago + Duration::hours(1));
    assert!(summary.shortened);
    assert!(!summary.partial);
    assert_eq!(summary.from, start);
    let second_at = f.days_ago + Duration::days(1) + Duration::minutes(2);
    let second = if second_at >= start { micros(0.01) } else { 0 };
    assert_eq!(
        summary.total.cost_micros,
        second + micros(0.004) + micros(0.006)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_summary_inside_its_budget_keeps_its_window(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(5, 3))
        .await
        .unwrap();
    assert_eq!(rows.from, None);
    let summary = RoutineUsageSummary::new(window, rows);
    assert!(!summary.shortened);
    assert!(!summary.partial);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_listed_routine_past_its_budget_is_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let repo = PgRoutineUsage::new(pool);
    let since = f.days_ago - Duration::days(1);
    for (budget, parent_partial) in [
        (budget(4, 10), true),
        // The parent and its sub-routine share two runs: one each, and the
        // parent ran twice.
        (budget(100, 2), true),
        (budget(5, 3), false),
    ] {
        let mut listed: Vec<(Uuid, bool)> = repo
            .routines_usage(&user(USER_A), &[f.parent, f.child], since, budget)
            .await
            .unwrap()
            .into_iter()
            .map(|routine| (routine.routine_id, routine.partial))
            .collect();
        listed.sort();
        let mut expected = vec![(f.parent, parent_partial), (f.child, false)];
        expected.sort();
        assert_eq!(listed, expected, "{budget:?}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_past_its_call_budget_is_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let repo = PgRoutineUsage::new(pool);
    // The first run made two stamped calls; its session holds three turns:
    // two in the run, then follow-up chat. A session is read in time order,
    // so a budget of two reads past it only into the follow-up chat, and
    // the run's total is whole.
    for (budget, partial) in [(1, true), (2, false), (3, false)] {
        let rows = repo
            .run_usage(f.parent, &[f.first, f.second], budget)
            .await
            .unwrap();
        let runs = group_runs(&[f.first, f.second], rows, budget);
        let partial_runs: Vec<bool> = runs.iter().map(|run| run.partial).collect();
        assert_eq!(partial_runs, vec![partial, false], "budget {budget}");
        if !partial {
            assert_eq!(runs[0].follow_up.cost_micros, micros(0.5));
        }
    }
}

/// Finished one-time sub-routines of `parent`, made at `made` in the order
/// of the runs that made them.
async fn finished_children(pool: &PgPool, parent: Uuid, made: &[DateTime<Utc>]) -> Vec<Uuid> {
    let repo = test_repo(pool.clone());
    let mut children = Vec::new();
    for at in made {
        let action = ScheduledAction {
            automated_runs: None,
            armed_by: None,
            sub_routine: Some(SubRoutine {
                parent_id: parent,
                created_by_run_id: generate_uuid_v7(),
                key: None,
                paused_by_parent: false,
            }),
            ..sample_action(user_owner(USER_A), "follow-up")
        };
        let id = repo.create_action(action, None).await.unwrap().id.unwrap();
        sqlx::query!(
            r#"
            UPDATE scheduled_action
            SET trigger_type = 'once', schedule = NULL, timezone = NULL, next_run_at = NULL,
                trigger_config = jsonb_build_object('type', 'once', 'at', $2::timestamptz),
                created_at = $2
            WHERE id = $1
            "#,
            id,
            at,
        )
        .execute(pool)
        .await
        .unwrap();
        children.push(id);
    }
    children
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finished_one_time_sub_routines_ask_ai_counts_for_its_parent(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let made = f.days_ago + Duration::days(3);
    let [follow_up] = finished_children(&pool, f.parent, &[made]).await[..] else {
        panic!("one sub-routine");
    };
    let run = ran(&test_repo(pool.clone()), follow_up, made).await;
    Call::turn(run, made + Duration::minutes(1), 0.25)
        .record(&pool, USER_A)
        .await;

    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let before = PgRoutineUsage::new(pool.clone())
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, SUMMARY_BUDGET)
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, before);
    let listed = PgRoutineUsage::new(pool)
        .routines_usage(
            &user(USER_A),
            &[f.parent],
            f.days_ago - Duration::days(1),
            LIST_BUDGET,
        )
        .await
        .unwrap();

    let follow_up_spend = summary
        .routines
        .iter()
        .find(|routine| routine.routine_id == follow_up)
        .map(|routine| routine.totals.cost_micros);
    assert_eq!(follow_up_spend, Some(micros(0.25)));
    assert!(!summary.shortened);
    assert!(!listed[0].partial);
    assert!(listed[0].totals.cost_micros >= micros(0.25));
}

/// Reads `parent`'s summary over the fixture's window and its list entry
/// with `budget`; returns whether each is partial, and whether the summary
/// was shortened.
async fn partial_reads(pool: &PgPool, f: &Fixture, budget: UsageBudget) -> (bool, bool, bool) {
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let repo = PgRoutineUsage::new(pool.clone());
    let summary = RoutineUsageSummary::new(
        window,
        repo.routine_usage(f.parent, window, chrono_tz::UTC, 10, budget)
            .await
            .unwrap(),
    );
    let listed = repo
        .routines_usage(
            &user(USER_A),
            &[f.parent],
            f.days_ago - Duration::days(1),
            budget,
        )
        .await
        .unwrap();
    (summary.partial, listed[0].partial, summary.shortened)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn more_finished_sub_routines_than_a_read_covers_make_it_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let oldest = f.days_ago + Duration::days(3);
    finished_children(
        &pool,
        f.parent,
        &[
            oldest,
            oldest + Duration::hours(1),
            oldest + Duration::hours(2),
            oldest + Duration::hours(3),
        ],
    )
    .await;

    let fits = UsageBudget {
        finished_sub_routines: 4,
        ..budget(100, 10)
    };
    let short = UsageBudget {
        finished_sub_routines: 3,
        ..fits
    };
    assert_eq!(partial_reads(&pool, &f, fits).await, (false, false, false));
    assert_eq!(partial_reads(&pool, &f, short).await, (true, true, false));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finished_sub_routine_that_ran_more_than_it_is_read_makes_it_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let made = f.days_ago + Duration::days(3);
    let [follow_up] = finished_children(&pool, f.parent, &[made]).await[..] else {
        panic!("one sub-routine");
    };
    let repo = test_repo(pool.clone());
    for n in 0..FINISHED_SUB_ROUTINE_RUNS {
        ran(&repo, follow_up, made + Duration::hours(i64::from(n))).await;
    }
    assert_eq!(
        partial_reads(&pool, &f, budget(100, 10)).await,
        (false, false, false)
    );

    ran(&repo, follow_up, made + Duration::days(1)).await;
    assert_eq!(
        partial_reads(&pool, &f, budget(100, 10)).await,
        (true, true, false)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn more_active_sub_routines_than_the_cap_make_it_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    // The fixture's sub-routine and as many more as the cap allows: made
    // finished, then given a next run, as an edit can, past the cap that
    // creating one checks.
    let made = vec![f.days_ago; usize::try_from(MAX_ACTIVE_SUB_ROUTINES).unwrap()];
    let children = finished_children(&pool, f.parent, &made).await;
    let reactivate = |ids: &[Uuid]| {
        sqlx::query!(
            "UPDATE scheduled_action SET next_run_at = now() + interval '1 day' WHERE id = ANY($1)",
            ids,
        )
        .execute(&pool)
    };
    reactivate(&children[1..]).await.unwrap();
    // Enough runs that each of the 51 routines' share covers its runs.
    assert_eq!(
        partial_reads(&pool, &f, budget(100, 1_000)).await,
        (false, false, false)
    );

    reactivate(&children[..1]).await.unwrap();
    assert_eq!(
        partial_reads(&pool, &f, budget(100, 1_000)).await,
        (true, true, false)
    );
}

/// `turns` more Ask AI turns of a cent each in `run`, three minutes after
/// `start`.
async fn more_turns(pool: &PgPool, run: Uuid, start: DateTime<Utc>, turns: usize) {
    for _ in 0..turns {
        Call::turn(run, start + Duration::minutes(3), 0.01)
            .record(pool, USER_A)
            .await;
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_summary_past_its_ask_ai_budget_starts_an_hour_after_the_run_it_stopped_in(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let second_start = f.days_ago + Duration::days(1);
    more_turns(&pool, f.second, second_start, 6).await;
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    // The five stamped calls fit; the turns, newest run first, are the
    // sub-routine's one and the second run's six: the read stops inside the
    // second run.
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(5, 10))
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, rows);

    let start = midnight_after(second_start + Duration::hours(1));
    assert!(summary.shortened);
    assert!(!summary.partial);
    assert_eq!(summary.from, start);
    let child_at = f.days_ago + Duration::days(2) + Duration::minutes(2);
    let child = if child_at >= start {
        micros(0.004) + micros(0.006)
    } else {
        0
    };
    assert_eq!(summary.total.cost_micros, child);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stamped_rows_in_a_run_session_count_toward_the_summary_budget(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    let second_start = f.days_ago + Duration::days(1);
    // Rows another routine stamped inside the second run's session: the
    // summary reads them against the call budget, so a session full of them
    // can't make its read unbounded, and it never counts them.
    let other = generate_uuid_v7();
    for _ in 0..6 {
        Call {
            session: Some(f.second),
            ..Call::stamped(
                "routine_condition",
                other,
                other,
                None,
                second_start + Duration::minutes(3),
                0.01,
            )
        }
        .record(&pool, USER_A)
        .await;
    }
    let window = UsageWindow {
        from: f.days_ago - Duration::days(7),
        to: Utc::now(),
    };
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(5, 10))
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, rows);

    let start = midnight_after(second_start + Duration::hours(1));
    assert!(summary.shortened);
    assert!(!summary.partial);
    assert_eq!(summary.from, start);
    let child_at = f.days_ago + Duration::days(2) + Duration::minutes(2);
    let child = if child_at >= start {
        micros(0.004) + micros(0.006)
    } else {
        0
    };
    assert_eq!(summary.total.cost_micros, child);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_summary_never_starts_after_its_window_ends(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    ran(
        &test_repo(pool.clone()),
        f.parent,
        f.days_ago + Duration::minutes(10),
    )
    .await;
    // Half an hour in which the parent ran twice, past its share of one: what
    // was read is complete only an hour after the first run started.
    let window = UsageWindow {
        from: f.days_ago + Duration::minutes(1),
        to: f.days_ago + Duration::minutes(30),
    };
    let rows = PgRoutineUsage::new(pool)
        .routine_usage(f.parent, window, chrono_tz::UTC, 10, budget(100, 1))
        .await
        .unwrap();
    let summary = RoutineUsageSummary::new(window, rows);

    assert!(summary.shortened);
    assert!(summary.from <= window.to);
    assert!(window.to - summary.from < Duration::microseconds(1));
    assert_eq!(summary.total, UsageTotals::default());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stamped_rows_in_a_run_session_count_toward_the_list_budget(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    // Rows another routine stamped inside the second run's session: the list
    // reads them against the budget, so a session full of them can't make
    // its read unbounded, and it says it stopped.
    let other = generate_uuid_v7();
    for _ in 0..6 {
        Call {
            session: Some(f.second),
            ..Call::stamped(
                "routine_condition",
                other,
                other,
                None,
                f.days_ago + Duration::days(1) + Duration::minutes(3),
                0.01,
            )
        }
        .record(&pool, USER_A)
        .await;
    }
    let listed = PgRoutineUsage::new(pool)
        .routines_usage(
            &user(USER_A),
            &[f.parent],
            f.days_ago - Duration::days(1),
            budget(5, 10),
        )
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].partial);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_listed_routine_past_its_ask_ai_budget_is_partial(pool: PgPool) {
    let f = fixture(pool.clone()).await;
    more_turns(&pool, f.second, f.days_ago + Duration::days(1), 6).await;
    let mut listed: Vec<(Uuid, bool)> = PgRoutineUsage::new(pool)
        .routines_usage(
            &user(USER_A),
            &[f.parent, f.child],
            f.days_ago - Duration::days(1),
            budget(5, 10),
        )
        .await
        .unwrap()
        .into_iter()
        .map(|routine| (routine.routine_id, routine.partial))
        .collect();
    listed.sort();
    let mut expected = vec![(f.parent, true), (f.child, false)];
    expected.sort();
    assert_eq!(listed, expected);
}
