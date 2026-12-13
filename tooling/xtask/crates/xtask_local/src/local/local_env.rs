//! The typed, code-owned local-stack environment — the replacement for the
//! checked-in `infra/local/defaults.env`.
//!
//! Every value here is deterministic and local-only — docker-network hostnames,
//! LocalStack dummy creds, fixed queue/bucket names, the fixed FusionAuth
//! kickstart identity, and per-instance internal secrets. Anything that needs a
//! *real* secret or a real integration (Gmail, Stripe, …) comes from Doppler or
//! `--env-file`; [`BootStubEnv`] only supplies placeholder fallbacks so a
//! `--no-doppler` stack's config loaders don't crash at startup.
//!
//! [`LocalEnv::for_instance`] builds the struct. Two boundaries flatten it to
//! env maps: [`LocalEnv::to_env`] (authoritative, layered above Doppler) and
//! [`LocalEnv::boot_stub_env`] (fallback, layered below Doppler). Grouping makes
//! additions land in a named, testable place instead of a free-form dotenv file
//! that quietly rots.

use std::collections::BTreeMap;

use anyhow::Result;

use super::instance::{Instance, Port};
use super::{Mode, frontend, identity, proxy, resources};

/// Issuer of the local Passwords service JWTs that OpenBao team roles trust.
pub const PASSWORDS_JWT_ISSUER: &str = "macro-local-passwords";

/// The public hostnames `--with-cf-tunnel` minted for this run.
///
/// Both exist for the same reason: an agent that is not on this machine — a
/// `@cursor` session on cursor.com — can reach neither the compose network nor
/// localhost, so anything it must dial needs a public name instead.
#[derive(Clone, Copy, Default)]
pub struct Tunnels<'a> {
    /// Origin replacing the in-network egress address in the MCP servers the
    /// harness hands that agent.
    pub egress: Option<&'a str>,
    /// Quick-tunnel hostname fronting the preview gateway's SSH listener, so a
    /// shared dev server can be tunnelled in from off-machine.
    pub preview_ssh: Option<&'a str>,
}

/// The full local environment for one instance.
pub struct LocalEnv {
    environment: &'static str,
    project_name: String,
    /// Legacy localhost fallback port. `FRONTEND_ORIGIN` is authoritative for
    /// browser redirects and points at the HTTPS proxy in both serving modes.
    frontend_port: u16,
    external_egress_url: String,
    preview_ssh_proxy_host: Option<String>,
    preview_ssh_port: u16,
    preview_https_port: u16,
    /// Browser-facing origin for post-login redirects and Pipedream CORS.
    /// Both attached and headless frontends are exposed through HTTPS.
    frontend_origin: String,
    /// Browser-facing route to document cognition's MCP OAuth callback.
    mcp_client_public_url: String,
    /// Browser-facing base the static file service stamps into permalinks
    /// and the agent harness recognizes in them, as
    /// `OVERRIDE_STATIC_FILE_PUBLIC_URL`. Callers reach the service itself
    /// in-network through `OVERRIDE_STATIC_FILE_SERVICE_URL`. Without this
    /// a named instance mints `http://localhost:8100/file/...`, the
    /// single-instance CDN port, which nothing on a named instance serves;
    /// the proxy's `/static-file/*` block is what does.
    static_file_public_url: String,
    infra: InfraEnv,
    storage: StorageEnv,
    queues: QueueEnv,
    mail: MailEnv,
    agent_harness: AgentHarnessEnv,
    service_auth: ServiceAuthEnv,
    fusionauth: FusionAuthEnv,
    boot_stubs: BootStubEnv,
}

impl LocalEnv {
    /// Build the local env for `instance` in `Local` mode (dev sources its env
    /// from Doppler, not here).
    ///
    /// `tunnels` carries the run's public hostnames, when `--with-cf-tunnel`
    /// opened them: the egress one replaces the in-network egress address so
    /// the MCP servers the harness hands a Cursor cloud agent are reachable
    /// from outside the compose network, and the preview one lets that same
    /// agent reach this stack's SSH listener. Absent tunnels keep the
    /// in-network address and leave previews reachable on this machine only.
    pub fn for_instance(
        mode: Mode,
        instance: &Instance,
        static_frontend: bool,
        tunnels: Tunnels<'_>,
    ) -> Result<Self> {
        let name = instance.name();
        let frontend_port = if static_frontend {
            instance.port(Port::Proxy)
        } else {
            instance.port(Port::Frontend)
        };
        let public_origin = frontend::https_origin(instance)?;
        let frontend_origin = if static_frontend {
            proxy::url(instance)
        } else {
            public_origin.clone()
        };
        // Presigned file URLs are opened by a browser that may be on another
        // machine (a laptop on the tailnet), so they use this machine's name,
        // which the proxy certificate covers in both flavors, not localhost.
        let infra = InfraEnv::local(&public_origin);
        Ok(LocalEnv {
            // Both local flavors run against local infra (`local` env defaults).
            environment: mode.environment_var(),
            project_name: instance.project_name().to_string(),
            frontend_port,
            mcp_client_public_url: format!("{frontend_origin}/cognition"),
            static_file_public_url: format!("{public_origin}/static-file"),
            frontend_origin,
            external_egress_url: tunnels.egress.map(str::to_owned).unwrap_or_else(|| {
                format!(
                    "http://localhost:{}",
                    instance.port(Port::AgentHarnessEgress)
                )
            }),
            preview_ssh_proxy_host: tunnels.preview_ssh.map(str::to_owned),
            preview_ssh_port: instance.port(Port::PreviewSsh),
            preview_https_port: instance.port(Port::PreviewHttps),
            infra,
            storage: StorageEnv::local(),
            queues: QueueEnv::local(),
            mail: MailEnv::local(),
            agent_harness: AgentHarnessEnv::local(instance, tunnels.egress),
            service_auth: ServiceAuthEnv::for_instance(name),
            fusionauth: FusionAuthEnv::for_instance(instance),
            boot_stubs: BootStubEnv,
        })
    }

    /// Flatten to the env map services receive. The single struct→env boundary.
    pub fn to_env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ENVIRONMENT".into(), self.environment.into());
        // The services are debug builds: a request that goes deep (a mailbox's
        // first backfill, a Soup query) overflows a worker thread's default
        // stack and aborts the process.
        env.insert("RUST_MIN_STACK".into(), "67108864".into());
        env.insert("OPENBAO_ADDRESS".into(), "http://openbao:8200".into());
        env.insert("PASSWORDS_JWT_ISSUER".into(), PASSWORDS_JWT_ISSUER.into());
        // LocalStack's signing key, by alias: its key id changes every run.
        env.insert(
            "PASSWORDS_JWT_KMS_KEY_ID".into(),
            resources::PASSWORDS_JWT_KMS_ALIAS.into(),
        );
        env.insert("COMPOSE_PROJECT_NAME".into(), self.project_name.clone());
        env.insert("PORT".into(), "8080".into());
        env.insert("FRONTEND_PORT".into(), self.frontend_port.to_string());
        env.insert("FRONTEND_ORIGIN".into(), self.frontend_origin.clone());
        env.insert("APP_BASE_URL".into(), self.frontend_origin.clone());
        env.insert(
            "OVERRIDE_COGNITION_PUBLIC_URL".into(),
            self.mcp_client_public_url.clone(),
        );
        env.insert(
            "OVERRIDE_MCP_PUBLIC_URL".into(),
            self.mcp_client_public_url
                .trim_end_matches("/cognition")
                .to_owned()
                + "/mcp",
        );
        env.insert(
            "OVERRIDE_STATIC_FILE_PUBLIC_URL".into(),
            self.static_file_public_url.clone(),
        );
        // Pipedream's hosted Connect UI refuses to be opened from an origin
        // outside this list, and document_cognition's own local default only
        // names port 3000 - a named instance's frontend lives on a derived
        // port, so connecting an app there would fail at the consent popup.
        env.insert(
            "PIPEDREAM_ALLOWED_ORIGINS".into(),
            self.frontend_origin.clone(),
        );
        // Calendar ingestion/sync ships dark (both flags default off in
        // deployed envs); local stacks keep it on for development.
        env.insert("CALENDAR_SYNC_ENABLED".into(), "true".into());
        env.insert("CALENDAR_SCOPE_ENABLED".into(), "true".into());
        // Calendar search ships dark too: off in deployed envs until each has
        // its calendar index created and backfilled.
        env.insert("CALENDAR_SEARCH_ENABLED".into(), "true".into());
        // Deployed envs turn this on only after every email worker decodes
        // batches; a local stack runs producers and workers from one build.
        env.insert("GMAIL_LABEL_WRITE_BATCHES_ENABLED".into(), "true".into());
        env.insert(
            "OVERRIDE_PREVIEW_GATEWAY_URL".into(),
            "http://agent-harness-service:8080/preview".into(),
        );
        env.insert(
            "EXTERNAL_EGRESS_BASE_URL".into(),
            self.external_egress_url.clone(),
        );
        env.insert("PREVIEW_DOMAIN".into(), "preview.localhost".into());
        env.insert("PREVIEW_SSH_HOST".into(), "localhost".into());
        // Empty rather than absent: the gateway treats both as "no public ingress",
        // and a key that vanishes between runs would be read from a stale layer.
        env.insert(
            "PREVIEW_SSH_PROXY_HOST".into(),
            self.preview_ssh_proxy_host.clone().unwrap_or_default(),
        );
        env.insert(
            "PREVIEW_SSH_PUBLIC_PORT".into(),
            self.preview_ssh_port.to_string(),
        );
        env.insert(
            "PREVIEW_HTTPS_PORT".into(),
            self.preview_https_port.to_string(),
        );
        env.insert(
            "OVERRIDE_APP_SERVICE_URL".into(),
            self.frontend_origin.clone(),
        );
        env.insert(
            "OVERRIDE_API_GATEWAY_URL".into(),
            self.frontend_origin.clone(),
        );
        self.infra.write(&mut env);
        self.storage.write(&mut env);
        self.queues.write(&mut env);
        self.mail.write(&mut env);
        self.agent_harness.write(&mut env);
        self.service_auth.write(&mut env);
        self.fusionauth.write(&mut env);
        env
    }

    /// The boot-stub fallback layer (see [`BootStubEnv`]), kept separate from
    /// [`Self::to_env`] on purpose: the resolver layers these BELOW Doppler so
    /// real integration values win over the stubs, while `to_env`'s local
    /// plumbing is layered ABOVE Doppler and wins.
    pub fn boot_stub_env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        self.boot_stubs.write(&mut env);
        // Blank, so a developer's process env can turn the connector on.
        env.extend(super::connector::defaults());
        env
    }
}

/// Databases, search, and the LocalStack/AWS endpoint (dummy creds — no real AWS
/// locally). Hostnames are docker-network names: binaries run inside containers.
struct InfraEnv {
    database_url: String,
    redis_uri: String,
    opensearch_url: String,
    local_aws_url: String,
    local_aws_public_url: String,
    kafka_brokers: String,
}

impl InfraEnv {
    fn local(browser_origin: &str) -> Self {
        InfraEnv {
            database_url: "postgres://user:password@postgres:5432/macrodb".into(),
            redis_uri: "redis://redis:6379".into(),
            opensearch_url: "http://search:9200".into(),
            local_aws_url: "http://localstack:4566".into(),
            local_aws_public_url: format!("{browser_origin}/local-storage"),
            // The broker's in-network listener (see docker/docker-compose-databases.yml);
            // host processes use localhost:9092 instead.
            kafka_brokers: "kafka:29092".into(),
        }
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        env.insert("DATABASE_URL".into(), self.database_url.clone());
        env.insert("DATABASE_URL_READONLY".into(), self.database_url.clone());
        env.insert("REDIS_URI".into(), self.redis_uri.clone());
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_REDIS_URI".into(),
            self.redis_uri.clone(),
        );
        env.insert("LAST_ONLINE_REDIS_URI".into(), self.redis_uri.clone());
        env.insert("OPENSEARCH_URL".into(), self.opensearch_url.clone());
        env.insert("LOCAL_AWS_URL".into(), self.local_aws_url.clone());
        env.insert(
            "LOCAL_AWS_PUBLIC_URL".into(),
            self.local_aws_public_url.clone(),
        );
        // Document GET URLs skip CloudFront signing locally. Keep their base
        // on this instance's published S3 endpoint, above the Doppler layer.
        let document_content = format!(
            "{}/{}",
            self.local_aws_public_url,
            resources::DOC_STORAGE_BUCKET
        );
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL".into(),
            document_content.clone(),
        );
        // Code mode's SDK reaches the same base (`DocumentContentPublicUrl`).
        env.insert(
            "OVERRIDE_DOCUMENT_CONTENT_PUBLIC_URL".into(),
            document_content,
        );
        // Received email attachments are downloaded from the same endpoint.
        env.insert(
            "EMAIL_SERVICE_CLOUDFRONT_DISTRIBUTION_URL".into(),
            format!(
                "{}/{}",
                self.local_aws_public_url,
                resources::EMAIL_ATTACHMENTS_BUCKET
            ),
        );
        env.insert("KAFKA_BROKERS".into(), self.kafka_brokers.clone());
        // The harness presigns teammate runtime bundles against LocalStack
        // path-style, and Docker computers on the services network download
        // them from there: the bucket's origin is LocalStack in-network, the
        // one plain-http origin a computer accepts. `TeammateRuntimeBucketUrl`'s
        // local default is the host port.
        env.insert(
            "OVERRIDE_TEAMMATE_RUNTIME_BUCKET_URL".into(),
            format!(
                "{}/{}",
                self.local_aws_url,
                resources::TEAMMATE_RUNTIME_BUCKET
            ),
        );
        // In-network services resolve the gateway through the OVERRIDE_ var;
        // without it the resolver's Environment::Local default
        // (http://localhost:8082) points at the calling container itself and
        // every realtime push silently fails.
        env.insert(
            "OVERRIDE_CONNECTION_GATEWAY_URL".into(),
            "http://connection-gateway:8080".into(),
        );
        env.insert(
            "OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL".into(),
            "ws://connection-gateway:8080".into(),
        );
        // Same trap for document storage: the Environment::Local default is
        // http://localhost:8086, the *host* port mapping, which resolves to
        // the calling container. Callers like the authentication service's
        // signup hook (starter docs) then fail with a connection error.
        // `DOCUMENT_STORAGE_SERVICE_URL` (from Doppler) only covers the older
        // call sites that read that var directly, not `service_urls`.
        env.insert(
            "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL".into(),
            "http://document-storage-service:8080".into(),
        );
        // The live event streams moved out of document storage; their callers
        // (the MCP server's push mode) reach the event stream service the
        // same way.
        env.insert(
            "OVERRIDE_EVENT_STREAM_SERVICE_URL".into(),
            "http://event-stream-service:8080".into(),
        );
        // The authentication service (cleanup) and agent harness (search) reach
        // document storage's internal gRPC listener over mTLS.
        env.insert(
            "OVERRIDE_DOCUMENT_STORAGE_SERVICE_RPC_URL".into(),
            "https://document-storage-service:8447".into(),
        );
        // Shared AI tools call cognition from other service containers.
        env.insert(
            "OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL".into(),
            "http://agent-harness-service:8080/cognition".into(),
        );
        // The import worker reaches the search processing service's internal
        // gRPC backfill listener over mTLS.
        env.insert(
            "OVERRIDE_SEARCH_PROCESSING_SERVICE_RPC_URL".into(),
            "https://search-processing-service:8446".into(),
        );
        // The SDK also reaches these APIs from inside service containers.
        env.insert(
            "OVERRIDE_NOTIFICATION_SERVICE_URL".into(),
            "http://notification-service:8080".into(),
        );
        env.insert(
            "OVERRIDE_CONTACTS_SERVICE_URL".into(),
            "http://contacts-service:8080".into(),
        );
        env.insert(
            "OVERRIDE_UNFURL_SERVICE_URL".into(),
            "http://unfurl-service:8080".into(),
        );
        env.insert(
            "OVERRIDE_IMAGE_PROXY_SERVICE_URL".into(),
            "http://image-proxy-service:8080".into(),
        );
        // Account deletion awaits both owning services from the auth container.
        env.insert(
            "OVERRIDE_AGENT_HARNESS_SERVICE_URL".into(),
            "http://agent-harness-service:8080".into(),
        );
        env.insert(
            "OVERRIDE_SCHEDULED_ACTION_SERVICE_URL".into(),
            "http://agent-harness-service:8080/scheduled-action".into(),
        );
        // Lexical has the same host-vs-container split. The plain
        // `LEXICAL_SERVICE_URL` value does not affect `LexicalServiceUrl`,
        // which only reads the `OVERRIDE_` form.
        env.insert(
            "OVERRIDE_LEXICAL_SERVICE_URL".into(),
            "http://lexical-service:8096".into(),
        );
        // Channel picture authorization reads file metadata from inside DSS.
        env.insert(
            "OVERRIDE_STATIC_FILE_SERVICE_URL".into(),
            "http://static-file-service:8080".into(),
        );
        // Same failure mode for the email connect flows: without these,
        // first-inbox provisioning (auth-service → `/email/init`) fails with
        // connection errors. (Plain `EMAIL_SERVICE_URL` in Doppler
        // is ignored — service_urls only honors the `OVERRIDE_` prefix.)
        env.insert(
            "OVERRIDE_EMAIL_SERVICE_URL".into(),
            "http://email-service:8080".into(),
        );
        // Same host-vs-container split for calendar: `CalendarServiceUrl`'s
        // Local default is http://localhost:8088, which inside a container is
        // the caller itself. In-network callers (the agent calendar tools point
        // at calendar_service) reach it through this override instead.
        env.insert(
            "OVERRIDE_CALENDAR_SERVICE_URL".into(),
            "http://calendar-service:8080".into(),
        );
        env.insert(
            "OVERRIDE_AUTH_SERVICE_URL".into(),
            "http://authentication-service:8080".into(),
        );
        // The authentication service's internal gRPC listener, which the
        // email, calendar, document storage and harness containers call
        // with their `internal_rpc` leaves.
        env.insert(
            "OVERRIDE_AUTH_SERVICE_RPC_URL".into(),
            "https://authentication-service:8445".into(),
        );
        // The email service's internal gRPC listener, which the
        // authentication, document storage and harness containers and the
        // email stack's own workers call with their `internal_rpc` leaves.
        env.insert(
            "OVERRIDE_EMAIL_SERVICE_RPC_URL".into(),
            "https://email-service:8448".into(),
        );
        // The code execution service's internal gRPC listener, where the
        // harness's code mode runs every program (in a bubblewrap sandbox).
        env.insert(
            "OVERRIDE_CODE_EXECUTION_SERVICE_RPC_URL".into(),
            "https://code-execution-service:8449".into(),
        );
        // `AgentGitServiceUrl`'s Local default is the harness's host port,
        // which inside a container is the caller itself. The harness builds
        // clone URLs from it, so they resolve for Docker computers on the
        // services network too.
        env.insert(
            "OVERRIDE_AGENT_GIT_SERVICE_URL".into(),
            "http://agent-harness-service:8080/agent-git".into(),
        );
        // Agent teammates' bare repositories: the compose volume on the
        // harness, mounted at the same path as the deployed EFS volume.
        env.insert("REPO_STORAGE_ROOT".into(), "/data/agent-git".into());
        // Same split for the static file service: without this a service
        // storing a file (the agent harness re-hosting a Cursor artifact)
        // asks http://localhost:8100, the host port of the single-instance
        // CDN, which inside a container is the caller itself.
        env.insert(
            "OVERRIDE_STATIC_FILE_SERVICE_URL".into(),
            "http://static-file-service:8080".into(),
        );
        // Same split for the AI editing worker: `AiEditingWorkerUrl`'s Local
        // default is http://localhost:8933, the worker's host port. Every
        // container hosting the document tools (document cognition, the agent
        // harness's in-process agent, the MCP server) calls EditDocument
        // through this, so without it an agent's edit dials the caller itself.
        env.insert(
            "OVERRIDE_AI_EDITING_WORKER_URL".into(),
            "http://ai-editing-worker:8933".into(),
        );
        // The alias LocalStack provisions for the Cursor API key CMK. Named by
        // alias rather than key id because `CreateKey` mints a random id every
        // run, and KMS accepts an alias anywhere a key id goes. Required by
        // both the authentication service (which encrypts users' keys) and the
        // harness (which decrypts them per session), so neither starts without
        // it — local matches deployed behaviour instead of being a special
        // case.
        env.insert(
            "CURSOR_API_KEY_KMS_KEY_ID".into(),
            resources::CURSOR_API_KEY_KMS_ALIAS.into(),
        );
        // Required by the agent harness, which encrypts residential proxy
        // credentials on import and decrypts them per browser request; and,
        // until its unread setting is removed, by the authentication service.
        env.insert(
            "AGENT_BROWSER_PROXY_KMS_KEY_ID".into(),
            resources::AGENT_BROWSER_PROXY_KMS_ALIAS.into(),
        );
        env.insert(
            "CODEX_OAUTH_KMS_KEY_ID".into(),
            resources::CODEX_OAUTH_KMS_ALIAS.into(),
        );
        env.insert(
            "MCP_OAUTH_KMS_KEY_ID".into(),
            resources::MCP_OAUTH_KMS_ALIAS.into(),
        );
        env.insert(
            "IMAP_CREDENTIAL_KMS_KEY_ID".into(),
            resources::IMAP_CREDENTIAL_KMS_ALIAS.into(),
        );
        // Dummy creds: the SDK talks to LocalStack, never real AWS.
        env.insert("AWS_ACCESS_KEY_ID".into(), "test".into());
        env.insert("AWS_SECRET_ACCESS_KEY".into(), "test".into());
        env.insert("AWS_REGION".into(), "us-east-1".into());
        env.insert("AWS_DEFAULT_REGION".into(), "us-east-1".into());
    }
}

/// S3 buckets and DynamoDB tables, emitted straight from the shared
/// [`resources`] catalog so they can't drift from what LocalStack provisions.
struct StorageEnv;

impl StorageEnv {
    fn local() -> Self {
        StorageEnv
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        for bucket in resources::BUCKETS {
            env.insert(bucket.env_key.into(), bucket.name.into());
        }
        for table in resources::TABLES {
            env.insert(table.env_key.into(), table.name.into());
        }
        // search_processing_service self-creates this DynamoDB table on startup
        // in Local (BackfillJobs::ensure_table), so it is not in the provisioned
        // catalog above — it only needs the name wired here.
        env.insert(
            "BACKFILL_JOBS_TABLE".into(),
            "search-processing-backfill-jobs".into(),
        );
    }
}

/// SQS queues, emitted from the shared [`resources`] catalog. Each queue knows
/// which env key(s) point at it and whether they want the bare name or the full
/// LocalStack URL — so adding a queue is a single catalog entry, not edits here
/// *and* in the provisioner.
struct QueueEnv;

impl QueueEnv {
    fn local() -> Self {
        QueueEnv
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        for queue in resources::QUEUES {
            for &(key, form) in queue.bindings {
                env.insert(key.into(), form.value(queue.name));
            }
        }
        // Without these the `agent_tools` SQS client is built with no queue name
        // and every enqueue fails, so an agent session can neither send email
        // nor sync thread labels. Deployed environments set them in Doppler.
        env.insert("ENABLE_EMAIL_SCHEDULED_QUEUE".into(), "true".into());
        env.insert("ENABLE_GMAIL_OPS_QUEUE".into(), "true".into());
    }
}

/// Mail: SES sends are routed to Mailpit SMTP (see the `ses_client` transport).
struct MailEnv {
    smtp_host: &'static str,
    smtp_port: &'static str,
    sender_base_address: &'static str,
}

impl MailEnv {
    fn local() -> Self {
        MailEnv {
            smtp_host: "mailpit",
            smtp_port: "1025",
            sender_base_address: "macro.local",
        }
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        env.insert("SMTP_HOST".into(), self.smtp_host.into());
        env.insert("SMTP_PORT".into(), self.smtp_port.into());
        env.insert(
            "SENDER_BASE_ADDRESS".into(),
            self.sender_base_address.into(),
        );
    }
}

/// The agent harness: which bot it answers for, and where its sandboxes come
/// from.
///
/// Local stacks run sandboxes on the developer's own Docker daemon, so no
/// Daytona account is involved. `DAYTONA_API_KEY` is seeded empty so Doppler
/// cannot bill Daytona, while still leaving the key in the map for
/// `DAYTONA_API_KEY=... DEV_DANGEROUS_LOCAL_CONTAINERS=false just run_local`.
/// The sandbox holds no GitHub credential at all: it clones through the
/// egress proxy.
///
/// Two managed bots: `@coder` (`HARNESS_BOT_ID`) gets a sandbox from the
/// local Docker provider, and `@macro` runs in-process on the in-memory ACP
/// runtime. Only the first is configured - `@macro` is `bot_id::MACRO_AI_BOT_ID`
/// in code, served wherever `ENVIRONMENT` is not production.
struct AgentHarnessEnv {
    bot_id: &'static str,
    snapshot: &'static str,
    /// Image the local provider runs. `run_local` / `stack up` `docker build`
    /// `crates/ai/sessions/agent_harness/container` to this tag (BuildKit cache is the
    /// freshness check).
    image: &'static str,
    /// Network sandboxes join, so this service can dial their sidecars and a
    /// sandbox can dial its egress proxy. Both are containers, so neither can
    /// use the host's loopback to reach the other.
    network: String,
    /// The egress proxy as its clients dial it: the run's Cursor egress
    /// tunnel when one opened, otherwise the in-network address.
    egress_url: String,
    /// Macro's MCP service base URL, without its `/mcp` transport endpoint.
    /// In-network and cleartext, which the proxy permits only locally:
    /// this hop never leaves the compose bridge.
    mcp_service_url: &'static str,
}

impl AgentHarnessEnv {
    fn local(instance: &Instance, egress_public_url: Option<&str>) -> Self {
        AgentHarnessEnv {
            // bot_id::MACRO_CODER_BOT_ID, a first-party bot with no row.
            bot_id: "00000000-0000-0000-0000-00000000a9e7",
            snapshot: "macro-agent-harness",
            image: super::sandbox_image::DEFAULT_LOCAL_TAG,
            network: instance.network_services(),
            // With a tunnel, every client - the Cursor cloud, but also local
            // sandboxes - dials the public hostname; one URL both renderings
            // agree on beats a second config knob, and the extra hop only
            // exists on a dev stack. Without one, the service's hyphenated
            // network alias, not its compose name: a sandbox's git
            // percent-encodes `_` in a host before matching
            // `credential.<url>.helper`, so an underscore here means the
            // scoped credential helper never fires and the clone prompts for
            // a password it has no terminal to read.
            egress_url: egress_public_url
                .unwrap_or("http://agent-harness-service:8102")
                .to_owned(),
            mcp_service_url: "http://agent-harness-service:8080",
        }
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        env.insert("HARNESS_BOT_ID".into(), self.bot_id.into());
        env.insert("DAYTONA_SNAPSHOT".into(), self.snapshot.into());
        env.insert("DAYTONA_API_KEY".into(), String::new());
        env.insert("DEV_DANGEROUS_LOCAL_CONTAINERS".into(), "true".into());
        env.insert("LOCAL_CONTAINER_IMAGE".into(), self.image.into());
        env.insert("LOCAL_CONTAINER_NETWORK".into(), self.network.clone());
        env.insert(
            "OVERRIDE_AGENT_HARNESS_EGRESS_URL".into(),
            self.egress_url.clone(),
        );
        env.insert(
            "OVERRIDE_MCP_SERVICE_URL".into(),
            self.mcp_service_url.into(),
        );
    }
}

/// Internal service-to-service auth secrets. Deterministic per instance so every
/// container (services, sync, lexical) agrees. `INTERNAL_API_SECRET_KEY` is the
/// literal `"local"` to match the FusionAuth webhook's `x-internal-auth-key`.
struct ServiceAuthEnv {
    doc_perm_jwt: String,
    internal_call: String,
    url_signing: String,
}

impl ServiceAuthEnv {
    fn for_instance(name: &str) -> Self {
        ServiceAuthEnv {
            // Must match sync-service's local DOCUMENT_PERMISSIONS_SECRET
            // ("local") so locally-minted tokens verify. This is ONLY for local
            // dev use obv
            doc_perm_jwt: "local".to_string(),
            internal_call: identity::instance_secret("internal-call", name),
            url_signing: identity::instance_secret("url-signing", name),
        }
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        // The shared internal auth key — must match the kickstart webhook header.
        env.insert(
            "INTERNAL_API_SECRET_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert(
            "INTERNAL_API_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert(
            "INTERNAL_AUTH_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert(
            "AUTHENTICATION_SERVICE_SECRET_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert(
            "SYNC_SERVICE_AUTH_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        // The key the authentication service presents on internal calls to
        // document storage (seeding starter docs at signup), the connection
        // gateway, the agent harness, and the scheduled-action service
        // (account deletion). Deployed environments point it at the *same*
        // secret those services validate, which is also DSS's own auth key
        // (document-storage-service-auth-key-*). Locally every service
        // validates the one shared internal key, so this must be that key or
        // every auth-service internal call 401s.
        env.insert(
            "SERVICE_INTERNAL_AUTH_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_AUTH_KEY".into(),
            identity::INTERNAL_AUTH_KEY.into(),
        );
        env.insert("DOCUMENT_PERMISSION_JWT".into(), self.doc_perm_jwt.clone());
        env.insert("INTERNAL_CALL_SECRET".into(), self.internal_call.clone());
        env.insert("URL_SIGNING_HMAC".into(), self.url_signing.clone());
    }
}

/// FusionAuth identity — all fixed UUIDs/secrets shared with the deterministic
/// kickstart (see [`identity`]). Browser-facing URLs are instance-specific.
struct FusionAuthEnv {
    oauth_redirect_uri: String,
    public_url: String,
    /// The auth service's own public origin (`BASE_URL`): OAuth callbacks and
    /// email verification links are built on it. Same host-port convention as
    /// [`identity::oauth_redirect_uri`]. Doppler supplies it for dev; the
    /// code-owned env must too, or a `--no-doppler` stack's auth service dies
    /// at startup on the missing required value.
    base_url: String,
}

impl FusionAuthEnv {
    fn for_instance(instance: &Instance) -> Self {
        FusionAuthEnv {
            oauth_redirect_uri: identity::oauth_redirect_uri(instance.port(Port::Auth)),
            public_url: format!("http://localhost:{}", instance.port(Port::FusionAuth)),
            base_url: format!("http://localhost:{}", instance.port(Port::Auth)),
        }
    }

    fn write(&self, env: &mut BTreeMap<String, String>) {
        env.insert("BASE_URL".into(), self.base_url.clone());
        env.insert(
            "FUSIONAUTH_BASE_URL".into(),
            "http://fusionauth:9011".into(),
        );
        env.insert("FUSIONAUTH_PUBLIC_URL".into(), self.public_url.clone());
        env.insert(
            "FUSIONAUTH_API_KEY".into(),
            identity::FUSIONAUTH_API_KEY.into(),
        );
        // Canonical name read by auth_service (MacroConfig serde field) + seed_cli.
        env.insert(
            "FUSIONAUTH_API_KEY_SECRET_KEY".into(),
            identity::FUSIONAUTH_API_KEY.into(),
        );
        env.insert(
            "FUSIONAUTH_CLIENT_ID".into(),
            identity::APPLICATION_ID.into(),
        );
        env.insert(
            "FUSIONAUTH_CLIENT_SECRET_KEY".into(),
            identity::CLIENT_SECRET.into(),
        );
        env.insert(
            "FUSIONAUTH_OAUTH_REDIRECT_URI".into(),
            self.oauth_redirect_uri.clone(),
        );
        // macro_auth JWT claim validation.
        env.insert("AUDIENCE".into(), identity::APPLICATION_ID.into());
        env.insert("ISSUER".into(), identity::ISSUER.into());
        env.insert("JWT_SECRET_KEY".into(), identity::JWT_SECRET.into());
    }
}

/// Values the services' `macro_config` loaders require but that only exist in
/// Doppler's `lcl_personal` config. Without these a `--no-doppler` stack's
/// containers crash at startup ("missing required value") before any of the
/// integration the value backs is ever exercised. Entries are deterministic
/// local fixtures or third-party placeholders, never deployed secrets. Local
/// authentication fixtures must support real requests; third-party integrations
/// need `--env-file` / `run_dev` for working credentials.
///
/// Unlike the rest of [`LocalEnv`], these are a FALLBACK layer: the resolver
/// applies them below Doppler (see `env_layer::resolve`), so a developer with
/// Doppler access keeps every real integration value. A key here must never
/// also appear in [`LocalEnv::to_env`] — that would make precedence ambiguous
/// (a test enforces this).
struct BootStubEnv;

impl BootStubEnv {
    fn write(&self, env: &mut BTreeMap<String, String>) {
        // DSS requires a project key at boot; real flag evaluation needs Doppler.
        env.insert("POSTHOG_API_KEY".into(), "local-posthog-project-key".into());
        // The email focus worker polls its flag with this; a placeholder fails
        // each poll, so a local worker classifies nothing without Doppler.
        env.insert(
            "POSTHOG_FEATURE_FLAGS_SECURE_API_KEY".into(),
            "local-posthog-feature-flags-key".into(),
        );
        // The worker is opt-in and ships paused; an explicit env-file can enable it.
        env.insert("SLACK_IMPORT_ENABLED".into(), "false".into());
        env.insert("SLACK_IMPORT_CONCURRENCY".into(), "1".into());
        env.insert("GOOGLE_GEMINI_FRONTIER_API_KEY".into(), String::new());
        // connection_gateway config reads `REDIS_HOST` (a Redis URL, not a
        // hostname — see `redis::Client::open`).
        env.insert("REDIS_HOST".into(), "redis://redis:6379".into());
        // The harness's agent repo limits; the deployed values live in Doppler.
        env.insert("MAX_REPO_SIZE_BYTES".into(), "524288000".into());
        env.insert("PUSHES_PER_MINUTE".into(), "30".into());
        // The teammates control plane's operator key (`POST /internal/admin`);
        // `teammates_admin` reads the same value from the local Doppler config.
        env.insert(
            "TEAMMATES_OPERATOR_KEY".into(),
            "local-teammates-operator-key".into(),
        );
        // email_service / connection_gateway open their own Postgres pool.
        env.insert(
            "MACRO_DB_URL".into(),
            "postgres://user:password@postgres:5432/macrodb".into(),
        );
        // The harness requires Pipedream credentials even when integrations
        // are unused. Real credentials can override these boot placeholders.
        env.insert(
            "PIPEDREAM_CLIENT_ID".into(),
            "local-pipedream-client".into(),
        );
        env.insert(
            "PIPEDREAM_CLIENT_SECRET".into(),
            "local-pipedream-secret".into(),
        );
        env.insert("PIPEDREAM_PROJECT_ID".into(), "proj_local".into());
        // the harness cognition module mounts the Pipedream webhook when both
        // values are set. Nothing local can receive Pipedream's callbacks, so
        // these only need to be well-formed: the URI must carry the same
        // secret the route checks against.
        env.insert(
            "PIPEDREAM_WEBHOOK_URI".into(),
            "http://localhost:8080/pipedream/mcp/webhook?secret=local".into(),
        );
        env.insert("PIPEDREAM_WEBHOOK_SECRET".into(), "local".into());
        // No NANGO_SECRET_KEY here: Nango stays off locally unless a developer
        // puts a Nango `dev` environment key in `local/lcl_personal`.
        // No COMPOSIO_API_KEY either, for the same reason: Composio stays off
        // locally unless a developer puts a Composio project key there.
        // search_processing_service; the local cluster has the security plugin
        // disabled so these are accepted but ignored (same as opensearch.rs).
        env.insert("OPENSEARCH_USERNAME".into(), "macrouser".into());
        env.insert("OPENSEARCH_PASSWORD".into(), "local".into());
        // Local document URLs use the instance endpoint supplied by InfraEnv;
        // signing is skipped by the `is_local_aws()` branch.
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID".into(),
            "local-cloudfront-signer".into(),
        );
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY".into(),
            "local".into(),
        );
        // The `agent_tools` tool-context env (document_storage_service builds one
        // at boot) reads this as a separate secret-name var.
        env.insert(
            "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME".into(),
            "local-cloudfront-signer-private-key".into(),
        );
        // Local stacks run a computer fleet, so the agents worker that takes
        // back agent teammates of released computers is on.
        env.insert("COMPUTERS_AGENT_EFFECTS".into(), "true".into());
        env.insert("TEAM_JOIN_NOTIFICATION_DELIVERY".into(), "false".into());
        // authentication_service's third-party OAuth/Stripe config. The Google
        // pair is the client the stack's Gmail emulator is given (see
        // google_emulator.rs); the FusionAuth kickstart only creates the
        // GitHub IdP when real creds are present (see kickstart.rs), so its
        // stubs just satisfy the loader.
        env.insert("GOOGLE_CLIENT_ID".into(), "local-google-client".into());
        env.insert(
            "GOOGLE_CLIENT_SECRET_KEY".into(),
            "local-google-client-secret".into(),
        );
        env.insert("GITHUB_CLIENT_ID".into(), "local-github-client".into());
        env.insert(
            "GITHUB_CLIENT_SECRET".into(),
            "local-github-client-secret".into(),
        );
        env.insert("GITHUB_IDP_ID".into(), identity::GITHUB_IDP_ID.into());
        // HMAC key for signed account-link OAuth state; the loader rejects
        // anything under 32 bytes.
        env.insert(
            "ACCOUNT_LINK_STATE_SECRET".into(),
            "local-account-link-state-secret-0123456789".into(),
        );
        env.insert("STRIPE_SECRET_KEY".into(), "local-stripe-secret".into());
        env.insert("STRIPE_PRICE_ID".into(), "price_local".into());
        env.insert(
            "STRIPE_WEBHOOK_SECRET_KEY".into(),
            "local-stripe-webhook-secret".into(),
        );
        // ai_billing's mandatory pricing (crates/billing/ai_billing/outbound/src/config.rs). Every
        // host that composes billing refuses to boot without all five; these
        // mirror the published plan table ($5 free cap, $15 Pro, $45 Business,
        // $150 Max, list price + 25%). Doppler's shared_ai configs are authoritative.
        env.insert(
            "AI_USAGE_FREE_INCLUDED_ALLOWANCE_CENTS".into(),
            "500".into(),
        );
        env.insert("AI_USAGE_INCLUDED_ALLOWANCE_CENTS".into(), "1500".into());
        env.insert(
            "AI_USAGE_BUSINESS_INCLUDED_ALLOWANCE_CENTS".into(),
            "4500".into(),
        );
        env.insert(
            "AI_USAGE_MAX_INCLUDED_ALLOWANCE_CENTS".into(),
            "15000".into(),
        );
        env.insert("AI_USAGE_OVERAGE_MARKUP_PERCENT".into(), "25".into());
        // Browser clients exchange FusionAuth sessions for Macro API tokens
        // for actions such as enabling CRM. Both issuance and validation need
        // the same usable local key pair, even without Doppler.
        env.insert("MACRO_API_TOKEN_ISSUER".into(), "local".into());
        env.insert(
            "MACRO_API_TOKEN_PUBLIC_KEY".into(),
            identity::MACRO_API_TOKEN_PUBLIC_KEY.into(),
        );
        env.insert(
            "MACRO_API_TOKEN_PRIVATE_SECRET_KEY".into(),
            identity::MACRO_API_TOKEN_PRIVATE_KEY.into(),
        );
        env.insert("MACRO_API_TOKEN_EXPIRY_SECONDS".into(), "3600".into());
        // email_service's GCP pubsub queue (gmail watch notifications) and
        // its own CloudFront signer for attachment presigned URLs.
        env.insert("GMAIL_GCP_QUEUE".into(), "gmail-gcp-queue-local".into());
        // A key the service can sign with: it signs every attachment link.
        env.insert(
            "EMAIL_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY".into(),
            identity::ATTACHMENT_LINK_SIGNING_KEY.into(),
        );
        env.insert(
            "EMAIL_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID".into(),
            "local-cloudfront-signer".into(),
        );
        // notification_service's APNS/FCM push config — push won't work
        // locally, but the loader requires the keys.
        env.insert("APPLE_BUNDLE_ID".into(), "com.macro.local".into());
        env.insert(
            "SNS_APNS_PLATFORM_ARN".into(),
            "arn:aws:sns:us-east-1:000000000000:app/APNS/macro-local".into(),
        );
        env.insert(
            "SNS_FCM_PLATFORM_ARN".into(),
            "arn:aws:sns:us-east-1:000000000000:app/GCM/macro-local".into(),
        );
        // the harness cognition module's MCP credentials encryption key — must be
        // a base64-encoded 32-byte AES key (`AesKey::try_from`).
        env.insert(
            "MCP_CREDENTIALS_KEY_SECRET_NAME".into(),
            "VrOPM+uhQKuas1vO8FpyWDc/ZRhLAXYW5lRz8s0yyA4=".into(),
        );
        // the harness cognition module reads `ANTHROPIC_API_KEY` at boot
        // (`anthropic::Config::dangrously_try_from_env`); a dummy satisfies the
        // loader, real model calls just fail.
        env.insert("ANTHROPIC_API_KEY".into(), "local-anthropic-key".into());
        // agent_harness_service serves this at `/.well-known/openai-apps-challenge`;
        // only OpenAI's verifier reads it.
        env.insert(
            "OPENAI_DOMAIN_VERIFICATION_TOKEN".into(),
            "local-openai-domain-verification-token".into(),
        );
        // document_storage_service's GitHub sync + LiveKit + LLM + Cal config.
        // All boot-required; the integrations they back are inert locally.
        env.insert("GITHUB_SYNC_APP_URL".into(), "http://localhost:8080".into());
        env.insert(
            "GITHUB_SYNC_APP_CLIENT_ID".into(),
            "local-github-sync-client".into(),
        );
        env.insert(
            "GITHUB_SYNC_APP_CLIENT_SECRET".into(),
            "local-github-sync-secret".into(),
        );
        env.insert(
            "GITHUB_INSTALLATION_STATE_SECRET".into(),
            "local-github-installation-state".into(),
        );
        env.insert(
            "GITHUB_WEBHOOK_SECRET_KEY".into(),
            "local-github-webhook-secret".into(),
        );
        env.insert(
            "GITHUB_SYNC_APP_PEM_SECRET_KEY".into(),
            "local-github-sync-pem".into(),
        );
        env.insert("LIVEKIT_SERVER_URL".into(), "http://localhost:7880".into());
        env.insert("LIVEKIT_API_KEY".into(), "local-livekit-key".into());
        env.insert("LIVEKIT_API_SECRET".into(), "local-livekit-secret".into());
        env.insert("OPENAI_API_KEY".into(), "local-openai-key".into());
        // Required by the agent router. Present so it builds on a stack with no
        // Doppler; real provider calls still fail on the dummy keys.
        // Doppler's shared_ai name is singular: FIREWORK_API_KEY.
        env.insert("FIREWORK_API_KEY".into(), "local-firework-key".into());
        // Required by the agent harness. The placeholder never reaches
        // CapSolver: with no real key the stack runs the CapSolver emulator
        // and points the harness at it (`capsolver_emulator.rs`).
        env.insert(
            super::capsolver_emulator::API_KEY_VAR.into(),
            super::capsolver_emulator::PLACEHOLDER_API_KEY.into(),
        );
        // email_service requires a deadsimple.email key; the placeholder is the
        // fake vendor's, so a stack without a real key runs the fake.
        env.insert(
            super::agent_mailbox_fake_vendor::API_KEY_VAR.into(),
            super::agent_mailbox_fake_vendor::FAKE_API_KEY.into(),
        );
        // ...and the secret its webhook deliveries are signed with, the fake's.
        env.insert(
            super::agent_mailbox_fake_vendor::WEBHOOK_SECRET_VAR.into(),
            super::agent_mailbox_fake_vendor::FAKE_WEBHOOK_SECRET.into(),
        );
        env.insert("MACROD_TELEMETRY_SIGNING_KEY".into(), String::new());
        env.insert("MACROD_TELEMETRY_SIGNING_KEY_ID".into(), String::new());
        env.insert("CEREBRAS_API_KEY".into(), "local-cerebras-key".into());
        env.insert(
            super::model_emulator::API_KEY_VAR.into(),
            super::model_emulator::PLACEHOLDER_API_KEY.into(),
        );
        env.insert("COHERE_API_KEY".into(), "local-cohere-key".into());
        env.insert(
            "CAL_WEBHOOK_SECRET_KEY".into(),
            "local-cal-webhook-secret".into(),
        );
        env.insert(
            "CAL_EVENT_TYPE_CONTENT_NAMES_KEY".into(),
            r#"{"1":{"content_name":"local","value":0}}"#.into(),
        );
        // Meta (Facebook) tracking pixel config. Required by the config loader;
        // the pixel is inert locally.
        env.insert("META_PIXEL_ID".into(), "local-meta-pixel".into());
        env.insert("META_ACCESS_TOKEN".into(), "local-meta-access-token".into());
        // Internal-RPC credentials. The stack issues each service its own
        // leaf at stack-up and sets it on that container (`internal_rpc`),
        // which wins over these; they only satisfy the loaders' presence.
        for var in [
            super::internal_rpc::CERTIFICATE_VAR,
            super::internal_rpc::PRIVATE_KEY_VAR,
            super::internal_rpc::CA_BUNDLE_VAR,
        ] {
            env.insert(var.into(), "local-internal-rpc-issued-per-container".into());
        }
    }
}

#[cfg(test)]
mod test;
