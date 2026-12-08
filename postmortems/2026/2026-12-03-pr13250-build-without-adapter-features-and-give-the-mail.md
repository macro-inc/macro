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
source: enriched
---

# fix(agent-mailbox): build without adapter features, and give the mail page fixture an injection risk

[#13250](https://github.com/macro-inc/macro/pull/13250), merged 2026-12-03.

## Symptom

The authentication service's internal mail page test failed to decode its response.

## Root cause

The test fixture lacked the required `injectionRisk` field. The mailbox trace module also compiled helper code needed only by adapter builds.

## Fix

In `agent_mailboxes/test.rs`, the fixture now supplies the provider verdict. `agent_mailbox/src/trace_context.rs` feature-gates outgoing trace injection to inbound or outbound builds.

## How it was found

The mail page decoding failure was observed in tests on the default branch.

## Prevention

`reads_a_page_of_mail_through_the_internal_route` now exercises the current payload shape.

## Prior art

None found.
