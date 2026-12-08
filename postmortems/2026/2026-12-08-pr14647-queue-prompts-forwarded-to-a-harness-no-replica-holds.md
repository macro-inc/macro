---
pr: 14647
title: "fix(agent-harness): queue prompts forwarded to a harness no replica holds"
date: 2026-12-08
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "backend_integration_tests"
paths:
  - "crates/ai/sessions/agent_harness/AGENTS.md"
  - "crates/ai/sessions/agent_harness/core/src/ports.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/queue.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/reattach.rs"
  - "crates/ai/sessions/agent_harness/outbound/src/forward.rs"
  - "crates/testing/backend_integration_tests/tests/agent_harness/conversation_journal/conversations.rs"
  - "postmortems/2026/2026-12-08-pr14647-queue-prompts-forwarded-to-a-harness-no-replica-holds.md"
  - "services/agent_harness_service/src/runtime_commands.rs"
  - "services/agent_harness_service/src/runtime_commands/test.rs"
severity: user-facing
source: written
---

# fix(agent-harness): queue prompts forwarded to a harness no replica holds

[#14647](https://github.com/macro-inc/macro/pull/14647), merged 2026-12-08.

## Symptom

A user sent a prompt to an external (macrod) agent session while macrod was reconnecting. The server answered `sent`, but the prompt was never stored or delivered, and the app showed it as "Sending" until the tab was reloaded.

## Root cause

`route_then_execute` forwarded commands for an unmanaged external session to `CommandTarget::Harness`, "whichever replica holds the runtime". `RedisCommandForwarder::forward` returned `Completed` as soon as it published on Redis pub/sub. With the runtime connected to no replica, every consumer reached the `RuntimeCommandTarget::Harness(_) => false` arm and dropped the command without a log. The design assumed some replica always holds a bound harness.

## Fix

A harness-targeted forward now waits up to 2 s for a holding replica to claim the command and acknowledge it. With no acknowledgement, the sender takes the claim key itself, so no late claim can also run the command. The sender then runs an unclaimed command itself: a prompt lands in the durable queue, is answered `queued`, and is dispatched by `dial_reattach` on the runtime's next dial. A journaled conversation message stays queued for the recovery sweep.

## How it was found

The stuck prompt was traced across services: the control span answered `sent`, and on two replicas the `redis.process` consumer spans did nothing. After macrod redialed, the durable queue was empty.

## Prevention

`a_prompt_no_replica_can_deliver_waits_for_the_runtimes_dial` (core reattach tests) covers queued, durable and delivered on dial. `a_harness_command_no_replica_holds_is_unclaimed` (Redis bus tests) asserts the forwarder no longer reports an unclaimed broadcast as accepted. `a_message_for_an_external_persona_whose_runtime_is_away_waits_in_the_journal` covers journaled conversation messages. The crate guide notes that an unclaimed harness forward is never answered as delivered.

## Prior art

- [#7024](https://github.com/macro-inc/macro/pull/7024): A prompt accepted with 200 was lost when the replica that should run it was draining. It was fixed by routing and a retryable refusal, not by trusting that the command was accepted.
- [#6960](https://github.com/macro-inc/macro/pull/6960): Waiting prompts were made durable in `agent_session_queue`. This fix relies on that queue.
- [#11143](https://github.com/macro-inc/macro/pull/11143): A request emitted with no listening consumer was lost because there was no replay. It is the same "transient channel, no consumer" failure.
