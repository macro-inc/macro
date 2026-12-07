# Connector service: threat model

The connector service (`services/connector_service`, `crates/connector/**`)
holds users' grants to third-party apps and makes calls to those apps for
Macro, so Macro never holds a vendor credential. It runs in its own VPC in
Macro's main AWS account (`infra/stacks/connector-service`), one stack each for
dev and prod, the same in both. This page lists what it protects, where the
boundaries are, and what the design leaves open. Operating it:
`docs/runbooks/connector-*.md` ([mass revocation](../runbooks/connector-mass-revocation.md),
[KMS grant cut](../runbooks/connector-kms-grant-cut.md),
[token-key cut](../runbooks/connector-token-key-cut.md),
[rollback](../runbooks/connector-rollback.md),
[restore](../runbooks/connector-restore.md),
[vendor down](../runbooks/connector-vendor-down.md)).

## Assets

| Asset | Where it lives | Protection |
| --- | --- | --- |
| Vendor tokens (access, refresh, API keys) | `connections` rows in the connector's own RDS (`connector-<stack>`) | Sealed per credential under the **vault key** `alias/connector-vault-<stack>`: a KMS data key per value, AES-256-GCM, bound to the user's SHA-256 and the connection ID in the KMS encryption context and the associated data (`crates/connector/connector/outbound/src/vault.rs:1-40`). The database is encrypted again under `alias/connector-db-<stack>`. |
| Vendor OAuth client secrets | Secrets Manager `connector/<stack>/provider/<id>`, under `alias/connector-secrets-<stack>` | A resource policy denies `GetSecretValue` to everyone but the task role and the `ConnectorBreakGlass` permission set (`infra/stacks/connector-service/secrets.ts:60-86`). Kept out of the shared Doppler workspace. |
| The **token key** `alias/connector-token-<stack>` | KMS, ECC P-256, sign only | The private half never leaves KMS. Only the agent_harness_service and document_storage_service task roles may `kms:Sign`, ES256 only (`infra/stacks/connector-service/keys.ts:171-224`). The service pins the public half from config. |
| In-flight connect state, DCR client secrets, the service secret (sealer keys, the events signing key) | The connector database (sealed by `seal::Sealer`) and `connector/<stack>/service` | As above. |

## Trust boundaries

**Public edge.** An internet-facing ALB behind WAF forwards only `/connect/*`,
`/v1/oauth/*`, `/installed` and `/health` to the public listener (port 8081); every other
path is a 404 at the listener (`infra/stacks/connector-service/constants.ts:13`,
`public-edge.ts:119-125`). That listener serves only the hosted pages, the OAuth
callback and the client metadata documents (`crates/connector/connector/inbound/src/lib.rs:201`);
the private routes are a separate router on a separate port and are never
merged into it. The public router adopts no caller trace context. WAF: AWS IP
reputation, known bad inputs, SQLi, Bot Control, and 300 requests per IP per 5
minutes on `/connect/` and `/v1/oauth/`. A connect page is reached by a session
code that expires after 10 minutes (`session_ttl_secs`,
`services/connector_service/src/config.rs:94`), and a completed grant is stored
only once Macro's signed-in app confirms it with a one-time code
(`Connect::confirm`, against login CSRF).

**Private API.** Port 8080 behind an internal NLB, reachable from Macro only
through one PrivateLink interface endpoint in the shared VPC. Its security
group admits HTTPS only from agent_harness_service's and
document_storage_service's groups (`infra/stacks/connector-service/private-api.ts:129-165`).
The endpoint service requires acceptance and admits only this account's
principals (`private-api.ts:122-127`). PrivateLink is one-way: the connector
can't reach into Macro's VPC. Every private route takes the user only from a
verified connector token, never from a path or body
(`crates/connector/connector/inbound/src/lib.rs:167-191`).

**Egress.** All outbound calls go through one transport: https only, no IP
literals, no internal names, and a resolver that refuses a name with any
non-public address, so a vendor or MCP URL can't point the service at an
internal address (`crates/connector/connector/outbound/src/transport.rs:1-21`).
They leave through two NAT gateways with fixed Elastic IPs, which vendors may
allowlist; the EIPs are `protect`ed (`infra/stacks/connector-service/network.ts:122-127`).
AWS calls use VPC endpoints and stay off the NAT.

## The harness and DSS mint trust

agent_harness_service and document_storage_service sign connector tokens
(ES256, `aud = connector-service-<env>`, at most 300 seconds,
`crates/connector/connector_token/src/lib.rs:1-10`, `claims.rs:11`) with the
token key, and the connector accepts any user they name. So:

- Either service, or anyone holding its task role, can act as **any user** at
  the connector for as long as it can call `kms:Sign`. This is deliberate: they
  act for users who are away (agents, routines).
- Each signature is a `Sign` event in CloudTrail naming the calling role; the
  private key can't be copied out.
- A token is good for one environment's connector only, and Macro's own
  verifiers refuse it (it carries an `aud` they don't ask for); the connector
  refuses Macro's own tokens.
- One key-policy edit (removing `AllowMacroSigners`) stops every new token;
  minted ones die within 5 minutes ([token-key cut](../runbooks/connector-token-key-cut.md)).
- Not prevented: a compromised signer reading any user's connected apps
  through the proxy within the scopes those users granted.

## The events path

The connector tells Macro about connection changes (`Connected`,
`StatusChanged`, `Disconnected`) by `POST`ing to Macro's events receiver
(`ConnectorEventsUrl`: document-cognition-service's public `/connectors/events`),
over the NAT, from an outbox that retries in order per connection. Each
request is signed (`v2`) HMAC-SHA256 over
`"{event_id}.{sequence}.{timestamp}.{body}"` with a shared key
(`CONNECTOR_EVENTS_SIGNING_SECRET`, generated by the deploy stack and written
to both the connector's and the harness's Doppler): the event ID Macro
dedupes on and the per-connection sequence it orders by are signed, so a
captured delivery can't be replayed under a fresh ID or a later sequence
inside the timestamp window (`crates/connector/connector/outbound/src/events.rs`).
The receiver (`crates/integrations/connectors/inbound/src/connector_events.rs`)
checks it with `connector_client::events::verify_delivery` in constant time,
refuses timestamps more than five minutes off, dedupes on the event ID, and
drops an event no newer than the last applied for its connection.

## What the same-account choice leaves open

The connector shares Macro's AWS account (its own VPC, not its own account).
Macro's IAM plane is shared, so **an account administrator can change the
vault key's policy** and then decrypt credentials. The mitigations make that
visible, not impossible:

- Explicit `Deny` statements on the vault key: data-plane use by anyone but the
  task role, and any call without the vault's encryption context, are refused
  whatever IAM allows (`keys.ts:105-167`). An explicit deny beats every IAM
  allow, so an admin must first change the policy.
- `kms:PutKeyPolicy` and `kms:CreateGrant` are denied to everyone but the deploy
  identity and `ConnectorBreakGlass` (`keys.ts:88-101`).
- An EventBridge rule on key policy, grant, alias and state changes to the
  vault and token keys (and the replica, forwarded from `us-west-2`), on IAM
  changes to the connector roles and on the permissions boundary, each with a
  CloudWatch alarm to the account's alerting topic
  (`infra/stacks/connector-service/events.ts`). The runbooks above set it off
  on purpose.
- A permissions boundary on the connector roles: no IAM, STS or key
  administration whatever is attached (`infra/stacks/connector-service/iam.ts:72-76`).

A determined administrator can still remove the denies, the alerts and the
boundary. "Main-account admins can't use the vault key" means "can't use it
without changing a key policy, which leaves a CloudTrail event and an alert".

## Logging

- Spans and logs carry IDs only: connection, provider, host, status, outcome,
  error kind, `session_tag`. Never a token, key, password, client secret, a
  request or response body, the callback query, a session ID or confirm code,
  or the user (a Macro user ID is an email address)
  (`crates/connector/connector/inbound/AGENTS.md`, `outbound/src/transport.rs:20-21`).
- KMS writes the encryption context to CloudTrail in the clear, so the vault
  binds the user's SHA-256, not the user ID (`outbound/src/vault.rs:24-27`).
- The testkit's canary suites plant unique fake secrets and scan everything
  that leaves the core, logs included (`crates/connector/connector_testkit/src/canary.rs`).
- The audit trail of proxied calls (user, connection, provider, method, host,
  path, status, agent, routine, token ID) is the `audit_log` table in the
  connector's own database (`crates/connector/connector/outbound/src/postgres/audit.rs`),
  never Macro's. The stack also routes log lines with target `connector.audit`
  to `/connector/<stack>/audit` (365 days, under `alias/connector-audit-<stack>`;
  `infra/stacks/connector-service/service.ts:96-120`); the service doesn't emit
  such lines yet.

## Pen-test follow-ups

The internal pen test of deployed dev (2026-12-07) found no High issue. Fixed:
HSTS on every public response and the ALB listener (F2), cross-site form posts
refused (F4, `inbound/src/hosted.rs` `cross_site`), the WAF rate rule matching the
decoded, normalised path (F5) and the path redacted from WAF logs (F12). Open:

- **F3 (Low):** catalog `oauth2_code` apps (Linear, Slack, Notion, Jira, Google
  Drive/Forms/Meet/Tasks, YouTube) authorize without PKCE; MCP flows send S256.
  Turning on `pkce: true` per vendor changes the authorize URLs the URL goldens
  pin, so it goes in its own change, vendor by vendor.
- **F6 (Low):** an MCP server URL may name any port on a public host, a slow
  public port probe from the NAT IPs (`core/src/mcp/server_url.rs`
  `canonical_server_url`: allow 443 only, or 443 and 8443).
- **F8 (Info):** a proxy call refused for its `Base-Url-Override` (host not
  allowed) leaves nothing in the audit log.
- **F9 (Info, dev):** a marketplace install's stateless callback goes to the
  public origin's `/installed`, not the served host
  (`core/src/service/connect.rs` `installed_page`: use the hosted origin when set).
- **F10 (Info):** ALB access and connection logs are off. If turned on they hold
  session IDs in paths: keep them off or redact.
- **F11 (Info):** `Server: awselb/2.0` on ALB responses, and TLS 1.2 still takes
  two CBC-SHA2 suites under `ELBSecurityPolicy-TLS13-1-2-2021-06`
  (`ELBSecurityPolicy-TLS13-1-2-Res-2021-06` drops them).
