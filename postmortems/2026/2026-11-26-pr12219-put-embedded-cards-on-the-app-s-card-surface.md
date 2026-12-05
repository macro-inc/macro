---
pr: 12219
title: "fix(ui): put embedded cards on the app's card surface"
date: 2026-11-26
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/components/ui/components/Card.docs.tsx"
  - "apps/web/src/components/ui/components/Card.test.tsx"
  - "apps/web/src/components/ui/components/Card.tsx"
  - "apps/web/src/features/account-manager/account-manager-card-frame.tsx"
  - "apps/web/src/features/account-manager/account-manager-card.tsx"
  - "apps/web/src/features/agent-cards/components/kit/card.tsx"
  - "apps/web/src/features/agent-interactions/components/PermissionCard.tsx"
  - "apps/web/src/features/agent-interactions/components/PermissionOptions.tsx"
  - "apps/web/src/features/agent-reviews/components/import-plan-card.tsx"
  - "apps/web/src/features/block-database/component/DatabaseCardSkeleton.tsx"
  - "apps/web/src/features/block-database/document-database.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/BotCredential.tsx"
  - "apps/web/src/features/external-chat/components/rich-cards.tsx"
  - "apps/web/src/features/routines/components/routine-editor.tsx"
  - "apps/web/src/features/routines/components/template-card.tsx"
  - "apps/web/src/features/routines/views/routine-template-view.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/CursorSystemNotification.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipView.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipView.tsx"
severity: user-facing
source: enriched
---

# fix(ui): put embedded cards on the app's card surface

[#12219](https://github.com/macro-inc/macro/pull/12219), merged 2026-11-26.

## Symptom

Routine templates unfurled in messages used a faint custom frame that differed from the same cards in Discover and Routines.

## Root cause

Embedded card renderers defined their own fill and borders instead of drawing from the shared card surface.

## Fix

Add a raised variant to `components/ui/components/Card.tsx` using the composer surface and migrate embedded cards to it. Align those cards' primary actions with shared button variants.

## How it was found

_not recorded_

## Prevention

`components/ui/components/Card.test.tsx` and `MagicChipView.test.tsx` cover raised rendering and embedded chips.

## Prior art

- [#10939](https://github.com/macro-inc/macro/pull/10939): Moved agent chat cards to the shared Card component.
