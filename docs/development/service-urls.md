# Service URLs

The [config rule](../../.agents/rules/config-and-service-urls.md) holds the
invariants every session loads; this page holds the reference lists behind
them. Adding a service URL end to end is in the
[new service guide](../guides/new-service.md#5-service-discovery).

## Typed third-party hosts

A third-party host our code calls is typed in `crates/platform/config/service_urls`, like
a service URL, when a test double exists for it: the provider's host in every
environment, with `OVERRIDE_<SNAKE_NAME>` as the only way to point elsewhere.
These types are not in the hand-copied table.

| Types | Test double |
| --- | --- |
| `GmailApiUrl`, `GoogleCalendarApiUrl`, `GooglePeopleApiUrl` | `crates/testing/gmail_emulator` |
| `GoogleOauthCertsUrl`, `GoogleOauthAuthorizationUrl`, `GoogleOauthTokenUrl` | `crates/testing/gmail_emulator` |
| `GoogleOauthRevokeUrl`, `GoogleOauthTokenInfoUrl` | `crates/testing/gmail_emulator` |
| `MicrosoftGraphUrl` | `crates/testing/outlook_emulator` |
| `GoogleGenerativeAiApiUrl` | `crates/testing/model_emulator` |
| `CapsolverApiUrl` | `crates/testing/capsolver_emulator` |
| `PosthogUrl` | none: local stacks read flags from flagPig (`FlagPigUrl`) instead |
| `DeadSimpleApiUrl` | `crates/testing/agent_mailbox_fake_vendor` |
| `TypesafeApiUrl` | the model stand-in of `crates/testing/email_e2e` |
| `NangoApiUrl` | none yet: wiremock in the Nango source's unit tests |

A third-party host a browser also opens gets two types, because a container and
a browser reach a local double at different addresses: `MicrosoftLoginUrl` for
the calls a service makes and `MicrosoftLoginPageUrl` for the pages.

## flagPig

`FlagPigUrl` is the local stack's feature-flag server (`tooling/flagpig`),
which services read with `FEATURE_FLAGS_SOURCE=flagpig`. It exists only
locally: the default is its host port in every environment, and `xtask_local`
sets `OVERRIDE_FLAG_PIG_URL` to its in-network address. The browser reaches it
through `SERVER_HOSTS`, so it is not in the hand-copied table.

## Teammate runtime bucket

`TeammateRuntimeBucketUrl` is the S3 bucket Macro computers download teammate
runtime bundles from. In dev and prod it is the bucket's virtual-hosted origin;
locally it is LocalStack's, path-style, over the
`OVERRIDE_TEAMMATE_RUNTIME_BUCKET_URL` that `xtask_local` sets. It is the only
plain-http origin a computer accepts, and only locally. Only Rust reads it, so
it is not in the hand-copied table.

## Documents CDN

`DocumentContentPublicUrl` is the documents CDN, the link-sharing stack's
CloudFront alias (`location-dev.macro.com`, `location.macro.com`): one of the
hosts code mode's SDK reaches. The agent harness and the code execution
service both compute their SDK hosts from it, so they agree in every
environment with nothing copied by hand. Locally `xtask_local` sets
`OVERRIDE_DOCUMENT_CONTENT_PUBLIC_URL` to the instance's own storage, the
same base as `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL`, which
document storage still reads to sign its links. Only Rust reads it, so it is
not in the hand-copied table.

## Event stream service

`EventStreamServiceUrl` is the live event streams' service. Deployed it is the
document storage service's gateway path (`/dss`), because the gateway routes
`/dss/events/*` to it; locally `xtask_local` points it at the service itself.
Browsers and the SDK reach the streams on the document storage paths, so only
Rust reads it and it is not in the hand-copied table.

## Internal gRPC addresses

Internal gRPC services use `https` mTLS addresses inside the VPC behind
internal load balancers that pass TLS through. Only Rust services read them,
so they are not in the hand-copied table; each service's infra stack copies
its DNS name. Callers check the server's certificate for its SPIFFE URI SAN
identity type rather than the URL's host.

| URL type | Identity type | Local override (Compose) |
| --- | --- | --- |
| `AuthServiceRpcUrl` (`authentication_service_rpc`) | `AuthServiceRpcIdentity` | `OVERRIDE_AUTH_SERVICE_RPC_URL=https://authentication-service:8445` |
| `SearchProcessingServiceRpcUrl` (`search_processing_rpc`) | `SearchProcessingServiceRpcIdentity` | `OVERRIDE_SEARCH_PROCESSING_SERVICE_RPC_URL=https://search-processing-service:8446` |
| `DocumentStorageServiceRpcUrl` (`document_storage_rpc`) | `DocumentStorageServiceRpcIdentity` | `OVERRIDE_DOCUMENT_STORAGE_SERVICE_RPC_URL=https://document-storage-service:8447` |
| `EmailServiceRpcUrl` (`email_service_rpc`) | `EmailServiceRpcIdentity` | `OVERRIDE_EMAIL_SERVICE_RPC_URL=https://email-service:8448` |
| `CodeExecutionServiceRpcUrl` (`code_execution_rpc`) | `CodeExecutionServiceRpcIdentity` | `OVERRIDE_CODE_EXECUTION_SERVICE_RPC_URL=https://code-execution-service:8449` |

Each server binds its gRPC listener to its RPC URL's port and unconditionally
requires `INTERNAL_RPC_CERTIFICATE`, `INTERNAL_RPC_PRIVATE_KEY`, and
`INTERNAL_RPC_CA_BUNDLE` at startup, as do all internal RPC callers. Generated
local Compose issues per-container certificates and sets the in-network
`OVERRIDE_*_RPC_URL` overrides above.

## Overrides

`OVERRIDE_<SNAKE_NAME>` is read from the process environment, never from
Doppler. Its name derives from the type name (`CalendarServiceUrl` →
`OVERRIDE_CALENDAR_SERVICE_URL`), so renaming a type changes the override.
`local` defaults are host ports and do not work inside Docker; in-network
overrides live in `xtask_local`'s `local_env.rs`.

## The hand-copied table

A new or changed service URL updates every copy:

- `crates/platform/config/service_urls/src/lib.rs`
- `infra/packages/shared/src/service_urls.ts`
- `apps/web/src/lib/core/constant/servers.ts`
- `packages/sdk/src/config.ts`
- the `[env.*.vars]` blocks of each Cloudflare worker that calls it

Registered public OAuth identities (`McpPublicUrl`, `CognitionPublicUrl`) stay
separate from internal gateway API routes; don't add unused ones to API
transport maps.

## Removing a Doppler URL field

Keep a required Doppler URL field's value until the deployed rollback baseline
no longer requires it, and migrate consumers to typed URLs before deleting
compatibility resources.
