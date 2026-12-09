---
pr: 13926
title: "fix(agent-mailbox): wake an agent for automated mail it expects, so sign-up codes reach it"
date: 2026-12-04
area: "agent-mailbox"
crates:
  - "agent_mailbox"
  - "agent_mail_events"
  - "agent_mail_realtime"
  - "webhook"
  - "macro_db_client"
  - "email_service"
  - "sdk"
  - "sdk-mcp"
  - "teammate"
paths:
  - "crates/agent_mail_events/src/lib.rs"
  - "crates/agent_mail_events/src/test.rs"
  - "crates/agent_mail_realtime/src/domain/test.rs"
  - "crates/agent_mailbox/AGENTS.md"
  - "crates/agent_mailbox/src/domain.rs"
  - "crates/agent_mailbox/src/domain/arrivals.rs"
  - "crates/agent_mailbox/src/domain/arrivals/test.rs"
  - "crates/agent_mailbox/src/domain/arrivals/verification.html"
  - "crates/agent_mailbox/src/domain/expectations.rs"
  - "crates/agent_mailbox/src/domain/expectations/test.rs"
  - "crates/agent_mailbox/src/domain/models.rs"
  - "crates/agent_mailbox/src/domain/ports.rs"
  - "crates/agent_mailbox/src/domain/service.rs"
  - "crates/agent_mailbox/src/domain/service/expectations.rs"
  - "crates/agent_mailbox/src/domain/service/provisioning.rs"
  - "crates/agent_mailbox/src/domain/service/test.rs"
  - "crates/agent_mailbox/src/inbound/axum_router.rs"
  - "crates/agent_mailbox/src/inbound/axum_router/test.rs"
  - "crates/agent_mailbox/src/outbound/broker.rs"
  - "crates/agent_mailbox/src/outbound/pg.rs"
  - "crates/agent_mailbox/src/outbound/pg/arrivals.rs"
  - "crates/agent_mailbox/src/outbound/pg/expectations.rs"
  - "crates/agent_mailbox/src/outbound/pg/test.rs"
  - "crates/agent_mailbox/src/wire.rs"
  - "crates/macro_db_client/migrations/20261204163508_agent_mailbox_expectations.sql"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "docs/design/agent-mailboxes.md"
  - "packages/sdk/src/entities/agent-mailbox/namespace.ts"
  - "packages/sdk/src/events/hydrate/agentMail.ts"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast-mailbox.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/guidance.md"
  - "packages/teammate/behavior/capabilities/mailbox/macro.ts"
  - "packages/teammate/behavior/capabilities/mailbox/test/arrivals.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/test/capabilities.test.ts"
  - "packages/teammate/behavior/capabilities/skills/kit.ts"
  - "packages/teammate/behavior/capabilities/skills/replay.ts"
  - "packages/teammate/behavior/capabilities/skills/skill.ts"
  - "packages/teammate/behavior/capabilities/skills/steps.ts"
  - "packages/teammate/behavior/capabilities/skills/telemetry.ts"
  - "packages/teammate/behavior/capabilities/skills/test/steps.test.ts"
  - "packages/teammate/behavior/capabilities/skills/test/telemetry.test.ts"
  - "packages/teammate/skills/common.ts"
  - "packages/teammate/skills/log-in/skill.ts"
  - "packages/teammate/skills/log-in/test/log-in.test.ts"
  - "packages/teammate/skills/sign-up/skill.ts"
  - "packages/teammate/skills/sign-up/test/sign-up.test.ts"
  - "packages/teammate/skills/versions.json"
  - "packages/teammate/testing/mailbox.ts"
  - "services/email_service/src/api/swagger.rs"
severity: user-facing
source: written
---

# fix(agent-mailbox): wake an agent for automated mail it expects, so sign-up codes reach it

[#13926](https://github.com/macro-inc/macro/pull/13926), merged 2026-12-04.

## Symptom

An agent teammate signing up for a site waited for the verification email and
never went on: the mail arrived in its mailbox, but nothing woke the agent, so
a sign-up waiting across turns stalled.

## Root cause

`arrivals::screen` marks mail from a no-reply sender, or with
`Auto-Submitted` or list headers, `Disposition::Automated`, and the relay never
publishes `mail.received` or wakes the agent for automated mail. A site's
verification code is exactly that kind of mail (here `noreply@tm.<site>`).
Only the fast loop inside a running skill polls the mailbox; an agent waiting
between turns had nothing to wake it.

## Fix

An agent registers an expectation (`POST /email/agent-mailbox/expectations`,
`{ fromDomain, until }`, at most an hour, at most 10 open, stored in
`agent_mailbox_expectations`) before a site sends the mail. When the screen
says `Automated` and an open expectation covers the sender's domain or a
parent of it, `MailArrivals::record` records the mail as `Wake`, keeps the
expectation's domain on the outbox row, and carries it on `mail.received` and
the arrivals listing as `expectedFromDomain`. High-risk mail stays high risk.
The SDK exposes `macro.agentMailbox.expect`, and the teammate's sign-up and
log-in skills register the site's domain in code before submitting the form.

## How it was found

A teammate sign-up that stalled waiting for its emailed code; the mail was in
the mailbox index recorded as `automated`.

## Prevention

Domain tests in `crates/agent_mailbox/src/domain/arrivals/test.rs` run a
real-shaped HTML-only verification mail from a no-reply subdomain sender:
expected wakes once and names its domain, unexpected or expired stays
automated, high risk stays high risk. A pg test covers the expectation store,
a router test the route, and the skills' replay tests require the expectation
before the form is sent.

## Prior art

- [#13792](https://github.com/macro-inc/macro/pull/13792): made HTML-only mail
  readable so agents get verification codes; the content side of the same
  stall, this is the delivery side.
- [#13544](https://github.com/macro-inc/macro/pull/13544)
  (`postmortems/2026/2026-12-04-pr13544-finish-sign-ups-with-a-pasted-generated-password.md`):
  a sign-up stalled on another single gap in the same multi-step flow.
- [#13279](https://github.com/macro-inc/macro/pull/13279): mail that woke the
  agent still had to end with a reply or an owner notice; expected mail now
  takes that path too.
- [#12968](https://github.com/macro-inc/macro/pull/12968): introduced the
  screen and `Disposition::Automated`, with no exemption for mail an agent
  waits for.
