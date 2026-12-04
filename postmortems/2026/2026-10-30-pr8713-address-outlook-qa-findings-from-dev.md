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
source: enriched
---

# fix(email): address Outlook QA findings from dev

[#8713](https://github.com/macro-inc/macro/pull/8713), merged 2026-10-30.

## Symptom

Outlook threads and rows could label the wrong identity as Me, reply previews could show
quoted headers, and a typed recipient with a trailing separator could be omitted.

## Root cause

Thread identity used the app login instead of the owning inbox. Outlook snippets used
the whole-body preview, and `RecipientSelector` required the entire typed string to be
one valid address.

## Fix

`apps/web/src/lib/queries/email/inbox-email` supplies the owning inbox address for
thread and row identity comparisons. The Outlook mapper prefers reply-only text.
`RecipientSelector` commits complete addresses before trailing separators, and calendar
settings copy covers both providers.

## How it was found

Development QA reproduced the Outlook issues, including a thread labeling the login as
Me while its inbox list failed to load.

## Prevention

`apps/web/src/lib/queries/email/inbox-email.test.tsx`,
`src/features/email-thread/email-thread.test.tsx`, and related participant tests cover
inbox identity. `src/lib/core/component/RecipientSelector.test.tsx` covers typed
recipients and `crates/email_api_client/src/outbound/outlook/test.rs` covers reply
snippets.

## Prior art

- [#7461](https://github.com/macro-inc/macro/pull/7461): Introduces the Outlook integration where the issues were observed.
