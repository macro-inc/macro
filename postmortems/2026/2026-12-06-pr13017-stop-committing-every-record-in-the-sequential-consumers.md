---
pr: 13017
title: "fix(kafka): stop committing every record in the sequential consumers"
date: 2026-12-06
area: "kafka"
crates:
  - "activity_inbound"
  - "agent_harness_service"
  - "bots_inbound"
  - "channels_inbound"
  - "contacts_inbound"
  - "crm_inbound"
  - "documents_cli"
  - "folder_inbound"
  - "soup_realtime_inbound"
  - "webhook_inbound"
paths:
  - "crates/accounts/teams/README.md"
  - "crates/ai/cloud_agents/bots/inbound/src/profile_consumer.rs"
  - "crates/comms/channels/inbound/examples/channels_consumer.rs"
  - "crates/comms/channels/inbound/src/teammate_dms_consumer.rs"
  - "crates/comms/contacts/inbound/src/user_picture_consumer.rs"
  - "crates/comms/contacts/inbound/src/user_picture_consumer/test.rs"
  - "crates/databases/crm/inbound/src/call_archived.rs"
  - "crates/documents/documents/cli/examples/documents_consumer.rs"
  - "crates/integrations/webhook/README.md"
  - "crates/integrations/webhook/inbound/src/kafka_consumer.rs"
  - "crates/projects/folder/inbound/examples/projects_consumer.rs"
  - "crates/search/feeds/activity/inbound/src/kafka_consumer.rs"
  - "crates/search/soup/soup_realtime/AGENTS.md"
  - "crates/search/soup/soup_realtime/core/README.md"
  - "crates/search/soup/soup_realtime/inbound/README.md"
  - "crates/search/soup/soup_realtime/inbound/src/kafka_consumer.rs"
  - "docs/guides/add-kafka-event.md"
  - "postmortems/2026/2026-12-06-pr13017-stop-committing-every-record-in-the-sequential-consumers.md"
  - "services/agent_harness_service/src/computers/agent_wake/messages.rs"
  - "services/agent_harness_service/src/pull_request_archive.rs"
  - "services/agent_harness_service/src/teammate_tasks.rs"
severity: user-facing
source: written
---

# fix(kafka): stop committing every record in the sequential consumers

[#13017](https://github.com/macro-inc/macro/pull/13017), merged 2026-12-06.

## Symptom

No outage was traced to these consumers, but each committed every record
asynchronously, the pattern that ran the email Focus worker out of memory
behind a backlog: draining a million records that way held 1.27 GiB in a
local test.

## Root cause

An asynchronous `commit_message` per record queues one librdkafka commit
request each, and a consumer reading a backlog faster than the broker
acknowledges grows that queue without bound.

## Fix

The activity, bot profile, teammate DM, user picture, CRM call archived,
realtime Soup, webhook ingestion, pull request auto-archive and agent
teammate consumers, and the documents, projects and channels examples,
call `mark_handled` where they used to commit; the client commits the
marks every second, on revocation and on close. Each marks only what it
used to commit, so delivery stays at least once. The user picture
consumer marks each partition once per batch, only past its earlier
marks, and forgets a lost partition's marks.

## How it was found

Code reading after the Focus worker fix (#12706), with the local backlog
measurement from the PR below this one.

## Prevention

`kafka_util`'s marks (#13016) replace per-record commits, and its guide
and the add-a-consumer guide say never to commit per record. The user
picture consumer's mark bookkeeping has unit tests.

## Prior art

- #12706 fix(email-focus): stop the focus worker running out of memory
  behind a backlog: the same per-record asynchronous commit, fixed there
  for one worker.
- #11274 fix(search): redeliver the events a stopping consumer had queued
  but not started: the offset ledger and stop rewind this stack builds on.
- #13851 fix: never commit a message whose teammates were not looked up:
  commit only after the work.
