---
name: pattern-queues
description: "How asynchronous work and events move between services here — SQS jobs, Kafka events through macro_event_broker, and Redis Streams. Load before adding a queue, topic, producer, consumer, worker, DLQ, or retry policy, or when choosing which of them a feature needs."
---

# Queues pattern

## Role model

`crates/calendar/calendar_events`: the queue is a domain port
(`CalendarReminderDispatchQueue`), `outbound/src/sqs_dispatch_queue.rs` is the
SQS adapter, `inbound/src/dispatch_worker.rs` the worker, and the queue name
comes from `macro_queues`. For a Kafka producer, copy the publisher port over
`MacroEventBroker` in `crates/comms/messages/outbound/src/broker.rs`.

Don't copy: a new feature module in `crates/aws/sqs_client` (the older producer
style; extend existing ones in place).

## Pick the transport

| You need | Use | Guide |
| --- | --- | --- |
| A unit of work done once by some worker, retried, dead-lettered | **SQS** queue, named in `macro_queues` | this skill |
| A fact other domains react to ("message posted", "call archived"), many consumers, replayable | **Kafka** topic via `macro_event_broker` | [add-kafka-event](../../../docs/guides/add-kafka-event.md) |
| Per-process fan-out of a live feed (GraphQL subscription, SSE) | Ungrouped Kafka consumer, or a Redis Stream (`crates/platform/events/stream`) | [pattern-realtime](../pattern-realtime/SKILL.md) |
| Work that must happen at a time, or be claimed by one of many workers | A Postgres table claimed with `SKIP LOCKED`, or an EventBridge tick onto SQS | [pattern-background-jobs](../pattern-background-jobs/SKILL.md) |

Kafka publishes are after-commit and at most once relative to the write (no
outbox); if losing one is unacceptable, write the work into the domain's own
table in the same transaction and drain it.

## SQS

- **Name.** Add a type to the `queue!` block in `crates/platform/events/macro_queues/src/lib.rs`
  with `local`/`dev`/`prod` names; code calls `XQueue::new()`. Never a
  `*_QUEUE_URL` env var ([config rule](../../rules/config-and-service-urls.md)).
  `OVERRIDE_X_QUEUE` is the only override.
- **Provision.** `Queue` from `infra/packages/resources/src/resources/queue.ts`
  creates the queue, its DLQ (`maxReceiveCount`), and DLQ alarms. Grant the
  task role send/receive on that queue only. Local queues come from the one
  catalog in `tooling/xtask/crates/xtask_local/src/local/resources.rs`
  (LocalStack).
- **Domain port.** The domain defines the queue as a port
  (`CalendarReminderDispatchQueue`); an outbound adapter implements it over
  `aws_sdk_sqs`. Copy `crates/calendar/calendar_events/outbound/src/sqs_dispatch_queue.rs`
  (batch send, long-poll receive) and `crates/comms/slack_integration/outbound/src/sqs_queue.rs`
  (queue + DLQ). Older producers add a feature module to `crates/aws/sqs_client`;
  extend those in place.
- **Worker.** An inbound worker loops receive → one root span per message →
  call the domain → delete on success. Copy
  `crates/calendar/calendar_events/inbound/src/dispatch_worker.rs` or
  `crates/comms/contacts/inbound/src/worker.rs` (adopts the sender's `traceparent`,
  records `receive_count`). `sqs_worker::SQSWorker` is the shared receive/delete
  helper.
- **Failure.** Leave a message undeleted to retry it; a poison message reaches
  the DLQ after `maxReceiveCount`. Make handlers idempotent: SQS delivers at least
  once. A deliberate delay uses `change_message_visibility`, not `sleep`.

## Kafka

Topics are registered in `crates/platform/events/macro_event_topics` and
`.github/kafka-cluster-topics.json` (own PR, first). Producers publish through a
domain publisher port backed by `MacroEventBroker`
(`crates/comms/messages/outbound/src/broker.rs`). Consumers are `kafka_util`
grouped (durable; commit after work) or ungrouped (fan-out; commit nothing).
Copy the consumer models in the guide's table, e.g.
`crates/databases/crm/inbound/src/call_archived.rs`. Every existing consumer of a topic
must learn a new variant before it is produced.

## Rules

- [Observability](../../rules/observability.md): context crosses every hop
  (`kafka_util` headers, `traceparent` attribute on SQS); one span per message,
  never one around the loop.
- [CODING.md](../../../CODING.md) Correctness: redelivery is safe, one bad item
  never stalls a partition or batch.
- CS-61 (`CancellationToken` + `TaskTracker` for every loop), CS-66 (no polling
  waits) in [`rust/libraries.md`](../../rules/rust/libraries.md).

## Gotchas

- Producers and consumers deploy in parallel. A new message shape is produced
  only after every consumer decodes it (see `sqs_client/AGENTS.md`); a new Kafka
  variant only after every consumer of the topic handles it.
- An SQS FIFO queue needs a message group id; group by the entity whose order
  matters, not one constant, or the queue runs serially.
- `macro_event_broker` stamps agent correlation from the task context; build
  events inside the request task or `capture` before spawning, or a routine's
  writes re-trigger it.
- A grouped Kafka consumer's prefetch is per group (`GroupName::PREFETCH`); a
  backlogged partition delays the others ([kafka_util](../../../crates/platform/events/kafka_util/AGENTS.md)).

## Test

Domain tests use a hand-written fake of the queue or publisher port. Pin the
wire format with a full JSON literal (`crates/comms/messages/outbound/src/broker/test.rs`).
Kafka transport tests use librdkafka's in-process mock broker (`cargo test -p
kafka_util`). End to end, run the local stack (LocalStack SQS, local Kafka) and
find the producer → consumer trace in Tempo ([`live-debug`](../live-debug/SKILL.md)).
