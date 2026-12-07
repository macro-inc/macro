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
source: enriched
---

# fix(email): match row subjects, tag view titles, and copied thread links

[#8785](https://github.com/macro-inc/macro/pull/8785), merged 2026-10-25.

## Symptom

Mail rows and thread headers could show different subjects. Tag views could still say All, and a copied thread link could resolve as legacy content.

## Root cause

Rows used their own subject formatting, the header ignored the tag view title, and the link builder used the legacy email segment.

## Fix

`EmailDetailView.tsx` and row title extraction share `displaySubject`. `EmailHeader.tsx` reads the selected tag view title. The link builder uses the Mail thread route.

## How it was found

Outlook QA identified the subject, tag title, and copied-link behavior.

## Prevention

`apps/web/src/features/email-view/email-view-context.test.tsx`, `apps/web/src/features/entity/tests/entity-title.test.tsx`, and `apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts` cover these cases.

## Prior art

None found.
