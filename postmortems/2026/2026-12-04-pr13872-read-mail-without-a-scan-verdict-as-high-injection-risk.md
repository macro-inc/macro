---
pr: 13872
title: "fix(agent_mailbox): read received mail without a scan verdict as high injection risk"
date: 2026-12-04
area: "agent_mailbox"
crates:
  - "agent_mailbox"
paths:
  - "crates/ai/teammates/agent_mailbox/outbound/src/deadsimple.rs"
  - "crates/ai/teammates/agent_mailbox/outbound/src/deadsimple/test.rs"
  - "docs/design/agent-mailboxes.md"
  - "postmortems/2026/2026-12-04-pr13872-read-mail-without-a-scan-verdict-as-high-injection-risk.md"
severity: user-facing
source: written
---

# fix(agent_mailbox): read received mail without a scan verdict as high injection risk

[#13872](https://github.com/macro-inc/macro/pull/13872), merged 2026-12-04.

## Symptom

A received message the provider returned without an `injection_risk` field was rated `none` and passed the arrival screen like scanned, clean mail.

## Root cause

`injection_risk` in the deadsimple adapter matched `None | Some("none")` to `InjectionRisk::None`, while its own comment said an unknown verdict counts as the riskiest.

## Fix

On received mail, a missing verdict now maps to `InjectionRisk::High`, the same as an unknown one, so unscanned mail is screened out and its owner told, like high-risk mail. Sent mail, which the provider never scans, still reads as `none`.

Before the change, the dev provider account was checked read-only: all 14 received messages carried a verdict and both sent ones had none, so received mail is not expected to hit the new arm.

## How it was found

Code reading (an audit of the teammate backend).

## Prevention

`deadsimple/test.rs`: a received message with no `injection_risk` field reads as `InjectionRisk::High`; a sent one reads as `InjectionRisk::None`.

## Prior art

- #13250 and #13849 touched the injection verdict (a fixture missing it; replies to risky mail), not its decoding. None of the same root cause found.
