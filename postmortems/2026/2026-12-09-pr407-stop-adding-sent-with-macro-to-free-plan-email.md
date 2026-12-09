---
pr: 407
title: "fix(email-compose): stop adding \"Sent with Macro\" to free-plan email"
date: 2026-12-09
area: "email-compose"
crates:
  - "web"
  - "marketing"
  - "lexical-core"
paths:
  - "apps/marketing/src/app/routes/RoutePricing.tsx"
  - "apps/marketing/src/features/setup/components/PlanComparison.tsx"
  - "apps/marketing/src/features/setup/core/planComparison.ts"
  - "apps/marketing/src/routes/posts/entries/macro-vs-clickup/index.tsx"
  - "apps/web/src/features/email-compose/components/draft-load-states.tsx"
  - "apps/web/src/features/email-compose/components/macro-signature-button.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/core/constants.ts"
  - "apps/web/src/features/email-compose/core/draft-editor-html.test.ts"
  - "apps/web/src/features/email-compose/core/draft-editor-html.ts"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/capabilities.ts"
  - "apps/web/src/features/email-compose/undo-send.ts"
  - "apps/web/src/features/email-compose/views/compose-body.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/onboarding/components/plan-comparison.tsx"
  - "apps/web/src/features/onboarding/core/plan-comparison.ts"
  - "apps/web/src/features/paywall/plans.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "apps/web/src/lib/core/constant/PaywallState.tsx"
  - "apps/web/tests/email-e2e/compose-body.spec.ts"
  - "apps/web/tests/email-e2e/ledger/functions.tsv"
  - "apps/web/tests/email-e2e/ledger/manifest/compose.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/functional/email-draft-reply/fixture.tsx"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/login.md"
  - "packages/lexical-core/nodes/WatermarkNode.ts"
severity: user-facing
source: written
---

# fix(email-compose): stop adding "Sent with Macro" to free-plan email

[#407](https://github.com/macro-inc/macro-internal/pull/407).

## Symptom

Every email sent from an account without a paid plan ended with a "-- Sent with Macro" line, on new messages, replies, forwards and Send Later. The line could not be removed except by upgrading, and the product no longer wants it on any plan.

## Root cause

Both composers appended an undeletable Lexical `WatermarkNode` to the body at send and at Send Later save whenever `hasPaidAccess()` was false. Send Later saved the node into the stored draft, so a draft reopened later carried it back into the editor, where its `remove()` is a no-op and the person could not delete it.

## Fix

The composers no longer append the line or show its preview and upgrade button, and the plan check, the constant, the paywall entry and the append/remove helpers are gone. A saved draft entering the editor passes through `draftEditorHtml`, which now drops an old `data-watermark` span and the block it leaves empty, so a draft saved before this change neither shows nor sends it. The plan comparisons, the pricing page and a blog post no longer list the line as a free-plan limit.

## How it was found

A product decision to let every plan send email with only the person's own signature.

## Prevention

`draft-editor-html.test.ts` and `email-composer.test.ts` fail if a draft saved with the line seeds or sends it, and the email browser suite asserts that a message sent without a paid plan reaches the provider without "Sent with Macro".

## Prior art

- [#581](https://github.com/macro-inc/macro/pull/581): added the "Sent with Macro" line for accounts without a paid plan.
- [#2336](https://github.com/macro-inc/macro/pull/2336) postmortems/2026/2026-04-01-pr2336-prevent-duplicate-sent-with-macro-watermarks-on.md: an early return skipped the append's cleanup and stacked watermark nodes; the append-then-clean-up pattern this change removes.
- [#10231](https://github.com/macro-inc/macro/pull/10231) postmortems/2026/2026-11-10-pr10231-keep-the-watermark-below-long-replies.md: kept the watermark preview below long replies, the `shrink-0` rule kept here for the reply editor.
- [#10907](https://github.com/macro-inc/macro/pull/10907) postmortems/2026/2026-11-16-pr10907-send-replies-whose-first-block-has-no-text.md: taught the written-content check to ignore a saved watermark; reopened drafts now drop it before that check runs.
