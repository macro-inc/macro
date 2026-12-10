use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::sync::Mutex;
use std::time::Duration;

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro user id")
}

fn block(value: i64) -> BlockNumber {
    BlockNumber::try_from_i64(value).expect("non-negative block number")
}

enum FakeBlockBehavior {
    Counts(BlockBatchCounts),
    Timeout,
    Retryable(&'static str),
}

#[derive(Default)]
struct FakeAttachmentStore {
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    unflagged_by_link: Mutex<HashMap<Uuid, LinkBackfillOutcome>>,
    fail_list_links: HashMap<MacroUserIdStr<'static>, &'static str>,
    fail_links: HashMap<Uuid, &'static str>,
    link_count_calls: Mutex<usize>,
    link_flag_calls: Mutex<usize>,

    table_blocks: BlockNumber,
    fail_block_count: Option<&'static str>,
    block_behaviors: Mutex<HashMap<(i64, i64), VecDeque<FakeBlockBehavior>>>,
    default_block_counts: BlockBatchCounts,
    block_count_calls: Mutex<Vec<(i64, i64)>>,
    block_flag_calls: Mutex<Vec<(i64, i64)>>,
    sleeps: Mutex<Vec<Duration>>,
}

impl FakeAttachmentStore {
    fn link_count_call_count(&self) -> usize {
        *self.link_count_calls.lock().expect("lock link_count_calls")
    }

    fn link_flag_call_count(&self) -> usize {
        *self.link_flag_calls.lock().expect("lock link_flag_calls")
    }

    fn recorded_block_count_calls(&self) -> Vec<(i64, i64)> {
        self.block_count_calls
            .lock()
            .expect("lock block_count_calls")
            .clone()
    }

    fn recorded_block_flag_calls(&self) -> Vec<(i64, i64)> {
        self.block_flag_calls
            .lock()
            .expect("lock block_flag_calls")
            .clone()
    }

    fn recorded_sleeps(&self) -> Vec<Duration> {
        self.sleeps.lock().expect("lock sleeps").clone()
    }

    fn push_block_behavior(&self, first: i64, end: i64, behavior: FakeBlockBehavior) {
        self.block_behaviors
            .lock()
            .expect("lock block_behaviors")
            .entry((first, end))
            .or_default()
            .push_back(behavior);
    }

    fn next_block_outcome(
        &self,
        first: i64,
        end: i64,
    ) -> Result<BlockBatchCounts, BlockBatchError> {
        let next = self
            .block_behaviors
            .lock()
            .expect("lock block_behaviors")
            .get_mut(&(first, end))
            .and_then(VecDeque::pop_front);

        match next {
            Some(FakeBlockBehavior::Counts(counts)) => Ok(counts),
            Some(FakeBlockBehavior::Timeout) => Err(BlockBatchError::StatementTimeout(report!(
                "backfilling attachment flags in blocks failed with database error code 57014"
            ))),
            Some(FakeBlockBehavior::Retryable(message)) => {
                Err(BlockBatchError::Retryable(report!("{message}")))
            }
            None => Ok(self.default_block_counts),
        }
    }
}

impl AttachmentFlagBackfillStore for FakeAttachmentStore {
    async fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("owned macro id");
        if let Some(message) = self.fail_list_links.get(&owned) {
            return Err(report!("{message}"));
        }
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn count_unflagged_link_attachment_threads(
        &self,
        link_id: Uuid,
        _max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        *self.link_count_calls.lock().expect("lock link_count_calls") += 1;
        if let Some(message) = self.fail_links.get(&link_id) {
            return Err(report!("{message}"));
        }
        Ok(self
            .unflagged_by_link
            .lock()
            .expect("lock unflagged_by_link")
            .get(&link_id)
            .copied()
            .unwrap_or(LinkBackfillOutcome::Count(0)))
    }

    async fn flag_link_attachment_threads(
        &self,
        link_id: Uuid,
        _max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        *self.link_flag_calls.lock().expect("lock link_flag_calls") += 1;
        if let Some(message) = self.fail_links.get(&link_id) {
            return Err(report!("{message}"));
        }
        let mut guard = self
            .unflagged_by_link
            .lock()
            .expect("lock unflagged_by_link");
        match guard.get(&link_id).copied() {
            Some(LinkBackfillOutcome::TooManyThreads) => Ok(LinkBackfillOutcome::TooManyThreads),
            Some(LinkBackfillOutcome::Count(count)) => {
                guard.insert(link_id, LinkBackfillOutcome::Count(0));
                Ok(LinkBackfillOutcome::Count(count))
            }
            None => Ok(LinkBackfillOutcome::Count(0)),
        }
    }

    async fn email_attachments_block_count(&self) -> Result<BlockNumber, Report> {
        if let Some(message) = self.fail_block_count {
            return Err(report!("{message}"));
        }
        Ok(self.table_blocks)
    }

    async fn count_unflagged_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> Result<u64, BlockBatchError> {
        self.block_count_calls
            .lock()
            .expect("lock block_count_calls")
            .push((first_block.get(), end_block.get()));
        self.next_block_outcome(first_block.get(), end_block.get())
            .map(|counts| counts.missing)
    }

    async fn flag_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> Result<BlockBatchCounts, BlockBatchError> {
        self.block_flag_calls
            .lock()
            .expect("lock block_flag_calls")
            .push((first_block.get(), end_block.get()));
        self.next_block_outcome(first_block.get(), end_block.get())
    }

    async fn sleep(&self, duration: Duration) {
        self.sleeps.lock().expect("lock sleeps").push(duration);
    }
}

fn sample_request(mode: BackfillMode) -> BackfillRequest {
    BackfillRequest {
        environment: Environment::Local,
        mode,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("4").expect("four"),
    }
}

#[tokio::test]
async fn user_pass_dry_run_and_execute_preserve_order_and_handle_too_many_threads() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");
    let huge = macro_id("macro|huge@example.com");
    let broken = macro_id("macro|broken@example.com");

    let link_a1 = uuid::uuid!("0190a000-0000-7000-8000-000000000001");
    let link_a2 = uuid::uuid!("0190a000-0000-7000-8000-000000000002");
    let link_huge = uuid::uuid!("0190a000-0000-7000-8000-000000000003");

    let mut store = FakeAttachmentStore::default();
    store
        .links_by_user
        .insert(alice.clone(), vec![link_a2, link_a1]);
    store.links_by_user.insert(bob.clone(), Vec::new());
    store.links_by_user.insert(huge.clone(), vec![link_huge]);
    store
        .fail_list_links
        .insert(broken.clone(), "listing email links for user timed out");
    {
        let mut unflagged = store
            .unflagged_by_link
            .lock()
            .expect("lock unflagged_by_link");
        unflagged.insert(link_a1, LinkBackfillOutcome::Count(3));
        unflagged.insert(link_a2, LinkBackfillOutcome::Count(2));
        unflagged.insert(link_huge, LinkBackfillOutcome::TooManyThreads);
    }

    let dry_report = execute_backfill(
        &store,
        sample_request(BackfillMode::DryRun),
        BackfillScope::Users(vec![alice.clone(), bob.clone()]),
    )
    .await
    .expect("dry-run user pass");
    assert_eq!(dry_report.outcome(), Outcome::Success);
    assert_eq!(store.link_count_call_count(), 2);
    assert_eq!(store.link_flag_call_count(), 0);
    let PassReport::Users(dry_users) = dry_report.pass else {
        panic!("expected user pass report");
    };
    assert_eq!(dry_users.total_users, 2);
    assert_eq!(dry_users.succeeded_users, 2);
    assert_eq!(dry_users.no_link_users, 1);
    assert_eq!(dry_users.failed_users, 0);
    assert_eq!(dry_users.total_links, 2);
    assert_eq!(dry_users.total_unflagged_threads, 5);
    assert_eq!(dry_users.total_flagged_threads, 0);

    let exec_report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        BackfillScope::Users(vec![
            alice.clone(),
            bob.clone(),
            huge.clone(),
            broken.clone(),
        ]),
    )
    .await
    .expect("execute user pass");
    assert_eq!(exec_report.outcome(), Outcome::PartialFailure);
    assert_eq!(store.link_flag_call_count(), 3);
    let PassReport::Users(exec_users) = exec_report.pass else {
        panic!("expected user pass report");
    };
    assert_eq!(exec_users.total_users, 4);
    assert_eq!(exec_users.succeeded_users, 2);
    assert_eq!(exec_users.no_link_users, 1);
    assert_eq!(exec_users.failed_users, 2);
    assert_eq!(exec_users.total_flagged_threads, 5);
    assert_eq!(exec_users.results[0].macro_id, alice);
    assert_eq!(exec_users.results[0].status, UserStatus::Ok);
    assert_eq!(exec_users.results[1].macro_id, bob);
    assert_eq!(exec_users.results[1].status, UserStatus::NoLinks);
    assert_eq!(exec_users.results[2].macro_id, huge);
    assert_eq!(exec_users.results[2].status, UserStatus::Failed);
    assert!(
        exec_users.results[2]
            .error
            .as_deref()
            .is_some_and(|e| e.contains("--all-blocks") && e.contains("20000"))
    );
    assert_eq!(exec_users.results[3].macro_id, broken);
    assert_eq!(exec_users.results[3].status, UserStatus::Failed);

    // Rerunning alice is idempotent.
    let rerun = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        BackfillScope::Users(vec![alice]),
    )
    .await
    .expect("rerun user pass");
    assert_eq!(rerun.outcome(), Outcome::Success);
    let PassReport::Users(rerun_users) = rerun.pass else {
        panic!("expected user pass report");
    };
    assert_eq!(rerun_users.total_flagged_threads, 0);
}

#[tokio::test]
async fn block_pass_dry_run_and_execute_bound_ranges_and_track_skips_and_pauses() {
    let store = FakeAttachmentStore {
        table_blocks: block(120),
        default_block_counts: BlockBatchCounts {
            missing: 5,
            flagged: 4,
        },
        ..FakeAttachmentStore::default()
    };

    let dry_config = BlockPassConfig {
        start_block: block(10),
        end_block: Some(block(100)),
        blocks_per_batch: parse_blocks_per_batch("50").expect("50"),
        pause: Duration::from_millis(150),
    };
    let dry_report = execute_backfill(
        &store,
        sample_request(BackfillMode::DryRun),
        BackfillScope::Blocks(dry_config),
    )
    .await
    .expect("dry-run block pass");

    assert_eq!(dry_report.outcome(), Outcome::Success);
    assert_eq!(
        store.recorded_block_count_calls(),
        vec![(10, 60), (60, 100)]
    );
    assert!(store.recorded_block_flag_calls().is_empty());
    assert_eq!(store.recorded_sleeps(), vec![Duration::from_millis(150)]);
    let PassReport::Blocks(dry_blocks) = dry_report.pass else {
        panic!("expected block pass report");
    };
    assert_eq!(dry_blocks.table_blocks, 120);
    assert_eq!(dry_blocks.start_block, 10);
    assert_eq!(dry_blocks.end_block, 100);
    assert_eq!(dry_blocks.batches_completed, 2);
    assert_eq!(dry_blocks.unflagged_thread_updates, 10);
    assert_eq!(dry_blocks.flagged_thread_updates, 0);
    assert_eq!(dry_blocks.skipped_locked_updates, 0);
    assert!(dry_blocks.completed);
    assert!(!dry_blocks.reached_table_end);
    assert_eq!(dry_blocks.next_start_block, 100);

    let exec_config = BlockPassConfig {
        start_block: block(100),
        end_block: None,
        blocks_per_batch: parse_blocks_per_batch("50").expect("50"),
        pause: Duration::from_millis(200),
    };
    let exec_report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        BackfillScope::Blocks(exec_config),
    )
    .await
    .expect("execute block pass");

    assert_eq!(exec_report.outcome(), Outcome::Success);
    assert_eq!(store.recorded_block_flag_calls(), vec![(100, 120)]);
    let PassReport::Blocks(exec_blocks) = exec_report.pass else {
        panic!("expected block pass report");
    };
    assert_eq!(exec_blocks.unflagged_thread_updates, 5);
    assert_eq!(exec_blocks.flagged_thread_updates, 4);
    assert_eq!(exec_blocks.skipped_locked_updates, 1);
    assert!(exec_blocks.completed);
    assert!(exec_blocks.reached_table_end);
    assert_eq!(exec_blocks.next_start_block, 120);
}

#[tokio::test]
async fn block_pass_splits_on_statement_timeout_and_retries_transient_errors() {
    let store = FakeAttachmentStore {
        table_blocks: block(8),
        default_block_counts: BlockBatchCounts {
            missing: 2,
            flagged: 2,
        },
        ..FakeAttachmentStore::default()
    };

    // First batch 0..4 times out -> splits to 0..2 and 2..4; 0..2 times out -> 0..1 and 1..2.
    store.push_block_behavior(0, 4, FakeBlockBehavior::Timeout);
    store.push_block_behavior(0, 2, FakeBlockBehavior::Timeout);
    // 2..4 hits two transient errors then succeeds (exponential backoff: 2s, 4s).
    store.push_block_behavior(2, 4, FakeBlockBehavior::Retryable("lock timeout"));
    store.push_block_behavior(2, 4, FakeBlockBehavior::Retryable("deadlock detected"));
    store.push_block_behavior(
        2,
        4,
        FakeBlockBehavior::Counts(BlockBatchCounts {
            missing: 3,
            flagged: 2,
        }),
    );

    // Second batch 4..8 hits 5 consecutive retryable failures -> stops with next_start_block = 4.
    for _ in 0..BATCH_TRIES {
        store.push_block_behavior(4, 8, FakeBlockBehavior::Retryable("connection reset"));
    }

    let config = BlockPassConfig {
        start_block: block(0),
        end_block: None,
        blocks_per_batch: parse_blocks_per_batch("4").expect("4"),
        pause: Duration::from_millis(50),
    };

    let report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        BackfillScope::Blocks(config),
    )
    .await
    .expect("block pass with timeout split and interruption");

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(
        store.recorded_block_flag_calls(),
        vec![
            (0, 4),
            (0, 2),
            (0, 1),
            (1, 2),
            (2, 4),
            (2, 4),
            (2, 4),
            (4, 8),
            (4, 8),
            (4, 8),
            (4, 8),
            (4, 8),
        ]
    );
    assert_eq!(
        store.recorded_sleeps(),
        vec![
            Duration::from_secs(2),
            Duration::from_secs(4),
            Duration::from_millis(50),
            Duration::from_secs(2),
            Duration::from_secs(4),
            Duration::from_secs(8),
            Duration::from_secs(16),
        ]
    );

    let PassReport::Blocks(blocks) = report.pass else {
        panic!("expected block pass report");
    };
    assert_eq!(blocks.batches_completed, 1);
    assert_eq!(blocks.timeout_splits, 2);
    assert_eq!(blocks.unflagged_thread_updates, 7);
    assert_eq!(blocks.flagged_thread_updates, 6);
    assert_eq!(blocks.skipped_locked_updates, 1);
    assert!(!blocks.completed);
    assert!(!blocks.reached_table_end);
    assert_eq!(blocks.next_start_block, 4);
    assert!(
        blocks
            .error
            .as_deref()
            .is_some_and(|e| e.contains("connection reset"))
    );
}

#[tokio::test]
async fn single_block_statement_timeout_stops_without_retrying_and_reports_resume_block() {
    let store = FakeAttachmentStore {
        table_blocks: block(1),
        ..FakeAttachmentStore::default()
    };
    store.push_block_behavior(0, 1, FakeBlockBehavior::Timeout);

    let config = BlockPassConfig {
        start_block: block(0),
        end_block: None,
        blocks_per_batch: parse_blocks_per_batch("1").expect("1"),
        pause: Duration::from_millis(0),
    };

    let report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        BackfillScope::Blocks(config),
    )
    .await
    .expect("single-block timeout report");

    assert_eq!(report.outcome(), Outcome::OperationalFailure);
    assert_eq!(store.recorded_block_flag_calls(), vec![(0, 1)]);
    assert!(store.recorded_sleeps().is_empty());
    let PassReport::Blocks(blocks) = report.pass else {
        panic!("expected block pass report");
    };
    assert!(!blocks.completed);
    assert_eq!(blocks.next_start_block, 0);
    assert!(blocks.error.as_deref().is_some_and(|e| e.contains("57014")));
}

#[tokio::test]
async fn block_count_failure_propagates_as_operational_error() {
    let store = FakeAttachmentStore {
        fail_block_count: Some("reading email_attachments block count failed"),
        ..FakeAttachmentStore::default()
    };

    let err = execute_backfill(
        &store,
        sample_request(BackfillMode::DryRun),
        BackfillScope::Blocks(BlockPassConfig {
            start_block: block(0),
            end_block: None,
            blocks_per_batch: BlocksPerBatch::DEFAULT,
            pause: Duration::from_millis(DEFAULT_PAUSE_MS),
        }),
    )
    .await
    .expect_err("block count error should propagate");
    assert!(
        err.format_current_context()
            .to_string()
            .contains("email_attachments block count")
    );
}

#[test]
fn numeric_parsers_enforce_bounds_and_i64_overflow() {
    assert_eq!(Concurrency::default().get(), DEFAULT_CONCURRENCY);
    assert_eq!(DEFAULT_CONCURRENCY, 1);
    assert_eq!(MAX_CONCURRENCY, 50);
    assert_eq!(parse_concurrency("1").expect("1").get(), 1);
    assert_eq!(parse_concurrency(" 50 ").expect("50").get(), 50);
    assert!(parse_concurrency("0").is_err());
    assert!(parse_concurrency("51").is_err());
    assert!(parse_concurrency("-1").is_err());

    assert_eq!(BlocksPerBatch::default().get(), DEFAULT_BLOCKS_PER_BATCH);
    assert_eq!(DEFAULT_BLOCKS_PER_BATCH, 50);
    assert_eq!(MAX_BLOCKS_PER_BATCH, 2_000);
    assert_eq!(parse_blocks_per_batch("1").expect("1").get(), 1);
    assert_eq!(parse_blocks_per_batch(" 2000 ").expect("2000").get(), 2_000);
    assert!(parse_blocks_per_batch("0").is_err());
    assert!(parse_blocks_per_batch("2001").is_err());
    assert!(parse_blocks_per_batch("-5").is_err());

    assert_eq!(parse_block_number("0").expect("0").get(), 0);
    assert_eq!(
        parse_block_number(&i64::MAX.to_string())
            .expect("i64::MAX")
            .get(),
        i64::MAX
    );
    let overflow = (i64::MAX as u64 + 1).to_string();
    assert!(parse_block_number(&overflow).is_err());
    assert!(parse_block_number("-1").is_err());
    assert!(parse_block_number("abc").is_err());

    // Overflow-safe stepping and midpoint near i64::MAX.
    let near_max = block(i64::MAX - 2);
    assert_eq!(
        near_max.saturating_add_batch(BlocksPerBatch::DEFAULT).get(),
        i64::MAX
    );
    assert_eq!(near_max.midpoint(block(i64::MAX)).get(), i64::MAX - 1);
}

#[test]
fn scope_resolution_enforces_explicit_execute_scope_and_block_range_rules() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");

    let empty_cli = CliScopeInputs {
        macro_ids: &[],
        all_blocks: false,
        start_block: None,
        end_block: None,
        blocks_per_batch: None,
        pause_ms: None,
    };
    let empty_env = EnvScopeInputs {
        macro_ids: None,
        start_block: None,
        end_block: None,
        blocks_per_batch: None,
        pause_ms: None,
    };

    // Bare dry-run scans blocks; bare execute refuses.
    let dry_blocks =
        resolve_backfill_scope(&empty_cli, &empty_env, BackfillMode::DryRun).expect("bare dry-run");
    assert_eq!(
        dry_blocks,
        BackfillScope::Blocks(BlockPassConfig {
            start_block: block(0),
            end_block: None,
            blocks_per_batch: BlocksPerBatch::DEFAULT,
            pause: Duration::from_millis(DEFAULT_PAUSE_MS),
        })
    );
    assert_eq!(
        dry_blocks.confirmation_scope(),
        "heap-block pass [0..table-end]"
    );

    assert!(matches!(
        resolve_backfill_scope(&empty_cli, &empty_env, BackfillMode::Execute),
        Err(ScopeError::Refusal(TargetRefusal::ExecuteRequiresScope))
    ));

    // --all-blocks overrides MACRO_IDS even when MACRO_IDS is invalid.
    let all_blocks_cli = CliScopeInputs {
        all_blocks: true,
        start_block: Some(block(10)),
        end_block: Some(block(50)),
        blocks_per_batch: Some(parse_blocks_per_batch("25").expect("25")),
        pause_ms: Some(100),
        ..empty_cli
    };
    let bad_macro_env = EnvScopeInputs {
        macro_ids: Some("not-a-macro-id"),
        ..empty_env
    };
    let resolved_blocks =
        resolve_backfill_scope(&all_blocks_cli, &bad_macro_env, BackfillMode::Execute)
            .expect("all-blocks execute");
    assert_eq!(
        resolved_blocks.confirmation_scope(),
        "heap-block pass [10..50]"
    );
    assert_eq!(
        resolved_blocks.confirmation_knobs(Concurrency::DEFAULT),
        "blocks-per-batch 25, pause 100ms, concurrency 1"
    );

    // Invalid block range (end <= start) refuses.
    for end in [block(10), block(5)] {
        let invalid_range_cli = CliScopeInputs {
            all_blocks: true,
            start_block: Some(block(10)),
            end_block: Some(end),
            ..empty_cli
        };
        assert!(matches!(
            resolve_backfill_scope(&invalid_range_cli, &empty_env, BackfillMode::DryRun),
            Err(ScopeError::Refusal(TargetRefusal::InvalidBlockRange { .. }))
        ));
    }

    // --end-block or END_BLOCK with --macro-id or MACRO_IDS refuses.
    let cli_ids = vec![alice.clone(), bob.clone(), alice.clone()];
    let users_cli = CliScopeInputs {
        macro_ids: &cli_ids,
        ..empty_cli
    };
    let end_block_env = EnvScopeInputs {
        end_block: Some("100"),
        ..empty_env
    };
    assert!(matches!(
        resolve_backfill_scope(&users_cli, &end_block_env, BackfillMode::DryRun),
        Err(ScopeError::Refusal(TargetRefusal::EndBlockWithMacroIds))
    ));

    let env_ids_and_end = EnvScopeInputs {
        macro_ids: Some("macro|alice@example.com"),
        end_block: Some("100"),
        ..empty_env
    };
    assert!(matches!(
        resolve_backfill_scope(&empty_cli, &env_ids_and_end, BackfillMode::DryRun),
        Err(ScopeError::Refusal(TargetRefusal::EndBlockWithMacroIds))
    ));

    // --macro-id deduplicates and never echoes emails in confirmation_scope.
    let users_scope =
        resolve_backfill_scope(&users_cli, &empty_env, BackfillMode::Execute).expect("users scope");
    assert_eq!(users_scope, BackfillScope::Users(vec![alice.clone(), bob]));
    assert_eq!(users_scope.confirmation_scope(), "2 macro IDs");
    assert!(!users_scope.confirmation_scope().contains("alice"));

    let single = BackfillScope::Users(vec![alice]);
    assert_eq!(single.confirmation_scope(), "1 macro ID");
    assert!(!single.confirmation_scope().contains("alice"));

    // Invalid MACRO_IDS entries report position only without echoing raw email.
    let invalid_env_ids = EnvScopeInputs {
        macro_ids: Some("macro|alice@example.com,secret@example.com"),
        ..empty_env
    };
    match resolve_backfill_scope(&empty_cli, &invalid_env_ids, BackfillMode::DryRun) {
        Err(ScopeError::Config(err)) => {
            assert_eq!(err, ConfigError::InvalidMacroIdInEnv { position: 2 });
            assert!(!err.to_string().contains("secret@example.com"));
        }
        other => panic!("expected invalid env config error, got {other:?}"),
    }

    // Invalid block env vars return ConfigError.
    assert!(matches!(
        resolve_backfill_scope(
            &empty_cli,
            &EnvScopeInputs {
                blocks_per_batch: Some("2001"),
                ..empty_env
            },
            BackfillMode::DryRun
        ),
        Err(ScopeError::Config(ConfigError::InvalidBlocksPerBatchEnv))
    ));
    assert!(matches!(
        resolve_backfill_scope(
            &empty_cli,
            &EnvScopeInputs {
                start_block: Some("-1"),
                ..empty_env
            },
            BackfillMode::DryRun
        ),
        Err(ScopeError::Config(ConfigError::InvalidStartBlockEnv))
    ));
    assert!(matches!(
        resolve_backfill_scope(
            &empty_cli,
            &EnvScopeInputs {
                pause_ms: Some("bad"),
                ..empty_env
            },
            BackfillMode::DryRun
        ),
        Err(ScopeError::Config(ConfigError::InvalidPauseMsEnv))
    ));
}

#[test]
fn ambient_environment_and_process_override_validation_fail_closed() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("prod")).is_err());
    assert!(validate_ambient_environment(Environment::Production, Some("staging")).is_err());

    assert!(
        validate_process_overrides([OsString::from("PATH"), OsString::from("DATABASE_URL")])
            .is_ok()
    );
    for forbidden in [
        "PGHOST",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSSLMODE",
        "PG_CUSTOM",
        "LOG_SENSITIVE_BODIES",
    ] {
        let err = validate_process_overrides([OsString::from(forbidden)])
            .expect_err("forbidden ambient override");
        assert!(err.to_string().contains(forbidden), "{err}");
    }
}

#[test]
fn postgres_url_validation_enforces_environment_tls_host_and_redaction_rules() {
    let local = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:s3cr3t%21@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local url");
    assert_eq!(local.host(), "127.0.0.1");
    assert_eq!(local.port(), 5439);
    assert_eq!(local.database(), "macrodb");
    assert_eq!(local.username(), Some("localuser"));
    assert_eq!(local.password(), Some("s3cr3t!"));
    assert_eq!(local.ssl_mode(), SslMode::Disable);
    assert_eq!(local.sanitized_display(), "127.0.0.1:5439/macrodb");
    let debug = format!("{local:?}");
    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(!debug.contains("localuser"), "{debug}");

    let ipv6_local = parse_postgres_url(Environment::Local, "postgresql://[::1]/macrodb")
        .expect("valid ipv6 loopback");
    assert_eq!(ipv6_local.sanitized_display(), "[::1]:5432/macrodb");
    assert_eq!(ipv6_local.ssl_mode(), SslMode::Prefer);

    let dev = parse_postgres_url(
        Environment::Develop,
        "postgres://app:pass@macro-db-dev.example.com:5432/macrodb",
    )
    .expect("valid dev url");
    assert_eq!(dev.ssl_mode(), SslMode::Require);

    let prod = parse_postgres_url(
        Environment::Production,
        "postgres://app:pass@macro-db-prod.example.com/macrodb?sslmode=verify-full",
    )
    .expect("valid prod url");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    let rejected = [
        (Environment::Local, ""),
        (Environment::Local, " postgres://127.0.0.1:5432/macrodb "),
        (Environment::Local, "http://127.0.0.1:5432/macrodb"),
        (Environment::Local, "postgres://127.0.0.1:0/macrodb"),
        (Environment::Local, "postgres://127.0.0.1:5432/macrodb#frag"),
        (Environment::Local, "postgres://127.0.0.1:5432/"),
        (Environment::Local, "postgres://127.0.0.1:5432/a/b"),
        (Environment::Local, "postgres://127.0.0.1:5432/macrodb?"),
        (
            Environment::Local,
            "postgres://127.0.0.1:5432/macrodb?host=evil.internal",
        ),
        (
            Environment::Local,
            "postgres://127.0.0.1:5432/macrodb?sslmode=disable&sslmode=require",
        ),
        (
            Environment::Local,
            "postgres://macro-db-dev.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://db.localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://db.localhost.localdomain:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://localstack:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://[::1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://[::ffff:127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0.0.0.0:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://127.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://2130706433:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0x7f000001:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0177.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://db.prd.example.com:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://macro-db-dev.abc.us-east-1.rds.amazonaws.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=allow",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=prefer",
        ),
    ];

    for (env, url) in rejected {
        assert!(
            parse_postgres_url(env, url).is_err(),
            "expected refusal for env={env} url={url}"
        );
    }
}
