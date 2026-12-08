# channel-notification-stacks

The desktop channel gutter left of the message column: a bell opens one Unread
list of the channel's notification stacks that were unread when it opened, each
held until its check marks it done (flag `enable-channel-notification-gutter`).

## Start here

- `channel-notification-gutter.tsx`: production wiring that `Channel.tsx` mounts.
- `primitives/channel-notification-stacks.ts`: the gathered list and marking.
- `core/channel-stacks.ts`: stacking (the inbox's `stackNotifications`, without
  reactions), admission, and what a check marks.

## Gotchas

- Create `createChannelNotificationGutter` as the channel mounts: its mount
  time and the last leave (`primitives/channel-visits.ts`) bound which reads
  count as unread at open.
- List nothing until `ChannelActiveNotifications` gives its first server
  answer: a cached answer comes first and can be stale.
- Reads made on this page are timed by `localSeenAt` (this device's clock),
  others by the server's `viewed_at`.
- Later answers add only thread replies and mentions, never new top-level
  messages. A read entry stays listed; one missing from a complete answer
  (under the limit) was done elsewhere and leaves.
- A check marks done every notification in the inbox stacks sharing its key or
  a notification (`notificationsToMarkDone`), so the whole stack leaves Home. A
  failed mark restores the entry with a toast.
- Apply `withLocalOverrides` to every read: bulk done applies overrides at
  once, and without them marked stacks stay until the refetch.
- Toggle and list show only while something is listed (or to offer Retry),
  never while the read loads.

## Checks

From `apps/web`:

- `bunx vitest run src/features/channel-notification-stacks src/features/channel src/lib/queries/channel`
