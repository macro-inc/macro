---
pr: 11189
title: "fix(search): keep one agent session from stalling search indexing"
date: 2026-11-18
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/agent_session.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): keep one agent session from stalling search indexing

[#11189](https://github.com/macro-inc/macro/pull/11189), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

search-processing-service's Kafka consumer fell days behind on `macro.email`. From 11-09 its committed-offset lag grew from about 2M to 28M events, while every other consumer group on the topic stayed near zero. When autoscaling later added tasks, the consumer drained that backlog at several times its usual rate, and the search cluster took that load.

One agent session caused the lag. It produced about 190k lifecycle events in two days, against roughly 300 an hour across all other sessions. Each event runs a full reconcile of the session's search projection, about two seconds of waiting on index refreshes. Events are sharded by session onto one sequential worker, and the poll loop waits whenever the target worker's 16-slot channel is full. Once that worker's channel filled, no event from any topic or partition was handed off faster than that worker finished reconciles. One task averaged 1.2-1.6 busy workers out of 10, and email fell behind for nine days.

The same burst on a local stack, against each build: 600 `agent_session.renamed` events for one existing session and 20,000 `email.thread_backfilled` events over 12 links, produced while the consumer ran, with consumer-group lag sampled every few seconds.

| | main | this branch |
| --- | --- | --- |
| email events drained | after 628 s (lag stayed at 20,000 for the first 600 s) | after 4 s |
| agent-session reconciles (index writes) | 600 | 1 |
| forced refreshes on the agent-sessions index | 600 | 1 |

A local reconcile takes about 1 s; in production it is about 2.3 s. The email events named threads that do not exist, so the run measures queueing, not email indexing cost.

## Fix

An agent-session lifecycle event is a hint to reread the whole session: `AgentSessionIndexService::reconcile` reads the session's current state, not the event. A reread queued for a session, and not yet started, therefore covers every later event for that session.

```text
poll loop                                  worker (session S)
event S#1 -> claim S -> send ------------> dequeue S#1, release S, reconcile reads S...
event S#2 -> claim S -> send (queued)
event S#3 -> S already claimed -> commit, no handoff
...                                        dequeue S#2, release S, reconcile reads S
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
