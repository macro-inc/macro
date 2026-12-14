# agent_approval_events

## What it is

Kafka event models for the `macro.agent_approvals` topic: an agent teammate
asked the people in a channel to approve one dangerous action
(`agent_approvals.request.created`), and a person answered
(`agent_approvals.request.answered`). Also the value types the approvals API
shares with them (`AgentApprovalDanger`, `AgentApprovalScreenshot`).

## Scope

- Owns: `AgentApprovalTopicEvent`, its metadata and keys.
- Not here: requests, answers and the outbox → `crates/agent_approvals`
  (hosted by document_storage_service); the channel card row →
  `crates/comms/channels` (`ingest_agent_approval_event`); webhook and SSE delivery
  to the agent → `crates/integrations/webhook`.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `macro_user_id`.
- Used by: `agent_approvals`, `channels`, `webhook`, document_storage_service.

## Checks

- `just rust-test -p agent_approval_events --all-features`

## Gotchas

- `event_type` names are public webhook event names; renaming one breaks
  SDK and webhook consumers.
- `purpose` is the agent's untrusted text, shown quoted on the card; never log
  it. The answered event's routing `recipient_user_id` is stripped before
  webhook delivery.
