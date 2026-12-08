# Discussion entry

The phone Discussion entry and sheet shared by projects, tasks, and company
records. The owning surface supplies `EntityConversation` presentation and
permissions; desktop discussion stays inline and never uses this.

## Scope

- Not here: fetching, paging, permissions, and thread rendering stay in the
  existing conversation owner.

## Gotchas

- Show loaded commenters as the avatar group beside View discussion; never show
  an overall comment count.
- Render avatars through channel `SenderIcon` with `MessageProvider` and
  `interactive={false}`, so photos, bot marks, guests and fallbacks match.
- Surviving replies stay reachable when every root is deleted; Start a
  discussion shows only when no messages remain and posting is allowed.
  View-only readers see the access notice instead.
- Entity conversations say messages and replies; anchored annotations and the
  legacy PR review renderer keep "comment".
- Keep the composer draft when the sheet closes; focus only after a user opens
  an empty discussion.
- Open at the half-height snap (`MobileDrawer.FixedContent fitSnapPoint`,
  `KeyboardFooter`); dragging between snaps never remounts the thread.
- Expand to full height while the keyboard is open and stay there after it
  closes; reserve the translated sheet area so the pinned input stays visible.
- Force the thread to the bottom only on opening, sending, and keyboard changes
  without a linked target; never on resize or paging.
- Land on a linked message only once the sheet rests open
  (`LandOnLinkedMessage`): while it opens, rows have heights they will not keep.

## Checks

- `bun run test src/components/discussion src/lib/core/messages src/components/app/mobile`
  (from `apps/web`)
