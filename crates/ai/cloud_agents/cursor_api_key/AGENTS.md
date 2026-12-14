# cursor_api_key

A user's Cursor API key, the per-user secret `@cursor` sessions run on: KMS
encryption through `macro_kms` (`src/cipher.rs`: `DirectCipher` under purpose
`cursor-api-key`, bound to the trimmed Macro user id) and row storage
(`src/store.rs`). The crate doc comment in `src/lib.rs` has the threat model.

## Checks

- `just rust-test -p cursor_api_key`

## Gotchas

- `src/cipher/test.rs`'s first test pins the exact KMS context existing rows
  carry; changing it makes every stored key unreadable.
- `CursorApiKeyCipher::writer` is for the authentication service, which
  registers keys; the agent harness uses `reader` (decrypt-only, with the key
  each row recorded). Keep that split: the harness role has no `kms:Encrypt`.
- `cipher::CursorApiKey` redacts its `Debug` and zeroizes on drop; a decrypted
  key must become an HTTP header and be dropped, never held for a session's
  lifetime.
- Deleting a row does not revoke anything at Cursor: any "disconnect" surface
  must say so explicitly.
