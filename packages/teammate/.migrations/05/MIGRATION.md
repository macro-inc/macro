---
number: 5
title: Say in capabilities/README.md that each capability is a pure, tested function
why: A teammate's own capabilities are now a tested library it reuses. Land refuses a change to one with no test beside it, and myCapabilities lists them with their tests; the starter's capabilities/README.md now shows the (needs, args) shape and the test that goes beside it.
owner_message: >-
  I brought the README in my capabilities folder up to date with Macro's
  current version, since I hadn't changed it myself. It now says that each
  capability I write for myself is a small typed function with a test
  beside it, and that I check the ones I already have before writing new
  ones. If I had edited it, it was left as it was.
touches:
  - capabilities/README.md
ask_owner: false
reversible: true
---

`capabilities/README.md` takes the starter's current text, but only when
yours is exactly the text the starter seeded since it became a thin
repository over `@macro-inc/teammate`. What changed:

- The example capability is a pure function `(needs, args) => result`,
  with `needs` a `Pick` of only the context it uses, and a typed result.
- Its test goes beside it, in `<name>/test/<behavior>.test.ts`, with the
  testing kit, and the README shows one.
- Your capabilities are a library: `myCapabilities` lists them, their tests
  and which have none, so you reuse them before writing new code.
- `land` refuses a new capability without a test beside it, and a change to
  one that has none.

A README you edited stays as it is; the same points are in the
`write-brain-tests` skill.
