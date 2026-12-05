---
pr: 11104
title: "fix(web): keep lazy components rendering after a mid-load unmount"
date: 2026-11-18
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/startup-bundle.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/ui/components/ImperativeDialog.test.tsx"
  - "apps/web/src/components/ui/components/InvertUtil.docs.tsx"
  - "apps/web/src/features/block-agent/ui/AgentComposerAddMenu.tsx"
  - "apps/web/src/features/block-ai/definition.ts"
  - "apps/web/src/features/block-calendar/definition.ts"
  - "apps/web/src/features/block-call/definition.ts"
  - "apps/web/src/features/block-canvas/component/CanvasDocument.tsx"
  - "apps/web/src/features/block-canvas/definition.ts"
  - "apps/web/src/features/block-channel/definition.ts"
  - "apps/web/src/features/block-chat/definition.ts"
  - "apps/web/src/features/block-code/component/Block.tsx"
  - "apps/web/src/features/block-code/definition.ts"
  - "apps/web/src/features/block-company/definition.ts"
  - "apps/web/src/features/block-contact/definition.ts"
  - "apps/web/src/features/block-database/component/TopBar.tsx"
  - "apps/web/src/features/block-database/definition.ts"
  - "apps/web/src/features/block-email/definition.ts"
  - "apps/web/src/features/block-fig/definition.ts"
  - "apps/web/src/features/block-form/definition.ts"
  - "apps/web/src/features/block-image/definition.ts"
  - "apps/web/src/features/block-initiative/definition.ts"
  - "apps/web/src/features/block-md/definition.ts"
  - "apps/web/src/features/block-pdf/definition.ts"
  - "apps/web/src/features/block-pipeline/definition.ts"
  - "apps/web/src/features/block-pptx/definition.ts"
  - "apps/web/src/features/block-pr/definition.ts"
  - "apps/web/src/features/block-project/definition.ts"
  - "apps/web/src/features/block-psd/definition.ts"
  - "apps/web/src/features/block-spreadsheet/definition.ts"
  - "apps/web/src/features/block-unknown/component/Block.tsx"
  - "apps/web/src/features/block-unknown/definition.ts"
  - "apps/web/src/features/block-video/definition.ts"
  - "apps/web/src/features/block-write/definition.ts"
  - "apps/web/src/features/channel/Call/discussion/CallDiscussionContent.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-overlay.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/dynamic-ui/DashboardToolView.lazy.ts"
  - "apps/web/src/features/email-view/components/EmailReader.test.tsx"
  - "apps/web/src/features/entity-appearance/components/appearance-glyph.tsx"
  - "apps/web/src/features/external-chat/external-chat-entry.tsx"
  - "apps/web/src/features/routines/definition.ts"
  - "apps/web/src/features/settings/components/connected-runtimes-section.tsx"
  - "apps/web/src/features/settings/components/signature-workspace.tsx"
  - "apps/web/src/features/settings/computers/browser-test/main.tsx"
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/DatabaseToolHandlers.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/FormsHandlers.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/util/lazy.test.tsx"
  - "apps/web/src/lib/core/util/lazy.tsx"
  - "apps/web/src/lib/core/util/lazyNamed.ts"
  - "apps/web/src/lib/split-router/tests/solid.test.tsx"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/lazy-route-views.ts"
  - "apps/web/src/routes/pages.tsx"
  - "docs/guides/add-block.md"
  - "rules/ast-grep-tests/__snapshots__/ts-no-solid-lazy-snapshot.yml"
  - "rules/ast-grep-tests/__snapshots__/tsx-no-solid-lazy-snapshot.yml"
  - "rules/ast-grep-tests/ts-no-solid-lazy-test.yml"
  - "rules/ast-grep-tests/tsx-no-solid-lazy-test.yml"
  - "rules/ast-grep/ts-no-solid-lazy.yml"
  - "rules/ast-grep/tsx-no-solid-lazy.yml"
severity: user-facing
source: enriched
---

# fix(web): keep lazy components rendering after a mid-load unmount

[#11104](https://github.com/macro-inc/macro/pull/11104), merged 2026-11-18.

## Symptom

A channel poll card could show a header over a permanently blank body even though its detail and tally requests succeeded.

## Root cause

The first Solid lazy component instance owned the shared load resource. Unmounting it before the module finished released the surviving instances' Suspense readers.

## Fix

The app's shared `lazy` utility keeps module loading independent of the first component instance. View and block imports use that utility, and the startup rule directs callers to it.

## How it was found

The PR body records successful form requests with no reported client error while the card remained blank.

## Prevention

`core/util/lazy.test.tsx` covers surviving readers after an early unmount. The `ts-no-solid-lazy` and `tsx-no-solid-lazy` ast-grep checks enforce the shared import.

## Prior art

None found.
