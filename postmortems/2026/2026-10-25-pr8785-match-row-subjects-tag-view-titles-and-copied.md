---
pr: 8785
title: "fix(email): match row subjects, tag view titles, and copied thread links"
date: 2026-10-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.test.ts"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/entity/tests/entity-title.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): match row subjects, tag view titles, and copied thread links

[#8785](https://github.com/macro-inc/macro/pull/8785), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

Outlook QA found three places where Mail shows the wrong thing.

- An email row showed `Re: hello from my outlook to your outlook`, while the open thread's header showed the subject without `Re:`.
- After you pick a tag in the sidebar, the header still read `All`.
- **Copy Link** on a thread copied `/app/email/<id>`. The router decodes that path as the legacy content route, so the link did not open the thread in Mail and did not paste as an email mention.

## Fix

- Email rows title the thread with `displaySubject`, the helper the thread header uses. It drops repeated leading `Re:` prefixes. A blank subject now reads `[No subject]` in rows, as it does in the header, instead of `(No Subject)`.
- While the thread loads, the detail breadcrumb applies the same helper to the row's name, so the title no longer changes when the thread arrives.
- `EmailViewContext` exposes `tagViewTitle`, the names of the selected tags while they scope All. The header and the wide breadcrumb show it in place of `All`. A tag filter on another tab keeps that tab's title.
- **Copy Link** copies `/app/mail/<id>` from a list row, the thread's title menu, the Share dialog, and a reminder notification. `buildSimpleEntityUrl` maps the `email` type to the `mail` route segment beside `routine` to `routines`, so the link decodes to the `mail-thread` route and resolves as an email mention. Desktop middleware and the touch legacy route already send `/app/email` to the same thread, so older links keep working.
- Each reported fix has a behavior test that fails on main. `docs/agent-guide/email.md` describes the new behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/entity/extractors-notification/notification-copy-link.test.ts`
- `apps/web/src/features/entity/tests/entity-title.test.tsx`
- `apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts`

## Prior art

_not recorded_
