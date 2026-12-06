# whatsapp-linked

Personal WhatsApp device linking (External, `enable-whatsapp-linked`): QR
pairing, listing chats, starting new ones, and one-click adding into shareable
external chats. One linked account at a time.

## Start here

- `whatsapp-linked.tsx` + `context/whatsapp-linked-context.tsx`: production
  wiring and the fakeable capability contract.
- `views/whatsapp-page.tsx`: account states, chat sections, and dialogs.
- `components/new-chat-dialog.tsx` + `core/new-chat.ts`: E.164 normalization
  and number lookup polling.
- `core/pairing.ts` + `primitives/pairing-flow.ts`: the pairing state machine
  and bounded auto-roll of expired QR codes.

## Boundaries

- Not here: the chat timeline and sending (`features/external-chat`), the
  External shell (`features/external-view`), queries
  (`lib/queries/whatsapp-linked`), and the backend (`crates/comms/whatsapp/whatsapp_linked`).

## Gotchas

- Keep QR and pairing codes inside `ph-no-capture`, in `gcTime: 0` queries
  that are never persisted, encoded locally with `uqr`: never sent to an image
  service, a URL, or a log. `whatsapp.*` spans carry no server error bodies or
  pairing material.
- `core/pairing.ts` matches pairing states exhaustively and `core/add.ts`
  words every `LinkedError` code, with no catch-all. Wire types are generated
  from `crates/comms/whatsapp/whatsapp_linked`, never hand-typed.
- Keep the server's chat order and its `canAdd`/`cannotAddReason` flags.
  Adding grants access only to the owner; later sharing uses ShareModal, and
  viewing never requires WhatsApp membership.
- Auto-roll runs only while the tab is visible and under `AUTO_ROLLS`; a
  pairing that resolves after Cancel is cancelled at once.

## Checks

From `apps/web`:

- `bunx vitest run --project app src/features/whatsapp-linked`
- `bun run test:functional -- 'whatsapp-linked.spec.ts$'`
