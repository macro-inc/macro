# Discussion entry

The phone Discussion entry and sheet shared by projects, tasks, and company
records. The owning surface supplies `EntityConversation` presentation and
permissions; desktop discussion stays inline and never uses this. Also the
page jump button for long pages that end in a discussion.

## Start here

- `discussion-preview.ts`: picks the newest root and folds loaded commenters.
- `discussion-entry.tsx`: the card and the empty entry.
- `mobile-discussion.tsx`: drawer, keyboard focus, local draft, and opening a
  linked comment.
- `page-jump-button.tsx`: jumps to either end of a long page; one per scroll
  area, inside a positioned box around it.

## Gotchas

- Fetching, paging, permissions, and thread rendering stay in the existing
  conversation owner.
- Show loaded commenters as the avatar group beside View discussion; never show
  an overall comment count.
- Render avatars through channel `SenderIcon` with `MessageProvider` and
  `interactive={false}`, so photos, bot marks, guests and fallbacks match.
- Surviving replies stay reachable when every root is deleted; Start a
  discussion (no avatars) shows only when no messages remain and posting is
  allowed. View-only readers see the access notice instead.
- Entity conversations say messages and replies (Add to the discussion…);
  anchored annotations and the legacy PR review renderer keep "comment".
- Keep the composer draft when the sheet closes; focus only after a user opens
  an empty discussion.
- Open at the half-height snap (`MobileDrawer.FixedContent fitSnapPoint`,
  `KeyboardFooter`); dragging between half, full, and dismissed never remounts
  the thread.
- Expand to full height while the keyboard is open and stay there after it
  closes; reserve the translated sheet area so the pinned input stays visible.
- Force the thread to the bottom only on opening, sending, and keyboard changes
  without a linked target; never on resize or paging.
- Land on a linked message only once the sheet rests open
  (`LandOnLinkedMessage`): while it opens, rows have heights they will not keep.
- The page jump button sits left of the content column the host passes as
  `column`, in every view; its arrow follows the scroll direction.

## Checks

From `apps/web`:

- `bun run test src/components/discussion src/lib/core/messages src/components/app/mobile`
