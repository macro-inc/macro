---
pr: 8713
title: "fix(email): address Outlook QA findings from dev"
date: 2026-10-30
area: "email"
crates:
  - "email_api_client"
  - "web"
paths:
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/email-message/core/email-user.test.ts"
  - "apps/web/src/features/email-message/core/email-user.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/email-thread.test.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/thread-action-adapter.tsx"
  - "apps/web/src/features/email-thread/views/email-participants.test.tsx"
  - "apps/web/src/features/email-thread/views/email-participants.tsx"
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/features/entity/tests/entity-email-participants.test.tsx"
  - "apps/web/src/features/settings/browser-test/fixture.tsx"
  - "apps/web/src/features/settings/email-settings.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/queries/email/inbox-email.test.tsx"
  - "apps/web/src/lib/queries/email/inbox-email.ts"
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): address Outlook QA findings from dev

[#8713](https://github.com/macro-inc/macro/pull/8713), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Outlook QA passes on dev (Oct 23 and Oct 24) found bugs that came in with the Outlook integration (#7461) and its follow-ups. This PR fixes the ones with a clear root cause in the web client and the Outlook snippet. The rest are planned in the Oct 24 Outlook bug plan and owned by other PRs. Main has since fixed the settings operations URL, the Outlook signature import, the Email accounts description, and the 100 ms pick delay, so this PR no longer changes them.

## Fix

- **"Me" on Outlook threads and rows (OM1, OL1, Q2-2, L37).** The thread view and mail rows compared participants against the Macro login (`useEmail()`). On Outlook mail, the thread labelled the Gmail identity "Me", and Sent and Draft rows showed the sender's display name where Gmail rows show "me". Both now resolve "me" from the inbox that owns the thread, through `useInboxEmail` in `@queries/email/inbox-email`, which reads the cached links query. Until that inbox's address is known, nothing is "me" and sender actions target no one. That covers links still loading, offline with no cache, a failing inbox list, and a thread whose inbox id has not loaded. It never falls back to the Macro login. Every "me" check compares addresses case-insensitively, as the backend does.
- **Outlook reply snippets (OL2, L38).** Graph's `bodyPreview` starts at the top of the whole body, so reply rows previewed the quoted message and its From/Sent headers. The Outlook snippet now comes from the reply-only text (the `body_replyless` extraction), falling back to `bodyPreview`. This applies to newly synced messages; #8801 backfills existing rows.
- **Typed recipients (OM2, Q3-1).** `RecipientSelector` only offered a typed address when the whole input was a valid email. `qa-nobody@example.com,` stayed raw text and the draft saved an empty To. A trailing comma or semicolon now adds the complete addresses before it, once each regardless of case. An address that is already a recipient clears from the field instead of staying as text. A picker that takes no custom addresses adds only known ones this way.
- **Google-only settings copy (M33b).** The Calendar accounts row, its description in Email settings, and the team sharing description now name both providers, or neither.
- **Agent guide.** `email.md` describes recipient commit and the pick-then-type check; `calendar.md` names the Calendar accounts row.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/core/email-user.test.ts`
- `apps/web/src/features/email-thread/core/thread-messages.test.ts`
- `apps/web/src/features/email-thread/email-thread.test.tsx`
- `apps/web/src/features/email-thread/views/email-participants.test.tsx`
- `apps/web/src/features/entity/tests/entity-email-participants.test.tsx`
- `apps/web/src/features/settings/browser-test/fixture.tsx`
- `apps/web/src/lib/core/component/RecipientSelector.test.tsx`
- `apps/web/src/lib/queries/email/inbox-email.test.tsx`

## Prior art

_not recorded_
