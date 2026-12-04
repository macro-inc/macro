---
pr: 11382
title: "fix(search): keep other topics from waiting behind an email backlog"
date: 2026-11-18
area: "search"
crates:
  - "kafka_util"
  - "search_processing_service"
paths:
  - "crates/kafka_util/AGENTS.md"
  - "crates/kafka_util/README.md"
  - "crates/kafka_util/src/lib.rs"
  - "crates/kafka_util/src/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
severity: user-facing
source: backfilled
---

# fix(search): keep other topics from waiting behind an email backlog

[#11382](https://github.com/macro-inc/macro/pull/11382), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The search-processing consumer reads all ten subscribed topics through librdkafka's one local queue, and librdkafka's defaults fill that queue to 100,000 records. While the email topic has a backlog the queue is all email, so a document, channel message, calendar event or agent session is fetched behind it and indexed about an hour late although its own topic has no lag. In production during the current email backlog, non-email `record_age_ms` sat between 33 and 55 minutes; at about 27 email events a second per task, 100,000 queued records are about an hour of work.

Measured on a private broker with a harness that mirrors the poll loop (ten workers, 16-slot channels, commit per handoff), production's email processing-time distribution, one deep email partition per task as in production, and one record a second on nine other topics:

| prefetch | email/s per task | other topics' lag p50 / p90 / max |
| --- | --- | --- |
| librdkafka defaults, 70 min | 22.7 (10-minute windows 21.7-23.3) | 1 of 4,186 processed; the rest waited behind about 101,000 queued email records, 74 min of work |
| `queued.min.messages=500` only | 24.2 | 165 s / 200 s / 216 s |
| this change, three runs | 21.8, 22.4, 22.5 | 3.2-3.5 s / 7.0-8.1 s / 14-18 s |

## Fix

librdkafka checks its queue thresholds against the consumer's shared queue (a partition's fetch queue forwards to it), and a partition found over them is checked again after `fetch.queue.backoff.ms`. Bounding that queue bounds what any record waits behind:

```
before: refill until 100,000 queued, 1 MiB per partition per fetch
        [email x 100,000 .................................][document] -> poll loop -> 10 workers
after:  refill only below 10 queued, 8 KiB per partition per fetch
        [email x ~20][document] -> poll loop -> 10 workers
```

Capping the record count alone is not enough: each refill still brings a whole 1 MiB fetch, about 2,300 email records, which is the 165 s row above.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
