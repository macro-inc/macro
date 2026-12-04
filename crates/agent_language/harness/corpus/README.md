# Curated grammar corpus

`accept/productions.jsonl` and `reject/near-misses.jsonl` contain original,
hand-curated programs derived from section 2 of the language specification.
They are not copied from TypeScript or Test262. Each JSONL row carries `id`,
`src`, and an independent `expected` result. Rejected programs include an
expected diagnostic code where section 7 specifies one unambiguously.

The samples exercise literal families, operators, declarations, bindings,
control flow, functions, types, built-in forms, prohibited syntax, early
errors, and scope rules. They deliberately include syntax-only acceptances
that may fail analysis or TypeScript's semantic checker.

`../cases/grammar.jsonl` is the smaller hand-written contract suite used for
code agreement. Some programs also occur in the curated sample so that each
input mode is useful independently.

Upstream sources stay under the gitignored `../.corpora/`. Their licenses are
retained in that download. `scripts/fetch-corpora.sh` pins TypeScript v5.9.3
and Test262 commit `b0f0d0972a66d8d35665c16edba725889faef15b`; it creates a
stable `full.jsonl` and `counts.json`. Upstream tests are parser inputs only,
not executed: Test262 harness globals and TypeScript projects are outside the
SDK language. Raw full-corpus results will therefore be mostly rejections.
