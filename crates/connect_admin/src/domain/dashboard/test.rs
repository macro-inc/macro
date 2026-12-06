use std::sync::Mutex;

use async_trait::async_trait;
use chrono::TimeZone as _;

use super::*;
use crate::domain::models::NewSession;

/// `AdminStore` with `rows` connections, recording each page asked for.
struct FakeRows {
    rows: usize,
    /// Each call's filters, limit and offset.
    asked: Mutex<Vec<(UsersQuery, i64, i64)>>,
}

impl FakeRows {
    fn new(rows: usize) -> Self {
        Self {
            rows,
            asked: Mutex::new(Vec::new()),
        }
    }
}

fn row(number: usize) -> UserRow {
    UserRow {
        customer: "Customer".to_owned(),
        external_user_id: format!("user-{number}"),
        app_id: "notion".to_owned(),
        status: "active".to_owned(),
        reauth_reason: None,
        connected_at: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
        token_expires_at: None,
    }
}

#[async_trait]
impl AdminStore for FakeRows {
    async fn hit_throttle(&self, _bucket: &str, _window_secs: f64) -> Result<i64, Error> {
        unimplemented!("not the dashboard's")
    }

    async fn replace_code(
        &self,
        _email: &str,
        _salt: &[u8],
        _code_hash: &[u8],
        _lifetime_secs: f64,
    ) -> Result<(), Error> {
        unimplemented!("not the dashboard's")
    }

    async fn consume_code(
        &self,
        _email: &str,
        _max_attempts: i32,
        _matches: &(dyn for<'a, 'b> Fn(&'a [u8], &'b [u8]) -> bool + Send + Sync),
        _session: NewSession<'_>,
    ) -> Result<bool, Error> {
        unimplemented!("not the dashboard's")
    }

    async fn session_email(&self, _token_hash: &[u8]) -> Result<Option<String>, Error> {
        unimplemented!("not the dashboard's")
    }

    async fn delete_session(&self, _token_hash: &[u8]) -> Result<(), Error> {
        unimplemented!("not the dashboard's")
    }

    async fn totals(&self) -> Result<Totals, Error> {
        Ok(Totals {
            customers: 1,
            users: 2,
            connections: 3,
            needs_reauth: 4,
        })
    }

    async fn app_counts(&self) -> Result<Vec<AppCounts>, Error> {
        Ok(Vec::new())
    }

    async fn customer_counts(&self) -> Result<Vec<CustomerCounts>, Error> {
        Ok(Vec::new())
    }

    async fn customer_month(&self) -> Result<Vec<CustomerMonth>, Error> {
        Ok(Vec::new())
    }

    async fn users(
        &self,
        app_id: Option<&str>,
        status: Option<&str>,
        user: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<UserRow>, Error> {
        let filters = UsersQuery {
            app: app_id.map(str::to_owned),
            status: status.map(str::to_owned),
            user: user.map(str::to_owned),
            page: 0,
        };
        self.asked.lock().unwrap().push((filters, limit, offset));
        let offset = usize::try_from(offset).unwrap();
        let limit = usize::try_from(limit).unwrap();
        Ok((offset..self.rows.min(offset + limit)).map(row).collect())
    }
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap()
}

#[tokio::test]
async fn one_more_row_than_a_page_means_a_next_page() {
    let store = Arc::new(FakeRows::new(USERS_PER_PAGE + 1));
    let dashboard = Dashboard::new(store.clone());
    let first = dashboard.load(&UsersQuery::default(), now()).await.unwrap();
    assert_eq!(first.users.len(), USERS_PER_PAGE);
    assert!(first.more);
    assert_eq!(first.totals.needs_reauth, 4);
    assert_eq!(first.as_of, now());

    let second = dashboard
        .load(
            &UsersQuery {
                page: 1,
                ..UsersQuery::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(second.users.len(), 1);
    assert!(!second.more);
    let page = i64::try_from(USERS_PER_PAGE).unwrap();
    assert_eq!(
        store.asked.lock().unwrap()[1],
        (UsersQuery::default(), page + 1, page)
    );
}

#[tokio::test]
async fn exactly_a_page_has_no_next_page_and_filters_reach_the_store() {
    let store = Arc::new(FakeRows::new(USERS_PER_PAGE));
    let dashboard = Dashboard::new(store.clone());
    let query = UsersQuery {
        app: Some("notion".to_owned()),
        status: Some("active".to_owned()),
        user: Some("user".to_owned()),
        page: 0,
    };
    let data = dashboard.load(&query, now()).await.unwrap();
    assert_eq!(data.users.len(), USERS_PER_PAGE);
    assert!(!data.more);
    assert_eq!(store.asked.lock().unwrap()[0].0, query);
}
