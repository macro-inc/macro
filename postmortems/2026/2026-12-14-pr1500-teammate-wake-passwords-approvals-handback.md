---
pr: 1500
title: "fix(agent_harness_service): wake on password/approval events & retry hand-back"
date: 2026-12-14
area: "agent_harness_service"
crates:
  - "agent_harness_service"
paths:
  - "Cargo.lock"
  - "docs/architecture/macro-computers.md"
  - "docs/design/teammates-control-plane.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/computers/agent_wake.rs"
  - "services/agent_harness_service/src/computers/agent_wake/messages.rs"
  - "services/agent_harness_service/src/computers/agent_wake/messages/test.rs"
  - "services/agent_harness_service/src/computers/screen/guest_screen.rs"
  - "services/agent_harness_service/src/computers/screen/guest_screen/test.rs"
severity: user-facing
source: written
---

# fix(agent_harness_service): wake on password/approval events & retry hand-back

[#1500](https://github.com/macro-inc/macro-internal/pull/1500).

## Symptom

Agent teammates stayed idle or stuck after a person answered a credential request card, resolved a vault access request, answered an approval request card, or returned screen control: hibernated computers never woke for password or approval answers, and a transient guest-daemon disconnect during screen hand-back left the guest believing a person still held screen control.

## Root cause

1. `services/agent_harness_service/src/computers/agent_wake/messages.rs` declared and consumed only `MessageMacroEvent` (`macro.messages`), so `passwords.credential_request.answered`, `passwords.access_request.resolved` (`macro.passwords`), and `agent_approvals.request.answered` (`macro.agent_approvals`) never triggered `CoalescedWaker::wake`.
2. `services/agent_harness_service/src/computers/screen/guest_screen.rs` sent `ScreenCommand::Release` once per hand-back and discarded transient `NotConnected`, transport, or guest failure outcomes without retrying.

## Fix

1. Added `WakeCause::CredentialRequestAnswered`, `WakeCause::PasswordAccessResolved`, and `WakeCause::ApprovalAnswered` in `agent_wake.rs`, expanded `agent-teammate-wake` (`InitialOffset::Latest`) to subscribe to `macro.passwords` and `macro.agent_approvals` alongside `macro.messages`, and routed those three answer/resolution events directly to `MessageWakes` for `recipient_user_id` while ignoring non-wake events.
2. Added bounded retries (3 attempts, 250 ms exponential backoff) in `GuestScreen::released` for transient `NotConnected` (agent computers), `Failed`, and `ScreenOutcome::Failed`, with per-computer generation cancellation tokens so a newer `driving` take-over, newer `released` hand-back, `Superseded`/`Unsupported` outcome, or `shutdown` cancels retries immediately, and recorded span outcome/attempt fields once on exit.

## How it was found

Code inspection of teammate wake and screen hand-back flows following reports of stalled teammates after credential/approval responses and screen returns.

## Prevention

- Added unit tests in `services/agent_harness_service/src/computers/agent_wake/messages/test.rs` covering all three password/approval wake causes, ignoring non-wake events, and wire decoding / malformed payload handling across all three topics.
- Added unit tests in `services/agent_harness_service/src/computers/screen/guest_screen/test.rs` covering recovery from transient `NotConnected`/`Failed`/`TimedOut`, bounded retries on persistent failure, immediate cancellation on superseding `driving`/`released`, `Superseded`/`Unsupported` stop, and immediate `shutdown` cancellation.

## Prior art

- `#13363` (`3cc80f6c564`): fixed teammate hand-back wakes and captcha retries on the runtime side.
- `#14175` (`d5c4f8a3de0`): moved screen take-over and hand-back onto typed guest commands (`GuestScreen` / `ScreenCommand::Release`).
