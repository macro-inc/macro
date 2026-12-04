# whatsapp-linked

## What it is

Personal WhatsApp device linking (External → WhatsApp, gated behind
`enable-whatsapp-linked`): QR pairing, listing WhatsApp chats, starting new
chats, and one-click adding into shareable external chats (`POST /external-chats`).

## Start here

- `whatsapp-linked.tsx` + `context/whatsapp-linked-context.tsx`: production
  wiring and fakeable capability contract.
- `views/whatsapp-page.tsx`: account states, chat sections, and pairing/confirm
  dialogs.
- `components/conversation-sections.tsx` + `core/chat.ts`: Direct messages /
  Groups / per-community sections (shared with External's sidebar) and row copy.
- `components/new-chat-dialog.tsx` + `core/new-chat.ts`: E.164 normalization,
  number lookup polling (`GET /whatsapp/lookups/{id}`), and add/open flow.
- `components/history-import-prompt.tsx` + `core/history-import.ts`: desktop-only
  bottom-right prompt to request history import (`POST /whatsapp/history-import`).
- `core/pairing.ts` + `primitives/pairing-flow.ts`: pairing state machine and
  bounded auto-roll for expired QR codes.

## Scope & boundaries

- Owns: WhatsApp account page, QR pairing, one-click add, and New chat dialog.
  One linked account at a time (switch by Disconnect → Connect).
- Not here: chat timeline & sending → `features/external-chat`; External shell
  & sidebar → `features/external-view`; HTTP/queries →
  `lib/service-clients/service-storage/whatsapp-linked.ts` &
  `lib/queries/whatsapp-linked`; backend → `crates/whatsapp_linked`.

## Gotchas

- **Pairing security & privacy:** Keep QR/pairing codes inside `ph-no-capture`,
  never-persisted `gcTime: 0` queries, encoded locally with `uqr` (never sent to
  an image service, URL, or log). Record `whatsapp.*` spans via `safeFetch`
  without server error bodies or pairing material.
- **Exhaustive state & error handling:** `core/pairing.ts` matches DSS pairing
  states exhaustively and `core/add.ts` words every DSS `LinkedError` code (no
  catch-all fallback). Wire types come from `@service-storage/generated/schemas`
  — regenerate from `crates/whatsapp_linked`, never hand-type.
- **Order & sharing:** Preserve DSS's `GET /whatsapp/chats` sort order and
  `canAdd`/`cannotAddReason` flags (communities themselves are not addable;
  self-chat is not addable). Adding grants access only to the owner; later
  sharing uses ShareModal and viewing never requires WhatsApp membership.
- **Auto-roll & cancel race:** `pairing-flow.ts` auto-rolls expired QR codes
  only while the tab is visible and under `AUTO_ROLLS`; cancel any pairing that
  resolves after Cancel immediately.

## Checks

From `apps/web`:

- `bunx vitest run --project app src/features/whatsapp-linked`
- `bun run test:functional -- 'whatsapp-linked.spec.ts$'`

## Related

- `.agents/rules/web/architecture.md` (FE-33) · `docs/agent-guide/external.md`
