# External chat

Shareable external chats (`external_chat`, WhatsApp today) at
`/external/chat/:chatId`, backed by DSS `/external-chats`. Reuses
`ChannelMessage` and `ChannelInput` without channel queries, membership, or
context. Not here: pairing and chat discovery (`features/whatsapp-linked`), the
External shell (`features/external-view`).

## Start here

- `core/`: chat models, edit eligibility, and `MessageData` mapping.
- `providers/index.ts` + `providers/identity.ts`: the provider registry;
  `identity.ts` stays light for sidebar and icons. Add one under
  `providers/<name>/`.
- `primitives/conversation.ts`: optimistic sends, idempotency keys, quiet
  retries, uploads, and read state.
- `external-chat-entry.tsx`: the `enable-whatsapp-linked` route gate.

## Gotchas

- Received text is untrusted: `whatsappToMarkdown` escapes punctuation to
  `&#NN;` so sender-typed Markdown, HTML, or Macro tags never execute; links in
  rich cards survive decoding only as `http(s)` (`webLink`).
- Refresh timelines via `invalidateExternalChatMessages`: a plain refetch
  cancels an in-flight older page. Reads don't poll (gateway pushes plus one
  3 s fallback after open); only in-flight sends poll.
- Viewing uses Macro entity sharing; sending uses the viewer's own connected
  account (`sendReason` from DSS). Only a direct chat's owner may send.
- Keep one idempotency key per draft until DSS records it, so quiet retries
  never duplicate messages.
- WebKit lacks CSS scroll anchoring: scrolled-up timelines hold position via
  `captureFirstVisibleScrollAnchor` in a `ResizeObserver`. Keep media memoized
  and reserve DSS dimensions so refetches and media loads never jump.
- Row actions are getters (`ChannelMessage` reads them once per row).
  `chatMessageData` passes no attachments; inline media renders via
  `InboundMedia`. `Create task` sets no Source.
- Spans are `external_chat.*` with `external_chat.id`; never put phone numbers
  or message bodies in telemetry.

## Checks

From `apps/web`:

- `bunx vitest run --project app src/features/external-chat src/features/whatsapp-linked src/features/external-view`
- `bunx vitest run src/features/channel` (shared rows and composer)
- `bun run test:functional -- 'whatsapp-linked.spec.ts$'`

Docs: `docs/architecture/external-chats.md`, `docs/agent-guide/external.md`.
