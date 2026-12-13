use crate::{ServiceUrlVarErr, macro_env, service_url};

service_url! {
    /// Agent workspace repos: smart-HTTP clone/push of each agent's repo
    /// and the internal create/delete API, served by the agent harness
    /// under the `/agent-git` gateway prefix.
    pub struct AgentGitServiceUrl {
        local: "http://localhost:8101/agent-git",
        dev: "https://dev-gateway.macro.com/agent-git",
        prod: "https://gateway.macro.com/agent-git",
    }
}

service_url! {
    /// Sandbox-facing agent harness egress proxy URL.
    /// Override the local default when sandbox clients need a Docker-network
    /// address or a public tunnel rather than the host's loopback address.
    pub struct AgentHarnessEgressUrl {
        local: "http://localhost:8102",
        dev: "https://dev-gateway.macro.com/agent-harness-egress",
        prod: "https://gateway.macro.com/agent-harness-egress",
    }
}

service_url! {
    /// Agent harness service API URL. Serves the agent-session control
    /// routes, which run in the process that owns the live sessions.
    pub struct AgentHarnessServiceUrl {
        local: "http://localhost:8101",
        dev: "https://dev-gateway.macro.com/agent-harness",
        prod: "https://gateway.macro.com/agent-harness",
    }
}

service_url! {
    /// AI editing worker API URL.
    pub struct AiEditingWorkerUrl {
        local: "http://localhost:8933",
        dev: "https://ai-editing-worker-dev.macroverse.workers.dev",
        prod: "https://ai-editing-worker.macroverse.workers.dev",
    }
}

service_url! {
    /// Public API gateway origin: every service's API under its path
    /// prefix (`/auth`, `/dss`, `/cognition`, `/agent-harness`, ...), as
    /// clients off Macro's network reach them. Locally this is the stack's
    /// proxy, which mirrors the gateway's prefixes.
    pub struct ApiGatewayUrl {
        local: "https://localhost:8090",
        dev: "https://dev-gateway.macro.com",
        prod: "https://gateway.macro.com",
    }
}

service_url! {
    /// Main app URL.
    pub struct AppServiceUrl {
        local: "http://localhost:3000",
        dev: "https://dev.macro.com",
        prod: "https://macro.com",
    }
}

service_url! {
    /// Authentication service API URL.
    pub struct AuthServiceUrl {
        local: "http://localhost:8080",
        dev: "https://dev-gateway.macro.com/auth",
        prod: "https://gateway.macro.com/auth",
    }
}

service_url! {
    /// The authentication service's internal gRPC API
    /// (`authentication_service_rpc`): mTLS, reached inside the VPC through
    /// an internal load balancer that passes TLS through.
    pub struct AuthServiceRpcUrl {
        local: "https://localhost:8445",
        dev: "https://auth-rpc.dev.internal.macro.com:8445",
        prod: "https://auth-rpc.internal.macro.com:8445",
    }
}

service_url! {
    /// The identity the authentication service's internal gRPC certificate
    /// names (its URI SAN, issued by the environment's internal CA): what a
    /// caller checks instead of [`AuthServiceRpcUrl`]'s host.
    pub struct AuthServiceRpcIdentity {
        local: "spiffe://macro.com/local/authentication-service",
        dev: "spiffe://macro.com/dev/authentication-service",
        prod: "spiffe://macro.com/prd/authentication-service",
    }
}

service_url! {
    /// Calendar service API URL. The calendar write authority once
    /// `calendar_service` owns provider mutations; its API is mounted at
    /// the root and under the `/calendar` gateway prefix.
    pub struct CalendarServiceUrl {
        local: "http://localhost:8088",
        dev: "https://dev-gateway.macro.com/calendar",
        prod: "https://gateway.macro.com/calendar",
    }
}

service_url! {
    /// CapSolver's task API, which the agent harness's CAPTCHA gateway
    /// calls. CapSolver's host in every environment; override it to run
    /// against `crates/testing/capsolver_emulator`.
    pub struct CapsolverApiUrl {
        local: "https://api.capsolver.com",
        dev: "https://api.capsolver.com",
        prod: "https://api.capsolver.com",
    }
}

service_url! {
    /// flagPig (`tooling/flagpig`): the local stack's feature-flag server,
    /// read with `FEATURE_FLAGS_SOURCE=flagpig`. Only local stacks run one;
    /// its host port by default, `OVERRIDE_FLAG_PIG_URL` in-network.
    #[derive(Clone, Debug)]
    pub struct FlagPigUrl {
        local: "http://localhost:8486",
        dev: "http://localhost:8486",
        prod: "http://localhost:8486",
    }
}

service_url! {
    /// The code execution service's internal gRPC API (`code_execution_rpc`):
    /// mTLS, reached inside the VPC through an internal load balancer that
    /// passes TLS through. Only the agent harness calls it.
    pub struct CodeExecutionServiceRpcUrl {
        local: "https://localhost:8449",
        dev: "https://code-execution-rpc.dev.internal.macro.com:8449",
        prod: "https://code-execution-rpc.internal.macro.com:8449",
    }
}

service_url! {
    /// PostHog's US ingestion origin: where services read feature flags
    /// (with `FEATURE_FLAGS_SOURCE=posthog`, the default) and send analytics
    /// events. PostHog's host in every environment.
    #[derive(Clone, Debug)]
    pub struct PosthogUrl {
        local: "https://us.i.posthog.com",
        dev: "https://us.i.posthog.com",
        prod: "https://us.i.posthog.com",
    }
}

service_url! {
    /// The identity the code execution service's internal gRPC certificate
    /// names (its URI SAN, issued by the environment's internal CA): what a
    /// caller checks instead of [`CodeExecutionServiceRpcUrl`]'s host.
    pub struct CodeExecutionServiceRpcIdentity {
        local: "spiffe://macro.com/local/code-execution-service",
        dev: "spiffe://macro.com/dev/code-execution-service",
        prod: "spiffe://macro.com/prd/code-execution-service",
    }
}

service_url! {
    /// Public integration callback base, preserving registered OAuth redirect URIs.
    pub struct CognitionPublicUrl {
        local: "http://localhost:8101/cognition",
        dev: "https://document-cognition-dev.macro.com",
        prod: "https://document-cognition.macro.com",
    }
}

service_url! {
    /// The connector service's OAuth issuer: its public origin, where the
    /// browser authorizes. Compared exactly, so no trailing slash.
    pub struct ConnectorIssuerUrl {
        local: "http://localhost:18080",
        dev: "https://connect.dev.macro.com",
        prod: "https://connect.macro.com",
    }
}

service_url! {
    /// The connector service's private API (PAR, token, Grant Management,
    /// the proxy), where Macro reads its OAuth metadata.
    pub struct ConnectorApiUrl {
        local: "http://localhost:8080",
        dev: "https://api.connect.dev.macro.com",
        prod: "https://api.connect.macro.com",
    }
}

service_url! {
    /// Connection gateway HTTP API URL.
    pub struct ConnectionGatewayUrl {
        local: "http://localhost:8082",
        dev: "https://dev-gateway.macro.com/connection-gateway",
        prod: "https://gateway.macro.com/connection-gateway",
    }
}

service_url! {
    /// Connection gateway WebSocket URL.
    pub struct ConnectionGatewayWebsocketUrl {
        local: "ws://localhost:8082",
        dev: "wss://dev-gateway.macro.com/connection-gateway",
        prod: "wss://gateway.macro.com/connection-gateway",
    }
}

service_url! {
    /// Contacts service API URL.
    pub struct ContactsServiceUrl {
        local: "http://localhost:8083",
        dev: "https://dev-gateway.macro.com/contacts",
        prod: "https://gateway.macro.com/contacts",
    }
}

service_url! {
    /// Convert service API URL.
    pub struct ConvertServiceUrl {
        local: "http://localhost:8080",
        dev: "https://dev-gateway.macro.com/convert",
        prod: "https://gateway.macro.com/convert",
    }
}

service_url! {
    /// deadsimple.email's REST API, the temporary host of agent mailboxes.
    /// The provider's host in every environment; override it to run against
    /// the `agent_mailbox` crate's fake vendor.
    pub struct DeadSimpleApiUrl {
        local: "https://api.deadsimple.email",
        dev: "https://api.deadsimple.email",
        prod: "https://api.deadsimple.email",
    }
}

service_url! {
    /// Document cognition service API URL.
    pub struct DocumentCognitionServiceUrl {
        local: "http://localhost:8101/cognition",
        dev: "https://dev-gateway.macro.com/cognition",
        prod: "https://gateway.macro.com/cognition",
    }
}

service_url! {
    /// Document storage service API URL.
    pub struct DocumentStorageServiceUrl {
        local: "http://localhost:8086",
        dev: "https://dev-gateway.macro.com/dss",
        prod: "https://gateway.macro.com/dss",
    }
}

service_url! {
    /// Event stream service API URL: the live event streams. Deployed, the
    /// gateway routes `/dss/events/*` here, so it shares the document storage
    /// service's gateway path.
    pub struct EventStreamServiceUrl {
        local: "http://localhost:8113",
        dev: "https://dev-gateway.macro.com/dss",
        prod: "https://gateway.macro.com/dss",
    }
}

service_url! {
    /// The document storage service's internal gRPC API
    /// (`document_storage_rpc`): mTLS, reached inside the VPC through an
    /// internal load balancer that passes TLS through.
    pub struct DocumentStorageServiceRpcUrl {
        local: "https://localhost:8447",
        dev: "https://dss-rpc.dev.internal.macro.com:8447",
        prod: "https://dss-rpc.internal.macro.com:8447",
    }
}

service_url! {
    /// The identity the document storage service's internal gRPC certificate
    /// names (its URI SAN, issued by the environment's internal CA): what a
    /// caller checks instead of [`DocumentStorageServiceRpcUrl`]'s host.
    pub struct DocumentStorageServiceRpcIdentity {
        local: "spiffe://macro.com/local/document-storage-service",
        dev: "spiffe://macro.com/dev/document-storage-service",
        prod: "spiffe://macro.com/prd/document-storage-service",
    }
}

service_url! {
    /// Email service API URL.
    pub struct EmailServiceUrl {
        local: "http://localhost:8087",
        dev: "https://dev-gateway.macro.com/email",
        prod: "https://gateway.macro.com/email",
    }
}

service_url! {
    /// The email service's internal gRPC API (`email_service_rpc`): mTLS,
    /// reached inside the VPC through an internal load balancer that passes
    /// TLS through.
    pub struct EmailServiceRpcUrl {
        local: "https://localhost:8448",
        dev: "https://email-rpc.dev.internal.macro.com:8448",
        prod: "https://email-rpc.internal.macro.com:8448",
    }
}

service_url! {
    /// The identity the email service's internal gRPC certificate names (its
    /// URI SAN, issued by the environment's internal CA): what a caller
    /// checks instead of [`EmailServiceRpcUrl`]'s host.
    pub struct EmailServiceRpcIdentity {
        local: "spiffe://macro.com/local/email-service",
        dev: "spiffe://macro.com/dev/email-service",
        prod: "spiffe://macro.com/prd/email-service",
    }
}

service_url! {
    /// Gmail REST API base. Google's host in every environment; override it
    /// to run against `crates/testing/gmail_emulator`.
    pub struct GmailApiUrl {
        local: "https://www.googleapis.com/gmail/v1",
        dev: "https://www.googleapis.com/gmail/v1",
        prod: "https://www.googleapis.com/gmail/v1",
    }
}

service_url! {
    /// Google Calendar REST API base. Google's host in every environment;
    /// override it to run against `crates/testing/gmail_emulator`.
    pub struct GoogleCalendarApiUrl {
        local: "https://www.googleapis.com/calendar/v3",
        dev: "https://www.googleapis.com/calendar/v3",
        prod: "https://www.googleapis.com/calendar/v3",
    }
}

service_url! {
    /// Gemini API host, where the agent's model router sends GenerateContent
    /// requests. Google's host in every environment; override it to run
    /// against `crates/testing/model_emulator`.
    pub struct GoogleGenerativeAiApiUrl {
        local: "https://generativelanguage.googleapis.com",
        dev: "https://generativelanguage.googleapis.com",
        prod: "https://generativelanguage.googleapis.com",
    }
}

service_url! {
    /// Google's OAuth authorization endpoint, where a browser goes to sign in
    /// and consent. Google's host in every environment; override it to run
    /// against `crates/testing/gmail_emulator`. The override is opened by a browser,
    /// so it names an address the browser reaches, not an in-network one.
    pub struct GoogleOauthAuthorizationUrl {
        local: "https://accounts.google.com/o/oauth2/v2/auth",
        dev: "https://accounts.google.com/o/oauth2/v2/auth",
        prod: "https://accounts.google.com/o/oauth2/v2/auth",
    }
}

service_url! {
    /// Google's public keys for verifying Gmail push tokens. Google's host in
    /// every environment; override it to run against `crates/testing/gmail_emulator`.
    pub struct GoogleOauthCertsUrl {
        local: "https://www.googleapis.com/oauth2/v3/certs",
        dev: "https://www.googleapis.com/oauth2/v3/certs",
        prod: "https://www.googleapis.com/oauth2/v3/certs",
    }
}

service_url! {
    /// Google's OAuth token revocation endpoint. Google's host in every
    /// environment; override it to run against `crates/testing/gmail_emulator`.
    pub struct GoogleOauthRevokeUrl {
        local: "https://oauth2.googleapis.com/revoke",
        dev: "https://oauth2.googleapis.com/revoke",
        prod: "https://oauth2.googleapis.com/revoke",
    }
}

service_url! {
    /// Google's endpoint that reports which scopes an access token carries.
    /// Google's host in every environment; override it to run against
    /// `crates/testing/gmail_emulator`.
    pub struct GoogleOauthTokenInfoUrl {
        local: "https://www.googleapis.com/oauth2/v3/tokeninfo",
        dev: "https://www.googleapis.com/oauth2/v3/tokeninfo",
        prod: "https://www.googleapis.com/oauth2/v3/tokeninfo",
    }
}

service_url! {
    /// Google's OAuth token endpoint: authorization code exchange and token
    /// refresh. Google's host in every environment; override it to run
    /// against `crates/testing/gmail_emulator`.
    pub struct GoogleOauthTokenUrl {
        local: "https://oauth2.googleapis.com/token",
        dev: "https://oauth2.googleapis.com/token",
        prod: "https://oauth2.googleapis.com/token",
    }
}

service_url! {
    /// Google People API base. Google's host in every environment; override
    /// it to run against `crates/testing/gmail_emulator`.
    pub struct GooglePeopleApiUrl {
        local: "https://people.googleapis.com/v1",
        dev: "https://people.googleapis.com/v1",
        prod: "https://people.googleapis.com/v1",
    }
}

service_url! {
    /// Image proxy service API URL.
    pub struct ImageProxyServiceUrl {
        local: "http://localhost:8097",
        dev: "https://dev-gateway.macro.com/image-proxy",
        prod: "https://gateway.macro.com/image-proxy",
    }
}

service_url! {
    /// Lexical conversion service API URL.
    pub struct LexicalServiceUrl {
        local: "http://localhost:8096",
        dev: "https://dev-gateway.macro.com/lexical",
        prod: "https://gateway.macro.com/lexical",
    }
}

service_url! {
    /// ChatGPT MCP server base URL (a Cloudflare Worker). Append `/mcp` for
    /// its transport endpoint, which is also its RFC 8707 resource: the
    /// `McpPublicUrl` broker issues it Macro API tokens.
    pub struct McpChatgptServiceUrl {
        local: "http://localhost:8103",
        dev: "https://mcp-chatgpt-worker-dev.macroverse.workers.dev",
        prod: "https://mcp-chatgpt-worker.macroverse.workers.dev",
    }
}

service_url! {
    /// Public MCP OAuth issuer and callback base, distinct from gateway transport routing.
    pub struct McpPublicUrl {
        local: "http://localhost:8101",
        dev: "https://mcp-server-dev.macro.com",
        prod: "https://mcp-server.macro.com",
    }
}

service_url! {
    /// Macro MCP service base URL. Append `/mcp` for its transport endpoint.
    pub struct McpServiceUrl {
        local: "http://localhost:8101",
        dev: "https://dev-gateway.macro.com/mcp",
        prod: "https://gateway.macro.com/mcp",
    }
}

service_url! {
    /// Microsoft Graph v1.0 API root. Microsoft's host in every environment;
    /// override it to run against `crates/testing/outlook_emulator`.
    pub struct MicrosoftGraphUrl {
        local: "https://graph.microsoft.com/v1.0/",
        dev: "https://graph.microsoft.com/v1.0/",
        prod: "https://graph.microsoft.com/v1.0/",
    }
}

service_url! {
    /// The Microsoft identity platform's host, for the pages a browser
    /// opens: sign-in and consent, and admin consent. Microsoft's host in
    /// every environment; override it to run against
    /// `crates/testing/outlook_emulator`. The override names an address the browser
    /// reaches, not an in-network one.
    pub struct MicrosoftLoginPageUrl {
        local: "https://login.microsoftonline.com/",
        dev: "https://login.microsoftonline.com/",
        prod: "https://login.microsoftonline.com/",
    }
}

service_url! {
    /// The Microsoft identity platform's host, for the calls a service
    /// makes: code exchange, token refresh, the OpenID discovery document
    /// and its signing keys. Microsoft's host in every environment; override
    /// it to run against `crates/testing/outlook_emulator`.
    pub struct MicrosoftLoginUrl {
        local: "https://login.microsoftonline.com/",
        dev: "https://login.microsoftonline.com/",
        prod: "https://login.microsoftonline.com/",
    }
}

service_url! {
    /// Notification service API URL.
    pub struct NotificationServiceUrl {
        local: "http://localhost:8089",
        dev: "https://dev-gateway.macro.com/notification",
        prod: "https://gateway.macro.com/notification",
    }
}

service_url! {
    /// The bucket a Macro computer downloads teammate runtime bundles from,
    /// as the presigned URLs the control plane hands it name it: below this
    /// origin, `agent-runtime-bundles/<version>/runtime.tar.zst`. Dev and
    /// prod read `TEAMMATE_RUNTIME_BUCKET` (`macro-nix-cache`, us-east-1),
    /// which the S3 client presigns virtual-hosted style.
    ///
    /// The only service URL a computer is allowed to fetch over plain
    /// `http`, and only locally: LocalStack, path-style, so the bucket is
    /// the path. `local` is LocalStack's host port; in-network callers and
    /// Docker computers get `OVERRIDE_TEAMMATE_RUNTIME_BUCKET_URL` from
    /// `xtask_local`. Not in the hand-copied tables: only Rust reads it.
    pub struct TeammateRuntimeBucketUrl {
        local: "http://localhost:4566/local-teammate-runtime",
        dev: "https://macro-nix-cache.s3.us-east-1.amazonaws.com",
        prod: "https://macro-nix-cache.s3.us-east-1.amazonaws.com",
    }
}

service_url! {
    /// Control and internal MCP surface of the live preview service.
    pub struct PreviewGatewayUrl {
        local: "http://localhost:8101/preview",
        dev: "https://dev-gateway.macro.com/preview",
        prod: "https://gateway.macro.com/preview",
    }
}

service_url! {
    /// Scheduled action service API URL.
    pub struct ScheduledActionServiceUrl {
        local: "http://localhost:8101/scheduled-action",
        dev: "https://dev-gateway.macro.com/scheduled-action",
        prod: "https://gateway.macro.com/scheduled-action",
    }
}

service_url! {
    /// Search processing service API URL.
    pub struct SearchProcessingServiceUrl {
        local: "http://localhost:8092",
        dev: "https://dev-gateway.macro.com/search-processing",
        prod: "https://gateway.macro.com/search-processing",
    }
}

service_url! {
    /// The search processing service's internal gRPC API
    /// (`search_processing_rpc`): mTLS, reached inside the VPC through an
    /// internal load balancer that passes TLS through.
    pub struct SearchProcessingServiceRpcUrl {
        local: "https://localhost:8446",
        dev: "https://search-processing-rpc.dev.internal.macro.com:8446",
        prod: "https://search-processing-rpc.internal.macro.com:8446",
    }
}

service_url! {
    /// The identity the search processing service's internal gRPC certificate
    /// names (its URI SAN, issued by the environment's internal CA): what a
    /// caller checks instead of [`SearchProcessingServiceRpcUrl`]'s host.
    pub struct SearchProcessingServiceRpcIdentity {
        local: "spiffe://macro.com/local/search-processing-service",
        dev: "spiffe://macro.com/dev/search-processing-service",
        prod: "spiffe://macro.com/prd/search-processing-service",
    }
}

service_url! {
    /// Browser-facing static file base that file links are stamped with.
    /// `StaticFileServiceUrl` is the address services call; on a local
    /// stack the two differ, since containers reach the service
    /// in-network while browsers go through the frontend proxy.
    pub struct StaticFilePublicUrl {
        local: "http://localhost:8100",
        dev: "https://static-file-service-dev.macro.com",
        prod: "https://static-file-service.macro.com",
    }
}

service_url! {
    /// The documents CDN (the link-sharing stack's CloudFront alias), one of
    /// the hosts code mode's SDK reaches. The agent harness and the code
    /// execution service both compute their SDK hosts from it, so they agree
    /// in every environment. A local stack points it at its own storage
    /// through `OVERRIDE_DOCUMENT_CONTENT_PUBLIC_URL`.
    pub struct DocumentContentPublicUrl {
        local: "http://localhost:3000/local-storage/doc-storage",
        dev: "https://location-dev.macro.com",
        prod: "https://location.macro.com",
    }
}

service_url! {
    /// Nango Cloud's API origin (connect sessions, connections, the proxy and
    /// agent sessions), read by the connectors' Nango source. Nango's host in
    /// every environment; unit tests point a client at a wiremock server
    /// directly.
    pub struct NangoApiUrl {
        local: "https://api.nango.dev",
        dev: "https://api.nango.dev",
        prod: "https://api.nango.dev",
    }
}

service_url! {
    /// Composio's API origin (connect links, connected accounts, the proxy
    /// and tool router sessions under `/api/v3.1`), read by the connectors'
    /// Composio source. Composio's host in every environment; unit tests
    /// point a client at a wiremock server directly, and
    /// `OVERRIDE_COMPOSIO_API_URL` points a process at a mock.
    pub struct ComposioApiUrl {
        local: "https://backend.composio.dev",
        dev: "https://backend.composio.dev",
        prod: "https://backend.composio.dev",
    }
}

service_url! {
    /// Static file service/CDN URL.
    pub struct StaticFileServiceUrl {
        local: "http://localhost:8100",
        dev: "https://static-file-service-dev.macro.com",
        prod: "https://static-file-service.macro.com",
    }
}

service_url! {
    /// Sync service API URL.
    pub struct SyncServiceUrl {
        local: "http://localhost:8787",
        dev: "https://sync-service-dev3.macroverse.workers.dev",
        prod: "https://sync-service-prod2.macroverse.workers.dev",
    }
}

service_url! {
    /// OTLP/HTTP intake base for telemetry from outside Macro's network
    /// (Macro computers, desktop): the analytics proxy, which adds the
    /// Datadog key. Append `/v1/traces`. Locally, the OTLP collector.
    pub struct TelemetryIntakeUrl {
        local: "http://localhost:4318",
        dev: "https://macro-prox-dev.macroverse.workers.dev/i/otlp",
        prod: "https://macro-prox-prod.macroverse.workers.dev/i/otlp",
    }
}

service_url! {
    /// TypeSafe API base, which serves the Jev decision models. TypeSafe's
    /// host in every environment; override it to run against the model
    /// stand-in of `crates/testing/email_e2e`, or a local stack's. Read by
    /// `email_focus_worker`, `agent_harness_service` and `agent_tools`'s memory
    /// privacy judge; the other services still use `jev_classifier`'s own constant.
    pub struct TypesafeApiUrl {
        local: "https://api.typesafe.ai",
        dev: "https://api.typesafe.ai",
        prod: "https://api.typesafe.ai",
    }
}

service_url! {
    /// Link unfurl service API URL.
    pub struct UnfurlServiceUrl {
        local: "http://localhost:8095",
        dev: "https://dev-gateway.macro.com/unfurl",
        prod: "https://gateway.macro.com/unfurl",
    }
}

/// Common service URLs used by Macro services.
pub struct ServiceUrls {
    /// Main app URL.
    pub app_service_url: AppServiceUrl,
    /// Authentication service API URL.
    pub auth_service_url: AuthServiceUrl,
    /// Document storage service API URL.
    pub document_storage_service_url: DocumentStorageServiceUrl,
    /// Convert service API URL.
    pub convert_service_url: ConvertServiceUrl,
    /// Search processing service API URL.
    pub search_processing_service_url: SearchProcessingServiceUrl,
    /// Connection gateway HTTP API URL.
    pub connection_gateway_url: ConnectionGatewayUrl,
    /// Connection gateway WebSocket URL.
    pub connection_gateway_websocket_url: ConnectionGatewayWebsocketUrl,
    /// Document cognition service API URL.
    pub document_cognition_service_url: DocumentCognitionServiceUrl,
    /// Notification service API URL.
    pub notification_service_url: NotificationServiceUrl,
    /// Static file service/CDN URL.
    pub static_file_service_url: StaticFileServiceUrl,
    /// Browser-facing static file base that file links are stamped with.
    pub static_file_public_url: StaticFilePublicUrl,
    /// Agent harness service API URL. Serves the agent-session control
    pub agent_harness_service_url: AgentHarnessServiceUrl,
    /// Scheduled action service API URL.
    pub scheduled_action_service_url: ScheduledActionServiceUrl,
    /// Sandbox-facing agent harness egress proxy URL.
    pub agent_harness_egress_url: AgentHarnessEgressUrl,
    /// OTLP/HTTP intake for telemetry from outside the service network.
    pub telemetry_intake_url: TelemetryIntakeUrl,
    /// Macro MCP service base URL. Append `/mcp` for its transport endpoint.
    pub mcp_service_url: McpServiceUrl,
    /// Public MCP OAuth issuer and callback base, distinct from gateway transport routing.
    pub mcp_public_url: McpPublicUrl,
    /// ChatGPT MCP server base URL (a Cloudflare Worker). Append `/mcp` for
    /// its transport endpoint, which is also its RFC 8707 resource: the
    /// `McpPublicUrl` broker issues it Macro API tokens.
    pub mcp_chatgpt_service_url: McpChatgptServiceUrl,
    /// Public integration callback base, preserving registered OAuth redirect URIs.
    pub cognition_public_url: CognitionPublicUrl,
    /// The connector service's OAuth issuer.
    pub connector_issuer_url: ConnectorIssuerUrl,
    /// The connector service's private API.
    pub connector_api_url: ConnectorApiUrl,
    /// Link unfurl service API URL.
    pub unfurl_service_url: UnfurlServiceUrl,
    /// Contacts service API URL.
    pub contacts_service_url: ContactsServiceUrl,
    /// Email service API URL.
    pub email_service_url: EmailServiceUrl,
    /// Calendar service API URL. The calendar write authority once
    pub calendar_service_url: CalendarServiceUrl,
    /// Image proxy service API URL.
    pub image_proxy_service_url: ImageProxyServiceUrl,
    /// Lexical conversion service API URL.
    pub lexical_service_url: LexicalServiceUrl,
    /// Sync service API URL.
    pub sync_service_url: SyncServiceUrl,
    /// AI editing worker API URL.
    pub ai_editing_worker_url: AiEditingWorkerUrl,
}

impl ServiceUrls {
    /// Create a new instance of [`Self`] with all service URLs resolved for the current macro environment.
    pub fn new() -> Result<Self, ServiceUrlVarErr> {
        Self::new_for_environment(macro_env::Environment::new_or_prod())
    }

    /// Create a new instance of [`Self`] with all service URLs resolved for the current macro environment, panicking if an override env var is set but cannot be read.
    pub fn unwrap_new() -> Self {
        Self::new().expect("Failed to resolve service URL collection for ServiceUrls")
    }

    /// Create a new instance of [`Self`] with all service URLs resolved for a specific environment.
    pub fn new_for_environment(
        environment: macro_env::Environment,
    ) -> Result<Self, ServiceUrlVarErr> {
        Ok(Self {
            app_service_url: AppServiceUrl::new_for_environment(environment)?,
            auth_service_url: AuthServiceUrl::new_for_environment(environment)?,
            document_storage_service_url: DocumentStorageServiceUrl::new_for_environment(
                environment,
            )?,
            convert_service_url: ConvertServiceUrl::new_for_environment(environment)?,
            search_processing_service_url: SearchProcessingServiceUrl::new_for_environment(
                environment,
            )?,
            connection_gateway_url: ConnectionGatewayUrl::new_for_environment(environment)?,
            connection_gateway_websocket_url: ConnectionGatewayWebsocketUrl::new_for_environment(
                environment,
            )?,
            document_cognition_service_url: DocumentCognitionServiceUrl::new_for_environment(
                environment,
            )?,
            notification_service_url: NotificationServiceUrl::new_for_environment(environment)?,
            static_file_service_url: StaticFileServiceUrl::new_for_environment(environment)?,
            static_file_public_url: StaticFilePublicUrl::new_for_environment(environment)?,
            agent_harness_service_url: AgentHarnessServiceUrl::new_for_environment(environment)?,
            scheduled_action_service_url: ScheduledActionServiceUrl::new_for_environment(
                environment,
            )?,
            agent_harness_egress_url: AgentHarnessEgressUrl::new_for_environment(environment)?,
            telemetry_intake_url: TelemetryIntakeUrl::new_for_environment(environment)?,
            mcp_service_url: McpServiceUrl::new_for_environment(environment)?,
            mcp_public_url: McpPublicUrl::new_for_environment(environment)?,
            mcp_chatgpt_service_url: McpChatgptServiceUrl::new_for_environment(environment)?,
            cognition_public_url: CognitionPublicUrl::new_for_environment(environment)?,
            connector_issuer_url: ConnectorIssuerUrl::new_for_environment(environment)?,
            connector_api_url: ConnectorApiUrl::new_for_environment(environment)?,
            unfurl_service_url: UnfurlServiceUrl::new_for_environment(environment)?,
            contacts_service_url: ContactsServiceUrl::new_for_environment(environment)?,
            email_service_url: EmailServiceUrl::new_for_environment(environment)?,
            calendar_service_url: CalendarServiceUrl::new_for_environment(environment)?,
            image_proxy_service_url: ImageProxyServiceUrl::new_for_environment(environment)?,
            lexical_service_url: LexicalServiceUrl::new_for_environment(environment)?,
            sync_service_url: SyncServiceUrl::new_for_environment(environment)?,
            ai_editing_worker_url: AiEditingWorkerUrl::new_for_environment(environment)?,
        })
    }

    /// Every URL in the collection, in field order.
    pub fn urls(&self) -> Vec<&str> {
        vec![
            self.app_service_url.as_ref(),
            self.auth_service_url.as_ref(),
            self.document_storage_service_url.as_ref(),
            self.convert_service_url.as_ref(),
            self.search_processing_service_url.as_ref(),
            self.connection_gateway_url.as_ref(),
            self.connection_gateway_websocket_url.as_ref(),
            self.document_cognition_service_url.as_ref(),
            self.notification_service_url.as_ref(),
            self.static_file_service_url.as_ref(),
            self.static_file_public_url.as_ref(),
            self.agent_harness_service_url.as_ref(),
            self.scheduled_action_service_url.as_ref(),
            self.agent_harness_egress_url.as_ref(),
            self.telemetry_intake_url.as_ref(),
            self.mcp_service_url.as_ref(),
            self.mcp_public_url.as_ref(),
            self.mcp_chatgpt_service_url.as_ref(),
            self.cognition_public_url.as_ref(),
            self.connector_issuer_url.as_ref(),
            self.connector_api_url.as_ref(),
            self.unfurl_service_url.as_ref(),
            self.contacts_service_url.as_ref(),
            self.email_service_url.as_ref(),
            self.calendar_service_url.as_ref(),
            self.image_proxy_service_url.as_ref(),
            self.lexical_service_url.as_ref(),
            self.sync_service_url.as_ref(),
            self.ai_editing_worker_url.as_ref(),
        ]
    }

    /// Create a new instance of [`Self`] with all service URLs set to environment defaults without checking overrides.
    pub const fn default_for_environment(environment: macro_env::Environment) -> Self {
        Self {
            app_service_url: AppServiceUrl::default_for_environment(environment),
            auth_service_url: AuthServiceUrl::default_for_environment(environment),
            document_storage_service_url: DocumentStorageServiceUrl::default_for_environment(
                environment,
            ),
            convert_service_url: ConvertServiceUrl::default_for_environment(environment),
            search_processing_service_url: SearchProcessingServiceUrl::default_for_environment(
                environment,
            ),
            connection_gateway_url: ConnectionGatewayUrl::default_for_environment(environment),
            connection_gateway_websocket_url:
                ConnectionGatewayWebsocketUrl::default_for_environment(environment),
            document_cognition_service_url: DocumentCognitionServiceUrl::default_for_environment(
                environment,
            ),
            notification_service_url: NotificationServiceUrl::default_for_environment(environment),
            static_file_service_url: StaticFileServiceUrl::default_for_environment(environment),
            static_file_public_url: StaticFilePublicUrl::default_for_environment(environment),
            agent_harness_service_url: AgentHarnessServiceUrl::default_for_environment(environment),
            scheduled_action_service_url: ScheduledActionServiceUrl::default_for_environment(
                environment,
            ),
            agent_harness_egress_url: AgentHarnessEgressUrl::default_for_environment(environment),
            telemetry_intake_url: TelemetryIntakeUrl::default_for_environment(environment),
            mcp_service_url: McpServiceUrl::default_for_environment(environment),
            mcp_public_url: McpPublicUrl::default_for_environment(environment),
            mcp_chatgpt_service_url: McpChatgptServiceUrl::default_for_environment(environment),
            cognition_public_url: CognitionPublicUrl::default_for_environment(environment),
            connector_issuer_url: ConnectorIssuerUrl::default_for_environment(environment),
            connector_api_url: ConnectorApiUrl::default_for_environment(environment),
            unfurl_service_url: UnfurlServiceUrl::default_for_environment(environment),
            contacts_service_url: ContactsServiceUrl::default_for_environment(environment),
            email_service_url: EmailServiceUrl::default_for_environment(environment),
            calendar_service_url: CalendarServiceUrl::default_for_environment(environment),
            image_proxy_service_url: ImageProxyServiceUrl::default_for_environment(environment),
            lexical_service_url: LexicalServiceUrl::default_for_environment(environment),
            sync_service_url: SyncServiceUrl::default_for_environment(environment),
            ai_editing_worker_url: AiEditingWorkerUrl::default_for_environment(environment),
        }
    }
}

service_url! {
    /// Base for the anonymous Thunderbird mail provider settings directory.
    pub struct ThunderbirdAutoconfigUrl {
        local: "https://autoconfig.thunderbird.net/v1.1/",
        dev: "https://autoconfig.thunderbird.net/v1.1/",
        prod: "https://autoconfig.thunderbird.net/v1.1/",
    }
}

service_url! {
    /// The artifact content domain. Each artifact's page is served from
    /// `<document id>.<this host>` and Macro's frame document from
    /// `frame.<this host>`, by the document storage service. It sits in the
    /// preview gateway's zone, a registrable domain outside macro.com, because
    /// the pages run code their viewers did not write.
    pub struct ArtifactContentUrl {
        local: "http://artifacts.localhost:8086",
        dev: "https://artifacts.dev.macro-agent-gateway.com",
        prod: "https://artifacts.macro-agent-gateway.com",
    }
}
