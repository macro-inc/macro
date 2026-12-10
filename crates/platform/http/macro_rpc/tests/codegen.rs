//! End-to-end tests for `macro_rpc_build` code generation and `macro_rpc`
//! policy enforcement, client stubs, and telemetry span fields.

#![deny(missing_docs)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use futures::stream::BoxStream;
use hyper_util::rt::TokioIo;
use macro_rpc::client::{Idempotency, Method, traced};
use macro_rpc::error::{ErrorCodes, RpcError};
use macro_rpc::server::{
    PeerIdentity, RpcMethod, RpcServer, ServerBuilder, ServerSettings, SpiffePolicy,
};
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::Endpoint;
use tonic::{Code, Request, Response, Status, Streaming};
use tonic_types::StatusExt;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Generated prost, tonic, and `macro_rpc` bindings for `test_service.v1`.
pub mod generated {
    macro_rpc::include_proto!("test_service.v1");
}

use generated::{
    AuthorizedExecSession, AuthorizedProviderTokens, ExecInput, ExecOutput, ExecSessionRpc,
    ExecSessionRpcClient, GetGoogleAccessTokenRequest, GetGoogleAccessTokenResponse,
    HttpStatusRequest, OAuthTokenResponse, ProviderTokensRpc, ProviderTokensRpcClient, Rpc,
    TypeRequest, TypeResponse, UploadChunk, UploadResponse, WatchEvent, WatchRequest, methods,
    outer,
};

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
struct TestErrors;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
enum TestCode {
    InvalidRequest,
}

impl ErrorCodes for TestErrors {
    type Code = TestCode;
    const DOMAIN: &'static str = "test-service.macro.com";

    fn grpc_code(code: Self::Code) -> Code {
        match code {
            TestCode::InvalidRequest => Code::InvalidArgument,
        }
    }

    fn invalid_argument() -> Self::Code {
        TestCode::InvalidRequest
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
enum TestCaller {
    EmailService,
    AgentHarnessService,
}

fn allows(rpc: Rpc, caller: TestCaller) -> bool {
    match rpc {
        Rpc::ProviderTokensGetGoogleAccessToken
        | Rpc::ProviderTokensHttpStatus
        | Rpc::ProviderTokensOAuthToken
        | Rpc::ProviderTokensType => matches!(caller, TestCaller::EmailService),
        Rpc::ExecSessionExec | Rpc::ExecSessionWatch | Rpc::ExecSessionUpload => {
            matches!(caller, TestCaller::AgentHarnessService)
        }
    }
}

#[derive(Clone, Default)]
struct FakeTokens {
    invoked: Arc<AtomicBool>,
}

#[tonic::async_trait]
impl generated::provider_tokens_server::ProviderTokens for FakeTokens {
    async fn get_google_access_token(
        &self,
        request: Request<GetGoogleAccessTokenRequest>,
    ) -> Result<Response<GetGoogleAccessTokenResponse>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        Ok(Response::new(GetGoogleAccessTokenResponse {
            token: format!("tok:{}", request.into_inner().email),
        }))
    }

    async fn http_status(
        &self,
        _request: Request<HttpStatusRequest>,
    ) -> Result<Response<()>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        Ok(Response::new(()))
    }

    async fn o_auth_token(
        &self,
        request: Request<outer::Inner>,
    ) -> Result<Response<OAuthTokenResponse>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        Ok(Response::new(OAuthTokenResponse {
            access_token: format!("oauth:{}", request.into_inner().provider),
        }))
    }

    async fn r#type(
        &self,
        request: Request<TypeRequest>,
    ) -> Result<Response<TypeResponse>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        Ok(Response::new(TypeResponse {
            echoed: request.into_inner().kind,
        }))
    }
}

#[derive(Clone, Default)]
struct FakeExec {
    invoked: Arc<AtomicBool>,
}

#[tonic::async_trait]
impl generated::exec_session_server::ExecSession for FakeExec {
    type ExecStream = BoxStream<'static, Result<ExecOutput, Status>>;
    type WatchStream = BoxStream<'static, Result<WatchEvent, Status>>;

    async fn exec(
        &self,
        request: Request<Streaming<ExecInput>>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        let stream = request.into_inner().map(|item| {
            item.map(|input| ExecOutput {
                echoed: format!("echo:{}", input.line),
            })
        });
        Ok(Response::new(stream.boxed()))
    }

    async fn watch(
        &self,
        request: Request<WatchRequest>,
    ) -> Result<Response<Self::WatchStream>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        let topic = request.into_inner().topic;
        let stream = futures::stream::once(async move { Ok(WatchEvent { payload: topic }) });
        Ok(Response::new(stream.boxed()))
    }

    async fn upload(
        &self,
        request: Request<Streaming<UploadChunk>>,
    ) -> Result<Response<UploadResponse>, Status> {
        self.invoked.store(true, Ordering::SeqCst);
        let mut total = 0u64;
        let mut incoming = request.into_inner();
        while let Some(chunk) = incoming.next().await {
            total += chunk?.data.len() as u64;
        }
        Ok(Response::new(UploadResponse { total_bytes: total }))
    }
}

async fn connect_as(
    server: &RpcServer,
    peer: Option<PeerIdentity>,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> tonic::transport::Channel {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tasks.spawn({
        let server = server.clone();
        let tasks = tasks.clone();
        let shutdown = shutdown.clone();
        async move {
            server
                .serve_connection_from(server_io, peer, tasks, shutdown)
                .await;
        }
    });
    let mut client_io = Some(client_io);
    Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RecordedSpan {
    name: &'static str,
    fields: BTreeMap<String, String>,
}

#[derive(Default)]
struct FieldRecorder(BTreeMap<String, String>);

impl Visit for FieldRecorder {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

#[derive(Clone, Default)]
struct SpanCollector {
    spans: Arc<Mutex<Vec<RecordedSpan>>>,
}

impl Subscriber for SpanCollector {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let mut recorder = FieldRecorder::default();
        attrs.record(&mut recorder);
        let mut spans = self.spans.lock().unwrap();
        spans.push(RecordedSpan {
            name: attrs.metadata().name(),
            fields: recorder.0,
        });
        Id::from_u64(spans.len() as u64)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, _event: &Event<'_>) {}

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

#[test]
fn generated_methods_and_rpc_enums_match_proto_definitions() {
    assert_eq!(
        methods::provider_tokens::GET_GOOGLE_ACCESS_TOKEN,
        Method {
            service: "test_service.v1.ProviderTokens",
            method: "GetGoogleAccessToken",
        }
    );
    assert_eq!(
        methods::provider_tokens::HTTP_STATUS,
        Method {
            service: "test_service.v1.ProviderTokens",
            method: "HTTPStatus",
        }
    );
    assert_eq!(
        methods::provider_tokens::O_AUTH_TOKEN,
        Method {
            service: "test_service.v1.ProviderTokens",
            method: "OAuthToken",
        }
    );
    assert_eq!(
        methods::provider_tokens::TYPE,
        Method {
            service: "test_service.v1.ProviderTokens",
            method: "Type",
        }
    );
    assert_eq!(
        methods::exec_session::EXEC,
        Method {
            service: "test_service.v1.ExecSession",
            method: "Exec",
        }
    );

    assert_eq!(Rpc::ALL.len(), 7);
    assert_eq!(ProviderTokensRpc::ALL.len(), 4);
    assert_eq!(ExecSessionRpc::ALL.len(), 3);

    assert_eq!(
        Rpc::from(ProviderTokensRpc::HttpStatus),
        Rpc::ProviderTokensHttpStatus
    );
    assert_eq!(Rpc::from(ExecSessionRpc::Exec), Rpc::ExecSessionExec);
    assert_eq!(
        Rpc::ProviderTokensOAuthToken.service(),
        "test_service.v1.ProviderTokens"
    );
    assert_eq!(Rpc::ProviderTokensOAuthToken.name(), "OAuthToken");
    assert_eq!(ExecSessionRpc::Exec.method(), methods::exec_session::EXEC);
    assert!(!generated::FILE_DESCRIPTOR_SET.is_empty());
}

#[tokio::test]
async fn generated_client_and_authorized_server_enforce_policy_and_record_spans() {
    let collector = SpanCollector::default();
    tracing::subscriber::set_global_default(collector.clone()).unwrap();

    let tokens = FakeTokens::default();
    let exec = FakeExec::default();
    let policy = SpiffePolicy::new(allows);
    let server = ServerBuilder::new(ServerSettings::default())
        .add_service(
            AuthorizedProviderTokens::new(tokens.clone(), policy).into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedExecSession::new(exec.clone(), policy).into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(generated::FILE_DESCRIPTOR_SET)
        .build()
        .await
        .unwrap();

    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();

    // 1. Missing PeerIdentity is rejected with bare PERMISSION_DENIED before handler runs.
    let anon_channel = traced(connect_as(&server, None, &tasks, &shutdown).await);
    let anon_tokens = ProviderTokensRpcClient::new(anon_channel, MAX_MESSAGE_BYTES);
    let missing_err = anon_tokens
        .get_google_access_token::<TestErrors>(
            Idempotency::Idempotent,
            CALL_TIMEOUT,
            GetGoogleAccessTokenRequest {
                email: "user@example.com".to_owned(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            missing_err,
            RpcError::Status {
                code: Code::PermissionDenied,
                ..
            }
        ),
        "expected bare PERMISSION_DENIED, got {missing_err:?}"
    );
    // Also assert raw tonic::Status carries no domain ErrorInfo on refusal.
    let raw_missing = anon_tokens
        .inner()
        .clone()
        .get_google_access_token(GetGoogleAccessTokenRequest {
            email: "user@example.com".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(raw_missing.code(), Code::PermissionDenied);
    assert!(raw_missing.get_details_error_info().is_none());
    assert!(!tokens.invoked.load(Ordering::SeqCst));

    // 2. Unauthorized PeerIdentity is rejected before inner handler runs (unary + bidi).
    let wrong_for_tokens = traced(
        connect_as(
            &server,
            Some(PeerIdentity::new(
                "spiffe://macro.com/prd/agent-harness-service",
            )),
            &tasks,
            &shutdown,
        )
        .await,
    );
    let wrong_tokens_client =
        ProviderTokensRpcClient::new(wrong_for_tokens.clone(), MAX_MESSAGE_BYTES);
    let denied_unary = wrong_tokens_client
        .get_google_access_token::<TestErrors>(
            Idempotency::Idempotent,
            CALL_TIMEOUT,
            GetGoogleAccessTokenRequest {
                email: "user@example.com".to_owned(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            denied_unary,
            RpcError::Status {
                code: Code::PermissionDenied,
                ..
            }
        ),
        "expected bare PERMISSION_DENIED, got {denied_unary:?}"
    );
    assert!(!tokens.invoked.load(Ordering::SeqCst));

    let email_channel = traced(
        connect_as(
            &server,
            Some(PeerIdentity::new("spiffe://macro.com/prd/email-service")),
            &tasks,
            &shutdown,
        )
        .await,
    );
    let denied_bidi_client = ExecSessionRpcClient::new(email_channel.clone(), MAX_MESSAGE_BYTES);
    let denied_bidi = denied_bidi_client
        .exec::<TestErrors, _>(
            CALL_TIMEOUT,
            None,
            futures::stream::iter([ExecInput {
                line: "hi".to_owned(),
            }]),
        )
        .await;
    match denied_bidi {
        Err(RpcError::Status {
            code: Code::PermissionDenied,
            ..
        }) => {}
        Err(other) => panic!("expected bare PERMISSION_DENIED, got {other:?}"),
        Ok(_) => panic!("expected bare PERMISSION_DENIED, got Ok stream"),
    }
    assert!(!exec.invoked.load(Ordering::SeqCst));

    // 3. Authorized PeerIdentity succeeds end-to-end (unary, Empty, nested, keyword, bidi).
    let tokens_client = ProviderTokensRpcClient::new(email_channel, MAX_MESSAGE_BYTES);
    let google = tokens_client
        .get_google_access_token::<TestErrors>(
            Idempotency::Idempotent,
            CALL_TIMEOUT,
            GetGoogleAccessTokenRequest {
                email: "user@example.com".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(google.token, "tok:user@example.com");
    assert!(tokens.invoked.load(Ordering::SeqCst));

    tokens_client
        .http_status::<TestErrors>(
            Idempotency::Idempotent,
            CALL_TIMEOUT,
            HttpStatusRequest { code: 200 },
        )
        .await
        .unwrap();

    let oauth = tokens_client
        .o_auth_token::<TestErrors>(
            Idempotency::Idempotent,
            CALL_TIMEOUT,
            outer::Inner {
                provider: "google".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(oauth.access_token, "oauth:google");

    let kw = tokens_client
        .r#type::<TestErrors>(
            Idempotency::Once,
            CALL_TIMEOUT,
            TypeRequest {
                kind: "bearer".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(kw.echoed, "bearer");

    let exec_client = ExecSessionRpcClient::new(wrong_for_tokens, MAX_MESSAGE_BYTES);
    let mut responses = exec_client
        .exec::<TestErrors, _>(
            CALL_TIMEOUT,
            None,
            futures::stream::iter([
                ExecInput {
                    line: "one".to_owned(),
                },
                ExecInput {
                    line: "two".to_owned(),
                },
            ]),
        )
        .await
        .unwrap();
    let mut lines = Vec::new();
    while let Some(item) = responses.next().await {
        lines.push(item.unwrap().echoed);
    }
    assert_eq!(lines, vec!["echo:one", "echo:two"]);
    assert!(exec.invoked.load(Ordering::SeqCst));

    // 4. Verify client & server telemetry spans recorded the exact wire service & method names.
    let spans = collector.spans.lock().unwrap().clone();
    let has_span = |span_name: &str, service: &str, method: &str| {
        spans.iter().any(|span| {
            span.name == span_name
                && span.fields.get("rpc.service").map(String::as_str) == Some(service)
                && span.fields.get("rpc.method").map(String::as_str) == Some(method)
        })
    };
    assert!(has_span(
        "rpc.client",
        "test_service.v1.ProviderTokens",
        "GetGoogleAccessToken"
    ));
    assert!(has_span(
        "rpc.client",
        "test_service.v1.ProviderTokens",
        "HTTPStatus"
    ));
    assert!(has_span(
        "rpc.client",
        "test_service.v1.ProviderTokens",
        "OAuthToken"
    ));
    assert!(has_span(
        "rpc.client",
        "test_service.v1.ExecSession",
        "Exec"
    ));
    assert!(has_span(
        "rpc.server",
        "test_service.v1.ProviderTokens",
        "GetGoogleAccessToken"
    ));
    assert!(has_span(
        "rpc.server",
        "test_service.v1.ExecSession",
        "Exec"
    ));

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}
