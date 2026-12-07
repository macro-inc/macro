# channel-notification-stacks

The desktop channel gutter left of the message column: a bell opens one Unread
list of the channel's notification stacks that were unread when it opened, each
held until its check marks it done (flag `enable-channel-notification-gutter`).

## Start here

- `channel-notification-gutter.tsx`: production wiring that `Channel.tsx` mounts.
- `primitives/channel-notification-stacks.ts`: the gathered list and marking.
- `core/channel-stacks.ts`: stacking (the inbox's `stackNotifications`, without
  reactions), admission, and what a check marks.

## How it works

- The list gathers from `ChannelActiveNotifications` (newest first, at most
  200) and lists nothing until that read's first server answer: a cached answer
  comes first and can be stale.
- That answer lists every notification unread at open: unseen, or read since
  the channel mounted (`primitives/channel-visits.ts`: from 15 s before the
  mount, never before the last leave; a remount within 2 s continues the
  visit). Reads made on this page are timed by `localSeenAt` (this device's
  clock), others by the server's `viewed_at`.
- Later answers add only thread replies and mentions, never new top-level
  messages. A read entry stays listed; one missing from a complete answer
  (under the limit) was done elsewhere and leaves.
- A check removes its entry at once and marks done every notification in the
  inbox stacks sharing its key or a notification (`notificationsToMarkDone`),
  so the whole stack leaves Home. A failed mark restores it with a toast.
- The read waits for a non-touch device, no call panel, and rows on screen.

## Gotchas

- Create `createChannelNotificationGutter` as the channel mounts: its mount
  time and the last leave bound which reads count as unread at open.
- Docked as a `Card` when the gutter is at least 240px wide, a popover below
  that, hidden under 72px.
- Toggle and list show only while something is listed (or to offer Retry),
  never while the read loads.
- Labels break anywhere (`wrap-anywhere`) and clamp to two lines; a long
  address must never widen the row, or the scroller cuts it off.
- Apply `withLocalOverrides` to every read: bulk done applies overrides at
  once, and without them marked stacks stay until the refetch.

## Checks

From `apps/web`:

- `bunx vitest run src/features/channel-notification-stacks src/features/channel src/lib/queries/channel`
- `bunx playwright test --config src/features/channel-notification-stacks/browser-test/playwright.config.ts`
