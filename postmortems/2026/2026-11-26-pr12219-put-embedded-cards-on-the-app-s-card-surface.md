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
source: backfilled
---

# fix(ui): put embedded cards on the app's card surface

[#12219](https://github.com/macro-inc/macro/pull/12219), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

A routine template linked in a channel message unfurls into a card with its own faint border and a near-background fill, so it doesn't look like the app's other cards: the Discover and Routines cards sit on the composer surface. Other cards embedded in messages, documents and pages had the same one-off frames.

## Fix

`Card` gains a `raised` variant: the composer surface (fill, glass rim, shadow) at the card radius, with an edge on touch, exactly what the Routines page already drew by hand. Embedded cards use it instead of restyling themselves.

```
card in a message, document or page   -> Card variant="raised"
hand-built card in an agent chat      -> Card variant="filled" depth={3}  (existing rule)
```

In dark themes `edge-muted` is the same color as the raised fill, so lines inside a raised card use `edge-divider`; `Card.Footer` does this itself.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/Card.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipView.test.tsx`

## Prior art

_not recorded_
