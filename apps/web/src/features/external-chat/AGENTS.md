# External chat

## What it is

Shareable external chats (`external_chat` entity, WhatsApp today) at
`/external/chat/:chatId`, backed by DSS `/external-chats`. Reuses
`ChannelMessage` and `ChannelInput` (with Macro-only features disabled) without
channel queries, services, membership, or context.

## Start here

- `core/`: `ChatSummary`, `ChatDetail`, `ChatMessage`, edit eligibility, and
  `MessageData` mapping.
- `providers/index.ts` + `providers/identity.ts`: provider registry (`identity.ts`
  stays lightweight for sidebar/icons/notifications without formatting code);
  add a provider under `providers/<name>/`.
- `primitives/conversation.ts`: optimistic sends, idempotency keys, quiet
  retries, uploads, and read state.
- `views/` + `components/`: conversation layout, `SidePanel` details, media,
  and rich cards.
- `queries/` + `lib/queries/external-chats/` +
  `lib/service-clients/service-storage/external-chats.ts`: wire decoding,
  `external_chat.*` spans, and `external_chat_changed` gateway sync.
- `external-chat.tsx` + `external-chat-entry.tsx`: production host and
  `enable-whatsapp-linked` route gate.

## Scope & boundaries

- Owns: external chat timeline, composer, details panel, and message actions.
- Not here: provider pairing/account management/chat discovery →
  `features/whatsapp-linked`; External shell & provider sidebar →
  `features/external-view`.

## Gotchas

- **Untrusted input (XSS/injection):** Received text is untrusted —
  `providers/whatsapp` (`whatsappToMarkdown`) escapes punctuation to `&#NN;` so
  sender-typed Markdown/HTML/Macro tags never execute. Sender-supplied links in
  rich cards survive decoding only as `http(s)` (`webLink`).
- **Refetching timelines:** Always refresh via `invalidateExternalChatMessages`
  (a plain refetch cancels an in-flight older page); waits up to 10 s before
  cancelling a hung page. Reads do not poll (gateway pushes + one 3 s fallback
  after open); only in-flight sends poll.
- **Auth & writes:** Viewing uses Macro entity sharing; sending uses the
  viewer's own connected provider account (`sendReason` from DSS). Direct chats
  allow only their owner to send. Keep one idempotency key per draft until DSS
  records it so quiet retries never duplicate messages.
- **Scroll anchoring:** WebKit lacks CSS scroll anchoring (`overflow-anchor: none`),
  so scrolled-up timelines hold position via `captureFirstVisibleScrollAnchor`
  in a `ResizeObserver`. Keep media items memoized and reserve DSS dimensions
  so refetches/media loads do not jump scroll.
- **Channel row quirks:** Row actions are getters (`ChannelMessage` reads once
  per row). `chatMessageData` passes no attachments (inline media renders via
  `InboundMedia` / `MediaPreview` with `onError` unavailable state).
  `Create task` sets no Source (no `external_chat` reference type).
- **Telemetry:** Use `external_chat.*` spans with `external_chat.id`; keep
  phone numbers and message bodies out of telemetry.

## Checks

From `apps/web`:

- `bunx vitest run --project app src/features/external-chat src/features/whatsapp-linked src/features/external-view`
- `bunx vitest run src/features/channel` (shared rows/composer)
- `bun run test:functional -- 'whatsapp-linked.spec.ts$'`
- `bun run check`

## Related

- `docs/architecture/external-chats.md` · `docs/agent-guide/external.md`
