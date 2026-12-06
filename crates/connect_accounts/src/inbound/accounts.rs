//! Connect's customers outside Macro: a customer's own account, keys and
//! usage (`/v1/account*`), the operator API that provisions customers
//! (`/v1/operator/*`), and the metering both read from.

use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use connect_client::wire::{
    Account, ApiKey, CreateCustomerRequest, CreateKeyRequest, CreatedApiKey, CreatedCustomer,
    CurrentPeriod, CustomerStatus, DayUsage, ErrorResponse, KeyUsage, OperatorCustomer,
    OperatorCustomerDetail, UpdateAccountRequest, UpdateCustomerRequest, Usage, UsageTotals,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    domain as accounts,
    domain::{Customer, CustomerChanges, NewCustomer, Period, UsageRow},
    inbound::email_verification,
};
use connect_core::{domain::Error, inbound::api_error};

use super::{AccountsState, ApiKeyId};

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ErrorResponse>)>;

#[derive(Deserialize)]
pub struct PeriodQuery {
    period: Option<String>,
}

impl PeriodQuery {
    fn period(&self, now: DateTime<Utc>) -> Result<Period, Error> {
        Period::parse(self.period.as_deref(), now)
    }
}

/// An id from the path. One that isn't a UUID names nothing.
fn path_id(text: &str) -> Result<Uuid, Error> {
    Uuid::parse_str(text).map_err(|_| Error::NotFound)
}

fn account(customer: &Customer) -> Account {
    Account {
        id: customer.id.to_string(),
        name: customer.name.clone(),
        status: if customer.suspended {
            CustomerStatus::Suspended
        } else {
            CustomerStatus::Active
        },
        redirect_origins: customer.redirect_origins.clone(),
        billing_email: customer.billing_email.clone(),
        created_at: customer.created_at,
        self_serve: customer.self_serve,
        email_verified: !customer.email_unverified(),
    }
}

pub fn api_key(key: accounts::ApiKey, current: Option<Uuid>) -> ApiKey {
    ApiKey {
        current: current == Some(key.id),
        id: key.id.to_string(),
        name: key.name,
        prefix: key.prefix,
        created_at: key.created_at,
        last_used_at: key.last_used_at,
        revoked_at: key.revoked_at,
    }
}

fn operator_customer(customer: &Customer, period: Period) -> OperatorCustomer {
    OperatorCustomer {
        account: account(customer),
        active_keys: customer.active_keys,
        current_period: CurrentPeriod {
            period: period.label(),
            active_users: customer.active_users,
            requests: customer.requests,
        },
    }
}

fn usage(period: Period, active_users: u64, rows: Vec<UsageRow>) -> Usage {
    let mut totals = UsageTotals::new();
    let mut keys: Vec<KeyUsage> = Vec::new();
    let mut days: Vec<DayUsage> = Vec::new();
    for row in rows {
        *totals.entry(row.kind.clone()).or_default() += row.count;
        let key_id = row.key_id.to_string();
        let position = keys.iter().position(|key| key.key_id == key_id);
        let position = position.unwrap_or_else(|| {
            keys.push(KeyUsage {
                key_id,
                prefix: row.prefix,
                name: row.name,
                totals: UsageTotals::new(),
            });
            keys.len() - 1
        });
        *keys[position].totals.entry(row.kind.clone()).or_default() += row.count;
        // Rows arrive by day.
        if days.last().is_none_or(|day| day.day != row.day) {
            days.push(DayUsage {
                day: row.day,
                totals: UsageTotals::new(),
            });
        }
        if let Some(day) = days.last_mut() {
            *day.totals.entry(row.kind).or_default() += row.count;
        }
    }
    Usage {
        period: period.label(),
        period_start: period.starts_at(),
        period_end: period.ends_at(),
        active_users,
        totals,
        keys,
        days,
    }
}

async fn customer(state: &AccountsState, id: Uuid, period: Period) -> Result<Customer, Error> {
    state
        .accounts
        .customers(Some(id), period)
        .await?
        .pop()
        .ok_or(Error::NotFound)
}

async fn customer_detail(state: &AccountsState, id: Uuid) -> Result<OperatorCustomerDetail, Error> {
    let period = Period::containing(Utc::now());
    let customer = customer(state, id, period).await?;
    let keys = state.accounts.keys(id).await?;
    Ok(OperatorCustomerDetail {
        customer: operator_customer(&customer, period),
        keys: keys.into_iter().map(|key| api_key(key, None)).collect(),
    })
}

async fn customer_usage(
    state: &AccountsState,
    id: Uuid,
    query: &PeriodQuery,
) -> Result<Usage, Error> {
    let period = query.period(Utc::now())?;
    let customer = customer(state, id, period).await?;
    let rows = state.accounts.usage(id, period).await?;
    Ok(usage(period, customer.active_users, rows))
}

/// Validates the fields a customer and the operator can both change.
fn shared_changes(
    name: Option<&str>,
    redirect_origins: Option<Vec<String>>,
    billing_email: Option<Option<String>>,
) -> Result<CustomerChanges, Error> {
    if let Some(origins) = &redirect_origins {
        accounts::valid_origins(origins)?;
    }
    Ok(CustomerChanges {
        name: name.map(accounts::valid_name).transpose()?,
        redirect_origins,
        billing_email: billing_email
            .map(|email| {
                email
                    .as_deref()
                    .map(accounts::valid_billing_email)
                    .transpose()
            })
            .transpose()?,
        ..CustomerChanges::default()
    })
}

async fn apply_changes(
    state: &AccountsState,
    id: Uuid,
    changes: &CustomerChanges,
) -> Result<(), Error> {
    if state.accounts.update_customer(id, changes).await? {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

async fn new_key(
    state: &AccountsState,
    customer_id: Uuid,
    request: &CreateKeyRequest,
) -> Result<CreatedApiKey, Error> {
    let name = accounts::valid_key_name(request.name.as_deref())?;
    let (key, secret) = state
        .accounts
        .create_key(customer_id, name.as_deref())
        .await?;
    Ok(CreatedApiKey {
        key: api_key(key, None),
        secret: secret.as_str().to_owned(),
    })
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account", responses((status = 200, body = Account), (status = 401), (status = 403, body = ErrorResponse, description = "customer_suspended")), security(("customer_key" = [])))]
pub async fn get_account(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
) -> ApiResult<Account> {
    customer(&state, customer_id, Period::containing(Utc::now()))
        .await
        .map(|customer| Json(account(&customer)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", patch, path = "/v1/account", request_body = UpdateAccountRequest, responses((status = 200, body = Account), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401)), security(("customer_key" = [])))]
pub async fn update_account(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
    Json(request): Json<UpdateAccountRequest>,
) -> ApiResult<Account> {
    let updated = async {
        let changes = shared_changes(
            request.name.as_deref(),
            request.redirect_origins,
            request.billing_email,
        )?;
        let period = Period::containing(Utc::now());
        let previous_email = match changes.billing_email {
            Some(_) => Some(customer(&state, customer_id, period).await?.billing_email),
            None => None,
        };
        apply_changes(&state, customer_id, &changes).await?;
        let updated = customer(&state, customer_id, period).await?;
        if let Some(previous) = previous_email {
            email_verification::email_changed(&state, &updated, previous.as_deref()).await;
        }
        Ok(updated)
    };
    updated
        .await
        .map(|customer| Json(account(&customer)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account/keys", responses((status = 200, body = [ApiKey], description = "Newest first, revoked ones included"), (status = 401)), security(("customer_key" = [])))]
pub async fn list_keys(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
    Extension(ApiKeyId(current)): Extension<ApiKeyId>,
) -> ApiResult<Vec<ApiKey>> {
    state
        .accounts
        .keys(customer_id)
        .await
        .map(|keys| {
            Json(
                keys.into_iter()
                    .map(|key| api_key(key, Some(current)))
                    .collect(),
            )
        })
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", post, path = "/v1/account/keys", request_body = CreateKeyRequest, responses((status = 201, body = CreatedApiKey, description = "The secret is shown this once"), (status = 400, body = ErrorResponse, description = "invalid_key_name"), (status = 401)), security(("customer_key" = [])))]
pub async fn create_key(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKey>), (StatusCode, Json<ErrorResponse>)> {
    new_key(&state, customer_id, &request)
        .await
        .map(|created| (StatusCode::CREATED, Json(created)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", delete, path = "/v1/account/keys/{key_id}", params(("key_id" = String, Path)), responses((status = 200, body = ApiKey, description = "The revoked key"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found"), (status = 409, body = ErrorResponse, description = "last_key: it is the only active key")), security(("customer_key" = [])))]
pub async fn revoke_key(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
    Extension(ApiKeyId(current)): Extension<ApiKeyId>,
    Path(key_id): Path<String>,
) -> ApiResult<ApiKey> {
    let revoked = async {
        state
            .accounts
            .revoke_key(customer_id, path_id(&key_id)?, true)
            .await
    };
    revoked
        .await
        .map(|key| Json(api_key(key, Some(current))))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account/usage", params(("period" = Option<String>, Query, description = "UTC month, YYYY-MM; the current month by default")), responses((status = 200, body = Usage), (status = 400, body = ErrorResponse, description = "invalid_period"), (status = 401)), security(("customer_key" = [])))]
pub async fn get_usage(
    State(state): State<AccountsState>,
    Extension(customer_id): Extension<Uuid>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Usage> {
    customer_usage(&state, customer_id, &query)
        .await
        .map(Json)
        .map_err(api_error)
}

/// Creates the customer with its first key. The fields are taken as already
/// validated.
pub async fn provision(
    state: &AccountsState,
    customer: &NewCustomer,
) -> Result<(Uuid, connect_core::domain::CustomerApiKey), Error> {
    state.accounts.create_account(customer).await
}

/// The account as its customer sees it.
pub async fn account_of(state: &AccountsState, id: Uuid) -> Result<Account, Error> {
    customer(state, id, Period::containing(Utc::now()))
        .await
        .map(|customer| account(&customer))
}

#[utoipa::path(tag = "accounts", post, path = "/v1/operator/customers", request_body = CreateCustomerRequest, responses((status = 201, body = CreatedCustomer, description = "The secret is shown this once"), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401), (status = 404, description = "No operator keys are configured")), security(("operator_key" = [])))]
pub async fn operator_create_customer(
    State(state): State<AccountsState>,
    Json(request): Json<CreateCustomerRequest>,
) -> Result<(StatusCode, Json<CreatedCustomer>), (StatusCode, Json<ErrorResponse>)> {
    let created = async {
        accounts::valid_origins(&request.redirect_origins)?;
        let customer = NewCustomer {
            name: accounts::valid_name(&request.name)?,
            redirect_origins: request.redirect_origins,
            billing_email: request
                .billing_email
                .as_deref()
                .map(accounts::valid_billing_email)
                .transpose()?,
            self_serve: false,
        };
        let (id, secret) = provision(&state, &customer).await?;
        Ok(CreatedCustomer {
            customer: customer_detail(&state, id).await?,
            secret: secret.as_str().to_owned(),
        })
    };
    created
        .await
        .map(|created| (StatusCode::CREATED, Json(created)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/operator/customers", responses((status = 200, body = [OperatorCustomer], description = "By creation time"), (status = 401), (status = 404, description = "No operator keys are configured")), security(("operator_key" = [])))]
pub async fn operator_list_customers(
    State(state): State<AccountsState>,
) -> ApiResult<Vec<OperatorCustomer>> {
    let period = Period::containing(Utc::now());
    state
        .accounts
        .customers(None, period)
        .await
        .map(|customers| {
            Json(
                customers
                    .iter()
                    .map(|customer| operator_customer(customer, period))
                    .collect(),
            )
        })
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/operator/customers/{id}", params(("id" = String, Path)), responses((status = 200, body = OperatorCustomerDetail), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub async fn operator_get_customer(
    State(state): State<AccountsState>,
    Path(id): Path<String>,
) -> ApiResult<OperatorCustomerDetail> {
    let detail = async { customer_detail(&state, path_id(&id)?).await };
    detail.await.map(Json).map_err(api_error)
}

#[utoipa::path(tag = "accounts", patch, path = "/v1/operator/customers/{id}", params(("id" = String, Path)), request_body = UpdateCustomerRequest, responses((status = 200, body = OperatorCustomerDetail), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub async fn operator_update_customer(
    State(state): State<AccountsState>,
    Path(id): Path<String>,
    Json(request): Json<UpdateCustomerRequest>,
) -> ApiResult<OperatorCustomerDetail> {
    let updated = async {
        let id = path_id(&id)?;
        let changes = CustomerChanges {
            suspended: request
                .status
                .map(|status| status == CustomerStatus::Suspended),
            self_serve: request.self_serve,
            ..shared_changes(
                request.name.as_deref(),
                request.redirect_origins,
                request.billing_email,
            )?
        };
        apply_changes(&state, id, &changes).await?;
        customer_detail(&state, id).await
    };
    updated.await.map(Json).map_err(api_error)
}

#[utoipa::path(tag = "accounts", post, path = "/v1/operator/customers/{id}/keys", params(("id" = String, Path)), request_body = CreateKeyRequest, responses((status = 201, body = CreatedApiKey, description = "The secret is shown this once"), (status = 400, body = ErrorResponse, description = "invalid_key_name"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub async fn operator_create_key(
    State(state): State<AccountsState>,
    Path(id): Path<String>,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKey>), (StatusCode, Json<ErrorResponse>)> {
    let created = async {
        let id = path_id(&id)?;
        customer(&state, id, Period::containing(Utc::now())).await?;
        new_key(&state, id, &request).await
    };
    created
        .await
        .map(|created| (StatusCode::CREATED, Json(created)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", delete, path = "/v1/operator/customers/{id}/keys/{key_id}", params(("id" = String, Path), ("key_id" = String, Path)), responses((status = 200, body = ApiKey, description = "The revoked key; the operator may revoke a customer's last one"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub async fn operator_revoke_key(
    State(state): State<AccountsState>,
    Path((id, key_id)): Path<(String, String)>,
) -> ApiResult<ApiKey> {
    let revoked = async {
        state
            .accounts
            .revoke_key(path_id(&id)?, path_id(&key_id)?, false)
            .await
    };
    revoked
        .await
        .map(|key| Json(api_key(key, None)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/operator/customers/{id}/usage", params(("id" = String, Path), ("period" = Option<String>, Query, description = "UTC month, YYYY-MM; the current month by default")), responses((status = 200, body = Usage), (status = 400, body = ErrorResponse, description = "invalid_period"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub async fn operator_get_usage(
    State(state): State<AccountsState>,
    Path(id): Path<String>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Usage> {
    let usage = async { customer_usage(&state, path_id(&id)?, &query).await };
    usage.await.map(Json).map_err(api_error)
}
