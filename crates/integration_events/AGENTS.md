# integration_events

## What it is

Kafka event models for the `macro.integrations` topic: how a user's connect
of an app or server finished (connected, failed, rejected by the vendor or
the user), keyed by that user.

## Scope

- Owns: `IntegrationTopicEvent`, `ConnectFinishedMetadata`, `ConnectOutcome`.
- Not here: deciding a connect's result → `crates/connectors` (its callbacks
  and `/connectors` routes report results through hooks); publishing →
  `services/agent_harness_service` (the cognition host's result hook);
  delivery to the web → `crates/integration_realtime` and the
  `integrationConnectResults` GraphQL subscription.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `macro_user_id`.
- Used by: `agent_harness_service`, `integration_realtime`.

## Checks

- `cargo test -p integration_events`

## Gotchas

- An event is a hint that a connect finished, never a grant: the web still
  reads the connection itself. Never put tokens, consent URLs, or vendor
  error text in it; `reason` is a short code.
- The connector key is the `/connectors` key string (`app/slack`,
  `server/<base64url>`), so the web matches it against the key it connected.
