//! Listing a customer's connections and users.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use connect_core::domain::{Error, models};
use uuid::Uuid;

use super::{
    models::{
        Connection, ConnectionPosition, ConnectionStatus, ConnectionsFilter, ConnectionsPage,
        ConnectionsSummary, UserPosition, UsersPage,
    },
    ports::Repository,
};

/// Lists a customer's connections and users.
pub struct ConnectionsService {
    repository: std::sync::Arc<dyn Repository>,
}

impl ConnectionsService {
    /// The service over its repository.
    pub fn new(repository: std::sync::Arc<dyn Repository>) -> Self {
        Self { repository }
    }

    /// The user's connections.
    #[tracing::instrument(name = "connect.connections.list", skip_all, fields(customer_id = %customer_id, external_user_hash = %models::hash_user(user_id), outcome), err)]
    pub async fn list(&self, customer_id: Uuid, user_id: &str) -> Result<Vec<Connection>, Error> {
        let result = self.repository.list(customer_id, user_id).await;
        tracing::Span::current().record("outcome", if result.is_ok() { "ok" } else { "error" });
        result
    }

    /// A page of the customer's connections. `InvalidRequest` for a bad
    /// limit, cursor, app id or status.
    #[tracing::instrument(name = "connect.connections.list_customer", skip_all, fields(customer_id = %customer_id, count, outcome), err)]
    pub async fn list_customer_connections(
        &self,
        customer_id: Uuid,
        filter: ConnectionsFilter,
    ) -> Result<ConnectionsPage, Error> {
        let limit = usize::from(filter.limit.unwrap_or(100));
        if !(1..=500).contains(&limit) {
            return Err(Error::InvalidRequest("invalid_limit"));
        }
        if filter
            .app_id
            .as_ref()
            .is_some_and(|app_id| connect_registry::AppId::parse(app_id).is_err())
        {
            return Err(Error::InvalidRequest("invalid_app_id"));
        }
        let status = filter
            .status
            .as_deref()
            .map(str::parse::<ConnectionStatus>)
            .transpose()
            .map_err(|_| Error::InvalidRequest("invalid_status"))?;
        let position = filter
            .cursor
            .as_deref()
            .map(|cursor| {
                let bytes = URL_SAFE_NO_PAD
                    .decode(cursor)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let value = std::str::from_utf8(&bytes)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let (time, id) = value
                    .split_once('|')
                    .ok_or(Error::InvalidRequest("invalid_cursor"))?;
                Ok::<_, Error>(ConnectionPosition {
                    created_at: DateTime::parse_from_rfc3339(time)
                        .map_err(|_| Error::InvalidRequest("invalid_cursor"))?
                        .with_timezone(&Utc),
                    id: Uuid::parse_str(id).map_err(|_| Error::InvalidRequest("invalid_cursor"))?,
                })
            })
            .transpose()?;
        let mut items = self
            .repository
            .list_customer_connections(
                customer_id,
                i64::try_from(limit + 1).map_err(|_| Error::InvalidRequest("invalid_limit"))?,
                position,
                filter.app_id.as_deref(),
                status,
            )
            .await?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = if has_more {
            items.last().map(|item| {
                URL_SAFE_NO_PAD.encode(format!("{}|{}", item.created_at.to_rfc3339(), item.id))
            })
        } else {
            None
        };
        tracing::Span::current().record("count", items.len());
        tracing::Span::current().record("outcome", "ok");
        Ok(ConnectionsPage { items, next_cursor })
    }

    /// A page of the customer's users, with their connections.
    /// `InvalidRequest` for a bad limit, cursor, app id or status.
    #[tracing::instrument(name = "connect.users.list", skip_all, fields(customer_id = %customer_id, count, outcome), err)]
    pub async fn list_users(
        &self,
        customer_id: Uuid,
        filter: ConnectionsFilter,
    ) -> Result<UsersPage, Error> {
        let limit = usize::from(filter.limit.unwrap_or(100));
        if !(1..=500).contains(&limit) {
            return Err(Error::InvalidRequest("invalid_limit"));
        }
        if filter
            .app_id
            .as_ref()
            .is_some_and(|app_id| connect_registry::AppId::parse(app_id).is_err())
        {
            return Err(Error::InvalidRequest("invalid_app_id"));
        }
        let status = filter
            .status
            .as_deref()
            .map(str::parse::<ConnectionStatus>)
            .transpose()
            .map_err(|_| Error::InvalidRequest("invalid_status"))?;
        let position = filter
            .cursor
            .as_deref()
            .map(|cursor| {
                let bytes = URL_SAFE_NO_PAD
                    .decode(cursor)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let value = std::str::from_utf8(&bytes)
                    .map_err(|_| Error::InvalidRequest("invalid_cursor"))?;
                let (time, external_user_id) = value
                    .split_once('|')
                    .ok_or(Error::InvalidRequest("invalid_cursor"))?;
                if external_user_id.is_empty() {
                    return Err(Error::InvalidRequest("invalid_cursor"));
                }
                Ok(UserPosition {
                    first_connected_at: DateTime::parse_from_rfc3339(time)
                        .map_err(|_| Error::InvalidRequest("invalid_cursor"))?
                        .with_timezone(&Utc),
                    external_user_id: external_user_id.to_owned(),
                })
            })
            .transpose()?;
        let mut items = self
            .repository
            .list_users(
                customer_id,
                i64::try_from(limit + 1).map_err(|_| Error::InvalidRequest("invalid_limit"))?,
                position,
                filter.app_id.as_deref(),
                status,
            )
            .await?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = if has_more {
            items.last().map(|item| {
                URL_SAFE_NO_PAD.encode(format!(
                    "{}|{}",
                    item.first_connected_at.to_rfc3339(),
                    item.external_user_id
                ))
            })
        } else {
            None
        };
        tracing::Span::current().record("count", items.len());
        tracing::Span::current().record("outcome", "ok");
        Ok(UsersPage { items, next_cursor })
    }

    /// Counts of the customer's users and connections.
    #[tracing::instrument(name = "connect.connections.summary", skip_all, fields(customer_id = %customer_id, users, connections, outcome), err)]
    pub async fn connections_summary(
        &self,
        customer_id: Uuid,
    ) -> Result<ConnectionsSummary, Error> {
        let summary = self.repository.connections_summary(customer_id).await?;
        tracing::Span::current().record("users", summary.users);
        tracing::Span::current().record("connections", summary.connections);
        tracing::Span::current().record("outcome", "ok");
        Ok(summary)
    }
}
