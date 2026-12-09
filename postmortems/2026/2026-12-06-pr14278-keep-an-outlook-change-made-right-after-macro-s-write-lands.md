---
pr: 14278
title: "fix(email): keep an Outlook change made right after Macro's write lands"
date: 2026-12-06
area: "email"
crates:
  - "email"
  - "email_e2e"
paths:
  - "crates/email/src/domain/mailbox/commands.rs"
  - "crates/email/src/domain/mailbox/commands/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/journey_parity.rs"
  - "postmortems/2026/2026-12-06-pr14278-keep-an-outlook-change-made-right-after-macro-s-write-lands.md"
severity: user-facing
source: written
---

# fix(email): keep an Outlook change made right after Macro's write lands

[#14278](https://github.com/macro-inc/macro/pull/14278), opened 2026-12-06.

## Symptom

A flag the owner took off in Outlook right after starring the thread in
Macro came back on, in Outlook and in Macro. On `main`,
`journey_parity outlook_flag_both_ways` failed with "timed out after 120s
waiting for the flag off in Macro" in 9 of about 400 `Email end-to-end`
runs from 2026-11-29 to 2026-12-06; run 47551856007 failed both tries.

## Root cause

A mailbox command writes a change to Outlook and then releases itself
without reading the message back: its next attempt reads it and writes again
whatever still differs from the change. When the owner changed the message
between the two, that read could not tell their change from a write that
never landed, so the command wrote over it. The scenario hit this when the
command's next attempt ran later than the test's flag change.

## Fix

The attempt that wrote reads the message back and confirms what it finds
when the version has moved past the one it wrote over, which holds its write
and anything newer. A read still at that version, or a provider without
versions, leaves it to the next attempt as before.

## How it was found

The `Email end-to-end` failure alert on `main`; the scenario's last-seen
thread still had the message starred. Holding Outlook's answer to the write
(an emulator delay fault) reproduces it every time:
`journey_parity outlook_a_flag_taken_off_while_macro_sets_it_stays_off`.

## Prevention

The new scenario and the command service's unit tests cover a change the
owner makes between the write and the read back.

## Prior art

- No earlier fix touched the command's read-back. Searched `postmortems/`
  and `main`'s history for Outlook mailbox commands, flags, read-back and
  overwrites.
- [#11288](https://github.com/macro-inc/macro/pull/11288) postmortems/2026/2026-11-18-pr11288-write-a-message-label-on-outlook-through-a.md: another Outlook write that reported success and then lost the change, from a different cause (a wrong queue).
