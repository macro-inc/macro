//! What the `/admin` page reads: counts across all customers, the running
//! month's counts per customer, and one page of connections.

use std::sync::Arc;

use chrono::{DateTime, Utc};

use super::{
    models::{AppCounts, CustomerCounts, CustomerMonth, Totals, UserRow},
    ports::AdminStore,
};
use connect_core::domain::Error;

/// Connections shown on one page.
pub const USERS_PER_PAGE: usize = 200;

/// Which connections to show: every filter is optional, and `page` counts
/// from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsersQuery {
    /// One app's connections (its connection row id, `<app>` or `<app>:api`).
    pub app: Option<String>,
    /// One status's connections.
    pub status: Option<String>,
    /// Connections whose external user id holds this, ignoring case.
    pub user: Option<String>,
    /// Which page of [`USERS_PER_PAGE`].
    pub page: u32,
}

/// Everything the `/admin` page shows.
pub struct DashboardData {
    /// Customers, users, connections, and those needing re-auth.
    pub totals: Totals,
    /// Connections per app.
    pub app_counts: Vec<AppCounts>,
    /// Users and connections per customer.
    pub customers: Vec<CustomerCounts>,
    /// The running UTC month's counts per customer.
    pub month: Vec<CustomerMonth>,
    /// The page of connections the query asked for.
    pub users: Vec<UserRow>,
    /// Whether another page follows.
    pub more: bool,
    /// When it was read: `month` counts this UTC month.
    pub as_of: DateTime<Utc>,
}

/// The `/admin` page's reads.
pub struct Dashboard {
    store: Arc<dyn AdminStore>,
}

impl Dashboard {
    /// The dashboard over `store`.
    pub fn new(store: Arc<dyn AdminStore>) -> Self {
        Self { store }
    }

    /// Reads the counts and one page of connections. One row more than a
    /// page is asked for: if it comes back, there is a next page.
    #[tracing::instrument(
        name = "admin.dashboard.load",
        skip_all,
        fields(page = query.page, rows = tracing::field::Empty)
    )]
    pub async fn load(
        &self,
        query: &UsersQuery,
        now: DateTime<Utc>,
    ) -> Result<DashboardData, Error> {
        let totals = self.store.totals().await?;
        let app_counts = self.store.app_counts().await?;
        let customers = self.store.customer_counts().await?;
        let month = self.store.customer_month().await?;
        let offset = i64::from(query.page) * USERS_PER_PAGE as i64;
        let mut users = self
            .store
            .users(
                query.app.as_deref(),
                query.status.as_deref(),
                query.user.as_deref(),
                USERS_PER_PAGE as i64 + 1,
                offset,
            )
            .await?;
        let more = users.len() > USERS_PER_PAGE;
        users.truncate(USERS_PER_PAGE);
        tracing::Span::current().record("rows", users.len());
        Ok(DashboardData {
            totals,
            app_counts,
            customers,
            month,
            users,
            more,
            as_of: now,
        })
    }
}

#[cfg(test)]
mod test;
