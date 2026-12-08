# whatsapp-linked

Personal WhatsApp device linking (External, `enable-whatsapp-linked`): QR
pairing, listing chats, starting new ones, and one-click adding into shareable
external chats. One linked account at a time.

## Scope

- Not here: the chat timeline and sending → `features/external-chat`; the
  External shell → `features/external-view`; queries →
  `lib/queries/whatsapp-linked`; backend →
  `crates/comms/whatsapp/whatsapp_linked` (wire types are generated from it).

## Gotchas

- Keep QR and pairing codes inside `ph-no-capture`, in `gcTime: 0` queries
  that are never persisted, encoded locally with `uqr`: never sent to an image
  service, a URL, or a log. `whatsapp.*` spans carry no server error bodies or
  pairing material.
- `core/add.ts` words every `LinkedError` code, with no catch-all.
- Keep the server's chat order and its `canAdd`/`cannotAddReason` flags.
  Adding grants access only to the owner; later sharing uses ShareModal, and
  viewing never requires WhatsApp membership.
- QR auto-roll (`primitives/pairing-flow.ts`) runs only while the tab is
  visible and under `AUTO_ROLLS`; a pairing that resolves after Cancel is
  cancelled at once.

## Checks

- `bun run test:functional -- 'whatsapp-linked.spec.ts$'` (from `apps/web`)
