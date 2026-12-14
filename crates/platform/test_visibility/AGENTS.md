# test_visibility

## What it is

Shared infrastructure for the hexagonal crate split: one macro,
`test_visible!`, that keeps an item's restricted visibility in a core crate but makes it
`#[doc(hidden)] pub` when the adapter crates' tests need it.

## Start here

- `src/lib.rs`: the macro and how the calling crate's `test-utils` feature
  switches it.

## Scope

- Owns: the visibility switch for test-only access to core internals.
- Not here: test doubles or fixtures; those live in each family's core under
  its `test-utils` feature.

## Boundaries

- Depends on: nothing.
- Used by: `email_core`, `import_core`.

## Checks

- `just rust-check -p test_visibility`

## Gotchas

- The `cfg` in the expansion is evaluated in the calling crate: a user must
  declare its own `test-utils` feature, or the item is only widened under
  `cfg(test)`.
- Use it only for items the adapter crates' tests reach; never for anything
  production code outside the crate calls. Those become plain `pub`.
- Nothing it widens may contain `sqlx::query!`: SQL stays in the outbound
  crate's test code.
