---
pr: 12377
title: "fix(channels): mark a new channel unread on its first message"
date: 2026-11-29
area: "channels"
crates:
  - "channels"
  - "integration_tests"
  - "local_e2e"
  - "messages"
  - "web"
paths:
  - "apps/web/tests/channels-e2e/harness/management.ts"
  - "apps/web/tests/channels-e2e/ledger/intermittent-defects.tsv"
  - "apps/web/tests/channels-e2e/members.spec.ts"
  - "apps/web/tests/channels-e2e/messages.spec.ts"
  - "apps/web/tests/channels-e2e/unread.spec.ts"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/domain/side_effects/test/mention_fallback.rs"
  - "crates/integration_tests/local_e2e/tests/channel_mutations.rs"
  - "crates/messages/AGENTS.md"
  - "docs/agent-guide/channels.md"
  - "docs/design/call-chat-in-channel.md"
severity: user-facing
source: backfilled
---

# fix(channels): mark a new channel unread on its first message

[#12377](https://github.com/macro-inc/macro/pull/12377), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

`Channels end-to-end` has failed on every push to `main` since #11918 landed. UNR-09 fails in every run (130 of 130). The other failures each come and go.

- **UNR-09 (a new channel marked unread on its first message).** This was never fixed for good. #11647 counted invites as unread, and #12028 then lit Chat's dot only for what the sidebar shows, which took that away again. #11918 was written while the test passed and merged after #12028, so it removed the marker. The cause is on the server: a named channel's first message reached its members as an invite, and an invite does not mark a row unread.
- **MSG-18, UNR-07 and MEM-02** fail now and then. The causes are product defects the suite already knows about, but these tests didn't excuse them:
  - MSG-18 and UNR-07 (5 and 1 of 212 runs on `main`): an open page doesn't show a message someone else sent, the defect that MSG-03, MSG-04 and SCROLL-03 record. The screenshots show the other person's page with every message.
  - MEM-02 (2 of 212 runs): the first click on Remove participant, right after the Participants tab opens, does nothing. Its trace has no removal request, and the row stays.
- CHN-14 and NAV-05, whose markers #11918 also removed, are still known defects with markers in `ledger/known-defects.tsv`. Neither shows up as unexpected in any run.

## Fix

- `crates/channels` (from #12166): a person's first top-level message reaches recipients with an account as the ordinary channel message notification, in a named channel as in a DM, so it counts as unread. Only people without an account get the invite, which emails them. The mention fallback still fires when the message mentions someone. Unit tests and `local_e2e` `channel_mutations` now expect this. `crates/channels/AGENTS.md`, `crates/messages/AGENTS.md`, `docs/agent-guide/channels.md` and `docs/design/call-chat-in-channel.md` describe it.
- `tests/channels-e2e`:
  - MSG-18 waits for all of the other person's messages at once with `missedLive` and requires every message it doesn't excuse, exactly once. A missed message that arrives later may show once, never twice. The existing check after reload still requires all eight, in one order on both pages.
  - UNR-07 waits for the live message with `missedLive`. On the open page it requires the row to be visible with no dot. If the message was missed, it reloads, searches for the row again (a reload clears the search), and requires the message, the row and no dot.
  - MEM-02 records a click that did nothing in `failsSometimes` and clicks again. If the toast for a refused removal appeared, it fails instead. The removal is still required. `removeParticipantInApp`, which only MEM-02 used, is removed.
  - `ledger/intermittent-defects.tsv` adds UNR-07 and MEM-02 and extends MSG-18.

This PR contains #12166 and makes #12119 unnecessary.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/channels-e2e/harness/management.ts`
- `apps/web/tests/channels-e2e/ledger/intermittent-defects.tsv`
- `apps/web/tests/channels-e2e/members.spec.ts`
- `apps/web/tests/channels-e2e/messages.spec.ts`
- `apps/web/tests/channels-e2e/unread.spec.ts`
- `crates/integration_tests/local_e2e/tests/channel_mutations.rs`

## Prior art

_not recorded_
