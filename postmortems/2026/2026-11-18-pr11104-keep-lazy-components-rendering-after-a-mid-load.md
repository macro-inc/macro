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
source: backfilled
---

# fix(web): keep lazy components rendering after a mid-load unmount

[#11104](https://github.com/macro-inc/macro/pull/11104), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A poll card in a channel could render its header over an empty body for good:
no options, no loading state, no error, nothing to click. The form's data loaded
fine (detail and tally both returned), and no client error was reported.

The cause is Solid's `lazy()`, which every block component (the form block
included) and many views and menus are loaded through. In solid-js 1.9.14, and
still in the latest 1.9.19:

- The first instance that renders a lazy component creates one load resource and
  owns it. Every later instance reads that same resource and registers its own
  `<Suspense>` on it.
- If the owning instance unmounts while the module is still loading, the
  resource's cleanup releases **every** reader's `<Suspense>` and drops the load.
  The surviving instances leave their fallback and render `""` forever.

In the app: open a chat whose form-block code isn't loaded yet. Poll A's card
mounts, then poll B's. Scroll so poll A leaves the virtualized list. When the
code arrives, poll B keeps an empty box. Its reserved 470px body with no children
matches the reported card exactly.

1.9.14 also forgets the loaded component whenever any instance unmounts, so a
remount flashes its fallback (solidjs/solid#4118, fixed upstream in 1.9.19 by
#4135). That fix doesn't cover the mid-load case above, which still renders
empty on 1.9.19, so a version bump isn't enough.

## Fix

- `@core/util/lazy` (`apps/web/src/lib/core/util/lazy.tsx`): same call shape and
  `.preload()` as Solid's `lazy()`. Only the module promise and the loaded
  component are shared. An instance mounted after the load renders at once; one
  mounted during it waits on its own resource, so unmounting it affects no other
  instance. A failed load is forgotten, so the next mount retries.
- Every Solid `lazy` import in `apps/web` (60 files: all block definitions, routes,
  views, menus, tool handlers) now uses the helper. `lazyNamed` and the
  `BlockComponent` type follow it. The calendar event preview uses `lazyNamed`
  instead of a hand-written named-export wrapper.
- ast-grep `ts-no-solid-lazy` / `tsx-no-solid-lazy` (error) ban importing `lazy`
  from `solid-js` in `apps/web`, with rule tests. The add-block guide and the
  startup-bundle rule point at the helper.

Regression tests (`apps/web/src/lib/core/util/lazy.test.tsx`) cover an instance
that outlives the one that started the load, a remount after the load, and
preload. The first two fail against Solid's `lazy()` (commit `a0212b6`) and pass
with the helper.

Follow-up: `apps/marketing` still imports Solid's `lazy()` in 12 files. It can't
import `@core` and is outside this rule's scope.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/ImperativeDialog.test.tsx`
- `apps/web/src/features/channel/Call/discussion/browser-test/call-overlay.tsx`
- `apps/web/src/features/email-view/components/EmailReader.test.tsx`
- `apps/web/src/features/settings/computers/browser-test/main.tsx`
- `apps/web/src/lib/analytics/posthog.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/core/util/lazy.test.tsx`
- `apps/web/src/lib/split-router/tests/solid.test.tsx`
- `rules/ast-grep-tests/ts-no-solid-lazy-test.yml`
- `rules/ast-grep-tests/tsx-no-solid-lazy-test.yml`

## Prior art

_not recorded_
