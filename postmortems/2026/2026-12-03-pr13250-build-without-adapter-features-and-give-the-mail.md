---
pr: 13250
title: "fix(agent-mailbox): build without adapter features, and give the mail page fixture an injection risk"
date: 2026-12-03
area: "agent-mailbox"
crates:
  - "agent_mailbox"
  - "authentication_service"
paths:
  - "crates/agent_mailbox/src/trace_context.rs"
  - "services/authentication_service/src/outbound/agent_mailboxes/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-mailbox): build without adapter features, and give the mail page fixture an injection risk

[#13250](https://github.com/macro-inc/macro/pull/13250), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A mailbox message now carries the provider's prompt-injection verdict, so email_service always sends `injectionRisk` and decoding a page requires it. The fixture in `reads_a_page_of_mail_through_the_internal_route` (authentication_service's agent mailbox client) had none, so the test failed on main to decode the page.

## Fix

The fixture's message carries `"injectionRisk": "none"`, as email_service sends it. Only the test changes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
