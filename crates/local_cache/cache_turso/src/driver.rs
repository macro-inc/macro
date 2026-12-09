use crate::sql::{Reportable, Template};
use crate::{PhysicalResetReason, TursoStorageError};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use turso_core::{
    CheckpointMode, CheckpointResult, Connection, IOExt, LimboError, Row, Statement, StepResult,
    SyncMode, Value, WalAutoActions,
};

pub(crate) type Values = Vec<Value>;
pub(crate) type Rows = Vec<Values>;

/// Distinct statement texts kept prepared per connection. Turso parses and
/// compiles on every `Connection::prepare`; most of the storage's statements
/// are a fixed set of about fifty run many times per hydrate and read. A kept
/// statement holds tens of KB, and browser memory never shrinks, so the bound
/// stays near that working set.
const CACHED_STATEMENT_TEXTS: usize = 96;
/// Texts remembered as run once. A text is kept only from its second use, so
/// texts built per call (IN-lists sized to their keys) and one-off schema
/// reads never take a slot.
const REMEMBERED_TEXTS: usize = 4096;
/// Prepared copies kept per text, for a text that runs nested within itself.
const CACHED_COPIES_PER_TEXT: usize = 2;

/// WAL frames from which an idle checkpoint is due. Turso checkpoints inside
/// the COMMIT that takes the WAL past 1,000 frames beyond the last checkpoint;
/// checkpointing at half that between requests leaves a request room for 500
/// frames (2 MB) before its own COMMIT would.
pub(crate) const CHECKPOINT_DUE_FRAMES: u64 = 500;

/// WAL frames from which an idle checkpoint is due on a connection with
/// Turso's own checkpoint off (the browser's). Each checkpoint changes the
/// WAL's state, and Turso then drops the page cache at the next read, so the
/// next request reads its pages back from the file. Copying at 4,000 frames
/// (16 MB) instead of 500 lets a backfill that pauses between pages copy
/// every ten pages or so instead of after each.
pub(crate) const OWNED_CHECKPOINT_DUE_FRAMES: u64 = 4_000;

/// WAL frames at which a connection with Turso's own checkpoint off copies
/// the WAL right after the COMMIT that reached them, when no quiet moment
/// came first: the bound on the WAL (40 MB) and on what an open after a
/// crash reads back.
pub(crate) const CHECKPOINT_CAP_FRAMES: u64 = 10_000;

/// What an idle checkpoint request did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalCheckpoint {
    /// Whether a checkpoint ran. A reader on another connection can leave it
    /// nothing to copy, so `backfilled_frames` may still be zero.
    pub ran: bool,
    /// Frames in the WAL when the request looked.
    pub wal_frames: u64,
    /// Frames this checkpoint copied into the database file.
    pub backfilled_frames: u64,
}

/// Where the WAL ends: every commit to the file moves it, and nothing else
/// does until the log starts over (at the next write, or in the checkpoint of
/// a connection that owns its checkpoints). Two equal positions mean nothing
/// was committed to the file in between, through any connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalPosition {
    checkpoint_seq_no: u32,
    max_frame: u64,
}

/// A connection and the statements prepared on it.
///
/// Clones share one statement cache. Cached statements hold their connection,
/// so the owner calls [`Db::release_statements`] before closing it.
#[derive(Clone)]
pub(crate) struct Db {
    connection: Arc<Connection>,
    statements: Option<Arc<Mutex<StatementCache>>>,
    /// The WAL (checkpoint sequence, last frame) the last idle checkpoint
    /// copied completely, as the copy reported it; until a write changes it,
    /// the WAL stays due but holds nothing to copy.
    copied_wal: Arc<Mutex<Option<(u32, u64)>>>,
    /// Flushes the WAL of a connection whose COMMIT does not
    /// (`synchronous = NORMAL`, the browser's), so a
    /// [durable](Durability::Durable) write is on disk before it returns.
    wal_flush: Option<WalFlush>,
}

/// Flushes a connection's WAL to disk.
pub(crate) type WalFlush = Arc<dyn Fn() -> Result<(), ()> + Send + Sync>;

/// Whether a write must be on disk before it returns, or may wait for the
/// connection's next flush.
///
/// A connection that defers its flush (the browser's) loses at most its
/// newest unflushed commits in an OS crash or power loss, and keeps every
/// commit whole and in order: what remains is the database as it was at an
/// earlier commit. A cache write lost that way is fetched again. A write the
/// caller reports, or acts on outside the cache, is durable: a mutation
/// queued, claimed, settled, deferred or dropped, and a queue salvaged into a
/// new file. Native connections flush in every COMMIT, so both are durable
/// there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Durability {
    /// May wait for the next flush.
    Cache,
    /// On disk before the transaction returns.
    Durable,
}

impl Db {
    /// A connection whose prepared statements are kept for reuse.
    pub(crate) fn cached(connection: Arc<Connection>) -> Self {
        Self {
            connection,
            statements: Some(Arc::new(Mutex::new(StatementCache::default()))),
            copied_wal: Arc::default(),
            wal_flush: None,
        }
    }

    /// A connection that prepares every statement afresh, for short-lived uses
    /// such as opening checks that run before storage owns the connection.
    pub(crate) fn uncached(connection: Arc<Connection>) -> Self {
        Self {
            connection,
            statements: None,
            copied_wal: Arc::default(),
            wal_flush: None,
        }
    }

    /// Flushes the WAL with `flush` after each durable write, for a connection
    /// whose COMMIT does not flush.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn with_wal_flush(mut self, flush: WalFlush) -> Self {
        self.wal_flush = Some(flush);
        self
    }

    /// Runs this connection's COMMITs with `mode`, as the browser's runs NORMAL.
    #[cfg(test)]
    pub(crate) fn set_sync_mode(&self, mode: SyncMode) {
        self.connection.set_sync_mode(mode);
    }

    /// Makes the commits so far durable, when this connection's COMMIT did not.
    fn flush_durable(&self) -> Result<(), TursoStorageError> {
        match &self.wal_flush {
            Some(flush) if self.connection.get_sync_mode() != SyncMode::Full => {
                flush().map_err(|()| {
                    TursoStorageError::reset(PhysicalResetReason::TransactionOutcomeUncertain)
                })
            }
            _ => Ok(()),
        }
    }

    #[cfg(test)]
    pub(crate) fn cached_copies(&self, sql: &str) -> usize {
        self.statements
            .as_ref()
            .map_or(0, |statements| statements.lock().unwrap().copies(sql))
    }

    /// Kept statement texts that contain `needle`.
    #[cfg(test)]
    pub(crate) fn cached_texts_containing(&self, needle: &str) -> usize {
        self.statements.as_ref().map_or(0, |statements| {
            statements
                .lock()
                .unwrap()
                .texts
                .keys()
                .filter(|sql| sql.contains(needle))
                .count()
        })
    }

    #[cfg(test)]
    pub(crate) fn cached_texts(&self) -> usize {
        self.statements
            .as_ref()
            .map_or(0, |statements| statements.lock().unwrap().texts.len())
    }

    /// Turns Turso's own checkpoint and log restart off, as the browser's
    /// connection opens.
    #[cfg(test)]
    pub(crate) fn disable_turso_checkpoints(&self) {
        self.connection.wal_auto_actions_disable();
    }

    /// Whether Turso's own checkpoint and log restart are off on this
    /// connection, as on the browser's: the storage then copies the WAL and
    /// starts it over itself.
    pub(crate) fn owns_checkpoints(&self) -> bool {
        !self
            .connection
            .wal_auto_actions()
            .contains(WalAutoActions::Checkpoint)
    }

    /// Copies the WAL into the database file when it holds at least `frames`
    /// frames. Call it outside a transaction.
    ///
    /// This is the passive checkpoint Turso itself runs inside COMMIT, run
    /// earlier; Turso keeps restarting the log at the next write and
    /// checkpointing on close. A failure is Turso's own too: the WAL stays
    /// whole and the next checkpoint copies it again. The page cache is kept,
    /// as in COMMIT. Once a passive copy is complete the WAL stays due until
    /// the next write starts it over, so calls in between skip it.
    ///
    /// On a connection that [owns its checkpoints](Self::owns_checkpoints)
    /// nothing else starts the log over, so a complete copy is followed by a
    /// restart checkpoint with nothing left to copy. Turso's restart
    /// checkpoint starts the log over before it syncs the database file, so
    /// one that copied frames and then failed to sync would let the next
    /// write overwrite frames the file may not hold.
    pub(crate) fn checkpoint_over(&self, frames: u64) -> Result<WalCheckpoint, TursoStorageError> {
        let wal = self
            .connection
            .wal_state()
            .map_err(|_| TursoStorageError::Database)?;
        let wal_frames = wal.max_frame;
        let position = Some((wal.checkpoint_seq_no, wal_frames));
        let mut outcome = WalCheckpoint {
            ran: false,
            wal_frames,
            backfilled_frames: 0,
        };
        let mut copied_wal = self
            .copied_wal
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if wal_frames < frames.max(1) || *copied_wal == position {
            return Ok(outcome);
        }
        // The pager's checkpoint with the page cache kept, as Turso's own
        // COMMIT runs it. `Connection::checkpoint` clears the whole cache
        // afterwards, so the next requests read back every page they touch.
        // The pages it copies are the ones the cache already holds.
        match self.run_checkpoint(CheckpointMode::Passive {
            upper_bound_inclusive: None,
        }) {
            Ok(copied) => {
                // The frame count is this connection's own view and can be
                // stale; the copy reports the log it actually copied. A log
                // started over meanwhile records nothing.
                let generation = self
                    .connection
                    .wal_state()
                    .map_err(|_| TursoStorageError::Database)?
                    .checkpoint_seq_no;
                let complete =
                    copied.everything_backfilled() && generation == wal.checkpoint_seq_no;
                *copied_wal = complete.then_some((generation, copied.wal_max_frame));
                // The copy stands whether or not the log starts over: a busy
                // or failed restart leaves a log that is all in the file, and
                // the next due copy restarts it.
                if complete
                    && self.owns_checkpoints()
                    && self.run_checkpoint(CheckpointMode::Restart).is_ok()
                {
                    *copied_wal = None;
                }
                outcome.ran = true;
                outcome.backfilled_frames = copied.wal_checkpoint_backfilled;
                Ok(outcome)
            }
            Err(LimboError::Busy | LimboError::BusySnapshot) => Ok(outcome),
            Err(_) => Err(TursoStorageError::Database),
        }
    }

    /// On a connection that [owns its checkpoints](Self::owns_checkpoints),
    /// copies what is left of the WAL and empties its file, as Turso does on
    /// close when its own checkpoint is on, so the next open has no log to
    /// read back. The file is emptied even when the log was just started
    /// over: a restart leaves the old frames in the file.
    pub(crate) fn checkpoint_before_close(&self) {
        if !self.owns_checkpoints() {
            return;
        }
        let copied = self
            .run_checkpoint(CheckpointMode::Passive {
                upper_bound_inclusive: None,
            })
            .is_ok_and(|copied| copied.everything_backfilled());
        if copied {
            let _ = self.run_checkpoint(CheckpointMode::Truncate {
                upper_bound_inclusive: None,
            });
        }
    }

    /// The pager's checkpoint with the page cache kept, as Turso's own COMMIT
    /// runs it.
    fn run_checkpoint(&self, mode: CheckpointMode) -> Result<CheckpointResult, LimboError> {
        let pager = self.connection.get_pager();
        let checkpoint = pager
            .io
            .block(|| pager.checkpoint(mode, self.connection.get_sync_mode(), false));
        if checkpoint.is_err() {
            pager.cleanup_after_checkpoint_failure();
        }
        checkpoint
    }

    /// Where this connection's WAL ends, when it [owns its
    /// checkpoints](Self::owns_checkpoints): no other connection writes to
    /// its file, so its own view is current.
    fn owned_wal_end(&self) -> Option<(u32, u64)> {
        if !self.owns_checkpoints() {
            return None;
        }
        let wal = self.connection.wal_state().ok()?;
        Some((wal.checkpoint_seq_no, wal.max_frame))
    }

    /// The end of the WAL. A read first moves this connection's view to the
    /// end of the log, so a commit through another connection shows too.
    pub(crate) fn wal_position(&self) -> Result<WalPosition, TursoStorageError> {
        query_each(self, "SELECT 1 FROM meta LIMIT 1", Vec::new(), |_| Ok(()))?;
        let wal = self
            .connection
            .wal_state()
            .map_err(|_| TursoStorageError::Database)?;
        Ok(WalPosition {
            checkpoint_seq_no: wal.checkpoint_seq_no,
            max_frame: wal.max_frame,
        })
    }

    /// Drops every cached statement, and with it their connection references.
    pub(crate) fn release_statements(&self) {
        if let Some(statements) = &self.statements {
            match statements.lock() {
                Ok(mut cache) => cache.clear(),
                Err(poisoned) => poisoned.into_inner().clear(),
            }
        }
    }

    /// Releases cached prepared statements and evicts clean, unpinned pages
    /// from Turso's page cache without disturbing dirty pages or durable state,
    /// then restores the normal page-cache capacity.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn shrink_memory(&self, target_pages: usize) {
        self.release_statements();
        let pager = self.connection.get_pager();
        let _ = pager.change_page_cache_size(1);
        let _ = pager.change_page_cache_size(target_pages.max(1));
    }
}

impl std::ops::Deref for Db {
    type Target = Arc<Connection>;

    fn deref(&self) -> &Self::Target {
        &self.connection
    }
}

#[derive(Default)]
struct StatementCache {
    texts: HashMap<String, CachedText>,
    /// Hashes of texts run once and not kept.
    seen_once: HashSet<u64>,
    clock: u64,
}

struct CachedText {
    statements: Vec<Statement>,
    last_used: u64,
}

impl StatementCache {
    fn take(&mut self, sql: &str) -> Option<Statement> {
        self.clock += 1;
        let text = self.texts.get_mut(sql)?;
        text.last_used = self.clock;
        text.statements.pop()
    }

    fn put(&mut self, sql: String, statement: Statement) {
        self.clock += 1;
        let known = self.texts.contains_key(&sql);
        if !known && !self.seen_before(&sql) {
            return;
        }
        if !known && self.texts.len() >= CACHED_STATEMENT_TEXTS {
            let oldest = self
                .texts
                .iter()
                .min_by_key(|(_, text)| text.last_used)
                .map(|(sql, _)| sql.clone());
            if let Some(oldest) = oldest {
                self.texts.remove(&oldest);
            }
        }
        let clock = self.clock;
        let text = self.texts.entry(sql).or_insert_with(|| CachedText {
            statements: Vec::new(),
            last_used: clock,
        });
        text.last_used = clock;
        if text.statements.len() < CACHED_COPIES_PER_TEXT {
            text.statements.push(statement);
        }
    }

    /// Whether `sql` ran once before; remembers it otherwise.
    fn seen_before(&mut self, sql: &str) -> bool {
        let mut hasher = DefaultHasher::new();
        sql.hash(&mut hasher);
        let hash = hasher.finish();
        if self.seen_once.remove(&hash) {
            return true;
        }
        if self.seen_once.len() >= REMEMBERED_TEXTS {
            self.seen_once.clear();
        }
        self.seen_once.insert(hash);
        false
    }

    fn clear(&mut self) {
        self.texts.clear();
        self.seen_once.clear();
    }

    #[cfg(test)]
    fn copies(&self, sql: &str) -> usize {
        self.texts.get(sql).map_or(0, |text| text.statements.len())
    }
}

/// A prepared statement that returns to its connection's cache when dropped,
/// unless a run or reset of it failed.
pub(crate) struct Prepared {
    statement: Option<Statement>,
    sql: String,
    /// Whether slow-query telemetry may send the text: it was built only from
    /// this crate's own fragments (see [`crate::sql`]).
    reportable: Reportable,
    cache: Option<Arc<Mutex<StatementCache>>>,
}

impl Prepared {
    /// Placeholders in the statement text.
    pub(crate) fn parameters_count(&self) -> usize {
        self.statement
            .as_ref()
            .map_or(0, Statement::parameters_count)
    }

    fn statement(&mut self) -> Result<&mut Statement, TursoStorageError> {
        self.statement.as_mut().ok_or(TursoStorageError::Database)
    }

    /// Keeps this statement out of the cache: its last run or reset failed.
    fn discard(&mut self) {
        self.cache = None;
    }
}

#[cfg(test)]
impl std::ops::Deref for Prepared {
    type Target = Statement;

    fn deref(&self) -> &Statement {
        self.statement
            .as_ref()
            .expect("a prepared statement holds its statement until dropped")
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        let (Some(cache), Some(mut statement)) = (self.cache.take(), self.statement.take()) else {
            return;
        };
        if statement.reset().is_err() {
            return;
        }
        statement.clear_bindings();
        statement.reset_metrics();
        if let Ok(mut cache) = cache.lock() {
            cache.put(std::mem::take(&mut self.sql), statement);
        }
    }
}

struct RunFailure {
    error: TursoStorageError,
    execution_completed: bool,
    cleanup_failed: bool,
}

impl RunFailure {
    fn execution(error: TursoStorageError) -> Self {
        Self {
            error,
            execution_completed: false,
            cleanup_failed: false,
        }
    }

    fn cleanup(execution_completed: bool) -> Self {
        Self {
            error: TursoStorageError::reset(PhysicalResetReason::TransactionOutcomeUncertain),
            execution_completed,
            cleanup_failed: true,
        }
    }
}

pub(crate) fn prepare<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
) -> Result<Prepared, TursoStorageError> {
    prepare_turso(connection, sql.into()).map_err(TursoStorageError::turso)
}

/// Prepares generated SQL that has another plan to fall back on, returning
/// `None` when Turso's parser refuses it. Turso bounds expression depth by its
/// parser's recursion and the expression tree's height, so only the parser can
/// say whether a deep expression fits.
pub(crate) fn prepare_unless_refused<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
) -> Result<Option<Prepared>, TursoStorageError> {
    match prepare_turso(connection, sql.into()) {
        Ok(prepared) => Ok(Some(prepared)),
        Err(LimboError::LexerError(_)) => Ok(None),
        Err(error) => Err(TursoStorageError::turso(error)),
    }
}

fn prepare_turso(connection: &Db, template: Template<'_>) -> Result<Prepared, LimboError> {
    let sql = template.text();
    let cached = connection
        .statements
        .as_ref()
        .and_then(|statements| statements.lock().ok()?.take(sql));
    let statement = match cached {
        Some(statement) => statement,
        None => connection.prepare(sql)?,
    };
    Ok(Prepared {
        statement: Some(statement),
        sql: sql.to_owned(),
        reportable: template.reportable(),
        cache: connection.statements.clone(),
    })
}

pub(crate) fn validate<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
) -> Result<(), TursoStorageError> {
    let mut prepared = prepare(connection, sql)?;
    let statement = prepared.statement()?;
    let reset = checked_reset(statement);
    statement.clear_bindings();
    if reset.is_err() {
        prepared.discard();
    }
    reset
}

pub(crate) fn execute<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
    values: Values,
) -> Result<i64, TursoStorageError> {
    let sql = sql.into();
    #[cfg(all(test, not(target_arch = "wasm32")))]
    if let Some(error) = take_statement_failure(sql.text()) {
        return Err(error);
    }
    let mut statement = prepare(connection, sql)?;
    execute_prepared(&mut statement, values)
}

pub(crate) fn query<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
    values: Values,
) -> Result<Rows, TursoStorageError> {
    let mut statement = prepare(connection, sql)?;
    query_prepared(&mut statement, values)
}

/// Visits each row before stepping again, retaining no result collection.
/// Uses the same checked statement cleanup and telemetry as collected queries.
pub(crate) fn query_each<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
    values: Values,
    visit: impl FnMut(&Row) -> Result<(), TursoStorageError>,
) -> Result<(), TursoStorageError> {
    let mut statement = prepare(connection, sql)?;
    query_each_prepared(&mut statement, values, visit)
}

pub(crate) fn query_each_prepared(
    statement: &mut Prepared,
    values: Values,
    visit: impl FnMut(&Row) -> Result<(), TursoStorageError>,
) -> Result<(), TursoStorageError> {
    let mut visit = visit;
    visit_prepared(statement, values, |row| visit(row).map(|()| true))
        .map(|_| ())
        .map_err(|failure| failure.error)
}

/// Stops a read when the visitor proves later ordered rows cannot improve its
/// bounded result. The same checked reset runs on both early stop and exhaustion.
pub(crate) fn query_until<'s>(
    connection: &Db,
    sql: impl Into<Template<'s>>,
    values: Values,
    visit: impl FnMut(&Row) -> Result<bool, TursoStorageError>,
) -> Result<(), TursoStorageError> {
    let mut statement = prepare(connection, sql)?;
    visit_prepared(&mut statement, values, visit)
        .map(|_| ())
        .map_err(|failure| failure.error)
}

pub(crate) fn execute_prepared(
    statement: &mut Prepared,
    values: Values,
) -> Result<i64, TursoStorageError> {
    execute_prepared_detailed(statement, values).map_err(|failure| failure.error)
}

fn execute_prepared_detailed(statement: &mut Prepared, values: Values) -> Result<i64, RunFailure> {
    let (rows, changed) = run_prepared(statement, values)?;
    if rows.is_empty() {
        Ok(changed)
    } else {
        Err(RunFailure::execution(TursoStorageError::Database))
    }
}

pub(crate) fn query_prepared(
    statement: &mut Prepared,
    values: Values,
) -> Result<Rows, TursoStorageError> {
    run_prepared(statement, values)
        .map(|(rows, _)| rows)
        .map_err(|failure| failure.error)
}

fn run_prepared(statement: &mut Prepared, values: Values) -> Result<(Rows, i64), RunFailure> {
    let mut rows = Vec::new();
    let changed = visit_prepared(statement, values, |row| {
        rows.push(row.get_values().cloned().collect());
        Ok(true)
    })?;
    Ok((rows, changed))
}

fn visit_prepared(
    prepared: &mut Prepared,
    values: Values,
    visit: impl FnMut(&Row) -> Result<bool, TursoStorageError>,
) -> Result<i64, RunFailure> {
    let reportable = prepared.reportable;
    let result = match prepared.statement() {
        Ok(statement) => visit_statement(statement, reportable, values, visit),
        Err(error) => Err(RunFailure::execution(error)),
    };
    if result.is_err() {
        prepared.discard();
    }
    result
}

fn visit_statement(
    statement: &mut Statement,
    reportable: Reportable,
    values: Values,
    mut visit: impl FnMut(&Row) -> Result<bool, TursoStorageError>,
) -> Result<i64, RunFailure> {
    // Time binding, stepping/I/O, row processing, and cleanup, not worker queue
    // wait or statement preparation. Reused statements are timed per execution.
    let timer = crate::query_telemetry::QueryTimer::start();
    let execution = (|| {
        if statement.parameters_count() != values.len() {
            return Err(TursoStorageError::Database);
        }
        for (offset, value) in values.into_iter().enumerate() {
            let index = NonZeroUsize::new(offset + 1).ok_or(TursoStorageError::Database)?;
            statement
                .bind_at(index, value)
                .map_err(TursoStorageError::turso)?;
        }

        loop {
            // The pinned Turso revision completes this rollback without
            // producing rollback-owned File work. Native fault tests use this
            // private scheduler hook to exercise a failure from the rollback's
            // StepResult::IO/IO::step polling boundary without manufacturing a
            // completion or describing a post-success error as completion-delivered.
            #[cfg(all(test, not(target_arch = "wasm32")))]
            let forced_control_io = take_forced_control_io();
            #[cfg(any(not(test), target_arch = "wasm32"))]
            let forced_control_io = false;
            let step = if forced_control_io {
                StepResult::IO
            } else {
                statement.step().map_err(TursoStorageError::turso)?
            };
            match step {
                StepResult::Done => break,
                StepResult::Row => {
                    let row = statement
                        .row()
                        .ok_or_else(|| TursoStorageError::reset(PhysicalResetReason::Corruption))?;
                    if !visit(row)? {
                        break;
                    }
                }
                StepResult::IO => {
                    #[cfg(all(test, not(target_arch = "wasm32")))]
                    record_control_io();
                    statement._io().step().map_err(TursoStorageError::turso)?
                }
                StepResult::Yield => statement._io().step().map_err(TursoStorageError::turso)?,
                StepResult::Busy => return Err(TursoStorageError::turso(LimboError::Busy)),
                StepResult::Interrupt => {
                    return Err(TursoStorageError::turso(LimboError::Interrupt));
                }
            }
        }
        Ok(statement.n_change())
    })();

    // Turso has no separate public finalize call. A checked reset releases the
    // active VM state and I/O before reuse or drop; dropping returns the
    // statement to its connection's cache, or releases it after a failure. Any
    // reset failure makes that cleanup and any surrounding transaction
    // unusable, regardless of the underlying class.
    let reset = checked_reset(statement);
    statement.clear_bindings();
    let result = match (execution, reset) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(RunFailure::execution(error)),
        (execution, Err(_)) => Err(RunFailure::cleanup(execution.is_ok())),
    };
    if let Some(timer) = timer {
        timer.finish(statement.get_sql(), reportable, result.is_ok());
    }
    result
}

fn checked_reset(statement: &mut Statement) -> Result<(), TursoStorageError> {
    let reset = statement
        .reset()
        .map_err(|_| TursoStorageError::reset(PhysicalResetReason::TransactionOutcomeUncertain));
    #[cfg(all(test, not(target_arch = "wasm32")))]
    if take_reset_failure(statement.get_sql()) {
        return Err(TursoStorageError::reset(
            PhysicalResetReason::TransactionOutcomeUncertain,
        ));
    }
    reset
}

pub(crate) fn read_transaction<T>(
    connection: &Db,
    operation: impl FnOnce() -> Result<T, TursoStorageError>,
) -> Result<T, TursoStorageError> {
    transaction(connection, "BEGIN", Durability::Cache, operation)
}

/// Runs `operation` in a write transaction. A [durable](Durability::Durable)
/// one that wrote is on disk when it returns Ok: on a connection whose COMMIT
/// does not flush, its flush follows the COMMIT, and a failed flush is an
/// uncertain outcome, as a failed flush inside COMMIT would be.
pub(crate) fn write_transaction<T>(
    connection: &Db,
    durability: Durability,
    operation: impl FnOnce() -> Result<T, TursoStorageError>,
) -> Result<T, TursoStorageError> {
    // BEGIN IMMEDIATE eagerly initializes Turso's temp database, which reads
    // std::time::Instant and is unsupported in browser WASM. The connection is
    // cache-local and operations are serialized, so a deferred write
    // transaction provides the required atomicity without reserving the writer
    // lock before the first write statement.
    transaction(connection, "BEGIN", durability, operation)
}

fn transaction<T>(
    connection: &Db,
    begin_sql: &'static str,
    durability: Durability,
    operation: impl FnOnce() -> Result<T, TursoStorageError>,
) -> Result<T, TursoStorageError> {
    let wal_end = connection.owned_wal_end();
    let begin = execute_control(connection, begin_sql, TestControlPhase::Begin);
    if let Err(failure) = begin {
        if failure.execution_completed && failure.cleanup_failed {
            let _ = execute_control(connection, "ROLLBACK", TestControlPhase::Rollback);
        }
        return Err(failure.error);
    }

    match operation() {
        Ok(value) => {
            match execute_control(connection, "COMMIT", TestControlPhase::Commit) {
                Ok(_) => {
                    let owned_write = wal_end.is_some() && connection.owned_wal_end() != wal_end;
                    if owned_write {
                        crate::query_telemetry::record_commit();
                    }
                    // A connection that does not own its checkpoints cannot
                    // tell whether the COMMIT wrote, so its flush runs anyway.
                    if durability == Durability::Durable && (owned_write || wal_end.is_none()) {
                        connection.flush_durable()?;
                    }
                    // Turso's own checkpoint would have run here at 1,000 frames.
                    // As with that one, the write stands whether or not the copy
                    // runs; a failed copy leaves the WAL whole. Only a transaction
                    // that wrote copies, so a read never retries a failed copy.
                    if owned_write {
                        let copy_timer = crate::query_telemetry::QueryTimer::start();
                        let copy = connection.checkpoint_over(CHECKPOINT_CAP_FRAMES);
                        if let Some(timer) = copy_timer {
                            timer.finish_capped_checkpoint(&copy);
                        }
                    }
                    Ok(value)
                }
                Err(_) => {
                    let _ = execute_control(connection, "ROLLBACK", TestControlPhase::Rollback);
                    Err(TursoStorageError::reset(
                        PhysicalResetReason::TransactionOutcomeUncertain,
                    ))
                }
            }
        }
        Err(error) => match execute_control(connection, "ROLLBACK", TestControlPhase::Rollback) {
            Ok(_) => Err(error),
            Err(_) => Err(TursoStorageError::reset(
                PhysicalResetReason::TransactionOutcomeUncertain,
            )),
        },
    }
}

fn execute_control(
    connection: &Db,
    sql: &'static str,
    phase: TestControlPhase,
) -> Result<i64, RunFailure> {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    record_control_phase(phase);
    #[cfg(all(test, not(target_arch = "wasm32")))]
    let _phase_guard = TestControlPhaseGuard::enter(phase);
    #[cfg(any(not(test), target_arch = "wasm32"))]
    let _ = phase;
    #[cfg(feature = "migration-test-hooks")]
    if matches!(phase, TestControlPhase::Commit)
        && crate::storage::migration_test_hooks::take_fail_next_commit()
    {
        return Err(RunFailure::execution(TursoStorageError::reset(
            PhysicalResetReason::TransactionOutcomeUncertain,
        )));
    }
    let mut statement = prepare(connection, sql).map_err(RunFailure::execution)?;
    execute_prepared_detailed(&mut statement, Vec::new())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestControlPhase {
    Begin,
    Commit,
    Rollback,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    static RESET_FAILURE_SQL: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static STATEMENT_FAILURE: std::cell::RefCell<Option<(String, TursoStorageError)>> = const { std::cell::RefCell::new(None) };
    static CURRENT_CONTROL_PHASE: std::cell::Cell<Option<TestControlPhase>> = const { std::cell::Cell::new(None) };
    static CONTROL_TRACE: std::cell::RefCell<Vec<TestControlPhase>> = const { std::cell::RefCell::new(Vec::new()) };
    static CONTROL_IO_TRACE: std::cell::RefCell<Vec<TestControlPhase>> = const { std::cell::RefCell::new(Vec::new()) };
    static FORCE_CONTROL_IO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
struct TestControlPhaseGuard {
    previous: Option<TestControlPhase>,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl TestControlPhaseGuard {
    fn enter(phase: TestControlPhase) -> Self {
        let previous = CURRENT_CONTROL_PHASE.with(|current| current.replace(Some(phase)));
        Self { previous }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl Drop for TestControlPhaseGuard {
    fn drop(&mut self) {
        CURRENT_CONTROL_PHASE.with(|current| current.set(self.previous));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn take_reset_failure(sql: &str) -> bool {
    RESET_FAILURE_SQL.with(|fault| {
        if fault.borrow().as_deref() == Some(sql) {
            fault.borrow_mut().take();
            true
        } else {
            false
        }
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn record_control_phase(phase: TestControlPhase) {
    CONTROL_TRACE.with(|trace| trace.borrow_mut().push(phase));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn take_forced_control_io() -> bool {
    current_test_control_phase() == Some(TestControlPhase::Rollback)
        && FORCE_CONTROL_IO.with(|forced| forced.replace(false))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn record_control_io() {
    if let Some(phase) = current_test_control_phase() {
        CONTROL_IO_TRACE.with(|trace| trace.borrow_mut().push(phase));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn current_test_control_phase() -> Option<TestControlPhase> {
    CURRENT_CONTROL_PHASE.with(std::cell::Cell::get)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn take_statement_failure(sql: &str) -> Option<TursoStorageError> {
    STATEMENT_FAILURE.with(|fault| {
        let mut fault = fault.borrow_mut();
        match fault.as_ref() {
            Some((armed, _)) if armed == sql => fault.take().map(|(_, error)| error),
            Some(_) | None => None,
        }
    })
}

/// Makes the next [`execute`] of `sql` on this thread fail with `error`, as
/// a statement that fails partway through would, inside its transaction.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn arm_statement_failure(sql: &str, error: TursoStorageError) {
    STATEMENT_FAILURE.with(|fault| *fault.borrow_mut() = Some((sql.to_owned(), error)));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn arm_reset_failure(sql: &str) {
    RESET_FAILURE_SQL.with(|fault| *fault.borrow_mut() = Some(sql.to_owned()));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn arm_rollback_control_io() {
    FORCE_CONTROL_IO.with(|forced| forced.set(true));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn clear_control_trace() {
    CONTROL_TRACE.with(|trace| trace.borrow_mut().clear());
    CONTROL_IO_TRACE.with(|trace| trace.borrow_mut().clear());
    FORCE_CONTROL_IO.with(|forced| forced.set(false));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn take_control_trace() -> Vec<TestControlPhase> {
    CONTROL_TRACE.with(|trace| std::mem::take(&mut *trace.borrow_mut()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn take_control_io_trace() -> Vec<TestControlPhase> {
    CONTROL_IO_TRACE.with(|trace| std::mem::take(&mut *trace.borrow_mut()))
}

impl From<WalPosition> for cache_core::store::WritePosition {
    fn from(position: WalPosition) -> Self {
        Self {
            epoch: u64::from(position.checkpoint_seq_no),
            offset: position.max_frame,
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;
