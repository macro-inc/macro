//! Connect for customers outside Macro: a customer's own account, keys and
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
    domain::{AccountsService, Customer, CustomerChanges, NewCustomer, Period, UsageRow},
};
use connect_core::{
    domain::{CustomerApiKey, Error},
    inbound::api_error,
};

use super::{ApiKeyId, axum_router::ApiState};

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ErrorResponse>)>;

#[derive(Deserialize)]
pub(crate) struct PeriodQuery {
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

pub(crate) fn account(customer: &Customer) -> Account {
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

pub(crate) fn api_key(key: accounts::ApiKey, current: Option<Uuid>) -> ApiKey {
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

fn created_key((key, secret): (accounts::ApiKey, CustomerApiKey)) -> CreatedApiKey {
    CreatedApiKey {
        key: api_key(key, None),
        secret: secret.as_str().to_owned(),
    }
}

/// The operator's view of one customer: this month's counts and its keys.
async fn customer_detail(
    service: &AccountsService,
    id: Uuid,
) -> Result<OperatorCustomerDetail, Error> {
    let period = Period::containing(Utc::now());
    let customer = service.customer(id, period).await?;
    let keys = service.keys(id).await?;
    Ok(OperatorCustomerDetail {
        customer: operator_customer(&customer, period),
        keys: keys.into_iter().map(|key| api_key(key, None)).collect(),
    })
}

async fn customer_usage(
    service: &AccountsService,
    id: Uuid,
    query: &PeriodQuery,
) -> Result<Usage, Error> {
    let period = query.period(Utc::now())?;
    let (customer, rows) = service.usage(id, period).await?;
    Ok(usage(period, customer.active_users, rows))
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account", responses((status = 200, body = Account), (status = 401), (status = 403, body = ErrorResponse, description = "customer_suspended")), security(("customer_key" = [])))]
pub(crate) async fn get_account(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
) -> ApiResult<Account> {
    api.service
        .customer(customer_id, Period::containing(Utc::now()))
        .await
        .map(|customer| Json(account(&customer)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", patch, path = "/v1/account", request_body = UpdateAccountRequest, responses((status = 200, body = Account), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401)), security(("customer_key" = [])))]
pub(crate) async fn update_account(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
    Json(request): Json<UpdateAccountRequest>,
) -> ApiResult<Account> {
    let updated = async {
        let changes = shared_changes(
            request.name.as_deref(),
            request.redirect_origins,
            request.billing_email,
        )?;
        api.service.update_account(customer_id, &changes).await
    };
    updated
        .await
        .map(|customer| Json(account(&customer)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account/keys", responses((status = 200, body = [ApiKey], description = "Newest first, revoked ones included"), (status = 401)), security(("customer_key" = [])))]
pub(crate) async fn list_keys(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
    Extension(ApiKeyId(current)): Extension<ApiKeyId>,
) -> ApiResult<Vec<ApiKey>> {
    api.service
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
pub(crate) async fn create_key(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKey>), (StatusCode, Json<ErrorResponse>)> {
    api.service
        .create_key(customer_id, request.name.as_deref())
        .await
        .map(|created| (StatusCode::CREATED, Json(created_key(created))))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", delete, path = "/v1/account/keys/{key_id}", params(("key_id" = String, Path)), responses((status = 200, body = ApiKey, description = "The revoked key"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found"), (status = 409, body = ErrorResponse, description = "last_key: it is the only active key")), security(("customer_key" = [])))]
pub(crate) async fn revoke_key(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
    Extension(ApiKeyId(current)): Extension<ApiKeyId>,
    Path(key_id): Path<String>,
) -> ApiResult<ApiKey> {
    let revoked = async {
        api.service
            .revoke_key(customer_id, path_id(&key_id)?, true)
            .await
    };
    revoked
        .await
        .map(|key| Json(api_key(key, Some(current))))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/account/usage", params(("period" = Option<String>, Query, description = "UTC month, YYYY-MM; the current month by default")), responses((status = 200, body = Usage), (status = 400, body = ErrorResponse, description = "invalid_period"), (status = 401)), security(("customer_key" = [])))]
pub(crate) async fn get_usage(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Usage> {
    customer_usage(&api.service, customer_id, &query)
        .await
        .map(Json)
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", post, path = "/v1/operator/customers", request_body = CreateCustomerRequest, responses((status = 201, body = CreatedCustomer, description = "The secret is shown this once"), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401), (status = 404, description = "No operator keys are configured")), security(("operator_key" = [])))]
pub(crate) async fn operator_create_customer(
    State(api): State<ApiState>,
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
        let (id, secret) = api.service.provision(&customer).await?;
        Ok(CreatedCustomer {
            customer: customer_detail(&api.service, id).await?,
            secret: secret.as_str().to_owned(),
        })
    };
    created
        .await
        .map(|created| (StatusCode::CREATED, Json(created)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/operator/customers", responses((status = 200, body = [OperatorCustomer], description = "By creation time"), (status = 401), (status = 404, description = "No operator keys are configured")), security(("operator_key" = [])))]
pub(crate) async fn operator_list_customers(
    State(api): State<ApiState>,
) -> ApiResult<Vec<OperatorCustomer>> {
    let period = Period::containing(Utc::now());
    api.service
        .customers(period)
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
pub(crate) async fn operator_get_customer(
    State(api): State<ApiState>,
    Path(id): Path<String>,
) -> ApiResult<OperatorCustomerDetail> {
    let detail = async { customer_detail(&api.service, path_id(&id)?).await };
    detail.await.map(Json).map_err(api_error)
}

#[utoipa::path(tag = "accounts", patch, path = "/v1/operator/customers/{id}", params(("id" = String, Path)), request_body = UpdateCustomerRequest, responses((status = 200, body = OperatorCustomerDetail), (status = 400, body = ErrorResponse, description = "invalid_name, redirect_origin_required, invalid_redirect_origin, or invalid_billing_email"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub(crate) async fn operator_update_customer(
    State(api): State<ApiState>,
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
        api.service.update_customer(id, &changes).await?;
        customer_detail(&api.service, id).await
    };
    updated.await.map(Json).map_err(api_error)
}

#[utoipa::path(tag = "accounts", post, path = "/v1/operator/customers/{id}/keys", params(("id" = String, Path)), request_body = CreateKeyRequest, responses((status = 201, body = CreatedApiKey, description = "The secret is shown this once"), (status = 400, body = ErrorResponse, description = "invalid_key_name"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub(crate) async fn operator_create_key(
    State(api): State<ApiState>,
    Path(id): Path<String>,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKey>), (StatusCode, Json<ErrorResponse>)> {
    let created = async {
        api.service
            .create_key_for(path_id(&id)?, request.name.as_deref())
            .await
    };
    created
        .await
        .map(|created| (StatusCode::CREATED, Json(created_key(created))))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", delete, path = "/v1/operator/customers/{id}/keys/{key_id}", params(("id" = String, Path), ("key_id" = String, Path)), responses((status = 200, body = ApiKey, description = "The revoked key; the operator may revoke a customer's last one"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub(crate) async fn operator_revoke_key(
    State(api): State<ApiState>,
    Path((id, key_id)): Path<(String, String)>,
) -> ApiResult<ApiKey> {
    let revoked = async {
        api.service
            .revoke_key(path_id(&id)?, path_id(&key_id)?, false)
            .await
    };
    revoked
        .await
        .map(|key| Json(api_key(key, None)))
        .map_err(api_error)
}

#[utoipa::path(tag = "accounts", get, path = "/v1/operator/customers/{id}/usage", params(("id" = String, Path), ("period" = Option<String>, Query, description = "UTC month, YYYY-MM; the current month by default")), responses((status = 200, body = Usage), (status = 400, body = ErrorResponse, description = "invalid_period"), (status = 401), (status = 404, body = ErrorResponse, description = "not_found")), security(("operator_key" = [])))]
pub(crate) async fn operator_get_usage(
    State(api): State<ApiState>,
    Path(id): Path<String>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Usage> {
    let usage = async { customer_usage(&api.service, path_id(&id)?, &query).await };
    usage.await.map(Json).map_err(api_error)
}
