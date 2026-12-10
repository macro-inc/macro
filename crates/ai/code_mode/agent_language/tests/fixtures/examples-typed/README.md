# Type-correct section 8 examples

Copies of `../examples/*.ts` for the TypeScript-checker oracle
(`crates/ai/code_mode/agent_language/harness/oracle-checker.ts`). The originals analyze but
two of them do not type-check against the real SDK, and the oracle needs
TypeScript's static types to be sound. Only these differ from the originals:

- `example05.ts`: `latest.body()` is `string | undefined`, so the preview is
  `((await latest.body()) ?? '').slice(0, 300)`; `threads` is annotated
  `EmailThread[]` because the closure in `threads[index]` defeats inference
  under `noImplicitAny`.
- `example10.ts`: `webUrl` is not on every search-hit class (`CalendarEvent`,
  `Company`), so the `url` field is dropped.

The analyzer tests and their `.report` files use `../examples/`; keep them
unchanged and copy any new example here, fixed minimally if it does not
type-check.
