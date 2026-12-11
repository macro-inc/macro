//! One HTTP server standing in for the other Macro services the email
//! services call, and a gRPC server standing in for the authentication
//! service's internal API.
//!
//! The authentication service is the Outlook emulator's stand-in
//! (`outlook_emulator::authentication`), served here as the real one is:
//! CA-signed mTLS under a CA generated for the run, the stand-in naming the
//! authentication service and each service it starts naming itself, so
//! every call is authorized by its caller. `email_service` has one
//! authentication service address, and a stack runs both providers, so
//! Google access tokens are asked of the Gmail emulator's own stand-in.
//! Every other service
//! (static files, document storage, the connection gateway, notifications)
//! answers `200 {}` and records the request, so a scenario can assert on what
//! the email services told them. On a stack that runs the real
//! `document_storage_service`, its requests are recorded and passed on to it.
//! It also answers PostHog's flag evaluation (`/flags/`) for every stack's
//! email services (see `flags`).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use authentication_service_rpc::caller::CallerService;
use authentication_service_rpc::client::InternalRpcCredentials;
use outlook_emulator::OutlookEmulator;
use outlook_emulator::authentication::authority::{self, InternalRpcAuthority};
use outlook_emulator::authentication::{ErrorCode, ErrorResponse, GoogleTokenSource};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use rootcause::prelude::*;
use serde_json::Value;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

#[cfg(test)]
mod test;

/// Where the Gmail emulator answers the authentication service's Google
/// access token requests.
const GMAIL_TOKEN_PATH: &str = "/_emulator/authentication-service/internal/google_access_token";
/// How long a request passed on to an emulator may take.
const FORWARD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// The largest request body the stand-ins read.
const BODY_LIMIT: usize = 32 * 1024 * 1024;
/// The PostHog flag that turns the Outlook import live pass on, as
/// `email_service::outlook_flags::LIVE_IMPORT_PASS_FLAG` names it.
const LIVE_IMPORT_PASS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_OUTLOOK_IMPORT_LIVE_PASS;

/// A request one of the email services made to another Macro service.
#[derive(Clone, Debug)]
pub struct ServiceRequest {
    /// The service called: `static-files`, `document-storage`
    /// or `connection-gateway`.
    pub service: String,
    /// The HTTP method.
    pub method: String,
    /// The path within the service, with its query string.
    pub path: String,
    /// The body, when it was JSON.
    pub body: Option<serde_json::Value>,
}

/// One message a service asked the connection gateway to deliver.
#[derive(Clone, Debug)]
pub struct GatewayMessage {
    /// Whom it is for: the user id, for a user entity.
    pub entity_id: String,
    /// What kind of message it is, such as `refresh_calendar`.
    pub message_type: String,
    /// What it says, decoded when it travelled as JSON text.
    pub message: serde_json::Value,
}

impl ServiceRequest {
    /// The messages this request asked the connection gateway to deliver, one
    /// per recipient, whether it named one recipient or a batch of them.
    pub fn gateway_messages(&self) -> Vec<GatewayMessage> {
        let (CONNECTION_GATEWAY, Some(body)) = (self.service.as_str(), &self.body) else {
            return vec![];
        };
        let path = self.path.split('?').next().unwrap_or_default();
        let message = |entity_id: String, message_type: &Value, content: &Value| GatewayMessage {
            entity_id,
            message_type: message_type.as_str().unwrap_or_default().to_owned(),
            message: match content {
                Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
                content => content.clone(),
            },
        };
        let entity_id =
            |entity: &Value| entity["entity_id"].as_str().unwrap_or_default().to_owned();
        if let Some((_, entity)) = path.split_once("/message/send/") {
            let id = entity.split_once('/').map(|(_, id)| id).unwrap_or_default();
            let id = urlencoding::decode(id)
                .map(|id| id.into_owned())
                .unwrap_or_default();
            return vec![message(id, &body["message_type"], &body["message"])];
        }
        if path.ends_with("/message/batch_send") {
            return body["entities"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|entity| message(entity_id(entity), &body["message_type"], &body["message"]))
                .collect();
        }
        if path.ends_with("/message/batch_send_unique") {
            return body["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|sent| {
                    message(
                        entity_id(&sent["entity"]),
                        &sent["message_type"],
                        &sent["message_content"],
                    )
                })
                .collect();
        }
        vec![]
    }
}

#[derive(Clone)]
struct Routes {
    imap: bool,
    live_import_pass: bool,
    http: reqwest::Client,
    /// Where the stand-ins tell callers to upload bytes: a bucket of the
    /// scenario's object storage.
    uploads_url: String,
    requests: Arc<Mutex<Vec<ServiceRequest>>>,
    failures: Failures,
    holds: Holds,
    /// Cancelled when the stand-in stops, so a request still held then is
    /// let go.
    stopping: CancellationToken,
    document_storage: RealService,
}

/// The method and status of every request for a Gmail access token. The
/// Gmail emulator answers them on its control API, which its request log
/// leaves out, so the evidence of a scenario takes them from here.
type GmailTokenRequests = Arc<Mutex<Vec<(String, u16)>>>;

/// The base URL of a real service that answers in a stand-in's place,
/// once the stack has started it.
type RealService = Arc<Mutex<Option<String>>>;

/// An answer a scenario asked a stand-in to give instead of its usual one.
struct Failure {
    service: String,
    method: String,
    path_prefix: String,
    status: StatusCode,
    body: serde_json::Value,
}

type Failures = Arc<Mutex<Vec<Failure>>>;

/// A request a scenario asked a stand-in to keep waiting.
struct Hold {
    service: String,
    method: String,
    path_prefix: String,
    arrived: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}

type Holds = Arc<Mutex<Vec<Hold>>>;

/// A request to another Macro service that waits until the scenario lets
/// it go: what the scenario does meanwhile happens between the caller's
/// request and its answer. Dropping it lets the request go as well.
pub struct HeldRequest {
    arrived: Option<oneshot::Receiver<()>>,
    release: oneshot::Sender<()>,
}

impl HeldRequest {
    /// Waits until the request has been made and is being held.
    pub async fn arrived(&mut self) -> Result<(), Report> {
        match self.arrived.take() {
            Some(arrived) => Ok(arrived
                .await
                .context("the stand-in stopped before the request arrived")?),
            None => Ok(()),
        }
    }

    /// Lets the request go on to its answer.
    pub fn release(self) {
        // The request may already be gone with its stack.
        self.release.send(()).ok();
    }
}

/// The running stand-in server.
pub(crate) struct MacroServices {
    address: SocketAddr,
    authentication_rpc: SocketAddr,
    rpc_credentials: RpcCredentials,
    requests: Arc<Mutex<Vec<ServiceRequest>>>,
    gmail_token_requests: GmailTokenRequests,
    failures: Failures,
    holds: Holds,
    document_storage: RealService,
    cancel: CancellationToken,
    tracker: TaskTracker,
}

impl MacroServices {
    /// Starts the servers. `gmail_url` is the Gmail emulator's base URL;
    /// `outlook` answers the authentication service's internal API. Its flag
    /// evaluation turns on the Outlook live import pass with
    /// `live_import_pass` and IMAP enrollment with `imap`.
    pub(crate) async fn start(
        gmail_url: &str,
        outlook: &OutlookEmulator,
        uploads_url: &str,
        imap: bool,
        live_import_pass: bool,
    ) -> Result<Self, Report> {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let gmail_token_requests = GmailTokenRequests::default();
        let failures = Failures::default();
        let holds = Holds::default();
        let document_storage = RealService::default();
        let cancel = CancellationToken::new();
        let http = reqwest::Client::builder()
            .timeout(FORWARD_TIMEOUT)
            .build()
            .context("could not build the stand-in's HTTP client")?;
        let routes = Routes {
            imap,
            live_import_pass,
            http: http.clone(),
            uploads_url: uploads_url.to_owned(),
            requests: requests.clone(),
            failures: failures.clone(),
            holds: holds.clone(),
            stopping: cancel.clone(),
            document_storage: document_storage.clone(),
        };

        let listener = crate::host::local_listener()
            .await
            .context("could not bind the Macro services stand-in")?;
        let address = listener.local_addr()?;
        let app = Router::new()
            .route("/flags/", axum::routing::post(flags))
            .fallback(answer)
            .with_state(routes);

        let tracker = TaskTracker::new();
        let stopped = cancel.clone();
        tracker.spawn(async move {
            let served = axum::serve(listener, app)
                .with_graceful_shutdown(async move { stopped.cancelled().await })
                .await;
            if let Err(error) = served {
                tracing::error!(error = ?error, "the Macro services stand-in stopped");
            }
        });

        let authentication_rpc = outlook
            .authentication_rpc_server(GmailTokens {
                http,
                url: format!("{gmail_url}{GMAIL_TOKEN_PATH}"),
                requests: gmail_token_requests.clone(),
            })
            .await
            .context("could not build the authentication service stand-in")?;
        let authority = InternalRpcAuthority::generate()
            .context("could not generate the internal RPC certificate authority")?;
        let issue = |caller| {
            authority::caller(&authority, caller)
                .context("could not issue a caller's internal RPC certificate")
        };
        let rpc_credentials = RpcCredentials {
            ca_bundle_pem: authority.ca_bundle_pem().to_owned(),
            email: issue(CallerService::EmailService)?,
            calendar: issue(CallerService::CalendarService)?,
            document_storage: issue(CallerService::DocumentStorageService)?,
            search_processing: authority
                .issue("spiffe://macro.com/local/search-processing-service")
                .context("could not issue search processing's internal RPC certificate")?,
            harness: issue(CallerService::AgentHarnessService)?,
        };
        let stand_in = authority::stand_in(&authority)
            .context("could not issue the stand-in's internal RPC certificate")?;
        let rpc_tls = macro_rpc::tls::server_config(
            authority.ca_bundle_pem(),
            &stand_in.certificate_pem,
            &stand_in.private_key_pem,
        )
        .context("could not build the authentication service stand-in's TLS")?;
        let rpc_listener = crate::host::local_listener()
            .await
            .context("could not bind the authentication service stand-in")?;
        let authentication_rpc_address = rpc_listener.local_addr()?;
        tracker.spawn(authentication_rpc.serve_tls(
            rpc_listener,
            Arc::new(rpc_tls),
            tracker.clone(),
            cancel.clone(),
        ));

        Ok(Self {
            address,
            authentication_rpc: authentication_rpc_address,
            rpc_credentials,
            requests,
            gmail_token_requests,
            failures,
            holds,
            document_storage,
            cancel,
            tracker,
        })
    }

    /// The base URL of one stand-in service.
    pub(crate) fn url(&self, service: &str) -> String {
        format!("http://{}/{service}", self.address)
    }

    /// The authentication service stand-in's gRPC address.
    pub(crate) fn authentication_rpc_url(&self) -> String {
        format!("https://{}", self.authentication_rpc)
    }

    /// What `email_service` and `pubsub_workers` present to the
    /// authentication service stand-in, as environment variables.
    pub(crate) fn email_rpc_credentials(&self) -> [(&'static str, String); 3] {
        self.rpc_credentials.env(&self.rpc_credentials.email)
    }

    /// What `calendar_service` presents to the stand-in.
    pub(crate) fn calendar_rpc_credentials(&self) -> [(&'static str, String); 3] {
        self.rpc_credentials.env(&self.rpc_credentials.calendar)
    }

    /// What `document_storage_service` presents to the stand-in.
    pub(crate) fn document_storage_rpc_credentials(&self) -> [(&'static str, String); 3] {
        self.rpc_credentials
            .env(&self.rpc_credentials.document_storage)
    }

    /// What `search_processing_service` serves on its internal gRPC listener.
    pub(crate) fn search_processing_rpc_credentials(&self) -> [(&'static str, String); 3] {
        self.rpc_credentials
            .env(&self.rpc_credentials.search_processing)
    }

    /// What `agent_harness_service` presents to the email service's internal
    /// gRPC API, under the CA the stack's services trust.
    pub(crate) fn harness_rpc_credentials(&self) -> &InternalRpcCredentials {
        &self.rpc_credentials.harness
    }

    /// The PostHog host the stand-in answers flag evaluations as: an origin,
    /// as PostHog's is.
    pub(crate) fn posthog_url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Every request the other stand-ins received, oldest first.
    pub(crate) fn requests(&self) -> Vec<ServiceRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every request for a Gmail access token the authentication stand-in
    /// passed on to the Gmail emulator, oldest first: (method, status).
    pub(crate) fn gmail_token_requests(&self) -> Vec<(String, u16)> {
        self.gmail_token_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Makes the next request to `service` with this method, whose path
    /// starts with `path_prefix`, answer `status` and `body`.
    pub(crate) fn fail_next(
        &self,
        service: &str,
        method: &str,
        path_prefix: &str,
        status: u16,
        body: &serde_json::Value,
    ) -> Result<(), Report> {
        let status = StatusCode::from_u16(status).context("not an HTTP status")?;
        self.failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Failure {
                service: service.to_owned(),
                method: method.to_ascii_uppercase(),
                path_prefix: path_prefix.to_owned(),
                status,
                body: body.clone(),
            });
        Ok(())
    }

    /// Keeps the next request to `service` with this method, whose path
    /// starts with `path_prefix`, waiting until the scenario releases it.
    pub(crate) fn hold_next(&self, service: &str, method: &str, path_prefix: &str) -> HeldRequest {
        let (arrived, has_arrived) = oneshot::channel();
        let (release, released) = oneshot::channel();
        self.holds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Hold {
                service: service.to_owned(),
                method: method.to_ascii_uppercase(),
                path_prefix: path_prefix.to_owned(),
                arrived,
                release: released,
            });
        HeldRequest {
            arrived: Some(has_arrived),
            release,
        }
    }

    /// Passes what the email services ask document storage on to the real
    /// service at `url` from now on. Requests are still recorded, and a
    /// failure a scenario asked for is still answered here.
    pub(crate) fn route_document_storage(&self, url: &str) {
        *self
            .document_storage
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(url.to_owned());
    }

    /// Stops the server.
    pub(crate) async fn stop(self) {
        self.cancel.cancel();
        self.tracker.close();
        self.tracker.wait().await;
    }
}

async fn answer(State(routes): State<Routes>, request: Request) -> Response {
    let method = request.method().clone();
    let headers = request.headers().clone();
    let path_and_query = request
        .uri()
        .path_and_query()
        .map(|path| path.as_str().to_owned())
        .unwrap_or_default();
    let Ok(body) = axum::body::to_bytes(request.into_body(), BODY_LIMIT).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };

    let trimmed = path_and_query.trim_start_matches('/');
    let (service, rest) = trimmed.split_once('/').unwrap_or((trimmed, ""));

    routes
        .requests
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(ServiceRequest {
            service: service.to_owned(),
            method: method.to_string(),
            path: format!("/{rest}"),
            body: serde_json::from_slice(&body).ok(),
        });
    let path = format!("/{rest}");
    let hold = {
        let mut holds = routes.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds
            .iter()
            .position(|hold| {
                hold.service == service
                    && hold.method == method.as_str()
                    && path.starts_with(&hold.path_prefix)
            })
            .map(|index| holds.remove(index))
    };
    if let Some(hold) = hold {
        // A scenario that no longer waits has let the request go, and so
        // has a stand-in that is stopping: its shutdown waits for every
        // request in flight.
        hold.arrived.send(()).ok();
        tokio::select! {
            _ = hold.release => {}
            () = routes.stopping.cancelled() => {}
        }
    }
    let failure = {
        let mut failures = routes
            .failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        failures
            .iter()
            .position(|failure| {
                failure.service == service
                    && failure.method == method.as_str()
                    && path.starts_with(&failure.path_prefix)
            })
            .map(|index| failures.remove(index))
    };
    if let Some(failure) = failure {
        return (failure.status, axum::Json(failure.body)).into_response();
    }

    if service == DOCUMENT_STORAGE {
        let real = routes
            .document_storage
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(real) = real {
            let mut passed_on = headers;
            // The client sets these for the request it makes itself.
            passed_on.remove(axum::http::header::HOST);
            passed_on.remove(axum::http::header::CONTENT_LENGTH);
            return forward(
                &routes.http,
                method,
                passed_on,
                format!("{real}/{rest}"),
                body,
            )
            .await;
        }
    }

    let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    axum::Json(stand_in_answer(
        &routes.uploads_url,
        service,
        &method,
        &body,
    ))
    .into_response()
}

/// The leaves the services the stack starts present to the authentication
/// service stand-in, and the CA bundle that trusts it; and the agent
/// harness's, which scenarios call the email service's internal gRPC API
/// with.
struct RpcCredentials {
    ca_bundle_pem: String,
    email: InternalRpcCredentials,
    calendar: InternalRpcCredentials,
    document_storage: InternalRpcCredentials,
    search_processing: InternalRpcCredentials,
    harness: InternalRpcCredentials,
}

impl RpcCredentials {
    fn env(&self, leaf: &InternalRpcCredentials) -> [(&'static str, String); 3] {
        [
            ("INTERNAL_RPC_CERTIFICATE", leaf.certificate_pem.clone()),
            (
                "INTERNAL_RPC_PRIVATE_KEY",
                leaf.private_key_pem.as_str().to_owned(),
            ),
            ("INTERNAL_RPC_CA_BUNDLE", self.ca_bundle_pem.clone()),
        ]
    }
}

/// Google access tokens, from the Gmail emulator's stand-in for the
/// authentication service's Google token route. Every request is recorded
/// with the status the emulator answered.
struct GmailTokens {
    http: reqwest::Client,
    url: String,
    requests: GmailTokenRequests,
}

impl GmailTokens {
    fn record(&self, status: u16) {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((Method::GET.to_string(), status));
    }
}

/// The code the authentication service answers a Google token status with.
fn google_token_error(status: StatusCode) -> ErrorResponse {
    let code = match status {
        StatusCode::UNAUTHORIZED => ErrorCode::ReauthorizationRequired,
        StatusCode::FORBIDDEN => ErrorCode::Forbidden,
        StatusCode::NOT_FOUND => ErrorCode::NotFound,
        StatusCode::TOO_MANY_REQUESTS
        | StatusCode::BAD_GATEWAY
        | StatusCode::SERVICE_UNAVAILABLE
        | StatusCode::GATEWAY_TIMEOUT => ErrorCode::Unavailable,
        _ => ErrorCode::Internal,
    };
    ErrorResponse::new(code, format!("the Gmail emulator answered {status}"))
}

impl GoogleTokenSource for GmailTokens {
    async fn google_access_token(
        &self,
        fusionauth_user_id: &str,
        email: &str,
    ) -> Result<String, ErrorResponse> {
        let answered = self
            .http
            .get(&self.url)
            .query(&[("fusionauth_user_id", fusionauth_user_id), ("email", email)])
            .send()
            .await;
        let answered = match answered {
            Ok(answered) => answered,
            Err(error) => {
                tracing::error!(error = ?error.without_url(), "could not ask the Gmail emulator for a token");
                self.record(StatusCode::BAD_GATEWAY.as_u16());
                return Err(google_token_error(StatusCode::BAD_GATEWAY));
            }
        };
        let status = answered.status();
        self.record(status.as_u16());
        if !status.is_success() {
            return Err(google_token_error(status));
        }
        let body = answered
            .bytes()
            .await
            .map_err(|_| google_token_error(StatusCode::BAD_GATEWAY))?;
        let body: Value = serde_json::from_slice(&body)
            .map_err(|_| google_token_error(StatusCode::INTERNAL_SERVER_ERROR))?;
        body["access_token"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| google_token_error(StatusCode::INTERNAL_SERVER_ERROR))
    }
}

/// Makes the request at `url` and answers its status, content type and body.
async fn forward(
    http: &reqwest::Client,
    method: Method,
    headers: HeaderMap,
    url: String,
    body: Bytes,
) -> Response {
    let forwarded = http.request(method, &url).headers(headers).body(body);
    let answered = match forwarded.send().await {
        Ok(answered) => answered,
        Err(error) => {
            tracing::error!(error = ?error, url, "could not pass a request on");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    let status = answered.status();
    let content_type = answered
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .cloned();
    let Ok(bytes) = answered.bytes().await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };

    let mut response = (status, bytes).into_response();
    if let Some(content_type) = content_type {
        response
            .headers_mut()
            .insert(axum::http::header::CONTENT_TYPE, content_type);
    }
    response
}

/// The static file service's stand-in.
pub(crate) const STATIC_FILES: &str = "static-files";
/// The document storage service's stand-in.
pub(crate) const DOCUMENT_STORAGE: &str = "document-storage";
/// The connection gateway's stand-in.
pub(crate) const CONNECTION_GATEWAY: &str = "connection-gateway";

/// What each service answers, with new ids and an upload address in the
/// scenario's object storage where the real service hands out one.
fn stand_in_answer(
    uploads_url: &str,
    service: &str,
    method: &Method,
    body: &serde_json::Value,
) -> serde_json::Value {
    let id = uuid::Uuid::now_v7();
    match (service, method) {
        (STATIC_FILES, &Method::PUT) => serde_json::json!({
            "id": id,
            "upload_url": format!("{uploads_url}/{STATIC_FILES}/{id}"),
            "file_location": format!("{uploads_url}/{STATIC_FILES}/{id}"),
        }),
        (DOCUMENT_STORAGE, &Method::POST) => serde_json::json!({
            "error": false,
            "data": {
                "documentMetadata": {
                    "documentId": id,
                    "documentVersionId": 1,
                    "owner": "macro|document-storage@example.com",
                    "documentName": body["documentName"],
                    "createdAt": null,
                    "updatedAt": null,
                },
                "presignedUrl": format!("{uploads_url}/{DOCUMENT_STORAGE}/{id}"),
                "contentType": body["mimeType"].as_str().unwrap_or("application/octet-stream"),
                "fileType": body["fileType"],
            },
        }),
        (CONNECTION_GATEWAY, _) => serde_json::json!({ "receipts": [] }),
        _ => serde_json::json!({}),
    }
}

/// PostHog's flag evaluation, in the shape `feature_flags_outbound::posthog`
/// reads. Label management is on, for the label journeys' renames, and so are
/// the reads of Gmail's labels for a push that records no message change. IMAP
/// enrollment is active only for stacks running the IMAP lab, and the live
/// import pass only for stacks that ask for it; every other flag is off.
async fn flags(State(routes): State<Routes>) -> axum::Json<Value> {
    let mut flags = serde_json::Map::new();
    let label_management = feature_flags_core::flags::ENABLE_EMAIL_LABEL_MANAGEMENT.key();
    flags.insert(
        label_management.to_owned(),
        serde_json::json!({ "key": label_management, "enabled": true }),
    );
    let label_change_reads = feature_flags_core::flags::ENABLE_GMAIL_LABEL_CHANGE_READS.key();
    flags.insert(
        label_change_reads.to_owned(),
        serde_json::json!({ "key": label_change_reads, "enabled": true }),
    );
    if routes.live_import_pass {
        flags.insert(
            LIVE_IMPORT_PASS_FLAG.into(),
            serde_json::json!({ "key": LIVE_IMPORT_PASS_FLAG.key(), "enabled": true }),
        );
    }
    if routes.imap {
        let key = feature_flags_core::flags::ENABLE_IMAP_CONNECTIONS.key();
        flags.insert(
            key.to_owned(),
            serde_json::json!({ "key": key, "enabled": true }),
        );
    }
    axum::Json(serde_json::json!({ "flags": flags, "errorsWhileComputingFlags": false }))
}
