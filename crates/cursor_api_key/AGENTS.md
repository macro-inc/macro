# cursor_api_key

A user's Cursor API key, the per-user secret `@cursor` sessions run on: KMS
encryption (`src/cipher.rs`) and row storage (`src/store.rs`). The crate doc
comment in `src/lib.rs` has the threat model.

## Checks

- `cargo test -p cursor_api_key`

## Gotchas

- `cipher::CursorApiKey` redacts its `Debug` and zeroizes on drop; a decrypted
  key must become an HTTP header and be dropped, never held for a session's
  lifetime.
- Deleting a row does not revoke anything at Cursor: any "disconnect" surface
  must say so explicitly.
