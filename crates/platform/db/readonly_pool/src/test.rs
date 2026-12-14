use std::borrow::Cow;
use std::fmt::{self, Display};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use log::LevelFilter;
use sqlx_core::arguments::{Arguments, IntoArguments};
use sqlx_core::column::{Column, ColumnIndex};
use sqlx_core::connection::{ConnectOptions, Connection};
use sqlx_core::database::Database;
use sqlx_core::encode::Encode;
use sqlx_core::error::{BoxDynError, Error};
use sqlx_core::from_row::FromRow;
use sqlx_core::pool::{Pool, PoolOptions};
use sqlx_core::query::Query;
use sqlx_core::query_as::QueryAs;
use sqlx_core::query_scalar::QueryScalar;
use sqlx_core::row::Row;
use sqlx_core::statement::Statement;
use sqlx_core::transaction::{Transaction, TransactionManager};
use sqlx_core::type_info::TypeInfo;
use sqlx_core::types::Type;
use sqlx_core::url::Url;
use sqlx_core::value::{Value, ValueRef};

#[derive(Debug)]
struct StubDb;

#[derive(Debug, Clone, Default)]
struct StubConnectOptions;

#[derive(Debug)]
struct StubConnection;

#[derive(Debug, Default)]
struct StubQueryResult;

impl Extend<StubQueryResult> for StubQueryResult {
    fn extend<T: IntoIterator<Item = StubQueryResult>>(&mut self, _iter: T) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StubTypeInfo;

impl Display for StubTypeInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("stub")
    }
}

impl TypeInfo for StubTypeInfo {
    fn is_null(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "stub"
    }
}

#[derive(Debug)]
struct StubColumn;

impl Column for StubColumn {
    type Database = StubDb;

    fn ordinal(&self) -> usize {
        unimplemented!()
    }

    fn name(&self) -> &str {
        unimplemented!()
    }

    fn type_info(&self) -> &StubTypeInfo {
        unimplemented!()
    }
}

#[derive(Debug)]
struct StubValue;

#[derive(Debug)]
struct StubValueRef;

impl Value for StubValue {
    type Database = StubDb;

    fn as_ref(&self) -> StubValueRef {
        unimplemented!()
    }

    fn type_info(&self) -> Cow<'_, StubTypeInfo> {
        unimplemented!()
    }

    fn is_null(&self) -> bool {
        unimplemented!()
    }
}

impl<'r> ValueRef<'r> for StubValueRef {
    type Database = StubDb;

    fn to_owned(&self) -> StubValue {
        unimplemented!()
    }

    fn type_info(&self) -> Cow<'_, StubTypeInfo> {
        unimplemented!()
    }

    fn is_null(&self) -> bool {
        unimplemented!()
    }
}

#[derive(Debug)]
struct StubRow;

impl Row for StubRow {
    type Database = StubDb;

    fn columns(&self) -> &[StubColumn] {
        unimplemented!()
    }

    fn try_get_raw<I>(&self, _index: I) -> Result<StubValueRef, Error>
    where
        I: ColumnIndex<Self>,
    {
        unimplemented!()
    }
}

#[derive(Debug, Default)]
struct StubArguments;

impl<'q> Arguments<'q> for StubArguments {
    type Database = StubDb;

    fn reserve(&mut self, _additional: usize, _size: usize) {
        unimplemented!()
    }

    fn add<T>(&mut self, _value: T) -> Result<(), BoxDynError>
    where
        T: 'q + Encode<'q, StubDb> + Type<StubDb>,
    {
        unimplemented!()
    }

    fn len(&self) -> usize {
        unimplemented!()
    }
}

#[derive(Debug)]
struct StubStatement;

impl<'q> Statement<'q> for StubStatement {
    type Database = StubDb;

    fn to_owned(&self) -> StubStatement {
        unimplemented!()
    }

    fn sql(&self) -> &str {
        unimplemented!()
    }

    fn parameters(&self) -> Option<sqlx_core::Either<&[StubTypeInfo], usize>> {
        unimplemented!()
    }

    fn columns(&self) -> &[StubColumn] {
        unimplemented!()
    }

    fn query(&self) -> Query<'_, StubDb, StubArguments> {
        unimplemented!()
    }

    fn query_with<'s, A>(&'s self, _arguments: A) -> Query<'s, StubDb, A>
    where
        A: IntoArguments<'s, StubDb>,
    {
        unimplemented!()
    }

    fn query_as<O>(&self) -> QueryAs<'_, StubDb, O, StubArguments>
    where
        O: for<'r> FromRow<'r, StubRow>,
    {
        unimplemented!()
    }

    fn query_as_with<'s, O, A>(&'s self, _arguments: A) -> QueryAs<'s, StubDb, O, A>
    where
        O: for<'r> FromRow<'r, StubRow>,
        A: IntoArguments<'s, StubDb>,
    {
        unimplemented!()
    }

    fn query_scalar<O>(&self) -> QueryScalar<'_, StubDb, O, StubArguments>
    where
        (O,): for<'r> FromRow<'r, StubRow>,
    {
        unimplemented!()
    }

    fn query_scalar_with<'s, O, A>(&'s self, _arguments: A) -> QueryScalar<'s, StubDb, O, A>
    where
        (O,): for<'r> FromRow<'r, StubRow>,
        A: IntoArguments<'s, StubDb>,
    {
        unimplemented!()
    }
}

struct StubTransactionManager;

impl TransactionManager for StubTransactionManager {
    type Database = StubDb;

    fn begin<'conn>(
        _conn: &'conn mut StubConnection,
        _statement: Option<Cow<'static, str>>,
    ) -> BoxFuture<'conn, Result<(), Error>> {
        unimplemented!()
    }

    fn commit(_conn: &mut StubConnection) -> BoxFuture<'_, Result<(), Error>> {
        unimplemented!()
    }

    fn rollback(_conn: &mut StubConnection) -> BoxFuture<'_, Result<(), Error>> {
        unimplemented!()
    }

    fn start_rollback(_conn: &mut StubConnection) {
        unimplemented!()
    }

    fn get_transaction_depth(_conn: &StubConnection) -> usize {
        0
    }
}

impl FromStr for StubConnectOptions {
    type Err = Error;

    fn from_str(_s: &str) -> Result<Self, Self::Err> {
        Ok(Self)
    }
}

impl ConnectOptions for StubConnectOptions {
    type Connection = StubConnection;

    fn from_url(_url: &Url) -> Result<Self, Error> {
        Ok(Self)
    }

    fn connect(&self) -> BoxFuture<'_, Result<Self::Connection, Error>> {
        Box::pin(futures::future::ok(StubConnection))
    }

    fn log_statements(self, _level: LevelFilter) -> Self {
        self
    }

    fn log_slow_statements(self, _level: LevelFilter, _duration: Duration) -> Self {
        self
    }
}

impl Connection for StubConnection {
    type Database = StubDb;
    type Options = StubConnectOptions;

    fn close(self) -> BoxFuture<'static, Result<(), Error>> {
        Box::pin(futures::future::ok(()))
    }

    fn close_hard(self) -> BoxFuture<'static, Result<(), Error>> {
        Box::pin(futures::future::ok(()))
    }

    fn ping(&mut self) -> BoxFuture<'_, Result<(), Error>> {
        Box::pin(futures::future::ok(()))
    }

    fn begin(&mut self) -> BoxFuture<'_, Result<Transaction<'_, StubDb>, Error>> {
        unimplemented!()
    }

    fn shrink_buffers(&mut self) {}

    fn flush(&mut self) -> BoxFuture<'_, Result<(), Error>> {
        Box::pin(futures::future::ok(()))
    }

    fn should_flush(&self) -> bool {
        false
    }
}

impl Database for StubDb {
    type Connection = StubConnection;
    type TransactionManager = StubTransactionManager;
    type Row = StubRow;
    type QueryResult = StubQueryResult;
    type Column = StubColumn;
    type TypeInfo = StubTypeInfo;
    type Value = StubValue;
    type ValueRef<'r> = StubValueRef;
    type Arguments<'q> = StubArguments;
    type ArgumentBuffer<'q> = ();
    type Statement<'q> = StubStatement;

    const NAME: &'static str = "stub";
    const URL_SCHEMES: &'static [&'static str] = &["stub"];
}

/// Regression test for the `sqlx-core` `PoolInner::num_idle` underflow race
/// (backported from transact-rs/sqlx#4289).
///
/// Hammers `Pool::try_acquire` and `PoolConnection::return_to_pool` (which calls
/// `PoolInner::release` synchronously when `ping()` resolves immediately) across
/// oversubscribed OS threads so the idle count repeatedly hits 0 while another
/// thread publishes a returned connection. On unpatched `sqlx-core 0.8.6`,
/// `pop_idle` can decrement `num_idle` before `release` increments it, wrapping
/// `usize` to `usize::MAX` and wedging the pool maintenance task in a CPU spin.
#[test]
fn pool_release_try_acquire_stress_never_underflows_num_idle() {
    const MAX_CONNS: u32 = 3;
    const WORKERS: usize = 12;
    const ITERS: usize = 200_000;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("build tokio runtime");

    let pool: Pool<StubDb> = PoolOptions::new()
        .max_connections(MAX_CONNS)
        .min_connections(0)
        .max_lifetime(None)
        .idle_timeout(None)
        .test_before_acquire(false)
        .connect_lazy_with(StubConnectOptions);

    // Pre-fill the pool with `MAX_CONNS` idle connections through the real
    // `acquire` + `return_to_pool` paths.
    rt.block_on(async {
        let mut conns = Vec::with_capacity(MAX_CONNS as usize);
        for _ in 0..MAX_CONNS {
            conns.push(pool.acquire().await.expect("acquire stub connection"));
        }
        for mut conn in conns {
            conn.return_to_pool().await;
        }
    });
    assert_eq!(pool.num_idle(), MAX_CONNS as usize);

    let max_seen = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(WORKERS);
    for _ in 0..WORKERS {
        let pool = pool.clone();
        let max_seen = Arc::clone(&max_seen);
        handles.push(thread::spawn(move || {
            for _ in 0..ITERS {
                if let Some(mut conn) = pool.try_acquire() {
                    conn.return_to_pool()
                        .now_or_never()
                        .expect("stub return_to_pool completes synchronously");
                }
                max_seen.fetch_max(pool.num_idle(), Ordering::Relaxed);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker thread panicked");
    }

    let observed = max_seen.load(Ordering::Relaxed);
    assert!(
        observed <= MAX_CONNS as usize,
        "num_idle exceeded max_connections (saw {observed}, max {MAX_CONNS}); \
         this indicates a `num_idle` underflow"
    );
    assert_eq!(
        pool.num_idle(),
        MAX_CONNS as usize,
        "all returned connections should be idle after workers finish"
    );
    assert_eq!(pool.size(), MAX_CONNS);

    rt.block_on(pool.close());
}
