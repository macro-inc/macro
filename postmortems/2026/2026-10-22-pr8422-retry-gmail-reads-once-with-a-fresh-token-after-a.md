---
pr: 8422
title: "fix(email): retry Gmail reads once with a fresh token after a 401"
date: 2026-10-22
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/attachments.rs"
  - "crates/email_api_client/src/domain/service/labels.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "crates/email_api_client/src/domain/service/test.rs"
  - "crates/email_api_client/src/domain/service/test_support.rs"
severity: user-facing
source: backfilled
---

# fix(email): retry Gmail reads once with a fresh token after a 401

[#8422](https://github.com/macro-inc/macro/pull/8422), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

After #7898, revoked Google links still produce about 450 errors a day. Of the residual errors at the inbox-sync handler (`inbox_sync/error_handlers.rs:20`), 210 in 7 days are `AccessTokenFetchFailed: gmail_message: email provider authorization is required` ([logs](https://us5.datadoghq.com/logs?query=service%3Aemail-service-pubsub-workers-prod%20status%3Aerror%20%40filename%3A%22services%2Femail_service%2Fsrc%2Fpubsub%2Finbox_sync%2Ferror_handlers.rs%22%20%40error%3AAccessTokenFetchFailed%2A&from_ts=1791934200000&to_ts=1792539000000&live=false), 10-13 23:30Z to 10-20 23:30Z).

Each of them is a read that Gmail rejected with a 401. The same error is logged in `email_api_client` by operation ([logs](https://us5.datadoghq.com/logs?query=service%3Aemail-service-pubsub-workers-prod%20status%3Aerror%20%40filename%3A%22crates%2Femail_api_client%2Fsrc%2Fdomain%2Fservice.rs%22%20%40error%3A%22email%20provider%20authorization%20is%20required%22&from_ts=1791934200000&to_ts=1792539000000&live=false)):

| Operation | 7 days |
| --- | --- |
| `get_message_ids_for_thread` | 1,568 |
| `get_message` | 417 |
| `list_labels` | 208 |
| `get_attachment` | 123 |
| `list_threads` | 7 |
| `list_changes` | 2 |

The inbox-sync push path accounts for `list_labels` and `list_changes`. In the `list_labels` count, 191 are Gmail 401s and 17 are token-source failures on links that were already marked. Backfill reads account for the rest, about 2,100 a week across 7 links.

Root cause: link-based reads only ever used the cached token. The Redis token cache lives for 3,000 s, so after a user revokes the grant, the cached token keeps being sent and Gmail answers 401. Only a fresh fetch reaches the authentication service, which reports the revoked grant (403 or 404). That report is what makes the token source set `needs_reauth` and send the reauth prompt. So for up to about 50 minutes, every push for the link fails at ERROR, the link is not marked, and the user isn't asked to reconnect. Mailbox (generation-bound) operations already retry with a fresh token; plain reads didn't.

## Fix

- `EmailApiClientServiceImpl::read_with_token` (`domain/service.rs`) runs a read with the cached token. If the read fails with `AuthRequired`, it checks the rate limit again, fetches a fresh token, and retries once. The first rejection isn't logged; the final failure is logged in the calling operation's span as before.
- `list_labels`, `list_changes`, `get_attachment`, `get_message`, `get_message_label_ids`, `list_messages`, `get_message_ids_for_thread`, `get_thread` and `list_threads` go through it. Writes, `get_thread_count`, `get_calendar_parts`, contacts and blocklist are unchanged. A write isn't retried because it may already have taken effect.
- Each of those reads declares `retry_count = 0` on its span, and a retry sets it to 1, so retried reads can be filtered in traces.
- The outcome for a revoked grant: the fresh fetch marks the link on the first rejected read. Later pushes are skipped at DEBUG by the existing `needs_reauth` check, so the error window drops from up to one cache TTL of pushes to one push. If Gmail rejected the cached token for another reason, the fresh token succeeds and the read goes through.
- `FakeTokenSource::with_fresh` lets tests return a different result for fresh fetches. There are three new service tests: a rejected cached token is retried with a fresh one; a revoked grant reported by the fresh fetch stops the read; a rejected fresh token isn't retried again.
- `crates/email_api_client/AGENTS.md`: added a gotcha for the read retry.

## How it was found

_not recorded_

## Prevention

- `cargo nextest run -p email_api_client -p email -p email_service -p calendar_service --all-features`: 1,000 passed, 2 skipped.
- `cargo clippy` on those crates with `--all-features -- -Dwarnings` (as in CI) is clean. `just check` is OK.
- `--all-targets` clippy on `email_api_client` reports one `manual_is_multiple_of` lint in `outbound/gmail/convert/payload/test.rs`. It is already on main and CI doesn't check that target.

## Prior art

_not recorded_
