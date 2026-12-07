# Connector: a vendor is down or rate-limiting

What the connector service does when a vendor (an app users connected) fails,
what users see, and what to do. Also covers the alerts for the jobs that
depend on outside services: token refreshes and events delivery to Macro.

## When to use

One of these alerts fired (Connector service dashboard, env template
variable, "Alerts" group):

- **Connector token refresh failure rate by provider**: over 20% of one
  provider's refreshes failed in 30 minutes.
- **Connector due tokens waiting over 10 minutes**: due tokens keep failing
  to refresh.
- **Connector scheduled rounds failing** or **Connector events delivery
  failing** (sections below).

Or the dashboard's "Vendor 5xx and 429 answers by provider" or "Calls refused"
graphs jump for one provider.

## What users see

From the connector's error mapping (`crates/connector/connector/inbound/src/lib.rs`,
"Errors"; classification in `crates/connector/connector/core/src/service/call.rs`):

- **The vendor answers 5xx**: the agent gets the vendor's own response; the
  connector passes it through (`connector.call` `outcome:answered`, `status:5xx`).
- **The vendor is unreachable or times out**: `unavailable`, 503. Safe to retry.
- **The vendor rate-limits (429)**: `rate_limited`, 429 with the vendor's
  `Retry-After`. Macro's callers should wait that long; nothing is marked.
- **Refreshes fail** (`connector.refresh` `outcome:failed`): a token that still
  works keeps being used until it expires
  (`crates/connector/connector/core/src/service/call.rs:133-145`); after that,
  calls answer `unavailable` until a refresh succeeds. The housekeeping sweep
  backs off a failing connection, doubling the wait.
- **`NeedsReauth`** (409, the connection shows as needing a reconnect) only
  when the vendor says the grant is gone (`outcome:revoked`, or a 401 the
  refresh can't fix). An outage alone doesn't mark connections. A vendor that
  wrongly answers `invalid_grant` during an outage does mark them, and there is
  no tool to undo a mark: those users reconnect. The dashboard's "Failed and
  revoked refreshes by provider" shows it.

## What to do

1. Find the provider: the alert names it (`provider`), or the dashboard's
   per-provider graphs.
2. Check the vendor's status page and developer announcements. If the vendor
   is down, there is nothing to change in the connector: it retries and backs
   off by itself, and recovers when the vendor does. Note the incident; Macro
   support may tell affected users.
3. If the vendor is up, look at one failing `connector.refresh` or
   `connector.call` trace in APM (filter `service:connector-service
   @provider:<id>`; the trace has the host and status, never the token). Typical
   causes:
   - 401 or `invalid_client` on refresh: the client secret in
     `connector/<stack>/provider/<id>` was rotated at the vendor, or the app
     was suspended. Fix the secret (the shape and command are in
     [mass revocation](connector-mass-revocation.md#2-rotate-the-vendor-client-secrets-app-by-app));
     the service picks it up within 5 minutes.
   - 429 everywhere: the vendor's per-app quota is spent. Find which caller
     drives it: the connector database's `audit_log` rows carry
     `agent_id`/`routine_id` per call; in Datadog, `connector.call` spans by
     `@provider`. Ask the vendor for more quota or stop the runaway caller in
     Macro.
   - A blocked egress IP: vendors that allowlist see calls only from the NAT
     gateways' Elastic IPs (stack output `egressIps`). Confirm the vendor still
     lists them.
4. If a bad connector deploy caused it (failures began at a deploy, across
   providers), follow [rollback](connector-rollback.md).

Verify: the provider's failed refreshes and 5xx/429 graphs return to their
usual level, the alert recovers, and `connector.call` spans for the provider
end `answered`.

## Refresh failures for one provider

The alert's description and the steps above. Recovery is automatic once the
vendor answers; nothing to undo.

## Token refresh lagging

`Connector due tokens waiting over 10 minutes` approximates the oldest due
token's age by the count of due tokens backed off after a failed refresh (the
service emits no age gauge yet). Find the provider in the refresh graphs and
follow **What to do**. If no provider stands out and every refresh fails,
suspect KMS (the KMS errors graph; [grant cut](connector-kms-grant-cut.md#kms-errors-alert))
or the database.

## Scheduled rounds failing

Every round of a job (`refresh_due`, `expire_sessions`, `deliver_events`)
returned an error for 10 minutes: the job does nothing. The round's log line
(`scheduled round failed; retrying next round`, field `error`) says why;
usually the database (connections exhausted, unreachable, out of storage: see
[database alerts](connector-restore.md#database-alerts)). A new deploy with a
broken query shows up here too: [rollback](connector-rollback.md).

## Events delivery failing

The connector tells Macro about connection changes (`Connected`,
`StatusChanged`, `Disconnected`) through signed webhooks to Macro's events
receiver (`ConnectorEventsUrl`, cognition's `/connectors/events`), from an
outbox (`crates/connector/connector/outbound/src/events.rs`). Every minute for
5 minutes some deliveries failed.

- Each event retries with backoff (30 s doubling to 1 h) for 15 attempts, then
  is marked given up and logged `gave up delivering an event`. Nothing is lost:
  rows are never deleted, and given-up rows can be replayed once the receiver
  works.
- Until Macro's receiver is deployed, every delivery fails and this alert
  fires: that is expected, and it is why the alert only notifies.
- Otherwise check the receiver (document-cognition-service): its 4xx means the
  signature or the shared signing key disagrees (`CONNECTOR_EVENTS_SIGNING_SECRET`
  in the `connector-service` and `agent-harness-service` Doppler configs: the
  stack writes both from one value, so a mismatch means one side was edited by
  hand or hasn't restarted since a change); 5xx or timeouts mean
  the receiver is down.

Verify: the dashboard's "Events delivered and failed" shows deliveries again
and failures at zero.
