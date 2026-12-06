//! Postgres for customer accounts, keys, and usage. Only `authenticate_key`
//! reads a key's hash; nothing here returns one.

use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;
use uuid::Uuid;

use super::{PostgresRepository, new_key, storage};
use connect_accounts::domain::{
    AccountRepository, ApiKey, AuthenticatedKey, Customer, CustomerChanges, NewCustomer, Period,
    UsageKind, UsageRow,
};
use connect_core::domain::{CustomerApiKey, Error};

struct AuthRow {
    customer_id: Uuid,
    key_hash: Vec<u8>,
    suspended: bool,
    email_unverified: bool,
    unused_for_a_minute: bool,
}

struct CustomerRow {
    id: Uuid,
    name: String,
    status: String,
    allowed_redirect_origins: Vec<String>,
    billing_email: Option<String>,
    created_at: DateTime<Utc>,
    active_keys: i64,
    active_users: i64,
    requests: i64,
    self_serve: bool,
    email_verified_at: Option<DateTime<Utc>>,
}

struct UsageDailyRow {
    api_key_id: Uuid,
    prefix: String,
    name: Option<String>,
    day: NaiveDate,
    kind: String,
    count: i64,
}

fn count<T: TryFrom<i64>>(value: i64) -> Result<T, Error>
where
    T::Error: std::error::Error + Send + Sync + 'static,
{
    T::try_from(value).map_err(|error| Error::Storage(rootcause::Report::new(error).into_dynamic()))
}

fn status(suspended: bool) -> &'static str {
    if suspended { "suspended" } else { "active" }
}

#[async_trait::async_trait]
impl AccountRepository for PostgresRepository {
    async fn authenticate_key(&self, key: &str) -> Result<AuthenticatedKey, Error> {
        let (id, secret) = key
            .strip_prefix("ck_")
            .and_then(|value| value.split_once('_'))
            .ok_or(Error::InvalidKey)?;
        let id = Uuid::parse_str(id).map_err(|_| Error::InvalidKey)?;
        let row = sqlx::query_as!(
            AuthRow,
            "SELECT k.customer_id, k.key_hash, c.status = 'suspended' AS \"suspended!\", \
                 (c.self_serve AND c.email_verified_at IS NULL) AS \"email_unverified!\", \
                 (k.last_used_at IS NULL OR k.last_used_at < now() - interval '1 minute') \
                     AS \"unused_for_a_minute!\" \
             FROM customer_api_keys k JOIN customers c ON c.id = k.customer_id \
             WHERE k.id = $1 AND k.revoked_at IS NULL",
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        .ok_or(Error::InvalidKey)?;
        let actual = Sha256::digest(secret.as_bytes());
        if row.key_hash.len() != 32 || !bool::from(actual[..].ct_eq(&row.key_hash)) {
            return Err(Error::InvalidKey);
        }
        // To the minute is enough to tell a key in use from a forgotten one,
        // and keeps a busy key from writing its row on every request.
        if row.unused_for_a_minute
            && let Err(error) = sqlx::query!(
                "UPDATE customer_api_keys SET last_used_at = now() WHERE id = $1",
                id
            )
            .execute(&self.pool)
            .await
        {
            tracing::warn!(%error, "customer key last use was not recorded");
        }
        Ok(AuthenticatedKey {
            customer_id: row.customer_id,
            key_id: id,
            suspended: row.suspended,
            email_unverified: row.email_unverified,
        })
    }

    async fn record_usage(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        kind: UsageKind,
        user_id: Option<&str>,
    ) -> Result<(), Error> {
        sqlx::query!(
            "WITH seen AS ( \
                 INSERT INTO usage_users (customer_id, period, external_user_id) \
                 SELECT $1, date_trunc('month', now() AT TIME ZONE 'utc')::date, $4 \
                 WHERE $4::text IS NOT NULL \
                 ON CONFLICT DO NOTHING \
             ) \
             INSERT INTO usage_daily (customer_id, api_key_id, day, kind, count) \
             VALUES ($1, $2, (now() AT TIME ZONE 'utc')::date, $3, 1) \
             ON CONFLICT (customer_id, api_key_id, day, kind) \
             DO UPDATE SET count = usage_daily.count + 1",
            customer_id,
            key_id,
            kind.as_str(),
            user_id,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn record_active_user(&self, customer_id: Uuid, user_id: &str) -> Result<(), Error> {
        sqlx::query_file!("queries/record_active_user.sql", customer_id, user_id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }

    async fn customers(&self, id: Option<Uuid>, period: Period) -> Result<Vec<Customer>, Error> {
        let rows = sqlx::query_as!(
            CustomerRow,
            "SELECT c.id, c.name, c.status, c.allowed_redirect_origins, c.billing_email AS \"billing_email?\", \
                 c.created_at, c.self_serve, c.email_verified_at AS \"email_verified_at?\", \
                 (SELECT count(*) FROM customer_api_keys k \
                  WHERE k.customer_id = c.id AND k.revoked_at IS NULL) AS \"active_keys!\", \
                 (SELECT count(*) FROM usage_users u \
                  WHERE u.customer_id = c.id AND u.period = $2) AS \"active_users!\", \
                 (SELECT coalesce(sum(d.count), 0)::bigint FROM usage_daily d \
                  WHERE d.customer_id = c.id AND d.day >= $2 AND d.day < $3) AS \"requests!\" \
             FROM customers c WHERE $1::uuid IS NULL OR c.id = $1 \
             ORDER BY c.created_at, c.id",
            id,
            period.start(),
            period.end(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        rows.into_iter()
            .map(|row| {
                Ok(Customer {
                    id: row.id,
                    name: row.name,
                    suspended: row.status == "suspended",
                    redirect_origins: row.allowed_redirect_origins,
                    billing_email: row.billing_email,
                    created_at: row.created_at,
                    active_keys: count(row.active_keys)?,
                    active_users: count(row.active_users)?,
                    requests: count(row.requests)?,
                    self_serve: row.self_serve,
                    email_verified_at: row.email_verified_at,
                })
            })
            .collect()
    }

    async fn signups_since(&self, since: DateTime<Utc>) -> Result<u64, Error> {
        let signups = sqlx::query_scalar!(
            "SELECT count(*) AS \"count!\" FROM customers WHERE self_serve AND created_at >= $1",
            since,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(storage)?;
        count(signups)
    }

    async fn signups_by_email_since(
        &self,
        email: &str,
        since: DateTime<Utc>,
    ) -> Result<u64, Error> {
        let signups = sqlx::query_scalar!(
            "SELECT count(*) AS \"count!\" FROM customers \
             WHERE self_serve AND lower(billing_email) = lower($1) AND created_at >= $2",
            email,
            since,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(storage)?;
        count(signups)
    }

    async fn create_account(
        &self,
        customer: &NewCustomer,
    ) -> Result<(Uuid, CustomerApiKey), Error> {
        let customer_id = Uuid::now_v7();
        let (key_id, key, hash) = new_key()?;
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        sqlx::query!(
            "INSERT INTO customers (id, name, allowed_redirect_origins, billing_email, \
                 self_serve, email_verified_at) \
             VALUES ($1, $2, $3, $4, $5, CASE WHEN $5 THEN NULL ELSE now() END)",
            customer_id,
            &customer.name,
            &customer.redirect_origins,
            customer.billing_email.as_deref(),
            customer.self_serve,
        )
        .execute(&mut *transaction)
        .await
        .map_err(storage)?;
        sqlx::query!(
            "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix) \
             VALUES ($1, $2, $3, $4)",
            key_id,
            customer_id,
            &hash[..],
            &key.as_str()[..8],
        )
        .execute(&mut *transaction)
        .await
        .map_err(storage)?;
        transaction.commit().await.map_err(storage)?;
        Ok((customer_id, key))
    }

    async fn update_customer(&self, id: Uuid, changes: &CustomerChanges) -> Result<bool, Error> {
        let result = sqlx::query!(
            "UPDATE customers SET \
                 name = coalesce($2, name), \
                 allowed_redirect_origins = coalesce($3, allowed_redirect_origins), \
                 billing_email = CASE WHEN $4 THEN $5 ELSE billing_email END, \
                 email_verified_at = CASE \
                     WHEN $4 AND coalesce($7, self_serve) \
                         AND lower(billing_email) IS DISTINCT FROM lower($5) THEN NULL \
                     ELSE email_verified_at END, \
                 status = coalesce($6, status), \
                 self_serve = coalesce($7, self_serve) \
             WHERE id = $1",
            id,
            changes.name.as_deref(),
            changes.redirect_origins.as_deref(),
            changes.billing_email.is_some(),
            changes.billing_email.as_ref().and_then(Option::as_ref),
            changes.suspended.map(status),
            changes.self_serve,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(result.rows_affected() > 0)
    }

    async fn keys(&self, customer_id: Uuid) -> Result<Vec<ApiKey>, Error> {
        sqlx::query_as!(
            ApiKey,
            "SELECT id, name AS \"name?\", prefix, created_at, last_used_at AS \"last_used_at?\", \
             revoked_at AS \"revoked_at?\" FROM customer_api_keys WHERE customer_id = $1 \
             ORDER BY created_at DESC, id DESC",
            customer_id,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)
    }

    async fn create_key(
        &self,
        customer_id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error> {
        let (key_id, key, hash) = new_key()?;
        let row = sqlx::query_as!(
            ApiKey,
            "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix, name) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id, name AS \"name?\", prefix, created_at, \
             last_used_at AS \"last_used_at?\", revoked_at AS \"revoked_at?\"",
            key_id,
            customer_id,
            &hash[..],
            &key.as_str()[..8],
            name,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(storage)?;
        Ok((row, key))
    }

    async fn revoke_key(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        keep_last: bool,
    ) -> Result<ApiKey, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        // Locks every key of the customer, so two revocations take turns and
        // the second one sees what the first left.
        let keys = sqlx::query!(
            "SELECT id, revoked_at IS NULL AS \"active!\" FROM customer_api_keys \
             WHERE customer_id = $1 FOR UPDATE",
            customer_id,
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(storage)?;
        let Some(revoked) = keys.iter().find(|key| key.id == key_id) else {
            return Err(Error::NotFound);
        };
        let others_active = keys.iter().any(|key| key.active && key.id != key_id);
        if revoked.active && keep_last && !others_active {
            return Err(Error::Conflict("last_key"));
        }
        let row = sqlx::query_as!(
            ApiKey,
            "UPDATE customer_api_keys SET revoked_at = coalesce(revoked_at, now()) \
             WHERE id = $1 RETURNING id, name AS \"name?\", prefix, created_at, \
             last_used_at AS \"last_used_at?\", revoked_at AS \"revoked_at?\"",
            key_id,
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage)?;
        transaction.commit().await.map_err(storage)?;
        Ok(row)
    }

    async fn usage(&self, customer_id: Uuid, period: Period) -> Result<Vec<UsageRow>, Error> {
        let rows = sqlx::query_as!(
            UsageDailyRow,
            "SELECT d.api_key_id, k.prefix, k.name AS \"name?\", d.day, d.kind, d.count \
             FROM usage_daily d JOIN customer_api_keys k ON k.id = d.api_key_id \
             WHERE d.customer_id = $1 AND d.day >= $2 AND d.day < $3 \
             ORDER BY d.day, k.created_at, k.id, d.kind",
            customer_id,
            period.start(),
            period.end(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        rows.into_iter()
            .map(|row| {
                Ok(UsageRow {
                    key_id: row.api_key_id,
                    prefix: row.prefix,
                    name: row.name,
                    day: row.day,
                    kind: row.kind,
                    count: count(row.count)?,
                })
            })
            .collect()
    }

    async fn create_email_verification(
        &self,
        customer_id: Uuid,
        email: &str,
        token_hash: &[u8; 32],
        expires_at: DateTime<Utc>,
    ) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO email_verifications (token_hash, customer_id, email, expires_at) \
             VALUES ($1, $2, $3, $4)",
            &token_hash[..],
            customer_id,
            email,
            expires_at,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn email_verifications_since(
        &self,
        customer_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<u64, Error> {
        let sent = sqlx::query_scalar!(
            "SELECT count(*) AS \"count!\" FROM email_verifications \
             WHERE customer_id = $1 AND created_at >= $2",
            customer_id,
            since,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(storage)?;
        count(sent)
    }

    async fn verify_email(&self, token_hash: &[u8; 32]) -> Result<Option<Uuid>, Error> {
        sqlx::query_scalar!(
            "WITH used AS ( \
                 UPDATE email_verifications SET used_at = now() \
                 WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() \
                 RETURNING customer_id, email \
             ) \
             UPDATE customers c SET email_verified_at = coalesce(c.email_verified_at, now()) \
             FROM used WHERE c.id = used.customer_id \
                 AND lower(c.billing_email) = lower(used.email) \
             RETURNING c.id",
            &token_hash[..],
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)
    }
}

/// Counts a user as active in the running UTC month, once. `$1` is the
/// customer and `$2` the user. Runtime use in `oauth_store` until it moves to
/// query macros; everything else reads the file with `query_file!`.
pub(super) const ACTIVE_USER_SQL: &str = include_str!("../queries/record_active_user.sql");

#[async_trait::async_trait]
impl connect_connections::domain::Customers for PostgresRepository {
    async fn record_active_user(&self, customer_id: Uuid, user_id: &str) -> Result<(), Error> {
        sqlx::query_file!("queries/record_active_user.sql", customer_id, user_id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }
}
